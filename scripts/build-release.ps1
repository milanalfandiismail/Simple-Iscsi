# Build release Simple-Iscsi dan siapkan paket publik di folder release-public/.
# Pemakaian: powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    npm run build:css
    if ($LASTEXITCODE -ne 0) { throw "npm run build:css gagal" }

    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release gagal" }

    $out = Join-Path $root "release-public"
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory -Path $out -Force | Out-Null

    Copy-Item (Join-Path $root "target\release\rust-iscsi-server.exe") (Join-Path $out "rust-iscsi-server.exe") -Force

    Copy-Item (Join-Path $root "assets\ui") (Join-Path $out "ui") -Recurse

    $pxeSrc = Join-Path $root "pxe"
    if (Test-Path $pxeSrc) { Copy-Item $pxeSrc (Join-Path $out "pxe") -Recurse }

    $scriptsSrc = Join-Path $root "scripts"
    if (Test-Path $scriptsSrc) { Copy-Item $scriptsSrc (Join-Path $out "scripts") -Recurse }

    $installerSrc = Join-Path $root "scripts\install-server.bat"
    if (Test-Path $installerSrc) { Copy-Item $installerSrc (Join-Path $out "install-server.bat") -Force }

    $helperDst = Join-Path $out "helper"
    New-Item -ItemType Directory -Path $helperDst -Force | Out-Null
    foreach ($f in @("helper.exe", "helper-svc.exe", "install_client.bat", "uninstall_client.bat", "BOOTEXECUTE_HELPER.reg")) {
        $hf = Join-Path $root "helper\$f"
        if (Test-Path $hf) { Copy-Item $hf (Join-Path $helperDst $f) -Force }
    }

    Write-Host "Release publik siap: release-public\"
    Write-Host "Isi: rust-iscsi-server.exe, install-server.bat, ui\, pxe\, scripts\, helper\"
    Write-Host "Copy seluruh folder release-public ke server lalu jalankan install-server.bat."
} finally {
    Pop-Location
}
