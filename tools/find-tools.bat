@echo off
REM Called by the double-click scripts: makes sure Rust (cargo) and Node.js can be found.
REM A window started by double-clicking gets Windows Explorer's copy of PATH, which can be older than the
REM installation of Rust or Node.js (until you sign out and in again). So when PATH lacks them, look in the places
REM their installers use.

where cargo >nul 2>nul
if not errorlevel 1 goto :node
if defined CARGO_HOME if exist "%CARGO_HOME%\bin\cargo.exe" set "PATH=%CARGO_HOME%\bin;%PATH%"
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

:node
where node >nul 2>nul
if not errorlevel 1 exit /b 0
if exist "%ProgramFiles%\nodejs\node.exe" set "PATH=%ProgramFiles%\nodejs;%PATH%"
exit /b 0
