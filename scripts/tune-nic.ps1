param(
    [string]$AdapterName = ""
)

$ErrorActionPreference = "SilentlyContinue"

if (-not $AdapterName) {
    $ip = Get-NetIPAddress -AddressFamily IPv4 |
        Where-Object { $_.IPAddress -like "10.10.10.*" } |
        Select-Object -First 1
    if ($ip) {
        $AdapterName = (Get-NetAdapter -InterfaceIndex $ip.InterfaceIndex).Name
    } else {
        $AdapterName = (Get-NetAdapter | Where-Object { $_.Status -eq "Up" -and $_.InterfaceDescription -notlike "*VMware*" -and $_.InterfaceDescription -notlike "*Virtual*" } | Select-Object -First 1).Name
    }
}

$adapter = Get-NetAdapter -Name $AdapterName
if (-not $adapter) {
    Write-Host "Adapter tidak ditemukan"
    exit 1
}

Write-Host "Tuning adapter: $($adapter.Name) - $($adapter.InterfaceDescription)"

$settings = @{
    "Energy-Efficient Ethernet" = "Disabled"
    "Advanced EEE" = "Disabled"
    "Green Ethernet" = "Disabled"
    "Power Saving Mode" = "Disabled"
    "Interrupt Moderation" = "Disabled"
    "Flow Control" = "Disabled"
    "Receive Side Scaling" = "Enabled"
    "IPv4 Checksum Offload" = "Rx & Tx Enabled"
    "TCP Checksum Offload (IPv4)" = "Rx & Tx Enabled"
    "TCP Checksum Offload (IPv6)" = "Rx & Tx Enabled"
    "Large Send Offload v2 (IPv4)" = "Enabled"
    "Large Send Offload v2 (IPv6)" = "Enabled"
    "Receive Buffers" = "512"
    "Transmit Buffers" = "256"
}

foreach ($name in $settings.Keys) {
    $prop = Get-NetAdapterAdvancedProperty -Name $AdapterName -DisplayName $name
    if ($prop) {
        Set-NetAdapterAdvancedProperty -Name $AdapterName -DisplayName $name -DisplayValue $settings[$name] -NoRestart
        Write-Host "  $name = $($settings[$name])"
    }
}

$rss = Get-NetAdapterRss -Name $AdapterName
if ($rss) {
    Enable-NetAdapterRss -Name $AdapterName
    Write-Host "  RSS = Enabled"
}

$guid = $adapter.InterfaceGuid
$tcpKey = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$guid"
if (Test-Path $tcpKey) {
    Set-ItemProperty -Path $tcpKey -Name "TcpAckFrequency" -Value 1 -Type DWord
    Set-ItemProperty -Path $tcpKey -Name "TCPNoDelay" -Value 1 -Type DWord
    Set-ItemProperty -Path $tcpKey -Name "TcpDelAckTicks" -Value 0 -Type DWord
    Write-Host "  TCPAckFrequency=1 TCPNoDelay=1 TcpDelAckTicks=0"
}

Restart-NetAdapter -Name $AdapterName
Write-Host "Selesai. Adapter di-restart."
