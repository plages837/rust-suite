use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{FILETIME, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    LookupAccountSidW, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SID_NAME_USE,
};
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, GetCompressedFileSizeW,
    GetDiskFreeSpaceExW, GetDriveTypeW, GetFileAttributesExW, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, GetLogicalDriveStringsW, GetVolumeInformationW, SetFileAttributesW,
    VerQueryValueW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES,
    GET_FILEEX_INFO_LEVELS, GetFileExInfoStandard, VS_FIXEDFILEINFO, WIN32_FILE_ATTRIBUTE_DATA,
    WIN32_FIND_STREAM_DATA,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    SHFileOperationW, SHGetFileInfoW, SHGetKnownFolderPath, ShellExecuteExW, ShellExecuteW,
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOLDERID_Desktop, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos,
    FO_DELETE, KNOWN_FOLDER_FLAG, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, SHFILEINFOW,
    SHFILEOPSTRUCTW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, SystemParametersInfoW, HICON, ICONINFO, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER, SW_SHOWNORMAL,
};

const UNIX_EPOCH_OFFSET_100NS: u64 = 116_444_736_000_000_000;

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

struct OwnedCoTaskMem(PWSTR);
impl Drop for OwnedCoTaskMem {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0 .0 as *const c_void));
            }
        }
    }
}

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

fn resolve_known_folder(guid: &GUID) -> Option<String> {
    let raw = unsafe { SHGetKnownFolderPath(guid, KNOWN_FOLDER_FLAG(0), None) }.ok()?;
    let guard = OwnedCoTaskMem(raw);
    let path = unsafe { decode_pwstr(guard.0) };
    if path.trim().is_empty() {
        None
    } else {
        Some(path)
    }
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
fn filetime_to_unix_secs(ft: FILETIME) -> Option<u64> {
    let t = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    t.checked_sub(UNIX_EPOCH_OFFSET_100NS)
        .map(|d| d / 10_000_000)
}

#[derive(Debug, Clone, Serialize)]
pub struct DriveInfo {
    pub path: String,
    pub label: String,
    pub fs_type: String,
    pub drive_type: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KnownFolder {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileProperties {
    pub name: String,
    pub path: String,
    pub parent: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub folder_files: Option<u64>,
    pub folder_dirs: Option<u64>,
    pub truncated: bool,
    pub created_unix: Option<u64>,
    pub modified_unix: Option<u64>,
    pub accessed_unix: Option<u64>,
    pub attributes: Vec<String>,
    pub file_version: String,
    pub product_version: String,
    pub company_name: String,
    pub file_description: String,
    pub product_name: String,
    pub legal_copyright: String,
}

pub fn get_drives() -> Vec<DriveInfo> {
    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if len == 0 {
        return Vec::new();
    }
    let slice = &buf[..len.min(buf.len())];
    let mut out = Vec::new();

    for part in slice.split(|&ch| ch == 0) {
        if part.is_empty() {
            continue;
        }
        let path = String::from_utf16_lossy(part);
        let root_w = to_wide(&path);
        let dtype_code = unsafe { GetDriveTypeW(PCWSTR::from_raw(root_w.as_ptr())) };
        let drive_type = match dtype_code {
            2 => "Съёмный",
            3 => "Локальный",
            4 => "Сетевой",
            5 => "CD/DVD",
            6 => "RAM-диск",
            _ => "Диск",
        }
        .to_string();

        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR::from_raw(root_w.as_ptr()),
                Some(&mut free_avail),
                Some(&mut total_bytes),
                Some(&mut total_free),
            )
        }
        .is_ok();
        if !ok || total_bytes == 0 {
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

        out.push(DriveInfo {
            path,
            label,
            fs_type,
            drive_type,
            total_bytes,
            free_bytes: total_free,
            used_bytes,
            percent,
        });
    }
    out
}

pub fn get_known_folders() -> Vec<KnownFolder> {
    let mut folders = Vec::new();
    let specs: [(&str, &str, GUID); 7] = [
        ("desktop", "Рабочий стол", FOLDERID_Desktop),
        ("downloads", "Загрузки", FOLDERID_Downloads),
        ("documents", "Документы", FOLDERID_Documents),
        ("pictures", "Изображения", FOLDERID_Pictures),
        ("music", "Музыка", FOLDERID_Music),
        ("videos", "Видео", FOLDERID_Videos),
        ("home", "Пользователь", FOLDERID_Profile),
    ];

    for (id, name, guid) in specs {
        if let Some(resolved) = resolve_known_folder(&guid) {
            if Path::new(&resolved).exists() {
                folders.push(KnownFolder {
                    id: id.to_string(),
                    name: name.to_string(),
                    path: resolved,
                });
            }
        }
    }
    folders
}

pub fn get_file_win_flags(path: &str) -> (bool, bool) {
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
        return (false, false);
    }
    let hidden = (data.dwFileAttributes & 0x02) != 0;
    let system = (data.dwFileAttributes & 0x04) != 0;
    (hidden, system)
}

struct OwnedLocalAlloc(HLOCAL);
impl Drop for OwnedLocalAlloc {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = LocalFree(Some(self.0));
            }
        }
    }
}

struct OwnedFindHandle(HANDLE);
impl Drop for OwnedFindHandle {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0 .0.is_null() {
            unsafe {
                let _ = FindClose(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NtfsStreamInfo {
    pub name: String,
    pub size_bytes: u64,
}

pub fn get_compressed_size(path: &str) -> Option<u64> {
    let path_w = to_wide(path);
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(PCWSTR::from_raw(path_w.as_ptr()), Some(&mut high)) };
    if low == u32::MAX {
        return None;
    }
    Some(((high as u64) << 32) | (low as u64))
}

pub fn get_file_owner(path: &str) -> String {
    let path_w = to_wide(path);
    let mut owner_sid = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR::from_raw(path_w.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner_sid),
            None,
            None,
            None,
            &mut sd,
        )
    };
    let _sd_guard = OwnedLocalAlloc(HLOCAL(sd.0));
    if status.0 != 0 || owner_sid.0.is_null() {
        return String::new();
    }
    let mut name_buf = vec![0u16; 128];
    let mut dom_buf = vec![0u16; 128];
    let mut name_len = name_buf.len() as u32;
    let mut dom_len = dom_buf.len() as u32;
    let mut sid_use = SID_NAME_USE::default();
    let ok = unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            owner_sid,
            Some(PWSTR::from_raw(name_buf.as_mut_ptr())),
            &mut name_len,
            Some(PWSTR::from_raw(dom_buf.as_mut_ptr())),
            &mut dom_len,
            &mut sid_use,
        )
    };
    if ok.is_err() {
        return String::new();
    }
    let name = decode_utf16_z(&name_buf[..name_len as usize]);
    let dom = decode_utf16_z(&dom_buf[..dom_len as usize]);
    if dom.is_empty() {
        name
    } else {
        format!("{dom}\\{name}")
    }
}

pub fn list_ntfs_streams(path: &str) -> Vec<NtfsStreamInfo> {
    let path_w = to_wide(path);
    let mut data: WIN32_FIND_STREAM_DATA = unsafe { zeroed() };
    let handle = unsafe {
        FindFirstStreamW(
            PCWSTR::from_raw(path_w.as_ptr()),
            FindStreamInfoStandard,
            &mut data as *mut _ as *mut c_void,
            None,
        )
    };
    let Ok(h) = handle else {
        return Vec::new();
    };
    if h == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let _guard = OwnedFindHandle(h);
    let mut out = Vec::new();
    loop {
        let sname = decode_utf16_z(&data.cStreamName);
        if !sname.is_empty() {
            out.push(NtfsStreamInfo {
                name: sname,
                size_bytes: data.StreamSize.max(0) as u64,
            });
        }
        if out.len() >= 32 {
            break;
        }
        if unsafe { FindNextStreamW(h, &mut data as *mut _ as *mut c_void) }.is_err() {
            break;
        }
    }
    out
}

pub fn unblock_zone_identifier(path: &str) -> Result<(), String> {
    let ads_path = format!("{path}:Zone.Identifier");
    match std::fs::remove_file(&ads_path) {
        Ok(()) => Ok(()),
        Err(e) => Err(format!("Поток Zone.Identifier не найден или нет доступа: {e}")),
    }
}

pub fn set_file_attributes_ext(
    path: &str,
    readonly: bool,
    hidden: bool,
    system: bool,
    archive: bool,
) -> Result<(), String> {
    let path_w = to_wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe {
        GetFileAttributesExW(
            PCWSTR::from_raw(path_w.as_ptr()),
            GetFileExInfoStandard as GET_FILEEX_INFO_LEVELS,
            &mut data as *mut _ as *mut c_void,
        )
    }
    .map_err(|e| format!("Не удалось прочитать атрибуты: {e}"))?;

    let mut flags = data.dwFileAttributes;
    let toggle = |f: &mut u32, bit: u32, on: bool| {
        if on { *f |= bit; } else { *f &= !bit; }
    };
    toggle(&mut flags, 0x01, readonly);
    toggle(&mut flags, 0x02, hidden);
    toggle(&mut flags, 0x04, system);
    toggle(&mut flags, 0x20, archive);
    if flags == 0 {
        flags = FILE_ATTRIBUTE_NORMAL.0;
    }
    unsafe {
        SetFileAttributesW(
            PCWSTR::from_raw(path_w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(flags),
        )
    }
    .map_err(|e| format!("Не удалось изменить атрибуты: {e}"))
}

pub fn open_with_dialog(path: &str) -> Result<(), String> {
    // Windows native Open With dialog via rundll32 shell32,OpenAs_RunDLL (reliable & zero COM init issues)
    let param = format!("shell32.dll,OpenAs_RunDLL {path}");
    shell_execute("open", "rundll32.exe", Some(&param))
}

pub fn set_desktop_wallpaper(path: &str) -> Result<(), String> {
    let p = Path::new(path.trim());
    if !p.is_file() {
        return Err("Файл изображения не найден".to_string());
    }
    let wide = to_wide(&p.to_string_lossy());
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|e| format!("Не удалось установить обои рабочего стола: {e}"))
}

pub fn get_drive_fs_type(path: &str) -> (String, String) {
    let p = Path::new(path);
    let root = p
        .ancestors()
        .last()
        .map(|a| a.to_string_lossy().to_string())
        .unwrap_or_default();
    if root.is_empty() {
        return (String::new(), String::new());
    }
    let root_w = to_wide(&root);
    let mut vol_name = vec![0u16; 64];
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
    (root, decode_utf16_z(&fs_name))
}

pub fn get_raw_file_flags(path: &str) -> u32 {
    let path_w = to_wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    if unsafe {
        GetFileAttributesExW(
            PCWSTR::from_raw(path_w.as_ptr()),
            GetFileExInfoStandard as GET_FILEEX_INFO_LEVELS,
            &mut data as *mut _ as *mut c_void,
        )
    }
    .is_ok()
    {
        data.dwFileAttributes
    } else {
        0
    }
}

pub fn set_file_attributes(path: &str, readonly: bool, hidden: bool) -> Result<(), String> {
    let path_w = to_wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe {
        GetFileAttributesExW(
            PCWSTR::from_raw(path_w.as_ptr()),
            GetFileExInfoStandard as GET_FILEEX_INFO_LEVELS,
            &mut data as *mut _ as *mut c_void,
        )
    }
    .map_err(|e| format!("Не удалось прочитать атрибуты файла: {e}"))?;

    let mut flags = data.dwFileAttributes;
    if readonly {
        flags |= 0x01;
    } else {
        flags &= !0x01;
    }
    if hidden {
        flags |= 0x02;
    } else {
        flags &= !0x02;
    }
    // Preserve normal attribute if all cleared
    if flags == 0 {
        flags = FILE_ATTRIBUTE_NORMAL.0;
    }
    unsafe {
        SetFileAttributesW(
            PCWSTR::from_raw(path_w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(flags),
        )
    }
    .map_err(|e| format!("Не удалось изменить атрибуты: {e}"))
}

pub fn extract_icon_data_url(path: &str, is_dir: bool, ext: &str, large: bool) -> Option<String> {
    let lower_ext = ext.to_ascii_lowercase();
    let use_real_path = !is_dir && matches!(lower_ext.as_str(), "exe" | "lnk" | "ico" | "scr");

    let (lookup_str, attrs, base_flags) = if use_real_path && !path.is_empty() {
        (path.to_string(), FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_ICON)
    } else if is_dir {
        (
            "folder".to_string(),
            FILE_ATTRIBUTE_DIRECTORY,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
        )
    } else if !lower_ext.is_empty() {
        (
            format!("file.{lower_ext}"),
            FILE_ATTRIBUTE_NORMAL,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
        )
    } else {
        (
            "file".to_string(),
            FILE_ATTRIBUTE_NORMAL,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
        )
    };

    let path_w = to_wide(&lookup_str);
    let mut sfi: SHFILEINFOW = unsafe { zeroed() };
    let flags = base_flags | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };

    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR::from_raw(path_w.as_ptr()),
            attrs,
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
            biHeight: -(h as i32),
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

    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    drop(mask_guard);
    drop(color_guard);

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

pub fn move_to_recycle_bin(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut from_w: Vec<u16> = Vec::new();
    for p in paths {
        let trimmed = p.trim();
        if trimmed.is_empty() {
            continue;
        }
        from_w.extend(trimmed.encode_utf16());
        from_w.push(0);
    }
    from_w.push(0); // double null terminator required by SHFileOperationW

    let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = PCWSTR::from_raw(from_w.as_ptr());
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT).0 as u16;

    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        Err(format!("Не удалось переместить в корзину (код WinAPI: {code})"))
    } else if op.fAnyOperationsAborted.as_bool() {
        Err("Операция удаления была отменена".to_string())
    } else {
        Ok(())
    }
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
        Err(format!("Не удалось открыть «{file}» (код ShellExecuteW: {code})"))
    } else {
        Ok(())
    }
}

pub fn open_native_properties(path: &str) -> Result<(), String> {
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

fn query_file_version_info(path: &str) -> (String, String, String, String, String, String) {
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

    let mut langs = Vec::new();
    let q = to_wide("\\VarFileInfo\\Translation");
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    if unsafe {
        VerQueryValueW(
            block.as_ptr() as *const c_void,
            PCWSTR::from_raw(q.as_ptr()),
            &mut ptr,
            &mut len,
        )
    }
    .as_bool()
        && !ptr.is_null()
        && len >= 4
    {
        let pairs = unsafe { std::slice::from_raw_parts(ptr as *const u16, (len as usize) / 2) };
        for pair in pairs.chunks_exact(2) {
            langs.push(format!("{:04x}{:04x}", pair[0], pair[1]));
        }
    }
    for fb in ["041904b0", "040904b0", "040904e4", "000004b0"] {
        if !langs.iter().any(|l| l == fb) {
            langs.push(fb.to_string());
        }
    }

    let pick = |k: &str| -> String {
        for lc in &langs {
            let v = query_version_string(&block, lc, k);
            if !v.is_empty() {
                return v;
            }
        }
        String::new()
    };

    let mut file_version = pick("FileVersion");
    let mut product_version = pick("ProductVersion");

    if file_version.is_empty() || product_version.is_empty() {
        let root_q = to_wide("\\");
        let mut fptr: *mut c_void = std::ptr::null_mut();
        let mut flen = 0u32;
        if unsafe {
            VerQueryValueW(
                block.as_ptr() as *const c_void,
                PCWSTR::from_raw(root_q.as_ptr()),
                &mut fptr,
                &mut flen,
            )
        }
        .as_bool()
            && !fptr.is_null()
            && (flen as usize) >= size_of::<VS_FIXEDFILEINFO>()
        {
            let fixed = unsafe { &*(fptr as *const VS_FIXEDFILEINFO) };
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
    )
}

pub fn get_item_win_properties(path: &str) -> Result<FileProperties, String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(format!("Элемент не найден: {path}"));
    }
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let parent = p
        .parent()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let path_w = to_wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe {
        GetFileAttributesExW(
            PCWSTR::from_raw(path_w.as_ptr()),
            GetFileExInfoStandard as GET_FILEEX_INFO_LEVELS,
            &mut data as *mut _ as *mut c_void,
        )
    }
    .map_err(|e| format!("Не удалось прочитать атрибуты: {e}"))?;

    let f = data.dwFileAttributes;
    let is_dir = (f & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
    let mut attributes = Vec::new();
    if f & 0x01 != 0 { attributes.push("Только чтение".to_string()); }
    if f & 0x02 != 0 { attributes.push("Скрытый".to_string()); }
    if f & 0x04 != 0 { attributes.push("Системный".to_string()); }
    if f & 0x20 != 0 { attributes.push("Архивный".to_string()); }
    if f & 0x800 != 0 { attributes.push("Сжатый".to_string()); }

    let mut size_bytes = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
    let mut folder_files = None;
    let mut folder_dirs = None;
    let mut truncated = false;

    if is_dir {
        let mut stack = vec![p.to_path_buf()];
        let mut files = 0u64;
        let mut dirs = 0u64;
        let mut total = 0u64;
        let mut visited = 0usize;
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    visited += 1;
                    if visited > 30_000 {
                        truncated = true;
                        break;
                    }
                    if let Ok(meta) = entry.metadata() {
                        if meta.is_dir() {
                            dirs += 1;
                            stack.push(entry.path());
                        } else {
                            files += 1;
                            total = total.saturating_add(meta.len());
                        }
                    }
                }
            }
            if truncated {
                break;
            }
        }
        size_bytes = total;
        folder_files = Some(files);
        folder_dirs = Some(dirs);
    }

    let (file_version, product_version, company_name, file_description, product_name, legal_copyright) =
        if !is_dir {
            query_file_version_info(path)
        } else {
            Default::default()
        };

    Ok(FileProperties {
        name,
        path: path.to_string(),
        parent,
        is_dir,
        size_bytes,
        folder_files,
        folder_dirs,
        truncated,
        created_unix: filetime_to_unix_secs(data.ftCreationTime),
        modified_unix: filetime_to_unix_secs(data.ftLastWriteTime),
        accessed_unix: filetime_to_unix_secs(data.ftLastAccessTime),
        attributes,
        file_version,
        product_version,
        company_name,
        file_description,
        product_name,
        legal_copyright,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_icons_and_props_work_cleanly() {
        let drives = get_drives();
        assert!(!drives.is_empty(), "expected at least one drive");
        let known = get_known_folders();
        assert!(!known.is_empty(), "expected known folders via SHGetKnownFolderPath");
        if let Some(dl) = known.iter().find(|f| f.id == "downloads") {
            println!("Resolved Downloads folder: {}", dl.path);
        }
        let self_exe = std::env::current_exe().expect("current_exe").to_string_lossy().to_string();
        for _ in 0..20 {
            let _ = get_drives();
            let icon = extract_icon_data_url(&self_exe, false, "exe", false);
            assert!(icon.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
            let dir_icon = extract_icon_data_url("", true, "", false);
            assert!(dir_icon.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
            let props = get_item_win_properties(&self_exe).expect("self props");
            assert!(props.size_bytes > 0);
        }
    }
}
