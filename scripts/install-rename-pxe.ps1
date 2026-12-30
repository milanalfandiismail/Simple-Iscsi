param(
    [string]$TftpDir = "pxe",
    [int]$Port = 8081
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $TftpDir -PathType Container)) {
    throw "Folder TFTP tidak ditemukan: $TftpDir"
}
$root = (Resolve-Path -LiteralPath $TftpDir).Path.TrimEnd('\')
$enc = New-Object System.Text.UTF8Encoding($false)
$updated = @()
Get-ChildItem -LiteralPath $root -Recurse -Filter "autoexec.ipxe" -File | ForEach-Object {
    $dir = $_.Directory.FullName
    $rel = $dir.Substring($root.Length).TrimStart('\').Replace('\', '/')
    if ([string]::IsNullOrWhiteSpace($rel)) { $rel = "." }
    $fallback = Join-Path $dir "autoexec-fallback.ipxe"
    $current = [System.IO.File]::ReadAllText($_.FullName)
    if (-not (Test-Path -LiteralPath $fallback -PathType Leaf)) {
        if ($current -match "chain http://\$\{next-server\}:\d+/pxe\?mac=") {
            Write-Warning "Lewati $($_.FullName): sudah bootstrap tanpa fallback"
            return
        }
        [System.IO.File]::WriteAllText($fallback, $current, $enc)
        Write-Host "Backup: $fallback"
    }
    $fallbackRel = if ($rel -eq ".") { "autoexec-fallback.ipxe" } else { "$rel/autoexec-fallback.ipxe" }
    $content = "#!ipxe`nchain http://`${next-server}:$Port/pxe?mac=`${net0/mac} || chain tftp://`${next-server}/$fallbackRel`n"
    [System.IO.File]::WriteAllText($_.FullName, $content, $enc)
    $updated += $_.FullName
}
Write-Host "Selesai. File bootstrap diupdate: $($updated.Count)"
$updated | ForEach-Object { Write-Host "  $_" }
