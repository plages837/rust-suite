use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceToolResult {
    pub ok: bool,
    pub output: String,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BrowserLink {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserPageSnapshot {
    pub url: String,
    pub title: String,
    pub text: String,
    pub links: Vec<BrowserLink>,
    pub status_code: u16,
    pub elapsed_ms: u128,
}

fn resolve_path(workspace: &str, raw: &str, must_stay_inside: bool) -> Result<PathBuf, String> {
    let ws_root = PathBuf::from(workspace.trim());
    let candidate = {
        let p = Path::new(raw.trim());
        if p.is_absolute() {
            p.to_path_buf()
        } else if raw.trim().is_empty() || raw.trim() == "." {
            ws_root.clone()
        } else {
            ws_root.join(p)
        }
    };

    if must_stay_inside && ws_root.is_dir() {
        let norm_ws = fs::canonicalize(&ws_root).unwrap_or(ws_root.clone());
        let check_target = if candidate.exists() {
            fs::canonicalize(&candidate).unwrap_or(candidate.clone())
        } else if let Some(parent) = candidate.parent() {
            let norm_parent = if parent.exists() {
                fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
            } else {
                parent.to_path_buf()
            };
            if let Some(name) = candidate.file_name() {
                norm_parent.join(name)
            } else {
                candidate.clone()
            }
        } else {
            candidate.clone()
        };
        if !check_target.starts_with(&norm_ws) && !candidate.starts_with(&ws_root) {
            return Err(format!("Путь вне рабочей папки запрещён: {}", candidate.display()));
        }
    }
    Ok(candidate)
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} ГБ", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} Б")
    }
}

pub fn list_dir_nodes(dir: &str) -> Result<Vec<DirNode>, String> {
    let root = Path::new(dir.trim());
    if !root.is_dir() {
        return Err(format!("Папка не найдена: {dir}"));
    }
    let rd = fs::read_dir(root).map_err(|e| format!("Ошибка чтения папки: {e}"))?;
    let mut nodes = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or_else(|| p.is_dir());
        let size_bytes = if is_dir { 0 } else { meta.map(|m| m.len()).unwrap_or(0) };
        nodes.push(DirNode {
            name,
            path: p.to_string_lossy().to_string(),
            is_dir,
            size_bytes,
        });
        if nodes.len() >= 300 {
            break;
        }
    }
    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(nodes)
}

pub fn tool_list_dir(workspace: &str, rel_path: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let target = match resolve_path(workspace, rel_path, false) {
        Ok(p) => p,
        Err(e) => return WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    };
    match list_dir_nodes(&target.to_string_lossy()) {
        Ok(nodes) => {
            if nodes.is_empty() {
                return WorkspaceToolResult { ok: true, output: "(папка пуста)".to_string(), elapsed_ms: t0.elapsed().as_millis() };
            }
            let lines: Vec<String> = nodes
                .iter()
                .map(|n| {
                    if n.is_dir {
                        format!("[DIR]  {}/", n.name)
                    } else {
                        format!("[FILE] {:<38} {}", n.name, fmt_size(n.size_bytes))
                    }
                })
                .collect();
            WorkspaceToolResult {
                ok: true,
                output: format!("{} ({} эл.):\n{}", target.display(), nodes.len(), lines.join("\n")),
                elapsed_ms: t0.elapsed().as_millis(),
            }
        }
        Err(e) => WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    }
}

pub fn tool_read_file(workspace: &str, path: &str, start_line: Option<usize>, end_line: Option<usize>) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let target = match resolve_path(workspace, path, false) {
        Ok(p) => p,
        Err(e) => return WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    };
    let bytes = match fs::read(&target) {
        Ok(b) => b,
        Err(e) => return WorkspaceToolResult { ok: false, output: format!("Ошибка чтения файла: {e}"), elapsed_ms: t0.elapsed().as_millis() },
    };
    let slice = if bytes.len() > 64 * 1024 { &bytes[..64 * 1024] } else { &bytes[..] };
    let text = String::from_utf8_lossy(slice);
    let all_lines: Vec<&str> = text.lines().collect();
    let start = start_line.unwrap_or(1).max(1);
    let end = end_line.unwrap_or(start + 399).min(all_lines.len()).min(start + 399);
    if start > all_lines.len() && !all_lines.is_empty() {
        return WorkspaceToolResult {
            ok: true,
            output: format!("(файл содержит {} строк; запрошено с {})", all_lines.len(), start),
            elapsed_ms: t0.elapsed().as_millis(),
        };
    }
    let mut out = Vec::new();
    for (idx, line) in all_lines.iter().enumerate() {
        let ln = idx + 1;
        if ln >= start && ln <= end {
            out.push(format!("{ln:>4} | {line}"));
        }
    }
    let note = if bytes.len() > 64 * 1024 || end < all_lines.len() {
        format!("\n... (показано {start}–{end} из {} строк)", all_lines.len())
    } else {
        String::new()
    };
    WorkspaceToolResult {
        ok: true,
        output: format!("{}{note}", out.join("\n")),
        elapsed_ms: t0.elapsed().as_millis(),
    }
}

pub fn tool_write_file(workspace: &str, path: &str, content: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let target = match resolve_path(workspace, path, true) {
        Ok(p) => p,
        Err(e) => return WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    };
    if let Some(parent) = target.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return WorkspaceToolResult { ok: false, output: format!("Не удалось создать папку: {e}"), elapsed_ms: t0.elapsed().as_millis() };
        }
    }
    match fs::write(&target, content) {
        Ok(()) => WorkspaceToolResult {
            ok: true,
            output: format!("Файл записан: {} ({} байт)", target.display(), content.len()),
            elapsed_ms: t0.elapsed().as_millis(),
        },
        Err(e) => WorkspaceToolResult { ok: false, output: format!("Ошибка записи: {e}"), elapsed_ms: t0.elapsed().as_millis() },
    }
}

pub fn tool_edit_file(workspace: &str, path: &str, target_text: &str, replacement: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let target = match resolve_path(workspace, path, true) {
        Ok(p) => p,
        Err(e) => return WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    };
    let existing = match fs::read_to_string(&target) {
        Ok(s) => s,
        Err(e) => return WorkspaceToolResult { ok: false, output: format!("Ошибка чтения: {e}"), elapsed_ms: t0.elapsed().as_millis() },
    };
    let count = existing.matches(target_text).count();
    if count == 0 {
        return WorkspaceToolResult {
            ok: false,
            output: "Искомый фрагмент не найден в файле (проверьте точные пробелы и переносы строк)".to_string(),
            elapsed_ms: t0.elapsed().as_millis(),
        };
    }
    let updated = existing.replace(target_text, replacement);
    match fs::write(&target, updated) {
        Ok(()) => WorkspaceToolResult {
            ok: true,
            output: format!("Заменено вхождений: {count} в {}", target.display()),
            elapsed_ms: t0.elapsed().as_millis(),
        },
        Err(e) => WorkspaceToolResult { ok: false, output: format!("Ошибка записи: {e}"), elapsed_ms: t0.elapsed().as_millis() },
    }
}

pub fn tool_search_text(workspace: &str, pattern: &str, rel_path: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let needle = pattern.trim().to_lowercase();
    if needle.is_empty() {
        return WorkspaceToolResult { ok: false, output: "Пустой поисковый запрос".to_string(), elapsed_ms: t0.elapsed().as_millis() };
    }
    let root = match resolve_path(workspace, rel_path, false) {
        Ok(p) => p,
        Err(e) => return WorkspaceToolResult { ok: false, output: e, elapsed_ms: t0.elapsed().as_millis() },
    };
    let mut stack = vec![root.clone()];
    let mut hits = Vec::new();
    let mut scanned = 0usize;
    while let Some(dir) = stack.pop() {
        if hits.len() >= 80 || scanned > 4000 { break; }
        let Ok(rd) = fs::read_dir(&dir) else { continue; };
        for entry in rd.flatten() {
            if hits.len() >= 80 || scanned > 4000 { break; }
            let p = entry.path();
            let nm = entry.file_name().to_string_lossy().to_string();
            let low = nm.to_ascii_lowercase();
            if p.is_dir() {
                if !matches!(low.as_str(), ".git" | "node_modules" | "target" | "dist" | "build") {
                    stack.push(p);
                }
                continue;
            }
            scanned += 1;
            let Ok(meta) = entry.metadata() else { continue; };
            if meta.len() > 2 * 1024 * 1024 { continue; }
            let Ok(bytes) = fs::read(&p) else { continue; };
            if bytes.contains(&0) { continue; }
            let text = String::from_utf8_lossy(&bytes);
            let rel = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy();
            for (idx, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    let snippet: String = line.trim().chars().take(140).collect();
                    hits.push(format!("{rel}:{}: {snippet}", idx + 1));
                    if hits.len() >= 80 { break; }
                }
            }
        }
    }
    let output = if hits.is_empty() {
        format!("Совпадений не найдено (проверено файлов: {scanned})")
    } else {
        format!("Найдено {} (проверено файлов: {scanned}):\n{}", hits.len(), hits.join("\n"))
    };
    WorkspaceToolResult { ok: true, output, elapsed_ms: t0.elapsed().as_millis() }
}

pub fn build_tree_string(workspace: &str, max_depth: u8) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let root = Path::new(workspace.trim());
    if !root.is_dir() {
        return WorkspaceToolResult { ok: false, output: "Рабочая папка не найдена".to_string(), elapsed_ms: t0.elapsed().as_millis() };
    }
    let mut lines = vec![format!("{}/", root.display())];
    fn walk(dir: &Path, prefix: &str, depth: u8, max_depth: u8, lines: &mut Vec<String>) {
        if depth > max_depth || lines.len() >= 180 { return; }
        let Ok(rd) = fs::read_dir(dir) else { return; };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| (!e.path().is_dir(), e.file_name().to_string_lossy().to_lowercase()));
        for e in entries.into_iter().take(60) {
            if lines.len() >= 180 { break; }
            let nm = e.file_name().to_string_lossy().to_string();
            let low = nm.to_ascii_lowercase();
            let is_dir = e.path().is_dir();
            if is_dir && matches!(low.as_str(), ".git" | "node_modules" | "target") {
                lines.push(format!("{prefix}├─ {nm}/ (пропущено)"));
                continue;
            }
            if is_dir {
                lines.push(format!("{prefix}├─ {nm}/"));
                walk(&e.path(), &format!("{prefix}│  "), depth + 1, max_depth, lines);
            } else {
                lines.push(format!("{prefix}├─ {nm}"));
            }
        }
    }
    walk(root, "", 0, max_depth, &mut lines);
    WorkspaceToolResult { ok: true, output: lines.join("\n"), elapsed_ms: t0.elapsed().as_millis() }
}

/* ================= SAFE HTML / BROWSER HELPERS ================= */

pub fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            if semi <= 12 {
                let ent = &after[..semi];
                let decoded: Option<char> = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "mdash" => Some('—'),
                    "ndash" => Some('–'),
                    "laquo" => Some('«'),
                    "raquo" => Some('»'),
                    "hellip" => Some('…'),
                    "copy" => Some('©'),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn strip_tag_block(html: &str, open_prefix: &str, close_tag: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut cur = html;
    let open_low = open_prefix.to_ascii_lowercase();
    let close_low = close_tag.to_ascii_lowercase();
    loop {
        let cur_low = cur.to_ascii_lowercase();
        let Some(pos) = cur_low.find(&open_low) else {
            result.push_str(cur);
            break;
        };
        result.push_str(&cur[..pos]);
        let after = &cur[pos..];
        let after_low = after.to_ascii_lowercase();
        if let Some(end_pos) = after_low.find(&close_low) {
            cur = &after[end_pos + close_low.len()..];
        } else {
            break;
        }
    }
    result
}

pub fn extract_html_title(html: &str) -> String {
    let low = html.to_ascii_lowercase();
    let Some(start_tag) = low.find("<title") else {
        return String::new();
    };
    let rest = &html[start_tag..];
    let Some(gt) = rest.find('>') else {
        return String::new();
    };
    let inner = &rest[gt + 1..];
    let inner_low = inner.to_ascii_lowercase();
    let Some(end) = inner_low.find("</title>") else {
        return String::new();
    };
    decode_html_entities(inner[..end].trim())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn html_to_readable_text(html: &str, max_chars: usize) -> String {
    let mut s = strip_tag_block(html, "<!--", "-->");
    s = strip_tag_block(&s, "<script", "</script>");
    s = strip_tag_block(&s, "<style", "</style>");
    s = strip_tag_block(&s, "<noscript", "</noscript>");
    s = strip_tag_block(&s, "<svg", "</svg>");

    let mut out = String::with_capacity(s.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in s.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("br")
                    || t.starts_with("/p")
                    || t.starts_with("/div")
                    || t.starts_with("/li")
                    || t.starts_with("/tr")
                    || t.starts_with("/h1")
                    || t.starts_with("/h2")
                    || t.starts_with("/h3")
                    || t.starts_with("/h4")
                    || t.starts_with("/h5")
                    || t.starts_with("/h6")
                    || t.starts_with("/section")
                    || t.starts_with("/article")
                    || t.starts_with("li ")
                    || t == "li"
                {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                } else if t.starts_with("/td") || t.starts_with("/th") {
                    out.push(' ');
                }
            } else if tag_buf.len() < 40 {
                tag_buf.push(ch);
            }
            continue;
        }
        out.push(ch);
    }

    let decoded = decode_html_entities(&out);
    let mut clean_lines = Vec::new();
    let mut total_chars = 0usize;
    for raw_line in decoded.lines() {
        let line = raw_line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            continue;
        }
        total_chars += line.chars().count() + 1;
        clean_lines.push(line);
        if total_chars >= max_chars {
            break;
        }
    }
    let mut joined = clean_lines.join("\n");
    if joined.chars().count() > max_chars {
        joined = joined.chars().take(max_chars).collect::<String>();
        joined.push_str("\n… (текст сокращён)");
    }
    joined
}

fn extract_attr(tag: &str, attr_name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let needle = format!("{attr_name}=");
    let pos = low.find(&needle)?;
    let after = tag[pos + needle.len()..].trim_start();
    if let Some(rest) = after.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    } else if let Some(rest) = after.strip_prefix('\'') {
        let end = rest.find('\'')?;
        Some(rest[..end].to_string())
    } else {
        let end = after.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(after.len());
        Some(after[..end].to_string())
    }
}

pub fn extract_html_links(html: &str, base_url: &str, max_links: usize) -> Vec<BrowserLink> {
    let base = reqwest::Url::parse(base_url).ok();
    let mut links = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut cur = html;
    while links.len() < max_links {
        let low = cur.to_ascii_lowercase();
        let Some(pos) = low.find("<a ") else { break; };
        let after = &cur[pos..];
        let Some(gt) = after.find('>') else { break; };
        let open_tag = &after[..gt + 1];
        let inner_start = &after[gt + 1..];
        let inner_low = inner_start.to_ascii_lowercase();
        let Some(close_pos) = inner_low.find("</a>") else { break; };
        let inner_raw = &inner_start[..close_pos];
        cur = &inner_start[close_pos + 4..];

        let Some(raw_href) = extract_attr(open_tag, "href") else { continue; };
        let href_dec = decode_html_entities(raw_href.trim());
        if href_dec.is_empty()
            || href_dec.starts_with('#')
            || href_dec.starts_with("javascript:")
            || href_dec.starts_with("mailto:")
        {
            continue;
        }
        let resolved = if href_dec.starts_with("http://") || href_dec.starts_with("https://") {
            href_dec
        } else if let Some(ref b) = base {
            match b.join(&href_dec) {
                Ok(u) => u.to_string(),
                Err(_) => continue,
            }
        } else {
            continue;
        };
        if !seen.insert(resolved.clone()) {
            continue;
        }
        let label = html_to_readable_text(inner_raw, 100).replace('\n', " ");
        let text = if label.trim().is_empty() { resolved.clone() } else { label.trim().to_string() };
        links.push(BrowserLink { text, href: resolved });
    }
    links
}

fn unwrap_ddg_href(raw_href: &str) -> String {
    let decoded = decode_html_entities(raw_href.trim());
    if let Some(pos) = decoded.find("uddg=") {
        let rest = &decoded[pos + 5..];
        let end = rest.find('&').unwrap_or(rest.len());
        return percent_decode(&rest[..end]);
    }
    if decoded.starts_with("//") {
        format!("https:{decoded}")
    } else {
        decoded
    }
}

pub fn parse_duckduckgo_results(html: &str, max_results: usize) -> Vec<(String, String, String)> {
    let mut results = Vec::new();
    let mut cur = html;
    while results.len() < max_results {
        let Some(marker) = cur.find("result__a") else { break; };
        let back_slice = &cur[..marker];
        let Some(a_start) = back_slice.rfind("<a ") else {
            cur = &cur[marker + 9..];
            continue;
        };
        let after_a = &cur[a_start..];
        let Some(gt) = after_a.find('>') else { break; };
        let open_tag = &after_a[..gt + 1];
        let body = &after_a[gt + 1..];
        let body_low = body.to_ascii_lowercase();
        let Some(close_a) = body_low.find("</a>") else { break; };
        let title_raw = &body[..close_a];
        let after_close = &body[close_a + 4..];

        let title = html_to_readable_text(title_raw, 160).replace('\n', " ");
        let href = extract_attr(open_tag, "href")
            .map(|h| unwrap_ddg_href(&h))
            .unwrap_or_default();

        // Look ahead for result__snippet before next result__a
        let next_boundary = after_close.find("result__a").unwrap_or(after_close.len());
        let chunk = &after_close[..next_boundary];
        let snippet = if let Some(sp) = chunk.find("result__snippet") {
            let s_after = &chunk[sp..];
            if let Some(sgt) = s_after.find('>') {
                let s_inner = &s_after[sgt + 1..];
                let s_end = s_inner
                    .to_ascii_lowercase()
                    .find("</a>")
                    .or_else(|| s_inner.to_ascii_lowercase().find("</div>"))
                    .unwrap_or(s_inner.len().min(600));
                html_to_readable_text(&s_inner[..s_end], 280).replace('\n', " ")
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        if !title.is_empty() && (href.starts_with("http://") || href.starts_with("https://")) {
            results.push((title, href, snippet));
        }
        cur = after_close;
    }
    results
}

fn normalize_browser_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Пустой URL.".to_string());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("localhost") || trimmed.starts_with("127.0.0.1") {
        format!("http://{trimmed}")
    } else if trimmed.contains('.') && !trimmed.contains(' ') {
        format!("https://{trimmed}")
    } else {
        return Err(format!("Некорректный URL: «{trimmed}»"));
    };
    let parsed = reqwest::Url::parse(&with_scheme)
        .map_err(|e| format!("Некорректный URL «{with_scheme}»: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed.to_string()),
        other => Err(format!("Неподдерживаемый протокол «{other}://»")),
    }
}

pub async fn tool_browser_fetch(http: &reqwest::Client, raw_url: &str) -> Result<BrowserPageSnapshot, String> {
    let t0 = Instant::now();
    let url = normalize_browser_url(raw_url)?;
    let resp = http
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36",
        )
        .header("Accept", "text/html,application/xhtml+xml,text/plain,application/json;q=0.9,*/*;q=0.8")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Не удалось открыть {url}: {e}"))?;

    let status_code = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа от {final_url}: {e}"))?;

    let (title, text, links) = if content_type.contains("json") || content_type.contains("text/plain") {
        let clipped: String = body.chars().take(8000).collect();
        (final_url.clone(), clipped, Vec::new())
    } else {
        let t = extract_html_title(&body);
        let title = if t.is_empty() { final_url.clone() } else { t };
        let txt = html_to_readable_text(&body, 7500);
        let lks = extract_html_links(&body, &final_url, 18);
        (title, txt, lks)
    };

    Ok(BrowserPageSnapshot {
        url: final_url,
        title,
        text,
        links,
        status_code,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

pub async fn tool_browser_search(http: &reqwest::Client, query: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let q = query.trim();
    if q.is_empty() {
        return WorkspaceToolResult {
            ok: false,
            output: "Пустой поисковый запрос.".to_string(),
            elapsed_ms: 0,
        };
    }
    let url = format!("https://html.duckduckgo.com/html/?q={}", url_encode_component(q));
    let resp = match http
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36",
        )
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return WorkspaceToolResult {
                ok: false,
                output: format!("Ошибка веб-поиска: {e}"),
                elapsed_ms: t0.elapsed().as_millis(),
            };
        }
    };
    let html = match resp.text().await {
        Ok(h) => h,
        Err(e) => {
            return WorkspaceToolResult {
                ok: false,
                output: format!("Ошибка чтения результатов поиска: {e}"),
                elapsed_ms: t0.elapsed().as_millis(),
            };
        }
    };
    let items = parse_duckduckgo_results(&html, 8);
    if items.is_empty() {
        return WorkspaceToolResult {
            ok: false,
            output: format!("По запросу «{q}» ничего не найдено (либо DuckDuckGo временно ограничил HTML-выдачу)."),
            elapsed_ms: t0.elapsed().as_millis(),
        };
    }
    let mut lines = vec![format!("Результаты поиска «{q}» ({}):", items.len())];
    for (idx, (title, href, snippet)) in items.into_iter().enumerate() {
        lines.push(format!("\n{}. {}\n   {}", idx + 1, title, href));
        if !snippet.is_empty() {
            lines.push(format!("   {snippet}"));
        }
    }
    WorkspaceToolResult {
        ok: true,
        output: lines.join("\n"),
        elapsed_ms: t0.elapsed().as_millis(),
    }
}

pub fn format_page_snapshot(snap: &BrowserPageSnapshot) -> String {
    let mut out = format!(
        "Страница: {}\nURL: {}\nСтатус: HTTP {} · {} мс\n\n{}",
        snap.title, snap.url, snap.status_code, snap.elapsed_ms, snap.text
    );
    if !snap.links.is_empty() {
        out.push_str("\n\nСсылки:");
        for lk in snap.links.iter().take(10) {
            out.push_str(&format!("\n- {} -> {}", lk.text, lk.href));
        }
    }
    out
}

pub async fn tool_run_command(workspace: &str, command: &str) -> WorkspaceToolResult {
    let t0 = Instant::now();
    let cmd_str = command.trim();
    if cmd_str.is_empty() {
        return WorkspaceToolResult { ok: false, output: "Пустая команда".to_string(), elapsed_ms: 0 };
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.arg("-NoProfile").arg("-NonInteractive").arg("-Command").arg(cmd_str);
    if Path::new(workspace.trim()).is_dir() {
        cmd.current_dir(workspace.trim());
    }
    match tokio::time::timeout(Duration::from_secs(25), cmd.output()).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let mut combined = String::new();
            if !stdout.trim().is_empty() { combined.push_str(stdout.trim_end()); }
            if !stderr.trim().is_empty() {
                if !combined.is_empty() { combined.push_str("\n--- stderr ---\n"); }
                combined.push_str(stderr.trim_end());
            }
            if combined.len() > 32 * 1024 {
                combined.truncate(32 * 1024);
                combined.push_str("\n... (вывод обрезан до 32 КБ)");
            }
            if combined.is_empty() {
                combined = format!("(готово, код {})", out.status.code().unwrap_or(0));
            }
            WorkspaceToolResult {
                ok: out.status.success(),
                output: combined,
                elapsed_ms: t0.elapsed().as_millis(),
            }
        }
        Ok(Err(e)) => WorkspaceToolResult {
            ok: false,
            output: format!("Ошибка запуска PowerShell: {e}"),
            elapsed_ms: t0.elapsed().as_millis(),
        },
        Err(_) => WorkspaceToolResult {
            ok: false,
            output: "Команда превысила таймаут (25 с) и была остановлена.".to_string(),
            elapsed_ms: t0.elapsed().as_millis(),
        },
    }
}

pub async fn dispatch_tool(
    http: &reqwest::Client,
    workspace: &str,
    name: &str,
    args: &Value,
) -> WorkspaceToolResult {
    match name {
        "list_dir" => tool_list_dir(workspace, args.get("path").and_then(|v| v.as_str()).unwrap_or(".")),
        "read_file" => tool_read_file(
            workspace,
            args.get("path").and_then(|v| v.as_str()).unwrap_or(""),
            args.get("start_line").and_then(|v| v.as_u64()).map(|n| n as usize),
            args.get("end_line").and_then(|v| v.as_u64()).map(|n| n as usize),
        ),
        "write_file" => tool_write_file(
            workspace,
            args.get("path").and_then(|v| v.as_str()).unwrap_or(""),
            args.get("content").and_then(|v| v.as_str()).unwrap_or(""),
        ),
        "edit_file" => tool_edit_file(
            workspace,
            args.get("path").and_then(|v| v.as_str()).unwrap_or(""),
            args.get("target").and_then(|v| v.as_str()).unwrap_or(""),
            args.get("replacement").and_then(|v| v.as_str()).unwrap_or(""),
        ),
        "search_text" => tool_search_text(
            workspace,
            args.get("pattern").and_then(|v| v.as_str()).unwrap_or(""),
            args.get("path").and_then(|v| v.as_str()).unwrap_or("."),
        ),
        "run_command" => tool_run_command(workspace, args.get("command").and_then(|v| v.as_str()).unwrap_or("")).await,
        "browser_search" => {
            tool_browser_search(http, args.get("query").and_then(|v| v.as_str()).unwrap_or("")).await
        }
        "browser_fetch" | "browser_open" => {
            let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
            match tool_browser_fetch(http, url).await {
                Ok(snap) => WorkspaceToolResult {
                    ok: snap.status_code < 400,
                    output: format_page_snapshot(&snap),
                    elapsed_ms: snap.elapsed_ms,
                },
                Err(e) => WorkspaceToolResult { ok: false, output: e, elapsed_ms: 0 },
            }
        }
        other => WorkspaceToolResult { ok: false, output: format!("Неизвестный инструмент: {other}"), elapsed_ms: 0 },
    }
}

pub fn tool_definitions_json() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "list_dir",
                "description": "Показать список файлов и папок в указанном каталоге рабочей области.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "Относительный или абсолютный путь" } },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Прочитать текстовый файл с нумерацией строк.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "start_line": { "type": "integer" },
                        "end_line": { "type": "integer" }
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Создать или полностью перезаписать файл внутри рабочей папки.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Заменить точный фрагмент текста в файле внутри рабочей папки.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "target": { "type": "string" },
                        "replacement": { "type": "string" }
                    },
                    "required": ["path", "target", "replacement"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "search_text",
                "description": "Быстрый рекурсивный поиск текста по файлам проекта.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "pattern": { "type": "string" },
                        "path": { "type": "string" }
                    },
                    "required": ["pattern"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "Выполнить команду PowerShell в рабочей папке (таймаут 25 с).",
                "parameters": {
                    "type": "object",
                    "properties": { "command": { "type": "string" } },
                    "required": ["command"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "browser_search",
                "description": "Выполнить поиск в интернете через DuckDuckGo и вернуть список заголовков, URL и описаний.",
                "parameters": {
                    "type": "object",
                    "properties": { "query": { "type": "string", "description": "Поисковый запрос" } },
                    "required": ["query"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "browser_fetch",
                "description": "Загрузить веб-страницу по URL, извлечь читаемый текст и список ссылок.",
                "parameters": {
                    "type": "object",
                    "properties": { "url": { "type": "string", "description": "Полный HTTP/HTTPS URL" } },
                    "required": ["url"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "browser_open",
                "description": "Открыть URL во встроенной панели Браузер и прочитать краткое содержимое страницы.",
                "parameters": {
                    "type": "object",
                    "properties": { "url": { "type": "string", "description": "URL страницы" } },
                    "required": ["url"]
                }
            }
        }
    ])
}

pub async fn execute_slash_command(
    http: &reqwest::Client,
    workspace: &str,
    raw: &str,
) -> (String, WorkspaceToolResult) {
    let trimmed = raw.trim();
    let (cmd, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((c, r)) => (c.to_lowercase(), r.trim()),
        None => (trimmed.to_lowercase(), ""),
    };
    match cmd.as_str() {
        "/ls" | "/dir" => ("list_dir".to_string(), tool_list_dir(workspace, if rest.is_empty() { "." } else { rest })),
        "/read" | "/cat" => ("read_file".to_string(), tool_read_file(workspace, rest, Some(1), Some(200))),
        "/grep" | "/search" => ("search_text".to_string(), tool_search_text(workspace, rest, ".")),
        "/tree" => ("tree".to_string(), build_tree_string(workspace, 2)),
        "/run" | "/sh" => ("run_command".to_string(), tool_run_command(workspace, rest).await),
        "/web" => {
            if rest.is_empty() {
                (
                    "browser_fetch".to_string(),
                    WorkspaceToolResult { ok: false, output: "Укажите URL: /web https://example.com".to_string(), elapsed_ms: 0 },
                )
            } else {
                match tool_browser_fetch(http, rest).await {
                    Ok(snap) => (
                        "browser_fetch".to_string(),
                        WorkspaceToolResult {
                            ok: snap.status_code < 400,
                            output: format_page_snapshot(&snap),
                            elapsed_ms: snap.elapsed_ms,
                        },
                    ),
                    Err(e) => ("browser_fetch".to_string(), WorkspaceToolResult { ok: false, output: e, elapsed_ms: 0 }),
                }
            }
        }
        "/browse" => {
            if rest.is_empty() {
                (
                    "browser_search".to_string(),
                    WorkspaceToolResult { ok: false, output: "Укажите запрос или URL: /browse rust tauri".to_string(), elapsed_ms: 0 },
                )
            } else if rest.starts_with("http://") || rest.starts_with("https://") {
                match tool_browser_fetch(http, rest).await {
                    Ok(snap) => (
                        "browser_open".to_string(),
                        WorkspaceToolResult {
                            ok: snap.status_code < 400,
                            output: format_page_snapshot(&snap),
                            elapsed_ms: snap.elapsed_ms,
                        },
                    ),
                    Err(e) => ("browser_open".to_string(), WorkspaceToolResult { ok: false, output: e, elapsed_ms: 0 }),
                }
            } else {
                ("browser_search".to_string(), tool_browser_search(http, rest).await)
            }
        }
        "/sys" => {
            let ps = "$os = Get-CimInstance Win32_OperatingSystem; $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1; $ramTot = [math]::Round($os.TotalVisibleMemorySize/1MB,1); $ramFree = [math]::Round($os.FreePhysicalMemory/1MB,1); Write-Output \"OS: $($os.Caption)\"; Write-Output \"CPU: $($cpu.Name.Trim()) ($($cpu.NumberOfLogicalProcessors) потоков)\"; Write-Output \"RAM: $([math]::Round($ramTot-$ramFree,1)) / $ramTot ГБ\"; Write-Output \"User: $env:USERNAME @ $env:COMPUTERNAME\"";
            ("system_info".to_string(), tool_run_command(workspace, ps).await)
        }
        "/help" => (
            "help".to_string(),
            WorkspaceToolResult {
                ok: true,
                output: "Доступные локальные команды:\n\
                         /ls [путь]         — список файлов и папок\n\
                         /tree              — дерево проекта (2 уровня)\n\
                         /read <файл>       — прочитать файл с номерами строк\n\
                         /grep <текст>      — быстрый поиск по файлам\n\
                         /run <powershell>  — выполнить команду PowerShell\n\
                         /web <url>         — загрузить и прочитать веб-страницу\n\
                         /browse <запрос>   — поиск в интернете или открыть URL в браузере\n\
                         /sys               — сводка CPU, RAM и ОС\n\
                         /help              — эта справка"
                    .to_string(),
                elapsed_ms: 0,
            },
        ),
        _ => (
            "unknown".to_string(),
            WorkspaceToolResult {
                ok: false,
                output: format!("Неизвестная slash-команда: {cmd}. Введите /help для списка команд."),
                elapsed_ms: 0,
            },
        ),
    }
}
