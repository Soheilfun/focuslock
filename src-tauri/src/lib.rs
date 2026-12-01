mod cli;
mod native;
mod settings;
mod state;

use std::sync::Mutex;
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, WebviewWindow,
    WindowEvent,
};

use cli::CliArgs;
use native::{
    force_foreground_raw, install_hook, play_chime, remove_hook, set_blocking, set_taskbar,
    virtual_screen, work_area, SafetyGuard,
};
use state::{AppState, TypedCommand, UiSnapshot, ViewMode};

const SETUP_LOGICAL_W: f64 = 460.0;
const SETUP_LOGICAL_H: f64 = 580.0;
const WIDGET_LOGICAL_W: f64 = 272.0;
const WIDGET_LOGICAL_H: f64 = 196.0;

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

fn sync_window_for_view(win: &WebviewWindow, view: ViewMode) {
    let scale = win.scale_factor().unwrap_or(1.0);
    match view {
        ViewMode::Setup => {
            set_blocking(false);
            set_taskbar(true);
            let pw = (SETUP_LOGICAL_W * scale).round() as i32;
            let ph = (SETUP_LOGICAL_H * scale).round() as i32;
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
            let pw = (WIDGET_LOGICAL_W * scale).round() as i32;
            let ph = (WIDGET_LOGICAL_H * scale).round() as i32;
            let area = work_area();
            let margin = (20.0 * scale).round() as i32;
            let x = area.x + area.w - pw - margin;
            let y = area.y + margin;

            let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
        }
        ViewMode::Rest => {
            set_blocking(true);
            set_taskbar(false);
            let vs = virtual_screen();

            let _ = win.set_size(PhysicalSize::new(vs.w as u32, vs.h as u32));
            let _ = win.set_position(PhysicalPosition::new(vs.x, vs.y));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let raw = window_hwnd_raw(win);
            force_foreground_raw(raw);
        }
    }
}

fn quit_cleanly(app: &AppHandle, state: &Mutex<AppState>) {
    {
        let mut guard = state.lock().expect("state poisoned");
        guard.allow_close = true;
        guard.locked = false;
    }
    set_blocking(false);
    set_taskbar(true);
    remove_hook();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    }
    app.exit(0);
}

#[tauri::command]
fn init_window(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (view, snap) = {
        let guard = state.0.lock().expect("state poisoned");
        (guard.view, guard.snapshot())
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_view(&win, view);
    }
    snap
}

#[tauri::command]
fn start_session(
    app: AppHandle,
    state: State<'_, SharedState>,
    work: String,
    break_min: String,
    long_break: String,
    cycles: String,
) -> Result<UiSnapshot, String> {
    let (view, snap) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.start_session(&work, &break_min, &long_break, &cycles)?;
        (guard.view, guard.snapshot())
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_view(&win, view);
    }
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn enter_setup(app: AppHandle, state: State<'_, SharedState>) -> UiSnapshot {
    let (view, snap) = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.enter_setup();
        (guard.view, guard.snapshot())
    };
    if let Some(win) = app.get_webview_window("main") {
        sync_window_for_view(&win, view);
    }
    let _ = app.emit("state-updated", &snap);
    snap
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
fn typed_key(app: AppHandle, state: State<'_, SharedState>, key: String) {
    let cmd = {
        let mut guard = state.0.lock().expect("state poisoned");
        guard.push_typed_str(&key)
    };
    match cmd {
        TypedCommand::Unlock => quit_cleanly(&app, &state.0),
        TypedCommand::Skip => {
            play_chime();
            let (finished, view, snap) = {
                let mut guard = state.0.lock().expect("state poisoned");
                let finished = guard.next_phase();
                (finished, guard.view, guard.snapshot())
            };
            if finished {
                quit_cleanly(&app, &state.0);
                return;
            }
            if let Some(win) = app.get_webview_window("main") {
                sync_window_for_view(&win, view);
            }
            let _ = app.emit("state-updated", &snap);
        }
        TypedCommand::None => {}
    }
}

#[tauri::command]
fn quit_app(app: AppHandle, state: State<'_, SharedState>) {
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
            start_session,
            enter_setup,
            toggle_pause,
            typed_key,
            quit_app
        ])
        .on_window_event(|window, event| {
            let state = window.app_handle().state::<SharedState>();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let allow = state.0.lock().map(|s| s.allow_close).unwrap_or(true);
                    if !allow {
                        api.prevent_close();
                    }
                }
                WindowEvent::Focused(false) => {
                    let lock_active = state
                        .0
                        .lock()
                        .map(|s| s.locked && !s.allow_close)
                        .unwrap_or(false);
                    if lock_active {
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
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(250));

                let shared = handle.state::<SharedState>();
                enum Action {
                    None,
                    Emit(UiSnapshot),
                    Transition(ViewMode, UiSnapshot),
                    Quit,
                }

                let action = {
                    let Ok(mut guard) = shared.0.lock() else {
                        break;
                    };
                    if guard.allow_close {
                        break;
                    }
                    if guard.view == ViewMode::Setup || guard.paused {
                        Action::None
                    } else if guard.remaining().is_zero() {
                        play_chime();
                        let prev = guard.view;
                        let finished = guard.next_phase();
                        if finished {
                            Action::Quit
                        } else if guard.view != prev {
                            Action::Transition(guard.view, guard.snapshot())
                        } else {
                            Action::Emit(guard.snapshot())
                        }
                    } else {
                        Action::Emit(guard.snapshot())
                    }
                };

                match action {
                    Action::None => {}
                    Action::Emit(snap) => {
                        if snap.locked {
                            if let Some(win) = handle.get_webview_window("main") {
                                if !win.is_focused().unwrap_or(true) {
                                    force_foreground_raw(window_hwnd_raw(&win));
                                }
                            }
                        }
                        let _ = handle.emit("state-updated", &snap);
                    }
                    Action::Transition(view, snap) => {
                        if let Some(win) = handle.get_webview_window("main") {
                            sync_window_for_view(&win, view);
                        }
                        let _ = handle.emit("state-updated", &snap);
                    }
                    Action::Quit => {
                        quit_cleanly(&handle, &shared.0);
                        break;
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
