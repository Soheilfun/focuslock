use std::cell::RefCell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ScreenToClient, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MapVirtualKeyW, ReleaseCapture, SetCapture, TrackMouseEvent,
    MAPVK_VK_TO_CHAR, TME_LEAVE, TRACKMOUSEEVENT, VK_A, VK_BACK, VK_CONTROL, VK_DELETE, VK_END,
    VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, KillTimer, LoadCursorW, LoadIconW, PostQuitMessage,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos,
    TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, HWND_NOTOPMOST, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, IDC_IBEAM, MSG, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_EX_LAYERED,
    WS_POPUP,
};

use crate::cli::CliArgs;
use crate::native::{
    enable_dpi_awareness, force_foreground, install_hook, play_chime, remove_hook, set_blocking,
    set_taskbar, virtual_screen, window_dpi, work_area, SafetyGuard,
};
use crate::renderer::{HitBox, Renderer, SETUP_LOGICAL_H, SETUP_LOGICAL_W, WIDGET_LOGICAL_H, WIDGET_LOGICAL_W};
use crate::state::{AppState, HitTarget, TypedCommand, ViewMode};

const TIMER_TICK_ID: usize = 1;
const TIMER_CARET_ID: usize = 2;

struct AppController {
    hwnd: HWND,
    state: AppState,
    renderer: Renderer,
    hits: Vec<HitBox>,
    win_x: i32,
    win_y: i32,
    phys_w: i32,
    phys_h: i32,
    dpi: f32,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_orig_x: i32,
    drag_orig_y: i32,
    tracking_mouse: bool,
}

thread_local! {
    static APP_CELL: RefCell<Option<Box<AppController>>> = const { RefCell::new(None) };
}

fn with_app<F, R>(f: F) -> Option<R>
where
    F: FnOnce(&mut AppController) -> R,
{
    APP_CELL.with(|cell| {
        let mut borrow = cell.borrow_mut();
        borrow.as_mut().map(|app| f(app))
    })
}

impl AppController {
    fn sync_geometry(&mut self) {
        self.dpi = window_dpi(self.hwnd);
        let scale = self.dpi / 96.0;

        match self.state.view {
            ViewMode::Setup => {
                set_blocking(false);
                set_taskbar(true);
                self.phys_w = (SETUP_LOGICAL_W * scale).round() as i32;
                self.phys_h = (SETUP_LOGICAL_H * scale).round() as i32;
                let area = work_area();
                self.win_x = area.x + (area.w - self.phys_w) / 2;
                self.win_y = area.y + (area.h - self.phys_h) / 2;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_NOTOPMOST,
                        self.win_x,
                        self.win_y,
                        self.phys_w,
                        self.phys_h,
                        SWP_SHOWWINDOW,
                    );
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
            ViewMode::Work => {
                set_blocking(false);
                set_taskbar(true);
                self.phys_w = (WIDGET_LOGICAL_W * scale).round() as i32;
                self.phys_h = (WIDGET_LOGICAL_H * scale).round() as i32;
                let area = work_area();
                let margin = (20.0 * scale).round() as i32;
                self.win_x = area.x + area.w - self.phys_w - margin;
                self.win_y = area.y + margin;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        self.win_x,
                        self.win_y,
                        self.phys_w,
                        self.phys_h,
                        SWP_SHOWWINDOW,
                    );
                }
            }
            ViewMode::Rest => {
                set_blocking(true);
                set_taskbar(false);
                let vs = virtual_screen();
                self.win_x = vs.x;
                self.win_y = vs.y;
                self.phys_w = vs.w;
                self.phys_h = vs.h;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        self.win_x,
                        self.win_y,
                        self.phys_w,
                        self.phys_h,
                        SWP_SHOWWINDOW,
                    );
                }
                force_foreground(self.hwnd);
            }
        }
    }

    fn render(&mut self) {
        if let Ok(hits) = self.renderer.render_and_present(
            self.hwnd,
            self.win_x,
            self.win_y,
            self.phys_w,
            self.phys_h,
            self.dpi,
            &self.state,
        ) {
            self.hits = hits;
        }
    }

    fn hit_test(&self, phys_x: i32, phys_y: i32) -> Option<HitTarget> {
        let scale = self.dpi / 96.0;
        let lx = phys_x as f32 / scale;
        let ly = phys_y as f32 / scale;
        self.hits.iter().rev().find_map(|hb| {
            if lx >= hb.rect.left
                && lx <= hb.rect.right
                && ly >= hb.rect.top
                && ly <= hb.rect.bottom
            {
                Some(hb.target)
            } else {
                None
            }
        })
    }

    fn try_start_session(&mut self) {
        match self.state.start_session() {
            Ok(()) => {
                self.sync_geometry();
                self.render();
            }
            Err(msg) => {
                self.state.setup_error = Some(msg);
                self.render();
            }
        }
    }

    fn quit_app(&mut self) {
        self.state.allow_close = true;
        self.state.locked = false;
        set_blocking(false);
        set_taskbar(true);
        remove_hook();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_TICK_ID);
            let _ = KillTimer(self.hwnd, TIMER_CARET_ID);
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn advance_phase(&mut self) {
        play_chime();
        let prev_view = self.state.view;
        let finished = self.state.next_phase();
        if finished {
            self.quit_app();
            return;
        }
        if self.state.view != prev_view {
            self.sync_geometry();
        }
        self.render();
    }

    fn on_timer(&mut self, id: usize) {
        if id == TIMER_CARET_ID {
            if self.state.view == ViewMode::Setup && self.state.focused_field.is_some() {
                self.state.caret_visible = !self.state.caret_visible;
                self.render();
            }
            return;
        }

        if id == TIMER_TICK_ID {
            if self.state.view == ViewMode::Setup || self.state.paused {
                return;
            }
            if self.state.locked && !self.state.allow_close {
                unsafe {
                    if GetForegroundWindow() != self.hwnd {
                        force_foreground(self.hwnd);
                    }
                }
            }

            if self.state.remaining().is_zero() {
                self.advance_phase();
            } else {
                self.render();
            }
        }
    }

    fn on_mouse_move(&mut self, phys_x: i32, phys_y: i32) {
        if self.dragging {
            let mut cur = POINT::default();
            unsafe {
                if GetCursorPos(&mut cur).is_ok() {
                    self.win_x = self.drag_orig_x + (cur.x - self.drag_start_cursor.x);
                    self.win_y = self.drag_orig_y + (cur.y - self.drag_start_cursor.y);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        self.win_x,
                        self.win_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            return;
        }

        if !self.tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                if TrackMouseEvent(&mut tme).is_ok() {
                    self.tracking_mouse = true;
                }
            }
        }

        let target = self.hit_test(phys_x, phys_y);
        if self.state.hovered != target {
            self.state.hovered = target;
            self.render();
        }
    }

    fn on_mouse_leave(&mut self) {
        self.tracking_mouse = false;
        if self.state.hovered.is_some() {
            self.state.hovered = None;
            self.render();
        }
    }

    fn on_left_down(&mut self, phys_x: i32, phys_y: i32) {
        let hit = self.hit_test(phys_x, phys_y);
        match hit {
            Some(HitTarget::CloseBtn) => {
                self.quit_app();
            }
            Some(HitTarget::Preset(idx)) => {
                self.state.apply_preset(idx);
                self.render();
            }
            Some(HitTarget::Field(idx)) => {
                let was_focused = self.state.focused_field == Some(idx);
                self.state.focused_field = Some(idx);
                self.state.fields[idx].select_all = !was_focused;
                if was_focused {
                    self.state.fields[idx].move_end();
                }
                self.state.caret_visible = true;
                self.render();
            }
            Some(HitTarget::StartBtn) => {
                self.try_start_session();
            }
            Some(HitTarget::PauseBtn) => {
                self.state.toggle_pause();
                self.render();
            }
            Some(HitTarget::GearBtn) => {
                self.state.enter_setup();
                self.sync_geometry();
                self.render();
            }
            None => {
                if self.state.view == ViewMode::Setup && self.state.focused_field.is_some() {
                    self.state.focused_field = None;
                    self.render();
                }
                if !self.state.locked {
                    let mut cur = POINT::default();
                    unsafe {
                        if GetCursorPos(&mut cur).is_ok() {
                            self.dragging = true;
                            self.drag_start_cursor = cur;
                            self.drag_orig_x = self.win_x;
                            self.drag_orig_y = self.win_y;
                            SetCapture(self.hwnd);
                        }
                    }
                }
            }
        }
    }

    fn on_left_dblclk(&mut self, phys_x: i32, phys_y: i32) {
        if let Some(HitTarget::Field(idx)) = self.hit_test(phys_x, phys_y) {
            self.state.focused_field = Some(idx);
            self.state.fields[idx].select_all = true;
            self.render();
        }
    }

    fn on_left_up(&mut self) {
        if self.dragging {
            self.dragging = false;
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    fn on_set_cursor(&self) -> bool {
        if self.state.view == ViewMode::Rest {
            unsafe {
                if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(cur);
                    return true;
                }
            }
            return false;
        }

        let mut pt = POINT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_ok() && ScreenToClient(self.hwnd, &mut pt).as_bool() {
                let cursor_id = match self.hit_test(pt.x, pt.y) {
                    Some(HitTarget::Field(_)) => IDC_IBEAM,
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    SetCursor(cur);
                    return true;
                }
            }
        }
        false
    }

    fn on_key_down(&mut self, vk: u16) {
        if self.state.view == ViewMode::Setup {
            if vk == VK_RETURN.0 {
                self.try_start_session();
                return;
            }
            if vk == VK_TAB.0 {
                let shift = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                let next = match (self.state.focused_field, shift) {
                    (Some(i), false) => (i + 1) % 4,
                    (Some(i), true) => (i + 3) % 4,
                    (None, false) => 0,
                    (None, true) => 3,
                };
                self.state.focused_field = Some(next);
                self.state.fields[next].select_all = true;
                self.state.caret_visible = true;
                self.render();
                return;
            }
            if let Some(idx) = self.state.focused_field {
                let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
                let field = &mut self.state.fields[idx];
                let mut changed = true;
                if ctrl && vk == VK_A.0 {
                    field.select_all = true;
                } else if vk == VK_BACK.0 {
                    field.backspace();
                } else if vk == VK_DELETE.0 {
                    field.delete();
                } else if vk == VK_LEFT.0 {
                    field.move_left();
                } else if vk == VK_RIGHT.0 {
                    field.move_right();
                } else if vk == VK_HOME.0 {
                    field.move_home();
                } else if vk == VK_END.0 {
                    field.move_end();
                } else {
                    changed = false;
                }
                if changed {
                    self.state.caret_visible = true;
                    self.render();
                }
            }
            return;
        }

        // Work or Rest view
        if self.state.view == ViewMode::Work && vk == VK_SPACE.0 {
            self.state.toggle_pause();
            self.render();
            return;
        }

        // Map virtual key to unshifted character so `unlock` and `skip` work even when the IME/keyboard layout is Persian.
        let mapped = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) };
        let ch_val = mapped & 0xFFFF;
        if ch_val >= 0x20 && ch_val <= 0x7E {
            if let Some(ch) = char::from_u32(ch_val) {
                match self.state.push_typed_char(ch) {
                    TypedCommand::Unlock => self.quit_app(),
                    TypedCommand::Skip => self.advance_phase(),
                    TypedCommand::None => {}
                }
            }
        }
    }

    fn on_char(&mut self, code_unit: u16) {
        if self.state.view != ViewMode::Setup {
            return;
        }
        let Some(idx) = self.state.focused_field else {
            return;
        };
        if let Some(ch) = char::from_u32(code_unit as u32) {
            if matches!(ch, '0'..='9' | '۰'..='۹' | '٠'..='٩') {
                self.state.fields[idx].insert_char(ch);
                self.state.caret_visible = true;
                self.render();
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            with_app(|app| app.on_timer(wparam.0));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.on_mouse_move(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.on_mouse_leave());
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.on_left_down(x, y));
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.on_left_dblclk(x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_app(|app| app.on_left_up());
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit_client = (lparam.0 & 0xFFFF) as u32 == 1; // HTCLIENT
            if hit_client {
                if let Some(true) = with_app(|app| app.on_set_cursor()) {
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            with_app(|app| app.on_key_down(wparam.0 as u16));
            LRESULT(0)
        }
        WM_CHAR => {
            with_app(|app| app.on_char(wparam.0 as u16));
            LRESULT(0)
        }
        WM_DPICHANGED => {
            with_app(|app| {
                app.sync_geometry();
                app.render();
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let active_state = (wparam.0 & 0xFFFF) as u32;
            if active_state == WA_INACTIVE {
                with_app(|app| {
                    if app.state.locked && !app.state.allow_close {
                        force_foreground(app.hwnd);
                    }
                });
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let allow = with_app(|app| app.state.allow_close).unwrap_or(true);
            if allow {
                DestroyWindow(hwnd).ok();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run(cli: CliArgs) -> windows::core::Result<()> {
    enable_dpi_awareness();
    SafetyGuard::install_panic_hook();
    let _guard = SafetyGuard;
    let _ = install_hook();

    let start_immediately = cli.start;
    let state = AppState::new(cli);
    let renderer = Renderer::new()?;

    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("FocusLockWindowClass");
        let icon = LoadIconW(hinstance, PCWSTR(1 as *const u16))
            .or_else(|_| LoadIconW(None, windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION))
            .unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: icon,
            hCursor: cursor,
            hbrBackground: HBRUSH::default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_APPWINDOW,
            class_name,
            w!("Focus Lock"),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            460,
            580,
            None,
            None,
            hinstance,
            None,
        )?;

        let mut controller = Box::new(AppController {
            hwnd,
            state,
            renderer,
            hits: Vec::new(),
            win_x: 0,
            win_y: 0,
            phys_w: 460,
            phys_h: 580,
            dpi: 96.0,
            dragging: false,
            drag_start_cursor: POINT::default(),
            drag_orig_x: 0,
            drag_orig_y: 0,
            tracking_mouse: false,
        });

        controller.state.enter_setup();
        if start_immediately {
            let _ = controller.state.start_session();
        }
        controller.sync_geometry();
        controller.render();

        SetTimer(hwnd, TIMER_TICK_ID, 250, None);
        SetTimer(hwnd, TIMER_CARET_ID, 530, None);

        APP_CELL.with(|cell| {
            *cell.borrow_mut() = Some(controller);
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        APP_CELL.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }

    Ok(())
}
