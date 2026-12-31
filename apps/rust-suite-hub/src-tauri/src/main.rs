#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::Manager;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_REG_NAME: &str = "RustSuiteHub";

#[derive(Clone, Copy)]
struct AppMeta {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    exe_name: &'static str,
    dev_path: &'static str,
    category: &'static str,
    is_apk: bool,
}

const SUITE_APPS: &[AppMeta] = &[
    AppMeta {
        id: "taskmgr",
        name: "Диспетчер задач",
        desc: "Процессы, CPU/RAM/DXGI GPU, порты TCP/UDP, потоки и свойства WinAPI.",
        exe_name: "task-manager.exe",
        dev_path: r"C:\task-manager\src-tauri\target\release\task-manager.exe",
        category: "Система",
        is_apk: false,
    },
    AppMeta {
        id: "explorer",
        name: "Проводник Rust",
        desc: "Вкладки, поиск на Rust, архиватор ZIP/TAR, фото/видео плеер, дубликаты и теги.",
        exe_name: "rust-explorer.exe",
        dev_path: r"C:\rust-explorer\src-tauri\target\release\rust-explorer.exe",
        category: "Файлы",
        is_apk: false,
    },
    AppMeta {
        id: "taskbar",
        name: "Rust Taskbar",
        desc: "Плавающий док и панель задач Windows с меню Пуск, системным треем и 22 темами.",
        exe_name: "rust-taskbar.exe",
        dev_path: r"C:\rust-taskbar\src-tauri\target\release\rust-taskbar.exe",
        category: "Оболочка",
        is_apk: false,
    },
    AppMeta {
        id: "harness",
        name: "Rust Harness AI",
        desc: "ИИ-агент без лагов: кастомные API-провайдеры, селектор моделей, разрешения и браузер.",
        exe_name: "rust-harness.exe",
        dev_path: r"C:\rust-harness\src-tauri\target\release\rust-harness.exe",
        category: "ИИ",
        is_apk: false,
    },
    AppMeta {
        id: "remote",
        name: "Rust Remote",
        desc: "Сервер удалённого управления ПК с телефона по Wi-Fi: питание, окна, тачпад и QR-код.",
        exe_name: "rust-remote.exe",
        dev_path: r"C:\rust-remote\src-tauri\target\release\rust-remote.exe",
        category: "Сеть",
        is_apk: false,
    },
    AppMeta {
        id: "android",
        name: "Rust Remote Android",
        desc: "Нативное приложение на Kotlin + Jetpack Compose для управления ПК со смартфона.",
        exe_name: "RustRemote.apk",
        dev_path: r"C:\rust-remote-android\app\build\outputs\apk\debug\app-debug.apk",
        category: "Мобильное",
        is_apk: true,
    },
];

#[derive(Debug, Clone, Serialize)]
struct AppStatusDto {
    id: String,
    name: String,
    desc: String,
    exe_name: String,
    path: String,
    found: bool,
    running: bool,
    pid: Option<u32>,
    mem_mb: Option<f64>,
    is_apk: bool,
    category: String,
}

#[derive(Debug, Clone, Serialize)]
struct ConsoleResult {
    ok: bool,
    output: String,
    theme_changed: Option<String>,
}

fn suite_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite")
}

fn install_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Programs").join("RustSuite")
}

fn shared_theme_path() -> PathBuf {
    suite_dir().join("theme.json")
}

fn resolve_app_path(exe_name: &str, dev_path: &str) -> (PathBuf, bool) {
    if let Ok(curr) = std::env::current_exe() {
        if let Some(dir) = curr.parent() {
            let p = dir.join(exe_name);
            if p.is_file() {
                return (p, true);
            }
        }
    }
    let installed = install_dir().join(exe_name);
    if installed.is_file() {
        return (installed, true);
    }
    let dev = PathBuf::from(dev_path);
    if dev.is_file() {
        return (dev, true);
    }
    (installed, false)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                let _ = chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == ',' && !in_quotes {
            cols.push(cur.clone());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cols.push(cur);
    cols
}

fn parse_tasklist_csv(raw: &str) -> HashMap<String, (u32, f64)> {
    let mut map: HashMap<String, (u32, f64)> = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('"') {
            continue;
        }
        let cols = parse_csv_line(trimmed);
        if cols.len() < 5 {
            continue;
        }
        let name = cols[0].trim().to_ascii_lowercase();
        let pid = cols[1].trim().parse::<u32>().unwrap_or(0);
        let mem_digits: String = cols[4].chars().filter(|c| c.is_ascii_digit()).collect();
        let mem_kb = mem_digits.parse::<f64>().unwrap_or(0.0);
        let mem_mb = (mem_kb / 1024.0 * 10.0).round() / 10.0;
        let entry = map.entry(name).or_insert((pid, 0.0));
        entry.1 = ((entry.1 + mem_mb) * 10.0).round() / 10.0;
    }
    map
}

fn query_running_processes() -> HashMap<String, (u32, f64)> {
    let Ok(out) = Command::new("tasklist.exe")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return HashMap::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    parse_tasklist_csv(&text)
}

fn find_meta(id: &str) -> Option<&'static AppMeta> {
    let low = id.trim().to_ascii_lowercase();
    SUITE_APPS.iter().find(|a| {
        a.id == low
            || a.exe_name.to_ascii_lowercase() == low
            || (low == "tm" && a.id == "taskmgr")
            || (low == "ai" && a.id == "harness")
            || (low == "phone" && a.id == "remote")
            || (low == "apk" && a.id == "android")
    })
}

fn collect_status() -> Vec<AppStatusDto> {
    let procs = query_running_processes();
    SUITE_APPS
        .iter()
        .map(|a| {
            let (path, found) = resolve_app_path(a.exe_name, a.dev_path);
            let run_info = if a.is_apk {
                None
            } else {
                procs.get(&a.exe_name.to_ascii_lowercase()).copied()
            };
            AppStatusDto {
                id: a.id.to_string(),
                name: a.name.to_string(),
                desc: a.desc.to_string(),
                exe_name: a.exe_name.to_string(),
                path: path.to_string_lossy().to_string(),
                found,
                running: run_info.is_some(),
                pid: run_info.map(|(p, _)| p),
                mem_mb: run_info.map(|(_, m)| m),
                is_apk: a.is_apk,
                category: a.category.to_string(),
            }
        })
        .collect()
}

fn launch_app_impl(meta: &AppMeta) -> Result<String, String> {
    let (path, found) = resolve_app_path(meta.exe_name, meta.dev_path);
    if !found {
        return Err(format!("Файл не найден: {}", path.display()));
    }
    if meta.is_apk {
        Command::new("explorer.exe")
            .args(["/select,", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| format!("Не удалось открыть папку APK: {e}"))?;
        return Ok(format!("Открыт файл APK: {}", path.display()));
    }
    Command::new(&path)
        .spawn()
        .map_err(|e| format!("Не удалось запустить {}: {e}", meta.name))?;
    Ok(format!("Запущено: {}", meta.name))
}

fn stop_app_impl(meta: &AppMeta) -> Result<String, String> {
    if meta.is_apk {
        return Err("APK нельзя остановить на ПК.".to_string());
    }
    let st = Command::new("taskkill.exe")
        .args(["/F", "/IM", meta.exe_name])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Ошибка taskkill: {e}"))?;
    if st.success() {
        Ok(format!("Остановлено: {}", meta.name))
    } else {
        Ok(format!("{} не был запущен.", meta.name))
    }
}

fn get_autostart_impl() -> bool {
    Command::new("reg.exe")
        .args(["query", RUN_REG_KEY, "/v", RUN_REG_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn set_autostart_impl(enabled: bool) -> Result<bool, String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь exe: {e}"))?;
        let val = format!("\"{}\"", exe.display());
        let st = Command::new("reg.exe")
            .args([
                "add",
                RUN_REG_KEY,
                "/v",
                RUN_REG_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Ошибка reg.exe: {e}"))?;
        if !st.success() {
            return Err("Не удалось включить автозапуск.".to_string());
        }
        Ok(true)
    } else {
        let _ = Command::new("reg.exe")
            .args(["delete", RUN_REG_KEY, "/v", RUN_REG_NAME, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        Ok(false)
    }
}

fn write_shared_theme(theme: &str) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    fs::write(p, json!({ "theme": theme.trim() }).to_string()).map_err(|e| format!("{e}"))
}

fn open_install_folder_impl() -> Result<String, String> {
    let target = if let Ok(curr) = std::env::current_exe() {
        let dir = curr.parent().map(Path::to_path_buf).unwrap_or_else(install_dir);
        if dir.join("rust-explorer.exe").is_file() {
            dir
        } else if install_dir().is_dir() {
            install_dir()
        } else {
            dir
        }
    } else {
        install_dir()
    };
    Command::new("explorer.exe")
        .arg(&target)
        .spawn()
        .map_err(|e| format!("Не удалось открыть папку: {e}"))?;
    Ok(format!("Открыта папка: {}", target.display()))
}

fn format_status_table() -> String {
    let items = collect_status();
    let mut lines = vec!["Статус приложений Rust Suite:".to_string()];
    for it in items {
        let state = if it.is_apk {
            if it.found { "APK готов" } else { "нет APK" }.to_string()
        } else if it.running {
            format!(
                "RUN  PID {:<6} {:.1} МБ",
                it.pid.unwrap_or(0),
                it.mem_mb.unwrap_or(0.0)
            )
        } else if it.found {
            "STOP".to_string()
        } else {
            "MISSING".to_string()
        };
        lines.push(format!("  {:<10} {:<22} {}", it.id, it.name, state));
    }
    lines.join("\n")
}

fn execute_console_cmd(input: &str) -> ConsoleResult {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return ConsoleResult {
            ok: true,
            output: String::new(),
            theme_changed: None,
        };
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let cmd = parts[0].to_ascii_lowercase();
    let arg = parts.get(1).copied().unwrap_or("").to_ascii_lowercase();

    match cmd.as_str() {
        "help" | "?" => ConsoleResult {
            ok: true,
            output: "Команды общей консоли Rust Suite:\n\
                     status              — список и статус всех приложений\n\
                     open <id|all>       — запустить приложение (taskmgr, explorer, taskbar, harness, remote, apk)\n\
                     stop <id|all>       — остановить приложение или все сразу\n\
                     theme <id>          — применить тему для всего Rust Suite (например: liquid-glass, crystal-light)\n\
                     apk                 — открыть папку с RustRemote.apk\n\
                     folder              — открыть папку установки Rust Suite\n\
                     autostart on|off    — автозапуск Hub вместе с Windows\n\
                     clear               — очистить консоль"
                .to_string(),
            theme_changed: None,
        },
        "status" | "ls" | "ps" => ConsoleResult {
            ok: true,
            output: format_status_table(),
            theme_changed: None,
        },
        "open" | "start" | "run" => {
            if arg.is_empty() {
                return ConsoleResult {
                    ok: false,
                    output: "Укажите id приложения или all: open explorer".to_string(),
                    theme_changed: None,
                };
            }
            if arg == "all" {
                let mut launched = Vec::new();
                let procs = query_running_processes();
                for a in SUITE_APPS.iter().filter(|x| !x.is_apk) {
                    if procs.contains_key(&a.exe_name.to_ascii_lowercase()) {
                        continue;
                    }
                    if launch_app_impl(a).is_ok() {
                        launched.push(a.name);
                    }
                }
                let out = if launched.is_empty() {
                    "Все доступные приложения уже запущены.".to_string()
                } else {
                    format!("Запущено ({}): {}", launched.len(), launched.join(", "))
                };
                return ConsoleResult {
                    ok: true,
                    output: out,
                    theme_changed: None,
                };
            }
            let Some(meta) = find_meta(&arg) else {
                return ConsoleResult {
                    ok: false,
                    output: format!("Неизвестное приложение «{arg}». Введите help."),
                    theme_changed: None,
                };
            };
            match launch_app_impl(meta) {
                Ok(msg) => ConsoleResult { ok: true, output: msg, theme_changed: None },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            }
        }
        "stop" | "kill" | "close" => {
            if arg.is_empty() {
                return ConsoleResult {
                    ok: false,
                    output: "Укажите id приложения или all: stop remote".to_string(),
                    theme_changed: None,
                };
            }
            if arg == "all" {
                let mut stopped = Vec::new();
                for a in SUITE_APPS.iter().filter(|x| !x.is_apk) {
                    if let Ok(msg) = stop_app_impl(a) {
                        if msg.starts_with("Остановлено") {
                            stopped.push(a.name);
                        }
                    }
                }
                let out = if stopped.is_empty() {
                    "Нет активных приложений Rust Suite.".to_string()
                } else {
                    format!("Остановлено ({}): {}", stopped.len(), stopped.join(", "))
                };
                return ConsoleResult {
                    ok: true,
                    output: out,
                    theme_changed: None,
                };
            }
            let Some(meta) = find_meta(&arg) else {
                return ConsoleResult {
                    ok: false,
                    output: format!("Неизвестное приложение «{arg}»."),
                    theme_changed: None,
                };
            };
            match stop_app_impl(meta) {
                Ok(msg) => ConsoleResult { ok: true, output: msg, theme_changed: None },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            }
        }
        "theme" => {
            if arg.is_empty() {
                return ConsoleResult {
                    ok: false,
                    output: "Укажите тему, например: theme liquid-glass или theme crystal-light".to_string(),
                    theme_changed: None,
                };
            }
            match write_shared_theme(&arg) {
                Ok(()) => ConsoleResult {
                    ok: true,
                    output: format!("Тема переключена для всего Rust Suite: {arg}"),
                    theme_changed: Some(arg),
                },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            }
        }
        "apk" => {
            let meta = find_meta("android").unwrap();
            match launch_app_impl(meta) {
                Ok(msg) => ConsoleResult { ok: true, output: msg, theme_changed: None },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            }
        }
        "folder" | "dir" => match open_install_folder_impl() {
            Ok(msg) => ConsoleResult { ok: true, output: msg, theme_changed: None },
            Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
        },
        "autostart" => match arg.as_str() {
            "on" | "1" | "true" => match set_autostart_impl(true) {
                Ok(_) => ConsoleResult { ok: true, output: "Автозапуск включён.".to_string(), theme_changed: None },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            },
            "off" | "0" | "false" => match set_autostart_impl(false) {
                Ok(_) => ConsoleResult { ok: true, output: "Автозапуск выключен.".to_string(), theme_changed: None },
                Err(e) => ConsoleResult { ok: false, output: e, theme_changed: None },
            },
            _ => ConsoleResult {
                ok: true,
                output: format!(
                    "Автозапуск сейчас: {}",
                    if get_autostart_impl() { "включён" } else { "выключен" }
                ),
                theme_changed: None,
            },
        },
        _ => ConsoleResult {
            ok: false,
            output: format!("Неизвестная команда «{cmd}». Введите help для списка команд."),
            theme_changed: None,
        },
    }
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let txt = fs::read_to_string(shared_theme_path()).ok()?;
    let val: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    write_shared_theme(&theme)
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
fn get_suite_status() -> Vec<AppStatusDto> {
    collect_status()
}

#[tauri::command]
fn launch_suite_app(id: String) -> Result<String, String> {
    let meta = find_meta(&id).ok_or_else(|| format!("Неизвестное приложение: {id}"))?;
    launch_app_impl(meta)
}

#[tauri::command]
fn stop_suite_app(id: String) -> Result<String, String> {
    let meta = find_meta(&id).ok_or_else(|| format!("Неизвестное приложение: {id}"))?;
    stop_app_impl(meta)
}

#[tauri::command]
fn launch_all_apps() -> Result<String, String> {
    Ok(execute_console_cmd("open all").output)
}

#[tauri::command]
fn stop_all_apps() -> Result<String, String> {
    Ok(execute_console_cmd("stop all").output)
}

#[tauri::command]
fn run_console_command(input: String) -> ConsoleResult {
    execute_console_cmd(&input)
}

#[tauri::command]
fn get_autostart() -> bool {
    get_autostart_impl()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    set_autostart_impl(enabled)
}

#[tauri::command]
fn open_install_folder() -> Result<String, String> {
    open_install_folder_impl()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_theme(Some(tauri::Theme::Dark));
                let _ = win.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_shared_theme,
            set_shared_theme,
            set_window_theme,
            get_suite_status,
            launch_suite_app,
            stop_suite_app,
            launch_all_apps,
            stop_all_apps,
            run_console_command,
            get_autostart,
            set_autostart,
            open_install_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-suite-hub");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_tasklist_parser_and_console_help_work() {
        let sample = "\"task-manager.exe\",\"1234\",\"Console\",\"1\",\"45,678 K\"\r\n\
                      \"rust-harness.exe\",\"5678\",\"Console\",\"1\",\"120\u{a0}000 КБ\"\r\n";
        let map = parse_tasklist_csv(sample);
        assert_eq!(map.get("task-manager.exe").unwrap().0, 1234);
        assert!(map.get("task-manager.exe").unwrap().1 > 40.0);
        assert!(map.get("rust-harness.exe").unwrap().1 > 100.0);

        let help = execute_console_cmd("help");
        assert!(help.ok && help.output.contains("status") && help.output.contains("open"));
    }

    #[test]
    fn console_command_routing_works() {
        assert!(find_meta("taskmgr").is_some());
        assert!(find_meta("tm").is_some());
        assert!(find_meta("ai").is_some());
        assert!(find_meta("apk").is_some());
        assert!(find_meta("unknown_app").is_none());

        let bad = execute_console_cmd("foobar");
        assert!(!bad.ok);
        let no_arg = execute_console_cmd("open");
        assert!(!no_arg.ok);
        let status = execute_console_cmd("status");
        assert!(status.ok && status.output.contains("taskmgr"));
    }
}
