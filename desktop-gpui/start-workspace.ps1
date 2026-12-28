[CmdletBinding()]
param(
    [string]$ServerPath,
    [string]$DesktopPath,
    [string]$StaticPath,
    [switch]$Installed,
    [ValidateRange(200, 900)][Nullable[double]]$SidebarWidth,
    [switch]$BackendOnly,
    [string]$FallbackServerPath
)
$ErrorActionPreference = 'Stop'
trap {
    if (!$Installed) { throw $_ }
    Add-Type -AssemblyName System.Windows.Forms
    [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, '原助理 GPUI')
    exit 1
}
$repo = Split-Path -Parent $PSScriptRoot
$profileName = if ($Installed) { 'iyw-claw-gpui-release' } else { 'iyw-claw-gpui-workspace' }
$privateDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) $profileName
[void][IO.Directory]::CreateDirectory($privateDir)
$statePath = Join-Path $privateDir 'service.clixml'
. (Join-Path $PSScriptRoot 'workspace-secret.ps1')

function Get-ProductPaths {
    if (!$Installed) {
        $data = Join-Path $privateDir 'data'
        return @{ Data=$data; Assets=$data; Logs=(Join-Path $data 'logs'); Agents=(Join-Path $data 'agents') }
    }
    $profileRoot = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.iyw-claw'
    $installRoot = $env:IYW_CLAW_INSTALL_ROOT
    if (!$installRoot) {
        foreach ($hive in 'HKCU:', 'HKLM:') {
            foreach ($key in 'Software\iywclaw\iyw-claw','Software\WOW6432Node\iywclaw\iyw-claw') {
                $candidate = Get-ItemPropertyValue -LiteralPath "$hive\$key" -Name InstallRoot -ErrorAction SilentlyContinue
                if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Container)) {
                    $installRoot = $candidate
                    if ((Split-Path -Leaf $candidate) -eq 'app' -and (Test-Path -LiteralPath (Join-Path $candidate 'iyw-claw.exe'))) {
                        $installRoot = Split-Path -Parent $candidate
                    }
                    break
                }
            }
            if ($installRoot) { break }
        }
    }
    $root = if ($installRoot) { $installRoot } else { $profileRoot }
    $data = if ($env:IYW_CLAW_DATA_DIR) { $env:IYW_CLAW_DATA_DIR } else { Join-Path $root 'data' }
    # 只有旧试用版有会话时继续使用该库，避免升级后丢失入口。
    $legacy = Join-Path $privateDir 'data'
    if (!$env:IYW_CLAW_DATA_DIR -and !(Test-Path (Join-Path $data 'iyw-claw.db')) -and (Test-Path (Join-Path $legacy 'iyw-claw.db'))) {
        return @{ Data=$legacy; Assets=$legacy; Logs=(Join-Path $legacy 'logs'); Agents=(Join-Path $legacy 'agents') }
    }
    $assets = if ($env:IYW_CLAW_HOME) { $env:IYW_CLAW_HOME } elseif ($installRoot -and $data -eq (Join-Path $installRoot 'data')) { $data } else { $profileRoot }
    return @{ Data=$data; Assets=$assets; Logs=(Join-Path $root 'logs'); Agents=$root }
}

function Resolve-WorkspacePath($explicit, $candidates, $parameter) {
    if ($explicit) { return (Resolve-Path -LiteralPath $explicit).Path }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return (Resolve-Path -LiteralPath $candidate).Path }
    }
    if ($parameter) { throw "Could not locate the workspace resource. Supply -$parameter explicitly." }
}

$productPaths = Get-ProductPaths
if ($Installed -and [IO.Path]::GetFullPath($productPaths.Data) -ne [IO.Path]::GetFullPath((Join-Path $privateDir 'data'))) {
    # 独立试用库的连接不能复用于正式库。同一路径重启后继续复用已验证的后台。
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes([IO.Path]::GetFullPath($productPaths.Data).ToUpperInvariant())
        $key = [BitConverter]::ToString($hash.ComputeHash($bytes)).Replace('-','')
        $statePath = Join-Path $privateDir ("service-" + $key + ".clixml")
    } finally { $hash.Dispose() }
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
    $(if (!$Installed) { Join-Path $PSScriptRoot 'target/workspace/release/iyw-claw-server.exe' }),
    $FallbackServerPath,
    (Join-Path $repo 'src-tauri/target/release/iyw-claw-server.exe')
) $null
$desktopExe = Resolve-WorkspacePath $DesktopPath @(
    (Join-Path $PSScriptRoot 'iyw-gpui-desktop.exe'),
    # 合并模式与旧后台分目录，避免热更新时覆盖旧会话仍需调用的助手。
    $(if (!$Installed) { Join-Path $PSScriptRoot 'target/workspace/native/release/iyw-gpui-desktop.exe' }),
    (Join-Path $PSScriptRoot 'target/workspace/release/iyw-gpui-desktop.exe'),
    (Join-Path $PSScriptRoot 'target/release/iyw-gpui-desktop.exe')
) $(if (!$BackendOnly -or !$serverExe) { 'DesktopPath' })
$web = Resolve-WorkspacePath $StaticPath @((Join-Path $PSScriptRoot 'out'), (Join-Path $repo 'out')) 'StaticPath'
foreach ($page in @('workspace.html','workspace/panel.html','native-market.html')) {
    if (!(Test-Path -LiteralPath (Join-Path $web $page))) { throw "Missing exported $page" }
}

function Get-OwnedServer($record) {
    if (!$record) { return $null }
    $process = Get-Process -Id $record.ProcessId -ErrorAction SilentlyContinue
    $expected = if ($record.Mode -in 'Integrated', 'Headless') { $desktopExe } else { $serverExe }
    if (!$process -or !$expected -or $process.Path -ne $expected -or $process.StartTime.ToUniversalTime().Ticks -ne $record.StartTicks) { return $null }
    return $process
}

function Test-WorkspaceHost($record) {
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
        if ($Installed) { return $previous }
        # 本地开发端口也可能被其他程序用作出站端口，此时查询 Listen 会漏报。
        $probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $previous.Port)
        try {
            $probe.Start()
            return $previous
        } catch [Net.Sockets.SocketException] {
            if ($_.Exception.SocketErrorCode -notin @('AccessDenied', 'AddressAlreadyInUse')) { throw }
            if (Get-NetTCPConnection -State Listen -LocalPort $previous.Port -ErrorAction SilentlyContinue) {
                throw 'The saved workspace port is already in use'
            }
        } finally { $probe.Stop() }
    }
    $probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    $probe.Start()
    try { $port = $probe.LocalEndpoint.Port } finally { $probe.Stop() }
    return [pscustomobject]@{Port=$port; Token=(New-WorkspaceToken)}
}

function Set-DesktopEnvironment {
    $env:IYW_CLAW_STATIC_DIR = $web
    if (!$Installed) {
        $env:IYW_GPUI_BROWSER_PROFILE = Join-Path $productPaths.Data 'browser/profiles/webview'
    } elseif (!$env:WEBVIEW2_USER_DATA_FOLDER) {
        $browserProfile = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.iyw-claw\browser\profiles\webview'
        $env:WEBVIEW2_USER_DATA_FOLDER = [IO.Directory]::CreateDirectory($browserProfile).FullName
    }
    if ($null -ne $SidebarWidth) { $env:IYW_GPUI_SIDEBAR_WIDTH = [string]$SidebarWidth }
}

function Set-WorkspaceEnvironment($port) {
    $env:IYW_CLAW_HOST = '127.0.0.1'
    $env:IYW_GPUI_BROWSER_HOST = '1'
    # 本机原生桌面提供电脑操作面板，工具开关和逐窗口授权仍由后端管理。
    if ([string]::IsNullOrWhiteSpace($env:IYW_CLAW_COMPUTER_USE)) {
        $env:IYW_CLAW_COMPUTER_USE = '1'
    }
    $env:IYW_CLAW_PORT = [string]$port
    $paths = $productPaths
    $env:IYW_CLAW_DATA_DIR = $paths.Data
    $env:IYW_CLAW_HOME = $paths.Assets
    if (!$Installed) {
        $managedRoot = Join-Path $paths.Data 'managed-environment'
        if (Test-Path -LiteralPath (Join-Path $managedRoot 'inventory/environment-current.json') -PathType Leaf) {
            $env:IYW_CLAW_BRAND_HOME = $managedRoot
        }
    }
    if (!$env:IYW_CLAW_LOG_DIR) { $env:IYW_CLAW_LOG_DIR = $paths.Logs }
    if (!$env:IYW_CLAW_AGENT_STORAGE_DIR) { $env:IYW_CLAW_AGENT_STORAGE_DIR = $paths.Agents }
    $env:IYW_CLAW_STATIC_DIR = $web
    # 体验工作台与正式客户端使用相同网关；保留调用方显式配置。
    if ([string]::IsNullOrWhiteSpace($env:IYW_CLAW_FUSION_API_BASE_URL)) {
        $env:IYW_CLAW_FUSION_API_BASE_URL = 'https://gateway.iyw.cn/iyw-fusion-api'
    }
    if ([string]::IsNullOrWhiteSpace($env:IYW_CLAW_MODEL_GATEWAY_BASE_URL)) {
        $env:IYW_CLAW_MODEL_GATEWAY_BASE_URL = 'https://gateway.iyw.cn/iyw-fusion-api'
    }
}

function Save-WorkspaceConnection($record) {
    # 连接记录含启动身份与用户加密的凭据。避免并发读取到一半写入的 XML。
    $pending = Join-Path $privateDir ('service-' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        $record | Export-Clixml -LiteralPath $pending
        if (Test-Path -LiteralPath $statePath -PathType Leaf) {
            [IO.File]::Replace($pending, $statePath, [System.Management.Automation.Language.NullString]::Value)
        } else {
            [IO.File]::Move($pending, $statePath)
        }
    } finally {
        if (Test-Path -LiteralPath $pending -PathType Leaf) { Remove-Item -LiteralPath $pending }
    }
}

function Start-WorkspaceHost($previous) {
    $connection = Get-WorkspaceConnection $previous
    $port = $connection.Port
    $token = $connection.Token
    if ($previous -and (Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue)) {
        throw 'The saved workspace port is already in use'
    }
    Set-WorkspaceEnvironment $port
    $mode = if ($ServerPath -or ($BackendOnly -and $serverExe)) { 'Standalone' } elseif ($BackendOnly) { 'Headless' } else { 'Integrated' }
    $executable = if ($mode -eq 'Standalone') { $serverExe } else { $desktopExe }
    $launch = @{
        FilePath = $executable
        WorkingDirectory = (Split-Path -Parent $executable)
        WindowStyle = 'Hidden'
        PassThru = $true
    }
    if ($mode -eq 'Integrated') {
        $launch.ArgumentList = '--workspace'
        $launch.WindowStyle = 'Normal'
    } elseif ($mode -eq 'Headless') {
        $launch.ArgumentList = '--backend-only'
    }
    $previousSecretKey = [Environment]::GetEnvironmentVariable('IYW_CLAW_SECRET_STORE_KEY')
    $secretKey = Get-WorkspaceSecretKey $privateDir
    $env:IYW_CLAW_TOKEN = [Net.NetworkCredential]::new('', $token).Password
    $env:IYW_CLAW_SECRET_STORE_KEY = [Net.NetworkCredential]::new('', $secretKey).Password
    try {
        $process = Start-Process @launch
    } finally {
        Remove-Item Env:IYW_CLAW_TOKEN -ErrorAction SilentlyContinue
        [Environment]::SetEnvironmentVariable('IYW_CLAW_SECRET_STORE_KEY', $previousSecretKey)
    }
    $record = [pscustomobject]@{ProcessId=$process.Id; StartTicks=$process.StartTime.ToUniversalTime().Ticks; Port=$port; Token=$token; Mode=$mode}
    Save-WorkspaceConnection $record
    return $record
}

$mutexName = if ($Installed) { 'Local\iyw-gpui-release-launch' } else { 'Local\iyw-gpui-workspace-launch' }
$gate = [Threading.Mutex]::new($false, $mutexName)
$locked = $false
try {
    try { $locked = $gate.WaitOne(90000) } catch [Threading.AbandonedMutexException] { $locked=$true }
    if (!$locked) { throw 'Another workspace launch is still in progress' }
    $record = if (Test-Path -LiteralPath $statePath) { Import-Clixml -LiteralPath $statePath }
    if (!$BackendOnly) { Set-DesktopEnvironment }
    $existing = Get-OwnedServer $record
    if (!$existing) {
        if ($record -and (Get-Process -Id $record.ProcessId -ErrorAction SilentlyContinue | Where-Object {$_.StartTime.ToUniversalTime().Ticks -eq $record.StartTicks})) {
            throw 'The workspace backend is already running from a different build'
        }
        $record = Start-WorkspaceHost $record
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(90)
    while (!(Test-WorkspaceHost $record)) {
        if (!(Get-OwnedServer $record) -or [DateTime]::UtcNow -ge $deadline) { throw "Workspace backend unavailable. See $privateDir\data\logs" }
        Start-Sleep -Milliseconds 350
    }
    # 新启动的合并进程自行打开窗口。已有实例由桌面单实例入口唤起。
    if (!$BackendOnly -and ($existing -or $record.Mode -ne 'Integrated')) {
        $env:IYW_GPUI_SERVICE_PORT = [string]$record.Port
        if ($record.Mode -ne 'Integrated') {
            $env:IYW_GPUI_SERVICE_TOKEN = [Net.NetworkCredential]::new('', $record.Token).Password
        }
        try {
            if ($record.Mode -eq 'Integrated') {
                Start-Process -FilePath $desktopExe -ArgumentList '--activate' -WorkingDirectory $PSScriptRoot -WindowStyle Hidden
            } else {
                Start-Process -FilePath $desktopExe -WorkingDirectory $PSScriptRoot -WindowStyle Normal
            }
        }
        finally { Remove-Item Env:IYW_GPUI_SERVICE_TOKEN -ErrorAction SilentlyContinue }
    }
    Write-Output ("Workspace backend PID {0}, port {1}" -f $record.ProcessId,$record.Port)
} finally { if ($locked) { [void]$gate.ReleaseMutex() }; $gate.Dispose() }
