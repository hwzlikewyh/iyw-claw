$ErrorActionPreference = 'Stop'
$bundle = 'signed/target/x86_64-pc-windows-msvc/release/bundle'
$name = "iyw-claw_$($env:VERSION)_x64"
$wizard = Get-Item -LiteralPath "$bundle/direct/$name-bootstrapper.exe"
$payload = Get-Item -LiteralPath "$bundle/direct/$name-app-payload.zip"
$setup = @(Get-ChildItem -LiteralPath "$bundle/nsis" -Filter "*_$($env:VERSION)_x64-setup.exe" -File)
if ($setup.Count -ne 1) { throw 'Expected one GPUI setup executable' }

function Assert-Publisher($file) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    $publisher = $env:PUBLISHER -replace '[\s:]', ''
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $publisher -or !$signature.TimeStamperCertificate) {
        throw "Invalid publisher or timestamp: $file"
    }
}

function Assert-Payload($archive) {
    $reader = [IO.StreamReader]::new($archive.GetEntry('payload-manifest.json').Open())
    try { $manifest = $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Dispose() }
    if ($manifest.sourceCommit -ne $env:GITHUB_SHA -or $manifest.version -ne $env:VERSION -or
        $manifest.target -ne 'windows' -or $manifest.arch -ne 'x86_64' -or $manifest.product -ne 'iyw-claw') {
        throw 'GPUI package source, version or platform mismatch'
    }
    $files = @{}
    foreach ($file in $manifest.files) {
        $entry = $archive.GetEntry($file.path)
        if (!$entry -or $entry.Length -ne $file.size) { throw "Missing or truncated entry: $($file.path)" }
        $stream = $entry.Open()
        try { $hash = (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash } finally { $stream.Dispose() }
        if ($hash -ne $file.sha256) { throw "Payload hash mismatch: $($file.path)" }
        $files.Add($file.path, $entry.Length)
    }
    if ($files.Count + 1 -ne $archive.Entries.Count -or $files.ContainsKey('app/iyw-claw-server.exe')) {
        throw 'Unexpected entries in the GPUI payload'
    }
    foreach ($path in 'iyw-claw.exe','iyw-gpui-desktop.exe','iyw-computer-helper.exe','iyw-environment.exe',
        'start-workspace.ps1','workspace-secret.ps1','out/index.html','out/workspace.html','out/workspace/panel.html','out/native-market.html') {
        if ($files["app/$path"] -lt 1) { throw "Missing GPUI package file: $path" }
    }
    Write-Host "Verified $($files.Count) GPUI files from $($manifest.sourceCommit)"
}

Assert-Publisher $wizard.FullName
Assert-Publisher $setup[0].FullName
$verification = [Diagnostics.ProcessStartInfo]::new($wizard.FullName, '--verify-gpui-package')
$verification.UseShellExecute = $false
$verification.CreateNoWindow = $true
$verification.RedirectStandardOutput = $true
$verification.RedirectStandardError = $true
$process = [Diagnostics.Process]::Start($verification)
try {
    if (!$process.WaitForExit(300000)) {
        $process.Kill()
        throw 'Timed out verifying the GPUI application with the signed wizard'
    }
    if ($process.ExitCode -ne 0 -or $process.StandardOutput.ReadToEnd().Trim() -ne $env:GITHUB_SHA) {
        throw "GPUI installer rejected the local application: $($process.StandardError.ReadToEnd())"
    }
} finally { $process.Dispose() }
$archive = [IO.Compression.ZipFile]::OpenRead($payload.FullName)
try { Assert-Payload $archive } finally { $archive.Dispose() }
Expand-Archive -LiteralPath $payload.FullName -DestinationPath verified
foreach ($exe in 'iyw-claw','iyw-gpui-desktop','iyw-computer-helper','iyw-environment') {
    Assert-Publisher "verified/app/$exe.exe"
}
$runtime = (& ./verified/app/iyw-gpui-desktop.exe --internal-xinghe-runtime-info | Out-String) | ConvertFrom-Json
if ($LASTEXITCODE -or $runtime.mode -ne 'in-process' -or $runtime.helpers -ne 'same-executable') {
    throw 'Embedded GPUI runtime identity mismatch'
}
New-Item -ItemType Directory -Path dist | Out-Null
foreach ($item in $wizard,$payload,$setup[0]) {
    $output = if ($item.FullName -eq $setup[0].FullName) { "$name-setup.exe" } else { $item.Name }
    Copy-Item -LiteralPath $item.FullName -Destination "dist/$output"
    Copy-Item -LiteralPath ($item.FullName + '.sig') -Destination "dist/$output.sig"
}
