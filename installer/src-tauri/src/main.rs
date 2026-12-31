#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use zip::ZipArchive;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PAYLOAD_ZIP: &[u8] = include_bytes!("../payload/rust-suite-payload.zip");

#[derive(Clone, Copy)]
struct ComponentMeta {
    id: &'static str,
    file: &'static str,
    name: &'static str,
    desc: &'static str,
    required: bool,
}

const COMPONENTS: &[ComponentMeta] = &[
    ComponentMeta {
        id: "hub",
        file: "rust-suite-hub.exe",
        name: "Rust Suite Hub",
        desc: "Общая консоль и единый лаунчер всех приложений",
        required: true,
    },
    ComponentMeta {
        id: "taskmgr",
        file: "task-manager.exe",
        name: "Диспетчер задач",
        desc: "Процессы, CPU/RAM/DXGI GPU, порты и свойства WinAPI",
        required: false,
    },
    ComponentMeta {
        id: "explorer",
        file: "rust-explorer.exe",
        name: "Проводник Rust",
        desc: "Вкладки, поиск на Rust, архиватор, плеер и дубликаты",
        required: false,
    },
    ComponentMeta {
        id: "taskbar",
        file: "rust-taskbar.exe",
        name: "Rust Taskbar",
        desc: "Плавающая панель задач с Пуск и 22 темами Liquid Glass",
        required: false,
    },
    ComponentMeta {
        id: "harness",
        file: "rust-harness.exe",
        name: "Rust Harness AI",
        desc: "ИИ-агент без лагов с кастомными API и браузером",
        required: false,
    },
    ComponentMeta {
        id: "remote",
        file: "rust-remote.exe",
        name: "Rust Remote (ПК-сервер)",
        desc: "Пульт управления ПК с телефона по Wi-Fi + QR-код",
        required: false,
    },
    ComponentMeta {
        id: "android",
        file: "RustRemote.apk",
        name: "Rust Remote Android (APK)",
        desc: "Нативное приложение Kotlin + Jetpack Compose для телефона",
        required: false,
    },
];

#[derive(Debug, Clone, Serialize)]
struct ComponentDto {
    id: String,
    file: String,
    name: String,
    desc: String,
    required: bool,
    size_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
struct InstallerMeta {
    version: String,
    default_dir: String,
    components: Vec<ComponentDto>,
}

#[derive(Debug, Clone, Deserialize)]
struct InstallOptions {
    install_dir: String,
    selected_ids: Vec<String>,
    desktop_shortcut: bool,
    start_menu: bool,
    autostart: bool,
}

#[derive(Debug, Clone, Serialize)]
struct InstallProgress {
    percent: u8,
    step: String,
    file: String,
}

#[derive(Debug, Clone, Serialize)]
struct InstallSummary {
    install_dir: String,
    installed_count: usize,
    total_mb: f64,
    hub_path: String,
}

fn default_install_dir() -> String {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("C:\\"));
    base.join("Programs").join("RustSuite").to_string_lossy().to_string()
}

fn read_payload_sizes() -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Ok(mut zip) = ZipArchive::new(Cursor::new(PAYLOAD_ZIP)) else {
        return map;
    };
    for i in 0..zip.len() {
        if let Ok(entry) = zip.by_index(i) {
            map.insert(entry.name().to_string(), entry.size());
        }
    }
    map
}

fn create_shortcut(lnk_path: &Path, target_path: &Path, work_dir: &Path, desc: &str) -> Result<(), String> {
    let esc = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = '{}'; \
         $s.Save()",
        esc(&lnk_path.to_string_lossy()),
        esc(&target_path.to_string_lossy()),
        esc(&work_dir.to_string_lossy()),
        esc(desc),
    );
    let st = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Ошибка создания ярлыка: {e}"))?;
    if !st.success() {
        return Err("PowerShell не смог создать ярлык.".to_string());
    }
    Ok(())
}

fn write_uninstaller_script(dir: &Path) -> Result<(), String> {
    let esc_dir = dir.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$ErrorActionPreference = 'SilentlyContinue'\r\n\
         $dir = '{esc_dir}'\r\n\
         @('rust-suite-hub','task-manager','rust-explorer','rust-taskbar','rust-harness','rust-remote') | ForEach-Object {{ Stop-Process -Name $_ -Force }}\r\n\
         Start-Sleep -Milliseconds 350\r\n\
         Remove-Item (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Rust Suite Hub.lnk') -Force\r\n\
         Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Rust Suite') -Recurse -Force\r\n\
         reg.exe delete 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' /v RustSuiteHub /f | Out-Null\r\n\
         reg.exe delete 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\RustSuite' /f | Out-Null\r\n\
         Start-Process cmd.exe -ArgumentList ('/c timeout /t 2 /nobreak >nul & rmdir /s /q \"' + $dir + '\"') -WindowStyle Hidden\r\n"
    );
    fs::write(dir.join("uninstall.ps1"), ps).map_err(|e| format!("Ошибка записи деинсталлятора: {e}"))
}

fn register_uninstall_entry(dir: &Path, total_kb: u64) {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RustSuite";
    let uninst = format!(
        "powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
        dir.join("uninstall.ps1").display()
    );
    let hub_exe = dir.join("rust-suite-hub.exe").to_string_lossy().to_string();
    let loc = dir.to_string_lossy().to_string();
    let sz = total_kb.to_string();
    let entries = [
        ("DisplayName", "REG_SZ", "Rust Suite"),
        ("DisplayVersion", "REG_SZ", "1.0.0"),
        ("Publisher", "REG_SZ", "Rust Suite (plages837)"),
        ("InstallLocation", "REG_SZ", &loc),
        ("DisplayIcon", "REG_SZ", &hub_exe),
        ("UninstallString", "REG_SZ", &uninst),
        ("EstimatedSize", "REG_DWORD", &sz),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ];
    for (name, ty, val) in entries {
        let _ = Command::new("reg.exe")
            .args(["add", key, "/v", name, "/t", ty, "/d", val, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

#[tauri::command]
fn get_installer_meta() -> InstallerMeta {
    let sizes = read_payload_sizes();
    let components = COMPONENTS
        .iter()
        .map(|c| {
            let bytes = sizes.get(c.file).copied().unwrap_or(0);
            ComponentDto {
                id: c.id.to_string(),
                file: c.file.to_string(),
                name: c.name.to_string(),
                desc: c.desc.to_string(),
                required: c.required,
                size_mb: (bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
            }
        })
        .collect();
    InstallerMeta {
        version: "1.0.0".to_string(),
        default_dir: default_install_dir(),
        components,
    }
}

#[tauri::command]
async fn pick_install_dir(initial: String) -> Result<Option<String>, String> {
    let mut dlg = rfd::AsyncFileDialog::new().set_title("Выберите папку для установки Rust Suite");
    let p = Path::new(initial.trim());
    if p.is_dir() {
        dlg = dlg.set_directory(p);
    }
    Ok(dlg.pick_folder().await.map(|h| h.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn run_installation(app: AppHandle, opts: InstallOptions) -> Result<InstallSummary, String> {
    let target_dir = PathBuf::from(opts.install_dir.trim());
    if target_dir.as_os_str().is_empty() {
        return Err("Укажите папку установки.".to_string());
    }
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", target_dir.display()))?;

    let mut chosen: Vec<&ComponentMeta> = COMPONENTS
        .iter()
        .filter(|c| c.required || opts.selected_ids.iter().any(|s| s == c.id))
        .collect();
    if chosen.is_empty() {
        chosen.push(&COMPONENTS[0]);
    }

    let total_items = chosen.len();
    let mut extracted_bytes = 0u64;
    let mut archive = ZipArchive::new(Cursor::new(PAYLOAD_ZIP))
        .map_err(|e| format!("Повреждён встроенный архив: {e}"))?;

    for (idx, comp) in chosen.iter().enumerate() {
        let pct = ((idx as f64 / total_items as f64) * 75.0).round() as u8 + 5;
        let _ = app.emit(
            "install-progress",
            InstallProgress {
                percent: pct,
                step: format!("Распаковка: {}...", comp.name),
                file: comp.file.to_string(),
            },
        );
        let mut entry = archive
            .by_name(comp.file)
            .map_err(|e| format!("Компонент {} не найден в архиве: {e}", comp.file))?;
        let out_path = target_dir.join(comp.file);
        let mut out_file = fs::File::create(&out_path)
            .map_err(|e| format!("Не удалось записать {}: {e}", out_path.display()))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry.read(&mut buf).map_err(|e| format!("Ошибка чтения архива: {e}"))?;
            if n == 0 {
                break;
            }
            out_file.write_all(&buf[..n]).map_err(|e| format!("Ошибка записи: {e}"))?;
            extracted_bytes += n as u64;
        }
    }

    let _ = app.emit(
        "install-progress",
        InstallProgress {
            percent: 85,
            step: "Создание деинсталлятора и ярлыков...".to_string(),
            file: "uninstall.ps1".to_string(),
        },
    );
    write_uninstaller_script(&target_dir)?;

    let hub_path = target_dir.join("rust-suite-hub.exe");
    if opts.desktop_shortcut {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let desk = PathBuf::from(profile).join("Desktop").join("Rust Suite Hub.lnk");
            let _ = create_shortcut(&desk, &hub_path, &target_dir, "Единая консоль Rust Suite");
        }
    }

    if opts.start_menu {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let menu_dir = PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Rust Suite");
            let _ = fs::create_dir_all(&menu_dir);
            for comp in chosen.iter().filter(|c| c.file.ends_with(".exe")) {
                let target = target_dir.join(comp.file);
                let lnk = menu_dir.join(format!("{}.lnk", comp.name));
                let _ = create_shortcut(&lnk, &target, &target_dir, comp.desc);
            }
        }
    }

    let _ = app.emit(
        "install-progress",
        InstallProgress {
            percent: 94,
            step: "Регистрация в системе Windows...".to_string(),
            file: "HKCU Uninstall".to_string(),
        },
    );
    register_uninstall_entry(&target_dir, extracted_bytes / 1024);

    if opts.autostart {
        let val = format!("\"{}\"", hub_path.display());
        let _ = Command::new("reg.exe")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "RustSuiteHub",
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    let _ = app.emit(
        "install-progress",
        InstallProgress {
            percent: 100,
            step: "Установка успешно завершена!".to_string(),
            file: String::new(),
        },
    );

    let _ = json!({});
    Ok(InstallSummary {
        install_dir: target_dir.to_string_lossy().to_string(),
        installed_count: chosen.len(),
        total_mb: (extracted_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
        hub_path: hub_path.to_string_lossy().to_string(),
    })
}

#[tauri::command]
fn launch_installed_hub(dir: String) -> Result<(), String> {
    let hub = Path::new(dir.trim()).join("rust-suite-hub.exe");
    Command::new(&hub)
        .spawn()
        .map_err(|e| format!("Не удалось запустить {}: {e}", hub.display()))?;
    Ok(())
}

#[tauri::command]
fn open_folder(dir: String) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(dir.trim())
        .spawn()
        .map_err(|e| format!("Не удалось открыть папку: {e}"))?;
    Ok(())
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
            get_installer_meta,
            pick_install_dir,
            run_installation,
            launch_installed_hub,
            open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-suite-installer");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_payload_zip_is_valid_and_complete() {
        let sizes = read_payload_sizes();
        for comp in COMPONENTS {
            let sz = sizes.get(comp.file).copied().unwrap_or(0);
            assert!(sz > 100_000, "Component {} missing or too small: {sz}", comp.file);
        }
    }
}
