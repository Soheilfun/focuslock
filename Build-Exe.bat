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
echo Built: %~dp0dist\FocusLock.exe
