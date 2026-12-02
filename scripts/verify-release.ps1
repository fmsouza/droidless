# Installs a release on Windows from its assets before they are published, as a user would, the
# counterpart of scripts/verify-release.sh (M10 D10, D12):
#   scripts/verify-release.ps1 <version> <dist>
# <dist> holds what scripts/release-assets.sh made: the archives, SHA256SUMS and install.ps1. They
# are laid out as a GitHub release serves them, <tmp>\rel\download\v<version>\ and
# <tmp>\rel\latest\download\, and <dist>\install.ps1 installs from there
# (DROIDLESS_RELEASE_BASE=file://...) twice, as `irm | iex` runs it, in this PowerShell's own kind,
# into fresh prefixes under RUNNER_TEMP (or TEMP): pinned to <version> (DROIDLESS_VERSION), then as
# the latest. Each time `droidless.exe --version` must print "droidless <version>",
# share\droidless\VERSION must be <version>, and the installed binary's bytes must hold
# DROIDLESS_NO_SECRET_STORE and not DROIDLESS_TEST_ENDPOINT (D6 b, as `check-release-binary.sh
# strings`). Each prefix it installed into is uninstalled again at the end (-Uninstall, which also
# takes its entry out of the user's Path), however the check ends, so a run leaves the machine as it
# found it. An elevated terminal (a CI runner) needs DROIDLESS_ALLOW_ELEVATED=1, which passes through.
param([string]$Version = '', [string]$Dist = '')
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Version -or -not $Dist -or $args.Count -gt 0) {
    [Console]::Error.WriteLine('usage: scripts/verify-release.ps1 <version> <dist>')
    exit 2
}
if ($Version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?\z') {
    [Console]::Error.WriteLine("verify-release: '$Version' is not a version: x.y.z or x.y.z-<pre-release>")
    exit 2
}

$shell = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
$temp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$work = [IO.Path]::Combine($temp, 'droidless-verify.' + [Guid]::NewGuid().ToString('N'))
$installed = New-Object System.Collections.ArrayList
$names = 'DROIDLESS_RELEASE_BASE', 'DROIDLESS_VERSION', 'DROIDLESS_PREFIX', 'DROIDLESS_UNINSTALL'
$saved = @{}
foreach ($name in $names) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }

# Runs <dist>\install.ps1 as `irm | iex` does, in a PowerShell of this one's kind, with the
# DROIDLESS_* variables of <variables> and no others of $names; $true when it exited 0.
function Invoke-Installer([hashtable]$variables) {
    # What it writes on stderr is shown, not taken for a failure of this script.
    $ErrorActionPreference = 'Continue'
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $variables[$name]) }
    try {
        $script = ([IO.Path]::Combine($Dist, 'install.ps1')).Replace("'", "''")
        & $shell -NoProfile -NonInteractive -Command "Invoke-Expression ([IO.File]::ReadAllText('$script'))" | Out-Host
        return $LASTEXITCODE -eq 0
    } finally {
        foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    }
}

function Assert-Installed([string]$label, [string]$prefix) {
    $exe = [IO.Path]::Combine($prefix, 'bin', 'droidless.exe')
    $ErrorActionPreference = 'Continue'
    $got = & $exe --version
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -ne 0) { throw "verify-release: ${label}: $exe --version failed ($LASTEXITCODE)" }
    if ("$got" -cne "droidless $Version") { throw "verify-release: ${label}: droidless --version printed '$got', not 'droidless $Version'" }
    $got = [IO.File]::ReadAllText([IO.Path]::Combine($prefix, 'share', 'droidless', 'VERSION')).TrimEnd("`n")
    if ($got -cne $Version) { throw "verify-release: ${label}: share\droidless\VERSION is '$got', not '$Version'" }
    # D6 b: the strings are ASCII, so an ASCII reading of the bytes finds them where they are.
    $bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
    if ($bytes.Contains('DROIDLESS_TEST_ENDPOINT')) { throw "verify-release: ${label}: the installed binary holds DROIDLESS_TEST_ENDPOINT: it is not a release build" }
    if (-not $bytes.Contains('DROIDLESS_NO_SECRET_STORE')) { throw "verify-release: ${label}: the installed binary does not hold DROIDLESS_NO_SECRET_STORE, so its strings cannot be read" }
    Write-Host "verify-release: ${label}: droidless $Version installed, and it reports $Version"
}

$failure = ''
try {
    $Dist = [IO.Path]::GetFullPath($Dist)
    foreach ($f in 'SHA256SUMS', 'install.ps1') {
        if (-not [IO.File]::Exists([IO.Path]::Combine($Dist, $f))) { throw "verify-release: no $Dist\$f (run scripts/release-assets.sh first)" }
    }
    $rel = [IO.Path]::Combine($work, 'rel')
    foreach ($directory in [IO.Path]::Combine($rel, 'download', "v$Version"), [IO.Path]::Combine($rel, 'latest', 'download')) {
        [void][IO.Directory]::CreateDirectory($directory)
        foreach ($file in [IO.Directory]::GetFiles($Dist)) { [IO.File]::Copy($file, [IO.Path]::Combine($directory, [IO.Path]::GetFileName($file))) }
    }
    $base = ([Uri]$rel).AbsoluteUri

    $prefix = [IO.Path]::Combine($work, 'pinned')
    [void]$installed.Add($prefix)
    if (-not (Invoke-Installer @{ DROIDLESS_RELEASE_BASE = $base; DROIDLESS_VERSION = $Version; DROIDLESS_PREFIX = $prefix })) { throw "verify-release: install.ps1 failed for v$Version" }
    Assert-Installed "v$Version" $prefix

    $prefix = [IO.Path]::Combine($work, 'latest')
    [void]$installed.Add($prefix)
    if (-not (Invoke-Installer @{ DROIDLESS_RELEASE_BASE = $base; DROIDLESS_PREFIX = $prefix })) { throw 'verify-release: install.ps1 failed for the latest release' }
    Assert-Installed 'latest' $prefix
} catch {
    $failure = $_.Exception.Message
    if (-not $failure.StartsWith('verify-release: ')) { $failure = "verify-release: $failure" }
} finally {
    foreach ($prefix in $installed) {
        if (-not (Invoke-Installer @{ DROIDLESS_UNINSTALL = '1'; DROIDLESS_PREFIX = $prefix }) -and -not $failure) {
            $failure = "verify-release: install.ps1 -Uninstall failed for $prefix"
        }
    }
    if ([IO.Directory]::Exists($work)) { [IO.Directory]::Delete($work, $true) }
}
if ($failure) {
    [Console]::Error.WriteLine($failure)
    exit 1
}
