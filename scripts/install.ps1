# Installs droidless on Windows from a GitHub release (M10 D10), for the user who runs it, with
# Windows PowerShell 5.1 or PowerShell 7:
#   irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex
#   install.ps1 [-Version <x.y.z>] [-Prefix <dir>] [-Uninstall]
# DROIDLESS_VERSION           the release, x.y.z, vx.y.z or x.y.z-<pre-release> (default: the latest)
# DROIDLESS_PREFIX            where to install (default %LOCALAPPDATA%\Programs\droidless)
# DROIDLESS_UNINSTALL=1       removes what it installed, as -Uninstall does
# DROIDLESS_ALLOW_ELEVATED=1  goes on in an elevated terminal, where there is no other (a CI runner)
# DROIDLESS_RELEASE_BASE      where releases live (default https://github.com/fmsouza/droidless/releases);
#                             https:// (every redirect https:// too) or file:// (Copy-Item) only
# It owns <prefix>\bin\droidless.exe, <prefix>\share\droidless\VERSION and
# <prefix>\share\droidless\licenses\ and nothing else, and adds <prefix>\bin once to the user's Path
# in HKCU\Environment and to this session's. droidless's own data, in %LOCALAPPDATA%\droidless and
# %APPDATA%\droidless, is never touched, and a prefix in either is refused. The zip is checked
# against the release's SHA256SUMS before anything is replaced, and a failure or Ctrl+C before the
# last step puts the previous files back. Needs no administrator. Windows 10 1809 or later on x64,
# or Windows 11 on ARM64, whose emulation runs the x64 program.
# This file is ASCII only: Windows PowerShell 5.1 reads a file without a BOM as ANSI, so any other
# character is built at run time ([char]0x2014).
param([string]$Version = '', [string]$Prefix = '', [switch]$Uninstall)

function Install-Droidless([string]$Version, [string]$Prefix, [bool]$Uninstall) {
    if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') {
        throw "install.ps1: this PowerShell runs in $($ExecutionContext.SessionState.LanguageMode), where it cannot install anything: use one in FullLanguage, or unpack the release's zip by hand"
    }
    Set-StrictMode -Version 2
    $ErrorActionPreference = 'Stop'
    $dash = [char]0x2014

    function Stop-Install([string]$why) { throw "install.ps1: $why" }

    # The full path, from this session's location, without a trailing separator.
    function Get-FullPath([string]$path) {
        try {
            $full = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path))
        } catch { Stop-Install "$path is not a path: $($_.Exception.Message)" }
        $root = [IO.Path]::GetPathRoot($full)
        while ($full.Length -gt $root.Length -and ($full.EndsWith('\') -or $full.EndsWith('/'))) { $full = $full.Substring(0, $full.Length - 1) }
        return $full
    }

    $base = 'https://github.com/fmsouza/droidless/releases'
    if ($env:DROIDLESS_RELEASE_BASE) { $base = "$env:DROIDLESS_RELEASE_BASE" }
    if (-not $Version) { $Version = "$env:DROIDLESS_VERSION" }
    if (-not $Prefix) { $Prefix = "$env:DROIDLESS_PREFIX" }
    if ($env:DROIDLESS_UNINSTALL -eq '1') { $Uninstall = $true }

    if (-not $Uninstall) {
        if ($base -cnotmatch '^(https|file)://') { Stop-Install "the release base must start with https:// or file://, not $base" }
        $base = $base.TrimEnd('/')
        $Version = $Version -creplace '^v', ''
        # Checked before it becomes part of a URL and a path.
        if ($Version -and $Version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?\z') {
            Stop-Install "'$Version' is not a version: x.y.z, vx.y.z or x.y.z-<pre-release>"
        }
    }
    if (-not $Prefix) {
        $local = [Environment]::GetEnvironmentVariable('LOCALAPPDATA')
        if (-not $local) { Stop-Install 'LOCALAPPDATA is unset: set DROIDLESS_PREFIX or pass -Prefix' }
        $Prefix = [IO.Path]::Combine($local, 'Programs', 'droidless')
    }
    $Prefix = Get-FullPath $Prefix
    # droidless keeps its vault there (crates/droidless-core/src/dirs.rs); an install or an
    # uninstall must never write or remove anything in it.
    foreach ($variable in 'LOCALAPPDATA', 'APPDATA') {
        $at = [Environment]::GetEnvironmentVariable($variable)
        if (-not $at) { continue }
        $theirs = Get-FullPath ([IO.Path]::Combine($at, 'droidless'))
        if ([string]::Equals($Prefix, $theirs, [StringComparison]::OrdinalIgnoreCase) -or
            $Prefix.StartsWith($theirs + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            Stop-Install "$Prefix is droidless's data directory $dash choose another prefix"
        }
    }

    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { Stop-Install 'this is for Windows: install.sh installs droidless on Linux and macOS' }
    $build = [Environment]::OSVersion.Version.Build
    if ($build -lt 17763) { Stop-Install "droidless needs Windows 10 1809 (build 17763) or later; this is build $build" }
    # A 32-bit PowerShell says x86; the machine's architecture is in the other variable then.
    $machine = [Environment]::GetEnvironmentVariable('PROCESSOR_ARCHITEW6432')
    if (-not $machine) { $machine = [Environment]::GetEnvironmentVariable('PROCESSOR_ARCHITECTURE') }
    if ($machine -ne 'AMD64' -and $machine -ne 'ARM64') { Stop-Install "unsupported architecture ${machine}: droidless releases are for x64 Windows" }
    if ($machine -eq 'ARM64' -and $build -lt 22000) { Stop-Install "droidless is an x64 program, which Windows on ARM runs from Windows 11 (build 22000) on; this is build $build" }
    $principal = New-Object Security.Principal.WindowsPrincipal ([Security.Principal.WindowsIdentity]::GetCurrent())
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) -and $env:DROIDLESS_ALLOW_ELEVATED -ne '1') {
        Stop-Install 'this terminal is elevated ("as administrator"), and what it installs may be another user''s: use one that is not, or set DROIDLESS_ALLOW_ELEVATED=1 where there is no other (a CI runner)'
    }

    $bin = [IO.Path]::Combine($Prefix, 'bin')
    $exe = [IO.Path]::Combine($bin, 'droidless.exe')
    $share = [IO.Path]::Combine($Prefix, 'share')
    $own = [IO.Path]::Combine($share, 'droidless')

    function Test-Entry([string]$path) { return [IO.File]::Exists($path) -or [IO.Directory]::Exists($path) }
    function Test-Link([string]$path) { return ([int][IO.File]::GetAttributes($path) -band [int][IO.FileAttributes]::ReparsePoint) -ne 0 }
    # A file, or a directory with all it holds; a link is removed, never followed.
    function Remove-Owned([string]$path) {
        if ([IO.Directory]::Exists($path)) {
            if (Test-Link $path) { [IO.Directory]::Delete($path) } else { [IO.Directory]::Delete($path, $true) }
        } elseif ([IO.File]::Exists($path)) {
            [IO.File]::Delete($path)
        }
    }
    function Move-Entry([string]$from, [string]$to) {
        if ([IO.Directory]::Exists($from)) { [IO.Directory]::Move($from, $to) } else { [IO.File]::Move($from, $to) }
    }
    # Each directory of <paths>, in order, removed only if it is empty.
    function Remove-IfEmpty([string[]]$paths) {
        foreach ($path in $paths) {
            if ([IO.Directory]::Exists($path) -and @([IO.Directory]::GetFileSystemEntries($path)).Count -eq 0) {
                try { [IO.Directory]::Delete($path) } catch { Write-Verbose "kept ${path}: $($_.Exception.Message)" }
            }
        }
    }
    # Whether an entry of a Path names <prefix>\bin, whatever its case, quotes, variables or trailing
    # separator.
    function Test-Bin([string]$entry) {
        $entry = [Environment]::ExpandEnvironmentVariables($entry).Trim().Trim('"')
        if (-not $entry -or -not [IO.Path]::IsPathRooted($entry)) { return $false }
        try { $entry = [IO.Path]::GetFullPath($entry) } catch { return $false }
        return [string]::Equals($entry.TrimEnd('\', '/'), $bin, [StringComparison]::OrdinalIgnoreCase)
    }
    # Adds <prefix>\bin to the user's Path once (or, with $false, removes it), as the value is
    # stored: %VARIABLES% are kept unexpanded, and it is written as REG_EXPAND_SZ. $true when it
    # changed the value.
    function Set-UserPath([bool]$present) {
        $what = if ($present) { 'add' } else { 'remove' }
        if ($bin -match '[;%"]') {
            Write-Host "$bin holds ';', '%' or '`"', which a Path cannot hold as they are: $what it in your Path yourself"
            return $false
        }
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
        try {
            $value = ''
            if (@($key.GetValueNames()) -contains 'Path') {
                $kind = $key.GetValueKind('Path')
                if ($kind -ne [Microsoft.Win32.RegistryValueKind]::ExpandString -and $kind -ne [Microsoft.Win32.RegistryValueKind]::String) {
                    Write-Host "your Path in HKCU\Environment is $kind, not text, so it was left as it is: $what $bin yourself"
                    return $false
                }
                $value = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            }
            $entries = @($value -split ';')
            $others = @($entries | Where-Object { -not (Test-Bin $_) })
            if (($others.Count -ne $entries.Count) -eq $present) { return $false }
            if ($present) {
                $new = $value.TrimEnd(';')
                $new = if ($new) { "$new;$bin" } else { $bin }
            } else {
                $new = $others -join ';'
            }
            $key.SetValue('Path', $new, [Microsoft.Win32.RegistryValueKind]::ExpandString)
        } finally { $key.Close() }
        # Tells the programs that run, Explorer among them, that the environment changed: setting a
        # user variable broadcasts that, and removing one that is not there changes nothing else.
        [Environment]::SetEnvironmentVariable('DROIDLESS_INSTALL_NOTICE', $null, 'User')
        return $true
    }

    if ($Uninstall) {
        $versionFile = [IO.Path]::Combine($own, 'VERSION')
        $licenses = [IO.Path]::Combine($own, 'licenses')
        foreach ($path in $exe, $versionFile) {
            if ([IO.Directory]::Exists($path)) { Stop-Install "$path is a directory, which install.ps1 does not make: nothing was removed" }
        }
        $there = (Test-Entry $exe) -or (Test-Entry $versionFile) -or (Test-Entry $licenses)
        # The program first: while it runs, it cannot be removed, and then nothing is.
        foreach ($path in $exe, $versionFile, $licenses) {
            try { Remove-Owned $path } catch { Stop-Install "could not remove ${path}: $($_.Exception.Message) End the droidless that runs, and try again." }
        }
        Remove-IfEmpty @($own, $share, $bin, $Prefix)
        if ($there) { Write-Host "droidless was removed from $Prefix" } else { Write-Host "there was no droidless in $Prefix" }
        if (Set-UserPath $false) { Write-Host "and $bin from your Path" }
        $env:Path = @("$env:Path" -split ';' | Where-Object { -not (Test-Bin $_) }) -join ';'
        Write-Host 'droidless''s own data, in %LOCALAPPDATA%\droidless and %APPDATA%\droidless, was kept: delete it yourself if you want it gone'
        return
    }

    # <url> saved as <path>: $false when it is not there. An https:// URL is fetched one hop at a
    # time, and every redirect must stay https://.
    function Save-Url([string]$url, [string]$path) {
        if ($url -cmatch '^file://') {
            $from = ([Uri]$url).LocalPath
            if (-not [IO.File]::Exists($from)) { return $false }
            Copy-Item -LiteralPath $from -Destination $path -Force
            return $true
        }
        $hop = $url
        for ($i = 0; $i -lt 10; $i++) {
            $uri = [Uri]$hop
            if ($uri.Scheme -cne 'https') { Stop-Install "$url was redirected to $hop, which is not https://; nothing was installed" }
            $request = [Net.WebRequest]::Create($uri)
            $request.AllowAutoRedirect = $false
            $request.UserAgent = 'droidless-install'
            $request.Timeout = 60000
            $request.ReadWriteTimeout = 60000
            # A status that is not 2xx may come as an exception holding the response.
            try { $response = $request.GetResponse() } catch {
                $inner = $_.Exception
                while ($inner -and $inner -isnot [Net.WebException]) { $inner = $inner.InnerException }
                if (-not $inner -or -not $inner.Response) { return $false }
                $response = $inner.Response
            }
            $status = [int]$response.StatusCode
            if ($status -ge 300 -and $status -lt 400) {
                $next = $response.Headers['Location']
                $response.Close()
                if (-not $next) { return $false }
                $hop = (New-Object Uri $uri, $next).AbsoluteUri
                continue
            }
            if ($status -ge 300) {
                $response.Close()
                return $false
            }
            try {
                $in = $response.GetResponseStream()
                $out = [IO.File]::Create($path)
                try { $in.CopyTo($out) } finally { $out.Close() }
            } finally { $response.Close() }
            return $true
        }
        Stop-Install "$url was redirected more than ten times"
    }
    # The sum SHA256SUMS at <path> lists for <name>, or ''.
    function Get-Sum([string]$path, [string]$name) {
        foreach ($line in [IO.File]::ReadAllLines($path)) {
            if ($line -cmatch '^([0-9a-f]{64}) [ *](.+)$' -and $Matches[2] -ceq $name) { return $Matches[1] }
        }
        return ''
    }
    # Whether <rel>, a name below the zip's top directory, is one Windows keeps as it is: parts
    # split by '/', none empty, '.' or '..', none with a drive, a backslash or a character Windows
    # refuses, none ending in a dot or a space.
    function Test-EntryName([string]$rel) {
        foreach ($part in $rel.Split('/')) {
            if ($part -eq '' -or $part -match '[\x00-\x1f\\:*?"<>|]' -or $part -match '[. ]$') { return $false }
        }
        return $true
    }

    Add-Type -AssemblyName System.IO.Compression
    $tmp = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'droidless-install.' + [Guid]::NewGuid().ToString('N'))
    $stage = ''
    $previous = ''
    # The swap's moves, each { From; To }, undone in reverse unless it finished.
    $moves = New-Object System.Collections.ArrayList
    $made = New-Object System.Collections.ArrayList
    $done = $false
    $kept = $false
    $protocol = [Net.ServicePointManager]::SecurityProtocol
    try {
        # Windows PowerShell 5.1 may offer TLS 1.0 and nothing newer; PowerShell 7 asks Windows.
        if ($PSVersionTable.PSVersion.Major -lt 6) { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 }
        [void][IO.Directory]::CreateDirectory($tmp)
        $sums = [IO.Path]::Combine($tmp, 'SHA256SUMS')
        if (-not $Version) {
            $dl = "$base/latest/download"
            if (-not (Save-Url "$dl/SHA256SUMS" $sums)) { Stop-Install "could not download $dl/SHA256SUMS" }
            foreach ($line in [IO.File]::ReadAllLines($sums)) {
                if ($line -cmatch '^[0-9a-f]{64} [ *]droidless-([0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?)-windows-x86_64\.zip$') {
                    $Version = $Matches[1]
                    break
                }
            }
            if (-not $Version) { Stop-Install 'the latest release lists no windows x86_64 archive' }
        }
        # Pinned from here on: a release published meanwhile must not mix its files with these sums.
        $dl = "$base/download/v$Version"
        if (-not (Save-Url "$dl/SHA256SUMS" $sums)) { Stop-Install "could not download $dl/SHA256SUMS" }
        $top = "droidless-$Version-windows-x86_64"
        $name = "$top.zip"
        $want = Get-Sum $sums $name
        if (-not $want) { Stop-Install "SHA256SUMS does not list $name" }
        Write-Host "downloading $name"
        $zip = [IO.Path]::Combine($tmp, $name)
        if (-not (Save-Url "$dl/$name" $zip)) { Stop-Install "could not download $dl/$name" }

        # What was checked is what is unpacked: nobody may write the file meanwhile.
        $stream = [IO.FileStream]::new($zip, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
        try {
            $sha = [Security.Cryptography.SHA256]::Create()
            $got = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
            if ($got -cne $want) { Stop-Install "sha256 mismatch for $name (got $got, want $want); nothing was installed" }
            $stream.Position = 0
            $archive = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Read, $true)
            try {
                # Every name is looked at before anything is written; only the three owned paths
                # are taken.
                $picked = New-Object System.Collections.ArrayList
                $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
                $has = @{ Exe = $false; Version = $false; Licenses = $false }
                foreach ($entry in $archive.Entries) {
                    $full = $entry.FullName
                    if (-not $full.StartsWith("$top/", [StringComparison]::Ordinal)) { Stop-Install "$name holds '$full', outside $top/; nothing was installed" }
                    $rel = $full.Substring($top.Length + 1)
                    $directory = $rel.EndsWith('/')
                    if ($directory) { $rel = $rel.Substring(0, $rel.Length - 1) }
                    if (-not $rel) { continue }
                    if (-not (Test-EntryName $rel) -or -not $seen.Add($rel)) { Stop-Install "$name holds '$full', which no release holds; nothing was installed" }
                    if ($rel -ceq 'bin/droidless.exe' -and -not $directory) { $has.Exe = $true }
                    elseif ($rel -ceq 'share/droidless/VERSION' -and -not $directory) { $has.Version = $true }
                    elseif (($rel -ceq 'share/droidless/licenses' -and $directory) -or $rel.StartsWith('share/droidless/licenses/', [StringComparison]::Ordinal)) { $has.Licenses = $true }
                    else { continue }
                    [void]$picked.Add([pscustomobject]@{ Entry = $entry; Rel = $rel; Directory = $directory })
                }
                if (-not ($has.Exe -and $has.Version -and $has.Licenses)) {
                    Stop-Install "$name does not hold $top/bin/droidless.exe, share/droidless/VERSION and share/droidless/licenses/"
                }

                foreach ($path in $Prefix, $bin, $share, $own) {
                    if ([IO.Directory]::Exists($path)) { continue }
                    try { [void][IO.Directory]::CreateDirectory($path) } catch { Stop-Install "could not create ${path}: $($_.Exception.Message)" }
                    [void]$made.Add($path)
                }
                if ([IO.Directory]::Exists($exe)) { Stop-Install "$exe is a directory" }
                # Beside what it replaces, on the same volume, so that each move is a rename.
                $stage = [IO.Path]::Combine($share, '.droidless-install.' + [Guid]::NewGuid().ToString('N'))
                [void][IO.Directory]::CreateDirectory($stage)
                $new = [IO.Path]::Combine($stage, 'new')
                foreach ($item in $picked) {
                    $to = [IO.Path]::Combine($new, $item.Rel.Replace('/', '\'))
                    if ($item.Directory) {
                        [void][IO.Directory]::CreateDirectory($to)
                        continue
                    }
                    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to))
                    $from = $item.Entry.Open()
                    try {
                        $out = [IO.FileStream]::new($to, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
                        try { $from.CopyTo($out) } finally { $out.Close() }
                    } finally { $from.Close() }
                }
            } finally { $archive.Dispose() }
        } finally { $stream.Close() }

        # 1. The old VERSION and licenses\ aside, the new ones in. 2. The old droidless.exe aside
        # (a program that runs may be renamed, not removed), the new one in. A failure or Ctrl+C
        # before 2 ends puts the old ones back (finally); they are removed only after it.
        $previous = [IO.Path]::Combine($stage, 'previous')
        [void][IO.Directory]::CreateDirectory($previous)
        $steps = @()
        foreach ($f in 'VERSION', 'licenses') {
            $at = [IO.Path]::Combine($own, $f)
            if (Test-Entry $at) { $steps += , @($at, [IO.Path]::Combine($previous, $f)) }
            $steps += , @([IO.Path]::Combine($new, 'share', 'droidless', $f), $at)
        }
        if (Test-Entry $exe) { $steps += , @($exe, [IO.Path]::Combine($previous, 'droidless.exe')) }
        $steps += , @([IO.Path]::Combine($new, 'bin', 'droidless.exe'), $exe)
        # Each move is recorded before it is made, so a Ctrl+C between the two cannot lose it; the
        # undo skips a move whose target is not there, one that was never made.
        foreach ($step in $steps) {
            [void]$moves.Add([pscustomobject]@{ From = $step[0]; To = $step[1] })
            try { Move-Entry $step[0] $step[1] } catch { Stop-Install "could not move $($step[0]) to $($step[1]): $($_.Exception.Message)" }
        }
        $done = $true
    } finally {
        [Net.ServicePointManager]::SecurityProtocol = $protocol
        if (-not $done) {
            for ($i = $moves.Count - 1; $i -ge 0; $i--) {
                if (-not (Test-Entry $moves[$i].To)) { continue }
                try { Move-Entry $moves[$i].To $moves[$i].From } catch { $kept = $true }
            }
        }
        if ([IO.Directory]::Exists($tmp)) { try { Remove-Owned $tmp } catch { Write-Verbose "kept $tmp" } }
        if ($kept) {
            [Console]::Error.WriteLine("install.ps1: could not put the previous droidless.exe, share\droidless\VERSION and licenses\ back; they are in $previous")
        } elseif ($stage -and [IO.Directory]::Exists($stage)) {
            try { Remove-Owned $stage } catch {
                # The previous droidless.exe, while it still runs.
                Write-Host "the previous droidless.exe still runs: once it has ended, delete $stage"
            }
        }
        # The directories a failed install created, innermost first, each only if it is empty.
        if (-not $done) {
            $created = @($made)
            [array]::Reverse($created)
            Remove-IfEmpty $created
        }
    }

    Write-Host "droidless $Version installed to $exe"
    if (Set-UserPath $true) { Write-Host "added $bin to your Path: terminals opened from now on find droidless" }
    if (-not @("$env:Path" -split ';' | Where-Object { Test-Bin $_ })) {
        $env:Path = if ("$env:Path".TrimEnd(';')) { "$env:Path".TrimEnd(';') + ';' + $bin } else { $bin }
    }
    # The first other droidless that this session finds before the installed one; the system's
    # Path comes before the user's. Nothing is removed, replaced or run.
    $other = ''
    foreach ($command in @(Get-Command -Name droidless -CommandType Application -All -ErrorAction SilentlyContinue)) {
        $path = [IO.Path]::GetFullPath($command.Path)
        if ([string]::Equals($path, $exe, [StringComparison]::OrdinalIgnoreCase)) { break }
        if (-not $other) { $other = $path }
    }
    if ($other) {
        [Console]::Error.WriteLine("install.ps1: warning: $other comes first on your Path, so `"droidless`" runs it, not $exe $dash remove it, or put $bin before its directory on Path")
    }
    Write-Host 'next: droidless --help, or https://github.com/fmsouza/droidless/blob/main/docs/get-started.md'
}

# Everything is defined above and nothing runs until here, so a truncated download runs nothing.
Install-Droidless $Version $Prefix $Uninstall.IsPresent
