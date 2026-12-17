@echo off
setlocal
set "CARGO_HOME=%~dp0.tools\cargo"
set "RUSTUP_HOME=%~dp0.tools\rust"
set "TOOLCHAIN=%RUSTUP_HOME%\toolchains\stable-x86_64-pc-windows-gnu"
set "PATH=%TOOLCHAIN%\bin;%~dp0.tools\binutils\mingw64\bin;%TOOLCHAIN%\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;%PATH%"
set "HOST_APP=D:\Program Files\Craft Anything\craft-anything.exe"
if not exist "%HOST_APP%" exit /b 2
if not exist "%TOOLCHAIN%\bin\cargo.exe" exit /b 3
if /i "%~1"=="--verify" (
  cd /d "D:\Program Files\Craft Anything" || exit /b 1
  where cargo || exit /b 1
  cargo build --manifest-path "%~dp0Cargo.toml" --locked --offline || exit /b 1
  cargo build --manifest-path "%~dp0Cargo.toml" --release --locked --offline || exit /b 1
  cargo test --manifest-path "%~dp0Cargo.toml" --release --locked --offline || exit /b 1
  exit /b 0
)
start "" /D "D:\Program Files\Craft Anything" "%HOST_APP%"
