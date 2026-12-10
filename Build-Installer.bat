@echo off
REM Builds the NSIS installer for Focus Lock (requires the Tauri CLI).
REM For the portable standalone exe instead, run Build-Exe.bat.

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust / cargo was not found on PATH. Install Rust from https://rustup.rs/ and retry.
    exit /b 1
)

cargo tauri --version >nul 2>nul
if errorlevel 1 (
    echo The Tauri CLI was not found.
    echo Install it with: cargo install tauri-cli --version "^2"
    echo (For the portable exe without an installer, run Build-Exe.bat instead.)
    exit /b 1
)

pushd "%~dp0src-tauri"
cargo tauri build
if errorlevel 1 (
    popd
    exit /b 1
)
popd
echo Installer built in: %~dp0src-tauri\target\release\bundle\nsis\
