use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::core::w;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SetFocus, VK_CONTROL, VK_ESCAPE, VK_F4, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SNAPSHOT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CallNextHookEx, EnumWindows, FindWindowW, GetClassNameW,
    GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SetForegroundWindow,
    SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx,
    HHOOK, HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MB_ICONEXCLAMATION, SM_CXSCREEN,
    SM_CYSCREEN, SPI_GETDESKWALLPAPER, SPI_GETWORKAREA, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_KEYBOARD_LL,
};

static BLOCKING: AtomicBool = AtomicBool::new(false);
static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);

#[derive(Debug, Clone, Copy)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct MonitorBounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_w: i32,
    pub work_h: i32,
    pub is_primary: bool,
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorBounds>);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmon, &mut info).as_bool() {
        let rc = info.rcMonitor;
        let wk = info.rcWork;
        list.push(MonitorBounds {
            x: rc.left,
            y: rc.top,
            w: (rc.right - rc.left).max(1),
            h: (rc.bottom - rc.top).max(1),
            work_x: wk.left,
            work_y: wk.top,
            work_w: (wk.right - wk.left).max(1),
            work_h: (wk.bottom - wk.top).max(1),
            is_primary: (info.dwFlags & 1) != 0, // MONITORINFOF_PRIMARY = 1
        });
    }
    BOOL(1)
}

pub fn all_monitors() -> Vec<MonitorBounds> {
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitors_proc),
            LPARAM(&mut list as *mut Vec<MonitorBounds> as isize),
        );
    }
    if list.is_empty() {
        let wa = work_area();
        let (pw, ph) = primary_screen();
        list.push(MonitorBounds {
            x: 0,
            y: 0,
            w: pw,
            h: ph,
            work_x: wa.x,
            work_y: wa.y,
            work_w: wa.w,
            work_h: wa.h,
            is_primary: true,
        });
    }
    list
}

pub fn primary_monitor() -> MonitorBounds {
    let all = all_monitors();
    all.iter()
        .copied()
        .find(|m| m.is_primary)
        .unwrap_or(all[0])
}

pub fn monitor_work_area_for_point(x: i32, y: i32) -> PixelRect {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let wk = info.rcWork;
            return PixelRect {
                x: wk.left,
                y: wk.top,
                w: (wk.right - wk.left).max(1),
                h: (wk.bottom - wk.top).max(1),
            };
        }
    }
    work_area()
}

pub fn set_topmost_bounds_raw(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32, activate: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    let mut flags = SWP_SHOWWINDOW;
    if !activate {
        flags |= windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE;
    }
    unsafe {
        // Set twice so any WM_DPICHANGED triggered when moving across monitors cannot deform size.
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags);
    }
}

pub fn set_blocking(blocking: bool) {
    BLOCKING.store(blocking, Ordering::SeqCst);
}

pub fn install_hook() -> bool {
    if HOOK_HANDLE.load(Ordering::SeqCst) != 0 {
        return true;
    }
    unsafe {
        let hmod = GetModuleHandleW(None).unwrap_or_default();
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), hmod, 0) {
            Ok(hhk) => {
                HOOK_HANDLE.store(hhk.0 as isize, Ordering::SeqCst);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn remove_hook() {
    let raw = HOOK_HANDLE.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut _));
        }
    }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && BLOCKING.load(Ordering::Relaxed) {
        let kbd = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kbd.vkCode;
        let alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0
            || (kbd.flags.0 & LLKHF_ALTDOWN.0) != 0;
        let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;

        let block = vk == VK_LWIN.0 as u32
            || vk == VK_RWIN.0 as u32
            || (vk == VK_TAB.0 as u32 && alt)
            || (vk == VK_ESCAPE.0 as u32 && (alt || ctrl))
            || (vk == VK_F4.0 as u32 && alt)
            || vk == VK_SNAPSHOT.0 as u32;

        if block {
            return LRESULT(1);
        }
    }
    let raw = HOOK_HANDLE.load(Ordering::Relaxed);
    CallNextHookEx(HHOOK(raw as *mut _), code, wparam, lparam)
}

unsafe extern "system" fn enum_taskbar_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        if cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd" {
            let cmd = if lparam.0 != 0 { SW_SHOW } else { SW_HIDE };
            let _ = ShowWindow(hwnd, cmd);
        }
    }
    BOOL(1)
}

pub fn set_taskbar(visible: bool) {
    unsafe {
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        let _ = EnumWindows(Some(enum_taskbar_proc), LPARAM(if visible { 1 } else { 0 }));
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !tray.0.is_null() {
                let _ = ShowWindow(tray, cmd);
            }
        }
        if let Ok(start) = FindWindowW(w!("Button"), w!("Start")) {
            if !start.0.is_null() {
                let _ = ShowWindow(start, cmd);
            }
        }
    }
}

pub fn play_chime() {
    unsafe {
        let _ = MessageBeep(MB_ICONEXCLAMATION);
    }
}

pub fn is_alt_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 }
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) & 63] as char);
        out.push(TABLE[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n & 63] as char
        } else {
            '='
        });
    }
    out
}

fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Reads the current Windows desktop wallpaper and returns a `data:image/...;base64,...` URI if found.
pub fn desktop_wallpaper_data_url() -> Option<String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    let mut buf = [0u16; 512];
    unsafe {
        if SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let path = String::from_utf16_lossy(&buf[..end]);
            if !path.trim().is_empty() {
                candidates.push(std::path::PathBuf::from(path));
            }
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        candidates.push(
            std::path::PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Themes")
                .join("TranscodedWallpaper"),
        );
    }

    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            if bytes.len() > 32 && bytes.len() <= 24 * 1024 * 1024 {
                if let Some(mime) = detect_image_mime(&bytes) {
                    return Some(format!("data:{mime};base64,{}", encode_base64(&bytes)));
                }
            }
        }
    }
    None
}

pub fn force_foreground_raw(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);

        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
}

pub fn work_area() -> PixelRect {
    unsafe {
        let mut rect = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return PixelRect {
                x: rect.left,
                y: rect.top,
                w: (rect.right - rect.left).max(1),
                h: (rect.bottom - rect.top).max(1),
            };
        }
        let (pw, ph) = primary_screen();
        PixelRect {
            x: 0,
            y: 0,
            w: pw,
            h: ph,
        }
    }
}

pub fn primary_screen() -> (i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(1),
            GetSystemMetrics(SM_CYSCREEN).max(1),
        )
    }
}

pub struct SafetyGuard;

impl SafetyGuard {
    pub fn install_panic_hook() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            set_blocking(false);
            set_taskbar(true);
            remove_hook();
            prev(info);
        }));
    }
}

impl Drop for SafetyGuard {
    fn drop(&mut self) {
        set_blocking(false);
        set_taskbar(true);
        remove_hook();
    }
}
