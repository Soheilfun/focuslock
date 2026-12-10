mod cli;
mod native;
mod settings;
mod siteblock;
mod state;

use std::sync::Mutex;
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use cli::CliArgs;
use native::{
    desktop_wallpaper_data_url, force_foreground_raw, install_hook, is_alt_down,
    is_foreground_our_process, play_chime, primary_screen, remove_hook, set_blocking,
    work_area, SafetyGuard,
};
use settings::{FocusMode, HardChallengeKind};
use siteblock::{parse_blocked_sites, remove_block};
use state::{AppState, TypedCommand, UiSnapshot, ViewMode};

const SETUP_LOGICAL_W: f64 = 468.0;
const SETUP_LOGICAL_H: f64 = 582.0;
const WIDGET_BASE_W: f64 = 236.0;
const WIDGET_BASE_H: f64 = 124.0;
const EDITOR_LOGICAL_W: f64 = 312.0;
const EDITOR_LOGICAL_H: f64 = 424.0;
const CHALLENGE_LOGICAL_W: f64 = 400.0;
const CHALLENGE_LOGICAL_H: f64 = 320.0;

struct SharedState(Mutex<AppState>);

/// Lock the shared state, recovering from a poisoned mutex instead of
/// panicking: a poisoned mutex means a previous holder panicked, but the
/// state itself is still usable, so the app must keep running.
fn lock_shared(mutex: &Mutex<AppState>) -> std::sync::MutexGuard<'_, AppState> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn window_hwnd_raw(win: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            return hwnd.0 as isize;
        }
    }
    0
}

fn clamp_to_work_area(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let area = work_area();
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
        // The blocked-sites note adds one line to the compact widget.
        let extra_h = if snap.sites_blocked { 16.0 } else { 0.0 };
        (
            WIDGET_BASE_W * snap.widget_scale,
            (WIDGET_BASE_H + extra_h) * snap.widget_scale,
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

/// Returns unique physical monitor rectangles `(x, y, w, h)` with the primary monitor first.
/// Duplicated/cloned monitors sharing the exact same rect are deduplicated into one entry.
fn distinct_monitors(win: &WebviewWindow) -> Vec<(i32, i32, u32, u32)> {
    let mut rects: Vec<(i32, i32, u32, u32)> = Vec::new();

    if let Ok(Some(pm)) = win.primary_monitor() {
        let p = pm.position();
        let s = pm.size();
        rects.push((p.x, p.y, s.width.max(1), s.height.max(1)));
    }

    if let Ok(list) = win.available_monitors() {
        for m in list {
            let p = m.position();
            let s = m.size();
            let rect = (p.x, p.y, s.width.max(1), s.height.max(1));
            if !rects.contains(&rect) {
                rects.push(rect);
            }
        }
    }

    if rects.is_empty() {
        let (pw, ph) = primary_screen();
        rects.push((0, 0, pw as u32, ph as u32));
    }
    rects
}

fn close_secondary_lock_windows(app: &AppHandle) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("lock-") {
            let _ = win.destroy();
        }
    }
}

fn sync_secondary_lock_windows(app: &AppHandle, monitors: &[(i32, i32, u32, u32)]) {
    // Destroy any extra lock windows if monitor count shrank.
    for (label, win) in app.webview_windows() {
        if let Some(idx_str) = label.strip_prefix("lock-") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if idx == 0 || idx >= monitors.len() {
                    let _ = win.destroy();
                }
            }
        }
    }

    for (idx, &(x, y, w, h)) in monitors.iter().enumerate().skip(1) {
        let label = format!("lock-{idx}");
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.set_size(PhysicalSize::new(w, h));
            let _ = existing.set_position(PhysicalPosition::new(x, y));
            let _ = existing.set_always_on_top(true);
            let _ = existing.show();
        } else if let Ok(created) =
            WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
                .title("Focus Lock")
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .visible(false)
                .build()
        {
            let _ = created.set_size(PhysicalSize::new(w, h));
            let _ = created.set_position(PhysicalPosition::new(x, y));
        }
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
            close_secondary_lock_windows(app);
            set_blocking(false);
            let _ = win.set_ignore_cursor_events(false);
            let pw = (SETUP_LOGICAL_W * scale_factor).round() as i32;
            // Hard Mode shows the challenge picker and the blocked-sites
            // section, so the setup window grows to fit them.
            let extra_h = if snap.mode == FocusMode::Hard { 88.0 } else { 0.0 };
            let ph = ((SETUP_LOGICAL_H + extra_h) * scale_factor).round() as i32;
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
            close_secondary_lock_windows(app);
            set_blocking(false);
            let (pw, ph) = compute_widget_size(snap, scale_factor);
            let area = work_area();
            let margin = (20.0 * scale_factor).round() as i32;
            let (raw_x, raw_y) = match saved_pos {
                (Some(sx), Some(sy)) => (sx, sy),
                _ => (area.x + area.w - pw - margin, area.y + margin),
            };
            let (x, y) = clamp_to_work_area(raw_x, raw_y, pw, ph);

            let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            apply_click_through(win, snap);
        }
        ViewMode::Rest => {
            set_blocking(true);
            let _ = win.set_ignore_cursor_events(false);

            let monitors = distinct_monitors(win);
            let (mx, my, mw, mh) = monitors[0];
            let _ = win.set_size(PhysicalSize::new(mw, mh));
            let _ = win.set_position(PhysicalPosition::new(mx, my));
            let _ = win.set_always_on_top(true);
            let _ = win.show();

            sync_secondary_lock_windows(app, &monitors);
            let raw = window_hwnd_raw(win);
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
        let (x, y) = clamp_to_work_area(sx, sy, pw, ph);
        if (x, y) != (sx, sy) {
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }
    apply_click_through(win, snap);
}

fn quit_cleanly(app: &AppHandle, state: &SharedState) {
    {
        let mut guard = lock_shared(&state.0);
        guard.allow_close = true;
        guard.locked = false;
        guard.persist_settings();
    }
    // A Hard session ending must also lift the website block.
    let _ = remove_block();
    set_blocking(false);
    remove_hook();
    close_secondary_lock_windows(app);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.close();
    }
    app.exit(0);
}

#[tauri::command]
fn init_window(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, SharedState>,
) -> UiSnapshot {
    let (snap, pos) = {
        let guard = lock_shared(&state.0);
        (guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if window.label() == "main" {
        sync_window_for_state(&app, &window, &snap, pos);
    } else if snap.view == ViewMode::Rest {
        if let Some(idx) = window
            .label()
            .strip_prefix("lock-")
            .and_then(|s| s.parse::<usize>().ok())
        {
            if let Some(main_win) = app.get_webview_window("main") {
                let monitors = distinct_monitors(&main_win);
                if let Some(&(x, y, w, h)) = monitors.get(idx) {
                    let _ = window.set_size(PhysicalSize::new(w, h));
                    let _ = window.set_position(PhysicalPosition::new(x, y));
                }
            }
        }
        let _ = window.set_always_on_top(true);
        let _ = window.show();
    }
    snap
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
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
        guard.toggle_pause();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn skip_phase(app: AppHandle, state: State<'_, SharedState>) -> Result<UiSnapshot, String> {
    let (finished, prev_view, snap, pos) = {
        let mut guard = lock_shared(&state.0);
        let prev = guard.view;
        let finished = guard.skip_current_phase()?;
        (finished, prev, guard.snapshot(), (guard.widget_x, guard.widget_y))
    };
    if finished {
        quit_cleanly(&app, &state);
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
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
        guard.update_live_config(remaining_mins.as_deref(), &work, &break_min, &cycles)?;
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn set_editor_open(app: AppHandle, state: State<'_, SharedState>, open: bool) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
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
fn set_blocked_sites(app: AppHandle, state: State<'_, SharedState>, sites: String) -> UiSnapshot {
    let snap = {
        let mut guard = lock_shared(&state.0);
        // Sites can only be edited before a session starts, like the mode.
        if guard.view == ViewMode::Setup {
            guard.blocked_sites = parse_blocked_sites(&sites);
            guard.persist_settings();
        }
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn open_hard_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (snap, pos) = {
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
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
        let mut guard = lock_shared(&state.0);
        let solved = guard.challenge.submit_answer(&answer).unwrap_or(false);
        (solved, guard.snapshot())
    };
    if solved {
        quit_cleanly(&app, &state);
        return snap;
    }
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn start_hold_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let snap = {
        let mut guard = lock_shared(&state.0);
        guard.challenge.start_hold();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn cancel_hold_challenge(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let snap = {
        let mut guard = lock_shared(&state.0);
        guard.challenge.cancel_hold();
        guard.snapshot()
    };
    let _ = app.emit("state-updated", &snap);
    snap
}

#[tauri::command]
fn typed_key(app: AppHandle, state: State<'_, SharedState>, key: String) {
    let cmd = {
        let mut guard = lock_shared(&state.0);
        if guard.challenge.active {
            return;
        }
        guard.push_typed_str(&key)
    };
    match cmd {
        TypedCommand::Unlock => quit_cleanly(&app, &state),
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
        let guard = lock_shared(&state.0);
        guard.view != ViewMode::Setup && guard.mode == FocusMode::Hard
    };
    if is_hard_active {
        let (snap, pos) = {
            let mut guard = lock_shared(&state.0);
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
    quit_cleanly(&app, &state);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    SafetyGuard::install_panic_hook();
    let _guard = SafetyGuard;
    let _ = install_hook();
    // A previous run may have died while a Hard session was active;
    // never leave its website block behind.
    let _ = remove_block();

    let cli = CliArgs::parse();
    let start_now = cli.start;
    let mut initial = AppState::new(cli);
    if start_now {
        initial.start_from_current();
        // Best effort: a `--start` Hard session applies the block too;
        // a failure here only surfaces in the snapshot's site_block_error.
        initial.refresh_site_block();
    }

    let app = tauri::Builder::default()
        .manage(SharedState(Mutex::new(initial)))
        .invoke_handler(tauri::generate_handler![
            init_window,
            get_wallpaper,
            start_session,
            stop_session,
            toggle_pause,
            skip_phase,
            adjust_remaining,
            update_live_config,
            set_editor_open,
            set_appearance,
            set_blocked_sites,
            open_hard_challenge,
            close_hard_challenge,
            submit_hard_challenge,
            start_hold_challenge,
            cancel_hold_challenge,
            typed_key,
            quit_app
        ])
        .on_window_event(|window, event| {
            let state = window.app_handle().state::<SharedState>();
            match event {
                WindowEvent::Moved(pos) => {
                    if window.label() == "main" {
                        {
                            let mut guard = lock_shared(&state.0);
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
                    let allow = {
                        let s = lock_shared(&state.0);
                        s.allow_close || (window.label() != "main" && !s.locked)
                    };
                    if !allow {
                        api.prevent_close();
                    }
                }
                WindowEvent::Focused(false) => {
                    let lock_active = {
                        let s = lock_shared(&state.0);
                        s.locked && !s.allow_close
                    };
                    if lock_active && !is_foreground_our_process() {
                        if let Some(win) = window.app_handle().get_webview_window("main") {
                            let _ = win.set_always_on_top(true);
                            force_foreground_raw(window_hwnd_raw(&win));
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
                        let mut guard = lock_shared(&shared.0);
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
                                Action::Transition(guard.snapshot(), (guard.widget_x, guard.widget_y))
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
                                if snap.locked && !is_foreground_our_process() {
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
                            quit_cleanly(&handle, &shared);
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
            let _ = remove_block();
            set_blocking(false);
            remove_hook();
        }
    });
}
