use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde::Serialize;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SetForegroundWindow,
    ShowWindow, GWL_EXSTYLE, HWND_BROADCAST, SC_MONITORPOWER, SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE,
    WM_CLOSE, WM_SYSCOMMAND, WS_EX_TOOLWINDOW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, Default)]
pub struct RawSystemTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemStats {
    pub used_gb: f64,
    pub total_gb: f64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PowerStats {
    pub on_ac: bool,
    pub battery_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopApp {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub exe_name: String,
    pub mem_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub mem_mb: f64,
    pub threads: u32,
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn utf16_slice_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn get_system_times() -> Result<RawSystemTimes, String> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: valid writable pointers to stack FILETIME structs
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user))
            .map_err(|e| format!("GetSystemTimes failed: {e}"))?;
    }
    Ok(RawSystemTimes {
        idle: filetime_to_u64(idle),
        kernel: filetime_to_u64(kernel),
        user: filetime_to_u64(user),
    })
}

pub fn get_memory_stats() -> MemStats {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: valid struct with dwLength initialized
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok();
    if !ok || status.ullTotalPhys == 0 {
        return MemStats {
            used_gb: 0.0,
            total_gb: 0.0,
            percent: 0.0,
        };
    }
    let total_gb = status.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
    let avail_gb = status.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
    let used_gb = (total_gb - avail_gb).max(0.0);
    let percent = ((used_gb / total_gb) * 100.0).clamp(0.0, 100.0);
    MemStats {
        used_gb: (used_gb * 10.0).round() / 10.0,
        total_gb: (total_gb * 10.0).round() / 10.0,
        percent: (percent * 10.0).round() / 10.0,
    }
}

pub fn get_power_stats() -> PowerStats {
    let mut ps = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid writable pointer
    if unsafe { GetSystemPowerStatus(&mut ps) }.is_ok() {
        let on_ac = ps.ACLineStatus != 0;
        let battery_percent = if ps.BatteryLifePercent <= 100 {
            Some(ps.BatteryLifePercent)
        } else {
            None
        };
        PowerStats {
            on_ac,
            battery_percent,
        }
    } else {
        PowerStats {
            on_ac: true,
            battery_percent: None,
        }
    }
}

pub fn uptime_seconds() -> u64 {
    // SAFETY: pure WinAPI call with no pointers
    unsafe { GetTickCount64() / 1000 }
}

pub fn local_hms_now() -> String {
    // SAFETY: writes current local system time into stack SYSTEMTIME struct
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

fn get_window_title(hwnd: HWND) -> String {
    // SAFETY: reads window text into local buffer
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn foreground_window_title() -> String {
    // SAFETY: reads foreground HWND and its title
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        String::new()
    } else {
        get_window_title(hwnd)
    }
}

fn query_process_meta(pid: u32) -> (String, f64) {
    if pid == 0 {
        return (String::new(), 0.0);
    }
    // SAFETY: handle is always closed before return
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), 0.0);
        };
        let mut exe_name = String::new();
        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size)
            .is_ok()
        {
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            exe_name = Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(full);
        }
        let mut mem_mb = 0.0;
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(h, &mut pmc, pmc.cb).is_ok() {
            mem_mb = (pmc.WorkingSetSize as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        }
        let _ = CloseHandle(h);
        (exe_name, mem_mb)
    }
}

struct EnumAppsCtx {
    self_pid: u32,
    out: Vec<DesktopApp>,
}

unsafe extern "system" fn enum_apps_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumAppsCtx);
    if !IsWindowVisible(hwnd).as_bool() {
        return true.into();
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return true.into();
    }
    let title = get_window_title(hwnd);
    let trimmed = title.trim();
    if trimmed.is_empty()
        || trimmed == "Program Manager"
        || trimmed == "Settings"
        || trimmed == "Windows Input Experience"
    {
        return true.into();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.self_pid {
        return true.into();
    }
    let (exe_name, mem_mb) = query_process_meta(pid);
    ctx.out.push(DesktopApp {
        hwnd: hwnd.0 as isize,
        pid,
        title: trimmed.to_string(),
        exe_name,
        mem_mb,
    });
    true.into()
}

pub fn enumerate_open_apps(self_pid: u32) -> Vec<DesktopApp> {
    let mut ctx = EnumAppsCtx {
        self_pid,
        out: Vec::new(),
    };
    // SAFETY: EnumWindows invokes callback synchronously while ctx lives on stack
    unsafe {
        let _ = EnumWindows(Some(enum_apps_proc), LPARAM((&mut ctx as *mut EnumAppsCtx) as isize));
    }
    ctx.out.sort_by(|a, b| {
        b.mem_mb
            .partial_cmp(&a.mem_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    ctx.out
}

pub fn enumerate_top_processes(limit: usize) -> Vec<ProcEntry> {
    let mut list = Vec::new();
    // SAFETY: snapshot handle is closed before returning
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return list;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let name = utf16_slice_to_string(&entry.szExeFile);
                let threads = entry.cntThreads;
                let mem_mb = if pid > 4 { query_process_meta(pid).1 } else { 0.0 };
                list.push(ProcEntry {
                    pid,
                    name,
                    mem_mb,
                    threads,
                });
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    list.sort_by(|a, b| {
        b.mem_mb
            .partial_cmp(&a.mem_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list.truncate(limit);
    list
}

pub fn close_window_graceful(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    // SAFETY: posts WM_CLOSE asynchronously to the target window
    unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}

pub fn focus_window(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let h = HWND(hwnd as *mut _);
    // SAFETY: restores and requests foreground focus
    unsafe {
        let _ = ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h).as_bool()
    }
}

pub fn is_critical_process_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "system"
            | "registry"
            | "csrss.exe"
            | "wininit.exe"
            | "winlogon.exe"
            | "lsass.exe"
            | "services.exe"
            | "smss.exe"
            | "dwm.exe"
    )
}

pub fn kill_process(pid: u32) -> Result<(), String> {
    if pid <= 4 {
        return Err("Системный процесс защищён от завершения.".to_string());
    }
    let (name, _) = query_process_meta(pid);
    if is_critical_process_name(&name) {
        return Err(format!("Критический процесс «{name}» защищён от завершения."));
    }
    // SAFETY: opens process with terminate rights and always closes handle
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|e| format!("Не удалось открыть процесс PID {pid}: {e}"))?;
        let res = windows::Win32::System::Threading::TerminateProcess(h, 1);
        let _ = CloseHandle(h);
        res.map_err(|e| format!("Не удалось завершить процесс PID {pid}: {e}"))
    }
}

/* ================= MEDIA / KEYBOARD / MOUSE (SendInput) ================= */

fn make_vk_input(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn send_vk_tap(vk: u16) {
    let inputs = [make_vk_input(vk, false), make_vk_input(vk, true)];
    // SAFETY: valid slice of INPUT structs
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_hotkey(combo: &str) -> Result<(), String> {
    let (mods, key): (&[u16], u16) = match combo.trim().to_lowercase().as_str() {
        "alt_f4" => (&[0x12], 0x73),    // Alt + F4
        "win_d" => (&[0x5B], 0x44),     // Win + D
        "alt_tab" => (&[0x12], 0x09),   // Alt + Tab
        "ctrl_w" => (&[0x11], 0x57),    // Ctrl + W
        "win_l" => {
            let _ = power_action("lock", 0)?;
            return Ok(());
        }
        "enter" => (&[], 0x0D),
        "esc" | "escape" => (&[], 0x1B),
        "space" => (&[], 0x20),
        "backspace" => (&[], 0x08),
        "up" => (&[], 0x26),
        "down" => (&[], 0x28),
        "left" => (&[], 0x25),
        "right" => (&[], 0x27),
        other => return Err(format!("Неизвестная комбинация: {other}")),
    };
    let mut inputs = Vec::with_capacity(mods.len() * 2 + 2);
    for &m in mods {
        inputs.push(make_vk_input(m, false));
    }
    inputs.push(make_vk_input(key, false));
    inputs.push(make_vk_input(key, true));
    for &m in mods.iter().rev() {
        inputs.push(make_vk_input(m, true));
    }
    // SAFETY: valid slice of INPUT structs
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
    Ok(())
}

pub fn send_unicode_text(text: &str) {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16().take(512) {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        // SAFETY: valid slice of INPUT structs
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

pub fn move_mouse_relative(dx: i32, dy: i32) {
    let input = [INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }];
    // SAFETY: valid INPUT slice
    unsafe {
        let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn mouse_click(button: &str) {
    let make = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs: Vec<INPUT> = match button.trim().to_lowercase().as_str() {
        "right" => vec![make(MOUSEEVENTF_RIGHTDOWN), make(MOUSEEVENTF_RIGHTUP)],
        "double" => vec![
            make(MOUSEEVENTF_LEFTDOWN),
            make(MOUSEEVENTF_LEFTUP),
            make(MOUSEEVENTF_LEFTDOWN),
            make(MOUSEEVENTF_LEFTUP),
        ],
        _ => vec![make(MOUSEEVENTF_LEFTDOWN), make(MOUSEEVENTF_LEFTUP)],
    };
    // SAFETY: valid INPUT slice
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn mouse_scroll(delta: i32) {
    let input = [INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }];
    // SAFETY: valid INPUT slice
    unsafe {
        let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn media_action(action: &str) -> Result<(), String> {
    let vk = match action.trim().to_lowercase().as_str() {
        "play_pause" => 0xB3, // VK_MEDIA_PLAY_PAUSE
        "next" => 0xB0,       // VK_MEDIA_NEXT_TRACK
        "prev" => 0xB1,       // VK_MEDIA_PREV_TRACK
        "stop" => 0xB2,       // VK_MEDIA_STOP
        "mute" => 0xAD,       // VK_VOLUME_MUTE
        "vol_down" => 0xAE,   // VK_VOLUME_DOWN
        "vol_up" => 0xAF,     // VK_VOLUME_UP
        other => return Err(format!("Неизвестное медиа-действие: {other}")),
    };
    send_vk_tap(vk);
    Ok(())
}

pub fn turn_monitor_off() {
    // SAFETY: broadcasts SC_MONITORPOWER (2 = off)
    unsafe {
        let _ = PostMessageW(
            Some(HWND_BROADCAST),
            WM_SYSCOMMAND,
            WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        );
    }
}

/* ================= SCREEN PREVIEW (GDI -> PNG) ================= */

pub fn capture_screen_png(max_w: u32) -> Result<Vec<u8>, String> {
    // SAFETY: all GDI handles are released/deleted on every exit path
    unsafe {
        let src_w = GetSystemMetrics(SM_CXSCREEN);
        let src_h = GetSystemMetrics(SM_CYSCREEN);
        if src_w <= 0 || src_h <= 0 {
            return Err("Не удалось определить разрешение экрана.".to_string());
        }
        let hdc_screen = GetDC(None);
        if hdc_screen.0.is_null() {
            return Err("GetDC вернул null.".to_string());
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.0.is_null() {
            ReleaseDC(None, hdc_screen);
            return Err("CreateCompatibleDC не удался.".to_string());
        }
        let hbmp = CreateCompatibleBitmap(hdc_screen, src_w, src_h);
        if hbmp.0.is_null() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return Err("CreateCompatibleBitmap не удался.".to_string());
        }
        let old = SelectObject(hdc_mem, hbmp.into());
        let bitblt_res = BitBlt(hdc_mem, 0, 0, src_w, src_h, Some(hdc_screen), 0, 0, SRCCOPY);
        if bitblt_res.is_err() {
            let _ = SelectObject(hdc_mem, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return Err("BitBlt не смог захватить экран.".to_string());
        }

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: src_w,
                biHeight: -src_h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (src_w as usize) * (src_h as usize) * 4];
        let lines = GetDIBits(
            hdc_mem,
            hbmp,
            0,
            src_h as u32,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );

        let _ = SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if lines == 0 {
            return Err("GetDIBits вернул 0 строк.".to_string());
        }

        let uw = src_w as u32;
        let uh = src_h as u32;
        let out_w = max_w.clamp(160, 1280).min(uw);
        let out_h = ((uh as f64) * (out_w as f64) / (uw as f64)).round().max(1.0) as u32;

        let mut rgb = vec![0u8; (out_w as usize) * (out_h as usize) * 3];
        for y in 0..out_h {
            let sy = ((y as u64) * (uh as u64) / (out_h as u64)) as usize;
            for x in 0..out_w {
                let sx = ((x as u64) * (uw as u64) / (out_w as u64)) as usize;
                let si = (sy * (uw as usize) + sx) * 4;
                let di = ((y as usize) * (out_w as usize) + (x as usize)) * 3;
                rgb[di] = bgra[si + 2];
                rgb[di + 1] = bgra[si + 1];
                rgb[di + 2] = bgra[si];
            }
        }

        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, out_w, out_h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc
                .write_header()
                .map_err(|e| format!("PNG header error: {e}"))?;
            writer
                .write_image_data(&rgb)
                .map_err(|e| format!("PNG write error: {e}"))?;
        }
        Ok(png_bytes)
    }
}

/* ================= POWER & APP LAUNCHERS ================= */

pub fn power_action(action: &str, delay_secs: u32) -> Result<String, String> {
    let act = action.trim().to_lowercase();
    match act.as_str() {
        "shutdown" => {
            let st = Command::new("shutdown.exe")
                .args(["/s", "/t", &delay_secs.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Ошибка shutdown.exe: {e}"))?;
            if st.success() {
                if delay_secs == 0 {
                    Ok("Выключение ПК запущено".to_string())
                } else {
                    Ok(format!("Выключение запланировано через {delay_secs} сек"))
                }
            } else {
                Err("Не удалось запланировать выключение (возможно, таймер уже активен).".to_string())
            }
        }
        "restart" => {
            let st = Command::new("shutdown.exe")
                .args(["/r", "/t", &delay_secs.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Ошибка shutdown.exe: {e}"))?;
            if st.success() {
                Ok(if delay_secs == 0 {
                    "Перезагрузка ПК запущена".to_string()
                } else {
                    format!("Перезагрузка запланирована через {delay_secs} сек")
                })
            } else {
                Err("Не удалось запустить перезагрузку.".to_string())
            }
        }
        "cancel_shutdown" => {
            let _ = Command::new("shutdown.exe")
                .arg("/a")
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            Ok("Таймер выключения/перезагрузки отменён".to_string())
        }
        "sleep" => {
            Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Ошибка сна: {e}"))?;
            Ok("Компьютер переходит в сон".to_string())
        }
        "hibernate" => {
            Command::new("shutdown.exe")
                .arg("/h")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Ошибка гибернации: {e}"))?;
            Ok("Гибернация запущена".to_string())
        }
        "lock" => {
            Command::new("rundll32.exe")
                .arg("user32.dll,LockWorkStation")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Ошибка блокировки: {e}"))?;
            Ok("Экран заблокирован".to_string())
        }
        "monitor_off" => {
            turn_monitor_off();
            Ok("Монитор выключен".to_string())
        }
        other => Err(format!("Неизвестное действие питания: {other}")),
    }
}

pub fn launch_app(target: &str) -> Result<String, String> {
    let t = target.trim();
    if t.is_empty() {
        return Err("Пустая цель запуска.".to_string());
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        Command::new("cmd.exe")
            .args(["/C", "start", "", t])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        return Ok(format!("Открыто: {t}"));
    }

    let (exe, label): (&str, &str) = match t.to_lowercase().as_str() {
        "explorer" => (
            "C:\\rust-explorer\\src-tauri\\target\\release\\rust-explorer.exe",
            "Проводник Rust",
        ),
        "taskmgr" => (
            "C:\\task-manager\\src-tauri\\target\\release\\task-manager.exe",
            "Диспетчер задач",
        ),
        "harness" => (
            "C:\\rust-harness\\src-tauri\\target\\release\\rust-harness.exe",
            "Rust Harness",
        ),
        "taskbar" => (
            "C:\\rust-taskbar\\src-tauri\\target\\release\\rust-taskbar.exe",
            "Rust Taskbar",
        ),
        "notepad" => ("notepad.exe", "Блокнот"),
        "calc" => ("calc.exe", "Калькулятор"),
        "terminal" => ("powershell.exe", "PowerShell"),
        "browser" => {
            Command::new("cmd.exe")
                .args(["/C", "start", "", "https://google.com"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Ошибка запуска браузера: {e}"))?;
            return Ok("Открыт браузер".to_string());
        }
        other => return Err(format!("Неизвестное приложение: {other}")),
    };

    if exe.contains('\\') && !Path::new(exe).exists() {
        return Err(format!("Файл не найден: {exe}"));
    }
    Command::new(exe)
        .spawn()
        .map_err(|e| format!("Не удалось запустить {label}: {e}"))?;
    Ok(format!("Запущено: {label}"))
}
