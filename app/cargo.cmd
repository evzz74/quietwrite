@echo off
setlocal
set "CARGO_HOME=%~dp0.tools\cargo"
set "RUSTUP_HOME=%~dp0.tools\rust"
set "PATH=%CARGO_HOME%\bin;%~dp0.tools\binutils\mingw64\bin;%~dp0.tools\rust\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;%PATH%"
"%CARGO_HOME%\bin\cargo.exe" %*
exit /b %errorlevel%
