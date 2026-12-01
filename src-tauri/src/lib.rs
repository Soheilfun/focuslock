mod cli;
mod native;
mod settings;
mod state;

use std::sync::Mutex;
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use cli::CliArgs;
use native::{
    all_monitors, desktop_wallpaper_data_url, force_foreground_raw, install_hook, is_alt_down,
    monitor_work_area_for_point, play_chime, primary_monitor, remove_hook, set_blocking,
    set_taskbar, set_topmost_bounds_raw, work_area, SafetyGuard,
};
use settings::{FocusMode, HardChallengeKind};
use state::{AppState, TypedCommand, UiSnapshot, ViewMode};

const SETUP_LOGICAL_W: f64 = 468.0;
const SETUP_LOGICAL_H: f64 = 582.0;
const WIDGET_BASE_W: f64 = 248.0;
const WIDGET_BASE_H: f64 = 124.0;
const EDITOR_LOGICAL_W: f64 = 312.0;
const EDITOR_LOGICAL_H: f64 = 424.0;
const CHALLENGE_LOGICAL_W: f64 = 400.0;
const CHALLENGE_LOGICAL_H: f64 = 320.0;

struct SharedState(Mutex<AppState>);

fn window_hwnd_raw(win: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            return hwnd.0 as isize;
        }
    }
    0
}

fn clamp_to_monitor_work_area(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let area = monitor_work_area_for_point(x + w / 2, y + h / 2);
    let max_x = area.x + (area.w - w).max(0);
    let max_y = area.y + (area.h - h).max(0);
    (x.clamp(area.x, max_x), y.clamp(area.y, max_y))
}

fn compute_widget_size(snap: &UiSnapshot, scale_factor: f64) -> (i32, i32) {
    let (lw, lh) = if snap.challenge.active {
        (CHALLENGE_LOGICAL_W, CHALLENGE_LOGICAL_H)
    } else if snap.editor_open {
        (EDITOR_LOGICAL_W, EDITOR_LOGICAL_H)
    } else {
        (
            WIDGET_BASE_W * snap.widget_scale,
            WIDGET_BASE_H * snap.widget_scale,
        )
    };
    (
        (lw * scale_factor).round() as i32,
        (lh * scale_factor).round() as i32,
    )
}

fn apply_click_through(win: &WebviewWindow, snap: &UiSnapshot) {
    let ignore = snap.view == ViewMode::Work
        && snap.click_through
        && !snap.alt_held
        && !snap.editor_open
        && !snap.challenge.active;
    let _ = win.set_ignore_cursor_events(ignore);
}

fn hide_secondary_lock_windows(app: &AppHandle) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("lock-extra-") {
            let _ = win.hide();
        }
    }
}

fn close_secondary_lock_windows(app: &AppHandle) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("lock-extra-") {
            let _ = win.close();
        }
    }
}

fn show_secondary_lock_windows(app: &AppHandle) {
    let extras: Vec<_> = all_monitors()
        .into_iter()
        .filter(|m| !m.is_primary)
        .collect();

    // Hide any leftover extra windows if a monitor was unplugged.
    for (label, win) in app.webview_windows() {
        if let Some(rest) = label.strip_prefix("lock-extra-") {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx >= extras.len() {
                    let _ = win.hide();
                }
            }
        }
    }

    for (idx, m) in extras.iter().enumerate() {
        let label = format!("lock-extra-{idx}");
        let win = if let Some(existing) = app.get_webview_window(&label) {
            existing
        } else {
            match WebviewWindowBuilder::new(
                app,
                &label,
                WebviewUrl::App("index.html?secondary=1".into()),
            )
            .title("Focus Lock")
            .decorations(false)
            .transparent(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()
            {
                Ok(w) => w,
                Err(_) => continue,
            }
        };

        let _ = win.set_position(PhysicalPosition::new(m.x, m.y));
        let _ = win.set_size(PhysicalSize::new(m.w as u32, m.h as u32));
        let _ = win.show();
        set_topmost_bounds_raw(window_hwnd_raw(&win), m.x, m.y, m.w, m.h, false);
    }
}

fn sync_window_for_state(
    app: &AppHandle,
    win: &WebviewWindow,
    snap: &UiSnapshot,
    saved_pos: (Option<i32>, Option<i32>),
) {
    let scale_factor = win.scale_factor().unwrap_or(1.0);
    match snap.view {
        ViewMode::Setup => {
            set_blocking(false);
            set_taskbar(true);
            hide_secondary_lock_windows(app);
            let _ = win.set_ignore_cursor_events(false);
            let pw = (SETUP_LOGICAL_W * scale_factor).round() as i32;
            let ph = (SETUP_LOGICAL_H * scale_factor).round() as i32;
            let area = work_area();
            let x = area.x + (area.w - pw) / 2;
            let y = area.y + (area.h - ph) / 2;

            let _ = win.set_always_on_top(false);
            let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.show();
            let _ = win.set_focus();
        }
        ViewMode::Work => {
            set_blocking(false);
            set_taskbar(true);
            hide_secondary_lock_windows(app);
            let (pw, ph) = compute_widget_size(snap, scale_factor);
            let area = work_area();
            let margin = (20.0 * scale_factor).round() as i32;
            let (raw_x, raw_y) = match saved_pos {
                (Some(sx), Some(sy)) => (sx, sy),
                _ => (area.x + area.w - pw - margin, area.y + margin),
            };
            let (x, y) = clamp_to_monitor_work_area(raw_x, raw_y, pw, ph);

            let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            apply_click_through(win, snap);
        }
        ViewMode::Rest => {
            set_blocking(true);
            set_taskbar(false);
            let _ = win.set_ignore_cursor_events(false);

            let pm = primary_monitor();
            let _ = win.set_position(PhysicalPosition::new(pm.x, pm.y));
            let _ = win.set_size(PhysicalSize::new(pm.w as u32, pm.h as u32));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let raw = window_hwnd_raw(win);
            set_topmost_bounds_raw(raw, pm.x, pm.y, pm.w, pm.h, true);

            show_secondary_lock_windows(app);
            force_foreground_raw(raw);
        }
    }
}

fn sync_widget_size_only(
    win: &WebviewWindow,
    snap: &UiSnapshot,
    saved_pos: (Option<i32>, Option<i32>),
) {
    if snap.view != ViewMode::Work {
        return;
    }
    let scale_factor = win.scale_factor().unwrap_or(1.0);
    let (pw, ph) = compute_widget_size(snap, scale_factor);
    let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
    if let (Some(sx), Some(sy)) = saved_pos {
        let (x, y) = clamp_to_monitor_work_area(sx, sy, pw, ph);
        if (x, y) != (sx, sy) {
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }
    apply_click_through(win, snap);
}

fn quit_cleanly(app: &AppHandle, state: &Mutex<AppState>) {
    {
        let mut guard = state.lock().expect("state poisoned");
        guard.allow_close = true;
        guard.locked = false;
        guard.persist_settings();
    }
    set_blocking(false);
    set_taskbar(true);
    remove_hook();
    close_secondary_lock_windows(app);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.close();
    }
    app.exit(0);
}

#[tauri::command]
fn init_window(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (snap, pos) = {
        let guard = state.0.lock().expect("state poisoned");
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_state(&app, &win, &snap, pos);
    }
    snap
}

#[tauri::command]
fn get_snapshot(state: State<'_, SharedState>) -> UiSnapshot {
    state.0.lock().expect("state poisoned").snapshot()
}

#[tauri::command]
fn get_wallpaper() -> Option<String> {
    desktop_wallpaper_data_url()
}

#[tauri::command]
fn start_session(
    app: AppHandle,
    state: State<'_, SharedState>,
    work: String,
    break_min: String,
    cycles: String,
    mode: FocusMode,
    hard_challenge: HardChallengeKind,
) -> Result<UiSnapshot, String> {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.start_session(&work, &break_min, &cycles, mode, hard_challenge)?;
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_state(&app, &win, &snap, pos);
    }
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn stop_session(app: AppHandle, state: State<'_, SharedState>) -> Result<UiSnapshot, String> {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.stop_session()?;
        guard.persist_settings();
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_state(&app, &win, &snap, pos);
    }
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn toggle_pause(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let snap = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.toggle_pause();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn skip_phase(app: AppHandle, state: State<'_, SharedState>) -> Result<UiSnapshot, String> {
    let (finished, prev_view, snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        let prev = guard.view;
        let finished = guard.skip_current_phase()?;
        (finished, prev, guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if finished {
        quit_cleanly(&app, &state.0);
        return Ok(snap);
    }
    play_chime();
    if snap.view != prev_view {
        if let Some(win) = app.get_webview_window("main") {
            sync_window_for_state(&app, &win, &snap, pos);
        }
    }
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn adjust_remaining(
    app: AppHandle,
    state: State<'_, SharedState>,
    delta_secs: i64,
) -> Result<UiSnapshot, String> {
    let snap = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.adjust_remaining_secs(delta_secs)?;
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn update_live_config(
    app: AppHandle,
    state: State<'_, SharedState>,
    remaining_mins: Option<String>,
    work: String,
    break_min: String,
    cycles: String,
) -> Result<UiSnapshot, String> {
    let snap = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.update_live_config(remaining_mins.as_deref(), &work, &break_min, &cycles)?;
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn set_editor_open(app: AppHandle, state: State<'_, SharedState>, open: bool) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        if guard.view == ViewMode::Work {
            guard.editor_open = open;
        }
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_widget_size_only(&win, &snap, pos);
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn set_appearance(
    app: AppHandle,
    state: State<'_, SharedState>,
    scale: f64,
    opacity: f64,
    borderless: bool,
    click_through: bool,
    mode: Option<FocusMode>,
    hard_challenge: Option<HardChallengeKind>,
) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.set_appearance(
            scale,
            opacity,
            borderless,
            click_through,
            mode,
            hard_challenge,
        );
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_widget_size_only(&win, &snap, pos);
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn open_hard_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        let kind = guard.hard_challenge;
        guard.editor_open = false;
        guard.challenge.open(kind);
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_widget_size_only(&win, &snap, pos);
        if snap.view == ViewMode::Work {
            let _ = win.set_focus();
        }
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn close_hard_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.challenge.close();
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_widget_size_only(&win, &snap, pos);
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn submit_hard_challenge(
    app: AppHandle,
    state: State<'_, SharedState>,
    answer: String,
) -> UiSnapshot {
    let (solved, snap) = {
        let mut guard = state.0.lock().expect("state poisoned");
        let solved = guard.challenge.submit_answer(&answer).unwrap_or(false);
        (solved, guard.snapshot())
    };
    if solved {
        quit_cleanly(&app, &state.0);
        return snap;
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn start_hold_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let snap = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.challenge.start_hold();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn cancel_hold_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let snap = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.challenge.cancel_hold();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn typed_key(app: AppHandle, state: State<'_, SharedState>, key: String) {
    let cmd = {
        let mut guard = state.0.lock().expect("state poisoned");
        if guard.challenge.active {
            return;
        }
        guard.push_typed_str(&key)
    };
    match cmd {
        TypedCommand::Unlock => quit_cleanly(&app, &state.0),
        TypedCommand::OpenChallenge => {
            let _ = open_hard_challenge(app, state);
        }
        TypedCommand::Skip => {
            let _ = skip_phase(app, state);
        }
        TypedCommand::None => {}
    }
}

#[tauri::command]
fn quit_app(app: AppHandle, state: State<'_, SharedState>) {
    let is_hard_active = {
        let guard = state.0.lock().expect("state poisoned");
        guard.view != ViewMode::Setup && guard.mode == FocusMode::Hard
    };
    if is_hard_active {
        let (snap, pos) = {
            let mut guard = state.0.lock().expect("state poisoned");
            let kind = guard.hard_challenge;
            guard.editor_open = false;
            guard.challenge.open(kind);
            (guard.snapshot(), (guard.widget_x, guard.widget_y))
        };
        if let Some(win) = app.get_webview_window("main") {
            sync_widget_size_only(&win, &snap, pos);
        }
        let _ = app.emit("state-updated", &snap);
        return;
    }
    quit_cleanly(&app, &state.0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    SafetyGuard::install_panic_hook();
    let _guard = SafetyGuard;
    let _ = install_hook();

    let cli = CliArgs::parse();
    let start_now = cli.start;
    let mut initial = AppState::new(cli);
    if start_now {
        initial.start_from_current();
    }

    let app = tauri::Builder::default()
        .manage(SharedState(Mutex::new(initial)))
        .invoke_handler(tauri::generate_handler![
            init_window,
            get_snapshot,
            get_wallpaper,
            start_session,
            stop_session,
            toggle_pause,
            skip_phase,
            adjust_remaining,
            update_live_config,
            set_editor_open,
            set_appearance,
            open_hard_challenge,
            close_hard_challenge,
            submit_hard_challenge,
            start_hold_challenge,
            cancel_hold_challenge,
            typed_key,
            quit_app
        ])
        .on_window_event(|window, event| {
            let app_handle = window.app_handle();
            let state = app_handle.state::<SharedState>();
            let is_secondary = window.label().starts_with("lock-extra-");

            match event {
                WindowEvent::Moved(pos) => {
                    if !is_secondary {
                        if let Ok(mut guard) = state.0.lock() {
                            if guard.view == ViewMode::Work
                                && !guard.editor_open
                                && !guard.challenge.active
                            {
                                guard.widget_x = Some(pos.x);
                                guard.widget_y = Some(pos.y);
                            }
                        }
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    let allow = state.0.lock().map(|s| s.allow_close).unwrap_or(true);
                    if !allow {
                        api.prevent_close();
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } => {
                    if let Ok(guard) = state.0.lock() {
                        let snap = guard.snapshot();
                        let pos = (guard.widget_x, guard.widget_y);
                        drop(guard);
                        if snap.locked {
                            if !is_secondary {
                                if let Some(main_win) = app_handle.get_webview_window("main") {
                                    let pm = primary_monitor();
                                    set_topmost_bounds_raw(
                                        window_hwnd_raw(&main_win),
                                        pm.x,
                                        pm.y,
                                        pm.w,
                                        pm.h,
                                        true,
                                    );
                                }
                            } else if let Some(idx) = window
                                .label()
                                .strip_prefix("lock-extra-")
                                .and_then(|s| s.parse::<usize>().ok())
                            {
                                let extras: Vec<_> = all_monitors()
                                    .into_iter()
                                    .filter(|m| !m.is_primary)
                                    .collect();
                                if let Some(m) = extras.get(idx) {
                                    if let Some(w) = app_handle.get_webview_window(window.label()) {
                                        set_topmost_bounds_raw(
                                            window_hwnd_raw(&w),
                                            m.x,
                                            m.y,
                                            m.w,
                                            m.h,
                                            false,
                                        );
                                    }
                                }
                            }
                        } else if !is_secondary && snap.view == ViewMode::Work {
                            if let Some(w) = app_handle.get_webview_window("main") {
                                sync_widget_size_only(&w, &snap, pos);
                            }
                        }
                    }
                }
                WindowEvent::Focused(focused) => {
                    let lock_active = state
                        .0
                        .lock()
                        .map(|s| s.locked && !s.allow_close)
                        .unwrap_or(false);
                    if lock_active && ((is_secondary && *focused) || (!is_secondary && !*focused)) {
                        if let Some(main_win) = app_handle.get_webview_window("main") {
                            let _ = main_win.set_always_on_top(true);
                            force_foreground_raw(window_hwnd_raw(&main_win));
                        }
                    }
                }
                _ => {}
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut tick_count: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    tick_count += 1;

                    let shared = handle.state::<SharedState>();
                    let alt_now = is_alt_down();

                    enum Action {
                        None,
                        Emit(UiSnapshot),
                        UpdateCursorOnly(UiSnapshot),
                        Transition(UiSnapshot, (Option<i32>, Option<i32>)),
                        Quit,
                    }

                    let action = {
                        let Ok(mut guard) = shared.0.lock() else {
                            break;
                        };
                        if guard.allow_close {
                            break;
                        }

                        let alt_changed = guard.alt_held != alt_now;
                        guard.alt_held = alt_now;

                        if guard.is_pre_break_warning() && !guard.pre_break_chimed {
                            guard.pre_break_chimed = true;
                            play_chime();
                        }

                        if guard.challenge.is_hold_complete() {
                            Action::Quit
                        } else if guard.view == ViewMode::Setup {
                            Action::None
                        } else if guard.paused && !guard.challenge.active {
                            if alt_changed {
                                Action::UpdateCursorOnly(guard.snapshot())
                            } else {
                                Action::None
                            }
                        } else if !guard.paused && guard.remaining().is_zero() {
                            play_chime();
                            let prev = guard.view;
                            let finished = guard.next_phase();
                            if finished {
                                Action::Quit
                            } else if guard.view != prev {
                                Action::Transition(
                                    guard.snapshot(),
                                    (guard.widget_x, guard.widget_y),
                                )
                            } else {
                                Action::Emit(guard.snapshot())
                            }
                        } else if alt_changed
                            || guard.challenge.hold_started_at.is_some()
                            || tick_count % 2 == 0
                        {
                            Action::Emit(guard.snapshot())
                        } else {
                            Action::None
                        }
                    };

                    match action {
                        Action::None => {}
                        Action::UpdateCursorOnly(snap) => {
                            if let Some(win) = handle.get_webview_window("main") {
                                apply_click_through(&win, &snap);
                            }
                            let _ = handle.emit("state-updated", &snap);
                        }
                        Action::Emit(snap) => {
                            if let Some(win) = handle.get_webview_window("main") {
                                apply_click_through(&win, &snap);
                                if snap.locked && !win.is_focused().unwrap_or(true) {
                                    force_foreground_raw(window_hwnd_raw(&win));
                                }
                            }
                            let _ = handle.emit("state-updated", &snap);
                        }
                        Action::Transition(snap, pos) => {
                            if let Some(win) = handle.get_webview_window("main") {
                                sync_window_for_state(&handle, &win, &snap, pos);
                            }
                            let _ = handle.emit("state-updated", &snap);
                        }
                        Action::Quit => {
                            quit_cleanly(&handle, &shared.0);
                            break;
                        }
                    }
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Focus Lock");

    app.run(|_app_handle, event| {
        if let RunEvent::Exit = event {
            set_blocking(false);
            set_taskbar(true);
            remove_hook();
        }
    });
}
