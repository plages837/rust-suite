#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod win_ctrl;
mod server;

use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use server::{CpuSampler, RemoteLogEntry, ServerShared, SharedState, APK_PATH, DISCOVERY_PORT};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteConfig {
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default = "generate_pin")]
    pin: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
}

fn default_port() -> u16 {
    8765
}

fn default_enabled() -> bool {
    true
}

fn generate_pin() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456);
    let pid = std::process::id() as u128;
    let mixed = nanos.wrapping_mul(6364136223846793005).wrapping_add(pid * 1442695040888963407);
    let code = (mixed % 900_000) + 100_000;
    format!("{code:06}")
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
            pin: generate_pin(),
            enabled: true,
        }
    }
}

fn suite_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite")
}

fn shared_theme_path() -> PathBuf {
    suite_dir().join("theme.json")
}

fn config_path() -> PathBuf {
    suite_dir().join("remote_config.json")
}

fn load_config() -> RemoteConfig {
    let Ok(txt) = fs::read_to_string(config_path()) else {
        let cfg = RemoteConfig::default();
        let _ = save_config(&cfg);
        return cfg;
    };
    let mut cfg: RemoteConfig =
        serde_json::from_str(txt.trim_start_matches('\u{feff}')).unwrap_or_default();
    if cfg.port < 1024 {
        cfg.port = default_port();
    }
    if cfg.pin.trim().len() != 6 || !cfg.pin.chars().all(|c| c.is_ascii_digit()) {
        cfg.pin = generate_pin();
        let _ = save_config(&cfg);
    }
    cfg
}

fn save_config(cfg: &RemoteConfig) -> Result<(), String> {
    let p = config_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    let body = serde_json::to_string_pretty(cfg).map_err(|e| format!("{e}"))?;
    fs::write(p, body).map_err(|e| format!("{e}"))
}

fn detect_lan_ipv4() -> String {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Parse ipconfig so we prefer real Wi-Fi/Ethernet LAN IPv4 (192.168.x.x) over VPN TUN adapters (e.g. 172.19.0.1)
    if let Ok(out) = Command::new("ipconfig")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        let mut best: Option<(u8, String)> = None;
        let mut is_virtual_adapter = false;

        for line in text.lines() {
            let trimmed = line.trim();
            if !line.starts_with(' ') && !line.starts_with('\t') && trimmed.ends_with(':') {
                let low = trimmed.to_ascii_lowercase();
                is_virtual_adapter = low.contains("tun")
                    || low.contains("tap")
                    || low.contains("vpn")
                    || low.contains("wsl")
                    || low.contains("hyper-v")
                    || low.contains("vethernet")
                    || low.contains("docker")
                    || low.contains("virtual")
                    || low.contains("loopback");
                continue;
            }
            if is_virtual_adapter || !trimmed.contains("IPv4") {
                continue;
            }
            if let Some((_, rhs)) = trimmed.split_once(':') {
                let ip = rhs
                    .trim()
                    .split(|c: char| c.is_whitespace() || c == '(')
                    .next()
                    .unwrap_or("");
                let octs: Vec<u8> = ip.split('.').filter_map(|p| p.parse().ok()).collect();
                if octs.len() != 4 || octs[0] == 127 || (octs[0] == 169 && octs[1] == 254) {
                    continue;
                }
                let prio = if octs[0] == 192 && octs[1] == 168 {
                    3
                } else if octs[0] == 10 {
                    2
                } else if octs[0] == 172 && (16..=31).contains(&octs[1]) {
                    1
                } else {
                    0
                };
                if prio > 0 && best.as_ref().map(|(bp, _)| prio > *bp).unwrap_or(true) {
                    best = Some((prio, ip.to_string()));
                }
            }
        }
        if let Some((_, ip)) = best {
            return ip;
        }
    }

    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn detect_hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Windows-PC".to_string())
}

fn generate_qr_svg(data: &str) -> String {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        return String::new();
    };
    code.render::<svg::Color>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .dark_color(svg::Color("#0b1019"))
        .light_color(svg::Color("#ffffff"))
        .build()
}

#[derive(Debug, Clone, Serialize)]
struct RemoteInfoDto {
    hostname: String,
    ip: String,
    port: u16,
    discovery_port: u16,
    pin: String,
    url: String,
    pair_url: String,
    qr_svg: String,
    running: bool,
    enabled: bool,
    apk_exists: bool,
    apk_path: String,
    apk_size_mb: f64,
    cpu_percent: f64,
    ram_percent: f64,
    ram_used_gb: f64,
    ram_total_gb: f64,
    apps_count: usize,
    logs: Vec<RemoteLogEntry>,
}

struct AppHandleState {
    shared: SharedState,
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let txt = fs::read_to_string(shared_theme_path()).ok()?;
    let val: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    fs::write(p, json!({ "theme": theme.trim() }).to_string()).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn set_window_theme(window: tauri::Window, is_light: bool) -> Result<(), String> {
    let theme = if is_light {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    window.set_theme(Some(theme)).map_err(|e| format!("{e}"))
}

#[tauri::command]
async fn get_remote_info(state: tauri::State<'_, AppHandleState>) -> Result<RemoteInfoDto, String> {
    let cfg = load_config();
    let (hostname, ip, port, pin, running, cpu_percent, logs) = {
        let mut s = state.shared.lock().await;
        if let Ok(t) = win_ctrl::get_system_times() {
            let c = s.cpu_sampler.sample(t);
            s.last_cpu = c;
        }
        s.lan_ip = detect_lan_ipv4();
        (
            s.hostname.clone(),
            s.lan_ip.clone(),
            s.port,
            s.pin.clone(),
            s.running.load(Ordering::SeqCst),
            s.last_cpu,
            s.logs.clone(),
        )
    };
    let url = format!("http://{ip}:{port}");
    let pair_url = format!("{url}/?pin={pin}");
    let qr_svg = generate_qr_svg(&pair_url);
    let mem = win_ctrl::get_memory_stats();
    let apps_count = win_ctrl::enumerate_open_apps(std::process::id()).len();
    let apk_meta = fs::metadata(APK_PATH).ok();
    let apk_exists = apk_meta.is_some();
    let apk_size_mb = apk_meta
        .map(|m| (m.len() as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
        .unwrap_or(0.0);

    Ok(RemoteInfoDto {
        hostname,
        ip,
        port,
        discovery_port: DISCOVERY_PORT,
        pin,
        url,
        pair_url,
        qr_svg,
        running,
        enabled: cfg.enabled,
        apk_exists,
        apk_path: APK_PATH.to_string(),
        apk_size_mb,
        cpu_percent,
        ram_percent: mem.percent,
        ram_used_gb: mem.used_gb,
        ram_total_gb: mem.total_gb,
        apps_count,
        logs,
    })
}

#[tauri::command]
async fn regenerate_pin(state: tauri::State<'_, AppHandleState>) -> Result<String, String> {
    let mut cfg = load_config();
    cfg.pin = generate_pin();
    save_config(&cfg)?;
    let mut s = state.shared.lock().await;
    s.pin = cfg.pin.clone();
    Ok(cfg.pin)
}

#[tauri::command]
async fn toggle_server(
    state: tauri::State<'_, AppHandleState>,
    enable: bool,
) -> Result<bool, String> {
    let mut cfg = load_config();
    cfg.enabled = enable;
    save_config(&cfg)?;

    let port = cfg.port;
    let should_start = {
        let s = state.shared.lock().await;
        if !enable {
            s.stop_flag.store(true, Ordering::SeqCst);
            s.running.store(false, Ordering::SeqCst);
            false
        } else {
            !s.running.load(Ordering::SeqCst)
        }
    };
    if should_start {
        server::spawn_http_server(state.shared.clone(), port);
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    }
    Ok(enable)
}

#[tauri::command]
async fn update_port(
    state: tauri::State<'_, AppHandleState>,
    port: u16,
) -> Result<u16, String> {
    if port < 1024 {
        return Err("Выберите порт от 1024 до 65535.".to_string());
    }
    let mut cfg = load_config();
    cfg.port = port;
    save_config(&cfg)?;

    let was_enabled = cfg.enabled;
    {
        let mut s = state.shared.lock().await;
        s.stop_flag.store(true, Ordering::SeqCst);
        s.port = port;
    }
    tokio::time::sleep(std::time::Duration::from_millis(420)).await;
    if was_enabled {
        server::spawn_http_server(state.shared.clone(), port);
    }
    Ok(port)
}

#[tauri::command]
async fn open_firewall_rule(state: tauri::State<'_, AppHandleState>) -> Result<String, String> {
    let port = { state.shared.lock().await.port };
    let ps_cmd = format!(
        "netsh advfirewall firewall delete rule name=\"Rust Remote HTTP\"; \
         netsh advfirewall firewall add rule name=\"Rust Remote HTTP\" dir=in action=allow protocol=TCP localport={port} profile=private,domain; \
         netsh advfirewall firewall delete rule name=\"Rust Remote UDP\"; \
         netsh advfirewall firewall add rule name=\"Rust Remote UDP\" dir=in action=allow protocol=UDP localport={DISCOVERY_PORT} profile=private,domain"
    );
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Start-Process powershell.exe -Verb RunAs -ArgumentList '-NoProfile -Command {}'",
                ps_cmd.replace('\'', "''")
            ),
        ])
        .spawn()
        .map_err(|e| format!("Не удалось открыть запрос UAC: {e}"))?;
    Ok(format!("Запрошено правило Брандмауэра для TCP {port} и UDP {DISCOVERY_PORT}"))
}

#[tauri::command]
fn open_apk_folder() -> Result<(), String> {
    let p = Path::new(APK_PATH);
    if p.exists() {
        Command::new("explorer.exe")
            .args(["/select,", APK_PATH])
            .spawn()
            .map_err(|e| format!("{e}"))?;
    } else if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
        Command::new("explorer.exe")
            .arg(parent)
            .spawn()
            .map_err(|e| format!("{e}"))?;
    }
    Ok(())
}

#[tauri::command]
async fn clear_logs(state: tauri::State<'_, AppHandleState>) -> Result<(), String> {
    state.shared.lock().await.logs.clear();
    Ok(())
}

fn setup_app(app: &AppHandle, shared: SharedState) {
    let app_clone = app.clone();
    let shared_clone = shared.clone();
    let cfg = load_config();
    tauri::async_runtime::spawn(async move {
        {
            let mut s = shared_clone.lock().await;
            s.app_handle = Some(app_clone);
        }
        server::spawn_discovery_responder(shared_clone.clone());
        if cfg.enabled {
            server::spawn_http_server(shared_clone, cfg.port);
        }
    });
}

fn main() {
    let cfg = load_config();
    let mut cpu_sampler = CpuSampler::default();
    if let Ok(t) = win_ctrl::get_system_times() {
        let _ = cpu_sampler.sample(t);
    }
    let shared: SharedState = Arc::new(Mutex::new(ServerShared {
        pin: cfg.pin,
        port: cfg.port,
        hostname: detect_hostname(),
        lan_ip: detect_lan_ipv4(),
        running: Arc::new(AtomicBool::new(false)),
        stop_flag: Arc::new(AtomicBool::new(false)),
        cpu_sampler,
        last_cpu: 0.0,
        scheduled_power: None,
        logs: Vec::new(),
        app_handle: None,
    }));
    let shared_setup = shared.clone();

    tauri::Builder::default()
        .manage(AppHandleState { shared })
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_theme(Some(tauri::Theme::Dark));
                let _ = win.set_focus();
            }
            setup_app(app.handle(), shared_setup);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_shared_theme,
            set_shared_theme,
            set_window_theme,
            get_remote_info,
            regenerate_pin,
            toggle_server,
            update_port,
            open_firewall_rule,
            open_apk_folder,
            clear_logs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-remote");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_and_pin_generation_work() {
        let pin = generate_pin();
        assert_eq!(pin.len(), 6);
        assert!(pin.chars().all(|c| c.is_ascii_digit()));
        let cfg = RemoteConfig::default();
        assert_eq!(cfg.port, 8765);
        assert!(cfg.enabled);
    }

    #[test]
    fn qr_svg_generation_works() {
        let svg = generate_qr_svg("http://192.168.31.62:8765/?pin=123456");
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
        assert!(svg.len() > 200);
    }

    #[test]
    fn http_request_parser_and_auth_work() {
        let raw = b"POST /api/power?pin=654321 HTTP/1.1\r\nHost: localhost:8765\r\nX-Remote-Pin: 654321\r\n\r\n{\"action\":\"lock\"}";
        let req = server::parse_http_request(raw).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/api/power");
        assert!(server::check_pin(&req, "654321"));
        assert!(!server::check_pin(&req, "000000"));
        assert!(req.body.contains("lock"));
    }

    #[test]
    fn win_telemetry_and_apps_enumeration_work() {
        let mem = win_ctrl::get_memory_stats();
        assert!(mem.total_gb > 0.0);
        let _pwr = win_ctrl::get_power_stats();
        assert!(win_ctrl::is_critical_process_name("csrss.exe"));
        assert!(win_ctrl::kill_process(4).is_err());
        let procs = win_ctrl::enumerate_top_processes(5);
        assert!(!procs.is_empty());
    }
}
