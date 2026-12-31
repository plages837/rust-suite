use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetExtendedTcpTable, GetExtendedUdpTable, GetIfTable2, MIB_IF_TABLE2,
    MIB_TCPTABLE_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, TokenElevation, TokenUser, SID_NAME_USE,
    TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileAttributesExW,
    GetFileVersionInfoSizeW, GetFileVersionInfoW, GetLogicalDriveStringsW, GetVolumeInformationW,
    VerQueryValueW, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    GET_FILEEX_INFO_LEVELS, GetFileExInfoStandard, VS_FIXEDFILEINFO, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows::Win32::System::Diagnostics::Debug::{MiniDumpNormal, MiniDumpWriteDump};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    Thread32First, Thread32Next, MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
    REG_BINARY, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::RemoteDesktop::{
    WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW, WTSDomainName, WTSUserName,
    WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SERVER_HANDLE, WTS_SESSION_INFOW,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
    StartServiceW, ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_HANDLE,
    SC_MANAGER_ENUMERATE_SERVICE, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
    SERVICE_START, SERVICE_START_PENDING, SERVICE_STATE_ALL, SERVICE_STOP, SERVICE_STOPPED,
    SERVICE_STOP_PENDING, SERVICE_STATUS, SERVICE_WIN32,
};
use windows::Win32::System::SystemInformation::{
    GetSystemInfo, GetSystemTimeAsFileTime, GetTickCount64, GlobalMemoryStatusEx,
    IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64, IMAGE_FILE_MACHINE_I386,
    IMAGE_FILE_MACHINE_UNKNOWN, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetGuiResources, GetPriorityClass, GetProcessAffinityMask,
    GetProcessHandleCount, GetProcessIoCounters, GetProcessTimes, GetSystemTimes,
    IsWow64Process2, OpenProcess, OpenProcessToken, OpenThread, ProcessPowerThrottling,
    QueryFullProcessImageNameW, ResumeThread, SetPriorityClass, SetProcessAffinityMask,
    SetProcessInformation, SuspendThread, TerminateProcess, ABOVE_NORMAL_PRIORITY_CLASS,
    BELOW_NORMAL_PRIORITY_CLASS, GR_GDIOBJECTS, GR_USEROBJECTS, HIGH_PRIORITY_CLASS,
    IDLE_PRIORITY_CLASS, IO_COUNTERS, NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS,
    PROCESS_NAME_WIN32, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    PROCESS_TERMINATE, PROCESS_VM_READ, REALTIME_PRIORITY_CLASS, THREAD_SUSPEND_RESUME,
};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, ShellExecuteExW, ShellExecuteW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW,
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GetIconInfo, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, HICON, ICONINFO, SW_SHOWNORMAL,
};

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(
        system_information_class: u32,
        system_information: *mut c_void,
        system_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

const SYSTEM_PROCESSOR_PERFORMANCE_INFO_CLASS: u32 = 8;
const UNIX_EPOCH_OFFSET_100NS: u64 = 116_444_736_000_000_000;
const ERROR_SUCCESS_CODE: u32 = 0;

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

struct OwnedScHandle(SC_HANDLE);

impl Drop for OwnedScHandle {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

struct OwnedHKey(HKEY);

impl Drop for OwnedHKey {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

struct MibTableGuard(*mut MIB_IF_TABLE2);

impl Drop for MibTableGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                FreeMibTable(self.0 as *const c_void);
            }
        }
    }
}

struct WtsMemGuard(*mut c_void);

impl Drop for WtsMemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WTSFreeMemory(self.0);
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

pub fn extract_file_icon_data_url(path: &str, large: bool) -> Option<String> {
    if path.trim().is_empty() {
        return None;
    }
    let path_w = to_wide(path.trim().trim_matches('"'));
    let mut sfi: SHFILEINFOW = unsafe { zeroed() };
    let flags = SHGFI_ICON | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };

    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR::from_raw(path_w.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if res == 0 || sfi.hIcon.0.is_null() {
        return None;
    }
    let icon = OwnedHIcon(sfi.hIcon);

    let mut ii = ICONINFO::default();
    if unsafe { GetIconInfo(icon.0, &mut ii) }.is_err() {
        return None;
    }
    let color_guard = OwnedGdiObj(HGDIOBJ(ii.hbmColor.0));
    let mask_guard = OwnedGdiObj(HGDIOBJ(ii.hbmMask.0));

    let target_bm = if !ii.hbmColor.0.is_null() {
        ii.hbmColor
    } else if !ii.hbmMask.0.is_null() {
        ii.hbmMask
    } else {
        return None;
    };

    let mut bm = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(target_bm.0),
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        )
    };
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 || bm.bmWidth > 256 || bm.bmHeight > 256 {
        return None;
    }

    let w = bm.bmWidth as usize;
    let h = if ii.hbmColor.0.is_null() {
        (bm.bmHeight / 2).max(1) as usize
    } else {
        bm.bmHeight as usize
    };

    let dc = OwnedScreenDC(unsafe { GetDC(None) });
    if dc.0 .0.is_null() {
        return None;
    }

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bgra = vec![0u8; w * h * 4];
    let lines = unsafe {
        GetDIBits(
            dc.0,
            target_bm,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return None;
    }

    // Check if alpha channel has any non-zero pixel
    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    if !has_alpha && !ii.hbmMask.0.is_null() {
        let mut mask_bgra = vec![0u8; w * h * 4];
        let mut mask_bmi = BITMAPINFO {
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
        let ml = unsafe {
            GetDIBits(
                dc.0,
                ii.hbmMask,
                0,
                h as u32,
                Some(mask_bgra.as_mut_ptr() as *mut c_void),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            )
        };
        if ml != 0 {
            for (px, mpx) in bgra.chunks_exact_mut(4).zip(mask_bgra.chunks_exact(4)) {
                px[3] = if mpx[0] == 0 { 255 } else { 0 };
            }
        } else {
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
    }

    // BGRA -> RGBA
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    drop(mask_guard);
    drop(color_guard);

    let mut png_bytes = Vec::with_capacity(w * h);
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&bgra).ok()?;
    }

    Some(format!("data:image/png;base64,{}", BASE64.encode(png_bytes)))
}

#[inline]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn decode_utf16_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&ch| ch == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[inline]
unsafe fn decode_pwstr(ptr: PWSTR) -> String {
    if ptr.0.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.0.add(len) != 0 && len < 4096 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr.0, len))
}

#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[inline]
fn filetime_to_unix_secs(ft: FILETIME) -> Option<u64> {
    let t = filetime_to_u64(ft);
    t.checked_sub(UNIX_EPOCH_OFFSET_100NS)
        .map(|d| d / 10_000_000)
}

#[inline]
fn ticks_to_unix_secs(ticks: u64) -> Option<u64> {
    ticks
        .checked_sub(UNIX_EPOCH_OFFSET_100NS)
        .map(|d| d / 10_000_000)
}

#[derive(Debug, Clone, Copy)]
pub struct RawSystemTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RamSnapshot {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub total_mb: f64,
    pub used_mb: f64,
    pub total_gb: f64,
    pub used_gb: f64,
    pub avail_gb: f64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KernelPerfInfo {
    pub commit_used_gb: f64,
    pub commit_limit_gb: f64,
    pub cached_gb: f64,
    pub paged_pool_mb: f64,
    pub nonpaged_pool_mb: f64,
    pub handle_count: u32,
    pub process_count: u32,
    pub thread_count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskInfo {
    pub letter: String,
    pub label: String,
    pub fs_type: String,
    pub drive_type: String,
    pub total_gb: f64,
    pub used_gb: f64,
    pub free_gb: f64,
    pub percent: f64,
}

#[derive(Debug, Clone)]
pub struct RawNetInterface {
    pub luid: u64,
    pub alias: String,
    pub description: String,
    pub mac: String,
    pub link_speed_mbps: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub is_up: bool,
}

#[derive(Debug, Clone)]
pub struct CachedProcMeta {
    pub exe_path: String,
    pub user: String,
    pub arch: String,
    pub elevated: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct RawProcessSample {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub threads: u32,
    pub mem_mb: f64,
    pub private_mb: f64,
    pub handles: u32,
    pub priority_raw: u32,
    pub proc_ticks: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModuleInfo {
    pub name: String,
    pub path: String,
    pub base_addr_hex: String,
    pub size_kb: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessWindowInfo {
    pub hwnd_hex: String,
    pub title: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessProperties {
    pub pid: u32,
    pub ppid: u32,
    pub parent_name: String,
    pub name: String,
    pub exe_path: String,
    pub directory: String,
    pub user: String,
    pub arch: String,
    pub priority_key: String,
    pub priority_label: String,
    pub elevated: Option<bool>,
    pub creation_unix_secs: Option<u64>,
    pub kernel_secs: f64,
    pub user_secs: f64,
    pub threads: u32,
    pub handles: u32,
    pub working_set_mb: f64,
    pub peak_working_set_mb: f64,
    pub private_mb: f64,
    pub pagefile_mb: f64,
    pub paged_pool_kb: f64,
    pub nonpaged_pool_kb: f64,
    pub page_faults: u32,
    pub io_read_ops: u64,
    pub io_write_ops: u64,
    pub io_other_ops: u64,
    pub io_read_bytes: u64,
    pub io_write_bytes: u64,
    pub io_other_bytes: u64,
    pub file_size_bytes: Option<u64>,
    pub file_created_unix: Option<u64>,
    pub file_modified_unix: Option<u64>,
    pub file_accessed_unix: Option<u64>,
    pub file_attributes: Vec<String>,
    pub file_version: String,
    pub product_version: String,
    pub company_name: String,
    pub file_description: String,
    pub product_name: String,
    pub legal_copyright: String,
    pub original_filename: String,
    pub modules: Vec<ModuleInfo>,
    pub windows: Vec<ProcessWindowInfo>,
    pub affinity_mask: u64,
    pub system_affinity_mask: u64,
    pub logical_cores: u32,
    pub gdi_objects: u32,
    pub user_objects: u32,
    pub threads_list: Vec<ThreadItemInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThreadItemInfo {
    pub tid: u32,
    pub base_priority: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub vendor: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_gb: f64,
    pub shared_gb: f64,
    pub is_software: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PowerStatusInfo {
    pub on_ac: bool,
    pub battery_percent: Option<u8>,
    pub has_battery: bool,
    pub charging: bool,
    pub battery_saver: bool,
    pub life_secs: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetConnectionInfo {
    pub proto: String,
    pub local_addr: String,
    pub local_port: u16,
    pub remote_addr: String,
    pub remote_port: u16,
    pub state: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceInfo {
    pub name: String,
    pub display_name: String,
    pub pid: u32,
    pub state_key: String,
    pub state_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub scope: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_id: u32,
    pub user: String,
    pub domain: String,
    pub station: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DefaultTaskMgrStatus {
    pub is_default: bool,
    pub current_debugger: String,
    pub exe_path: String,
    pub is_elevated: bool,
}

const IFEO_TASKMGR_SUBKEY: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe";

fn normalize_exe_path(raw: &str) -> String {
    raw.trim().trim_matches('"').to_ascii_lowercase()
}

pub fn get_default_taskmgr_status() -> DefaultTaskMgrStatus {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let is_elevated = is_current_process_elevated();

    let subkey = to_wide(IFEO_TASKMGR_SUBKEY);
    let value_name = to_wide("Debugger");
    let mut hkey = HKEY::default();
    let mut current_debugger = String::new();

    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR::from_raw(subkey.as_ptr()),
            None,
            KEY_READ,
            &mut hkey,
        )
    }
    .0 == ERROR_SUCCESS_CODE
    {
        let key_guard = OwnedHKey(hkey);
        let mut data_len = 0u32;
        let mut val_type = REG_VALUE_TYPE::default();
        if unsafe {
            RegQueryValueExW(
                key_guard.0,
                PCWSTR::from_raw(value_name.as_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut data_len),
            )
        }
        .0 == ERROR_SUCCESS_CODE
            && data_len > 0
            && data_len < 4096
        {
            let mut buf = vec![0u8; data_len as usize];
            if unsafe {
                RegQueryValueExW(
                    key_guard.0,
                    PCWSTR::from_raw(value_name.as_ptr()),
                    None,
                    Some(&mut val_type),
                    Some(buf.as_mut_ptr()),
                    Some(&mut data_len),
                )
            }
            .0 == ERROR_SUCCESS_CODE
            {
                let u16_slice: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                current_debugger = decode_utf16_z(&u16_slice).trim().to_string();
            }
        }
    }

    let is_default = !exe_path.is_empty()
        && !current_debugger.is_empty()
        && normalize_exe_path(&current_debugger) == normalize_exe_path(&exe_path);

    DefaultTaskMgrStatus {
        is_default,
        current_debugger,
        exe_path,
        is_elevated,
    }
}

pub fn set_default_taskmgr(enabled: bool) -> Result<DefaultTaskMgrStatus, String> {
    let subkey = to_wide(IFEO_TASKMGR_SUBKEY);
    let value_name = to_wide("Debugger");

    if enabled {
        let exe_path = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь к exe: {e}"))?
            .to_string_lossy()
            .to_string();
        let formatted = format!("\"{exe_path}\"");
        let wide_val = to_wide(&formatted);
        let bytes: Vec<u8> = wide_val.iter().flat_map(|u| u.to_le_bytes()).collect();

        let mut hkey = HKEY::default();
        let err = unsafe {
            RegCreateKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR::from_raw(subkey.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
        };
        if err.0 == 5 {
            return Err(
                "Отказано в доступе. Перезапустите Диспетчер задач от имени администратора."
                    .to_string(),
            );
        }
        if err.0 != ERROR_SUCCESS_CODE {
            return Err(format!("Ошибка открытия/создания раздела реестра (код {}).", err.0));
        }
        let key_guard = OwnedHKey(hkey);

        let set_err = unsafe {
            RegSetValueExW(
                key_guard.0,
                PCWSTR::from_raw(value_name.as_ptr()),
                None,
                REG_SZ,
                Some(&bytes),
            )
        };
        if set_err.0 == 5 {
            return Err(
                "Отказано в доступе при записи в реестр. Запустите приложение от имени администратора."
                    .to_string(),
            );
        }
        if set_err.0 != ERROR_SUCCESS_CODE {
            return Err(format!("Ошибка записи параметра Debugger (код {}).", set_err.0));
        }
    } else {
        let mut hkey = HKEY::default();
        let err = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR::from_raw(subkey.as_ptr()),
                None,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if err.0 == 2 {
            return Ok(get_default_taskmgr_status());
        }
        if err.0 == 5 {
            return Err(
                "Отказано в доступе. Перезапустите Диспетчер задач от имени администратора."
                    .to_string(),
            );
        }
        if err.0 != ERROR_SUCCESS_CODE {
            return Err(format!("Ошибка открытия раздела реестра (код {}).", err.0));
        }
        let key_guard = OwnedHKey(hkey);

        let del_err = unsafe {
            RegDeleteValueW(key_guard.0, PCWSTR::from_raw(value_name.as_ptr()))
        };
        if del_err.0 != ERROR_SUCCESS_CODE && del_err.0 != 2 {
            return Err(format!("Ошибка удаления параметра Debugger (код {}).", del_err.0));
        }
    }

    Ok(get_default_taskmgr_status())
}

pub fn priority_raw_to_key_and_label(raw: u32) -> (&'static str, &'static str) {
    if raw == REALTIME_PRIORITY_CLASS.0 {
        ("realtime", "Реального времени")
    } else if raw == HIGH_PRIORITY_CLASS.0 {
        ("high", "Высокий")
    } else if raw == ABOVE_NORMAL_PRIORITY_CLASS.0 {
        ("above_normal", "Выше среднего")
    } else if raw == BELOW_NORMAL_PRIORITY_CLASS.0 {
        ("below_normal", "Ниже среднего")
    } else if raw == IDLE_PRIORITY_CLASS.0 {
        ("idle", "Низкий")
    } else {
        ("normal", "Обычный")
    }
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

pub fn get_per_core_times(logical_cores: u32) -> Vec<RawSystemTimes> {
    let count = logical_cores.max(1) as usize;
    let mut buf = vec![SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); count];
    let byte_len = (count * size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>()) as u32;
    let mut ret_len = 0u32;

    let status = unsafe {
        NtQuerySystemInformation(
            SYSTEM_PROCESSOR_PERFORMANCE_INFO_CLASS,
            buf.as_mut_ptr() as *mut c_void,
            byte_len,
            &mut ret_len,
        )
    };
    if status != 0 {
        return Vec::new();
    }

    let returned = (ret_len as usize) / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>();
    buf.into_iter()
        .take(returned.min(count))
        .map(|entry| RawSystemTimes {
            idle: entry.IdleTime.max(0) as u64,
            kernel: entry.KernelTime.max(0) as u64,
            user: entry.UserTime.max(0) as u64,
        })
        .collect()
}

pub fn get_logical_cores() -> u32 {
    let mut info = SYSTEM_INFO::default();
    unsafe {
        GetSystemInfo(&mut info);
    }
    info.dwNumberOfProcessors.max(1)
}

pub fn get_system_wall_ticks() -> u64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    filetime_to_u64(ft)
}

pub fn get_uptime_secs() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

pub fn get_cpu_brand() -> String {
    let subkey = to_wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    let value_name = to_wide("ProcessorNameString");
    let mut hkey = HKEY::default();

    let err = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR::from_raw(subkey.as_ptr()),
            None,
            KEY_READ,
            &mut hkey,
        )
    };
    if err.0 != ERROR_SUCCESS_CODE {
        return "Центральный процессор".to_string();
    }
    let key_guard = OwnedHKey(hkey);

    let mut data_len = 0u32;
    let mut val_type = REG_VALUE_TYPE::default();
    let err_sz = unsafe {
        RegQueryValueExW(
            key_guard.0,
            PCWSTR::from_raw(value_name.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut data_len),
        )
    };
    if err_sz.0 != ERROR_SUCCESS_CODE || data_len == 0 {
        return "Центральный процессор".to_string();
    }

    let mut buf = vec![0u8; data_len as usize];
    let err_val = unsafe {
        RegQueryValueExW(
            key_guard.0,
            PCWSTR::from_raw(value_name.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut data_len),
        )
    };
    if err_val.0 != ERROR_SUCCESS_CODE {
        return "Центральный процессор".to_string();
    }

    let u16_slice: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let name = decode_utf16_z(&u16_slice).trim().to_string();
    if name.is_empty() {
        "Центральный процессор".to_string()
    } else {
        name
    }
}

pub fn is_current_process_elevated() -> bool {
    let mut token = HANDLE::default();
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_ok();
    if !ok || token.is_invalid() {
        return false;
    }
    let token_guard = OwnedHandle(token);
    let mut elev = TOKEN_ELEVATION::default();
    let mut ret = 0u32;
    let res = unsafe {
        GetTokenInformation(
            token_guard.0,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
    };
    res.is_ok() && elev.TokenIsElevated != 0
}

pub fn get_memory_status() -> Result<RamSnapshot, String> {
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };

    unsafe { GlobalMemoryStatusEx(&mut mem) }
        .map_err(|e| format!("GlobalMemoryStatusEx failed: {e}"))?;

    let total_bytes = mem.ullTotalPhys;
    let avail_bytes = mem.ullAvailPhys;
    let used_bytes = total_bytes.saturating_sub(avail_bytes);

    let mb_div = 1024.0 * 1024.0;
    let gb_div = 1024.0 * 1024.0 * 1024.0;
    let percent = if total_bytes > 0 {
        (used_bytes as f64 / total_bytes as f64) * 100.0
    } else {
        0.0
    };

    Ok(RamSnapshot {
        total_bytes,
        used_bytes,
        avail_bytes,
        total_mb: total_bytes as f64 / mb_div,
        used_mb: used_bytes as f64 / mb_div,
        total_gb: total_bytes as f64 / gb_div,
        used_gb: used_bytes as f64 / gb_div,
        avail_gb: avail_bytes as f64 / gb_div,
        percent: percent.clamp(0.0, 100.0),
    })
}

pub fn get_performance_info() -> Result<KernelPerfInfo, String> {
    let mut pi = PERFORMANCE_INFORMATION {
        cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    unsafe { GetPerformanceInfo(&mut pi, pi.cb) }
        .map_err(|e| format!("GetPerformanceInfo failed: {e}"))?;

    let page_bytes = pi.PageSize as f64;
    let gb = 1024.0 * 1024.0 * 1024.0;
    let mb = 1024.0 * 1024.0;

    Ok(KernelPerfInfo {
        commit_used_gb: (pi.CommitTotal as f64 * page_bytes) / gb,
        commit_limit_gb: (pi.CommitLimit as f64 * page_bytes) / gb,
        cached_gb: (pi.SystemCache as f64 * page_bytes) / gb,
        paged_pool_mb: (pi.KernelPaged as f64 * page_bytes) / mb,
        nonpaged_pool_mb: (pi.KernelNonpaged as f64 * page_bytes) / mb,
        handle_count: pi.HandleCount,
        process_count: pi.ProcessCount,
        thread_count: pi.ThreadCount,
    })
}

pub fn get_disks() -> Vec<DiskInfo> {
    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if len == 0 {
        return Vec::new();
    }
    let slice = &buf[..len.min(buf.len())];
    let mut disks = Vec::new();
    let gb = 1024.0 * 1024.0 * 1024.0;

    for part in slice.split(|&ch| ch == 0) {
        if part.is_empty() {
            continue;
        }
        let letter = String::from_utf16_lossy(part);
        let root_w = to_wide(&letter);
        let dtype_code = unsafe { GetDriveTypeW(PCWSTR::from_raw(root_w.as_ptr())) };
        let drive_type = match dtype_code {
            2 => "Съёмный",
            3 => "Локальный",
            4 => "Сетевой",
            5 => "CD/DVD",
            6 => "RAM-диск",
            _ => "Другой",
        }
        .to_string();

        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let space_ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR::from_raw(root_w.as_ptr()),
                Some(&mut free_avail),
                Some(&mut total_bytes),
                Some(&mut total_free),
            )
        }
        .is_ok();

        if !space_ok || total_bytes == 0 {
            continue;
        }

        let mut vol_name = vec![0u16; 128];
        let mut fs_name = vec![0u16; 64];
        let _ = unsafe {
            GetVolumeInformationW(
                PCWSTR::from_raw(root_w.as_ptr()),
                Some(&mut vol_name),
                None,
                None,
                None,
                Some(&mut fs_name),
            )
        };
        let label = decode_utf16_z(&vol_name);
        let fs_type = decode_utf16_z(&fs_name);
        let used_bytes = total_bytes.saturating_sub(total_free);
        let percent = ((used_bytes as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0);

        disks.push(DiskInfo {
            letter,
            label,
            fs_type,
            drive_type,
            total_gb: total_bytes as f64 / gb,
            used_gb: used_bytes as f64 / gb,
            free_gb: total_free as f64 / gb,
            percent,
        });
    }

    disks
}

pub fn get_network_interfaces() -> Vec<RawNetInterface> {
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    let err = unsafe { GetIfTable2(&mut table_ptr) };
    if err.0 != ERROR_SUCCESS_CODE || table_ptr.is_null() {
        return Vec::new();
    }
    let _guard = MibTableGuard(table_ptr);

    let mut result = Vec::new();
    unsafe {
        let count = (*table_ptr).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);
        for row in rows {
            // Skip loopback (24)
            if row.Type == 24 {
                continue;
            }
            let is_up = row.OperStatus == IfOperStatusUp;
            let has_traffic = row.InOctets > 0 || row.OutOctets > 0;
            if !is_up && !has_traffic {
                continue;
            }
            let alias = decode_utf16_z(&row.Alias);
            let description = decode_utf16_z(&row.Description);
            if description.to_ascii_lowercase().contains("filter")
                || description.to_ascii_lowercase().contains("qos")
                || description.to_ascii_lowercase().contains("miniport")
                || description.to_ascii_lowercase().contains("kernel debug")
            {
                continue;
            }
            let mac_len = (row.PhysicalAddressLength as usize).min(row.PhysicalAddress.len());
            let mac = if mac_len > 0 {
                row.PhysicalAddress[..mac_len]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":")
            } else {
                String::new()
            };
            let max_speed = row.ReceiveLinkSpeed.max(row.TransmitLinkSpeed);
            let link_speed_mbps = if max_speed == u64::MAX {
                0
            } else {
                max_speed / 1_000_000
            };

            result.push(RawNetInterface {
                luid: row.InterfaceLuid.Value,
                alias,
                description,
                mac,
                link_speed_mbps,
                rx_bytes: row.InOctets,
                tx_bytes: row.OutOctets,
                is_up,
            });
        }
    }

    result.sort_by(|a, b| {
        b.is_up
            .cmp(&a.is_up)
            .then_with(|| (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes)))
    });
    result
}

unsafe extern "system" fn enum_visible_pids_cb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            let set = &mut *(lparam.0 as *mut HashSet<u32>);
            set.insert(pid);
        }
    }
    true.into()
}

pub fn get_visible_window_pids() -> HashSet<u32> {
    let mut set = HashSet::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_visible_pids_cb),
            LPARAM(&mut set as *mut _ as isize),
        );
    }
    set
}

struct WindowCollectCtx {
    target_pid: u32,
    windows: Vec<ProcessWindowInfo>,
}

unsafe extern "system" fn enum_proc_windows_cb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let ctx = &mut *(lparam.0 as *mut WindowCollectCtx);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == ctx.target_pid {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 {
            let mut buf = vec![0u16; (len as usize) + 2];
            let read = GetWindowTextW(hwnd, &mut buf);
            if read > 0 {
                let title = String::from_utf16_lossy(&buf[..read as usize]);
                ctx.windows.push(ProcessWindowInfo {
                    hwnd_hex: format!("0x{:X}", hwnd.0 as usize),
                    title,
                    visible: IsWindowVisible(hwnd).as_bool(),
                });
            }
        }
    }
    true.into()
}

fn get_windows_for_pid(pid: u32) -> Vec<ProcessWindowInfo> {
    let mut ctx = WindowCollectCtx {
        target_pid: pid,
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc_windows_cb),
            LPARAM(&mut ctx as *mut _ as isize),
        );
    }
    ctx.windows
}

fn query_token_user_and_elevation(proc_handle: HANDLE) -> (String, Option<bool>) {
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token) }.is_err()
        || token.is_invalid()
    {
        return (String::new(), None);
    }
    let token_guard = OwnedHandle(token);

    let mut user_str = String::new();
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token_guard.0, TokenUser, None, 0, &mut needed) };
    if needed > 0 && needed < 4096 {
        let mut buf = vec![0u8; needed as usize];
        if unsafe {
            GetTokenInformation(
                token_guard.0,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut c_void),
                needed,
                &mut needed,
            )
        }
        .is_ok()
        {
            let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
            let sid = token_user.User.Sid;
            let mut name_len = 256u32;
            let mut dom_len = 256u32;
            let mut name_buf = vec![0u16; name_len as usize];
            let mut dom_buf = vec![0u16; dom_len as usize];
            let mut sid_use = SID_NAME_USE::default();
            if unsafe {
                LookupAccountSidW(
                    PCWSTR::null(),
                    sid,
                    Some(PWSTR::from_raw(name_buf.as_mut_ptr())),
                    &mut name_len,
                    Some(PWSTR::from_raw(dom_buf.as_mut_ptr())),
                    &mut dom_len,
                    &mut sid_use,
                )
            }
            .is_ok()
            {
                let dom = decode_utf16_z(&dom_buf);
                let name = decode_utf16_z(&name_buf);
                if !dom.is_empty() && !name.is_empty() {
                    user_str = format!("{dom}\\{name}");
                } else {
                    user_str = name;
                }
            }
        }
    }

    let mut elev = TOKEN_ELEVATION::default();
    let mut ret = 0u32;
    let elevated = if unsafe {
        GetTokenInformation(
            token_guard.0,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
    }
    .is_ok()
    {
        Some(elev.TokenIsElevated != 0)
    } else {
        None
    };

    (user_str, elevated)
}

fn query_exe_path(proc_handle: HANDLE) -> String {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR::from_raw(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok()
    {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

fn query_arch(proc_handle: HANDLE) -> String {
    let mut proc_machine = IMAGE_FILE_MACHINE::default();
    let mut native_machine = IMAGE_FILE_MACHINE::default();
    if unsafe { IsWow64Process2(proc_handle, &mut proc_machine, Some(&mut native_machine)) }.is_ok()
    {
        if proc_machine == IMAGE_FILE_MACHINE_I386 {
            "x86".to_string()
        } else if proc_machine == IMAGE_FILE_MACHINE_UNKNOWN {
            if native_machine == IMAGE_FILE_MACHINE_ARM64 {
                "ARM64".to_string()
            } else {
                "x64".to_string()
            }
        } else {
            "x64".to_string()
        }
    } else {
        String::new()
    }
}

pub fn query_process_static_meta(pid: u32) -> CachedProcMeta {
    if pid == 0 {
        return CachedProcMeta {
            exe_path: String::new(),
            user: "NT AUTHORITY\\SYSTEM".to_string(),
            arch: String::new(),
            elevated: Some(true),
        };
    }

    let Ok(raw_proc) =
        (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return CachedProcMeta {
            exe_path: String::new(),
            user: String::new(),
            arch: String::new(),
            elevated: None,
        };
    };
    let proc_handle = OwnedHandle(raw_proc);

    let exe_path = query_exe_path(proc_handle.0);
    let (user, elevated) = query_token_user_and_elevation(proc_handle.0);
    let arch = query_arch(proc_handle.0);

    CachedProcMeta {
        exe_path,
        user,
        arch,
        elevated,
    }
}

pub fn enumerate_processes() -> Result<Vec<RawProcessSample>, String> {
    let raw_snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| format!("CreateToolhelp32Snapshot failed: {e}"))?;
    let snapshot = OwnedHandle(raw_snapshot);

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut processes = Vec::with_capacity(320);

    if unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok() {
        loop {
            let pid = entry.th32ProcessID;
            let ppid = entry.th32ParentProcessID;
            let mut name = decode_utf16_z(&entry.szExeFile);
            if name.is_empty() && pid == 0 {
                name = "System Idle Process".to_string();
            }

            let mut mem_mb = 0.0;
            let mut private_mb = 0.0;
            let mut handles = 0u32;
            let mut priority_raw = NORMAL_PRIORITY_CLASS.0;
            let mut proc_ticks = None;

            if pid != 0 {
                if let Ok(raw_proc) =
                    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
                {
                    let proc_handle = OwnedHandle(raw_proc);

                    let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                        ..Default::default()
                    };
                    if unsafe {
                        GetProcessMemoryInfo(
                            proc_handle.0,
                            &mut pmc as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
                            pmc.cb,
                        )
                    }
                    .is_ok()
                    {
                        mem_mb = pmc.WorkingSetSize as f64 / (1024.0 * 1024.0);
                        private_mb = pmc.PrivateUsage as f64 / (1024.0 * 1024.0);
                    }

                    let mut hcount = 0u32;
                    if unsafe { GetProcessHandleCount(proc_handle.0, &mut hcount) }.is_ok() {
                        handles = hcount;
                    }

                    let pri = unsafe { GetPriorityClass(proc_handle.0) };
                    if pri != 0 {
                        priority_raw = pri;
                    }

                    let mut creation = FILETIME::default();
                    let mut exit = FILETIME::default();
                    let mut kernel = FILETIME::default();
                    let mut user = FILETIME::default();
                    if unsafe {
                        GetProcessTimes(
                            proc_handle.0,
                            &mut creation,
                            &mut exit,
                            &mut kernel,
                            &mut user,
                        )
                    }
                    .is_ok()
                    {
                        let creation_ticks = filetime_to_u64(creation);
                        let total_ticks =
                            filetime_to_u64(kernel).saturating_add(filetime_to_u64(user));
                        proc_ticks = Some((creation_ticks, total_ticks));
                    }
                }
            }

            processes.push(RawProcessSample {
                pid,
                ppid,
                name,
                threads: entry.cntThreads,
                mem_mb,
                private_mb,
                handles,
                priority_raw,
                proc_ticks,
            });

            if unsafe { Process32NextW(snapshot.0, &mut entry) }.is_err() {
                break;
            }
        }
    }

    Ok(processes)
}

pub fn kill_process_by_pid(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }

    let Ok(raw_proc) = (unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }) else {
        return false;
    };
    let proc_handle = OwnedHandle(raw_proc);

    unsafe { TerminateProcess(proc_handle.0, 1) }.is_ok()
}

pub fn kill_process_tree(root_pid: u32) -> Result<u32, String> {
    if root_pid == 0 || root_pid == std::process::id() {
        return Err("Нельзя завершить системный процесс или сам Диспетчер задач".to_string());
    }

    let procs = enumerate_processes()?;
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in procs {
        children_map.entry(p.ppid).or_default().push(p.pid);
    }

    let mut order = Vec::new();
    let mut visited = HashSet::new();
    fn dfs(
        pid: u32,
        map: &HashMap<u32, Vec<u32>>,
        visited: &mut HashSet<u32>,
        out: &mut Vec<u32>,
    ) {
        if !visited.insert(pid) {
            return;
        }
        if let Some(children) = map.get(&pid) {
            for &ch in children {
                if ch != 0 && ch != std::process::id() {
                    dfs(ch, map, visited, out);
                }
            }
        }
        out.push(pid);
    }
    dfs(root_pid, &children_map, &mut visited, &mut order);

    let mut killed = 0u32;
    for pid in order {
        if kill_process_by_pid(pid) {
            killed += 1;
        }
    }

    if killed == 0 {
        Err("Не удалось завершить ни один процесс дерева (недостаточно прав)".to_string())
    } else {
        Ok(killed)
    }
}

pub fn suspend_or_resume_process(pid: u32, suspend: bool) -> Result<u32, String> {
    if pid == 0 || pid == std::process::id() {
        return Err("Нельзя приостановить системный процесс или сам Диспетчер задач".to_string());
    }

    let raw_snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map_err(|e| format!("CreateToolhelp32Snapshot(SNAPTHREAD) failed: {e}"))?;
    let snap = OwnedHandle(raw_snap);

    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };

    let mut affected = 0u32;
    if unsafe { Thread32First(snap.0, &mut entry) }.is_ok() {
        loop {
            if entry.th32OwnerProcessID == pid {
                if let Ok(raw_th) =
                    unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID) }
                {
                    let th = OwnedHandle(raw_th);
                    if suspend {
                        let prev = unsafe { SuspendThread(th.0) };
                        if prev != u32::MAX {
                            affected += 1;
                        }
                    } else {
                        let mut ok = false;
                        for _ in 0..32 {
                            let prev = unsafe { ResumeThread(th.0) };
                            if prev == u32::MAX {
                                break;
                            }
                            ok = true;
                            if prev <= 1 {
                                break;
                            }
                        }
                        if ok {
                            affected += 1;
                        }
                    }
                }
            }

            if unsafe { Thread32Next(snap.0, &mut entry) }.is_err() {
                break;
            }
        }
    }

    if affected == 0 {
        Err("Не удалось изменить состояние потоков (отказано в доступе или процесс завершён)".to_string())
    } else {
        Ok(affected)
    }
}

pub fn set_process_priority(pid: u32, priority: &str) -> Result<(), String> {
    if pid == 0 {
        return Err("Нельзя изменить приоритет процесса System Idle".to_string());
    }
    let class: PROCESS_CREATION_FLAGS = match priority {
        "realtime" => REALTIME_PRIORITY_CLASS,
        "high" => HIGH_PRIORITY_CLASS,
        "above_normal" => ABOVE_NORMAL_PRIORITY_CLASS,
        "normal" => NORMAL_PRIORITY_CLASS,
        "below_normal" => BELOW_NORMAL_PRIORITY_CLASS,
        "idle" => IDLE_PRIORITY_CLASS,
        _ => return Err(format!("Неизвестный приоритет: {priority}")),
    };

    let raw_proc = unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }
        .map_err(|_| "Отказано в доступе при изменении приоритета".to_string())?;
    let proc_handle = OwnedHandle(raw_proc);

    unsafe { SetPriorityClass(proc_handle.0, class) }
        .map_err(|e| format!("SetPriorityClass failed: {e}"))
}

pub fn get_process_affinity(pid: u32) -> Result<(u64, u64), String> {
    let raw_proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|_| "Отказано в доступе при чтении сходства ядер".to_string())?;
    let proc_handle = OwnedHandle(raw_proc);

    let mut proc_mask = 0usize;
    let mut sys_mask = 0usize;
    unsafe { GetProcessAffinityMask(proc_handle.0, &mut proc_mask, &mut sys_mask) }
        .map_err(|e| format!("GetProcessAffinityMask failed: {e}"))?;

    Ok((proc_mask as u64, sys_mask as u64))
}

pub fn set_process_affinity(pid: u32, mask: u64) -> Result<(), String> {
    if mask == 0 {
        return Err("Необходимо выбрать хотя бы одно логическое ядро".to_string());
    }
    let raw_proc = unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }
        .map_err(|_| "Отказано в доступе при изменении сходства ядер".to_string())?;
    let proc_handle = OwnedHandle(raw_proc);

    unsafe { SetProcessAffinityMask(proc_handle.0, mask as usize) }
        .map_err(|e| format!("SetProcessAffinityMask failed: {e}"))
}

pub fn set_efficiency_mode(pid: u32, enabled: bool) -> Result<(), String> {
    if pid == 0 {
        return Err("Нельзя применить режим эффективности к системному процессу".to_string());
    }
    let raw_proc = unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }
        .map_err(|_| "Отказано в доступе при переключении режима эффективности".to_string())?;
    let proc_handle = OwnedHandle(raw_proc);

    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enabled {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };

    unsafe {
        SetProcessInformation(
            proc_handle.0,
            ProcessPowerThrottling,
            &state as *const _ as *const c_void,
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .map_err(|e| format!("SetProcessInformation(PowerThrottling) failed: {e}"))?;

    let pri = if enabled {
        IDLE_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    let _ = unsafe { SetPriorityClass(proc_handle.0, pri) };
    Ok(())
}

pub fn create_process_dump(pid: u32, proc_name: &str) -> Result<String, String> {
    if pid == 0 {
        return Err("Нельзя создать дамп для процесса System Idle".to_string());
    }
    let raw_proc =
        unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }
            .map_err(|_| "Отказано в доступе: для создания дампа нужны права администратора или доступ к процессу".to_string())?;
    let proc_handle = OwnedHandle(raw_proc);

    let sanitized: String = proc_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base_name = if sanitized.is_empty() {
        "process".to_string()
    } else {
        sanitized
    };

    let dump_path = std::env::temp_dir().join(format!("{base_name}_{pid}.dmp"));
    let dump_path_str = dump_path.to_string_lossy().to_string();
    let dump_w = to_wide(&dump_path_str);

    let raw_file = unsafe {
        CreateFileW(
            PCWSTR::from_raw(dump_w.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|e| format!("Не удалось создать файл дампа: {e}"))?;
    let file_handle = OwnedHandle(raw_file);

    unsafe {
        MiniDumpWriteDump(
            proc_handle.0,
            pid,
            file_handle.0,
            MiniDumpNormal,
            None,
            None,
            None,
        )
    }
    .map_err(|e| {
        let _ = std::fs::remove_file(&dump_path);
        format!("MiniDumpWriteDump завершился ошибкой: {e}")
    })?;

    Ok(dump_path_str)
}

pub fn shell_execute(verb: &str, file: &str, params: Option<&str>) -> Result<(), String> {
    let verb_w = to_wide(verb);
    let file_w = to_wide(file);
    let params_w = params.map(to_wide);
    let params_ptr = params_w
        .as_ref()
        .map(|v| PCWSTR::from_raw(v.as_ptr()))
        .unwrap_or(PCWSTR::null());

    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(verb_w.as_ptr()),
            PCWSTR::from_raw(file_w.as_ptr()),
            params_ptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = res.0 as isize;
    if code <= 32 {
        Err(format!("Не удалось запустить «{file}» (код ShellExecuteW: {code})"))
    } else {
        Ok(())
    }
}

pub fn open_native_file_properties(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("Путь к исполняемому файлу недоступен".to_string());
    }
    let verb_w = to_wide("properties");
    let file_w = to_wide(path);
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_INVOKEIDLIST;
    info.lpVerb = PCWSTR::from_raw(verb_w.as_ptr());
    info.lpFile = PCWSTR::from_raw(file_w.as_ptr());
    info.nShow = SW_SHOWNORMAL.0;

    unsafe { ShellExecuteExW(&mut info) }
        .map_err(|e| format!("Не удалось открыть свойства Windows: {e}"))
}

fn query_version_string(block: &[u8], lang_cp: &str, key: &str) -> String {
    let sub = to_wide(&format!("\\StringFileInfo\\{lang_cp}\\{key}"));
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let ok = unsafe {
        VerQueryValueW(
            block.as_ptr() as *const c_void,
            PCWSTR::from_raw(sub.as_ptr()),
            &mut ptr,
            &mut len,
        )
    };
    if ok.as_bool() && !ptr.is_null() && len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
        decode_utf16_z(slice).trim().to_string()
    } else {
        String::new()
    }
}

fn query_file_version_metadata(
    path: &str,
) -> (String, String, String, String, String, String, String) {
    if path.is_empty() {
        return Default::default();
    }
    let path_w = to_wide(path);
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR::from_raw(path_w.as_ptr()), Some(&mut handle)) };
    if size == 0 {
        return Default::default();
    }
    let mut block = vec![0u8; size as usize];
    if unsafe {
        GetFileVersionInfoW(
            PCWSTR::from_raw(path_w.as_ptr()),
            Some(handle),
            size,
            block.as_mut_ptr() as *mut c_void,
        )
    }
    .is_err()
    {
        return Default::default();
    }

    let mut lang_candidates: Vec<String> = Vec::new();
    let trans_q = to_wide("\\VarFileInfo\\Translation");
    let mut trans_ptr: *mut c_void = std::ptr::null_mut();
    let mut trans_len = 0u32;
    if unsafe {
        VerQueryValueW(
            block.as_ptr() as *const c_void,
            PCWSTR::from_raw(trans_q.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
    }
    .as_bool()
        && !trans_ptr.is_null()
        && trans_len >= 4
    {
        let pairs = unsafe {
            std::slice::from_raw_parts(trans_ptr as *const u16, (trans_len as usize) / 2)
        };
        for pair in pairs.chunks_exact(2) {
            lang_candidates.push(format!("{:04x}{:04x}", pair[0], pair[1]));
        }
    }
    for fallback in ["041904b0", "040904b0", "040904e4", "000004b0"] {
        if !lang_candidates.iter().any(|l| l == fallback) {
            lang_candidates.push(fallback.to_string());
        }
    }

    let pick = |key: &str| -> String {
        for lc in &lang_candidates {
            let v = query_version_string(&block, lc, key);
            if !v.is_empty() {
                return v;
            }
        }
        String::new()
    };

    let mut file_version = pick("FileVersion");
    let mut product_version = pick("ProductVersion");

    // Fallback to VS_FIXEDFILEINFO if string entries are absent
    if file_version.is_empty() || product_version.is_empty() {
        let root_q = to_wide("\\");
        let mut fixed_ptr: *mut c_void = std::ptr::null_mut();
        let mut fixed_len = 0u32;
        if unsafe {
            VerQueryValueW(
                block.as_ptr() as *const c_void,
                PCWSTR::from_raw(root_q.as_ptr()),
                &mut fixed_ptr,
                &mut fixed_len,
            )
        }
        .as_bool()
            && !fixed_ptr.is_null()
            && (fixed_len as usize) >= size_of::<VS_FIXEDFILEINFO>()
        {
            let fixed = unsafe { &*(fixed_ptr as *const VS_FIXEDFILEINFO) };
            if fixed.dwSignature == 0xFEEF04BD {
                if file_version.is_empty() {
                    file_version = format!(
                        "{}.{}.{}.{}",
                        (fixed.dwFileVersionMS >> 16) & 0xFFFF,
                        fixed.dwFileVersionMS & 0xFFFF,
                        (fixed.dwFileVersionLS >> 16) & 0xFFFF,
                        fixed.dwFileVersionLS & 0xFFFF
                    );
                }
                if product_version.is_empty() {
                    product_version = format!(
                        "{}.{}.{}.{}",
                        (fixed.dwProductVersionMS >> 16) & 0xFFFF,
                        fixed.dwProductVersionMS & 0xFFFF,
                        (fixed.dwProductVersionLS >> 16) & 0xFFFF,
                        fixed.dwProductVersionLS & 0xFFFF
                    );
                }
            }
        }
    }

    (
        file_version,
        product_version,
        pick("CompanyName"),
        pick("FileDescription"),
        pick("ProductName"),
        pick("LegalCopyright"),
        pick("OriginalFilename"),
    )
}

fn query_file_attrs(path: &str) -> (Option<u64>, Option<u64>, Option<u64>, Option<u64>, Vec<String>) {
    if path.is_empty() {
        return (None, None, None, None, Vec::new());
    }
    let path_w = to_wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    let ok = unsafe {
        GetFileAttributesExW(
            PCWSTR::from_raw(path_w.as_ptr()),
            GetFileExInfoStandard as GET_FILEEX_INFO_LEVELS,
            &mut data as *mut _ as *mut c_void,
        )
    }
    .is_ok();
    if !ok {
        return (None, None, None, None, Vec::new());
    }

    let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
    let mut attrs = Vec::new();
    let f = data.dwFileAttributes;
    if f & 0x01 != 0 {
        attrs.push("Только чтение".to_string());
    }
    if f & 0x02 != 0 {
        attrs.push("Скрытый".to_string());
    }
    if f & 0x04 != 0 {
        attrs.push("Системный".to_string());
    }
    if f & 0x20 != 0 {
        attrs.push("Архивный".to_string());
    }
    if f & 0x800 != 0 {
        attrs.push("Сжатый".to_string());
    }
    if f & 0x4000 != 0 {
        attrs.push("Зашифрованный".to_string());
    }

    (
        Some(size),
        filetime_to_unix_secs(data.ftCreationTime),
        filetime_to_unix_secs(data.ftLastWriteTime),
        filetime_to_unix_secs(data.ftLastAccessTime),
        attrs,
    )
}

fn query_modules(pid: u32) -> Vec<ModuleInfo> {
    let Ok(raw_snap) =
        (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) })
    else {
        return Vec::new();
    };
    let snap = OwnedHandle(raw_snap);

    let mut entry = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    let mut modules = Vec::new();

    if unsafe { Module32FirstW(snap.0, &mut entry) }.is_ok() {
        loop {
            modules.push(ModuleInfo {
                name: decode_utf16_z(&entry.szModule),
                path: decode_utf16_z(&entry.szExePath),
                base_addr_hex: format!("0x{:X}", entry.modBaseAddr as usize),
                size_kb: (entry.modBaseSize as u64 + 1023) / 1024,
            });
            if modules.len() >= 500 {
                break;
            }
            if unsafe { Module32NextW(snap.0, &mut entry) }.is_err() {
                break;
            }
        }
    }

    modules.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    modules
}

pub fn get_process_properties_raw(pid: u32) -> Result<ProcessProperties, String> {
    let procs = enumerate_processes()?;
    let target = procs
        .iter()
        .find(|p| p.pid == pid)
        .cloned()
        .ok_or_else(|| format!("Процесс с PID {pid} не найден (возможно, он уже завершился)"))?;

    let parent_name = procs
        .iter()
        .find(|p| p.pid == target.ppid)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Неизвестно".to_string());

    let meta = query_process_static_meta(pid);
    let directory = if !meta.exe_path.is_empty() {
        Path::new(&meta.exe_path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let (priority_key, priority_label) = priority_raw_to_key_and_label(target.priority_raw);

    let mut creation_unix_secs = None;
    let mut kernel_secs = 0.0;
    let mut user_secs = 0.0;
    let mut working_set_mb = target.mem_mb;
    let mut peak_working_set_mb = target.mem_mb;
    let mut private_mb = target.private_mb;
    let mut pagefile_mb = target.private_mb;
    let mut paged_pool_kb = 0.0;
    let mut nonpaged_pool_kb = 0.0;
    let mut page_faults = 0u32;
    let mut io = IO_COUNTERS::default();
    let mut affinity_mask = 0u64;
    let mut system_affinity_mask = 0u64;
    let mut gdi_objects = 0u32;
    let mut user_objects = 0u32;

    if pid != 0 {
        if let Ok(raw_proc) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        {
            let proc_handle = OwnedHandle(raw_proc);
            let (g, u) = get_process_gui_objects(proc_handle.0);
            gdi_objects = g;
            user_objects = u;

            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if unsafe {
                GetProcessTimes(
                    proc_handle.0,
                    &mut creation,
                    &mut exit,
                    &mut kernel,
                    &mut user,
                )
            }
            .is_ok()
            {
                creation_unix_secs = ticks_to_unix_secs(filetime_to_u64(creation));
                kernel_secs = filetime_to_u64(kernel) as f64 / 10_000_000.0;
                user_secs = filetime_to_u64(user) as f64 / 10_000_000.0;
            }

            let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                ..Default::default()
            };
            if unsafe {
                GetProcessMemoryInfo(
                    proc_handle.0,
                    &mut pmc as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
                    pmc.cb,
                )
            }
            .is_ok()
            {
                let mb = 1024.0 * 1024.0;
                working_set_mb = pmc.WorkingSetSize as f64 / mb;
                peak_working_set_mb = pmc.PeakWorkingSetSize as f64 / mb;
                private_mb = pmc.PrivateUsage as f64 / mb;
                pagefile_mb = pmc.PagefileUsage as f64 / mb;
                paged_pool_kb = pmc.QuotaPagedPoolUsage as f64 / 1024.0;
                nonpaged_pool_kb = pmc.QuotaNonPagedPoolUsage as f64 / 1024.0;
                page_faults = pmc.PageFaultCount;
            }

            let _ = unsafe { GetProcessIoCounters(proc_handle.0, &mut io) };

            let mut pm = 0usize;
            let mut sm = 0usize;
            if unsafe { GetProcessAffinityMask(proc_handle.0, &mut pm, &mut sm) }.is_ok() {
                affinity_mask = pm as u64;
                system_affinity_mask = sm as u64;
            }
        }
    }

    let (file_size_bytes, file_created_unix, file_modified_unix, file_accessed_unix, file_attributes) =
        query_file_attrs(&meta.exe_path);

    let (
        file_version,
        product_version,
        company_name,
        file_description,
        product_name,
        legal_copyright,
        original_filename,
    ) = query_file_version_metadata(&meta.exe_path);

    let modules = if pid != 0 {
        query_modules(pid)
    } else {
        Vec::new()
    };
    let windows = if pid != 0 {
        get_windows_for_pid(pid)
    } else {
        Vec::new()
    };
    let threads_list = if pid != 0 {
        get_process_threads(pid)
    } else {
        Vec::new()
    };

    Ok(ProcessProperties {
        pid,
        ppid: target.ppid,
        parent_name,
        name: target.name,
        exe_path: meta.exe_path,
        directory,
        user: meta.user,
        arch: meta.arch,
        priority_key: priority_key.to_string(),
        priority_label: priority_label.to_string(),
        elevated: meta.elevated,
        creation_unix_secs,
        kernel_secs,
        user_secs,
        threads: target.threads,
        handles: target.handles,
        working_set_mb,
        peak_working_set_mb,
        private_mb,
        pagefile_mb,
        paged_pool_kb,
        nonpaged_pool_kb,
        page_faults,
        io_read_ops: io.ReadOperationCount,
        io_write_ops: io.WriteOperationCount,
        io_other_ops: io.OtherOperationCount,
        io_read_bytes: io.ReadTransferCount,
        io_write_bytes: io.WriteTransferCount,
        io_other_bytes: io.OtherTransferCount,
        file_size_bytes,
        file_created_unix,
        file_modified_unix,
        file_accessed_unix,
        file_attributes,
        file_version,
        product_version,
        company_name,
        file_description,
        product_name,
        legal_copyright,
        original_filename,
        modules,
        windows,
        affinity_mask,
        system_affinity_mask,
        logical_cores: get_logical_cores(),
        gdi_objects,
        user_objects,
        threads_list,
    })
}

fn get_process_gui_objects(handle: HANDLE) -> (u32, u32) {
    let gdi = unsafe { GetGuiResources(handle, GR_GDIOBJECTS) };
    let user = unsafe { GetGuiResources(handle, GR_USEROBJECTS) };
    (gdi, user)
}

fn get_process_threads(pid: u32) -> Vec<ThreadItemInfo> {
    let snap = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) } {
        Ok(h) => OwnedHandle(h),
        Err(_) => return Vec::new(),
    };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    if unsafe { Thread32First(snap.0, &mut entry) }.is_ok() {
        loop {
            if entry.th32OwnerProcessID == pid {
                out.push(ThreadItemInfo {
                    tid: entry.th32ThreadID,
                    base_priority: entry.tpBasePri,
                });
                if out.len() >= 128 {
                    break;
                }
            }
            if unsafe { Thread32Next(snap.0, &mut entry) }.is_err() {
                break;
            }
        }
    }
    out
}

pub fn get_gpu_adapters() -> Vec<GpuAdapterInfo> {
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut idx = 0u32;
    let gb = 1024.0 * 1024.0 * 1024.0;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            let name = decode_utf16_z(&desc.Description).trim().to_string();
            let dedup_key = (desc.VendorId, desc.DeviceId, desc.DedicatedVideoMemory, name.clone());
            if !seen.insert(dedup_key) {
                continue;
            }
            let vendor = match desc.VendorId {
                0x10DE => "NVIDIA",
                0x1002 | 0x1022 => "AMD",
                0x8086 => "Intel",
                0x1414 => "Microsoft",
                _ => "GPU",
            }
            .to_string();
            let is_software = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
            out.push(GpuAdapterInfo {
                name,
                vendor,
                vendor_id: desc.VendorId,
                device_id: desc.DeviceId,
                vram_gb: desc.DedicatedVideoMemory as f64 / gb,
                shared_gb: desc.SharedSystemMemory as f64 / gb,
                is_software,
            });
        }
    }
    out
}

pub fn get_power_status() -> PowerStatusInfo {
    let mut sps = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut sps) }.is_ok();
    if !ok {
        return PowerStatusInfo {
            on_ac: true,
            battery_percent: None,
            has_battery: false,
            charging: false,
            battery_saver: false,
            life_secs: None,
        };
    }
    let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
    let battery_percent = if has_battery && sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };
    let life_secs = if has_battery && sps.BatteryLifeTime != u32::MAX {
        Some(sps.BatteryLifeTime)
    } else {
        None
    };
    PowerStatusInfo {
        on_ac: sps.ACLineStatus == 1,
        battery_percent,
        has_battery,
        charging: has_battery && (sps.BatteryFlag & 8) != 0,
        battery_saver: (sps.SystemStatusFlag & 1) != 0,
        life_secs,
    }
}

fn format_ipv4_ne(addr: u32) -> String {
    let b = addr.to_ne_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

fn tcp_state_label(state: u32) -> &'static str {
    match state {
        1 => "CLOSED",
        2 => "LISTENING",
        3 => "SYN_SENT",
        4 => "SYN_RCVD",
        5 => "ESTABLISHED",
        6 => "FIN_WAIT1",
        7 => "FIN_WAIT2",
        8 => "CLOSE_WAIT",
        9 => "CLOSING",
        10 => "LAST_ACK",
        11 => "TIME_WAIT",
        12 => "DELETE_TCB",
        _ => "UNKNOWN",
    }
}

pub fn get_network_connections() -> Vec<NetConnectionInfo> {
    let mut out = Vec::new();
    const AF_INET: u32 = 2;

    // TCP IPv4
    let mut size = 0u32;
    let _ = unsafe {
        GetExtendedTcpTable(None, &mut size, false, AF_INET, TCP_TABLE_OWNER_PID_ALL, 0)
    };
    if size > 0 && size < 32 * 1024 * 1024 {
        let mut buf = vec![0u8; size as usize];
        let rc = unsafe {
            GetExtendedTcpTable(
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut size,
                true,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if rc == 0 {
            let table = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
            let count = table.dwNumEntries as usize;
            let header_bytes = size_of::<u32>();
            let row_bytes = size_of::<windows::Win32::NetworkManagement::IpHelper::MIB_TCPROW_OWNER_PID>();
            let max_rows = buf.len().saturating_sub(header_bytes) / row_bytes.max(1);
            let rows = unsafe {
                std::slice::from_raw_parts(table.table.as_ptr(), count.min(max_rows))
            };
            for r in rows {
                if out.len() >= 1000 {
                    break;
                }
                out.push(NetConnectionInfo {
                    proto: "TCP".to_string(),
                    local_addr: format_ipv4_ne(r.dwLocalAddr),
                    local_port: u16::from_be((r.dwLocalPort & 0xFFFF) as u16),
                    remote_addr: format_ipv4_ne(r.dwRemoteAddr),
                    remote_port: u16::from_be((r.dwRemotePort & 0xFFFF) as u16),
                    state: tcp_state_label(r.dwState).to_string(),
                    pid: r.dwOwningPid,
                });
            }
        }
    }

    // UDP IPv4
    let mut usize_buf = 0u32;
    let _ = unsafe {
        GetExtendedUdpTable(None, &mut usize_buf, false, AF_INET, UDP_TABLE_OWNER_PID, 0)
    };
    if usize_buf > 0 && usize_buf < 32 * 1024 * 1024 {
        let mut buf = vec![0u8; usize_buf as usize];
        let rc = unsafe {
            GetExtendedUdpTable(
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut usize_buf,
                true,
                AF_INET,
                UDP_TABLE_OWNER_PID,
                0,
            )
        };
        if rc == 0 {
            let table = unsafe { &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID) };
            let count = table.dwNumEntries as usize;
            let header_bytes = size_of::<u32>();
            let row_bytes = size_of::<windows::Win32::NetworkManagement::IpHelper::MIB_UDPROW_OWNER_PID>();
            let max_rows = buf.len().saturating_sub(header_bytes) / row_bytes.max(1);
            let rows = unsafe {
                std::slice::from_raw_parts(table.table.as_ptr(), count.min(max_rows))
            };
            for r in rows {
                if out.len() >= 1500 {
                    break;
                }
                out.push(NetConnectionInfo {
                    proto: "UDP".to_string(),
                    local_addr: format_ipv4_ne(r.dwLocalAddr),
                    local_port: u16::from_be((r.dwLocalPort & 0xFFFF) as u16),
                    remote_addr: "*".to_string(),
                    remote_port: 0,
                    state: "LISTENING".to_string(),
                    pid: r.dwOwningPid,
                });
            }
        }
    }

    out
}

pub fn enumerate_services() -> Result<Vec<ServiceInfo>, String> {
    let scm = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) }
        .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
    let scm_guard = OwnedScHandle(scm);

    let mut bytes_needed = 0u32;
    let mut count = 0u32;
    let mut resume = 0u32;

    let _ = unsafe {
        EnumServicesStatusExW(
            scm_guard.0,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            None,
            &mut bytes_needed,
            &mut count,
            Some(&mut resume),
            PCWSTR::null(),
        )
    };
    if bytes_needed == 0 {
        return Ok(Vec::new());
    }

    let mut buf = vec![0u8; bytes_needed as usize];
    resume = 0;
    unsafe {
        EnumServicesStatusExW(
            scm_guard.0,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(&mut buf),
            &mut bytes_needed,
            &mut count,
            Some(&mut resume),
            PCWSTR::null(),
        )
    }
    .map_err(|e| format!("EnumServicesStatusExW failed: {e}"))?;

    let mut services = Vec::with_capacity(count as usize);
    unsafe {
        let entries = std::slice::from_raw_parts(
            buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            count as usize,
        );
        for entry in entries {
            let name = decode_pwstr(entry.lpServiceName);
            let display_name = decode_pwstr(entry.lpDisplayName);
            let pid = entry.ServiceStatusProcess.dwProcessId;
            let st = entry.ServiceStatusProcess.dwCurrentState;
            let (state_key, state_label) = if st == SERVICE_RUNNING {
                ("running", "Выполняется")
            } else if st == SERVICE_STOPPED {
                ("stopped", "Остановлена")
            } else if st == SERVICE_START_PENDING {
                ("starting", "Запускается")
            } else if st == SERVICE_STOP_PENDING {
                ("stopping", "Останавливается")
            } else {
                ("paused", "Приостановлена")
            };

            services.push(ServiceInfo {
                name,
                display_name,
                pid,
                state_key: state_key.to_string(),
                state_label: state_label.to_string(),
            });
        }
    }

    services.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(services)
}

pub fn control_service(name: &str, action: &str) -> Result<String, String> {
    let scm = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) }
        .map_err(|_| "Не удалось открыть диспетчер служб Windows".to_string())?;
    let scm_guard = OwnedScHandle(scm);

    let access = SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS;
    let name_w = to_wide(name);
    let svc = unsafe { OpenServiceW(scm_guard.0, PCWSTR::from_raw(name_w.as_ptr()), access) }
        .map_err(|_| format!("Отказано в доступе к службе «{name}». Запустите приложение от имени администратора."))?;
    let svc_guard = OwnedScHandle(svc);

    match action {
        "start" => {
            unsafe { StartServiceW(svc_guard.0, None) }
                .map_err(|e| format!("Не удалось запустить службу «{name}»: {e}"))?;
            Ok(format!("Служба «{name}» запущена."))
        }
        "stop" => {
            let mut status = SERVICE_STATUS::default();
            unsafe { ControlService(svc_guard.0, SERVICE_CONTROL_STOP, &mut status) }
                .map_err(|e| format!("Не удалось остановить службу «{name}»: {e}"))?;
            Ok(format!("Отправлена команда остановки службы «{name}»."))
        }
        "restart" => {
            let mut status = SERVICE_STATUS::default();
            let _ = unsafe { ControlService(svc_guard.0, SERVICE_CONTROL_STOP, &mut status) };
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(250));
                if unsafe {
                    windows::Win32::System::Services::QueryServiceStatus(svc_guard.0, &mut status)
                }
                .is_ok()
                    && status.dwCurrentState == SERVICE_STOPPED
                {
                    break;
                }
            }
            unsafe { StartServiceW(svc_guard.0, None) }
                .map_err(|e| format!("Не удалось перезапустить службу «{name}»: {e}"))?;
            Ok(format!("Служба «{name}» перезапущена."))
        }
        _ => Err(format!("Неизвестное действие со службой: {action}")),
    }
}

fn read_startup_approved_map(root: HKEY) -> HashMap<String, bool> {
    let mut map = HashMap::new();
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR::from_raw(subkey.as_ptr()), None, KEY_READ, &mut hkey) }.0
        != ERROR_SUCCESS_CODE
    {
        return map;
    }
    let key_guard = OwnedHKey(hkey);

    let mut idx = 0u32;
    loop {
        let mut name_buf = vec![0u16; 260];
        let mut name_len = name_buf.len() as u32;
        let mut val_type = 0u32;
        let mut data_buf = vec![0u8; 64];
        let mut data_len = data_buf.len() as u32;
        let err = unsafe {
            RegEnumValueW(
                key_guard.0,
                idx,
                Some(PWSTR::from_raw(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if err.0 != ERROR_SUCCESS_CODE {
            break;
        }
        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if data_len >= 1 {
            let b = data_buf[0];
            // Even values (2, 6, 0) indicate enabled in Windows StartupApproved; odd (3, 7) indicate disabled
            map.insert(name.to_lowercase(), b % 2 == 0);
        }
        idx += 1;
    }
    map
}

fn enum_run_key(root: HKEY, scope: &str, out: &mut Vec<StartupItem>) {
    let approved = read_startup_approved_map(root);
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR::from_raw(subkey.as_ptr()), None, KEY_READ, &mut hkey) }.0
        != ERROR_SUCCESS_CODE
    {
        return;
    }
    let key_guard = OwnedHKey(hkey);

    let mut idx = 0u32;
    loop {
        let mut name_buf = vec![0u16; 260];
        let mut name_len = name_buf.len() as u32;
        let mut val_type = 0u32;
        let mut data_buf = vec![0u8; 2048];
        let mut data_len = data_buf.len() as u32;
        let err = unsafe {
            RegEnumValueW(
                key_guard.0,
                idx,
                Some(PWSTR::from_raw(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if err.0 != ERROR_SUCCESS_CODE {
            break;
        }
        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let u16_cmd: Vec<u16> = data_buf[..data_len as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let command = if val_type == REG_SZ.0 || val_type == 2 {
            decode_utf16_z(&u16_cmd)
        } else {
            String::new()
        };
        let enabled = approved.get(&name.to_lowercase()).copied().unwrap_or(true);
        if !name.is_empty() && !command.is_empty() {
            out.push(StartupItem {
                name,
                command,
                scope: scope.to_string(),
                enabled,
            });
        }
        idx += 1;
    }
}

pub fn get_startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    enum_run_key(HKEY_CURRENT_USER, "HKCU", &mut items);
    enum_run_key(HKEY_LOCAL_MACHINE, "HKLM", &mut items);
    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items
}

pub fn set_startup_item_enabled(scope: &str, name: &str, enabled: bool) -> Result<bool, String> {
    let root = match scope {
        "HKCU" => HKEY_CURRENT_USER,
        "HKLM" => HKEY_LOCAL_MACHINE,
        _ => return Err("Неизвестный раздел реестра".to_string()),
    };
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR::from_raw(subkey.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if err.0 != ERROR_SUCCESS_CODE {
        return Err(format!(
            "Не удалось открыть раздел автозагрузки ({scope}). Возможно, требуются права администратора."
        ));
    }
    let key_guard = OwnedHKey(hkey);

    let name_w = to_wide(name);
    let mut payload = [0u8; 12];
    payload[0] = if enabled { 0x02 } else { 0x03 };

    let set_err = unsafe {
        RegSetValueExW(
            key_guard.0,
            PCWSTR::from_raw(name_w.as_ptr()),
            None,
            REG_BINARY,
            Some(&payload),
        )
    };
    if set_err.0 != ERROR_SUCCESS_CODE {
        return Err(format!("Ошибка записи в реестр (код {}): возможно, недостаточно прав.", set_err.0));
    }
    Ok(enabled)
}

pub fn get_active_sessions() -> Vec<SessionInfo> {
    let mut ptr: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
    let mut count = 0u32;
    if unsafe { WTSEnumerateSessionsW(Some(WTS_CURRENT_SERVER_HANDLE), 0, 1, &mut ptr, &mut count) }
        .is_err()
        || ptr.is_null()
    {
        return Vec::new();
    }
    let _guard = WtsMemGuard(ptr as *mut c_void);

    let mut sessions = Vec::new();
    unsafe {
        let slice = std::slice::from_raw_parts(ptr, count as usize);
        for s in slice {
            let mut user_ptr = PWSTR::null();
            let mut user_bytes = 0u32;
            let user = if WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                s.SessionId,
                WTSUserName,
                &mut user_ptr,
                &mut user_bytes,
            )
            .is_ok()
                && !user_ptr.0.is_null()
            {
                let _ug = WtsMemGuard(user_ptr.0 as *mut c_void);
                decode_pwstr(user_ptr)
            } else {
                String::new()
            };

            if user.is_empty() {
                continue;
            }

            let mut dom_ptr = PWSTR::null();
            let mut dom_bytes = 0u32;
            let domain = if WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                s.SessionId,
                WTSDomainName,
                &mut dom_ptr,
                &mut dom_bytes,
            )
            .is_ok()
                && !dom_ptr.0.is_null()
            {
                let _dg = WtsMemGuard(dom_ptr.0 as *mut c_void);
                decode_pwstr(dom_ptr)
            } else {
                String::new()
            };

            let station = decode_pwstr(s.pWinStationName);
            let state = match s.State {
                WTS_CONNECTSTATE_CLASS(0) => "Активна",
                WTS_CONNECTSTATE_CLASS(1) => "Подключена",
                WTS_CONNECTSTATE_CLASS(4) => "Отключена",
                _ => "Другое",
            }
            .to_string();

            sessions.push(SessionInfo {
                session_id: s.SessionId,
                user,
                domain,
                station,
                state,
            });
        }
    }
    sessions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current_handle_count() -> u32 {
        let mut count = 0u32;
        unsafe {
            GetProcessHandleCount(GetCurrentProcess(), &mut count)
                .expect("GetProcessHandleCount failed");
        }
        count
    }

    #[test]
    fn no_handle_leaks_across_extended_winapi_calls() {
        let cores = get_logical_cores();
        assert!(cores >= 1);
        let _ = get_cpu_brand();
        let _ = get_uptime_secs();
        let _ = is_current_process_elevated();
        let _ = get_system_times().expect("warmup system times");
        let _ = get_per_core_times(cores);
        let ram = get_memory_status().expect("warmup memory");
        assert!(ram.total_bytes > 0);
        let pi = get_performance_info().expect("warmup perf info");
        assert!(pi.commit_limit_gb > 0.0);
        assert!(!get_disks().is_empty());
        let _ = get_gpu_adapters();
        let _ = get_power_status();
        let _ = get_network_connections();
        let _ = get_network_interfaces();
        assert!(!enumerate_processes().expect("warmup procs").is_empty());
        let _ = enumerate_services().expect("warmup services");
        let _ = get_startup_items();
        let _ = get_active_sessions();
        let _ = get_default_taskmgr_status();
        let self_exe = std::env::current_exe().expect("current_exe").to_string_lossy().to_string();
        let icon_url = extract_file_icon_data_url(&self_exe, false).expect("extract self icon");
        assert!(icon_url.starts_with("data:image/png;base64,"));
        let self_props = get_process_properties_raw(std::process::id()).expect("self props");
        assert!(!self_props.modules.is_empty());

        let before = current_handle_count();

        for _ in 0..30 {
            let _ = get_system_times().expect("system times");
            let _ = get_per_core_times(cores);
            let _ = get_memory_status().expect("memory");
            let _ = get_performance_info().expect("perf info");
            let _ = get_disks();
            let _ = get_gpu_adapters();
            let _ = get_power_status();
            let _ = get_network_connections();
            let _ = get_network_interfaces();
            let _ = enumerate_processes().expect("procs");
            let _ = enumerate_services().expect("services");
            let _ = get_startup_items();
            let _ = get_active_sessions();
            let _ = extract_file_icon_data_url(&self_exe, false);
            let _ = get_process_properties_raw(std::process::id()).expect("self props");
            assert!(!kill_process_by_pid(u32::MAX));
            assert!(!kill_process_by_pid(0));
            assert!(!kill_process_by_pid(std::process::id()));
        }

        let after = current_handle_count();
        assert!(
            after <= before + 4,
            "possible handle leak detected: before={before}, after={after}"
        );
    }
}
