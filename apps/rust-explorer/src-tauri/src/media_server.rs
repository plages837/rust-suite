use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone)]
pub struct MediaServer {
    port: u16,
    next_id: Arc<AtomicU64>,
    registry: Arc<Mutex<HashMap<String, PathBuf>>>,
}

impl MediaServer {
    pub fn start() -> Self {
        let registry: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::new(Mutex::new(HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind media server");
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let reg_clone = Arc::clone(&registry);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let reg = Arc::clone(&reg_clone);
                thread::spawn(move || {
                    let _ = handle_connection(stream, &reg);
                });
            }
        });

        Self {
            port,
            next_id: Arc::new(AtomicU64::new(1)),
            registry,
        }
    }

    pub fn register(&self, path: PathBuf) -> String {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let token = format!("{id:x}");
        if let Ok(mut map) = self.registry.lock() {
            // Keep registry bounded
            if map.len() > 256 {
                map.clear();
            }
            map.insert(token.clone(), path);
        }
        format!("http://127.0.0.1:{}/media/{}", self.port, token)
    }
}

fn mime_for_path(p: &PathBuf) -> &'static str {
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start_s.is_empty() {
        let suffix = end_s.parse::<u64>().ok()?.min(total);
        return Some((total.saturating_sub(suffix), total - 1));
    }
    let start = start_s.parse::<u64>().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn handle_connection(mut stream: TcpStream, registry: &Arc<Mutex<HashMap<String, PathBuf>>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let uri = parts.next().unwrap_or("");

    let mut range_hdr: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_hdr = Some(v.trim().to_string());
            }
        }
    }

    if method == "OPTIONS" {
        write!(
            stream,
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n"
        )?;
        return Ok(());
    }

    let token = match uri.strip_prefix("/media/") {
        Some(t) => t.split('?').next().unwrap_or(""),
        None => {
            write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
            return Ok(());
        }
    };

    let path = match registry.lock().ok().and_then(|m| m.get(token).cloned()) {
        Some(p) => p,
        None => {
            write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
            return Ok(());
        }
    };

    let mut file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => {
            write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
            return Ok(());
        }
    };
    let total = file.metadata()?.len();
    let mime = mime_for_path(&path);

    if let Some(ref rh) = range_hdr {
        if let Some((start, end)) = parse_range(rh, total) {
            let len = end - start + 1;
            write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
            )?;
            if method != "HEAD" {
                file.seek(SeekFrom::Start(start))?;
                let mut remaining = len;
                let mut buf = [0u8; 65536];
                while remaining > 0 {
                    let to_read = remaining.min(buf.len() as u64) as usize;
                    let n = file.read(&mut buf[..to_read])?;
                    if n == 0 {
                        break;
                    }
                    stream.write_all(&buf[..n])?;
                    remaining -= n as u64;
                }
            }
            return Ok(());
        }
    }

    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )?;
    if method != "HEAD" {
        let mut buf = [0u8; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            if stream.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    }
    Ok(())
}
