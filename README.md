# Focus Lock (Rust)

A lightweight native Windows rewrite of **Focus Lock** in Rust using Win32, Direct2D, and DirectWrite (`windows` crate).

- **Work interval** — the computer stays completely usable. Only a small draggable card with the countdown, progress bar, and cycle dots floats on top.
- **Break interval** — every monitor is covered, primary and secondary taskbars are hidden, and escape keys (`Win`, `Alt+Tab`, `Alt+Esc`, `Ctrl+Esc`, `Alt+F4`, `PrintScreen`) are blocked via a low-level keyboard hook (`WH_KEYBOARD_LL`).
- **Welcome screen** — set work minutes, short break, long break, and number of cycles, or pick a preset (`25/5`, `30/5`, `45/10`, `50/10`). Settings are saved to `%APPDATA%\FocusLock\settings.json` (UTF-8 BOM compatible with the PowerShell version).
- **Pause** — click `⏸` on the widget or press `Space` during a work interval to pause/resume.
- **Long break** — replaces the short break after every 4 cycles. Exits automatically when all cycles finish.
- **Typed shortcuts** — type `skip` on the lock screen to end a break early, or `unlock` to quit (works regardless of English/Persian keyboard layout).

## Build

```powershell
cargo build --release
```

Or run `Build-Exe.bat` to produce `dist\FocusLock.exe`.

## Command line

Both PowerShell-style (`-Work`) and GNU-style (`--work`) flags are supported:

```powershell
.\target\release\FocusLock.exe --work 45 --break 10 --long-break 25 --cycles 3 --start
```

| Flag | Meaning | Default |
| --- | --- | --- |
| `--work` / `-Work` | work minutes | saved setting or 30 |
| `--break` / `-Break` | short break minutes | saved setting or 5 |
| `--long-break` / `-LongBreak` | long break minutes | saved setting or 20 |
| `--cycles` / `-Cycles` | number of work cycles | saved setting or 4 |
| `--start` / `-Start` | skip the welcome screen | off |
| `--unlock` / `-Unlock` | word that quits the app | `unlock` |
| `--skip-word` / `-SkipWord` | word that skips a break (`""` disables it) | `skip` |

Persian documentation: [README.fa.md](README.fa.md) · MIT licensed.
