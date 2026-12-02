$ErrorActionPreference = 'Stop'

npm install --global rust-anything@5.1.0 --ignore-scripts
if ($LASTEXITCODE -ne 0) { throw 'Rust Anything installation failed.' }

rust-anything setup --agent codex
if ($LASTEXITCODE -ne 0) { throw 'Codex setup failed.' }

& (Join-Path $PSScriptRoot 'check-rust-anything.ps1')
