# Focus Lock (Tauri v2 + Rust)

A Tauri v2 rebuild of **Focus Lock** with a Rust Win32 backend and a lightweight HTML/CSS/JS WebView2 frontend (zero `node_modules` required).

## Features (100% parity)

- **Welcome / Setup screen**: configure work, short break, long break, and cycles, or choose a preset (`25/5`, `30/5`, `45/10`, `50/10`). Saved to `%APPDATA%\FocusLock\settings.json`.
- **Work interval**: compact draggable topmost widget with countdown, RTL progress bar, cycle dots, `⏸` / `Space` pause, and `⚙` settings.
- **Break interval**: covers all monitors, hides primary & secondary taskbars, and blocks escape keys (`Win`, `Alt+Tab`, `Alt+Esc`, `Ctrl+Esc`, `Alt+F4`, `PrintScreen`) via `WH_KEYBOARD_LL`.
- **Typed shortcuts**: `skip` ends a break early; `unlock` quits cleanly (works on both English and Persian keyboard layouts).

## Build

```powershell
.\Build-Exe.bat
```

Or directly via Cargo:

```powershell
cd src-tauri
cargo test
cargo build --release
```

Persian documentation: [README.fa.md](README.fa.md) · MIT licensed.
