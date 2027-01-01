param([string]$RootOverride = '')
$ErrorActionPreference = 'Stop'
$logDir = Join-Path $env:ProgramData 'Simple-Iscsi'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$logFile = Join-Path $logDir 'personal-disk-junctions.log'
function Write-Log([string]$message) {
    try { Add-Content -LiteralPath $logFile -Value ("{0} {1}" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $message) } catch {}
}
function Normalize-Path([string]$path) {
    return [IO.Path]::GetFullPath($path).TrimEnd('\')
}
function Remove-Link([string]$path) {
    & cmd.exe /c rmdir "$path" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "gagal menghapus link $path" }
}
function Ensure-Junction([string]$source, [string]$target) {
    $src = Normalize-Path $source
    $dst = Normalize-Path $target
    if (-not (Test-Path -LiteralPath $dst)) { New-Item -ItemType Directory -Force -Path $dst | Out-Null }
    if (Test-Path -LiteralPath $src) {
        $item = Get-Item -LiteralPath $src -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            $current = @($item.Target) | Select-Object -First 1
            if ($current -and ((Normalize-Path $current) -ieq $dst)) { return }
            Remove-Link $src
        } elseif ($item.PSIsContainer) {
            $robo = Start-Process -FilePath 'robocopy.exe' -ArgumentList @("`"$src`"", "`"$dst`"", '/E', '/MOVE', '/R:1', '/W:1', '/NFL', '/NDL', '/NJH', '/NJS', '/NP') -Wait -PassThru -WindowStyle Hidden
            if ($robo.ExitCode -ge 8) { throw "gagal migrasi isi $src ke $dst (robocopy $($robo.ExitCode))" }
            if (Test-Path -LiteralPath $src) { Remove-Item -LiteralPath $src -Recurse -Force -ErrorAction SilentlyContinue }
        } else {
            Write-Log "Lewati $src karena bukan folder/link"
            return
        }
    }
    $parent = Split-Path -Parent $src
    if ($parent -and -not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    New-Item -ItemType Junction -Path $src -Target $dst | Out-Null
    Write-Log "Junction dibuat: $src -> $dst"
}
function Resolve-SourcePaths([string]$template, [string[]]$profiles) {
    $userVars = '%LOCALAPPDATA%','%APPDATA%','%USERPROFILE%','%TEMP%','%TMP%'
    $hasUserVar = $false
    foreach ($v in $userVars) { if ($template -imatch [regex]::Escape($v)) { $hasUserVar = $true; break } }
    if (-not $hasUserVar) {
        return @([Environment]::ExpandEnvironmentVariables($template))
    }
    $result = @()
    foreach ($profile in $profiles) {
        $s = $template
        $s = $s -ireplace '%LOCALAPPDATA%', (Join-Path $profile 'AppData\Local')
        $s = $s -ireplace '%APPDATA%', (Join-Path $profile 'AppData\Roaming')
        $s = $s -ireplace '%USERPROFILE%', $profile
        $s = $s -ireplace '%TEMP%', (Join-Path $profile 'AppData\Local\Temp')
        $s = $s -ireplace '%TMP%', (Join-Path $profile 'AppData\Local\Temp')
        $result += [Environment]::ExpandEnvironmentVariables($s)
    }
    return $result
}
try {
    $root = ''
    if ($RootOverride) {
        $root = (Normalize-Path $RootOverride) + '\'
    } else {
        $volume = $null
        for ($i = 0; $i -lt 120; $i++) {
            $volume = Get-Volume -ErrorAction SilentlyContinue | Where-Object { $_.FileSystemLabel -eq 'PERSONAL' -and $_.DriveLetter } | Select-Object -First 1
            if ($volume) { break }
            Start-Sleep -Seconds 1
        }
        if (-not $volume) { Write-Log 'Volume PERSONAL tidak ditemukan; lewati.'; exit 0 }
        $root = "$($volume.DriveLetter):\"
    }
    $rulesPath = Join-Path $root '_shadercache_rules.json'
    if (-not (Test-Path -LiteralPath $rulesPath)) { Write-Log "File rule tidak ditemukan: $rulesPath"; exit 0 }
    $data = Get-Content -LiteralPath $rulesPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $profiles = @()
    $usersRoot = Join-Path $env:SystemDrive 'Users'
    if (Test-Path -LiteralPath $usersRoot) {
        $profiles = @(Get-ChildItem -LiteralPath $usersRoot -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -notin @('Public', 'All Users', 'Default', 'Default User') } |
            ForEach-Object { $_.FullName })
    }
    if ($profiles.Count -eq 0 -and $env:USERPROFILE) { $profiles = @($env:USERPROFILE) }
    foreach ($rule in @($data.rules)) {
        $sourceTemplate = [string]$rule.source_path
        $folder = ([string]$rule.folder).Trim().TrimStart('\').Replace('/', '\')
        if ([string]::IsNullOrWhiteSpace($sourceTemplate) -or [string]::IsNullOrWhiteSpace($folder)) { continue }
        if ($folder -match '(^|\\)\.\.($|\\)' -or [IO.Path]::IsPathRooted($folder)) { Write-Log "Rule folder tidak aman: $folder"; continue }
        $target = Join-Path $root $folder
        foreach ($source in @(Resolve-SourcePaths $sourceTemplate $profiles)) {
            if ([string]::IsNullOrWhiteSpace($source)) { continue }
            try { Ensure-Junction $source $target } catch { Write-Log "ERROR $source -> $target : $($_.Exception.Message)" }
        }
    }
    Write-Log 'Selesai memproses junction ShaderCache.'
} catch {
    Write-Log "ERROR: $($_.Exception.Message)"
}
