@echo off
pushd "%~dp0"
cargo build --release
if errorlevel 1 (
    popd
    exit /b 1
)
if not exist "dist" mkdir "dist"
copy /y "target\release\FocusLock.exe" "dist\FocusLock.exe" >nul
echo Built: %~dp0dist\FocusLock.exe
popd
