param([Parameter(Mandatory = $true)][string]$Glint)
$ErrorActionPreference = 'Stop'
$event = @{
    v = 1
    type = 'notify'
    app = 'Studio'
    id = 'export-1'
    title = 'Export complete'
    body = 'Preview.mp4'
}
$info = [System.Diagnostics.ProcessStartInfo]::new()
$info.FileName = (Resolve-Path -LiteralPath $Glint).Path
$info.Arguments = '--event-stdin'
$info.UseShellExecute = $false
$info.RedirectStandardInput = $true
$process = [System.Diagnostics.Process]::Start($info)
try {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes(($event | ConvertTo-Json -Compress))
    $stream = $process.StandardInput.BaseStream
    $stream.Write($bytes, 0, $bytes.Length)
    $stream.Close()
    if (!$process.WaitForExit(4000)) { throw 'Glint timed out' }
    if ($process.ExitCode -ne 0) { throw "Glint returned $($process.ExitCode). See API.md." }
} finally {
    $process.Dispose()
}
