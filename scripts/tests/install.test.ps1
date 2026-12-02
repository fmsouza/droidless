# scripts/install.ps1 against file:// releases built here: zips whose droidless.exe is a marker
# text (nothing is run), installed into -Prefix directories under a temporary folder, each run in a
# PowerShell of its own, the one that runs this file, as `irm | iex` would (M10 D10, pre-flight 6,
# 7, 8). LOCALAPPDATA and APPDATA are redirected into the test's own directory.
#   powershell -NoProfile -File scripts/tests/install.test.ps1
#   pwsh -NoProfile -File scripts/tests/install.test.ps1
# A test that changes this user's Path in HKCU\Environment runs only when DROIDLESS_TEST_REAL_PATH=1
# (the scripts job's Windows legs set it), with the value saved before it and put back after it;
# otherwise it is skipped, so a developer's real Path is never changed by accident. Off Windows,
# only the cases that need no Windows run. Each test prints `ok <name>`, `skip <name>: <why>` or
# `FAIL <name>: <why>`, and any failure makes the exit code 1.
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$installer = [IO.Path]::Combine((Split-Path -Parent $PSScriptRoot), 'install.ps1')
$shell = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
$onWindows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$keep = '%USERPROFILE%\droidless-test-keep;C:\droidless-test-another'

# The running test's directory, what the installer said and its exit code, and why it was skipped.
$t = ''
$said = ''
$code = 0
$skipped = ''
$pathSaved = $false
$savedPath = $null

function Join-Parts { return [IO.Path]::Combine([string[]]$args) }
function Format-Quoted([string]$text) { return "'" + $text.Replace("'", "''") + "'" }

function Skip-Test([string]$why) {
    $script:skipped = $why
    throw "skipped: $why"
}
function Use-Windows { if (-not $onWindows) { Skip-Test 'needs Windows' } }
# The user's Path in HKCU\Environment is saved now and put back when the test ends.
function Use-RealPath {
    Use-Windows
    if ($env:DROIDLESS_TEST_REAL_PATH -ne '1') { Skip-Test "set DROIDLESS_TEST_REAL_PATH=1 to change this user's Path" }
    $script:savedPath = Get-UserPath
    $script:pathSaved = $true
}

# The user's Path as stored, %VARIABLES% unexpanded: an object with Value and Kind, or $null.
function Get-UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
    if ($null -eq $key) { return $null }
    try {
        if (@($key.GetValueNames()) -notcontains 'Path') { return $null }
        return [pscustomobject]@{
            Value = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            Kind = $key.GetValueKind('Path')
        }
    } finally { $key.Close() }
}
function Set-UserPath($path) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        if ($null -eq $path) { $key.DeleteValue('Path', $false) } else { $key.SetValue('Path', $path.Value, $path.Kind) }
    } finally { $key.Close() }
}
function New-PathValue([string]$value) {
    return [pscustomobject]@{ Value = $value; Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString }
}
function Format-UserPath($path) {
    if ($null -eq $path) { return 'no Path' }
    return "$($path.Kind) '$($path.Value)'"
}

# New-Release <version>: $t\rel\download\v<version>\ holds droidless-<version>-windows-x86_64.zip,
# laid out as package-release.sh lays it out (directory entries too, as python's zipfile writes
# them), and a SHA256SUMS listing it; $t\rel\latest\download\ holds the same.
function New-Release([string]$version) {
    $top = "droidless-$version-windows-x86_64"
    $pinned = Join-Parts $t 'rel' 'download' "v$version"
    [void][IO.Directory]::CreateDirectory($pinned)
    $zip = Join-Parts $pinned "$top.zip"
    $files = [ordered]@{
        'bin/droidless.exe' = "droidless $version stub`n"
        'LICENSE-MIT' = "MIT`n"
        'LICENSE-APACHE' = "Apache-2.0`n"
        'README.md' = "# droidless`n"
        'share/droidless/VERSION' = "$version`n"
        'share/droidless/licenses/README.md' = "# Third-party licences`n"
        'share/droidless/licenses/crates/t/LICENSE-MIT' = "MIT licence text`n"
    }
    $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($directory in '', 'bin/', 'share/', 'share/droidless/', 'share/droidless/licenses/', 'share/droidless/licenses/crates/', 'share/droidless/licenses/crates/t/') {
            [void]$archive.CreateEntry("$top/$directory")
        }
        foreach ($name in $files.Keys) {
            $bytes = [Text.Encoding]::ASCII.GetBytes($files[$name])
            $stream = $archive.CreateEntry("$top/$name").Open()
            try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Close() }
        }
    } finally { $archive.Dispose() }
    $sum = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Parts $pinned 'SHA256SUMS'), "$('0' * 64)  droidless-$version-linux-x86_64.tar.gz`n$sum  $top.zip`n")
    $latest = Join-Parts $t 'rel' 'latest' 'download'
    [void][IO.Directory]::CreateDirectory($latest)
    foreach ($name in "$top.zip", 'SHA256SUMS') { [IO.File]::Copy((Join-Parts $pinned $name), (Join-Parts $latest $name), $true) }
}

# Invoke-Installer <variables> [<arguments>]: runs install.ps1's text as a script block, as
# `irm | iex` would, with <arguments>, in a PowerShell of its own. Its environment is this one's
# without any DROIDLESS_* variable, with the release at $t\rel (file://), DROIDLESS_ALLOW_ELEVATED=1,
# LOCALAPPDATA at $t\local, APPDATA at $t\roaming, then <variables> (a $null value removes one).
# Sets $said (stdout, then stderr) and $code (its exit code).
function Invoke-Installer([hashtable]$variables, [string]$arguments = '') {
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $shell
    # One argument in double quotes, which hold nothing but single-quoted text, so it reaches the
    # PowerShell as it is written.
    $info.Arguments = "-NoProfile -NonInteractive -Command `"& ([scriptblock]::Create([IO.File]::ReadAllText($(Format-Quoted $installer)))) $arguments`""
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.CreateNoWindow = $true
    $environment = $info.EnvironmentVariables
    foreach ($name in @($environment.Keys)) { if ($name -like 'DROIDLESS_*') { $environment.Remove($name) } }
    $all = @{
        DROIDLESS_RELEASE_BASE = ([Uri](Join-Parts $t 'rel')).AbsoluteUri
        DROIDLESS_ALLOW_ELEVATED = '1'
        LOCALAPPDATA = (Join-Parts $t 'local')
        APPDATA = (Join-Parts $t 'roaming')
        # PowerShell 7 writes its errors without colours then.
        NO_COLOR = '1'
    }
    foreach ($name in $variables.Keys) { $all[$name] = $variables[$name] }
    foreach ($name in $all.Keys) {
        if ($null -eq $all[$name]) { $environment.Remove($name) } else { $environment[$name] = [string]$all[$name] }
    }
    $process = [Diagnostics.Process]::Start($info)
    $out = $process.StandardOutput.ReadToEndAsync()
    $err = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    $script:said = $out.Result + $err.Result
    $script:code = $process.ExitCode
}

function Assert-That([bool]$holds, [string]$why) { if (-not $holds) { throw $why } }
# An error is wrapped to the width of a console, within a word too, with bars before the lines:
# text is compared with its blanks, bars and any colour codes removed.
function Get-Plain([string]$text) { return ($text -replace '\x1b\[[0-9;?]*[A-Za-z]', '' -replace '[\s|]+', '') }
function Get-OneLine([string]$text) { return ($text -replace '\s+', ' ').Trim() }
function Assert-Exit([int]$want, [int]$got = $code, [string]$output = $said) {
    Assert-That ($got -eq $want) "install.ps1 exited $got, not ${want}: $(Get-OneLine $output)"
}
function Assert-Said([string]$text, [string]$output = $said) {
    Assert-That ((Get-Plain $output).Contains((Get-Plain $text))) "install.ps1 did not say '$text': $(Get-OneLine $output)"
}
function Read-Text([string]$path) { return [IO.File]::ReadAllText($path) }
# Every file and directory below <dir>, each file with its sha256: '' when there is no <dir>.
function Get-Tree([string]$dir) {
    if (-not [IO.Directory]::Exists($dir)) { return '' }
    $lines = foreach ($entry in [IO.Directory]::GetFileSystemEntries($dir, '*', [IO.SearchOption]::AllDirectories)) {
        $name = $entry.Substring($dir.Length)
        if ([IO.File]::Exists($entry)) { "$name $((Get-FileHash -LiteralPath $entry -Algorithm SHA256).Hash)" } else { "$name/" }
    }
    return (@($lines) | Sort-Object) -join "`n"
}
function Write-File([string]$path, [string]$text) {
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $text)
}

function Install_PutsTheProgramAndAddsThePathOnce_WhenRunTwice {
    # Arrange
    Use-RealPath
    New-Release '1.2.3'
    $prefix = Join-Parts $t 'p'
    $bin = Join-Parts $prefix 'bin'
    Set-UserPath (New-PathValue $keep)
    # Act
    Invoke-Installer @{} "-Prefix $(Format-Quoted $prefix)"
    $firstCode = $code
    $first = $said
    Invoke-Installer @{} "-Version v1.2.3 -Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 0 $firstCode $first
    Assert-Said "droidless 1.2.3 installed to $(Join-Parts $bin 'droidless.exe')" $first
    Assert-Exit 0
    Assert-Said "droidless 1.2.3 installed to $(Join-Parts $bin 'droidless.exe')"
    Assert-That ((Read-Text (Join-Parts $bin 'droidless.exe')) -ceq "droidless 1.2.3 stub`n") 'bin\droidless.exe is not the release''s'
    Assert-That ((Read-Text (Join-Parts $prefix 'share' 'droidless' 'VERSION')) -ceq "1.2.3`n") 'share\droidless\VERSION is not 1.2.3'
    Assert-That ((Read-Text (Join-Parts $prefix 'share' 'droidless' 'licenses' 'crates' 't' 'LICENSE-MIT')) -ceq "MIT licence text`n") 'the licences were not installed'
    Assert-That (@([IO.Directory]::GetFileSystemEntries($bin)).Count -eq 1) "bin holds more than droidless.exe: $(Get-Tree $bin)"
    Assert-That (@([IO.Directory]::GetFileSystemEntries((Join-Parts $prefix 'share'))).Count -eq 1) "share holds more than droidless: $(Get-Tree (Join-Parts $prefix 'share'))"
    $path = Get-UserPath
    Assert-That ($path.Value -ceq "$keep;$bin") "the user's Path is $(Format-UserPath $path), not '$keep;$bin'"
    Assert-That ($path.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "the user's Path is $(Format-UserPath $path), not ExpandString"
}

function Install_RefusesAndChangesNothing_WhenTheSumDoesNotMatch {
    # Arrange
    Use-Windows
    New-Release '1.2.3'
    $zip = Join-Parts $t 'rel' 'download' 'v1.2.3' 'droidless-1.2.3-windows-x86_64.zip'
    $bytes = [IO.File]::ReadAllBytes($zip)
    $bytes[40] = $bytes[40] -bxor 1
    [IO.File]::WriteAllBytes($zip, $bytes)
    $prefix = Join-Parts $t 'p'
    Write-File (Join-Parts $prefix 'bin' 'droidless.exe') "droidless 1.0.0 stub`n"
    Write-File (Join-Parts $prefix 'share' 'droidless' 'VERSION') "1.0.0`n"
    Write-File (Join-Parts $prefix 'share' 'droidless' 'licenses' 'README.md') "# Third-party licences`n"
    $before = Get-Tree $prefix
    $pathBefore = Format-UserPath (Get-UserPath)
    # Act
    Invoke-Installer @{ DROIDLESS_VERSION = '1.2.3' } "-Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 1
    Assert-Said 'install.ps1: sha256 mismatch for droidless-1.2.3-windows-x86_64.zip'
    Assert-Said 'nothing was installed'
    Assert-That ((Get-Tree $prefix) -ceq $before) "the prefix changed: $(Get-Tree $prefix)"
    Assert-That ((Format-UserPath (Get-UserPath)) -ceq $pathBefore) "the user's Path changed: $(Format-UserPath (Get-UserPath))"
}

function Install_PutsThePreviousFilesBack_WhenAMoveFails {
    # Arrange
    Use-Windows
    New-Release '1.2.3'
    $prefix = Join-Parts $t 'p'
    $exe = Join-Parts $prefix 'bin' 'droidless.exe'
    Write-File $exe "droidless 1.0.0 stub`n"
    Write-File (Join-Parts $prefix 'share' 'droidless' 'VERSION') "1.0.0`n"
    Write-File (Join-Parts $prefix 'share' 'droidless' 'licenses' 'README.md') "# Third-party licences`n"
    $before = Get-Tree $prefix
    # Held open without FileShare.Delete, the old droidless.exe cannot be moved aside: the moves of
    # VERSION and licenses\ are made, then that one fails, recorded but never made.
    $held = [IO.FileStream]::new($exe, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        # Act
        Invoke-Installer @{ DROIDLESS_VERSION = '1.2.3' } "-Prefix $(Format-Quoted $prefix)"
    } finally { $held.Close() }
    # Assert
    Assert-Exit 1
    Assert-Said "install.ps1: could not move $exe"
    Assert-That (-not (Get-Plain $said).Contains((Get-Plain 'could not put the previous'))) "it kept the previous files aside: $(Get-OneLine $said)"
    Assert-That ((Get-Tree $prefix) -ceq $before) "the prefix changed: $(Get-Tree $prefix)"
}

function Install_Refuses_WhenElevatedWithoutAllowElevated {
    # Arrange
    Use-Windows
    $principal = New-Object Security.Principal.WindowsPrincipal ([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { Skip-Test 'this terminal is not elevated' }
    New-Release '1.2.3'
    $prefix = Join-Parts $t 'p'
    # Act
    Invoke-Installer @{ DROIDLESS_ALLOW_ELEVATED = $null } "-Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 1
    Assert-Said 'install.ps1: this terminal is elevated ("as administrator"), and what it installs may be another user''s: use one that is not, or set DROIDLESS_ALLOW_ELEVATED=1 where there is no other (a CI runner)'
    Assert-That (-not [IO.Directory]::Exists($prefix)) "the prefix was written: $(Get-Tree $prefix)"
}

function Install_Warns_WhenAnotherDroidlessComesFirstOnPath {
    # Arrange
    Use-RealPath
    New-Release '1.2.3'
    $other = Join-Parts $t 'other'
    Write-File (Join-Parts $other 'droidless.exe') "another droidless`n"
    $prefix = Join-Parts $t 'p'
    $bin = Join-Parts $prefix 'bin'
    # Act
    Invoke-Installer @{ Path = "$other;$env:Path" } "-Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 0
    Assert-Said "install.ps1: warning: $(Join-Parts $other 'droidless.exe') comes first on your Path, so `"droidless`" runs it, not $(Join-Parts $bin 'droidless.exe')"
    Assert-Said "remove it, or put $bin before its directory on Path"
    Assert-That ((Read-Text (Join-Parts $other 'droidless.exe')) -ceq "another droidless`n") 'the other droidless.exe was changed'
    Assert-That ((Read-Text (Join-Parts $bin 'droidless.exe')) -ceq "droidless 1.2.3 stub`n") 'bin\droidless.exe is not the release''s'
}

function Install_Works_WhenThePrefixHoldsASpaceAndANonAsciiLetter {
    # Arrange
    Use-RealPath
    New-Release '1.2.3'
    $prefix = Join-Parts $t "Prog ram $([char]0x00E4)" 'droidless'
    $bin = Join-Parts $prefix 'bin'
    Set-UserPath (New-PathValue $keep)
    # Act
    Invoke-Installer @{} "-Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 0
    Assert-That ((Read-Text (Join-Parts $bin 'droidless.exe')) -ceq "droidless 1.2.3 stub`n") "no droidless.exe in $bin"
    Assert-That ((Read-Text (Join-Parts $prefix 'share' 'droidless' 'VERSION')) -ceq "1.2.3`n") 'share\droidless\VERSION is not 1.2.3'
    $path = Get-UserPath
    Assert-That ($path.Value -ceq "$keep;$bin") "the user's Path is $(Format-UserPath $path), not '$keep;$bin'"
}

function Uninstall_KeepsTheDataDirectory_WhenTheProgramIsRemoved {
    # Arrange
    Use-RealPath
    New-Release '1.2.3'
    $data = Join-Parts $t 'local' 'droidless'
    Write-File (Join-Parts $data 'vault' 'x') "sealed`n"
    $before = Get-Tree $data
    $prefix = Join-Parts $t 'local' 'Programs' 'droidless'
    Set-UserPath (New-PathValue $keep)
    Invoke-Installer @{} ''
    $installCode = $code
    $installed = [IO.File]::Exists((Join-Parts $prefix 'bin' 'droidless.exe'))
    $installSaid = $said
    # Act
    Invoke-Installer @{ DROIDLESS_UNINSTALL = '1' } ''
    # Assert
    Assert-Exit 0 $installCode $installSaid
    Assert-That $installed "the default prefix is not ${prefix}: $(Get-OneLine $installSaid)"
    Assert-Exit 0
    Assert-That ((Get-Tree $data) -ceq $before) "the data directory changed: $(Get-Tree $data)"
    Assert-That (-not [IO.Directory]::Exists($prefix)) "the prefix is still there: $(Get-Tree $prefix)"
    $path = Get-UserPath
    Assert-That ($path.Value -ceq $keep) "the user's Path is $(Format-UserPath $path), not '$keep'"
}

function Uninstall_KeepsOtherFiles_WhenThePrefixHoldsThem {
    # Arrange
    Use-RealPath
    New-Release '1.2.3'
    $prefix = Join-Parts $t 'custom'
    Write-File (Join-Parts $prefix 'notes.txt') "mine`n"
    Write-File (Join-Parts $prefix 'bin' 'other.exe') "other`n"
    Write-File (Join-Parts $prefix 'share' 'other.txt') "mine too`n"
    Set-UserPath (New-PathValue $keep)
    Invoke-Installer @{} "-Prefix $(Format-Quoted $prefix)"
    $installCode = $code
    $installSaid = $said
    # Act
    Invoke-Installer @{ DROIDLESS_PREFIX = $prefix } '-Uninstall'
    # Assert
    Assert-Exit 0 $installCode $installSaid
    Assert-Exit 0
    Assert-That ((Read-Text (Join-Parts $prefix 'notes.txt')) -ceq "mine`n") 'notes.txt was changed'
    Assert-That ((Read-Text (Join-Parts $prefix 'bin' 'other.exe')) -ceq "other`n") 'bin\other.exe was changed'
    Assert-That ((Read-Text (Join-Parts $prefix 'share' 'other.txt')) -ceq "mine too`n") 'share\other.txt was changed'
    Assert-That (-not [IO.File]::Exists((Join-Parts $prefix 'bin' 'droidless.exe'))) 'bin\droidless.exe is still there'
    Assert-That (-not [IO.Directory]::Exists((Join-Parts $prefix 'share' 'droidless'))) "share\droidless is still there: $(Get-Tree (Join-Parts $prefix 'share' 'droidless'))"
    $path = Get-UserPath
    Assert-That ($path.Value -ceq $keep) "the user's Path is $(Format-UserPath $path), not '$keep'"
}

function Install_Refuses_WhenThePrefixIsTheDataDirectory {
    # Arrange
    New-Release '1.2.3'
    $data = Join-Parts $t 'local' 'droidless'
    Write-File (Join-Parts $data 'vault' 'x') "sealed`n"
    Write-File (Join-Parts $data 'bin' 'droidless.exe') "droidless 1.0.0 stub`n"
    Write-File (Join-Parts $data 'share' 'droidless' 'VERSION') "1.0.0`n"
    $config = Join-Parts $t 'roaming' 'droidless'
    Write-File (Join-Parts $config 'config.toml') "# mine`n"
    $before = (Get-Tree $data) + (Get-Tree $config)
    $cases = @(
        @{ Prefix = $data; Arguments = '' },
        @{ Prefix = (Join-Parts $data 'tools'); Arguments = '' },
        @{ Prefix = $data.ToUpperInvariant(); Arguments = '' },
        @{ Prefix = $config; Arguments = '' },
        @{ Prefix = $data; Arguments = '-Uninstall' }
    )
    $outcomes = @()
    # Act
    foreach ($case in $cases) {
        Invoke-Installer @{} "-Prefix $(Format-Quoted $case.Prefix) $($case.Arguments)"
        $outcomes += [pscustomobject]@{ Prefix = $case.Prefix; Code = $code; Said = $said }
    }
    # Assert
    foreach ($outcome in $outcomes) {
        Assert-Exit 1 $outcome.Code $outcome.Said
        Assert-Said "install.ps1: $($outcome.Prefix) is droidless's data directory" $outcome.Said
        Assert-Said 'choose another prefix' $outcome.Said
    }
    Assert-That (((Get-Tree $data) + (Get-Tree $config)) -ceq $before) "the data directories changed: $(Get-Tree $data) $(Get-Tree $config)"
}

function Install_RefusesAnHttpBase_WhenOneIsGiven {
    # Arrange
    $prefix = Join-Parts $t 'p'
    # Act
    Invoke-Installer @{ DROIDLESS_RELEASE_BASE = 'http://127.0.0.1:9/releases' } "-Prefix $(Format-Quoted $prefix)"
    # Assert
    Assert-Exit 1
    Assert-Said 'install.ps1: the release base must start with https:// or file://, not http://127.0.0.1:9/releases'
    Assert-That (-not [IO.Directory]::Exists($prefix)) "the prefix was written: $(Get-Tree $prefix)"
}

$tests = @(
    'Install_PutsTheProgramAndAddsThePathOnce_WhenRunTwice',
    'Install_RefusesAndChangesNothing_WhenTheSumDoesNotMatch',
    'Install_PutsThePreviousFilesBack_WhenAMoveFails',
    'Install_Refuses_WhenElevatedWithoutAllowElevated',
    'Install_Warns_WhenAnotherDroidlessComesFirstOnPath',
    'Install_Works_WhenThePrefixHoldsASpaceAndANonAsciiLetter',
    'Uninstall_KeepsTheDataDirectory_WhenTheProgramIsRemoved',
    'Uninstall_KeepsOtherFiles_WhenThePrefixHoldsThem',
    'Install_Refuses_WhenThePrefixIsTheDataDirectory',
    'Install_RefusesAnHttpBase_WhenOneIsGiven'
)
Write-Host "install.ps1 runs under $shell, PowerShell $($PSVersionTable.PSVersion)"
$root = Join-Parts ([IO.Path]::GetTempPath()) ('droidless-install-test.' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
$failed = 0
try {
    foreach ($name in $tests) {
        if ($name -cnotmatch '^[A-Z][A-Za-z]*_[A-Z][A-Za-z]*_When[A-Z][A-Za-z]*$') {
            Write-Host "FAIL ${name}: the name does not read Verb_Outcome_WhenCondition"
            $failed = 1
            continue
        }
        $t = Join-Parts $root $name
        [void][IO.Directory]::CreateDirectory($t)
        $skipped = ''
        $pathSaved = $false
        try {
            & $name
            Write-Host "ok $name"
        } catch {
            if ($skipped) {
                Write-Host "skip ${name}: $skipped"
            } else {
                Write-Host "FAIL ${name}: $($_.Exception.Message)"
                $failed = 1
            }
        } finally {
            if ($pathSaved) { Set-UserPath $savedPath }
        }
    }
} finally {
    [IO.Directory]::Delete($root, $true)
}
exit $failed
