[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$DesktopPath,
    [string]$ServerPath,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$WixDirectory = (Join-Path $env:LOCALAPPDATA 'tauri/WixTools314')
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$version = (Get-Content -LiteralPath (Join-Path $repo 'package.json') -Raw | ConvertFrom-Json).version
$desktop = (Get-Item -LiteralPath $DesktopPath).FullName
# 旧打包任务可继续传入服务位置来定位两个维护程序。业务运行时已链接在主程序内。
$toolsDir = if ($ServerPath) { (Get-Item -LiteralPath $ServerPath).DirectoryName } else { Split-Path -Parent $desktop }
$helper = (Get-Item -LiteralPath (Join-Path $toolsDir 'iyw-computer-helper.exe')).FullName
$environment = (Get-Item -LiteralPath (Join-Path $toolsDir 'iyw-environment.exe')).FullName
$reported = (& $desktop --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $reported -ne $version) { throw 'Desktop runtime version does not match package.json' }
$embedded = (& $desktop --internal-xinghe-runtime-info | Out-String).Trim() | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $embedded.mode -ne 'in-process' -or $embedded.helpers -ne 'same-executable') {
    throw 'The embedded agent runtime is missing'
}
$identity = (& $helper --identity | Out-String).Trim() | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $identity.version -ne $version -or $identity.target -ne 'x86_64-pc-windows-msvc' -or !$identity.source) {
    throw 'Computer helper identity does not match the Windows package'
}
$environmentVersion = (& $environment --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $environmentVersion -notmatch '^iyw-environment \d+\.\d+\.\d+$') {
    throw 'Invalid environment helper'
}
$web = Join-Path $repo 'out'
foreach ($page in 'index.html','workspace.html','workspace/panel.html','native-market.html') {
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
    & (Join-Path $WixDirectory 'candle.exe') -nologo -arch x64 "-dRepo=$repo" "-dVersion=$version" "-dHost=$desktop" "-dHelper=$helper" "-dEnvironment=$environment" "-dScriptDir=$stage" "-dIcon=$repo/src-tauri/icons/icon.ico" "-dWeb=$web" -out "$stage\" $wxs $fragment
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
} finally {
    if ((Split-Path -Parent $stage).TrimEnd('\') -eq ([IO.Path]::GetTempPath()).TrimEnd('\') -and
        (Split-Path -Leaf $stage) -match '^[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
