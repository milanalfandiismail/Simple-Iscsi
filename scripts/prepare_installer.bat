@echo off
setlocal EnableDelayedExpansion
title Simple-Iscsi Prepare Installer
cd /d "%~dp0"

echo ===================================================
echo   Simple-Iscsi Prepare Installer
echo   Installer sementara: install-server.bat
echo   Nanti: ganti dengan Inno Setup installer
echo ===================================================
echo.

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-release.ps1"
if !ERRORLEVEL! neq 0 goto fail

echo.
echo [+] Paket release siap di ..\release-public
echo     Installer sementara: release-public\install-server.bat
echo     Nanti tahap ini diganti dengan build Inno Setup installer.
echo.
if /I not "%~1"=="--no-pause" pause
exit /b 0

:fail
echo.
echo [!] Gagal membangun release / installer.
if /I not "%~1"=="--no-pause" pause
exit /b 1
