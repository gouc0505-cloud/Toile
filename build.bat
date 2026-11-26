@echo off
rem Toile - build a standalone Toile.exe (no Rust needed to run it afterwards).
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed. Opening https://rustup.rs - install it, then double-click build.bat again.
  start https://rustup.rs
  pause
  exit /b 1
)
echo Building Toile.exe... (the first build can take a few minutes)
cargo build --release -p toile-app
if errorlevel 1 (
  echo.
  echo The build failed. Scroll up to see what happened.
  pause
  exit /b 1
)
if not exist dist mkdir dist
copy /y "target\release\toile.exe" "dist\Toile.exe" >nul
echo.
echo Done: dist\Toile.exe - double-click it to run Toile, or copy it anywhere.
explorer dist
pause
