# Which systems droidless runs on

droidless runs its account commands on Linux, macOS and Windows. What differs is the build, because
Google ships Android's build tools for Linux x86-64 and macOS only.

| System | Account commands, `check`, `inspect`, `upload` | `sign` | Native build (`setup --download`, `build`, `run`) | `--docker` |
|---|---|---|---|---|
| Linux x86-64 | yes | yes | yes | yes |
| Linux arm64 | yes | yes | no: Google ships no build-tools | yes, with amd64 emulation |
| macOS, Intel and Apple silicon | yes | yes | yes | yes |
| Windows | yes | yes | no: run it in WSL or on a Mac | no: refused |

## The release archives

A release has five archives, one for each system it supports. [Install](install.md) picks yours.

| Archive | System | Floor |
|---|---|---|
| `droidless-<version>-linux-x86_64.tar.gz` | Linux, x86-64 | Static (musl): needs no particular C library |
| `droidless-<version>-linux-arm64.tar.gz` | Linux, arm64 | Static (musl): needs no particular C library |
| `droidless-<version>-macos-x86_64.tar.gz` | macOS on Intel | macOS 10.12 |
| `droidless-<version>-macos-arm64.tar.gz` | macOS on Apple silicon | macOS 11.0 |
| `droidless-<version>-windows-x86_64.zip` | Windows, x64 | Windows 10 version 1809 (build 17763) or later; needs no Visual C++ runtime |

There is no native Windows ARM64 archive. On Windows 11 on ARM (build 22000 or later),
`install.ps1` installs the x64 program, which Windows runs under emulation. Windows 10 on ARM64 is
refused.

What the installed program can do on each system is the table above and below. The archive
only decides where droidless runs, not what it can build.

What is refused says why and what to do:

```text
[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac
[sdk] Google ships no Android build-tools for Linux arm64 — use --docker, or build on x86_64 or macOS
[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker
```

On a system that cannot build, build elsewhere, copy `.droidless/build/check/` (or the bundle, for
`droidless run --from check --bundle <file>`), and run the later stages there. See
[build](build.md#in-ci).

## Docker runs amd64 everywhere

The Android SDK's Linux tools are x86-64 programs, so every droidless container, the build and the
signing alike, is `linux/amd64`, on any host. On an arm64 host the container's programs run under
emulation. See [docker](docker.md) for what `--docker` does.

- **Apple silicon.** Docker Desktop and colima emulate amd64 and need nothing from you, but a
  build is slower than on a machine of the same speed that is x86-64, and the sign container, which
  starts a JDK three times, takes noticeably longer. `setup --docker --download` runs
  `sdkmanager` under emulation too. **The native build on a Mac is the recommended one**: install
  an SDK and a JDK once with [`setup --download`](setup.md#--download), and `droidless run` is
  faster and needs no Docker. Use `--docker` there when you want no SDK on the machine.
- **Linux arm64.** The kernel needs amd64 emulation (binfmt) before Docker can run an amd64 image.
  Docker Engine does not install it by itself, and `tonistiigi/binfmt --install` does not survive
  a reboot. So every `--docker` command (`setup`, `build`, `sign`, `run`) first runs `true` in the
  pinned base of droidless's image, before it builds an image or runs a container. Docker pulls
  that base the first time, as the image build would; under `--dry-run` and in the report of
  `setup --docker` alone nothing is pulled, and without the base the check says nothing. When
  `true` fails with `exec format error`, droidless says so:

  ```text
  [run] this system's docker cannot run linux/amd64 programs (exec format error) — install amd64 emulation for docker with binfmt (docker run --privileged --rm tonistiigi/binfmt --install amd64), then run it again
  ```

  (exit 2). Installing it is your step: it runs a privileged container, which droidless does not
  start for you. droidless cannot build natively here, so `--docker` is the way, and `check`,
  `sign` and `upload` also work natively.
- **Linux x86-64.** Containers run natively and fast.
- **Windows.** `--docker` is refused; run droidless in WSL, where it is a Linux system.

## Not yet

A Linux arm64 SDK pack, when Google ships the tools, would make emulation unnecessary.
