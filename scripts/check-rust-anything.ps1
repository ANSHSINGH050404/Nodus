$ErrorActionPreference = 'Stop'

$version = rust-anything --version
if ($LASTEXITCODE -ne 0) { throw 'Rust Anything is unavailable.' }
if ($version -ne 'rust-anything 5.1.0') {
    throw "Expected rust-anything 5.1.0; found $version. Run scripts/setup-rust-anything.ps1."
}

$setupOutput = rust-anything setup --agent codex --dry-run --json
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect Codex setup.' }
$setup = ($setupOutput -join "`n") | ConvertFrom-Json
if (@($setup.changes | Where-Object { $_.action -ne 'unchanged' }).Count -gt 0) {
    throw 'Codex setup needs updating. Run scripts/setup-rust-anything.ps1.'
}

$doctorOutput = rust-anything doctor --json
$doctor = ($doctorOutput -join "`n") | ConvertFrom-Json
$requiredNames = @('cargo', 'Codex mcp', 'Codex skill')
foreach ($checkName in $requiredNames) {
    $check = @($doctor.checks | Where-Object { $_.name -eq $checkName })
    if ($check.Count -ne 1 -or $check[0].status -ne 'ok') {
        throw "Rust Anything check failed for $checkName. Run rust-anything doctor."
    }
}

Write-Output "$version; Codex MCP and skill configured; Cargo available."
