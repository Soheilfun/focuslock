use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::core::w;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SetFocus, VK_CONTROL, VK_ESCAPE, VK_F4, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SNAPSHOT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CallNextHookEx, EnumWindows, FindWindowW, GetClassNameW,
    GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SetForegroundWindow,
    SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx,
    HHOOK, HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MB_ICONEXCLAMATION, SM_CXSCREEN,
    SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SPI_GETWORKAREA, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_KEYBOARD_LL,
};

static BLOCKING: AtomicBool = AtomicBool::new(false);
static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);

pub fn enable_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn window_dpi(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = if !hwnd.0.is_null() {
            GetDpiForWindow(hwnd)
        } else {
            GetDpiForSystem()
        };
        if dpi == 0 {
            96.0
        } else {
            dpi as f32
        }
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

/// Reliably brings the lock window to the foreground even when triggered from a background timer.
pub fn force_foreground(hwnd: HWND) {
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

#[derive(Debug, Clone, Copy)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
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

pub fn virtual_screen() -> PixelRect {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        PixelRect { x, y, w, h }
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

/// Ensures taskbar and keyboard hook are always restored on normal exit or panic.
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
