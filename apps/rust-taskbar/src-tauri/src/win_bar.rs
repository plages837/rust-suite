use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowW, GetForegroundWindow, GetIconInfo, GetSystemMetrics,
    GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow,
    GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct OwnedHIcon(HICON);
impl Drop for OwnedHIcon {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

struct OwnedGdiObj(HGDIOBJ);
impl Drop for OwnedGdiObj {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

struct OwnedScreenDC(HDC);
impl Drop for OwnedScreenDC {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }
}

#[inline]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[derive(Debug, Clone, Copy)]
pub struct RawSystemTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PowerStatusInfo {
    pub on_ac: bool,
    pub has_battery: bool,
    pub battery_percent: Option<u8>,
    pub charging: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskbarWindow {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub app_name: String,
    pub exe_path: String,
    pub is_active: bool,
    pub is_minimized: bool,
}

pub fn get_primary_screen_size() -> (i32, i32) {
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    (w, h)
}

pub fn get_system_times() -> Result<RawSystemTimes, String> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
        .map_err(|e| format!("GetSystemTimes failed: {e}"))?;
    Ok(RawSystemTimes {
        idle: filetime_to_u64(idle),
        kernel: filetime_to_u64(kernel),
        user: filetime_to_u64(user),
    })
}

pub fn get_memory_percent() -> f64 {
    let mut ms = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut ms) }.is_ok() && ms.ullTotalPhys > 0 {
        let used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys);
        ((used as f64 / ms.ullTotalPhys as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub fn get_power_status() -> PowerStatusInfo {
    let mut sps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut sps) }.is_err() {
        return PowerStatusInfo {
            on_ac: true,
            has_battery: false,
            battery_percent: None,
            charging: false,
        };
    }
    let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
    let battery_percent = if has_battery && sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };
    PowerStatusInfo {
        on_ac: sps.ACLineStatus == 1,
        has_battery,
        battery_percent,
        charging: has_battery && (sps.BatteryFlag & 8) != 0,
    }
}

fn query_exe_path(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let Ok(raw) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return String::new();
    };
    let guard = OwnedHandle(raw);
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(guard.0, PROCESS_NAME_WIN32, PWSTR::from_raw(buf.as_mut_ptr()), &mut len) }.is_ok() {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

struct EnumCtx {
    self_pid: u32,
    fg_hwnd: isize,
    out: Vec<TaskbarWindow>,
}

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }
    let has_owner = GetWindow(hwnd, GW_OWNER).map(|h| !h.0.is_null()).unwrap_or(false);
    if has_owner && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return BOOL(1);
    }
    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return BOOL(1);
    }
    let mut title_buf = vec![0u16; (title_len + 1) as usize];
    let got = GetWindowTextW(hwnd, &mut title_buf);
    if got <= 0 {
        return BOOL(1);
    }
    let title = String::from_utf16_lossy(&title_buf[..got as usize]).trim().to_string();
    if title.is_empty() || title == "Program Manager" || title == "Windows Input Experience" || title == "Settings" && ex_style == 0 {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.self_pid {
        return BOOL(1);
    }
    let exe_path = query_exe_path(pid);
    let app_name = Path::new(&exe_path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| title.clone());
    let is_minimized = IsIconic(hwnd).as_bool();
    let is_active = (hwnd.0 as isize) == ctx.fg_hwnd && !is_minimized;

    ctx.out.push(TaskbarWindow {
        hwnd: hwnd.0 as isize,
        pid,
        title,
        app_name,
        exe_path,
        is_active,
        is_minimized,
    });
    BOOL(1)
}

pub fn enumerate_taskbar_windows(self_pid: u32) -> Vec<TaskbarWindow> {
    let fg = unsafe { GetForegroundWindow() }.0 as isize;
    let mut ctx = EnumCtx {
        self_pid,
        fg_hwnd: fg,
        out: Vec::with_capacity(24),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_win_cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.out.sort_by(|a, b| a.hwnd.cmp(&b.hwnd));
    ctx.out
}

pub fn toggle_or_focus_window(hwnd_raw: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Err("Окно уже закрыто".to_string());
    }
    let fg = unsafe { GetForegroundWindow() };
    let minimized = unsafe { IsIconic(hwnd) }.as_bool();
    if minimized {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    } else if fg == hwnd {
        unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
    } else {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    Ok(())
}

pub fn close_window(hwnd_raw: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Ok(());
    }
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }
        .map_err(|e| format!("Не удалось закрыть окно: {e}"))
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn send_media_key(action: &str) -> Result<(), String> {
    let inputs: Vec<INPUT> = match action {
        "mute" => vec![key_input(VK_VOLUME_MUTE, false), key_input(VK_VOLUME_MUTE, true)],
        "vol_down" => vec![key_input(VK_VOLUME_DOWN, false), key_input(VK_VOLUME_DOWN, true)],
        "vol_up" => vec![key_input(VK_VOLUME_UP, false), key_input(VK_VOLUME_UP, true)],
        "play_pause" => vec![key_input(VK_MEDIA_PLAY_PAUSE, false), key_input(VK_MEDIA_PLAY_PAUSE, true)],
        "prev" => vec![key_input(VK_MEDIA_PREV_TRACK, false), key_input(VK_MEDIA_PREV_TRACK, true)],
        "next" => vec![key_input(VK_MEDIA_NEXT_TRACK, false), key_input(VK_MEDIA_NEXT_TRACK, true)],
        "show_desktop" => vec![
            key_input(VK_LWIN, false),
            key_input(VIRTUAL_KEY(0x44), false), // 'D'
            key_input(VIRTUAL_KEY(0x44), true),
            key_input(VK_LWIN, true),
        ],
        _ => return Err(format!("Неизвестная команда: {action}")),
    };
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent == 0 {
        Err("SendInput не отправил клавишу".to_string())
    } else {
        Ok(())
    }
}

pub fn get_keyboard_layout_code() -> String {
    let fg = unsafe { GetForegroundWindow() };
    let tid = if !fg.0.is_null() {
        unsafe { GetWindowThreadProcessId(fg, None) }
    } else {
        0
    };
    let hkl = unsafe { GetKeyboardLayout(tid) };
    let lang = (hkl.0 as usize) & 0x03FF;
    match lang {
        0x19 => "RU",
        0x09 => "EN",
        0x22 => "UK",
        0x23 => "BE",
        0x07 => "DE",
        0x0C => "FR",
        0x0A => "ES",
        0x10 => "IT",
        0x11 => "JA",
        0x04 => "ZH",
        _ => "EN",
    }
    .to_string()
}

pub fn switch_keyboard_layout() -> Result<(), String> {
    let inputs = [
        key_input(VK_LMENU, false),
        key_input(VK_LSHIFT, false),
        key_input(VK_LSHIFT, true),
        key_input(VK_LMENU, true),
    ];
    let _ = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    Ok(())
}

pub fn set_native_taskbar_visible(visible: bool) {
    let cmd = if visible { SW_SHOW } else { SW_HIDE };
    for class_name in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let w = to_wide(class_name);
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::from_raw(w.as_ptr()), PCWSTR::null()) } {
            if !hwnd.0.is_null() {
                unsafe {
                    let _ = ShowWindow(hwnd, cmd);
                }
            }
        }
    }
}

pub fn shell_execute(verb: &str, file: &str, params: Option<&str>) -> Result<(), String> {
    let vw = to_wide(verb);
    let fw = to_wide(file);
    let pw = params.map(to_wide);
    let pptr = pw.as_ref().map(|v| PCWSTR::from_raw(v.as_ptr())).unwrap_or(PCWSTR::null());
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(vw.as_ptr()),
            PCWSTR::from_raw(fw.as_ptr()),
            pptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        Err(format!("Не удалось открыть «{file}»"))
    } else {
        Ok(())
    }
}

pub fn extract_file_icon_data_url(path: &str, large: bool) -> Option<String> {
    let p = path.trim();
    if p.is_empty() || !Path::new(p).exists() {
        return None;
    }
    let pw = to_wide(p);
    let mut sfi: SHFILEINFOW = unsafe { zeroed() };
    let flags = SHGFI_ICON | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR::from_raw(pw.as_ptr()),
            Default::default(),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok == 0 || sfi.hIcon.0.is_null() {
        return None;
    }
    let icon = OwnedHIcon(sfi.hIcon);
    let mut ii = ICONINFO::default();
    if unsafe { GetIconInfo(icon.0, &mut ii) }.is_err() {
        return None;
    }
    let c_guard = OwnedGdiObj(HGDIOBJ(ii.hbmColor.0));
    let m_guard = OwnedGdiObj(HGDIOBJ(ii.hbmMask.0));
    let target = if !ii.hbmColor.0.is_null() { ii.hbmColor } else { ii.hbmMask };
    if target.0.is_null() {
        return None;
    }
    let mut bm = BITMAP::default();
    if unsafe { GetObjectW(HGDIOBJ(target.0), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void)) } == 0 {
        return None;
    }
    let w = bm.bmWidth.max(0) as usize;
    let h = if ii.hbmColor.0.is_null() { (bm.bmHeight / 2).max(1) as usize } else { bm.bmHeight.max(0) as usize };
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return None;
    }
    let dc = OwnedScreenDC(unsafe { GetDC(None) });
    if dc.0 .0.is_null() {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; w * h * 4];
    if unsafe { GetDIBits(dc.0, target, 0, h as u32, Some(bgra.as_mut_ptr() as *mut c_void), &mut bmi, DIB_RGB_COLORS) } == 0 {
        return None;
    }
    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    if !has_alpha {
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    drop(m_guard);
    drop(c_guard);

    let mut png_bytes = Vec::with_capacity(w * h);
    {
        let mut enc = png::Encoder::new(&mut png_bytes, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&bgra).ok()?;
    }
    Some(format!("data:image/png;base64,{}", BASE64.encode(png_bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    #[test]
    fn taskbar_winapi_works_without_handle_leaks() {
        let (sw, sh) = get_primary_screen_size();
        assert!(sw >= 800 && sh >= 600);
        let _ = get_system_times().expect("times");
        let mem = get_memory_percent();
        assert!(mem > 0.0 && mem <= 100.0);
        let _ = get_power_status();
        let _ = get_keyboard_layout_code();
        let self_exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let icon = extract_file_icon_data_url(&self_exe, true);
        assert!(icon.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));

        let mut before = 0u32;
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut before).unwrap(); }
        for _ in 0..20 {
            let _ = enumerate_taskbar_windows(std::process::id());
            let _ = get_system_times();
            let _ = get_memory_percent();
            let _ = get_power_status();
            let _ = extract_file_icon_data_url(&self_exe, false);
        }
        let mut after = 0u32;
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut after).unwrap(); }
        assert!(after <= before + 4, "possible handle leak: before={before} after={after}");
    }
}
