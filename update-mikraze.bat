@echo off
setlocal
rem ==== Mikraze updater ====
rem Use it in one of three ways:
rem   - Extract the new version over this folder (replace files), then double-click this file.
rem   - Leave the new zip or extracted "Mikraze source" folder in Downloads, then double-click this file.
rem   - Drag the new zip or extracted folder onto this file.
rem It runs from a temporary copy so the update can replace this file.
if /i not "%~1"=="--run" (
  copy /y "%~f0" "%TEMP%\mikraze-update.bat" >nul
  call "%TEMP%\mikraze-update.bat" --run "%~dp0" "%~1"
  exit /b
)
set "APPDIR=%~2"
set "PICK=%~3"
cd /d "%APPDIR%"
title Mikraze updater
where cargo >nul 2>nul || set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul || (echo Rust is not installed. Run build-windows.bat first. & pause & exit /b 1)

echo [1/4] Finding the new version...
if not defined PICK for /f "usebackq delims=" %%Z in (`powershell -NoProfile -Command "Get-ChildItem -Path (Join-Path $env:USERPROFILE 'Downloads') -Filter 'Mikraze source*' | Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName"`) do set "PICK=%%Z"

set "SRC="
if defined PICK (
  if /i "%PICK:~-4%"==".zip" (
    echo       Unzipping "%PICK%"
    powershell -NoProfile -Command "$t = Join-Path $env:TEMP 'mikraze-src'; if (Test-Path $t) { Remove-Item $t -Recurse -Force }; Expand-Archive -LiteralPath $env:PICK -DestinationPath $t -Force"
    if errorlevel 1 goto :err
    set "SRC=%TEMP%\mikraze-src"
  ) else (
    set "SRC=%PICK%"
  )
)
if defined SRC if exist "%SRC%\mikraze\package.json" set "SRC=%SRC%\mikraze"

echo [2/4] Updating the source files...
if not defined SRC (
  echo       No new download found: rebuilding the files already in this folder.
) else if not exist "%SRC%\package.json" (
  echo       "%SRC%" doesn't look like Mikraze: rebuilding the files already in this folder.
) else if /i "%SRC%\"=="%APPDIR%" (
  echo       New files are already in this folder.
) else (
  echo       From "%SRC%"
  robocopy "%SRC%" "%APPDIR%." /E /XD target node_modules /NFL /NDL /NJH /NJS /NP >nul
  if errorlevel 8 goto :err
)

echo [3/4] Building (about a minute, longer the first time)...
taskkill /IM Mikraze.exe /F >nul 2>nul
taskkill /IM mikraze.exe /F >nul 2>nul
call npm install --no-audit --no-fund >nul || goto :err
call npm run build || goto :err

echo [4/4] Installing the update...
set "SETUP="
for /f "delims=" %%I in ('dir /b /o-d "target\release\bundle\nsis\*-setup.exe" 2^>nul') do if not defined SETUP set "SETUP=%%I"
if not defined SETUP goto :err
"target\release\bundle\nsis\%SETUP%" /S
echo.
echo Mikraze is updated! Your profiles, worlds and settings were not touched.
if exist "%LOCALAPPDATA%\Mikraze\Mikraze.exe" (start "" "%LOCALAPPDATA%\Mikraze\Mikraze.exe") else if exist "%LOCALAPPDATA%\Mikraze\mikraze.exe" start "" "%LOCALAPPDATA%\Mikraze\mikraze.exe"
timeout /t 4 >nul
exit /b 0

:err
echo.
echo Update failed. Send a screenshot of this window to Claude.
pause
exit /b 1
