param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$record = Get-Content -LiteralPath 'src-tauri/windows-verification.json' -Raw | ConvertFrom-Json
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Archive).Path)

function Get-UniquePayloadEntry([string]$Name) {
    $entries = @($zip.Entries | Where-Object FullName -EQ $Name)
    if ($entries.Count -ne 1 -or $entries[0].FullName -cne $Name) {
        throw "Unexpected payload entry count or case for $Name"
    }
    return $entries[0]
}

function Restore-VerifiedEntry([string]$Name, [string]$Destination, [string]$Digest) {
    $entry = Get-UniquePayloadEntry $Name
    $files = @($manifest.files | Where-Object path -EQ $Name)
    if ($files.Count -ne 1 -or $files[0].size -ne $entry.Length -or $files[0].sha256 -cne $Digest) {
        throw "Payload manifest differs from signing input for $Name"
    }
    $path = [IO.Path]::GetFullPath($Destination, $PWD.Path)
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path)) | Out-Null
    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $path, $false)
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $Digest) {
        throw "Restored bytes differ from signing input for $Name"
    }
}

try {
    $entry = Get-UniquePayloadEntry 'payload-manifest.json'
    if ($entry.Length -gt 32MB) { throw 'Payload manifest is oversized' }
    $reader = [IO.StreamReader]::new($entry.Open())
    try { $manifest = $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Dispose() }
    if ($manifest.product -ne 'iyw-claw' -or $manifest.schemaVersion -ne 1 -or
        $manifest.target -ne 'windows' -or $manifest.arch -ne 'x86_64' -or
        $manifest.sourceCommit -cne $record.sourceRef -or "v$($manifest.version)" -cne $record.tag) {
        throw 'Signed payload source, version or target mismatch'
    }
    # 只恢复验收所需的固定文件，目标路径不取自压缩包。
    Restore-VerifiedEntry 'app/iyw-claw.exe' "src-tauri/target/$target/release/iyw-claw.exe" $record.hashes.application
    Restore-VerifiedEntry 'app/iyw-environment.exe' "src-tauri/binaries/iyw-environment-$target.exe" $record.hashes.helper
    Restore-VerifiedEntry 'app/xinghe-resources/runtime.json' 'src-tauri/resources/xinghe-worker/runtime.json' $record.hashes.runtime
} finally { $zip.Dispose() }
