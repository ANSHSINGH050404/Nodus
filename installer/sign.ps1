param([Parameter(Mandatory = $true)][string]$Path)

if (-not $env:NODUS_SIGNING_PFX_BASE64 -or -not $env:NODUS_SIGNING_PFX_PASSWORD) {
    Write-Output "Signing credentials are not configured; keeping the GitHub release as a draft."
    exit 0
}

$certificate = Join-Path $env:RUNNER_TEMP 'nodus-signing.pfx'
try {
    [System.IO.File]::WriteAllBytes($certificate, [Convert]::FromBase64String($env:NODUS_SIGNING_PFX_BASE64))
    & signtool.exe sign /fd SHA256 /f $certificate /p $env:NODUS_SIGNING_PFX_PASSWORD /tr 'http://timestamp.digicert.com' /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "SignTool failed for $Path" }
    & signtool.exe verify /pa /v $Path
    if ($LASTEXITCODE -ne 0) { throw "Signature verification failed for $Path" }
} finally {
    Remove-Item -LiteralPath $certificate -Force -ErrorAction SilentlyContinue
}
