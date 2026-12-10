<div align="center">

<img src="src-tauri/icons/icon.png" alt="Focus Lock icon" width="84" />

# Focus Lock

**A lightweight Windows focus timer that flips the usual screen locker on its head: work completely free, then actually step away when your screen locks for a break.**

[![Built with Rust](https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white)](#installation)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](#architecture)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?logo=windows&logoColor=white)](#installation)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

[فارسی (Persian README)](README.fa.md) · [How it works](#how-a-session-works) · [Features](#features) · [Hard Mode](#normal-vs-hard-mode) · [Website blocking](#website-blocking-hard-mode-only) · [Install](#installation) · [Usage](#usage) · [FAQ](#faq)

</div>

---

## What is Focus Lock?

Most productivity apps block distractions while you are trying to work — and then leave you glued to your chair for hours. **Focus Lock** does the opposite:

- **During work:** your PC stays 100% free. The only thing on screen is a tiny floating timer you can move, resize, fade, or click straight through.
- **During breaks:** every monitor locks behind a calm overlay over your own desktop wallpaper, the taskbar is covered, and escape shortcuts are intercepted — so you actually stand up and rest instead of "just checking one thing".

No account, no internet connection, no telemetry. Your settings live in a single local file.

---

## How a session works

1. **Set up** — pick work minutes, break minutes, number of cycles, and Normal or Hard mode (plus, in Hard Mode, sites to block).
2. **Work** — a small floating widget counts down. Your computer is fully usable; pause, edit the remaining time, or adjust upcoming cycles live from the widget.
3. **30-second warning** — a chime sounds and the widget turns amber (and blinks in borderless mode) so the break never catches you off guard.
4. **Break** — all monitors lock with a rest timer. In Normal Mode you can pause or skip the break; in Hard Mode you cannot.
5. **Repeat** — work and break alternate for the configured number of cycles. The session ends after the final work cycle; there is no trailing break after the last work interval.

---

## Features

### Floating work widget

- Compact `236×124` card with a status dot, cycle counter, crisp clock, and slim progress bar.
- **Resize** by dragging the bottom-left grip (`75%–180%`) or with the size slider.
- **Opacity** (`0%–100%`) fades only the background and border — the clock stays 100% sharp.
- **Borderless mode** leaves just the floating clock and progress bar.
- **Click-through** lets mouse clicks pass to the apps underneath; hold **`Alt`** anytime to grab or move the widget.

### Real breaks

- **Multi-monitor lock** — every extended monitor gets its own centered rest timer (duplicated displays are deduplicated automatically).
- **Your own wallpaper** — the break screen shows your current Windows wallpaper softly blurred behind the rest card.
- **Escape shortcuts blocked** — a native low-level keyboard hook (`WH_KEYBOARD_LL`) intercepts `Win`, `Alt+Tab`, `Alt+Esc`, `Ctrl+Esc`, `Alt+F4`, `PrintScreen`, `Alt+Space`, and the Menu/Apps key during a break.

### Live editing, no resets

- Adjust the remaining time (`−5m / −1m / +1m / +5m` or exact minutes) and upcoming cycle settings mid-session without restarting the current cycle.
- Typing `skip` or `unlock` works the same whether your Windows keyboard layout is English or Persian.

---

## Normal vs Hard Mode

| | Normal Mode | Hard Mode |
| --- | --- | --- |
| Live-edit remaining time | ✅ | ❌ (locked once started) |
| Pause work / break timers | ✅ | ❌ (no break pause) |
| Skip a phase / stop the session | ✅ | ❌ |
| Quit freely | ✅ (type `unlock`) | ❌ (opens the exit challenge) |
| Website blocking | ❌ | ✅ |

### Hard exit challenges

Closing the app (or typing `unlock`) during a Hard session opens your chosen challenge — you must pass it to quit:

1. **40-character random code** — paste disabled; any typo generates a brand-new code.
2. **4 sequential math problems** — one mistake resets you back to step 1.
3. **20-second continuous hold** — hold the emergency button without releasing for 20 full seconds.

---

## Website blocking (Hard Mode only)

In the setup screen you can list up to **10 sites** (for example `instagram.com, youtube.com`) to block during a Hard session. When the session starts, Focus Lock maps each site — plus its `www.` variant — to `127.0.0.1` in the Windows hosts file, so the site cannot be opened in any browser. The block is removed when the session ends, when the app quits, or on the next startup: a site is never left blocked.

- Blocking `youtube.com` also blocks `youtu.be` short links and `youtube-nocookie.com` embeds.
- Writing the hosts file needs administrator rights: run the app with **Run as administrator**. If the block cannot be applied, a Hard session with sites configured refuses to start instead of silently not blocking anything.
- If a browser has **Secure DNS** turned on, it bypasses the hosts file entirely — turn it off in that browser (`chrome://settings/security` → *Use secure DNS*) or the block will not apply there. (Secure DNS is a per-profile setting in Chrome, so check the profile you actually use.)
- A video that is **already playing** when the session starts is not stopped: its stream comes from `*.googlevideo.com` subdomains, which a hosts file cannot wildcard. Close the tab; the video cannot be reopened during the session.
- If the app is killed from Task Manager mid-session, the block stays until the next app startup removes it.

---

## Installation

**Requirements:** Windows 10/11 with the WebView2 Runtime (preinstalled on most systems). To build from source you also need [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`).

```powershell
git clone https://github.com/soohhheil/focuslock.git
cd focuslock

# Portable standalone executable -> dist\FocusLock.exe
.\Build-Exe.bat

# NSIS installer instead (requires the Tauri CLI: cargo install tauri-cli --version "^2")
.\Build-Installer.bat
```

> **Tip:** if Windows SmartScreen warns about the unsigned installer, that is expected for an unsigned build — choose *More info → Run anyway*. The app makes no network connections.

### Run the tests

```powershell
cd src-tauri
cargo test
```

---

## Usage

### Setup screen

Enter work minutes (`1–240`), break minutes (`1–120`), cycles (`1–24`), pick Normal or Hard mode and your Hard exit challenge, optionally list sites to block in Hard Mode, and press **Start** (or `Enter`).

### Keyboard shortcuts

| Context | Input | Action |
| --- | --- | --- |
| Setup | `Enter` | Start session |
| Work widget | `Space` / ⏸ | Pause or resume the work timer |
| Work widget | Hold `Alt` | Temporarily suspend click-through to drag or click |
| Break screen (Normal) | `Space` / `skip` | Pause break / end break early |
| Work or break | `unlock` | Quit immediately (Normal) or open exit challenge (Hard) |

### Command-line flags

GNU-style (`--work`) and PowerShell-style (`-Work`) flags are both supported, including `--flag=value` form:

```powershell
.\dist\FocusLock.exe --work 45 --break 10 --cycles 3 --start
```

| Flag | Meaning | Default |
| --- | --- | --- |
| `--work` / `-Work` | Work interval in minutes (`1–240`) | Saved value, or `30` |
| `--break` / `-Break` | Break interval in minutes (`1–120`) | Saved value, or `5` |
| `--cycles` / `-Cycles` | Number of focus cycles (`1–24`) | Saved value, or `4` |
| `--start` / `-Start` | Skip the setup screen and start immediately | Off |
| `--unlock` / `-Unlock` | Keyword to quit (or open the challenge in Hard Mode); `""` disables typing-to-quit | `unlock` |
| `--skip-word` / `-SkipWord` | Keyword to skip a break; `""` disables skipping | `skip` |

Settings are persisted to `%APPDATA%\FocusLock\settings.json` (plain UTF-8; reading is BOM-tolerant for settings files written by the original PowerShell version).

---

## Architecture

- **Backend (`src-tauri/src/`)** — Rust + **Tauri v2** + the `windows` crate (`WH_KEYBOARD_LL` keyboard hook, `SPI_GETDESKWALLPAPER`, monitor enumeration, hosts-file website blocking).
- **Frontend (`ui/`)** — zero-bundler vanilla HTML/CSS/JS running inside Windows WebView2 (no `node_modules` required).
- **Privacy** — no network code, no telemetry, no update checker, no accounts. Everything runs locally.

```
focuslock/
├── Build-Exe.bat          # portable exe -> dist\FocusLock.exe
├── Build-Installer.bat    # NSIS installer (needs Tauri CLI)
├── src-tauri/             # Rust backend (Tauri v2)
│   ├── src/
│   │   ├── lib.rs         # app setup, timer loop, commands
│   │   ├── state.rs       # session state machine
│   │   ├── settings.rs    # persisted settings + validation
│   │   ├── native.rs      # keyboard hook, wallpaper, safety guard
│   │   ├── siteblock.rs   # hosts-file website blocking
│   │   └── cli.rs         # command-line flags
│   └── tauri.conf.json
└── ui/                    # vanilla HTML/CSS/JS frontend
    ├── index.html
    ├── styles.css
    └── app.js
```

See [CHANGELOG.md](CHANGELOG.md) for version history.

---

## FAQ

**Why does the screen lock during breaks instead of just showing a reminder?**
Because reminders are easy to dismiss. A locked screen makes resting the path of least resistance — that is the whole point of the app.

**Can I get out of a Hard Mode break with `Ctrl+Alt+Del`?**
Windows reserves `Ctrl+Alt+Del` for the secure attention sequence; no ordinary user-mode application can intercept it. Focus Lock makes distraction costly, not impossible — the exit challenge is the intended way out.

**I blocked YouTube but a video keeps playing. Is the block broken?**
No. The page (`youtube.com`) is blocked, but an already-playing video streams from `*.googlevideo.com` subdomains, which a hosts file cannot wildcard. Close the tab — it cannot be reopened during the session. New videos, short links, and embeds are blocked.

**The block works in one Chrome profile but not another. Why?**
Secure DNS is a per-profile setting. If it is on in that profile, Chrome resolves DNS over HTTPS and bypasses the hosts file. Turn off *Use secure DNS* in `chrome://settings/security` and clear the host cache at `chrome://net-internals/#dns`. A VPN/proxy extension on that profile can also bypass the block.

**My build folder is huge. Is that normal?**
Yes — `src-tauri\target\` holds incremental build artifacts and can reach 1+ GB. Run `cargo clean` in `src-tauri` to remove it (the next build will be slower), or use [`cargo-sweep`](https://github.com/holmgr/cargo-sweep) (`cargo sweep --time 30`) to delete only stale artifacts.

**Does Focus Lock send any data anywhere?**
No. There is no network code at all — no telemetry, no update check, nothing leaves your machine.

---

## Contributing

Issues and pull requests are welcome. Please run `cargo test` from `src-tauri` before submitting, and keep the no-network, no-telemetry approach intact.

MIT Licensed · [Persian documentation](README.fa.md) · [Changelog](CHANGELOG.md)
