@echo off
REM Double-click to try the Phase 00 recording path on a real microphone (checklist 0.04).
REM It lists your inputs, records 10 seconds from the one you choose, shows what the device actually delivered,
REM and plays the take back. Takes are kept in test-results\mic\ (not in the repository).

setlocal
cd /d "%~dp0"
call "%~dp0tools\find-tools.bat"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust was not found. Install it from https://rustup.rs, restart this window, then run this again.
  pause
  exit /b 1
)
echo Building the prototype (the first time takes a minute)...
cargo build --release -p narrate-prototype -q
if errorlevel 1 ( pause & exit /b 1 )
set "P=%~dp0target\release\narrate-proto.exe"
if not exist "%~dp0test-results\mic" mkdir "%~dp0test-results\mic"

"%P%" devices
echo.
set /p DEV="Type part of the microphone's name (or press Enter for the Windows default): "
if "%DEV%"=="" set DEV=default
set /p CH="Which input channel? For an XLR interface, the input the mic is plugged into (Enter for 1): "
if "%CH%"=="" set CH=1
for /f %%t in ('powershell -NoProfile -Command "Get-Date -Format yyyy-MM-dd_HHmmss"') do set STAMP=%%t
set "OUT=%~dp0test-results\mic\take-%STAMP%.wav"

echo.
echo Recording 10 seconds. Read a few lines of anything at your normal narrating level, starting now...
"%P%" record --device "%DEV%" --channel %CH% --seconds 10 --out "%OUT%" > "%OUT%.json"
if errorlevel 1 ( type "%OUT%.json" & pause & exit /b 1 )
type "%OUT%.json"
echo.
echo Playing it back...
"%P%" play "%OUT%"
echo.
echo Saved: %OUT%
echo Please note in TESTING-TODO.md the device, the interface (USB or XLR), what "device_format" said, the levels,
echo and whether the playback sounded right.
pause
