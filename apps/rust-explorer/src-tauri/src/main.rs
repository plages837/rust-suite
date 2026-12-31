#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod win_fs;
mod media_server;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use win_fs::{DriveInfo, FileProperties, KnownFolder, NtfsStreamInfo};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Default)]
struct ExplorerState {
    icon_cache: HashMap<String, Option<String>>,
}

#[derive(Clone, Default)]
struct SearchState {
    gen: Arc<AtomicU64>,
}

#[derive(Debug, Clone, Serialize)]
struct SearchResponse {
    entries: Vec<FileEntry>,
    scanned_dirs: usize,
    truncated: bool,
    cancelled: bool,
}

fn parse_size_token(raw: &str) -> Option<(char, u64)> {
    let s = raw.trim().to_ascii_lowercase();
    let (op, rest) = if let Some(r) = s.strip_prefix(">=") { ('>', r) }
        else if let Some(r) = s.strip_prefix("<=") { ('<', r) }
        else if let Some(r) = s.strip_prefix('>') { ('>', r) }
        else if let Some(r) = s.strip_prefix('<') { ('<', r) }
        else { return None; };
    let num_end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    let num: f64 = rest[..num_end].parse().ok()?;
    let unit = rest[num_end..].trim();
    let mult: f64 = match unit {
        "" | "b" | "б" => 1.0,
        "k" | "kb" | "кб" => 1024.0,
        "m" | "mb" | "мб" => 1024.0 * 1024.0,
        "g" | "gb" | "гб" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((op, (num * mult).max(0.0) as u64))
}

#[derive(Default, Debug)]
struct ParsedSearchQuery {
    words: Vec<String>,
    exts: Vec<String>,
    size_min: Option<u64>,
    size_max: Option<u64>,
    primary_rank: String,
}

fn parse_search_query(query: &str) -> ParsedSearchQuery {
    let mut parsed = ParsedSearchQuery::default();
    for raw in query.split_whitespace() {
        let low = raw.to_lowercase();
        if let Some(ext_list) = low.strip_prefix("ext:") {
            for e in ext_list.split(',').map(|x| x.trim().trim_start_matches('.')).filter(|x| !x.is_empty()) {
                parsed.exts.push(e.to_string());
            }
        } else if let Some(sz_raw) = low.strip_prefix("size:") {
            if let Some((op, bytes)) = parse_size_token(sz_raw) {
                if op == '>' { parsed.size_min = Some(bytes); }
                else { parsed.size_max = Some(bytes); }
            }
        } else {
            if parsed.primary_rank.is_empty() {
                parsed.primary_rank = low.replace(['*', '?'], "");
            }
            parsed.words.push(low);
        }
    }
    parsed
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_idx, mut match_idx) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' { pi += 1; }
    pi == p.len()
}

fn entry_matches_query(name_low: &str, ext_low: &str, is_dir: bool, size: u64, pq: &ParsedSearchQuery) -> bool {
    if !pq.exts.is_empty() {
        if is_dir || !pq.exts.iter().any(|e| e == ext_low) {
            return false;
        }
    }
    if let Some(min_b) = pq.size_min {
        if is_dir || size < min_b { return false; }
    }
    if let Some(max_b) = pq.size_max {
        if is_dir || size > max_b { return false; }
    }
    for w in &pq.words {
        if w.contains('*') || w.contains('?') {
            if !wildcard_match(w, name_low) { return false; }
        } else if !name_low.contains(w.as_str()) {
            return false;
        }
    }
    true
}

fn is_junk_dir(path: &Path) -> bool {
    let low = path.to_string_lossy().to_ascii_lowercase();
    let name_low = path.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if matches!(
        name_low.as_str(),
        "$recycle.bin" | "system volume information" | "node_modules" | "target" | ".git" | "winsxs" | "installer"
    ) {
        return true;
    }
    low.contains("\\appdata\\local\\temp")
}

#[derive(Debug, Clone, Serialize)]
struct SidebarData {
    known_folders: Vec<KnownFolder>,
    drives: Vec<DriveInfo>,
}

#[derive(Debug, Clone, Serialize)]
struct FileEntry {
    name: String,
    path: String,
    is_dir: bool,
    ext: String,
    type_label: String,
    size_bytes: u64,
    modified_unix: Option<u64>,
    is_hidden: bool,
    is_system: bool,
}

#[derive(Debug, Clone, Serialize)]
struct DirListing {
    path: String,
    parent: Option<String>,
    entries: Vec<FileEntry>,
    folder_count: usize,
    file_count: usize,
}

#[derive(Debug, Deserialize)]
struct IconReq {
    key: String,
    path: String,
    is_dir: bool,
    ext: String,
    large: bool,
}

#[derive(Debug, Clone, Serialize)]
struct InitialTarget {
    dir: String,
    select_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct MoveRecord {
    from: String,
    to: String,
}

#[derive(Debug, Clone, Serialize)]
struct PreviewData {
    kind: String, // "image" | "text" | "audio" | "binary" | "dir"
    name: String,
    path: String,
    size_bytes: u64,
    mime: String,
    content: String,
    truncated: bool,
    encoding: String,
    line_ending: String,
}

fn sha256_bytes(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

fn friendly_type(is_dir: bool, ext: &str) -> String {
    if is_dir {
        return "Папка с файлами".to_string();
    }
    match ext.to_ascii_lowercase().as_str() {
        "exe" => "Приложение (.exe)".to_string(),
        "dll" => "Библиотека (.dll)".to_string(),
        "lnk" => "Ярлык".to_string(),
        "txt" | "log" | "md" => "Текстовый документ".to_string(),
        "rs" => "Исходный код Rust".to_string(),
        "js" | "mjs" | "cjs" => "Файл JavaScript".to_string(),
        "ts" | "tsx" => "Файл TypeScript".to_string(),
        "html" | "htm" => "Веб-страница HTML".to_string(),
        "css" => "Таблица стилей CSS".to_string(),
        "json" | "toml" | "yaml" | "yml" | "xml" => "Файл конфигурации".to_string(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" => "Изображение".to_string(),
        "mp4" | "mkv" | "avi" | "mov" | "webm" => "Видеофайл".to_string(),
        "mp3" | "wav" | "flac" | "ogg" => "Аудиофайл".to_string(),
        "zip" | "rar" | "7z" | "tar" | "gz" => "Архив".to_string(),
        "pdf" => "Документ PDF".to_string(),
        "ps1" | "bat" | "cmd" => "Сценарий Windows".to_string(),
        "" => "Файл".to_string(),
        other => format!("Файл {}", other.to_ascii_uppercase()),
    }
}

fn build_entry(path: &Path) -> Option<FileEntry> {
    let meta = fs::metadata(path).ok()?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let path_str = path.to_string_lossy().to_string();
    let is_dir = meta.is_dir();
    let ext = if is_dir {
        String::new()
    } else {
        path.extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let (is_hidden, is_system) = win_fs::get_file_win_flags(&path_str);
    let modified_unix = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());

    Some(FileEntry {
        name,
        path: path_str,
        is_dir,
        type_label: friendly_type(is_dir, &ext),
        ext,
        size_bytes: if is_dir { 0 } else { meta.len() },
        modified_unix,
        is_hidden,
        is_system,
    })
}

fn unique_dest_path(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let src_p = Path::new(file_name);
    let stem = src_p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());
    let ext = src_p
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();

    for i in 1..1000 {
        let label = if i == 1 {
            format!("{stem} - копия{ext}")
        } else {
            format!("{stem} - копия ({i}){ext}")
        };
        let next = dest_dir.join(label);
        if !next.exists() {
            return next;
        }
    }
    dest_dir.join(format!("{stem}_copy{ext}"))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Не удалось создать папку {}: {e}", dst.display()))?;
    let rd = fs::read_dir(src).map_err(|e| format!("Не удалось прочитать {}: {e}", src.display()))?;
    for entry in rd.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("Ошибка копирования {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

#[tauri::command]
fn get_initial_target() -> Option<InitialTarget> {
    let arg = std::env::args().nth(1)?;
    let trimmed = arg.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_dir() {
        Some(InitialTarget {
            dir: p.to_string_lossy().to_string(),
            select_file: None,
        })
    } else if p.is_file() {
        p.parent().map(|d| InitialTarget {
            dir: d.to_string_lossy().to_string(),
            select_file: Some(p.to_string_lossy().to_string()),
        })
    } else {
        None
    }
}

#[tauri::command]
fn get_sidebar_data() -> SidebarData {
    SidebarData {
        known_folders: win_fs::get_known_folders(),
        drives: win_fs::get_drives(),
    }
}

#[tauri::command]
fn list_directory(path: String, show_hidden: bool) -> Result<DirListing, String> {
    let trimmed = path.trim();
    let dir_path = Path::new(trimmed);
    if !dir_path.exists() {
        return Err(format!("Путь не найден: {trimmed}"));
    }
    if !dir_path.is_dir() {
        return Err(format!("Это не папка: {trimmed}"));
    }

    let rd = fs::read_dir(dir_path)
        .map_err(|e| format!("Нет доступа к папке «{trimmed}»: {e}"))?;

    let mut entries = Vec::new();
    let mut folder_count = 0usize;
    let mut file_count = 0usize;

    for item in rd.flatten() {
        if let Some(entry) = build_entry(&item.path()) {
            if !show_hidden && (entry.is_hidden || entry.is_system) {
                continue;
            }
            if entry.is_dir {
                folder_count += 1;
            } else {
                file_count += 1;
            }
            entries.push(entry);
        }
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let parent = dir_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .filter(|s| !s.is_empty() && s != trimmed);

    Ok(DirListing {
        path: dir_path.to_string_lossy().to_string(),
        parent,
        entries,
        folder_count,
        file_count,
    })
}

#[tauri::command]
fn get_icons(
    state: tauri::State<'_, Mutex<ExplorerState>>,
    requests: Vec<IconReq>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut st = match state.lock() {
        Ok(g) => g,
        Err(_) => return out,
    };

    for req in requests.into_iter().take(120) {
        if req.key.is_empty() {
            continue;
        }
        let cached = if let Some(val) = st.icon_cache.get(&req.key) {
            val.clone()
        } else {
            let icon = win_fs::extract_icon_data_url(&req.path, req.is_dir, &req.ext, req.large);
            st.icon_cache.insert(req.key.clone(), icon.clone());
            icon
        };
        if let Some(url) = cached {
            out.insert(req.key, url);
        }
    }
    out
}

#[tauri::command]
fn get_thumbnails(paths: Vec<String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    const MAX_BYTES: u64 = 3 * 1024 * 1024;
    for raw in paths.into_iter().take(24) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = Path::new(trimmed);
        let meta = match fs::metadata(p) {
            Ok(m) if m.is_file() && m.len() <= MAX_BYTES => m,
            _ => continue,
        };
        if meta.len() == 0 {
            continue;
        }
        let ext = p
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => continue,
        };
        if let Ok(bytes) = fs::read(p) {
            out.insert(
                trimmed.to_string(),
                format!("data:{mime};base64,{}", BASE64.encode(bytes)),
            );
        }
    }
    out
}

#[tauri::command]
fn get_file_preview(path: String) -> Result<PreviewData, String> {
    let p = Path::new(&path);
    let meta = fs::metadata(p).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());

    if meta.is_dir() {
        let count = fs::read_dir(p).map(|rd| rd.count()).unwrap_or(0);
        return Ok(PreviewData {
            kind: "dir".to_string(),
            name,
            path,
            size_bytes: 0,
            mime: String::new(),
            content: format!("Элементов внутри: {count}"),
            truncated: false,
            encoding: String::new(),
            line_ending: String::new(),
        });
    }

    let size_bytes = meta.len();
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let img_mime = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    };

    if let Some(mime) = img_mime {
        if size_bytes <= 8 * 1024 * 1024 {
            if let Ok(bytes) = fs::read(p) {
                return Ok(PreviewData {
                    kind: "image".to_string(),
                    name,
                    path,
                    size_bytes,
                    mime: mime.to_string(),
                    content: format!("data:{mime};base64,{}", BASE64.encode(bytes)),
                    truncated: false,
                    encoding: String::new(),
                    line_ending: String::new(),
                });
            }
        }
    }

    let audio_mime = match ext.as_str() {
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "ogg" => Some("audio/ogg"),
        "flac" => Some("audio/flac"),
        _ => None,
    };

    if let Some(mime) = audio_mime {
        if size_bytes <= 12 * 1024 * 1024 {
            if let Ok(bytes) = fs::read(p) {
                return Ok(PreviewData {
                    kind: "audio".to_string(),
                    name,
                    path,
                    size_bytes,
                    mime: mime.to_string(),
                    content: format!("data:{mime};base64,{}", BASE64.encode(bytes)),
                    truncated: false,
                    encoding: String::new(),
                    line_ending: String::new(),
                });
            }
        }
    }

    let is_text_ext = matches!(
        ext.as_str(),
        "txt" | "md" | "log" | "rs" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "json" | "toml"
            | "html" | "htm" | "css" | "xml" | "yaml" | "yml" | "ini" | "cfg" | "ps1" | "bat"
            | "cmd" | "py" | "c" | "cpp" | "h" | "hpp" | "cs" | "go" | "java" | "sql" | "csv"
            | "gitignore" | "env"
    );

    if is_text_ext && size_bytes <= 2 * 1024 * 1024 {
        if let Ok(bytes) = fs::read(p) {
            let max_bytes = 64 * 1024;
            let truncated = bytes.len() > max_bytes;
            let slice = if truncated { &bytes[..max_bytes] } else { &bytes };
            let (encoding, text) = if slice.starts_with(&[0xEF, 0xBB, 0xBF]) {
                ("UTF-8 BOM", String::from_utf8_lossy(&slice[3..]).to_string())
            } else if std::str::from_utf8(slice).is_ok() {
                ("UTF-8", String::from_utf8_lossy(slice).to_string())
            } else {
                ("ANSI / Mixed", String::from_utf8_lossy(slice).to_string())
            };
            let line_ending = if text.contains("\r\n") {
                "CRLF"
            } else if text.contains('\n') {
                "LF"
            } else {
                "—"
            };
            return Ok(PreviewData {
                kind: "text".to_string(),
                name,
                path,
                size_bytes,
                mime: "text/plain".to_string(),
                content: text,
                truncated,
                encoding: encoding.to_string(),
                line_ending: line_ending.to_string(),
            });
        }
    }

    Ok(PreviewData {
        kind: "binary".to_string(),
        name,
        path,
        size_bytes,
        mime: friendly_type(false, &ext),
        content: String::new(),
        truncated: false,
        encoding: String::new(),
        line_ending: String::new(),
    })
}

#[tauri::command]
fn cancel_search(search_state: tauri::State<'_, SearchState>) {
    search_state.gen.fetch_add(1, Ordering::Relaxed);
}

#[tauri::command]
async fn search_directory(
    search_state: tauri::State<'_, SearchState>,
    roots: Vec<String>,
    query: String,
    max_results: usize,
    skip_junk: bool,
) -> Result<SearchResponse, String> {
    let pq = parse_search_query(query.trim());
    if pq.words.is_empty() && pq.exts.is_empty() && pq.size_min.is_none() && pq.size_max.is_none() {
        return Ok(SearchResponse { entries: Vec::new(), scanned_dirs: 0, truncated: false, cancelled: false });
    }
    let gen = Arc::clone(&search_state.gen);
    let my_gen = gen.fetch_add(1, Ordering::Relaxed) + 1;
    let limit = max_results.clamp(1, 500);
    let max_dirs = 20_000usize;

    tauri::async_runtime::spawn_blocking(move || {
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        let mut queue = VecDeque::new();
        for r in roots {
            let p = PathBuf::from(r.trim());
            if p.is_dir() {
                queue.push_back(p);
            }
        }
        let mut scanned_dirs = 0usize;
        let mut truncated = false;
        let mut cancelled = false;

        while let Some(dir) = queue.pop_front() {
            if scanned_dirs % 64 == 0 && gen.load(Ordering::Relaxed) != my_gen {
                cancelled = true;
                break;
            }
            scanned_dirs += 1;
            if scanned_dirs > max_dirs || results.len() >= limit {
                truncated = true;
                break;
            }
            if let Ok(rd) = fs::read_dir(&dir) {
                for item in rd.flatten() {
                    let p = item.path();
                    let name = item.file_name().to_string_lossy().to_string();
                    let name_low = name.to_lowercase();
                    let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or_else(|_| p.is_dir());

                    let ext_low = if is_dir {
                        String::new()
                    } else {
                        p.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
                    };

                    // Cheap filename/ext prefilter before hitting metadata
                    let need_size = pq.size_min.is_some() || pq.size_max.is_some();
                    let pre_match = if need_size {
                        let sz = if is_dir { 0 } else { item.metadata().map(|m| m.len()).unwrap_or(0) };
                        entry_matches_query(&name_low, &ext_low, is_dir, sz, &pq)
                    } else {
                        entry_matches_query(&name_low, &ext_low, is_dir, 0, &pq)
                    };

                    if pre_match {
                        let key = p.to_string_lossy().to_lowercase();
                        if seen.insert(key) {
                            if let Some(entry) = build_entry(&p) {
                                results.push(entry);
                                if results.len() >= limit {
                                    truncated = true;
                                    break;
                                }
                            }
                        }
                    }

                    if is_dir && (!skip_junk || !is_junk_dir(&p)) {
                        queue.push_back(p);
                    }
                }
            }
            if results.len() >= limit {
                truncated = true;
                break;
            }
        }

        let rank = pq.primary_rank.clone();
        results.sort_by(|a, b| {
            let a_low = a.name.to_lowercase();
            let b_low = b.name.to_lowercase();
            let score = |nm: &str, dir: bool| -> u8 {
                if !rank.is_empty() && nm == rank { 0 }
                else if !rank.is_empty() && nm.starts_with(&rank) { 1 }
                else if dir { 2 }
                else { 3 }
            };
            score(&a_low, a.is_dir)
                .cmp(&score(&b_low, b.is_dir))
                .then_with(|| a_low.cmp(&b_low))
        });

        Ok(SearchResponse { entries: results, scanned_dirs, truncated, cancelled })
    })
    .await
    .map_err(|e| format!("Ошибка потока поиска: {e}"))?
}

#[tauri::command]
fn create_folder(parent: String, name: String) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Имя папки не может быть пустым".to_string());
    }
    let target = unique_dest_path(Path::new(&parent), clean);
    fs::create_dir(&target).map_err(|e| format!("Не удалось создать папку: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn create_file(parent: String, name: String) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Имя файла не может быть пустым".to_string());
    }
    let target = unique_dest_path(Path::new(&parent), clean);
    fs::write(&target, b"").map_err(|e| format!("Не удалось создать файл: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn rename_item(old_path: String, new_name: String) -> Result<String, String> {
    let clean = new_name.trim();
    if clean.is_empty() {
        return Err("Новое имя не может быть пустым".to_string());
    }
    let src = Path::new(&old_path);
    let parent = src.parent().ok_or_else(|| "Невозможно переименовать корень диска".to_string())?;
    let dst = parent.join(clean);
    if dst.exists() {
        return Err(format!("Элемент с именем «{clean}» уже существует"));
    }
    fs::rename(src, &dst).map_err(|e| format!("Не удалось переименовать: {e}"))?;
    Ok(dst.to_string_lossy().to_string())
}

#[tauri::command]
fn paste_items(sources: Vec<String>, dest_dir: String, is_cut: bool) -> Result<u32, String> {
    let dst_root = Path::new(&dest_dir);
    if !dst_root.is_dir() {
        return Err("Папка назначения недоступна".to_string());
    }
    let mut done = 0u32;
    for raw in sources {
        let src = Path::new(&raw);
        if !src.exists() {
            continue;
        }
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".to_string());
        let dst = unique_dest_path(dst_root, &name);

        if is_cut {
            if fs::rename(src, &dst).is_err() {
                if src.is_dir() {
                    copy_dir_recursive(src, &dst)?;
                    fs::remove_dir_all(src).map_err(|e| format!("Не удалось удалить исходную папку: {e}"))?;
                } else {
                    fs::copy(src, &dst).map_err(|e| format!("Ошибка перемещения: {e}"))?;
                    fs::remove_file(src).map_err(|e| format!("Не удалось удалить исходный файл: {e}"))?;
                }
            }
        } else if src.is_dir() {
            copy_dir_recursive(src, &dst)?;
        } else {
            fs::copy(src, &dst).map_err(|e| format!("Ошибка копирования: {e}"))?;
        }
        done += 1;
    }
    Ok(done)
}

#[tauri::command]
fn delete_items(paths: Vec<String>, permanent: bool) -> Result<u32, String> {
    if paths.is_empty() {
        return Ok(0);
    }
    if permanent {
        let mut count = 0u32;
        for raw in paths {
            let p = Path::new(&raw);
            if !p.exists() {
                continue;
            }
            if p.is_dir() {
                fs::remove_dir_all(p).map_err(|e| format!("Ошибка удаления папки: {e}"))?;
            } else {
                fs::remove_file(p).map_err(|e| format!("Ошибка удаления файла: {e}"))?;
            }
            count += 1;
        }
        Ok(count)
    } else {
        win_fs::move_to_recycle_bin(&paths)?;
        Ok(paths.len() as u32)
    }
}

#[tauri::command]
fn open_item(path: String) -> Result<(), String> {
    win_fs::shell_execute("open", &path, None)
}

#[tauri::command]
fn open_in_terminal(dir: String) -> Result<(), String> {
    let escaped = dir.replace('\'', "''");
    win_fs::shell_execute(
        "open",
        "powershell.exe",
        Some(&format!("-NoExit -Command Set-Location -LiteralPath '{escaped}'")),
    )
}

#[tauri::command]
fn open_native_properties(path: String) -> Result<(), String> {
    win_fs::open_native_properties(&path)
}

#[tauri::command]
fn get_file_properties(path: String) -> Result<FileProperties, String> {
    win_fs::get_item_win_properties(&path)
}

#[tauri::command]
fn start_window_drag(window: tauri::Window) -> Result<(), String> {
    window.start_dragging().map_err(|e| format!("Ошибка перетаскивания окна: {e}"))
}

#[tauri::command]
fn window_minimize(window: tauri::Window) -> Result<(), String> {
    window.minimize().map_err(|e| format!("{e}"))
}

#[tauri::command]
fn window_toggle_maximize(window: tauri::Window) -> Result<bool, String> {
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        window.unmaximize().map_err(|e| format!("{e}"))?;
        Ok(false)
    } else {
        window.maximize().map_err(|e| format!("{e}"))?;
        Ok(true)
    }
}

#[tauri::command]
fn window_close(window: tauri::Window) -> Result<(), String> {
    window.close().map_err(|e| format!("{e}"))
}

#[tauri::command]
fn open_new_window(path: Option<String>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Не удалось найти exe: {e}"))?;
    let param = path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "HOME")
        .map(|p| format!("\"{p}\""));
    win_fs::shell_execute("open", &exe.to_string_lossy(), param.as_deref())
}

#[tauri::command]
fn move_items(sources: Vec<String>, dest_dir: String, copy: bool) -> Result<Vec<MoveRecord>, String> {
    let dst_root = Path::new(dest_dir.trim());
    if !dst_root.is_dir() {
        return Err("Папка назначения недоступна".to_string());
    }
    let dst_canon = fs::canonicalize(dst_root).unwrap_or_else(|_| dst_root.to_path_buf());
    let mut records = Vec::new();

    for raw in sources {
        let src = Path::new(raw.trim());
        if !src.exists() {
            continue;
        }
        let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        if src.is_dir() && (dst_canon == src_canon || dst_canon.starts_with(&src_canon)) {
            return Err("Нельзя переместить или скопировать папку внутрь самой себя".to_string());
        }
        if !copy {
            if let Some(parent) = src.parent() {
                let p_canon = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
                if p_canon == dst_canon {
                    continue;
                }
            }
        }
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".to_string());
        let dst = unique_dest_path(dst_root, &name);

        if copy {
            if src.is_dir() {
                copy_dir_recursive(src, &dst)?;
            } else {
                fs::copy(src, &dst).map_err(|e| format!("Ошибка копирования: {e}"))?;
            }
        } else if fs::rename(src, &dst).is_err() {
            if src.is_dir() {
                copy_dir_recursive(src, &dst)?;
                fs::remove_dir_all(src).map_err(|e| format!("Не удалось удалить исходную папку: {e}"))?;
            } else {
                fs::copy(src, &dst).map_err(|e| format!("Ошибка перемещения: {e}"))?;
                fs::remove_file(src).map_err(|e| format!("Не удалось удалить исходный файл: {e}"))?;
            }
        }
        records.push(MoveRecord {
            from: src.to_string_lossy().to_string(),
            to: dst.to_string_lossy().to_string(),
        });
    }
    Ok(records)
}

#[tauri::command]
fn duplicate_item(path: String) -> Result<String, String> {
    let src = Path::new(path.trim());
    if !src.exists() {
        return Err("Элемент не найден".to_string());
    }
    let parent = src.parent().ok_or_else(|| "Невозможно дублировать корень диска".to_string())?;
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "copy".to_string());
    let dst = unique_dest_path(parent, &name);
    if src.is_dir() {
        copy_dir_recursive(src, &dst)?;
    } else {
        fs::copy(src, &dst).map_err(|e| format!("Ошибка дублирования: {e}"))?;
    }
    Ok(dst.to_string_lossy().to_string())
}

#[tauri::command]
fn batch_rename(
    paths: Vec<String>,
    find: String,
    replace: String,
    prefix: String,
    suffix: String,
    start_num: Option<u32>,
) -> Result<Vec<MoveRecord>, String> {
    let mut records = Vec::new();
    for (idx, raw) in paths.into_iter().enumerate() {
        let src = Path::new(raw.trim());
        if !src.exists() {
            continue;
        }
        let parent = match src.parent() {
            Some(p) => p,
            None => continue,
        };
        let is_dir = src.is_dir();
        let file_name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let (mut stem, ext) = if is_dir {
            (file_name.clone(), String::new())
        } else {
            let st = src
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| file_name.clone());
            let ex = src
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            (st, ex)
        };
        if !find.is_empty() {
            stem = stem.replace(&find, &replace);
        }
        let num_part = start_num.map(|n| format!("_{:02}", n + idx as u32)).unwrap_or_default();
        let new_name = format!("{prefix}{stem}{suffix}{num_part}{ext}").trim().to_string();
        if new_name.is_empty() || new_name == file_name {
            continue;
        }
        let dst = parent.join(&new_name);
        if dst.exists() {
            continue;
        }
        fs::rename(src, &dst).map_err(|e| format!("Ошибка переименования «{file_name}»: {e}"))?;
        records.push(MoveRecord {
            from: src.to_string_lossy().to_string(),
            to: dst.to_string_lossy().to_string(),
        });
    }
    Ok(records)
}

#[tauri::command]
fn set_file_attributes(path: String, readonly: bool, hidden: bool) -> Result<(), String> {
    win_fs::set_file_attributes(&path, readonly, hidden)
}

#[tauri::command]
fn compute_sha256(path: String) -> Result<String, String> {
    let p = Path::new(path.trim());
    let meta = fs::metadata(p).map_err(|e| format!("Не удалось открыть файл: {e}"))?;
    if meta.is_dir() {
        return Err("Хэш можно вычислить только для файла".to_string());
    }
    if meta.len() > 200 * 1024 * 1024 {
        return Err("Файл слишком большой для быстрого SHA-256 (> 200 МБ)".to_string());
    }
    let bytes = fs::read(p).map_err(|e| format!("Ошибка чтения файла: {e}"))?;
    Ok(sha256_bytes(&bytes))
}

#[tauri::command]
fn get_git_branch(dir: String) -> Option<String> {
    let mut cur = Path::new(dir.trim());
    for _ in 0..8 {
        let head = cur.join(".git").join("HEAD");
        if head.is_file() {
            let content = fs::read_to_string(&head).ok()?;
            let trimmed = content.trim();
            if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
            if trimmed.len() >= 7 {
                return Some(trimmed[..7].to_string());
            }
            return None;
        }
        cur = cur.parent()?;
    }
    None
}

#[derive(Debug, Clone, Serialize)]
struct AllHashes {
    crc32: String,
    md5: String,
    sha1: String,
    sha256: String,
}

#[derive(Debug, Clone, Serialize)]
struct ZipEntryInfo {
    name: String,
    is_dir: bool,
    size_bytes: u64,
    compressed_bytes: u64,
    ratio_pct: f64,
    modified: String,
}

#[derive(Debug, Clone, Serialize)]
struct ZipArchiveInfo {
    path: String,
    name: String,
    file_size_bytes: u64,
    total_entries: usize,
    total_uncompressed: u64,
    total_compressed: u64,
    ratio_pct: f64,
    entries: Vec<ZipEntryInfo>,
}

#[derive(Debug, Clone, Serialize)]
struct ZipCreateResult {
    archive_path: String,
    files_added: u32,
    original_bytes: u64,
    archive_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct TopFileItem {
    name: String,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct ExtBucket {
    ext: String,
    count: u64,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct DeepFileProperties {
    base: FileProperties,
    size_on_disk: u64,
    owner: String,
    ntfs_streams: Vec<NtfsStreamInfo>,
    is_readonly: bool,
    is_hidden: bool,
    is_system: bool,
    is_archive: bool,
    is_compressed: bool,
    is_encrypted: bool,
    drive_root: String,
    fs_type: String,
    pe_arch: String,
    magic_label: String,
    hex_preview: Vec<u8>,
    text_lines: Option<usize>,
    text_words: Option<usize>,
    text_chars: Option<usize>,
    text_encoding: String,
    text_line_ending: String,
    image_dims: Option<(u32, u32)>,
    zip_entries_count: Option<usize>,
    zip_uncompressed_bytes: Option<u64>,
    top_files: Vec<TopFileItem>,
    ext_breakdown: Vec<ExtBucket>,
}

fn crc32_bytes(data: &[u8]) -> String {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    format!("{:08x}", !crc)
}

fn md5_bytes(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut a0 = 0x67452301u32;
    let mut b0 = 0xefcdab89u32;
    let mut c0 = 0x98badcfeu32;
    let mut d0 = 0x10325476u32;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut m = [0u32; 16];
    for chunk in msg.chunks_exact(64) {
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d; d = c; c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a); b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c); d0 = d0.wrapping_add(d);
    }
    let mut out = String::with_capacity(32);
    for w in [a0, b0, c0, d0] {
        for b in w.to_le_bytes() { out.push_str(&format!("{b:02x}")); }
    }
    out
}

fn sha1_bytes(data: &[u8]) -> String {
    let mut h0 = 0x67452301u32;
    let mut h1 = 0xEFCDAB89u32;
    let mut h2 = 0x98BADCFEu32;
    let mut h3 = 0x10325476u32;
    let mut h4 = 0xC3D2E1F0u32;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in msg.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]);
        }
        for i in 16..80 {
            w[i] = (w[i-3] ^ w[i-8] ^ w[i-14] ^ w[i-16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e = d; d = c; c = b.rotate_left(30); b = a; a = temp;
        }
        h0 = h0.wrapping_add(a); h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c); h3 = h3.wrapping_add(d); h4 = h4.wrapping_add(e);
    }
    let mut out = String::with_capacity(40);
    for w in [h0, h1, h2, h3, h4] { out.push_str(&format!("{w:08x}")); }
    out
}

fn detect_magic_label(bytes: &[u8]) -> String {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { return "PNG Image".into(); }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { return "JPEG Image".into(); }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") { return "GIF Image".into(); }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" { return "WebP Image".into(); }
    if bytes.starts_with(b"BM") { return "BMP Bitmap".into(); }
    if bytes.starts_with(b"%PDF") { return "PDF Document".into(); }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") { return "ZIP Archive".into(); }
    if bytes.starts_with(b"Rar!\x1a\x07") { return "RAR Archive".into(); }
    if bytes.starts_with(b"7z\xbc\xaf\x27\x1c") { return "7-Zip Archive".into(); }
    if bytes.starts_with(&[0x1F, 0x8B]) { return "GZIP Archive".into(); }
    if bytes.starts_with(b"MZ") { return "Windows PE Executable / DLL".into(); }
    if bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0) { return "MP3 Audio".into(); }
    if bytes.starts_with(b"fLaC") { return "FLAC Audio".into(); }
    if bytes.starts_with(b"OggS") { return "OGG Media".into(); }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" { return "MP4 / QuickTime Video".into(); }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) { return "MKV / WebM Video".into(); }
    if bytes.starts_with(b"SQLite format 3\0") { return "SQLite Database".into(); }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { return "UTF-8 Text (BOM)".into(); }
    if bytes.iter().take(256).all(|&b| b == 9 || b == 10 || b == 13 || b >= 32 || b >= 128) {
        return "Text / Source File".into();
    }
    "Binary Data".into()
}

fn detect_pe_arch(path: &Path) -> String {
    let Ok(mut f) = File::open(path) else { return String::new(); };
    let mut head = [0u8; 512];
    let Ok(n) = f.read(&mut head) else { return String::new(); };
    if n < 64 || &head[0..2] != b"MZ" { return String::new(); }
    let pe_off = u32::from_le_bytes([head[60], head[61], head[62], head[63]]) as usize;
    if pe_off + 6 > n || &head[pe_off..pe_off + 4] != b"PE\0\0" { return String::new(); }
    let machine = u16::from_le_bytes([head[pe_off + 4], head[pe_off + 5]]);
    match machine {
        0x8664 => "x64 (AMD64)".into(),
        0x014c => "x86 (32-bit)".into(),
        0xAA64 => "ARM64".into(),
        _ => format!("0x{machine:04x}"),
    }
}

fn parse_image_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    // GIF
    if bytes.len() >= 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return Some((w, h));
    }
    // BMP
    if bytes.len() >= 26 && bytes.starts_with(b"BM") {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs();
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs();
        return Some((w, h));
    }
    // JPEG SOF0/SOF2
    if bytes.len() >= 4 && bytes.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF { i += 1; continue; }
            let marker = bytes[i + 1];
            if marker == 0xD9 || marker == 0xDA { break; }
            if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            let seg_len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if seg_len < 2 { break; }
            i += 2 + seg_len;
        }
    }
    None
}

fn add_path_to_zip<W: Write + std::io::Seek>(
    writer: &mut ZipWriter<W>,
    src: &Path,
    prefix: &Path,
    opts: SimpleFileOptions,
    files_added: &mut u32,
    original_bytes: &mut u64,
) -> Result<(), String> {
    if src.is_dir() {
        let rel = src.strip_prefix(prefix).unwrap_or(src);
        let name = rel.to_string_lossy().replace('\\', "/");
        if !name.is_empty() {
            let dir_name = if name.ends_with('/') { name } else { format!("{name}/") };
            let _ = writer.add_directory(dir_name, opts);
        }
        let rd = fs::read_dir(src).map_err(|e| format!("Ошибка чтения папки: {e}"))?;
        for entry in rd.flatten() {
            add_path_to_zip(writer, &entry.path(), prefix, opts, files_added, original_bytes)?;
        }
    } else if src.is_file() {
        let rel = src.strip_prefix(prefix).unwrap_or(src);
        let name = rel.to_string_lossy().replace('\\', "/");
        writer.start_file(name, opts).map_err(|e| format!("Ошибка записи в ZIP: {e}"))?;
        let mut f = File::open(src).map_err(|e| format!("Ошибка открытия {}: {e}", src.display()))?;
        let mut buf = [0u8; 65536];
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("Ошибка чтения: {e}"))?;
            if n == 0 { break; }
            writer.write_all(&buf[..n]).map_err(|e| format!("Ошибка записи: {e}"))?;
            *original_bytes = original_bytes.saturating_add(n as u64);
        }
        *files_added += 1;
    }
    Ok(())
}

#[tauri::command]
fn zip_list(archive_path: String) -> Result<ZipArchiveInfo, String> {
    let p = Path::new(archive_path.trim());
    let file_size_bytes = fs::metadata(p).map_err(|e| format!("Архив недоступен: {e}"))?.len();
    let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| archive_path.clone());
    let f = File::open(p).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("Ошибка чтения ZIP: {e}"))?;

    let total_entries = archive.len();
    let mut total_uncompressed = 0u64;
    let mut total_compressed = 0u64;
    let mut entries = Vec::with_capacity(total_entries.min(2000));

    for i in 0..total_entries.min(2000) {
        if let Ok(entry) = archive.by_index(i) {
            let size = entry.size();
            let comp = entry.compressed_size();
            total_uncompressed = total_uncompressed.saturating_add(size);
            total_compressed = total_compressed.saturating_add(comp);
            let ratio_pct = if size > 0 { ((1.0 - (comp as f64 / size as f64)) * 100.0).clamp(0.0, 99.9) } else { 0.0 };
            let modified = entry.last_modified()
                .map(|dt| format!("{:02}.{:02}.{:04} {:02}:{:02}", dt.day(), dt.month(), dt.year(), dt.hour(), dt.minute()))
                .unwrap_or_else(|| "—".to_string());
            entries.push(ZipEntryInfo {
                name: entry.name().to_string(),
                is_dir: entry.is_dir(),
                size_bytes: size,
                compressed_bytes: comp,
                ratio_pct,
                modified,
            });
        }
    }
    let ratio_pct = if total_uncompressed > 0 {
        ((1.0 - (total_compressed as f64 / total_uncompressed as f64)) * 100.0).clamp(0.0, 99.9)
    } else { 0.0 };

    Ok(ZipArchiveInfo {
        path: archive_path,
        name,
        file_size_bytes,
        total_entries,
        total_uncompressed,
        total_compressed,
        ratio_pct,
        entries,
    })
}

#[tauri::command]
fn zip_create(sources: Vec<String>, dest_zip: String, level: u8) -> Result<ZipCreateResult, String> {
    if sources.is_empty() {
        return Err("Не выбраны файлы для архивации".to_string());
    }
    let out_path = Path::new(dest_zip.trim());
    let f = File::create(out_path).map_err(|e| format!("Не удалось создать архив: {e}"))?;
    let mut writer = ZipWriter::new(f);
    let method = if level == 0 { CompressionMethod::Stored } else { CompressionMethod::Deflated };
    let opts = SimpleFileOptions::default()
        .compression_method(method)
        .compression_level(if level == 0 { None } else { Some(level.clamp(1, 9) as i64) });

    let mut files_added = 0u32;
    let mut original_bytes = 0u64;
    for raw in sources {
        let src = Path::new(raw.trim());
        if !src.exists() { continue; }
        let prefix = src.parent().unwrap_or(src);
        add_path_to_zip(&mut writer, src, prefix, opts, &mut files_added, &mut original_bytes)?;
    }
    writer.finish().map_err(|e| format!("Ошибка финализации ZIP: {e}"))?;
    let archive_bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
    Ok(ZipCreateResult {
        archive_path: dest_zip,
        files_added,
        original_bytes,
        archive_bytes,
    })
}

#[tauri::command]
fn zip_extract(archive_path: String, dest_dir: String, selected_entries: Option<Vec<String>>) -> Result<u32, String> {
    let dst_root = Path::new(dest_dir.trim());
    fs::create_dir_all(dst_root).map_err(|e| format!("Не удалось создать папку назначения: {e}"))?;
    let f = File::open(archive_path.trim()).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("Ошибка чтения ZIP: {e}"))?;
    let filter_set = selected_entries.map(|v| v.into_iter().collect::<std::collections::HashSet<_>>());
    let mut extracted = 0u32;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Ошибка записи архива: {e}"))?;
        let name = entry.name().to_string();
        if let Some(ref set) = filter_set {
            if !set.contains(&name) { continue; }
        }
        // Zip-slip protection
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else { continue; };
        let out_path = dst_root.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Ошибка создания папки: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Ошибка создания папки: {e}"))?;
            }
            let mut out_f = File::create(&out_path).map_err(|e| format!("Ошибка создания файла: {e}"))?;
            std::io::copy(&mut entry, &mut out_f).map_err(|e| format!("Ошибка распаковки: {e}"))?;
            extracted += 1;
        }
    }
    Ok(extracted)
}

#[tauri::command]
fn compute_all_hashes(path: String) -> Result<AllHashes, String> {
    let p = Path::new(path.trim());
    let meta = fs::metadata(p).map_err(|e| format!("Не удалось открыть файл: {e}"))?;
    if meta.is_dir() {
        return Err("Контрольные суммы доступны только для файлов".to_string());
    }
    if meta.len() > 200 * 1024 * 1024 {
        return Err("Файл слишком большой для быстрого расчёта (> 200 МБ)".to_string());
    }
    let bytes = fs::read(p).map_err(|e| format!("Ошибка чтения файла: {e}"))?;
    Ok(AllHashes {
        crc32: crc32_bytes(&bytes),
        md5: md5_bytes(&bytes),
        sha1: sha1_bytes(&bytes),
        sha256: sha256_bytes(&bytes),
    })
}

#[tauri::command]
fn register_media_url(server: tauri::State<'_, media_server::MediaServer>, path: String) -> Result<String, String> {
    let p = PathBuf::from(path.trim());
    if !p.is_file() {
        return Err("Медиафайл не найден".to_string());
    }
    Ok(server.register(p))
}

#[tauri::command]
fn list_gallery_media(dirs: Vec<String>, max_items: usize) -> Result<Vec<FileEntry>, String> {
    let media_exts = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "mp4", "webm", "mkv", "mov", "m4v"];
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let limit = max_items.clamp(10, 400);

    for raw in dirs {
        let root = Path::new(raw.trim());
        if !root.is_dir() { continue; }
        let mut queue = VecDeque::new();
        queue.push_back((root.to_path_buf(), 0u8));
        while let Some((dir, depth)) = queue.pop_front() {
            if items.len() >= limit { break; }
            if let Ok(rd) = fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        if depth < 1 { queue.push_back((p, depth + 1)); }
                        continue;
                    }
                    let ext = p.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if !media_exts.contains(&ext.as_str()) { continue; }
                    let key = p.to_string_lossy().to_lowercase();
                    if !seen.insert(key) { continue; }
                    if let Some(fe) = build_entry(&p) {
                        items.push(fe);
                        if items.len() >= limit { break; }
                    }
                }
            }
        }
    }
    items.sort_by(|a, b| b.modified_unix.unwrap_or(0).cmp(&a.modified_unix.unwrap_or(0)));
    Ok(items)
}

#[tauri::command]
fn open_with_native(path: String) -> Result<(), String> {
    win_fs::open_with_dialog(&path)
}

#[tauri::command]
fn open_with_app(path: String, app: String) -> Result<(), String> {
    let quoted = format!("\"{path}\"");
    match app.as_str() {
        "notepad" => win_fs::shell_execute("open", "notepad.exe", Some(&quoted)),
        "vscode" => win_fs::shell_execute("open", "code.cmd", Some(&quoted)),
        "explorer" => win_fs::shell_execute("open", "explorer.exe", Some(&format!("/select,\"{path}\""))),
        _ => win_fs::open_with_dialog(&path),
    }
}

#[tauri::command]
fn set_file_attributes_ext(path: String, readonly: bool, hidden: bool, system: bool, archive: bool) -> Result<(), String> {
    win_fs::set_file_attributes_ext(&path, readonly, hidden, system, archive)
}

#[tauri::command]
fn unblock_file(path: String) -> Result<(), String> {
    win_fs::unblock_zone_identifier(&path)
}

#[tauri::command]
fn get_deep_properties(path: String) -> Result<DeepFileProperties, String> {
    let base = win_fs::get_item_win_properties(&path)?;
    let p = Path::new(&path);
    let raw_flags = win_fs::get_raw_file_flags(&path);
    let (drive_root, fs_type) = win_fs::get_drive_fs_type(&path);
    let owner = win_fs::get_file_owner(&path);
    let ntfs_streams = win_fs::list_ntfs_streams(&path);
    let size_on_disk = if base.is_dir {
        base.size_bytes
    } else {
        win_fs::get_compressed_size(&path).unwrap_or(base.size_bytes)
    };

    let mut hex_preview = Vec::new();
    let mut magic_label = String::new();
    let mut pe_arch = String::new();
    let mut text_lines = None;
    let mut text_words = None;
    let mut text_chars = None;
    let mut text_encoding = String::new();
    let mut text_line_ending = String::new();
    let mut image_dims = None;
    let mut zip_entries_count = None;
    let mut zip_uncompressed_bytes = None;
    let mut top_files = Vec::new();
    let mut ext_breakdown = Vec::new();

    if !base.is_dir {
        if let Ok(mut f) = File::open(p) {
            let mut buf = vec![0u8; 512];
            if let Ok(n) = f.read(&mut buf) {
                buf.truncate(n);
                magic_label = detect_magic_label(&buf);
                hex_preview = buf;
            }
        }
        let ext = p.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "exe" | "dll" | "sys" | "scr") {
            pe_arch = detect_pe_arch(p);
        }
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp") && base.size_bytes <= 20 * 1024 * 1024 {
            if let Ok(mut f) = File::open(p) {
                let mut hdr = vec![0u8; (base.size_bytes as usize).min(256 * 1024)];
                if let Ok(n) = f.read(&mut hdr) {
                    hdr.truncate(n);
                    image_dims = parse_image_dims(&hdr);
                }
            }
        }
        if ext == "zip" {
            if let Ok(info) = zip_list(path.clone()) {
                zip_entries_count = Some(info.total_entries);
                zip_uncompressed_bytes = Some(info.total_uncompressed);
            }
        }
        if matches!(ext.as_str(), "txt" | "md" | "log" | "rs" | "js" | "ts" | "html" | "css" | "json" | "toml" | "xml" | "py" | "csv" | "ps1") && base.size_bytes <= 2 * 1024 * 1024 {
            if let Ok(bytes) = fs::read(p) {
                let (enc, txt) = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                    ("UTF-8 BOM", String::from_utf8_lossy(&bytes[3..]).to_string())
                } else if std::str::from_utf8(&bytes).is_ok() {
                    ("UTF-8", String::from_utf8_lossy(&bytes).to_string())
                } else {
                    ("ANSI / Mixed", String::from_utf8_lossy(&bytes).to_string())
                };
                text_encoding = enc.into();
                text_line_ending = if txt.contains("\r\n") { "CRLF" } else if txt.contains('\n') { "LF" } else { "—" }.into();
                text_lines = Some(txt.lines().count());
                text_words = Some(txt.split_whitespace().count());
                text_chars = Some(txt.chars().count());
            }
        }
    } else {
        // Folder top-10 files and extension breakdown (bounded scan)
        let mut stack = vec![p.to_path_buf()];
        let mut files_acc: Vec<TopFileItem> = Vec::new();
        let mut ext_map: HashMap<String, (u64, u64)> = HashMap::new();
        let mut visited = 0usize;
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    visited += 1;
                    if visited > 15_000 { break; }
                    let ep = entry.path();
                    if let Ok(meta) = ep.metadata() {
                        if meta.is_dir() {
                            stack.push(ep);
                        } else {
                            let sz = meta.len();
                            let nm = entry.file_name().to_string_lossy().to_string();
                            let ex = ep.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "без расш.".into());
                            let slot = ext_map.entry(ex).or_insert((0, 0));
                            slot.0 += 1;
                            slot.1 = slot.1.saturating_add(sz);
                            files_acc.push(TopFileItem { name: nm, size_bytes: sz });
                        }
                    }
                }
            }
            if visited > 15_000 { break; }
        }
        files_acc.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
        files_acc.truncate(10);
        top_files = files_acc;
        let mut buckets: Vec<ExtBucket> = ext_map
            .into_iter()
            .map(|(ext, (count, size_bytes))| ExtBucket { ext, count, size_bytes })
            .collect();
        buckets.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
        buckets.truncate(10);
        ext_breakdown = buckets;
    }

    Ok(DeepFileProperties {
        base,
        size_on_disk,
        owner,
        ntfs_streams,
        is_readonly: raw_flags & 0x01 != 0,
        is_hidden: raw_flags & 0x02 != 0,
        is_system: raw_flags & 0x04 != 0,
        is_archive: raw_flags & 0x20 != 0,
        is_compressed: raw_flags & 0x800 != 0,
        is_encrypted: raw_flags & 0x4000 != 0,
        drive_root,
        fs_type,
        pe_arch,
        magic_label,
        hex_preview,
        text_lines,
        text_words,
        text_chars,
        text_encoding,
        text_line_ending,
        image_dims,
        zip_entries_count,
        zip_uncompressed_bytes,
        top_files,
        ext_breakdown,
    })
}

#[derive(Debug, Clone, Serialize)]
struct ZipVerifyResult {
    total_entries: usize,
    ok_entries: usize,
    failed_entries: Vec<String>,
    all_ok: bool,
}

#[derive(Debug, Clone, Serialize)]
struct SubtitleFile {
    path: String,
    format: String,
    content: String,
}

#[derive(Debug, Clone, Serialize)]
struct DuplicateGroup {
    hash: String,
    size_bytes: u64,
    paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct DuplicateReport {
    scanned_files: usize,
    groups: Vec<DuplicateGroup>,
    wasted_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct DiffLine {
    line_num: usize,
    left: String,
    right: String,
    kind: String,
}

#[derive(Debug, Clone, Serialize)]
struct FileCompareResult {
    path_a: String,
    path_b: String,
    size_a: u64,
    size_b: u64,
    mod_a: Option<u64>,
    mod_b: Option<u64>,
    sha256_a: String,
    sha256_b: String,
    identical: bool,
    is_text: bool,
    diff_lines: Vec<DiffLine>,
}

#[tauri::command]
fn zip_verify(archive_path: String) -> Result<ZipVerifyResult, String> {
    let f = File::open(archive_path.trim()).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("Ошибка чтения ZIP: {e}"))?;
    let total_entries = archive.len();
    let mut ok_entries = 0usize;
    let mut failed_entries = Vec::new();
    let mut sink = [0u8; 32768];
    for i in 0..total_entries {
        match archive.by_index(i) {
            Ok(mut entry) => {
                let ename = entry.name().to_string();
                let mut err = false;
                loop {
                    match entry.read(&mut sink) {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => { err = true; break; }
                    }
                }
                if err {
                    failed_entries.push(ename);
                } else {
                    ok_entries += 1;
                }
            }
            Err(e) => failed_entries.push(format!("Запись #{i}: {e}")),
        }
    }
    let all_ok = failed_entries.is_empty();
    Ok(ZipVerifyResult { total_entries, ok_entries, failed_entries, all_ok })
}

fn open_tar_reader(path: &Path) -> Result<tar::Archive<Box<dyn Read>>, String> {
    let f = File::open(path).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let reader: Box<dyn Read> = if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Box::new(flate2::read::GzDecoder::new(f))
    } else {
        Box::new(f)
    };
    Ok(tar::Archive::new(reader))
}

#[tauri::command]
fn tar_list(archive_path: String) -> Result<ZipArchiveInfo, String> {
    let p = Path::new(archive_path.trim());
    let file_size_bytes = fs::metadata(p).map_err(|e| format!("Архив недоступен: {e}"))?.len();
    let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| archive_path.clone());
    let mut archive = open_tar_reader(p)?;
    let mut entries = Vec::new();
    let mut total_uncompressed = 0u64;
    let iter = archive.entries().map_err(|e| format!("Ошибка чтения TAR: {e}"))?;
    for item in iter.take(2000) {
        if let Ok(entry) = item {
            let size = entry.header().size().unwrap_or(0);
            let is_dir = entry.header().entry_type().is_dir();
            let ename = entry.path().map(|ep| ep.to_string_lossy().to_string()).unwrap_or_default();
            total_uncompressed = total_uncompressed.saturating_add(size);
            entries.push(ZipEntryInfo {
                name: ename,
                is_dir,
                size_bytes: size,
                compressed_bytes: size,
                ratio_pct: 0.0,
                modified: "—".to_string(),
            });
        }
    }
    let ratio_pct = if total_uncompressed > 0 && file_size_bytes < total_uncompressed {
        ((1.0 - (file_size_bytes as f64 / total_uncompressed as f64)) * 100.0).clamp(0.0, 99.9)
    } else {
        0.0
    };
    Ok(ZipArchiveInfo {
        path: archive_path,
        name,
        file_size_bytes,
        total_entries: entries.len(),
        total_uncompressed,
        total_compressed: file_size_bytes,
        ratio_pct,
        entries,
    })
}

#[tauri::command]
fn tar_extract(archive_path: String, dest_dir: String) -> Result<u32, String> {
    let p = Path::new(archive_path.trim());
    let dst_root = Path::new(dest_dir.trim());
    fs::create_dir_all(dst_root).map_err(|e| format!("Не удалось создать папку назначения: {e}"))?;
    let mut archive = open_tar_reader(p)?;
    let mut extracted = 0u32;
    let iter = archive.entries().map_err(|e| format!("Ошибка чтения TAR: {e}"))?;
    for item in iter {
        let mut entry = item.map_err(|e| format!("Ошибка записи TAR: {e}"))?;
        let rel = entry.path().map_err(|e| format!("Некорректный путь в TAR: {e}"))?.to_path_buf();
        // Path traversal guard
        if rel.is_absolute() || rel.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::Prefix(_))) {
            continue;
        }
        let out_path = dst_root.join(&rel);
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Ошибка создания папки: {e}"))?;
        } else if entry.header().entry_type().is_file() {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Ошибка создания папки: {e}"))?;
            }
            let mut out_f = File::create(&out_path).map_err(|e| format!("Ошибка создания файла: {e}"))?;
            std::io::copy(&mut entry, &mut out_f).map_err(|e| format!("Ошибка распаковки TAR: {e}"))?;
            extracted += 1;
        }
    }
    Ok(extracted)
}

#[tauri::command]
fn set_wallpaper(path: String) -> Result<(), String> {
    win_fs::set_desktop_wallpaper(&path)
}

#[tauri::command]
fn save_base64_file(dest_path: String, data_base64: String) -> Result<String, String> {
    use base64::Engine as _;
    let raw_path = Path::new(dest_path.trim());
    let parent = raw_path.parent().unwrap_or_else(|| Path::new("."));
    let fname = raw_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "converted.png".to_string());
    fs::create_dir_all(parent).map_err(|e| format!("Не удалось создать папку: {e}"))?;
    let target = unique_dest_path(parent, &fname);
    let cleaned = data_base64
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(data_base64.as_str());
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .map_err(|e| format!("Ошибка декодирования base64: {e}"))?;
    fs::write(&target, bytes).map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn find_subtitles_for_video(video_path: String) -> Option<SubtitleFile> {
    let p = Path::new(video_path.trim());
    let stem = p.file_stem()?.to_string_lossy().to_string();
    let parent = p.parent()?;
    for ext in ["vtt", "srt"] {
        let candidate = parent.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            if let Ok(content) = fs::read_to_string(&candidate) {
                return Some(SubtitleFile {
                    path: candidate.to_string_lossy().to_string(),
                    format: ext.to_string(),
                    content,
                });
            }
        }
    }
    None
}

#[tauri::command]
async fn find_duplicates(dir: String, max_files: usize) -> Result<DuplicateReport, String> {
    let cap = max_files.clamp(50, 20_000);
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(dir.trim());
        if !root.is_dir() {
            return Err("Папка не найдена".to_string());
        }
        let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        let mut stack = vec![root];
        let mut scanned_files = 0usize;
        while let Some(cur) = stack.pop() {
            if scanned_files >= cap { break; }
            if let Ok(rd) = fs::read_dir(&cur) {
                for entry in rd.flatten() {
                    if scanned_files >= cap { break; }
                    let p = entry.path();
                    if let Ok(meta) = p.symlink_metadata() {
                        if meta.is_dir() {
                            let nm = entry.file_name().to_string_lossy().to_ascii_lowercase();
                            if !matches!(nm.as_str(), ".git" | "node_modules" | "target" | "$recycle.bin") {
                                stack.push(p);
                            }
                        } else if meta.is_file() {
                            let sz = meta.len();
                            scanned_files += 1;
                            if sz > 0 && sz <= 100 * 1024 * 1024 {
                                by_size.entry(sz).or_default().push(p);
                            }
                        }
                    }
                }
            }
        }
        let mut groups = Vec::new();
        let mut wasted_bytes = 0u64;
        for (sz, paths) in by_size {
            if paths.len() < 2 { continue; }
            let mut by_hash: HashMap<String, Vec<String>> = HashMap::new();
            for p in paths {
                if let Ok(bytes) = fs::read(&p) {
                    let h = sha256_bytes(&bytes);
                    by_hash.entry(h).or_default().push(p.to_string_lossy().to_string());
                }
            }
            for (hash, mut plist) in by_hash {
                if plist.len() >= 2 {
                    plist.sort();
                    wasted_bytes = wasted_bytes.saturating_add(sz * (plist.len() as u64 - 1));
                    groups.push(DuplicateGroup { hash, size_bytes: sz, paths: plist });
                }
            }
        }
        groups.sort_by(|a, b| (b.size_bytes * b.paths.len() as u64).cmp(&(a.size_bytes * a.paths.len() as u64)));
        groups.truncate(150);
        Ok(DuplicateReport { scanned_files, groups, wasted_bytes })
    })
    .await
    .map_err(|e| format!("Ошибка поиска дубликатов: {e}"))?
}

#[tauri::command]
async fn find_empty_folders(dir: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(dir.trim());
        if !root.is_dir() {
            return Err("Папка не найдена".to_string());
        }
        let mut empties = Vec::new();
        let mut stack = vec![root.clone()];
        let mut visited = 0usize;
        while let Some(cur) = stack.pop() {
            if visited >= 15_000 || empties.len() >= 500 { break; }
            visited += 1;
            let Ok(rd) = fs::read_dir(&cur) else { continue; };
            let mut entries = Vec::new();
            for e in rd.flatten() {
                entries.push(e.path());
            }
            if entries.is_empty() && cur != root {
                empties.push(cur.to_string_lossy().to_string());
            } else {
                for ep in entries {
                    if let Ok(meta) = ep.symlink_metadata() {
                        if meta.is_dir() {
                            let nm = ep.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                            if !matches!(nm.as_str(), ".git" | "node_modules" | "$recycle.bin") {
                                stack.push(ep);
                            }
                        }
                    }
                }
            }
        }
        empties.sort();
        Ok(empties)
    })
    .await
    .map_err(|e| format!("Ошибка поиска пустых папок: {e}"))?
}

#[tauri::command]
fn compare_files(path_a: String, path_b: String) -> Result<FileCompareResult, String> {
    let pa = Path::new(path_a.trim());
    let pb = Path::new(path_b.trim());
    let ma = fs::metadata(pa).map_err(|e| format!("Файл A недоступен: {e}"))?;
    let mb = fs::metadata(pb).map_err(|e| format!("Файл B недоступен: {e}"))?;
    if !ma.is_file() || !mb.is_file() {
        return Err("Сравнение доступно только для обычных файлов".to_string());
    }
    let to_unix = |m: &fs::Metadata| {
        m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs())
    };
    let size_a = ma.len();
    let size_b = mb.len();
    let mod_a = to_unix(&ma);
    let mod_b = to_unix(&mb);
    let sha256_a = if size_a <= 200 * 1024 * 1024 {
        fs::read(pa).map(|b| sha256_bytes(&b)).unwrap_or_default()
    } else { String::new() };
    let sha256_b = if size_b <= 200 * 1024 * 1024 {
        fs::read(pb).map(|b| sha256_bytes(&b)).unwrap_or_default()
    } else { String::new() };
    let identical = size_a == size_b && !sha256_a.is_empty() && sha256_a == sha256_b;

    let mut is_text = false;
    let mut diff_lines = Vec::new();
    if size_a <= 512 * 1024 && size_b <= 512 * 1024 {
        if let (Ok(ba), Ok(bb)) = (fs::read(pa), fs::read(pb)) {
            if !ba.contains(&0) && !bb.contains(&0) {
                is_text = true;
                let ta = String::from_utf8_lossy(&ba);
                let tb = String::from_utf8_lossy(&bb);
                let la: Vec<&str> = ta.lines().collect();
                let lb: Vec<&str> = tb.lines().collect();
                let max_l = la.len().max(lb.len()).min(300);
                for i in 0..max_l {
                    let l = la.get(i).copied().unwrap_or("");
                    let r = lb.get(i).copied().unwrap_or("");
                    let kind = if l == r { "same" } else if i >= la.len() { "added" } else if i >= lb.len() { "removed" } else { "changed" };
                    diff_lines.push(DiffLine {
                        line_num: i + 1,
                        left: l.to_string(),
                        right: r.to_string(),
                        kind: kind.to_string(),
                    });
                }
            }
        }
    }

    Ok(FileCompareResult {
        path_a,
        path_b,
        size_a,
        size_b,
        mod_a,
        mod_b,
        sha256_a,
        sha256_b,
        identical,
        is_text,
        diff_lines,
    })
}

fn shared_theme_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite").join("theme.json")
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let txt = fs::read_to_string(shared_theme_path()).ok()?;
    let val: serde_json::Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    fs::write(p, serde_json::json!({ "theme": theme.trim() }).to_string()).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn open_rust_taskbar() -> Result<(), String> {
    let p = Path::new("C:\\rust-taskbar\\src-tauri\\target\\release\\rust-taskbar.exe");
    if p.exists() {
        win_fs::shell_execute("open", &p.to_string_lossy(), None)
    } else {
        Err("rust-taskbar.exe ещё не собран".to_string())
    }
}

#[tauri::command]
fn launch_task_manager() -> Result<(), String> {
    let custom_tm = Path::new("C:\\task-manager\\src-tauri\\target\\release\\task-manager.exe");
    if custom_tm.exists() {
        win_fs::shell_execute("open", &custom_tm.to_string_lossy(), None)
    } else {
        win_fs::shell_execute("open", "taskmgr.exe", None)
    }
}

fn main() {
    let media_srv = media_server::MediaServer::start();
    tauri::Builder::default()
        .manage(Mutex::new(ExplorerState::default()))
        .manage(SearchState::default())
        .manage(media_srv)
        .invoke_handler(tauri::generate_handler![
            get_initial_target,
            get_sidebar_data,
            list_directory,
            get_icons,
            get_thumbnails,
            get_file_preview,
            search_directory,
            cancel_search,
            create_folder,
            create_file,
            rename_item,
            paste_items,
            delete_items,
            open_item,
            open_in_terminal,
            open_native_properties,
            get_file_properties,
            get_deep_properties,
            start_window_drag,
            window_minimize,
            window_toggle_maximize,
            window_close,
            open_new_window,
            move_items,
            duplicate_item,
            batch_rename,
            set_file_attributes,
            set_file_attributes_ext,
            unblock_file,
            compute_sha256,
            compute_all_hashes,
            get_git_branch,
            zip_list,
            zip_create,
            zip_extract,
            zip_verify,
            tar_list,
            tar_extract,
            set_wallpaper,
            save_base64_file,
            find_subtitles_for_video,
            find_duplicates,
            find_empty_folders,
            compare_files,
            register_media_url,
            list_gallery_media,
            open_with_native,
            open_with_app,
            launch_task_manager,
            get_shared_theme,
            set_shared_theme,
            open_rust_taskbar
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-explorer");
}

#[cfg(test)]
mod v7_tests {
    use super::*;

    #[test]
    fn hashes_and_zip_roundtrip() {
        let data = b"hello rust explorer";
        assert_eq!(crc32_bytes(data).len(), 8);
        assert_eq!(md5_bytes(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(sha1_bytes(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let tmp = std::env::temp_dir().join("re_v7_zip_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let src_file = tmp.join("note.txt");
        fs::write(&src_file, b"zip test payload 12345").unwrap();
        let zip_path = tmp.join("test.zip");

        let created = zip_create(
            vec![src_file.to_string_lossy().to_string()],
            zip_path.to_string_lossy().to_string(),
            6,
        )
        .expect("zip_create");
        assert_eq!(created.files_added, 1);

        let listed = zip_list(zip_path.to_string_lossy().to_string()).expect("zip_list");
        assert_eq!(listed.total_entries, 1);
        assert_eq!(listed.entries[0].name, "note.txt");

        let extract_dir = tmp.join("out");
        let count = zip_extract(
            zip_path.to_string_lossy().to_string(),
            extract_dir.to_string_lossy().to_string(),
            None,
        )
        .expect("zip_extract");
        assert_eq!(count, 1);
        assert_eq!(fs::read(extract_dir.join("note.txt")).unwrap(), b"zip test payload 12345");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn search_query_parser_and_wildcard_work() {
        let pq = parse_search_query("ext:png,jpg size:>10k report_*.png");
        assert_eq!(pq.exts, vec!["png", "jpg"]);
        assert_eq!(pq.size_min, Some(10 * 1024));
        assert!(entry_matches_query("report_2026.png", "png", false, 20 * 1024, &pq));
        assert!(!entry_matches_query("report_2026.png", "png", false, 2 * 1024, &pq));
        assert!(!entry_matches_query("report_2026.txt", "txt", false, 20 * 1024, &pq));
        assert!(wildcard_match("foo*bar?.rs", "foo_123_barX.rs"));
        assert!(!wildcard_match("foo*bar?.rs", "foo_123_bar.rs"));
    }

    #[test]
    fn tar_gz_and_duplicates_work() {
        let tmp = std::env::temp_dir().join("re_v9_tar_dup_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let f1 = tmp.join("a.txt");
        let f2 = tmp.join("b.txt");
        fs::write(&f1, b"duplicate content 999").unwrap();
        fs::write(&f2, b"duplicate content 999").unwrap();
        let empty = tmp.join("empty_sub");
        fs::create_dir_all(&empty).unwrap();

        // Build a .tar.gz archive
        let tgz = tmp.join("bundle.tar.gz");
        {
            let file = File::create(&tgz).unwrap();
            let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(enc);
            builder.append_path_with_name(&f1, "a.txt").unwrap();
            let enc = builder.into_inner().unwrap();
            enc.finish().unwrap();
        }
        let info = tar_list(tgz.to_string_lossy().to_string()).expect("tar_list");
        assert_eq!(info.total_entries, 1);
        assert_eq!(info.entries[0].name, "a.txt");

        let out_dir = tmp.join("tar_out");
        let cnt = tar_extract(tgz.to_string_lossy().to_string(), out_dir.to_string_lossy().to_string()).expect("tar_extract");
        assert_eq!(cnt, 1);
        assert_eq!(fs::read(out_dir.join("a.txt")).unwrap(), b"duplicate content 999");

        // Verify compare_files
        let cmp = compare_files(f1.to_string_lossy().to_string(), f2.to_string_lossy().to_string()).expect("compare");
        assert!(cmp.identical);
        assert!(cmp.is_text);

        // Verify async duplicate & empty folder finders
        let dups = tauri::async_runtime::block_on(find_duplicates(tmp.to_string_lossy().to_string(), 500)).expect("dups");
        assert!(!dups.groups.is_empty());
        let empties = tauri::async_runtime::block_on(find_empty_folders(tmp.to_string_lossy().to_string())).expect("empties");
        assert!(empties.iter().any(|p| p.ends_with("empty_sub")));

        let _ = fs::remove_dir_all(&tmp);
    }
}
