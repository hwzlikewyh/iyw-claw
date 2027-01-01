param([string]$Tag)
# 下载安装器仓库已发布的 Windows 安装向导，并登记为环境事务入口。
# 运行环境事务已并入向导：随包向导、NSIS 初始化与后续修复都用同一份产物，
# 因此这里必须取到带 environment 能力的正式发布，否则 Windows 安装包无法出包。
$ErrorActionPreference='Stop'
if(-not $Tag){$Tag=$env:IYW_CLAW_INSTALLER_TAG}
if(-not $Tag){$Tag='v0.2.31'}
if($Tag -notmatch '^v\d+\.\d+\.\d+$'){throw 'Invalid installer release tag'}
$env:GH_FORCE_TTY='0';$env:CLICOLOR_FORCE='0';$env:TERM='dumb'
$releaseJson=gh release view $Tag --repo hwzlikewyh/iyw-claw-installer --json isDraft,isPrerelease,assets
if($LASTEXITCODE -ne 0){throw 'Published installer lookup failed'}
$ansiPattern=[string][char]27+[regex]::Escape('[')+'[0-?]*[ -/]*[@-~]'
$plain=[regex]::Replace(($releaseJson -join "`n"),$ansiPattern,'')
$release=$plain | ConvertFrom-Json
if($release.isDraft -or $release.isPrerelease){throw 'A published stable installer release is required'}
$asset=@($release.assets | Where-Object name -eq 'YuanAssistant-Setup-windows.exe')
if($asset.Count -ne 1 -or $asset[0].digest -notmatch '^sha256:[a-f0-9]{64}$'){throw 'Installer artifact digest is missing'}
$directory=Join-Path $env:RUNNER_TEMP "environment-wizard-$env:GITHUB_RUN_ID-$env:GITHUB_RUN_ATTEMPT"
New-Item -ItemType Directory -Path $directory -Force | Out-Null
gh release download $Tag --repo hwzlikewyh/iyw-claw-installer --pattern YuanAssistant-Setup-windows.exe --dir $directory
if($LASTEXITCODE -ne 0){throw 'Installer download failed'}
$file=Join-Path $directory 'YuanAssistant-Setup-windows.exe'
if((Get-FileHash -LiteralPath $file).Hash -ne $asset[0].digest.Substring(7)){throw 'Installer digest mismatch'}
$sig=Get-AuthenticodeSignature -LiteralPath $file
if($sig.Status -ne 'Valid' -or -not $sig.TimeStamperCertificate){throw 'Installer signature or timestamp is invalid'}
if($env:IYW_CLAW_SIGN_THUMBPRINT -and $sig.SignerCertificate.Thumbprint -ne $env:IYW_CLAW_SIGN_THUMBPRINT){throw 'Installer publisher mismatch'}
$start=[Diagnostics.ProcessStartInfo]::new($file,'--capabilities')
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.RedirectStandardOutput=$true
$start.RedirectStandardError=$true
$child=[Diagnostics.Process]::Start($start)
try{
    if(-not $child.WaitForExit(15000)){$child.Kill();throw 'Installer capabilities timed out'}
    if($child.ExitCode -ne 0){throw 'Installer capabilities check failed'}
    $info=$child.StandardOutput.ReadToEnd() | ConvertFrom-Json
}finally{$child.Dispose()}
if($info.environment -ne 1){
    throw "Installer release $Tag predates wizard-owned environment transactions; publish a newer installer release and set IYW_CLAW_INSTALLER_TAG"
}
# 全新检出没有被 Git 忽略的暂存目录。以应用工作区为准，发布工具可能单独检出。
$workspace=if($env:GITHUB_WORKSPACE){$env:GITHUB_WORKSPACE}else{(Get-Location).Path}
New-Item -ItemType Directory -Force -Path (Join-Path $workspace 'src-tauri/binaries') | Out-Null
"IYW_UNIFIED_INSTALLER=$file" >> $env:GITHUB_ENV
"IYW_CLAW_INSTALLER_PATH=$file" >> $env:GITHUB_ENV
