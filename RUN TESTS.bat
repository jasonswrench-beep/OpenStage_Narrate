@echo off
REM Double-click to run OpenStage Narrate's automated tests. A copy of the output is kept in test-results\.

setlocal
cd /d "%~dp0"
call "%~dp0tools\find-tools.bat"
if not exist "%~dp0test-results" mkdir "%~dp0test-results"
for /f %%t in ('powershell -NoProfile -Command "Get-Date -Format yyyy-MM-dd_HHmmss"') do set STAMP=%%t
set "LOG=%~dp0test-results\%STAMP%.txt"
echo Writing a copy of everything below to test-results\%STAMP%.txt
echo.

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust was not found. Install it from https://rustup.rs, restart this window, then run this again.
  pause
  exit /b 1
)
where node >nul 2>nul
if errorlevel 1 (
  echo Node.js was not found. Install the LTS version from https://nodejs.org, then run this again.
  pause
  exit /b 1
)
if not exist "%~dp0app\node_modules" ( pushd app & call npm ci & popd )
if not exist "%~dp0target\lame\libmp3lame.dll" (
  echo Building the MP3 encoder for the encoding tests ^(tools\build-lame-dll.ps1^)...
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\build-lame-dll.ps1" >> "%LOG%" 2>&1
)

echo === The engine and the prototypes (cargo test) ===
cargo test --release --workspace > "%LOG%" 2>&1
set ENGINE=%errorlevel%
type "%LOG%" | findstr /R /C:"^test result" /C:"FAILED" /C:"panicked" /C:"killed after"

echo.
echo === The window (TypeScript tests and type check) ===
pushd app
call node build.mjs >> "%LOG%" 2>&1
call npm test >> "%LOG%" 2>&1
set APP=%errorlevel%
call npx tsc --noEmit >> "%LOG%" 2>&1
set TSC=%errorlevel%
popd

echo.
echo === The window's Rust side (cargo test) ===
pushd app\src-tauri
cargo test --release >> "%LOG%" 2>&1
set SHELL=%errorlevel%
popd

echo.
echo Engine and prototypes: %ENGINE%   Window tests: %APP%   Type check: %TSC%   Window Rust: %SHELL%   (0 = passed)
if "%ENGINE%%APP%%TSC%%SHELL%"=="0000" (echo All tests passed.) else (echo Some tests failed. The full output is in test-results\%STAMP%.txt)
pause
