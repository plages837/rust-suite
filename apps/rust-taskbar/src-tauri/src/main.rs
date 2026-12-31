#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod win_bar;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{LogicalPosition, LogicalSize, Manager};
use win_bar::{PowerStatusInfo, RawSystemTimes, TaskbarWindow};

#[derive(Default, Clone, Copy)]
struct CpuSampler {
    prev: Option<RawSystemTimes>,
}

impl CpuSampler {
    fn sample(&mut self, curr: RawSystemTimes) -> f64 {
        let usage = if let Some(prev) = self.prev {
            let di = curr.idle.saturating_sub(prev.idle);
            let dk = curr.kernel.saturating_sub(prev.kernel);
            let du = curr.user.saturating_sub(prev.user);
            let dt = dk.saturating_add(du);
            let busy = dt.saturating_sub(di);
            if dt > 0 { ((busy as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) } else { 0.0 }
        } else {
            0.0
        };
        self.prev = Some(curr);
        usage
    }
}

struct AppState {
    cpu_sampler: CpuSampler,
    icon_cache: HashMap<String, Option<String>>,
    native_hidden: bool,
    position: String,
}

impl AppState {
    fn new() -> Self {
        let mut cpu_sampler = CpuSampler::default();
        if let Ok(t) = win_bar::get_system_times() {
            let _ = cpu_sampler.sample(t);
        }
        Self {
            cpu_sampler,
            icon_cache: HashMap::new(),
            native_hidden: false,
            position: "bottom".to_string(),
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        if self.native_hidden {
            win_bar::set_native_taskbar_visible(true);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct BarState {
    windows: Vec<TaskbarWindow>,
    cpu_percent: f64,
    ram_percent: f64,
    power: PowerStatusInfo,
    layout: String,
    native_hidden: bool,
}

fn shared_theme_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite").join("theme.json")
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let p = shared_theme_path();
    let txt = fs::read_to_string(p).ok()?;
    let val: serde_json::Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    let body = serde_json::json!({ "theme": theme.trim() }).to_string();
    fs::write(p, body).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn get_bar_state(state: tauri::State<'_, Mutex<AppState>>) -> BarState {
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let cpu_percent = win_bar::get_system_times()
        .map(|t| s.cpu_sampler.sample(t))
        .unwrap_or(0.0);
    let windows = win_bar::enumerate_taskbar_windows(std::process::id());
    BarState {
        windows,
        cpu_percent,
        ram_percent: win_bar::get_memory_percent(),
        power: win_bar::get_power_status(),
        layout: win_bar::get_keyboard_layout_code(),
        native_hidden: s.native_hidden,
    }
}

#[tauri::command]
fn get_window_icons(
    state: tauri::State<'_, Mutex<AppState>>,
    paths: Vec<String>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(mut s) = state.lock() else { return out; };
    let mut seen = HashSet::new();
    for raw in paths.into_iter().take(60) {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() { continue; }
        let key = trimmed.to_ascii_lowercase();
        if !seen.insert(key.clone()) { continue; }
        let entry = if let Some(c) = s.icon_cache.get(&key) {
            c.clone()
        } else {
            let ex = win_bar::extract_file_icon_data_url(&trimmed, true);
            s.icon_cache.insert(key, ex.clone());
            ex
        };
        if let Some(url) = entry {
            out.insert(trimmed, url);
        }
    }
    out
}

#[tauri::command]
fn focus_window(hwnd: isize) -> Result<(), String> {
    win_bar::toggle_or_focus_window(hwnd)
}

#[tauri::command]
fn close_window(hwnd: isize) -> Result<(), String> {
    win_bar::close_window(hwnd)
}

#[tauri::command]
fn launch_app(app: String) -> Result<(), String> {
    match app.trim() {
        "explorer" => {
            let p = "C:\\rust-explorer\\src-tauri\\target\\release\\rust-explorer.exe";
            if PathBuf::from(p).exists() {
                win_bar::shell_execute("open", p, None)
            } else {
                win_bar::shell_execute("open", "explorer.exe", None)
            }
        }
        "taskmgr" => {
            let p = "C:\\task-manager\\src-tauri\\target\\release\\task-manager.exe";
            if PathBuf::from(p).exists() {
                win_bar::shell_execute("open", p, None)
            } else {
                win_bar::shell_execute("open", "taskmgr.exe", None)
            }
        }
        "harness" => {
            let p = "C:\\rust-harness\\src-tauri\\target\\release\\rust-harness.exe";
            if PathBuf::from(p).exists() {
                win_bar::shell_execute("open", p, None)
            } else {
                Err("rust-harness.exe ещё не собран".to_string())
            }
        }
        "terminal" => win_bar::shell_execute("open", "powershell.exe", None),
        "notepad" => win_bar::shell_execute("open", "notepad.exe", None),
        "calc" => win_bar::shell_execute("open", "calc.exe", None),
        "settings" => win_bar::shell_execute("open", "ms-settings:", None),
        "cmd" => win_bar::shell_execute("open", "cmd.exe", None),
        "win_explorer" => win_bar::shell_execute("open", "explorer.exe", None),
        other => win_bar::shell_execute("open", other, None),
    }
}

#[tauri::command]
fn send_media_key(action: String) -> Result<(), String> {
    win_bar::send_media_key(&action)
}

#[tauri::command]
fn switch_layout() -> Result<(), String> {
    win_bar::switch_keyboard_layout()
}

#[tauri::command]
fn set_bar_layout(
    window: tauri::Window,
    state: tauri::State<'_, Mutex<AppState>>,
    position: String,
    expanded: bool,
) -> Result<(), String> {
    let pos = if position == "top" { "top" } else { "bottom" };
    if let Ok(mut s) = state.lock() {
        s.position = pos.to_string();
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let (phys_w, phys_h) = win_bar::get_primary_screen_size();
    let sw = phys_w as f64 / scale;
    let sh = phys_h as f64 / scale;
    let bar_h = if expanded { 560.0 } else { 76.0 };
    let y = if pos == "top" { 0.0 } else { (sh - bar_h).max(0.0) };

    let _ = window.set_size(LogicalSize::new(sw, bar_h));
    let _ = window.set_position(LogicalPosition::new(0.0, y));
    Ok(())
}

#[tauri::command]
fn toggle_native_taskbar(state: tauri::State<'_, Mutex<AppState>>) -> bool {
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let next_hidden = !s.native_hidden;
    win_bar::set_native_taskbar_visible(!next_hidden);
    s.native_hidden = next_hidden;
    next_hidden
}

#[tauri::command]
fn lock_pc() -> Result<(), String> {
    win_bar::shell_execute("open", "rundll32.exe", Some("user32.dll,LockWorkStation"))
}

#[tauri::command]
fn exit_taskbar(app: tauri::AppHandle, state: tauri::State<'_, Mutex<AppState>>) {
    if let Ok(mut s) = state.lock() {
        if s.native_hidden {
            win_bar::set_native_taskbar_visible(true);
            s.native_hidden = false;
        }
    }
    app.exit(0);
}

fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(AppState::new()))
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                let scale = win.scale_factor().unwrap_or(1.0);
                let (phys_w, phys_h) = win_bar::get_primary_screen_size();
                let sw = phys_w as f64 / scale;
                let sh = phys_h as f64 / scale;
                let bar_h = 76.0;
                let _ = win.set_size(LogicalSize::new(sw, bar_h));
                let _ = win.set_position(LogicalPosition::new(0.0, (sh - bar_h).max(0.0)));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_shared_theme,
            set_shared_theme,
            get_bar_state,
            get_window_icons,
            focus_window,
            close_window,
            launch_app,
            send_media_key,
            switch_layout,
            set_bar_layout,
            toggle_native_taskbar,
            lock_pc,
            exit_taskbar
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-taskbar");
}
