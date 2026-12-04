param(
    [Parameter(Mandatory = $true)][string]$Installer,
    [string]$PreviousInstaller,
    [switch]$ManualUpgrade
)

$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This installation smoke test must run on a disposable GitHub-hosted Windows runner.'
}
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
$initialInstaller = if ($PreviousInstaller) { (Resolve-Path -LiteralPath $PreviousInstaller).Path } else { $installerPath }
$scenario = [IO.Path]::GetFileNameWithoutExtension($initialInstaller)
$smokeRoot = Join-Path (Join-Path $env:RUNNER_TEMP 'nodus-install-smoke') $scenario
$installDirectory = Join-Path $smokeRoot 'Installed Nodus'
$staging = Join-Path $smokeRoot 'Update Staging'
New-Item -ItemType Directory -Path $staging -Force | Out-Null
$fixtureWorkspace = [IO.Path]::GetFullPath((Join-Path $smokeRoot 'Fixture Workspace'))
New-Item -ItemType Directory -Path $fixtureWorkspace -Force | Out-Null
$fixtureNote = Join-Path $fixtureWorkspace 'sentinel.md'
$fixtureAttachment = Join-Path $fixtureWorkspace 'attachment.bin'
[IO.File]::WriteAllText($fixtureNote, "# Upgrade sentinel`n`nPreserve this note exactly.`n", [Text.UTF8Encoding]::new($false))
[IO.File]::WriteAllBytes($fixtureAttachment, [byte[]](0..255))
$fixtureHashes = @{}
foreach ($fixturePath in @($fixtureNote, $fixtureAttachment)) {
    $fixtureHashes[$fixturePath] = (Get-FileHash -LiteralPath $fixturePath -Algorithm SHA256).Hash
}
$stateDirectory = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Nodus'
New-Item -ItemType Directory -Path $stateDirectory -Force | Out-Null
$statePath = Join-Path $stateDirectory 'state.json'
$workspaceKey = $fixtureWorkspace.Replace('\', '/').TrimEnd('/').ToLowerInvariant()
$sessions = @{}
$sessions[$workspaceKey] = @{
    tabs = @('sentinel.md')
    active = 'sentinel.md'
    reading = $false
    live_preview = $false
    sidebar_width = 334
    backlinks_open = $true
    graph_open = $false
}
@{
    last_workspace = $fixtureWorkspace
    recent_workspaces = @($fixtureWorkspace)
    graph_sound = $false
    graph_motion = $false
    sessions = $sessions
} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $statePath -Encoding utf8NoBOM

function Assert-FixturePreserved([string]$Stage) {
    foreach ($fixturePath in $fixtureHashes.Keys) {
        if (-not (Test-Path -LiteralPath $fixturePath) -or
            (Get-FileHash -LiteralPath $fixturePath -Algorithm SHA256).Hash -ne $fixtureHashes[$fixturePath]) {
            throw "$Stage changed or removed fixture content: $fixturePath"
        }
    }
    if (-not (Test-Path -LiteralPath $statePath)) { throw "$Stage removed persisted application state" }
    $state = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json -AsHashtable
    if (-not $state.last_workspace -or
        $state.last_workspace.Replace('\', '/').TrimEnd('/').ToLowerInvariant() -ne $workspaceKey) {
        throw "$Stage lost the last workspace preference"
    }
    $session = $state.sessions[$workspaceKey]
    if ($null -eq $session -or $session.sidebar_width -ne 334 -or
        $session.active -ne 'sentinel.md' -or $session.tabs -notcontains 'sentinel.md') {
        throw "$Stage lost the fixture workspace session or sidebar preference"
    }
}

$runningApp = $null
$helper = $null
try {
    $install = Start-Process -FilePath $initialInstaller -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-',
        ('/DIR="{0}"' -f $installDirectory),
        ('/LOG="{0}"' -f (Join-Path $smokeRoot 'install.log'))
    ) -PassThru -WindowStyle Hidden
    if (-not $install.WaitForExit(120000)) { $install.Kill(); throw 'Installer timed out' }
    if ($install.ExitCode -ne 0) { throw "Installer failed with exit code $($install.ExitCode)" }
    foreach ($name in @('nodus.exe', 'unins000.exe', 'unins000.dat')) {
        if (-not (Test-Path -LiteralPath (Join-Path $installDirectory $name))) { throw "Installed package is missing $name" }
    }
    $appPath = Join-Path $installDirectory 'nodus.exe'
    $updaterPath = Join-Path $installDirectory 'nodus-updater.exe'
    if (-not $ManualUpgrade) {
        if (-not (Test-Path -LiteralPath $updaterPath)) { throw 'Installed package is missing nodus-updater.exe' }
        if (-not $PreviousInstaller) {
            $selfTest = Start-Process -FilePath $updaterPath -ArgumentList '--self-test' -PassThru -WindowStyle Hidden
            if (-not $selfTest.WaitForExit(10000)) { $selfTest.Kill(); throw 'Updater self-test timed out' }
            if ($selfTest.ExitCode -ne 0) { throw 'Installed updater self-test failed' }
        }
    }

    $runningApp = Start-Process -FilePath $appPath -PassThru -WindowStyle Hidden
    Start-Sleep -Seconds 5
    if ($runningApp.HasExited) { throw 'Installed Nodus exited during startup' }
    Assert-FixturePreserved 'Initial installation and launch'
    if ($ManualUpgrade) {
        Stop-Process -Id $runningApp.Id -Force
        $upgrade = Start-Process -FilePath $installerPath -ArgumentList @(
            '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-',
            ('/DIR="{0}"' -f $installDirectory),
            ('/LOG="{0}"' -f (Join-Path $smokeRoot 'manual-upgrade.log'))
        ) -PassThru -WindowStyle Hidden
        if (-not $upgrade.WaitForExit(120000)) { $upgrade.Kill(); throw 'Manual upgrade timed out' }
        if ($upgrade.ExitCode -ne 0) { throw "Manual upgrade failed with $($upgrade.ExitCode)" }
        $runningApp = Start-Process -FilePath $appPath -PassThru -WindowStyle Hidden
    } else {
        Copy-Item -LiteralPath $updaterPath -Destination (Join-Path $staging 'nodus-updater.exe')
        $stagedInstaller = Join-Path $staging 'setup.exe'
        Copy-Item -LiteralPath $installerPath -Destination $stagedInstaller
        $handoffPath = Join-Path $staging 'handoff.json'
        @{
            parent_pid = $runningApp.Id
            executable = $appPath
            installer = $stagedInstaller
            sha256 = (Get-FileHash -LiteralPath $stagedInstaller -Algorithm SHA256).Hash.ToLowerInvariant()
        } | ConvertTo-Json | Set-Content -LiteralPath $handoffPath -Encoding utf8NoBOM
        $helper = Start-Process -FilePath (Join-Path $staging 'nodus-updater.exe') -ArgumentList ('"{0}"' -f $handoffPath) -PassThru -WindowStyle Hidden
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        while (-not (Test-Path -LiteralPath (Join-Path $staging 'ready'))) {
            if ($helper.HasExited) { throw "Update helper exited before handoff with $($helper.ExitCode)" }
            if ([DateTime]::UtcNow -gt $deadline) { throw 'Update handoff timed out' }
            Start-Sleep -Milliseconds 100
        }
        Stop-Process -Id $runningApp.Id -Force
        if (-not $helper.WaitForExit(120000)) { throw 'Production update helper timed out' }
        if ($helper.ExitCode -ne 0) { throw "Production update helper failed with $($helper.ExitCode)" }
    }
    Start-Sleep -Seconds 5
    $restarted = @(Get-Process -Name nodus -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $appPath })
    if ($restarted.Count -eq 0) { throw 'Updated Nodus did not remain running after restart' }
    Assert-FixturePreserved 'Upgrade and restart'
    foreach ($name in @('nodus.exe', 'nodus-updater.exe')) {
        $expected = Join-Path (Join-Path $PSScriptRoot '../target/x86_64-pc-windows-msvc/release') $name
        if ((Get-FileHash -LiteralPath (Join-Path $installDirectory $name) -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $expected -Algorithm SHA256).Hash) {
            throw "$name does not match the signed release build after upgrade"
        }
    }
    $restarted | Stop-Process -Force
    $uninstall = Start-Process -FilePath (Join-Path $installDirectory 'unins000.exe') -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', ('/LOG="{0}"' -f (Join-Path $smokeRoot 'uninstall.log'))) -PassThru -WindowStyle Hidden
    if (-not $uninstall.WaitForExit(120000)) { $uninstall.Kill(); throw 'Uninstaller timed out' }
    if ($uninstall.ExitCode -ne 0 -or (Test-Path -LiteralPath $appPath)) { throw 'Uninstall failed to remove the application' }
    Assert-FixturePreserved 'Uninstall'
    Write-Output "PASS: $scenario install, startup, upgrade (manual=$ManualUpgrade), restart, binary integrity, note/attachment/session preservation, uninstall."
} finally {
    if ($null -ne $helper -and -not $helper.HasExited) { Stop-Process -Id $helper.Id -Force -ErrorAction SilentlyContinue }
    Get-Process -Name nodus -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq (Join-Path $installDirectory 'nodus.exe') } |
        Stop-Process -Force -ErrorAction SilentlyContinue
}
