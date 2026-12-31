# Build release Simple-Iscsi dan salin UI agar tidak lupa.
# Pemakaian: powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    npm run build:css
    if ($LASTEXITCODE -ne 0) { throw "npm run build:css gagal" }

    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release gagal" }

    $src = Join-Path $root "assets\ui"
    $dst = Join-Path $root "target\release\ui"
    if (Test-Path $dst) { Remove-Item $dst -Recurse -Force }
    Copy-Item $src $dst -Recurse

    $pxeSrc = Join-Path $root "pxe"
    $pxeDst = Join-Path $root "target\release\pxe"
    if (Test-Path $pxeSrc) {
        if (Test-Path $pxeDst) { Remove-Item $pxeDst -Recurse -Force }
        Copy-Item $pxeSrc $pxeDst -Recurse
    }

    $scriptsSrc = Join-Path $root "scripts"
    $scriptsDst = Join-Path $root "target\release\scripts"
    if (Test-Path $scriptsSrc) {
        if (Test-Path $scriptsDst) { Remove-Item $scriptsDst -Recurse -Force }
        Copy-Item $scriptsSrc $scriptsDst -Recurse
    }

    $installerSrc = Join-Path $root "scripts\install-server.bat"
    $installerDst = Join-Path $root "target\release\install-server.bat"
    if (Test-Path $installerSrc) { Copy-Item $installerSrc $installerDst -Force }

    $helperDst = Join-Path $root "target\release\helper"
    if (Test-Path $helperDst) { Remove-Item $helperDst -Recurse -Force }
    New-Item -ItemType Directory -Path $helperDst -Force | Out-Null
    foreach ($f in @("helper.exe", "helper-svc.exe", "install_client.bat", "uninstall_client.bat", "BOOTEXECUTE_HELPER.reg")) {
        $hf = Join-Path $root "helper\$f"
        if (Test-Path $hf) { Copy-Item $hf (Join-Path $helperDst $f) -Force }
    }

    $staleConfig = Join-Path $root "target\release\config.toml"
    if (Test-Path $staleConfig) {
        Write-Warning "target\release\config.toml ada; jangan sertakan file itu saat distribusi (biarkan exe membuat default)."
    }
    Write-Host "Release siap: target\release\rust-iscsi-server.exe + ui/ + pxe/ + scripts/ + helper/ + install-server.bat"
    Write-Host "Jalankan install-server.bat dari folder target\release (atau salin satu folder ke server)."
} finally {
    Pop-Location
}
