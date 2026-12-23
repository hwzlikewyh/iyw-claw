param([switch]$IgnoreScripts)
$ErrorActionPreference = 'Stop'

# 下载只写入按摘要隔离的 staging 缓存，安装工具只更新当前工作区。
# 两项都成功才允许解包和签名，任一失败时停止本步骤启动的另一项。
$tasks = @()
try {
    $tasks += Start-ThreadJob -Name 'StageWindowsInput' -ScriptBlock {
        $ErrorActionPreference = 'Stop'
        node .release-tools/.github/scripts/release/windows-release.mjs download
        if ($LASTEXITCODE -ne 0) { throw 'Verified Windows staging download failed' }
    }
    $tasks += Start-ThreadJob -Name 'PrepareWindowsBundler' -ScriptBlock {
        $ErrorActionPreference = 'Stop'
        $options = @('install', '--frozen-lockfile', '--prefer-offline')
        if ($using:IgnoreScripts) { $options += '--ignore-scripts' }
        pnpm @options
        if ($LASTEXITCODE -ne 0) { throw 'Bundler dependencies failed' }
    }
    Receive-Job -Job $tasks -Wait -ErrorAction Stop
    foreach ($task in $tasks) {
        if ($task.State -ne 'Completed') { throw "$($task.Name) did not complete" }
    }
} finally {
    foreach ($task in $tasks) {
        if ($task.State -in 'Running', 'NotStarted') { Stop-Job -Job $task }
        Remove-Job -Job $task -Force
    }
}
