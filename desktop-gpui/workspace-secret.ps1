function Get-WorkspaceSecretKey([string]$Directory) {
    $keyPath = Join-Path $Directory 'secret-store-key.clixml'
    $configured = [Environment]::GetEnvironmentVariable('IYW_CLAW_SECRET_STORE_KEY')
    if (Test-Path -LiteralPath $keyPath) {
        $saved = Import-Clixml -LiteralPath $keyPath
        if ($saved -isnot [Security.SecureString]) { throw 'The saved workspace secret-store key is invalid' }
        if ($configured -and $configured -cne [Net.NetworkCredential]::new('', $saved).Password) {
            throw 'The configured secret-store key differs from the saved workspace key'
        }
        return $saved
    }
    if ($configured) {
        $secret = ConvertTo-SecureString $configured -AsPlainText -Force
    } else {
        $tokensPath = Join-Path $Directory 'data/tokens.json'
        if (Test-Path -LiteralPath $tokensPath) {
            $tokens = Get-Content -LiteralPath $tokensPath -Raw | ConvertFrom-Json
            if ($tokens.entries -and @($tokens.entries.PSObject.Properties).Count -gt 0) {
                throw 'Existing encrypted credentials require the original IYW_CLAW_SECRET_STORE_KEY'
            }
        }
        $bytes = New-Object byte[] 32
        $random = [Security.Cryptography.RandomNumberGenerator]::Create()
        try { $random.GetBytes($bytes) } finally { $random.Dispose() }
        $secret = ConvertTo-SecureString ([Convert]::ToBase64String($bytes)) -AsPlainText -Force
        [Array]::Clear($bytes, 0, $bytes.Length)
    }
    [void][IO.Directory]::CreateDirectory($Directory)
    # SecureString 的 CLIXML 使用当前 Windows 用户的 DPAPI 加密，原子落盘后才能启动后端。
    $temporary = Join-Path $Directory ('secret-store-key.' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        $secret | Export-Clixml -LiteralPath $temporary
        [IO.File]::Move($temporary, $keyPath)
    } finally {
        if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary }
    }
    return $secret
}
