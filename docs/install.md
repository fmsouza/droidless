# Install droidless

droidless is one program. It has an installer for Linux and macOS (`install.sh`) and one for
Windows (`install.ps1`). Both download a release from GitHub, check it against the release's
`SHA256SUMS`, and install it for you alone. Neither needs administrator rights.

**The first release waits on the maintainer.** Until it is out, there is nothing for the
installers to download: [build droidless from source](#build-from-source).

## Build from source

You need git, [rustup](https://rustup.rs), which installs the Rust that the checkout's
`rust-toolchain.toml` pins, and a C compiler for the `ring` crate: the Xcode Command Line Tools on
macOS, gcc or clang on Linux, and the Visual Studio Build Tools with the C++ workload (MSVC) on
Windows.

```bash
git clone https://github.com/fmsouza/droidless
cd droidless
cargo install --path crates/droidless-cli --locked
```

That puts `droidless` in `~/.cargo/bin` (`%USERPROFILE%\.cargo\bin` on Windows). A program built
this way says its version is `0.0.0`. Once a release exists, this section goes.

## Linux and macOS

```bash
curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh
```

To pass an option, use `sh -s --`:

```bash
curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh -s -- --prefix "$HOME/tools"
```

| Setting | What it does |
|---|---|
| `--prefix <dir>`, or `DROIDLESS_PREFIX` | Where to install. The default is `$HOME/.local`. |
| `DROIDLESS_VERSION` | The release to install: `x.y.z`, `vx.y.z`, or a pre-release such as `x.y.z-rc.1`. The default is the latest release. |
| `DROIDLESS_RELEASE_BASE` | Where releases are fetched from. The default is `https://github.com/fmsouza/droidless/releases`. It must start with `https://` or `file://`. |

```bash
curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | DROIDLESS_VERSION=0.2.0 sh
```

(`0.2.0` is an example, not a release.)

### What it needs

- `curl`, or GNU `wget`. An `https://` release base is refused when the only `wget` is BusyBox's,
  because it cannot be held to `https://`. GNU `wget` runs with `-S`, `--tries=1` and
  `--no-config`; if any redirect it was sent through is not `https://`, the installer deletes
  the file and refuses.
- `sha256sum` or `shasum`, `tar` and `mktemp`.
- Linux on x86-64 or arm64 (the program is static, so it needs no particular C library), or macOS
  on Intel or Apple silicon. See [the systems](systems.md#the-release-archives).

### What it writes

It owns three paths and touches nothing else:

| Path | What |
|---|---|
| `<prefix>/bin/droidless` | The program. |
| `<prefix>/share/droidless/VERSION` | The version, and a newline. |
| `<prefix>/share/droidless/licenses/` | The licences of everything in the program. |

With the default prefix, `~/.local/share/droidless/` is also droidless's own data directory (the
vault, a downloaded SDK). The installer puts its two files there and never touches the rest.

It checks the archive's sum before it replaces anything. A failure, or Ctrl+C, before the last
step puts the previous files back. Run it again to upgrade or to repair.

On macOS, running it as root (`sudo`) is refused when the prefix is the default and `$HOME` is
another user's: `sudo` keeps your `HOME`, and root's files would land in it. It needs no `sudo`.

### The PATH line

If `<prefix>/bin` is not on your `PATH`, the installer prints the line to add and the profile to
put it in, such as:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

It never edits a profile itself.

### Another copy of droidless

If a different `droidless` comes first on your `PATH` (a `cargo install`, say), the installer says
which file, and how to put `<prefix>/bin` first. It never removes, replaces or runs the other
copy. It still exits 0, so check with `command -v droidless`.

## Windows

In Windows PowerShell 5.1 or PowerShell 7, as a normal user:

```powershell
irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex
```

Windows PowerShell 5.1 may offer only old TLS versions, and GitHub refuses them. Switch on TLS 1.2
for the session first:

```powershell
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex
```

The script sets TLS 1.2 for its own downloads on 5.1, and puts the setting back when it ends.

With `iex`, give options as environment variables:

```powershell
$env:DROIDLESS_VERSION = '0.2.0'; irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex
```

| Setting | What it does |
|---|---|
| `-Prefix <dir>`, or `DROIDLESS_PREFIX` | Where to install. The default is `%LOCALAPPDATA%\Programs\droidless`. |
| `-Version <x.y.z>`, or `DROIDLESS_VERSION` | The release to install. The default is the latest. |
| `-Uninstall`, or `DROIDLESS_UNINSTALL=1` | [Removes it](uninstall.md#windows). |
| `DROIDLESS_RELEASE_BASE` | As for `install.sh`: `https://` (every redirect `https://` too) or `file://`. |
| `DROIDLESS_ALLOW_ELEVATED=1` | Goes on in an elevated terminal. See below. |

It needs Windows 10 version 1809 (build 17763) or later on x64, or Windows 11 on ARM64, which runs
the x64 program under emulation. It refuses a PowerShell in `ConstrainedLanguage` mode.

It owns `<prefix>\bin\droidless.exe`, `<prefix>\share\droidless\VERSION` and
`<prefix>\share\droidless\licenses\`. It adds `<prefix>\bin` to your user `Path`, once, and to the
current session, so a new terminal finds `droidless`. droidless's own data, in
`%LOCALAPPDATA%\droidless` and `%APPDATA%\droidless`, is never touched, and a prefix inside either
is refused.

It refuses an elevated terminal ("run as administrator"), because what it installs may be another
user's. Where the only user is an administrator, such as a CI runner, set
`DROIDLESS_ALLOW_ELEVATED=1`.

If another `droidless.exe` comes first on your `Path`, it names it in a warning and leaves it
alone.

## Install by hand from an archive

Download the archive for your system, and `SHA256SUMS`, from the
[Releases page](https://github.com/fmsouza/droidless/releases). The names are
`droidless-<version>-<os>-<arch>.tar.gz` for `linux-x86_64`, `linux-arm64`, `macos-x86_64` and
`macos-arm64`, and `droidless-<version>-windows-x86_64.zip`.

Check the sum. On Linux and macOS:

```bash
grep ' droidless-0.2.0-linux-x86_64.tar.gz$' SHA256SUMS | shasum -a 256 -c
```

(`sha256sum -c` does the same on Linux. `0.2.0` is an example.) On Windows:

```powershell
(Get-FileHash .\droidless-0.2.0-windows-x86_64.zip -Algorithm SHA256).Hash.ToLower()
Select-String 'windows-x86_64.zip' .\SHA256SUMS
```

The two hashes must be the same. Then check where the release came from; see
[verifying a release](security.md#verifying-a-release):

```bash
gh attestation verify droidless-0.2.0-linux-x86_64.tar.gz --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml
```

Unpack it. The archive holds one directory, with `bin/droidless` (`bin\droidless.exe` in the zip),
the two licence files, `README.md` and `share/droidless/`. Copy `bin/droidless` somewhere on your
`PATH`.

### A download made by a browser

`curl` and the installers leave no mark on what they fetch. A browser does, and the system warns
about the program.

- **macOS.** The browser's download is quarantined. Remove the mark from the unpacked program:

  ```bash
  xattr -d com.apple.quarantine droidless
  ```

  The program carries an ad hoc signature, not a Developer ID: see
  [unsigned binaries](security.md#unsigned-binaries).
- **Windows.** The zip carries the Mark of the Web, and SmartScreen may warn. Unblock the zip
  before you unpack it:

  ```powershell
  Unblock-File .\droidless-0.2.0-windows-x86_64.zip
  ```

## After installing

```bash
droidless --version
```

Then [get started](get-started.md): from nothing to a first command against your Play developer
account. To remove droidless, see [uninstall](uninstall.md).
