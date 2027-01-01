@echo off
rem Builds TinyMem.exe and puts it next to START-HERE.txt, or wherever you say: build.cmd other\place.exe
rem Needs only Rust with rust-src: a portable one in a folder called rust next to this app's folder, or else an installed one.
rem The target is the one for Microsoft's tools, but Rust's own linker does the job. So no Visual Studio.
setlocal
set "app=TinyMem"
set "target=x86_64-pc-windows-msvc"
set "out=%~f1"
if "%~1"=="" set "out=%~dp0..\%app%.exe"
cd /d "%~dp0"

set "rust=%~dp0..\..\rust"
if exist "%rust%\bin\cargo.exe" set "PATH=%rust%\bin;%PATH%"
if exist "%rust%\bin\cargo.exe" set "CARGO_HOME=%rust%\home"
set RUSTC_BOOTSTRAP=1
set CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld
rem One section for everything that only gets read, and hardly any inlining: both make the exe smaller.
set RUSTFLAGS=-C link-arg=/entry:start -C link-arg=/subsystem:windows,6.0 -C link-arg=/nodefaultlib -C link-arg=/debug:none -C link-arg=/timestamp:0 -C link-arg=/merge:.pdata=.rdata -C link-arg=/merge:.rdata=.text -C llvm-args=-inline-threshold=0
set "CARGO_TARGET_DIR=%~dp0target"

cargo build --release --locked --target %target%
if errorlevel 1 goto failed
copy /y "target\%target%\release\%app%.exe" "%out%" >nul
if errorlevel 1 goto inuse
rmdir /s /q target
echo Done: %out%
if "%~1"=="" pause
exit /b 0

:inuse
echo Couldn't replace %out%
echo If %app% is still running, right-click him by the clock, pick Exit, and run this again.
:failed
if "%~1"=="" pause
exit /b 1