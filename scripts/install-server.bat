@echo off
setlocal EnableDelayedExpansion
title Simple-Iscsi Server Installer
cd /d "%~dp0"

net session >nul 2>&1
if !ERRORLEVEL! neq 0 (
    echo [!] Meminta hak akses Administrator via UAC...
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    if !ERRORLEVEL! neq 0 (
        echo [!] Gagal meminta hak Administrator. Klik kanan install-server.bat lalu Run as administrator.
        pause
    )
    exit /b
)

echo ===================================================
echo   Simple-Iscsi Server Installer
echo ===================================================
echo.

if not exist "rust-iscsi-server.exe" (
    echo [!] ERROR: rust-iscsi-server.exe tidak ditemukan di folder ini.
    pause
    exit /b 1
)
if not exist "ui\index.html" (
    echo [!] ERROR: folder ui tidak ditemukan di folder ini.
    pause
    exit /b 1
)
if not exist "pxe\" (
    echo [!] PERINGATAN: folder pxe tidak ditemukan; DHCP/TFTP membutuhkan folder pxe.
)

echo [1/3] Membuka port firewall...
for %%P in (3260 3300 8080 8081 1000) do (
    netsh advfirewall firewall delete rule name="Simple-Iscsi TCP %%P" >nul 2>&1
    netsh advfirewall firewall add rule name="Simple-Iscsi TCP %%P" dir=in action=allow protocol=TCP localport=%%P >nul
)
for %%P in (67 69) do (
    netsh advfirewall firewall delete rule name="Simple-Iscsi UDP %%P" >nul 2>&1
    netsh advfirewall firewall add rule name="Simple-Iscsi UDP %%P" dir=in action=allow protocol=UDP localport=%%P >nul
)
echo       [+] Firewall TCP 3260/3300/8080/8081/1000 dan UDP 67/69 siap.

echo [2/3] Menyiapkan bootstrap PXE HTTP...
if exist "scripts\install-rename-pxe.ps1" (
    if exist "pxe\" (
        powershell -NoProfile -ExecutionPolicy Bypass -File "scripts\install-rename-pxe.ps1" -TftpDir "pxe" -Port 8081
        if !ERRORLEVEL! neq 0 echo       [!] Gagal menyiapkan bootstrap PXE - lanjut.
    )
) else (
    echo       [!] scripts\install-rename-pxe.ps1 tidak ada; dilewati.
)

echo [3/3] Menjalankan server...
tasklist /FI "IMAGENAME eq rust-iscsi-server.exe" 2>nul | find /I "rust-iscsi-server.exe" >nul
if !ERRORLEVEL! equ 0 (
    echo       [i] Server sudah berjalan; start dilewati. Restart manual bila update.
) else (
    start "" "rust-iscsi-server.exe"
    echo       [+] Server dijalankan. Buka http://localhost:8080
)

echo.
echo ===================================================
echo   [+] Instalasi selesai.
echo   Autostart: buat shortcut rust-iscsi-server.exe di folder Startup.
echo   config.toml dan clients.toml dibuat otomatis saat start pertama.
echo   Port: UI 8080 ^| PXE HTTP 8081 ^| iSCSI 3260/3300 ^| CCBoot 1000
echo ===================================================
echo.
pause
