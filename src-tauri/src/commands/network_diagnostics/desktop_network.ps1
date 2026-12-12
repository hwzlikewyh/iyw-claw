$ErrorActionPreference = 'Stop'
$result = [ordered]@{ manual = $null; pac = $null; localProxy = $null; listening = $null; tunnels = $null }

# 只检查当前用户 HTTPS 可用的回环代理，不输出包含认证信息的原始配置。
function Test-LocalProxy($configured) {
    $entries = ([string]$configured).Split(';')
    $entry = $entries | Where-Object { $_ -match '^\s*https=' } | Select-Object -First 1
    if ($entry) { $entry = ($entry -split '=', 2)[1] }
    else { $entry = $entries | Where-Object { $_ -notmatch '=' } | Select-Object -First 1 }
    if (-not $entry) { return }
    $address = $entry.Trim()
    if ($address -notmatch '^[\w+.-]+://') { $address = 'http://' + $address }
    $uri = $null
    if (-not [Uri]::TryCreate($address, [UriKind]::Absolute, [ref]$uri)) { return }
    if (-not $uri.IsLoopback -or $uri.Port -le 0) { return }
    $result.localProxy = $uri.Host + ':' + $uri.Port
    $socket = New-Object Net.Sockets.TcpClient
    try {
        $connected = $socket.ConnectAsync($uri.DnsSafeHost, $uri.Port)
        $result.listening = $connected.Wait(800) -and $socket.Connected
    } catch { $result.listening = $false } finally { $socket.Dispose() }
}

try {
    $settings = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    $result.manual = [bool]$settings.ProxyEnable
    $result.pac = [bool]$settings.AutoConfigURL
    if ($result.manual) { Test-LocalProxy $settings.ProxyServer }
} catch {}

try {
    $interfaces = [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()
    $result.tunnels = @($interfaces | Where-Object {
        $_.OperationalStatus -eq 'Up' -and (
            $_.NetworkInterfaceType -in @('Tunnel', 'Ppp') -or
            $_.Description -match 'Wintun|WireGuard|TAP-Windows|OpenVPN|Tailscale|Cisco AnyConnect|GlobalProtect'
        )
    }).Count
} catch {}
$result | ConvertTo-Json -Compress
