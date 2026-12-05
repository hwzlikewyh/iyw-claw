$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType = WindowsRuntime]
$null = [Windows.Data.Pdf.PdfPageRenderOptions, Windows.Data.Pdf, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Storage.Streams, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.DataReader, Windows.Storage.Streams, ContentType = WindowsRuntime]
$asyncMethod = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation' + [char]96 + '1'
} | Select-Object -First 1
$actionMethod = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and -not $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction'
} | Select-Object -First 1
function Await-Operation($operation, [Type]$resultType) {
    $task = $asyncMethod.MakeGenericMethod($resultType).Invoke($null, @($operation))
    $task.GetAwaiter().GetResult()
}
function Read-PageSizes($document) {
    $sizes = [Collections.Generic.List[object]]::new()
    for ($index = 0; $index -lt $document.PageCount; $index++) {
        $sizedPage = $document.GetPage([uint32]$index)
        try { $sizes.Add(@([double]$sizedPage.Size.Width, [double]$sizedPage.Size.Height)) }
        finally { $sizedPage.Dispose() }
    }
    return ,$sizes.ToArray()
}
$document = $null
$documentPath = $null
$documentPassword = $null
while ($null -ne ($line = [Console]::In.ReadLine())) {
$page = $null
$stream = $null
$reader = $null
try {
    $request = $line | ConvertFrom-Json
    if (!$document -or $documentPath -ne $request.path -or $documentPassword -ne $request.password) {
        $file = Await-Operation ([Windows.Storage.StorageFile]::GetFileFromPathAsync([string]$request.path)) ([Windows.Storage.StorageFile])
        $document = Await-Operation ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file, [string]$request.password)) ([Windows.Data.Pdf.PdfDocument])
        $documentPath = $request.path
        $documentPassword = $request.password
    }
    if ($request.page -lt 0 -or $request.page -ge $document.PageCount) { throw 'PDF 页码超出范围' }
    $page = $document.GetPage([uint32]$request.page)
    $stream = [Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
    $options = [Windows.Data.Pdf.PdfPageRenderOptions]::new()
    $ratio = $page.Size.Height / $page.Size.Width
    $options.DestinationWidth = [uint32][Math]::Max(1, [Math]::Min($request.width, [Math]::Sqrt(8000000 / $ratio)))
    $renderTask = $actionMethod.Invoke($null, @($page.RenderToStreamAsync($stream, $options)))
    $null = $renderTask.GetAwaiter().GetResult()
    $reader = [Windows.Storage.Streams.DataReader]::new($stream.GetInputStreamAt(0))
    $null = Await-Operation ($reader.LoadAsync([uint32]$stream.Size)) ([uint32])
    $bytes = [byte[]]::new([int]$stream.Size)
    $reader.ReadBytes($bytes)
    $sizes = @()
    if ($request.metadata) { $sizes = Read-PageSizes $document }
    @{ sizes = $sizes; pages = $document.PageCount; width = $page.Size.Width; height = $page.Size.Height; png = [Convert]::ToBase64String($bytes) } | ConvertTo-Json -Depth 5 -Compress
} catch {
    $cause = $_.Exception.GetBaseException()
    @{ error = $cause.Message; passwordRequired = $cause.HResult -in @(-2147023573, -2147024810) } | ConvertTo-Json -Compress
} finally {
    if ($reader) { $reader.Dispose() }
    if ($stream) { $stream.Dispose() }
    if ($page) { $page.Dispose() }
}

}
