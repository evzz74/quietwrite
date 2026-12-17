@echo off
setlocal
cd /d "%~dp0" || exit /b 1
set "PATH=%~dp0;%PATH%"
cargo build || exit /b 1
cargo build --release --locked || exit /b 1
cargo test --release --locked || exit /b 1
copy /y "target\release\quietwrite.exe" "QuietWrite.exe" >nul || exit /b 1
echo QuietWrite.exe is ready.
