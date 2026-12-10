[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$DesktopPath,
    [Parameter(Mandatory)][string]$ServerPath,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$WixDirectory = (Join-Path $env:LOCALAPPDATA 'tauri/WixTools314'),
    [switch]$SetupExe
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$version = (Get-Content -LiteralPath (Join-Path $repo 'package.json') -Raw | ConvertFrom-Json).version
$desktop = (Get-Item -LiteralPath $DesktopPath).FullName
$server = (Get-Item -LiteralPath $ServerPath).FullName
$helper = (Get-Item -LiteralPath (Join-Path (Split-Path -Parent $server) 'iyw-computer-helper.exe')).FullName
if ((& $server --version) -ne $version -or $LASTEXITCODE -ne 0) { throw 'Server version does not match package.json' }
$web = Join-Path $repo 'out'
foreach ($page in 'workspace.html','workspace/panel.html','native-market.html') {
    if (!(Test-Path -LiteralPath (Join-Path $web $page) -PathType Leaf)) { throw "Missing exported page: $page" }
}
$destination = [IO.Directory]::CreateDirectory($OutputDirectory).FullName
$stage = [IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N')))).FullName
$wxs = Join-Path $PSScriptRoot 'package-windows.wxs'
$filename = "iyw-gpui-workspace-${version}-windows-x64.msi"
try {
    foreach ($script in 'start-workspace.ps1','workspace-secret.ps1') {
        $original = [IO.File]::ReadAllText((Join-Path $PSScriptRoot $script))
        [IO.File]::WriteAllText((Join-Path $stage $script), $original, [Text.UTF8Encoding]::new($true))
    }
    $fragment = Join-Path $stage 'web.wxs'
    & (Join-Path $WixDirectory 'heat.exe') dir $web -nologo -srd -sreg -scom -sfrag -ag -cg StaticWeb -dr WebRoot -var var.Web -out $fragment
    if ($LASTEXITCODE) { throw 'WiX could not collect exported pages' }
    & (Join-Path $WixDirectory 'candle.exe') -nologo -arch x64 "-dRepo=$repo" "-dVersion=$version" "-dHost=$desktop" "-dService=$server" "-dHelper=$helper" "-dScriptDir=$stage" "-dIcon=$repo/src-tauri/icons/icon.ico" "-dWeb=$web" -out "$stage\" $wxs $fragment
    if ($LASTEXITCODE) { throw 'WiX compilation failed' }
    $msi = Join-Path $stage $filename
    $linkLog = @(& (Join-Path $WixDirectory 'light.exe') -nologo -spdb -out $msi (Join-Path $stage 'package-windows.wixobj') (Join-Path $stage 'web.wixobj') 2>&1)
    $linkExit = $LASTEXITCODE
    $linkErrors = @($linkLog | Where-Object { $_.ToString() -match ': error LGHT\d+ :' })
    if ($linkErrors.Count -gt 0 -or !(Test-Path -LiteralPath $msi -PathType Leaf)) {
        $linkLog | ForEach-Object { Write-Error $_ }
        throw "WiX package linking failed (exit=$linkExit)"
    }
    $linkLog | Where-Object { $_.ToString() -match ': warning LGHT\d+ :' } |
        ForEach-Object { Write-Warning $_ }
    Copy-Item -LiteralPath $msi -Destination (Join-Path $destination $filename) -ErrorAction Stop
    Get-FileHash -LiteralPath (Join-Path $destination $filename)
    if ($SetupExe) {
        $bundleSource = Join-Path $PSScriptRoot 'package-windows-bundle.wxs'
        $extension = Join-Path $WixDirectory 'WixBalExtension.dll'
        $object = Join-Path $stage 'setup.wixobj'
        $setup = Join-Path $stage "iyw-gpui-workspace-${version}-windows-x64-setup.exe"
        & (Join-Path $WixDirectory 'candle.exe') -nologo -ext $extension "-dVersion=$version" "-dInstaller=$msi" "-dIcon=$repo/src-tauri/icons/icon.ico" -out $object $bundleSource
        if ($LASTEXITCODE) { throw 'WiX bootstrapper compilation failed' }
        & (Join-Path $WixDirectory 'light.exe') -nologo -spdb -ext $extension -out $setup $object
        if ($LASTEXITCODE) { throw 'WiX bootstrapper linking failed' }
        Copy-Item -LiteralPath $setup -Destination $destination -ErrorAction Stop
        Get-FileHash -LiteralPath (Join-Path $destination (Split-Path -Leaf $setup))
    }
} finally {
    if ((Split-Path -Parent $stage).TrimEnd('\') -eq ([IO.Path]::GetTempPath()).TrimEnd('\') -and
        (Split-Path -Leaf $stage) -match '^[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
