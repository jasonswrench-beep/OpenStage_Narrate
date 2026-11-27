@echo off
REM Drag audiobook files or a folder onto this file to check them against ACX's requirements.
REM Or double-click it and type the path. Nothing is changed or uploaded; the report is shown here and saved
REM beside this file in test-results\.

setlocal
cd /d "%~dp0"
call "%~dp0tools\find-tools.bat"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust was not found. Install it from https://rustup.rs, restart this window, then run this again.
  pause
  exit /b 1
)
echo Building the checker (the first time takes a minute)...
cargo build --release -p narrate-core -q
if errorlevel 1 ( pause & exit /b 1 )
set "C=%~dp0target\release\narrate-check.exe"
set "TARGETS=%*"
if "%~1"=="" set /p TARGETS="Folder or file to check (in quotes if it has spaces): "
if not exist "%~dp0test-results" mkdir "%~dp0test-results"
for /f %%t in ('powershell -NoProfile -Command "Get-Date -Format yyyy-MM-dd_HHmmss"') do set STAMP=%%t
echo.
"%C%" --out "%~dp0test-results\check-%STAMP%.json" %TARGETS%
echo.
echo The full report (JSON) is in test-results\check-%STAMP%.json
pause
