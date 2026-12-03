@echo off
pushd "%~dp0src-tauri"
cargo build --release
if errorlevel 1 (
    popd
    exit /b 1
)
popd
if not exist "%~dp0dist" mkdir "%~dp0dist"
copy /y "%~dp0src-tauri\target\release\FocusLock.exe" "%~dp0dist\FocusLock.exe" >nul
if errorlevel 1 (
    echo Failed to update dist\FocusLock.exe ^(close running FocusLock.exe and retry^).
    exit /b 1
)
echo Built: %~dp0dist\FocusLock.exe
