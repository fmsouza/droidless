# Building and signing in Docker (`--docker`)

With `--docker`, the build runs in a container, and so does the signing. Your machine needs Docker
and nothing else: no Android SDK and no JDK, and for a [React Native](react-native.md),
[Tauri](tauri.md) or [Rust](cargo.md) project no Node.js or Rust either. droidless makes two things
in Docker for this, and keeps them there:

- **an image**: a JDK and nothing of Google's SDK, made on your machine on demand, and on top of it
  a **kit** with the tools a project type needs ([below](#the-kits));
- **an SDK pack**: a Docker volume that holds a Linux Android SDK, filled after you accept Google's
  licences, and mounted read-only into the build.

```bash
droidless setup --docker --image-only      # make the image; CI uses this
droidless setup --docker --download        # fill the SDK pack from Google
droidless setup --docker --sdk ~/linux-sdk # or copy a Linux SDK into it
droidless setup --docker                   # report: Docker, the image and the pack
droidless run --docker                     # prepare, build, check, sign, upload
droidless prepare --docker                 # the type's prepare steps, in the kit
droidless build --docker
droidless sign --docker
droidless clean --all                      # also removes the images and volumes
```

Native builds ([setup](setup.md), [build](build.md)) are unchanged and need no Docker. Use
`--docker` when you do not want an SDK and a JDK on the machine, or when the machine is a Linux
arm64 one, where Google ships no build-tools.

`--docker` works on Linux and macOS. On Windows it is refused before anything is read:

```text
[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker
```

(exit 2). A missing `docker` or a daemon that does not answer `docker version` within 15 seconds is

```text
[run] docker is not running — start Docker Desktop or colima, then run it again
```

(exit 2). `--docker` conflicts with `--jdk` wherever both exist, and with `--sdk` on `build`, `sign`
and `run`; on `setup`, `--sdk` means a Linux SDK to copy in (below). Those are `[usage]` (exit 64).
See [systems](systems.md) for the machines this runs on.

## The image

droidless's image is Eclipse Temurin's JDK on Ubuntu 24.04 (`eclipse-temurin:<major>-jdk-noble`,
pinned by digest in [`crates/droidless-core/versions.env`](setup.md#the-pins)) and an empty
directory for Gradle's cache.
The Dockerfile is in the program; it is built on your machine with the Dockerfile on standard input
and no build context, and droidless never publishes or pulls it.

- **The JDK.** `jdk:` of `droidless.yml` picks it in Docker mode: `17` (the default) or `21`. Any
  other value is `[config] jdk: 19 has no droidless image — use 17 or 21, or name your own image:`
  (exit 10). Natively, `jdk:` is the oldest JDK accepted; in Docker it names the image's JDK. The
  sign container, which needs only `keytool` and `jarsigner`, runs the JDK 17 image, or the JDK 21
  one when `jdk:` is above 17, so a project built with its own `image:` and a newer `jdk:` still
  signs.
- **The tag.** `droidless:<version>-jdk<major>-<12 hex>`, the digits being a hash of the Dockerfile
  and the base pin, so a droidless with another recipe never trusts an image it did not make. The
  image carries the same digits as a label (`io.github.fmsouza.droidless.recipe`), which is checked
  before a tag is trusted. A tag that is absent, or whose label differs, is built:
  `Building the droidless image (JDK 17) once…`. This narrows the design's `droidless:<version>`:
  the workspace version is not yet a real release, and a bare version could mean a stale image.
- **When it is made.** `setup --docker --image-only` makes it and stops. `build`, `sign` and `run`
  make it when it is not there. `setup --docker` alone never builds or pulls anything.
- **The platform.** Every container is `linux/amd64`, on any host (see [systems](systems.md)).

```json
{ "image": "droidless:0.0.0-jdk17-3f2a9c1b7d40", "kit": null, "jdk": 17, "built": true, "dryRun": false }
```

(`setup --docker --image-only`; `--dry-run` says `Would build the droidless image …` and builds
nothing.) `kit` is `null` for the base image, which a `gradle` project uses, and `"node"`,
`"rust"` or `"node-rust"` for the kit of the project's `type:` (below). `--image-only` makes the
image of the project it is run in: the base for a `gradle` project, the kit and the layers under it
otherwise.

### The kits

A project that is not a plain Gradle project needs more than a JDK. Three **kits** are layers built
on the base image, on demand and on your machine, as the base is:

| Project type | Kit | Holds | Built on |
|---|---|---|---|
| `gradle` | none: the base | the JDK | the pinned Temurin |
| `react-native` | `node` | Node.js (the 24 LTS line) and corepack | the base |
| `cargo` | `rust` | Rust with the four Android targets, and `cargo-ndk` | the base |
| `tauri` | `node-rust` | both: the `rust` kit built on the `node` kit | the node kit |

- **The tag** of a kit is `droidless:<version>-jdk<major>-<kit>-<12 hex>`, the digits hashing every
  Dockerfile of the chain, the base's pin and the kit's own pins, so a pin that moves makes a new tag
  and the old image is never trusted. The base's tag has no kit segment and is unchanged.
- **What they download, at build time on your machine.** The node kit installs `ca-certificates`,
  `curl` and `xz-utils` with `apt`, and Node.js from `nodejs.org`, checked against a pinned SHA-256
  before it is unpacked (`NODE_VERSION`, `NODE_SHA256_LINUX_X64` in
  [`crates/droidless-core/versions.env`](setup.md#the-pins)).
  The rust kit installs `gcc` and `libc6-dev`, `rustup-init` from `static.rust-lang.org` checked
  against a pinned SHA-256 (`RUSTUP_VERSION`, `RUSTUP_INIT_SHA256_LINUX_X64`), the toolchain
  `IMAGE_RUST` with the four Android targets, and `cargo-ndk` (`CARGO_NDK_VERSION`) with
  `cargo install --locked`. The first build of a kit takes minutes; it is once per pin change.
- **Nothing of Google's SDK is in a kit either.** The proof is the base's: a test that scans every
  Dockerfile for the SDK's words (with exactly one token removed first, `cargo-ndk`, a tool from
  crates.io that drives the pack's NDK and holds none of it), and CI's `image` job, which builds the
  base and the three kits and runs `scripts/check-image-sdk-free.sh` on each.
- **The sign container never uses a kit.** It always runs the base image.
- **A `docker-container` buildx builder cannot build a kit.** If your default `docker buildx` builder uses the `docker-container` driver, it cannot see images in Docker's own image store, so a kit's `FROM droidless:…` looks for the base on Docker Hub and fails. Run `docker buildx use default` before `droidless setup --docker`.
- **`image:` replaces the kit** as it replaces the base: a project that names its own image for a
  React Native build must put Node.js in it, and one for Rust must put Rust and `cargo-ndk` in it.
  droidless checks nothing in it.

### The proof that nothing of Google's SDK is inside

Google's SDK is under Google's licence, which only you accept, so droidless's image holds none of
it. Three checks keep that true: a test fails if the Dockerfile names anything of the SDK
(`sdkmanager`, `build-tools`, `ANDROID_HOME`, `dl.google.com`, and the like); CI's `image` job
builds the image exactly as droidless does, for both JDKs, and runs `scripts/check-image-sdk-free.sh`
on it, which looks for the SDK's files and variables in the image and first proves it would
find one by scanning an image it spoiled on purpose; and you can run the script yourself:

```bash
scripts/check-image-sdk-free.sh "$(droidless setup --docker --image-only --json | jq -er .image)"
```

This promise is for droidless's own image only.

### Your own image

`image:` in `droidless.yml` names an image for the **build container** instead, for a project that
needs more than a JDK. droidless builds nothing and checks nothing in it, and does not promise that
it holds no SDK.

```yaml
image: ghcr.io/example/android-build:2026-11
```

- The value is a lower-case image name (`^[a-z0-9][a-z0-9._/:@-]*$`); anything else is `[config]
  image in droidless.yml is not a docker image name — fix image` (exit 10).
- `droidless` and `droidless:latest` mean droidless's own image, not Docker Hub's `droidless`.
  Leave the line out to get it. Any other image of that repository (`droidless:<tag>`,
  `docker.io/library/droidless:<tag>`, `droidless@sha256:…`) is `[config] image in droidless.yml
  names droidless:1, but only droidless makes droidless images — write image: droidless for
  droidless's own, or name an image of another repository` (exit 10): droidless trusts its own tag
  by a label anyone could copy, so no image it did not make may carry it.
- **`image:` serves only the build container.** The sign container always runs droidless's own
  image, because a repository's `droidless.yml` must never choose the image that receives your
  key. A project's image is never built by droidless.
- droidless runs its own commands in the image: `cat` reads the pack's manifest, and `./gradlew`
  builds. The image needs `cat` and a shell for the wrapper, and an `ENTRYPOINT` must run the
  command it is given (`exec "$@"`) or be absent; one that wraps its arguments makes the read fail
  as a manifest that cannot be read.
- The pack's manifest is read with the build's image. When that is a project image that is not
  here, Docker pulls it for the read, as the build container would pull it a moment later. With
  `--dry-run` nothing is pulled: the dry run reports a project image that is not here as `pulled
  first`, and reads the pack only when the image is there.

## The SDK pack

The pack is the Docker volume `droidless-sdk`. It holds a Linux SDK, and
`droidless-pack.json` at its root:

```json
{
  "packages": ["platforms;android-36", "build-tools;36.0.0", "cmdline-tools;latest"],
  "source": "download",
  "createdAt": "2026-12-01T10:15:00Z",
  "droidless": "0.0.0"
}
```

`source` is `download` or `copy`. `droidless` is the version that wrote the file; it is reported and
never compared, because the packages decide whether a pack is enough. Containers mount the pack at
`/opt/android-sdk`, read-only, with `ANDROID_HOME` and `ANDROID_SDK_ROOT` set to it.

A pack that is not enough stops a build with exit 2, before Gradle starts:

```text
[run] there is no SDK pack — run droidless setup --docker --download, or droidless setup --docker --sdk <linux sdk>
[run] the SDK pack lacks platforms;android-36 — run droidless setup --docker --download
[run] the SDK pack has no manifest — run droidless setup --docker --download again
```

The last is a fill that was interrupted. What the project needs is read from its build file as
[setup](setup.md#what-a-project-needs) does.

### `setup --docker`

Alone it reports and changes nothing; it exits 0 whatever it finds of the image and the pack.

```text
Docker: running
Image: droidless:0.0.0-jdk17-3f2a9c1b7d40
SDK pack: droidless-sdk (downloaded, 2026-12-01T10:15:00Z, droidless 0.0.0): platforms;android-36, build-tools;36.0.0, cmdline-tools;latest
Needs: platforms;android-36, build-tools;36.0.0
Missing: nothing
Ready to build in Docker.
```

When the image is not built yet the pack cannot be read (droidless reads it with its image, and
reports it `there and unread`), and `Next:` says to run `setup --docker --image-only`.

This report is of the base image and the pack. It names no kit and carries no `type` or `tools`
(the native `setup` has both): a kit is made when it is first needed, and Node.js and Rust are in it,
not on your machine. `needs` is what the project's type needs of the pack: the platform and build
tools, and for a type that builds C++ or Rust the NDK (and, for React Native, CMake).

```json
{
  "docker": true,
  "image": { "tag": "droidless:0.0.0-jdk17-3f2a9c1b7d40", "present": true },
  "pack": { "volume": "droidless-sdk", "present": true, "read": true, "manifest": { "…": "as above" } },
  "needs": ["platforms;android-36", "build-tools;36.0.0"],
  "projectProblem": null,
  "missing": [],
  "ready": true,
  "next": null,
  "dryRun": false
}
```

### `setup --docker --download`

Fills the pack in a container: Google's Linux command-line tools, then the packages the project
needs and the pack lacks. It builds the image first when it is not there. The two licence gates are
those of [setup](setup.md#the-licence-is-yours-to-accept), and droidless answers neither for you:

1. droidless asks, naming the volume as the target: `Google's Android SDK is under the Android
   Software Development Kit License Agreement (https://developer.android.com/studio/terms). Accept
   it and download the command-line tools (182 MB) into the SDK pack droidless-sdk?`
2. `sdkmanager` shows each package's licence itself, in the container. At a terminal droidless
   gives the container your terminal (`docker run -i -t`; `-t` only when both your input and your
   output are terminals), so Google's own prompt reaches you through Docker and you type `y`.

`--yes` answers neither. `--accept-licenses` is your word, on the command line, that you accept
Google's licences: the first gate passes and `y` is written to `sdkmanager`'s input, whose output
goes to droidless's standard error.

- **Without a terminal, with `--no-input` or with `--json`, and without `--accept-licenses`,** the
  command is `[input] setup --download needs your acceptance of Google's SDK licences — run it at a
  terminal, or pass --accept-licenses if you accept them` (exit 23). That check comes first, before
  any `docker` runs, and it holds **even when the pack is already complete**: the command cannot
  know yet that nothing is missing, and a script that cannot answer is told at once. Use `setup
  --docker` to see whether the pack is enough.
- The tools are the same download as on the host, for Linux x86-64 whatever your system is: from
  `dl.google.com`, checked against the pinned SHA-256, unpacked in droidless's cache and mounted
  read-only into the container. When the pack already holds them, gate 1 and the download are
  skipped.
- **The manifest records what the volume holds**, read back from its directories when the container
  ends, not what was asked for. A package `sdkmanager` did not install (a declined licence, an
  unknown package) is
  `[sdk] sdkmanager did not install <ids> into the SDK pack droidless-sdk; a licence may have been declined or the package not found — run droidless setup --docker --download again`
  (exit 11), and the pack keeps what did install.
- `--dry-run` asks Docker about the image and the volume only (`docker version`, `docker image
  inspect`, `docker volume inspect`), and says what it would download and install.

```json
{
  "image": "droidless:0.0.0-jdk17-3f2a9c1b7d40",
  "imageBuilt": false,
  "pack": "droidless-sdk",
  "needs": ["platforms;android-36", "build-tools;36.0.0"],
  "missing": ["platforms;android-36", "build-tools;36.0.0"],
  "downloaded": true,
  "installed": ["platforms;android-36", "build-tools;36.0.0"],
  "ready": true,
  "dryRun": false
}
```

`missing` is what the pack lacked before the fill (`null` under `--dry-run` when the pack was not
read). When there is nothing to do, `Nothing to install: the SDK pack droidless-sdk has what <project>
needs.` and `ready` is `true`.

The licences you accepted are the licences of the pack. They are yours: droidless records none.
`setup --docker --download` and `clean --all` ([below](#clean---all)) are the only commands that
fill or remove it.

### `setup --docker --sdk <path>`

Copies a Linux SDK you already have into the pack. `<path>` must hold Linux tools (a
`build-tools/<version>/aapt2` that is an ELF binary), else `[sdk] <path> is not a Linux SDK; a
container needs Linux tools — run droidless setup --docker --download` (exit 11). The path is made
absolute first. The licences are whatever you accepted in that SDK. `--dry-run` checks the path and
says `Would copy <path> into the SDK pack droidless-sdk.`

```json
{ "image": "droidless:0.0.0-jdk17-3f2a9c1b7d40", "imageBuilt": false, "pack": "droidless-sdk", "copied": "/home/me/linux-sdk", "dryRun": false }
```

`--sdk` and `--download` exclude each other with `--docker` (`[usage]`, exit 64), and
`--image-only` excludes both.

## `local.properties`

The container's SDK is the pack. A `local.properties` in the Gradle project that names an SDK
(`sdk.dir`) is refused, and droidless never changes the file or lays another over it, **except** one
that names the pack's own path, `sdk.dir=/opt/android-sdk`: a tool run in the container, such as
`tauri android init`, may write that, and it is accepted.

```text
[sdk] local.properties names the SDK /Users/me/Library/Android/sdk; the container uses the SDK pack — remove sdk.dir from local.properties (Android Studio writes it again when it opens the project)
```

(exit 11). So with a project you also open in Android Studio, remove the line before a Docker build.
The file may exist without `sdk.dir`.

## The two containers

`run --docker` and the stages `build --docker` and `sign --docker` start one container each, and
`prepare --docker` one for each step of the type's prepare (the JavaScript install, `prepare.run`,
`expo prebuild`, `tauri android init`, `cargo metadata`). The version code is read, and the bundle
is uploaded, by droidless on your machine, which holds the API credential; no container ever gets it.
An [overlay's](overlays.md#the-work-copy) sync stays on your machine: it copies files and runs only
`git`. `check` reads files only and runs on your machine, so it needs neither Docker nor a JDK. A
prepare made in Docker must be built in Docker, and the reverse ([build](build.md#prepare)).

| | Build container | Sign container |
|---|---|---|
| Image | Droidless's, or `image:` | Always droidless's |
| Network | Yes (Gradle downloads) | None |
| Root file system | Writable | Read-only, a 16 MB `/tmp` that cannot run programs |
| Project | Mounted read-write at `/work`: an overlay's work copy; in place, the git checkout's root for `tauri` and `cargo` (a Cargo workspace may be above the project), else the project and its JavaScript root. When that holds the checkout's `.git` (a directory, or a worktree's or submodule's file), `.git` is bound read-only over itself | Not mounted; only `.droidless/build/sign.partial` |
| SDK pack | Mounted read-only | No |
| Caches | `droidless-gradle`, and the kit's ([below](#caches-shared-between-projects)) | No |
| The upload key | Never; its names are scrubbed | On standard input only |
| Capabilities | Docker's defaults | None (`--cap-drop ALL`, `no-new-privileges`, 256 processes, no log driver) |
| Time limit | None | 300 seconds |

### The build container

```text
docker run --rm --init --platform linux/amd64 --network bridge … ./gradlew --no-daemon --init-script … -Pandroid.builder.sdkDownload=false :app:bundleRelease
```

For a Tauri project the command is `tauri android build --aab --ci` from `node_modules`, with the
init script applied through the Gradle home (the volume, with `init.d` and `gradle.properties` mounted
read-only over it); for a `cargo` project `cargo ndk` runs first. A prepare step is the same `docker
run` with the step's own program, and a variable of `env:` goes as `-e NAME`, its value in the
`docker` program's own environment, so no value is on an argument a process list shows.

Everything after Gradle is as on the host: the output is found, read and checked against the
version code, and kept in `.droidless/build/build/app.aab` (see [build](build.md#what-is-checked-before-it-is-kept)).
Gradle's output goes to droidless's standard error. The Gradle cache is the named volume
`droidless-gradle`, not your `~/.gradle`, which may hold files for another system and credentials.
The Docker CLI gets only the variables that reach its daemon (`DOCKER_HOST`, `DOCKER_CONTEXT`,
`DOCKER_CONFIG`, `DOCKER_CERT_PATH`, `DOCKER_TLS_VERIFY`, `SSH_AUTH_SOCK`, `XDG_RUNTIME_DIR`, `PATH`
and `HOME`), plus the values of `env:`; the container only `ANDROID_HOME`, `ANDROID_SDK_ROOT`,
`GRADLE_USER_HOME` and `HOME`, the names of `env:`, by the kit `COREPACK_HOME` and
`ANDROID_NDK_HOME` and `NDK_HOME`, and the step's own: `CI=1`, `EXPO_NO_TELEMETRY=1` and
`EXPO_NO_GIT_STATUS=1` for `expo prebuild`, `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` for a pnpm or yarn
install, and `DROIDLESS_GRADLE_INIT` (the init script's path) for Tauri's build. A project's path may not hold a comma, which Docker's `--mount` cannot take.

On Linux the container runs as your user and group, so the files it writes are yours; not when the
daemon is rootless, where Docker maps the user itself. On macOS droidless passes no user: Docker
Desktop and colima handle the ownership of what a container writes.

On macOS the project must be in a directory Docker shares with its virtual machine: colima shares
only your home directory by default, Docker Desktop the directories in its file sharing settings.
Elsewhere the container sees an empty `/work`, and the build is `[run] the build container found no
./gradlew to run (exit 127) — check that docker shares the project's directory with its virtual
machine (colima shares only your home directory by default), then run droidless run --from build`
(exit 2).

**Docker mode is not a sandbox for an untrusted repository.** The build container mounts the
project read-write and has a network, and it runs the project's own `gradlew` (and `npm`, `cargo`
and the project's `prepare.run`), as a native build does. Only the sign container is isolated.
Build projects you trust, or build where no upload key is held.

The checkout is writable, but its `.git` is read-only in every build and prepare container that
mounts it. A container cannot plant a hook or change git's config for your own git to run later,
unless `.git` is itself a symlink: the link then stays writable and a container can replace it.
It can still change any tracked or untracked file, so read `git status` and `git diff` before you
commit after a Docker build.

### Caches shared between projects

A container has no host cache mounted, no `~/.gradle`, `~/.npm` or `~/.cargo`. It has named Docker
volumes, which **every project built with `--docker` shares**:

| Volume | At | Holds | Used by |
|---|---|---|---|
| `droidless-gradle` | `/gradle` | Gradle's home | every type |
| `droidless-npm` | `/npm` | npm's cache | `react-native`, `tauri` |
| `droidless-cargo` | `/usr/local/cargo/registry` | cargo's downloaded crates | `cargo`, `tauri` |
| `droidless-rustup-<12 hex>` | `/usr/local/rustup` | the toolchains, the digits being the kit's recipe, so a new kit gets a new volume and a stale toolchain never shadows the image's | `cargo`, `tauri` |
| `droidless-node-<12 hex>` | `<JS root>/node_modules` | the container's Linux packages, the digits being the hash of the JS root's canonical path, so one project; in place only (a work copy has its own `node_modules`) | `react-native`, `tauri` |

What that means:

- **One project's build can affect another's cached dependencies.** The Gradle volume and cargo's
  registry volume are trusted: Gradle and cargo verify a download when they make it, not when they
  reuse the cache. A build of a project you do not trust can leave a poisoned artifact there for the
  next project, the same trust a shared `~/.gradle` has natively. npm's cache is checked against each
  package's integrity when it is read, and corepack's package managers are kept in the container's
  own `/tmp`, not in the volume. The rustup volume is written only by droidless's own `rustup target
  add`; it is read-only to every tool that runs the project's code.
- **The upload key never enters a build container**, whatever it shares: its names are scrubbed and
  it is on the sign container's standard input only.
- **The `node_modules` volume keeps your Mac's `node_modules` untouched.** droidless creates
  `<JS root>/node_modules` as an empty directory first, as you, so Docker does not make it a
  root-owned mount point; the packages are in the volume. A native run after a Docker run therefore
  finds an empty directory and installs, as it would for a fresh checkout.
- [`clean --all`](#clean---all) removes them all.

### The sign container

`sign --docker` refuses what the native `sign` refuses (an unfinished or changed check stage, a
bundle that is signed already), then:

1. It requires a **local daemon**. The current Docker context's endpoint (`DOCKER_HOST` counts) must
   be a `unix://` socket; a `tcp://` or `ssh://` daemon is
   `[sign] the docker daemon at <host> is not on this machine; droidless sends the upload key only to a local daemon — use a local docker context, or sign without --docker`
   (exit 14), because the key would cross a network or land on another machine. droidless checks
   only that the endpoint is `unix://`: a socket that forwards to another machine sends the key
   there, and is your own choice and risk.
2. It copies the checked bundle into the stage's directory and hashes the copy against what the
   check stage vouched for, so the container signs exactly those bytes, and `check/` is never
   mounted.
3. It starts the container from droidless's own image, never pulled (`--pull never`), so the image
   that receives the key is the one droidless just checked or built, with the key on its standard
   input: the two passwords, then the keystore in base64. No secret is in an argument, in `-e`, in
   the container's configuration (`docker inspect` shows none) or on your disk. A password with a
   line break cannot be sent that way and is
   `[sign] a password of the upload key holds a line break, which the sign container cannot read`
   (exit 14), before any container starts.
4. In the container a script writes the keystore to the container's private `/tmp`, chooses
   `SHA256withRSA` or `SHA256withECDSA` from the key (any other key is refused as on the host), runs
   `jarsigner` and `jarsigner -verify`, and prints the certificate.
5. droidless checks the algorithm against the printed certificate, then reads the signed bundle and
   compares its signer with that certificate. A signed bundle that does not carry it is deleted.

A container that fails or overruns its 300 seconds is removed (`docker rm -f`). The tools' output
is withheld when a password could show through it, as on the host
([security](security.md#what-droidless-runs-and-the-upload-key)). The signing needs no JDK on your
machine.

**`sign` signs what `.droidless/build/check/` holds; never commit `.droidless/`; in CI, hand
`check/` from the job that built it as an artifact, never from the checkout.** droidless cannot
tell a `check/` that someone committed from one it made, so a repository that tracks it could
choose the bytes that get your key.

## JSON

`build`, `sign`, `sign.json` and `clean` gain a `docker` field. It is `null` for a native run, so
a reader needs no other change.

| Document | Docker's `docker` | Native |
|---|---|---|
| `build` and `build.json` | `{ "image": "<tag or name>", "pack": { "volume": "droidless-sdk", "packages": [ … ] } }` | `null` |
| `sign` and `sign.json` | `{ "image": "<tag>" }`; under `--dry-run` `{ "image", "present" }` | `null` |
| `clean` | `true` when Docker answered (`--all` only), else `false` | `false` |

`prepare`'s JSON is the same in Docker as natively (`type`, `workCopy`, `steps`, `gradleDir`); whether
it ran in Docker is in the stage's own `stage.json` (`docker`), and the build reads it. Neither
`prepare`'s nor `build`'s carries the kit: it is in the image's tag. In a Docker `build`, `sdk` and
`jdk` are `null`: there is no host SDK or JDK. `packages` is `null` in a dry run that could not read the pack, the image
not being there yet. `run`'s `stages` entries carry the same fields.

## `clean --all`

[`clean`](build.md#clean) removes `.droidless/build/`. With `--all` and a Docker that answers, it
also removes what droidless made in Docker, after questions:

- **First question**: the cache, the droidless images (every `droidless:*` tag, the kits included)
  and the volumes `droidless-gradle`, `droidless-npm`, `droidless-cargo`, every
  `droidless-rustup-*` and every `droidless-node-*`. A no leaves everything, the build directory
  too.
- **Second question**, asked only when the pack exists: `Remove the SDK pack droidless-sdk? You
  accepted its licences; filling it again downloads 1245 MB.` The size is the volume's size on
  disk, as Docker reports it, not the download. A no keeps the pack; the rest is removed.

`--yes` answers both questions. The second is droidless's own, not Google's, so **`clean --all
--yes` removes a pack whose licences you accepted**, and filling it again asks you again. Without a
terminal, with `--no-input` or with `--json` and without `--yes`, a question is `[input]` (exit 23)
with nothing removed. When Docker is not running, `clean --all` says so and leaves images and volumes
alone, as every native user sees. `--dry-run` lists them and asks nothing. An image or a volume that
a container still uses is `[run] docker could not remove … — stop the containers that use it, then
run droidless clean --all again` (exit 2).

```json
{
  "removed": ["/work/app/.droidless/build"],
  "wouldRemove": [],
  "images": ["droidless:0.0.0-jdk17-3f2a9c1b7d40", "droidless:0.0.0-jdk17-node-8c1f0a4d9b27"],
  "volumes": ["droidless-gradle", "droidless-npm"],
  "staleKeystores": 0,
  "all": true,
  "docker": true,
  "dryRun": false
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or reported. |
| 2 | `run`: Docker is not running or `--docker` is on Windows; the image cannot be built; no SDK pack, one with no manifest, or one that lacks a package; a container cannot start or cannot run `linux/amd64` programs (see [systems](systems.md)); a volume or image cannot be removed. |
| 10 | `config`: `image:` is not an image name, or `jdk:` is neither 17 nor 21; `env:` names a variable the `docker` program reads. |
| 11 | `sdk`: `local.properties` names an SDK but the pack's; `--sdk` is not a Linux SDK; `sdkmanager` did not install a package. |
| 12 | `build`: no wrapper, a tool or Gradle failed in the container, or `prepare` ran in the other mode. |
| 14 | `sign`: the daemon is not on this machine; a password with a line break; the sign container failed, or its signer is not the upload key. |
| 19 | `prepare`: a step failed in its container; Tauri's command is not in `node_modules` (`cargo tauri` is not run in Docker). |
| 23 | `input`: a licence, or a `clean --all` question, cannot be asked. |
| 64 | `usage`: `--docker` with `--jdk`, `--sdk` where it is refused, or `--download` with `--sdk`. |
