# Installs the game without questions, drives a little with it, installs it once
# more, and removes it. With -Served, a folder of map files, everything is
# installed and those files are offered at the address in the test installer.
# Otherwise only what comes with the installer.
param([Parameter(Mandatory)] [string] $Setup, [string] $Served = '')
$ErrorActionPreference = 'Stop'

$app = Join-Path $env:RUNNER_TEMP 'Lintas Nusa'
$log = Join-Path $env:RUNNER_TEMP 'setup.log'
$type = if ($Served) { 'full' } else { 'small' }

function Install {
    $given = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/CURRENTUSER', "/TYPE=$type", "/DIR=`"$app`"", "/LOG=`"$log`""
    $run = Start-Process $Setup -ArgumentList $given -Wait -PassThru
    if ($run.ExitCode -ne 0) {
        Get-Content $log -Tail 40
        throw "the installer ended with $($run.ExitCode)"
    }
}

function Drive([string] $map) {
    $out = Join-Path $env:RUNNER_TEMP "drive-$map.txt"
    $given = '--headless', '--fixed-fps', '60', '--', "--pick=$map", '--drive-test', '--to=0.1'
    $run = Start-Process (Join-Path $app 'LintasNusa.exe') -ArgumentList $given -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err"
    $said = @(Get-Content $out) + @(Get-Content "$out.err")
    $said | Select-String 'passed|reached_m|max_lane_error_m|not installed|ERROR: res'
    if ($run.ExitCode -ne 0 -or -not ($said | Select-String '"passed": true')) {
        $said | Select-Object -Last 60
        throw "the drive on $map ended with $($run.ExitCode)"
    }
}

$server = $null
if ($Served) {
    $given = '-m', 'http.server', '8099', '--bind', '127.0.0.1', '--directory', "`"$(Resolve-Path $Served)`""
    $server = Start-Process python -ArgumentList $given -PassThru
    Start-Sleep 3
}
try {
    Install
    Get-ChildItem $app -Recurse -File | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.FullName.Substring($app.Length) }
    Drive 'sitinjau'
    if ($Served) { Drive 'java' }
} finally {
    if ($server) { Stop-Process $server }
}

# All maps are there, so the second time works without the server.
Install
$gone = Start-Process (Join-Path $app 'unins000.exe') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES' -Wait -PassThru
Start-Sleep 5
if ($gone.ExitCode -ne 0 -or (Test-Path (Join-Path $app 'LintasNusa.exe')) -or (Test-Path (Join-Path $app 'maps'))) {
    throw 'something of the game is left after removing it'
}
'Installed, driven, installed again and removed.'
