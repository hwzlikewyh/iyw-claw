[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateRange(1, 2147483647)][int]$RootProcessId,
    [ValidateRange(1, 3600)][int]$Seconds = 60
)

$ErrorActionPreference = 'Stop'
$identity = (Get-Process -Id $RootProcessId).StartTime
$clock = [Diagnostics.Stopwatch]::StartNew()

function Read-ProcessTree {
    $properties = 'ProcessId','ParentProcessId','CreationDate','Name','PrivatePageCount','KernelModeTime','UserModeTime'
    $rows = @(Get-CimInstance Win32_Process -Property $properties)
    $root = $rows | Where-Object ProcessId -eq $RootProcessId
    if (!$root) { return }
    $children = @{}
    foreach ($row in $rows) {
        $parent = [int]$row.ParentProcessId
        if (!$children.ContainsKey($parent)) {
            $children[$parent] = [Collections.Generic.List[object]]::new()
        }
        $children[$parent].Add($row)
    }
    $found = [Collections.Generic.HashSet[int]]::new()
    $pending = [Collections.Generic.Queue[object]]::new()
    $pending.Enqueue($root)
    while ($pending.Count) {
        $current = $pending.Dequeue()
        if (!$found.Add([int]$current.ProcessId)) { continue }
        $current
        foreach ($child in $children[[int]$current.ProcessId]) {
            if ($child.CreationDate -ge $current.CreationDate) { $pending.Enqueue($child) }
        }
    }
}

do {
    $process = Get-Process -Id $RootProcessId -ErrorAction SilentlyContinue
    if (!$process -or $process.StartTime -ne $identity) { break }
    $tree = @(Read-ProcessTree)
    if (!$tree.Count) { break }
    $privateBytes = [long]0
    $liveCpuTicks = [long]0
    foreach ($row in $tree) {
        $privateBytes += [long]$row.PrivatePageCount
        $liveCpuTicks += [long]$row.KernelModeTime + [long]$row.UserModeTime
    }
    [pscustomobject]@{
        ElapsedSeconds = [math]::Round($clock.Elapsed.TotalSeconds, 2)
        ProcessCount = $tree.Count
        WebView2Count = @($tree | Where-Object Name -eq 'msedgewebview2.exe').Count
        PrivateMiB = [math]::Round($privateBytes / 1MB, 1)
        LiveProcessCpuSeconds = [math]::Round([TimeSpan]::FromTicks($liveCpuTicks).TotalSeconds, 3)
    }
    if ($clock.Elapsed.TotalSeconds -ge $Seconds) { break }
    Start-Sleep -Seconds 1
} while ($true)
