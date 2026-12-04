$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:NODUS_UPGRADE_SMOKE_HOSTED -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'This installer test runs only on a fresh GitHub-hosted Windows runner.'
}
$version = $env:NODUS_TARGET_VERSION
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid release version' }
$root = Join-Path $env:RUNNER_TEMP 'nodus-upgrade-smoke'
if (Test-Path -LiteralPath $root) { throw 'Upgrade test directory already exists' }
New-Item -ItemType Directory -Path $root | Out-Null
$downloads = New-Item -ItemType Directory -Path (Join-Path $root 'downloads')
foreach ($releaseVersion in @('0.2.2', $version)) {
    gh release download "v$releaseVersion" --pattern "Nodus-Setup-$releaseVersion.exe*" --dir $downloads.FullName
    if ($LASTEXITCODE -ne 0) { throw "Could not download $releaseVersion" }
    $installer = Join-Path $downloads.FullName "Nodus-Setup-$releaseVersion.exe"
    $parts = (Get-Content -LiteralPath "$installer.sha256" -Raw).Trim() -split '\s+'
    if ($parts.Count -ne 2 -or $parts[1] -ne "Nodus-Setup-$releaseVersion.exe") { throw 'Checksum names a different installer' }
    if ((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant() -ne $parts[0]) { throw 'Installer checksum mismatch' }
}
function Install-Package([string]$Installer, [string]$Directory, [string]$Log) {
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS', '/TASKS=""', ('/DIR="{0}"' -f $Directory), ('/LOG="{0}"' -f $Log))
    $install = Start-Process -FilePath $Installer -ArgumentList $arguments -PassThru -Wait -WindowStyle Hidden
    if ($install.ExitCode -ne 0) { throw "Installer failed ($($install.ExitCode)); inspect $Log" }
}
$newInstaller = Join-Path $downloads.FullName "Nodus-Setup-$version.exe"
$baseline = Join-Path $root 'expected new package'
Install-Package $newInstaller $baseline (Join-Path $root 'baseline.log')
$expectedHash = (Get-FileHash -LiteralPath (Join-Path $baseline 'nodus.exe') -Algorithm SHA256).Hash
$installed = Join-Path $root 'installed application with spaces'
Install-Package (Join-Path $downloads.FullName 'Nodus-Setup-0.2.2.exe') $installed (Join-Path $root 'old-install.log')
$staging = New-Item -ItemType Directory -Path (Join-Path $root 'staging update')
$helper = Join-Path $staging.FullName 'nodus-updater.exe'
Copy-Item -LiteralPath (Join-Path $installed 'nodus-updater.exe') -Destination $helper
$stagedInstaller = Join-Path $staging.FullName "Nodus-Setup-$version.exe"
Copy-Item -LiteralPath $newInstaller -Destination $stagedInstaller
$source = Join-Path $root 'Parent.cs'
@"
using System;
using System.IO;
using System.Threading;
class Parent {
    static void Main(string[] args) {
        for (int i=0; i<1200 && !File.Exists(args[0]); i++) Thread.Sleep(100);
    }
}
"@ | Set-Content -LiteralPath $source -Encoding utf8
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$executable = Join-Path $installed 'nodus.exe'
& $csc /nologo /target:exe "/out:$executable" $source
if ($LASTEXITCODE -ne 0) { throw 'Could not compile controlled parent process' }
$signal = Join-Path $root 'exit.signal'
$parent = Start-Process -FilePath $executable -ArgumentList ('"{0}"' -f $signal) -PassThru -WindowStyle Hidden
$manifest = Join-Path $staging.FullName 'handoff.json'
@{ parent_pid=$parent.Id; executable=$executable; installer=$stagedInstaller; sha256=(Get-FileHash -LiteralPath $stagedInstaller -Algorithm SHA256).Hash.ToLowerInvariant() } | ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding utf8NoBOM
$updater = Start-Process -FilePath $helper -ArgumentList ('"{0}"' -f $manifest) -PassThru -WindowStyle Hidden
$deadline = [DateTime]::UtcNow.AddSeconds(20)
while (-not (Test-Path -LiteralPath (Join-Path $staging.FullName 'ready'))) {
    if ($updater.HasExited) { throw "Helper exited before acknowledging parent ($($updater.ExitCode))" }
    if ([DateTime]::UtcNow -gt $deadline) { throw 'Helper did not acknowledge parent process' }
    Start-Sleep -Milliseconds 100
    $updater.Refresh()
}
Set-Content -LiteralPath $signal -Value 'exit'
$parent.WaitForExit(10000) | Out-Null
if (-not $updater.WaitForExit(180000)) { throw 'Helper did not finish installation' }
if ($updater.ExitCode -ne 0) { throw "Production updater helper failed ($($updater.ExitCode))" }
if ((Get-FileHash -LiteralPath $executable -Algorithm SHA256).Hash -ne $expectedHash) { throw 'Installed application does not match the new package' }
if (-not (Test-Path -LiteralPath (Join-Path $installed 'unins000.exe'))) { throw 'Installation marker disappeared' }
Write-Output "Verified production 0.2.2 helper, parent handoff, real $version installer, and installed executable checksum."
Write-Output 'The parent is a controlled fixture. Graphical startup and clicking the update button are separate UI checks.'
Get-Process nodus -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $executable } | Stop-Process -ErrorAction SilentlyContinue
