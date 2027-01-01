param(
    [string]$TaskName = 'Simple-Iscsi Personal Disk Junctions',
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:ProgramData 'Simple-Iscsi'
$dst = Join-Path $dir 'personal-disk-junctions.ps1'
if ($Uninstall) {
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $dst -Force -ErrorAction SilentlyContinue
    Write-Host "Dihapus: $TaskName"
    exit 0
}
$src = Join-Path $PSScriptRoot 'personal-disk-junctions.ps1'
if (-not (Test-Path -LiteralPath $src)) { throw "Script runtime tidak ditemukan: $src" }
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item -LiteralPath $src -Destination $dst -Force
$arg = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$dst`""
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $arg
$triggers = @(
    (New-ScheduledTaskTrigger -AtStartup),
    (New-ScheduledTaskTrigger -AtLogOn)
)
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $triggers -Principal $principal -Settings $settings -Force | Out-Null
Write-Host "Task terpasang: $TaskName"
Start-ScheduledTask -TaskName $TaskName
Write-Host "Junction sedang diproses di background (log: $dir\personal-disk-junctions.log)."
