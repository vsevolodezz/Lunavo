@echo off
setlocal
cd /d "%~dp0"
if not exist "target\release\lunavo.exe" (
    powershell.exe -NoProfile -File ".\build_windows.ps1"
    if errorlevel 1 exit /b 1
)
start "" "target\release\lunavo.exe"
