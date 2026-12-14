@echo off
cd /d "%~dp0"
title Mikraze build

rem Rust may be installed but not on PATH yet in this window.
where cargo >nul 2>nul || set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul || goto :norust
where npm >nul 2>nul || goto :nonode

echo Installing build tools (first time only)...
call npm install || goto :err
echo Building Mikraze (first build takes a few minutes)...
call npm run build || goto :err
echo.
echo Done! Opening the folder with the installer...
start "" "target\release\bundle\nsis"
pause
exit /b 0

:norust
echo Rust is not installed yet.
echo 1. Download and run rustup-init.exe from the page that opens now.
echo 2. Let it install the Visual Studio C++ Build Tools if it asks.
echo 3. Restart your PC, then run this file again.
start "" "https://rustup.rs"
pause
exit /b 1

:nonode
echo Node.js is not installed yet. Install the LTS version from the page that opens, then run this again.
start "" "https://nodejs.org"
pause
exit /b 1

:err
echo.
echo Build failed. Send a screenshot of the error above to Claude.
pause
exit /b 1
