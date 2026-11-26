@echo off
rem Toile - double-click to build (first time takes a few minutes) and run.
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed. Opening https://rustup.rs - install it, then double-click run.bat again.
  start https://rustup.rs
  pause
  exit /b 1
)
echo Starting Toile... (the first build can take a few minutes)
cargo run --release -p toile-app
if errorlevel 1 (
  echo.
  echo Toile stopped with an error. Scroll up to see what happened.
  pause
)
