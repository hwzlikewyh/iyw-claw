$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = $null
try {
    $request = [Console]::In.ReadToEnd() | ConvertFrom-Json
    $archive = [IO.Compression.ZipFile]::OpenRead([string]$request.path)
    if ($archive.Entries.Count -gt 4096) { throw '压缩包文件过多' }
    $files = [Collections.Generic.List[object]]::new()
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $total = 0L
    foreach ($entry in $archive.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        if ($name.EndsWith('/')) { continue }
        if ($name.StartsWith('/') -or $name.Contains(':') -or
            ($name.Split('/') -contains '..') -or !$names.Add($name)) {
            throw '压缩包包含无效或重复路径'
        }
        $total += $entry.Length
        if ($total -gt 67108864) { throw 'HTML 压缩包预览上限为 64 MiB' }
        $stream = $entry.Open()
        $memory = [IO.MemoryStream]::new()
        try {
            $buffer = [byte[]]::new(65536)
            while (($count = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                if ($memory.Length + $count -gt $entry.Length) { throw '压缩包文件长度不一致' }
                $memory.Write($buffer, 0, $count)
            }
            $files.Add(@{ path = $name; data = [Convert]::ToBase64String($memory.ToArray()) })
        } finally { $stream.Dispose(); $memory.Dispose() }
    }
    @{ files = $files.ToArray() } | ConvertTo-Json -Depth 5 -Compress
} catch {
    @{ error = $_.Exception.GetBaseException().Message } | ConvertTo-Json -Compress
    exit 1
} finally { if ($archive) { $archive.Dispose() } }
