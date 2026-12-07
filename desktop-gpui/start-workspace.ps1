[CmdletBinding()]
param(
    [string]$ServerPath,
    [string]$DesktopPath,
    [string]$StaticPath,
    [ValidateRange(200, 900)][Nullable[double]]$SidebarWidth,
    [switch]$BackendOnly,
    [string]$FallbackServerPath
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$privateDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'iyw-claw-gpui-workspace'
[void][IO.Directory]::CreateDirectory($privateDir)
$statePath = Join-Path $privateDir 'service.clixml'
. (Join-Path $PSScriptRoot 'workspace-secret.ps1')

function Resolve-WorkspacePath($explicit, $candidates, $parameter) {
    if ($explicit) { return (Resolve-Path -LiteralPath $explicit).Path }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return (Resolve-Path -LiteralPath $candidate).Path }
    }
    throw "Could not locate the workspace resource. Supply -$parameter explicitly."
}

function Get-RunningServerPath {
    if (!(Test-Path -LiteralPath $statePath)) { return }
    $saved = Import-Clixml -LiteralPath $statePath
    $owned = Get-Process -Id $saved.ProcessId -ErrorAction SilentlyContinue
    if ($owned -and $owned.ProcessName -eq 'iyw-claw-server' -and $owned.StartTime.ToUniversalTime().Ticks -eq $saved.StartTicks) {
        return $owned.Path
    }
}

$serverExe = Resolve-WorkspacePath $ServerPath @(
    (Join-Path $PSScriptRoot 'iyw-claw-server.exe'),
    (Get-RunningServerPath),
    $FallbackServerPath,
    (Join-Path $repo 'src-tauri/target/release/iyw-claw-server.exe')
) 'ServerPath'
if (!$BackendOnly) {
    $desktopExe = Resolve-WorkspacePath $DesktopPath @(
        (Join-Path $PSScriptRoot 'iyw-gpui-desktop.exe'),
        (Join-Path $PSScriptRoot 'target/workspace/release/iyw-gpui-desktop.exe'),
        (Join-Path $PSScriptRoot 'target/release/iyw-gpui-desktop.exe')
    ) 'DesktopPath'
}
$web = Resolve-WorkspacePath $StaticPath @((Join-Path $PSScriptRoot 'out'), (Join-Path $repo 'out')) 'StaticPath'
foreach ($page in @('workspace.html','workspace/panel.html','native-market.html')) {
    if (!(Test-Path -LiteralPath (Join-Path $web $page))) { throw "Missing exported $page" }
}

function Get-OwnedServer($record) {
    if (!$record) { return $null }
    $process = Get-Process -Id $record.ProcessId -ErrorAction SilentlyContinue
    if (!$process -or $process.Path -ne $serverExe -or $process.StartTime.ToUniversalTime().Ticks -ne $record.StartTicks) { return $null }
    return $process
}

function Test-Service($record) {
    $owned = Get-OwnedServer $record
    if (!$owned) { return $false }
    $listener = Get-NetTCPConnection -State Listen -LocalPort $record.Port -ErrorAction SilentlyContinue
    if (!($listener | Where-Object {$_.OwningProcess -eq $owned.Id -and $_.LocalAddress -eq '127.0.0.1'})) { return $false }
    $token = [Net.NetworkCredential]::new('', $record.Token).Password
    try {
        $endpoint = 'http://127.0.0.1:' + $record.Port + '/api/health'
        $response = Invoke-WebRequest -UseBasicParsing -Uri $endpoint -Method Post -Headers @{Authorization=('Bearer '+$token)} -Body '{}' -ContentType 'application/json' -TimeoutSec 3 -MaximumRedirection 0
        return $response.StatusCode -eq 200
    } catch { return $false }
}

function New-WorkspaceToken {
    $secret = New-Object byte[] 32
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($secret) } finally { $rng.Dispose() }
    return (ConvertTo-SecureString ([Convert]::ToBase64String($secret)) -AsPlainText -Force)
}

function Get-WorkspaceConnection($previous) {
    if ($previous) {
        if ($previous.Port -lt 1 -or $previous.Port -gt 65535 -or $previous.Token -isnot [Security.SecureString]) {
            throw 'The saved workspace connection record is invalid'
        }
        return $previous
    }
    $probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    $probe.Start()
    try { $port = $probe.LocalEndpoint.Port } finally { $probe.Stop() }
    return [pscustomobject]@{Port=$port; Token=(New-WorkspaceToken)}
}

function New-Service($previous) {
    $connection = Get-WorkspaceConnection $previous
    $port = $connection.Port
    $token = $connection.Token
    if ($previous -and (Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue)) {
        throw 'The saved workspace port is already in use'
    }
    $env:IYW_CLAW_HOST = '127.0.0.1'
    $env:IYW_GPUI_BROWSER_HOST = '1'
    $env:IYW_CLAW_PORT = [string]$port
    $env:IYW_CLAW_DATA_DIR = Join-Path $privateDir 'data'
    $env:IYW_CLAW_HOME = $env:IYW_CLAW_DATA_DIR
    $env:IYW_CLAW_STATIC_DIR = $web
    # 体验工作台与正式客户端使用相同网关；保留调用方显式配置。
    if ([string]::IsNullOrWhiteSpace($env:IYW_CLAW_FUSION_API_BASE_URL)) {
        $env:IYW_CLAW_FUSION_API_BASE_URL = 'https://gateway.iyw.cn/iyw-fusion-api'
    }
    if ([string]::IsNullOrWhiteSpace($env:IYW_CLAW_MODEL_GATEWAY_BASE_URL)) {
        $env:IYW_CLAW_MODEL_GATEWAY_BASE_URL = 'https://gateway.iyw.cn/iyw-fusion-api'
    }
    $previousSecretKey = [Environment]::GetEnvironmentVariable('IYW_CLAW_SECRET_STORE_KEY')
    $secretKey = Get-WorkspaceSecretKey $privateDir
    $env:IYW_CLAW_TOKEN = [Net.NetworkCredential]::new('', $token).Password
    $env:IYW_CLAW_SECRET_STORE_KEY = [Net.NetworkCredential]::new('', $secretKey).Password
    try {
        $process = Start-Process -FilePath $serverExe -WorkingDirectory (Split-Path -Parent $serverExe) -WindowStyle Hidden -PassThru
    } finally {
        Remove-Item Env:IYW_CLAW_TOKEN -ErrorAction SilentlyContinue
        [Environment]::SetEnvironmentVariable('IYW_CLAW_SECRET_STORE_KEY', $previousSecretKey)
    }
    $record = [pscustomobject]@{ProcessId=$process.Id; StartTicks=$process.StartTime.ToUniversalTime().Ticks; Port=$port; Token=$token}
    $record | Export-Clixml -LiteralPath $statePath
    return $record
}

$gate = [Threading.Mutex]::new($false,'Local\iyw-gpui-workspace-launch')
$locked = $false
try {
    try { $locked = $gate.WaitOne(90000) } catch [Threading.AbandonedMutexException] { $locked=$true }
    if (!$locked) { throw 'Another workspace launch is still in progress' }
    $record = if (Test-Path -LiteralPath $statePath) { Import-Clixml -LiteralPath $statePath }
    if (!(Get-OwnedServer $record)) {
        if ($record -and (Get-Process -Id $record.ProcessId -ErrorAction SilentlyContinue | Where-Object {$_.StartTime.ToUniversalTime().Ticks -eq $record.StartTicks})) {
            throw 'The workspace backend is already running from a different build'
        }
        $record = New-Service $record
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(90)
    while (!(Test-Service $record)) {
        if (!(Get-OwnedServer $record) -or [DateTime]::UtcNow -ge $deadline) { throw "Workspace backend unavailable. See $privateDir\data\logs" }
        Start-Sleep -Milliseconds 350
    }
    if (!$BackendOnly) {
        if ($null -ne $SidebarWidth) { $env:IYW_GPUI_SIDEBAR_WIDTH = [string]$SidebarWidth }
        $env:IYW_GPUI_SERVICE_PORT = [string]$record.Port
        $env:IYW_GPUI_SERVICE_TOKEN = [Net.NetworkCredential]::new('', $record.Token).Password
        try { Start-Process -FilePath $desktopExe -WorkingDirectory $PSScriptRoot -WindowStyle Normal }
        finally { Remove-Item Env:IYW_GPUI_SERVICE_TOKEN -ErrorAction SilentlyContinue }
    }
    Write-Output ("Workspace backend PID {0}, port {1}" -f $record.ProcessId,$record.Port)
} finally { if ($locked) { [void]$gate.ReleaseMutex() }; $gate.Dispose() }
