use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Mutex;

use crate::win_ctrl;

pub const APK_PATH: &str = "C:\\rust-remote-android\\app\\build\\outputs\\apk\\debug\\app-debug.apk";
pub const DISCOVERY_PORT: u16 = 8766;
const MOBILE_HTML: &str = include_str!("mobile_ui.html");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteLogEntry {
    pub time: String,
    pub client_ip: String,
    pub action: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Default, Clone, Copy)]
pub struct CpuSampler {
    prev: Option<win_ctrl::RawSystemTimes>,
}

impl CpuSampler {
    pub fn sample(&mut self, curr: win_ctrl::RawSystemTimes) -> f64 {
        let usage = if let Some(prev) = self.prev {
            let di = curr.idle.saturating_sub(prev.idle);
            let dk = curr.kernel.saturating_sub(prev.kernel);
            let du = curr.user.saturating_sub(prev.user);
            let dt = dk.saturating_add(du);
            let busy = dt.saturating_sub(di);
            if dt > 0 {
                ((busy as f64 / dt as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.prev = Some(curr);
        (usage * 10.0).round() / 10.0
    }
}

pub struct ServerShared {
    pub pin: String,
    pub port: u16,
    pub hostname: String,
    pub lan_ip: String,
    pub running: Arc<AtomicBool>,
    pub stop_flag: Arc<AtomicBool>,
    pub cpu_sampler: CpuSampler,
    pub last_cpu: f64,
    pub scheduled_power: Option<String>,
    pub logs: Vec<RemoteLogEntry>,
    pub app_handle: Option<AppHandle>,
}

pub type SharedState = Arc<Mutex<ServerShared>>;

#[derive(Debug, PartialEq)]
pub struct ParsedHttpRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, String>,
    pub body: String,
}

fn format_hms_now() -> String {
    win_ctrl::local_hms_now()
}

fn parse_query_string(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        } else {
            map.insert(pair.to_string(), String::new());
        }
    }
    map
}

pub fn parse_http_request(raw: &[u8]) -> Option<ParsedHttpRequest> {
    let sep = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..sep]);
    let body = String::from_utf8_lossy(&raw[sep + 4..]).to_string();
    let mut lines = head.split("\r\n");
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_uppercase();
    let target = parts.next()?;
    let (path, query) = if let Some((p, q)) = target.split_once('?') {
        (p.to_string(), parse_query_string(q))
    } else {
        (target.to_string(), HashMap::new())
    };
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Some(ParsedHttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

pub fn check_pin(req: &ParsedHttpRequest, expected_pin: &str) -> bool {
    if let Some(h) = req.headers.get("x-remote-pin") {
        if h.trim() == expected_pin {
            return true;
        }
    }
    if let Some(q) = req.query.get("pin") {
        if q.trim() == expected_pin {
            return true;
        }
    }
    false
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    extra_headers: &[(&str, &str)],
) {
    let mut hdr = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: Content-Type, X-Remote-Pin\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        hdr.push_str(&format!("{k}: {v}\r\n"));
    }
    hdr.push_str("\r\n");
    let _ = stream.write_all(hdr.as_bytes()).await;
    if !body.is_empty() {
        let _ = stream.write_all(body).await;
    }
    let _ = stream.flush().await;
}

async fn write_json(stream: &mut TcpStream, status: &str, val: Value) {
    let body = val.to_string();
    write_http_response(stream, status, "application/json; charset=utf-8", body.as_bytes(), &[]).await;
}

async fn push_log(shared: &SharedState, client_ip: &str, action: &str, ok: bool, detail: &str) {
    let entry = RemoteLogEntry {
        time: format_hms_now(),
        client_ip: client_ip.to_string(),
        action: action.to_string(),
        ok,
        detail: detail.to_string(),
    };
    let app = {
        let mut s = shared.lock().await;
        s.logs.insert(0, entry.clone());
        s.logs.truncate(80);
        s.app_handle.clone()
    };
    if let Some(h) = app {
        let _ = h.emit("remote-log", entry);
    }
}

async fn handle_client(mut stream: TcpStream, client_ip: String, shared: SharedState) {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;

    loop {
        let n = match tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read(&mut tmp),
        )
        .await
        {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
            _ => return,
        };
        buf.extend_from_slice(&tmp[..n]);
        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let head_str = String::from_utf8_lossy(&buf[..pos]);
                for line in head_str.split("\r\n").skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse::<usize>().unwrap_or(0).min(256 * 1024);
                        }
                    }
                }
            }
        }
        if let Some(he) = header_end {
            if buf.len() >= he + content_len {
                break;
            }
        }
        if buf.len() > 280 * 1024 {
            return;
        }
    }

    let Some(req) = parse_http_request(&buf) else {
        return;
    };

    if req.method == "OPTIONS" {
        write_http_response(&mut stream, "204 No Content", "text/plain", b"", &[]).await;
        return;
    }

    // Public routes
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            write_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                MOBILE_HTML.as_bytes(),
                &[],
            )
            .await;
            return;
        }
        ("GET", "/api/ping") => {
            let (hostname, apk_ready) = {
                let s = shared.lock().await;
                (s.hostname.clone(), Path::new(APK_PATH).is_file())
            };
            write_json(
                &mut stream,
                "200 OK",
                json!({
                    "ok": true,
                    "hostname": hostname,
                    "version": "1.0",
                    "apk_ready": apk_ready
                }),
            )
            .await;
            return;
        }
        ("GET" | "HEAD", "/download/app.apk") => {
            if let Ok(bytes) = fs::read(APK_PATH) {
                let body: &[u8] = if req.method == "HEAD" { &[] } else { &bytes };
                let cl = bytes.len().to_string();
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: application/vnd.android.package-archive\r\n\
                     Content-Length: {cl}\r\n\
                     Content-Disposition: attachment; filename=\"RustRemote.apk\"\r\n\
                     Connection: close\r\n\
                     Access-Control-Allow-Origin: *\r\n\r\n"
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                if !body.is_empty() {
                    let _ = stream.write_all(body).await;
                }
                let _ = stream.flush().await;
                if req.method == "GET" {
                    push_log(&shared, &client_ip, "APK", true, "Скачан RustRemote.apk").await;
                }
            } else {
                write_json(
                    &mut stream,
                    "404 Not Found",
                    json!({ "ok": false, "error": "APK ещё не собран" }),
                )
                .await;
            }
            return;
        }
        _ => {}
    }

    // Authenticated API routes
    let expected_pin = { shared.lock().await.pin.clone() };
    if !check_pin(&req, &expected_pin) {
        write_json(
            &mut stream,
            "401 Unauthorized",
            json!({ "ok": false, "error": "Неверный PIN-код" }),
        )
        .await;
        return;
    }

    let body_json: Value = if req.body.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&req.body).unwrap_or_else(|_| json!({}))
    };

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/status") => {
            let (hostname, cpu_percent, scheduled_power) = {
                let mut s = shared.lock().await;
                if let Ok(t) = win_ctrl::get_system_times() {
                    let c = s.cpu_sampler.sample(t);
                    s.last_cpu = c;
                }
                (s.hostname.clone(), s.last_cpu, s.scheduled_power.clone())
            };
            let mem = win_ctrl::get_memory_stats();
            let pwr = win_ctrl::get_power_stats();
            let fg = win_ctrl::foreground_window_title();
            let apps_count = win_ctrl::enumerate_open_apps(std::process::id()).len();
            write_json(
                &mut stream,
                "200 OK",
                json!({
                    "ok": true,
                    "hostname": hostname,
                    "cpu_percent": cpu_percent,
                    "ram_used_gb": mem.used_gb,
                    "ram_total_gb": mem.total_gb,
                    "ram_percent": mem.percent,
                    "uptime_secs": win_ctrl::uptime_seconds(),
                    "on_ac": pwr.on_ac,
                    "battery_percent": pwr.battery_percent,
                    "foreground_title": fg,
                    "apps_count": apps_count,
                    "scheduled_power": scheduled_power,
                }),
            )
            .await;
        }
        ("GET", "/api/apps") => {
            let windows = win_ctrl::enumerate_open_apps(std::process::id());
            let processes = win_ctrl::enumerate_top_processes(35);
            write_json(
                &mut stream,
                "200 OK",
                json!({ "ok": true, "windows": windows, "processes": processes }),
            )
            .await;
        }
        ("GET", "/api/screenshot") => match tokio::task::spawn_blocking(|| win_ctrl::capture_screen_png(640)).await {
            Ok(Ok(png_bytes)) => {
                write_http_response(&mut stream, "200 OK", "image/png", &png_bytes, &[("Cache-Control", "no-store")]).await;
            }
            Ok(Err(e)) => {
                write_json(&mut stream, "500 Internal Server Error", json!({ "ok": false, "error": e })).await;
            }
            Err(e) => {
                write_json(&mut stream, "500 Internal Server Error", json!({ "ok": false, "error": format!("{e}") })).await;
            }
        },
        ("POST", "/api/power") => {
            let action = body_json.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let delay = body_json.get("delay_secs").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            match win_ctrl::power_action(action, delay) {
                Ok(msg) => {
                    {
                        let mut s = shared.lock().await;
                        if action == "cancel_shutdown" {
                            s.scheduled_power = None;
                        } else if (action == "shutdown" || action == "restart") && delay > 0 {
                            let mins = (delay / 60).max(1);
                            let label = if action == "shutdown" { "Выключение" } else { "Перезагрузка" };
                            s.scheduled_power = Some(format!("{label} через ~{mins} мин"));
                        }
                    }
                    push_log(&shared, &client_ip, &format!("POWER:{action}"), true, &msg).await;
                    write_json(&mut stream, "200 OK", json!({ "ok": true, "message": msg })).await;
                }
                Err(e) => {
                    push_log(&shared, &client_ip, &format!("POWER:{action}"), false, &e).await;
                    write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })).await;
                }
            }
        }
        ("POST", "/api/app/close") => {
            let hwnd = body_json.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
            let ok = win_ctrl::close_window_graceful(hwnd);
            push_log(&shared, &client_ip, "APP:close", ok, &format!("HWND {hwnd}")).await;
            write_json(&mut stream, "200 OK", json!({ "ok": ok, "message": if ok { "Окно закрыто" } else { "Не удалось закрыть" } })).await;
        }
        ("POST", "/api/app/focus") => {
            let hwnd = body_json.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
            let ok = win_ctrl::focus_window(hwnd);
            push_log(&shared, &client_ip, "APP:focus", ok, &format!("HWND {hwnd}")).await;
            write_json(&mut stream, "200 OK", json!({ "ok": ok })).await;
        }
        ("POST", "/api/app/kill") => {
            let pid = body_json.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            match win_ctrl::kill_process(pid) {
                Ok(()) => {
                    push_log(&shared, &client_ip, "APP:kill", true, &format!("PID {pid} завершён")).await;
                    write_json(&mut stream, "200 OK", json!({ "ok": true, "message": format!("PID {pid} завершён") })).await;
                }
                Err(e) => {
                    push_log(&shared, &client_ip, "APP:kill", false, &e).await;
                    write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })).await;
                }
            }
        }
        ("POST", "/api/app/launch") => {
            let target = body_json.get("target").and_then(|v| v.as_str()).unwrap_or("");
            match win_ctrl::launch_app(target) {
                Ok(msg) => {
                    push_log(&shared, &client_ip, "APP:launch", true, &msg).await;
                    write_json(&mut stream, "200 OK", json!({ "ok": true, "message": msg })).await;
                }
                Err(e) => {
                    push_log(&shared, &client_ip, "APP:launch", false, &e).await;
                    write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })).await;
                }
            }
        }
        ("POST", "/api/media") => {
            let action = body_json.get("action").and_then(|v| v.as_str()).unwrap_or("");
            match win_ctrl::media_action(action) {
                Ok(()) => {
                    push_log(&shared, &client_ip, "MEDIA", true, action).await;
                    write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                }
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })).await;
                }
            }
        }
        ("POST", "/api/input") => {
            let kind = body_json.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            match kind {
                "move" => {
                    let dx = body_json.get("dx").and_then(|v| v.as_i64()).unwrap_or(0).clamp(-300, 300) as i32;
                    let dy = body_json.get("dy").and_then(|v| v.as_i64()).unwrap_or(0).clamp(-300, 300) as i32;
                    win_ctrl::move_mouse_relative(dx, dy);
                    write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                }
                "click" => {
                    let btn = body_json.get("button").and_then(|v| v.as_str()).unwrap_or("left");
                    win_ctrl::mouse_click(btn);
                    write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                }
                "scroll" => {
                    let delta = body_json.get("delta").and_then(|v| v.as_i64()).unwrap_or(0).clamp(-600, 600) as i32;
                    win_ctrl::mouse_scroll(delta);
                    write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                }
                "text" => {
                    let text = body_json.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    win_ctrl::send_unicode_text(text);
                    push_log(&shared, &client_ip, "INPUT:text", true, &format!("{} симв.", text.chars().count())).await;
                    write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                }
                "hotkey" => {
                    let combo = body_json.get("combo").and_then(|v| v.as_str()).unwrap_or("");
                    match win_ctrl::send_hotkey(combo) {
                        Ok(()) => {
                            push_log(&shared, &client_ip, "HOTKEY", true, combo).await;
                            write_json(&mut stream, "200 OK", json!({ "ok": true })).await;
                        }
                        Err(e) => {
                            write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })).await;
                        }
                    }
                }
                other => {
                    write_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": format!("Неизвестный тип ввода: {other}") })).await;
                }
            }
        }
        _ => {
            write_json(&mut stream, "404 Not Found", json!({ "ok": false, "error": "Маршрут не найден" })).await;
        }
    }
}

pub fn spawn_http_server(shared: SharedState, port: u16) -> Arc<AtomicBool> {
    let stop_flag = Arc::new(AtomicBool::new(false));
    let sf = stop_flag.clone();

    tokio::spawn(async move {
        let addr = format!("0.0.0.0:{port}");
        let listener = match TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                push_log(&shared, "local", "SERVER", false, &format!("Ошибка порта {port}: {e}")).await;
                let s = shared.lock().await;
                s.running.store(false, Ordering::SeqCst);
                return;
            }
        };
        {
            let mut s = shared.lock().await;
            s.running.store(true, Ordering::SeqCst);
            s.port = port;
            s.stop_flag = sf.clone();
        }
        push_log(&shared, "local", "SERVER", true, &format!("Слушаю http://{addr}")).await;

        loop {
            if sf.load(Ordering::SeqCst) {
                break;
            }
            match tokio::time::timeout(std::time::Duration::from_millis(350), listener.accept()).await {
                Ok(Ok((stream, peer))) => {
                    let ip = peer.ip().to_string();
                    let st = shared.clone();
                    tokio::spawn(async move {
                        handle_client(stream, ip, st).await;
                    });
                }
                Ok(Err(_)) => break,
                Err(_) => continue,
            }
        }

        let s = shared.lock().await;
        s.running.store(false, Ordering::SeqCst);
    });

    stop_flag
}

pub fn spawn_discovery_responder(shared: SharedState) {
    tokio::spawn(async move {
        let Ok(sock) = UdpSocket::bind(format!("0.0.0.0:{DISCOVERY_PORT}")).await else {
            return;
        };
        let mut buf = [0u8; 512];
        loop {
            let Ok((n, peer)) = sock.recv_from(&mut buf).await else {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            };
            let msg = String::from_utf8_lossy(&buf[..n]);
            if !msg.contains("RUST_REMOTE_DISCOVER") {
                continue;
            }
            let (name, ip, port, running) = {
                let s = shared.lock().await;
                (
                    s.hostname.clone(),
                    s.lan_ip.clone(),
                    s.port,
                    s.running.load(Ordering::SeqCst),
                )
            };
            if !running {
                continue;
            }
            let reply = json!({
                "name": name,
                "ip": ip,
                "port": port,
                "version": "1.0"
            })
            .to_string();
            let _ = sock.send_to(reply.as_bytes(), peer).await;
        }
    });
}
