# The Android SDK and the JDK (`setup`)

A build needs two things on your machine: an Android SDK and a JDK. droidless does not bundle
either. `droidless setup` shows which ones it would use, records the ones you choose, and, only
when you ask and only once you have accepted Google's licences, fills an SDK for you. For a
[React Native](react-native.md), [Tauri](tauri.md) or [Rust](cargo.md) project it also reports the
other tools the type needs. The commands
that use them are in [build and sign](build.md) and [signing](signing.md).

```bash
droidless setup                                   # report; changes nothing
droidless setup --sdk ~/Android/Sdk --jdk /usr/lib/jvm/java-17
droidless setup --download                        # asks, then installs what the project needs
droidless setup --download --sdk /opt/android-sdk --accept-licenses
```

| Option | What it does |
|---|---|
| `--sdk <path>` | The SDK to use. Without `--download`, droidless checks it and records it as `sdk.path` in [the user config](config.md). With `--download`, it is where the SDK is installed. |
| `--jdk <path>` | The JDK to use. Checked, and recorded as `jdk.path`. |
| `--download` | Download Google's command-line tools and install the packages the project needs. |
| `--accept-licenses` | Only with `--download`. You accept Google's licences on the command line. See [the licence](#the-licence-is-yours-to-accept). |
| `--docker` | Set up building in Docker instead: droidless's image and the SDK pack. See [docker](docker.md). |
| `--dry-run` | Say what would be done, and write and download nothing. |

`--config <overlay>` reports the overlay's app instead of the project in the current directory
([overlays](overlays.md)). Every command that builds or signs takes `--sdk` and `--jdk` too, for that
run only. With
`--docker` they build and sign in containers and need neither: see [docker](docker.md).

## Which SDK

droidless takes the first of these that is set:

| # | Place | `setup` calls it |
|---|---|---|
| 1 | `--sdk` | `--sdk` |
| 2 | `DROIDLESS_ANDROID_SDK` | `DROIDLESS_ANDROID_SDK` |
| 3 | `sdk.path` in [the user config](config.md) | `sdk.path in the user config` |
| 4 | `ANDROID_HOME` | `ANDROID_HOME` |
| 5 | `ANDROID_SDK_ROOT` | `ANDROID_SDK_ROOT` |
| 6 | `sdk.dir` in the project's `local.properties` | `sdk.dir in local.properties` |
| 7 | `~/.local/share/droidless/sdk` (droidless's data directory) | `droidless's data directory` |
| 8 | Android Studio's own: `~/Library/Android/sdk` on macOS, `~/Android/Sdk` on Linux, `%LOCALAPPDATA%\Android\Sdk` on Windows | `Android Studio's directory` |

A directory is an SDK when it holds at least one of `platforms/`, `build-tools/`, `cmdline-tools/`
or `platform-tools/`. The first six are places you named: one that is not an SDK is an error, not
a reason to look further. The last two are defaults, and are skipped when absent.

```text
[sdk] /opt/old-sdk (from ANDROID_HOME) is not an Android SDK — fix ANDROID_HOME, or run droidless setup --download --sdk /opt/old-sdk
[sdk] no Android SDK found — run droidless setup --download, or droidless setup --sdk <path>
```

## Which JDK

| # | Place | `setup` calls it |
|---|---|---|
| 1 | `--jdk` | `--jdk` |
| 2 | `DROIDLESS_JDK` | `DROIDLESS_JDK` |
| 3 | `jdk.path` in [the user config](config.md) | `jdk.path in the user config` |
| 4 | `JAVA_HOME` | `JAVA_HOME` |
| 5 | `java` on `PATH` | `java on PATH` |

The `java` on `PATH` is resolved to its real place, `<home>/bin/java`. On macOS `/usr/bin/java` is
Apple's stub, so droidless asks `/usr/libexec/java_home` instead.

A directory is a JDK when `<home>/release` says `JAVA_VERSION="<major>…"` and `bin/java`,
`bin/keytool` and `bin/jarsigner` exist (with `.exe` on Windows). A JRE is not one. The major
version must be at least the project's `jdk:` in `droidless.yml` when it names one, else 17, the
floor in `crates/droidless-core/versions.env`: Android Gradle Plugin 9 needs JDK 17. droidless
does not read the plugin's version to decide; a project that needs an older JDK says `jdk: 11`
and passes `--jdk`.

```text
[sdk] no JDK found — install a JDK 17 or later and set JAVA_HOME, or pass --jdk <path>
[sdk] /usr/lib/jvm/java-11 (from JAVA_HOME) is a JDK 11; this project needs 17 or later — install a JDK 17 or later and pass --jdk <path>, or set jdk: in droidless.yml
[sdk] /usr/lib/jvm/jre-17 (from --jdk) has no jarsigner; it is a JRE — install a JDK
```

droidless never downloads a JDK.

## The report

`droidless setup` alone reads and writes nothing, except what `--sdk` and `--jdk` record. It
exits 0 whatever it finds, because it is the first command a new user runs; read `ready` in the
JSON.

```text
SDK: /Users/me/Library/Android/sdk (from Android Studio's directory)
JDK: /Library/Java/JavaVirtualMachines/temurin-17.jdk/Contents/Home, JDK 17 (from JAVA_HOME)
Type: react-native
Needs: platforms;android-36, build-tools;36.0.0, ndk;30.0.16248370, cmake;3.22.1
Missing: build-tools;36.0.0, ndk;30.0.16248370, cmake;3.22.1
Tools: node v24.23.0
Next: droidless setup --download --sdk /Users/me/Library/Android/sdk
```

```json
{
  "sdk": { "path": "/Users/me/Library/Android/sdk", "source": "Android Studio's directory" },
  "sdkProblem": null,
  "jdk": { "path": "/Library/Java/…/Home", "major": 17, "source": "JAVA_HOME" },
  "jdkProblem": null,
  "type": "react-native",
  "needs": ["platforms;android-36", "build-tools;36.0.0", "ndk;30.0.16248370", "cmake;3.22.1"],
  "projectProblem": null,
  "missing": ["build-tools;36.0.0", "ndk;30.0.16248370", "cmake;3.22.1"],
  "tools": [
    { "name": "node", "found": true, "version": "v24.23.0", "fix": null }
  ],
  "installed": [],
  "downloaded": false,
  "recorded": false,
  "ready": false,
  "next": "droidless setup --download --sdk /Users/me/Library/Android/sdk",
  "dryRun": false
}
```

| Field | Meaning |
|---|---|
| `sdk`, `jdk` | What was chosen, or `null`. `sdkProblem` and `jdkProblem` say why not. |
| `type` | The project's [type](build.md#the-project-types), or `null` when it could not be read. |
| `needs` | The packages the project needs, or `null` outside an Android project. `projectProblem` says why they could not be read. |
| `missing` | Those of `needs` that the SDK does not hold. |
| `tools` | The other tools the type needs ([below](#the-tools-a-type-needs)): `name`, `found`, `version` (the first line of its `--version`, or `null`) and `fix` (what to do when it is not found, else `null`). `[]` for a `gradle` project. |
| `installed`, `downloaded` | What `--download` did. Always empty and `false` in the report. |
| `recorded` | Whether `--sdk` or `--jdk` wrote the config. |
| `ready` | `true` when the SDK and the JDK are found, every tool is found and nothing is missing. |
| `next` | The first fix, or the `--download` command, or `null`. |

The report stops with exit 11 in two cases only: a place you named with `--sdk` or `--jdk` that is
not good, and a `local.properties` that names another SDK (see [below](#localproperties)).

## The tools a type needs

Besides the SDK and the JDK, `setup` reports a `Tools:` line, and `prepare` stops before its first
step when one is missing, with `[prepare] <cause> — <fix>` (exit 19). droidless never installs one
for you. The first missing tool is `Next:`.

| `type` | Tools | If one is missing |
|---|---|---|
| `gradle` | none | |
| `react-native` | `node`; `corepack` when the lockfile is pnpm's or yarn's | `node is not on PATH — install Node.js 22 or later`; `corepack is not on PATH — install it with npm install -g corepack, or use Node.js 24` |
| `tauri` | `node` and `corepack` as above when the project has a `package.json`; `@tauri-apps/cli` (named in `package.json`) or `cargo tauri`; the four Rust targets, when `rustup` answers | `cargo tauri does not answer, and package.json names no @tauri-apps/cli — add @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked`; `the Rust targets <t…> are not installed — run rustup target add <t…>` |
| `cargo` | `cargo-ndk`; the Rust targets of the project's ABIs, when `rustup` answers | `cargo-ndk is not installed — run cargo install cargo-ndk --locked`; as above |

```text
Tools: node v24.23.0, @tauri-apps/cli, rust targets
```

With `--docker` they are in the [kit](docker.md#the-kits), and the Docker report has no `tools`.

`cargo` and `rustup` are asked in the project, whose `rust-toolchain.toml` chooses the toolchain.
With `--config`, before the first `prepare` has made the work copy, `setup` reads the source's
`package.json` and lockfile, which the sync copies, and asks `cargo` and `rustup` in the nearest
directory above the work copy that exists: they answer for the toolchain the work copy will get.
When a `rust-toolchain.toml` (or `rust-toolchain`) in the source's project, its `src-tauri/` or a
directory between it and `source` pins one, they are asked in the source's project instead.
`setup` writes nothing, so it never makes the work copy.

## What a project needs

droidless reads the packages from the module's `build.gradle` or `build.gradle.kts`, without running
Gradle (running it would need the SDK it is asking about). It looks for these, skipping comments:

| In the build file | Package |
|---|---|
| `compileSdk 36`, `compileSdk = 36`, `compileSdkVersion 36`, `compileSdk { version = release(36) }` | `platforms;android-36` |
| `buildToolsVersion "36.0.0"` | `build-tools;36.0.0` |
| `ndkVersion "30.0.16248370"`, or `externalNativeBuild`, or a `src/main/cpp/` directory | `ndk;<version>` |

Each type adds to this (`setup --download` installs what is listed):

| `type` | Adds |
|---|---|
| `gradle` | the NDK only when the build file or `src/main/cpp/` says so, as above |
| `react-native` | always the NDK, and `cmake;<SDK_CMAKE>` (`3.22.1`): React Native builds its C++ with CMake and names no version, so the Android Gradle plugin's default is used. droidless reads the app module only; a library module that pins its own CMake version is Gradle's to report |
| `tauri`, `cargo` | always the NDK |

The module is `gradle.module` of `droidless.yml`, else `app`, in the type's Gradle project (`android/`
for React Native, `src-tauri/gen/android` for Tauri, droidless's own shell for `cargo`; `gradle.dir`
changes it). When a value in the module's file is not a literal, droidless also reads the Gradle
root's `build.gradle(.kts)` for `compileSdkVersion`, `buildToolsVersion` and `ndkVersion`: React
Native's template keeps them in `buildscript.ext`. Before `expo prebuild` or `tauri android init` has
made the Gradle project, the pins are used and `Needs:` says so (`<dir> does not exist yet; droidless
uses the pinned packages — run droidless prepare, then droidless setup, for the project's own`), so a
`setup --download` before `prepare` may install a package the project does not use.

A value droidless cannot read, such as
one from a variable or a version catalog, falls back to the pinned default and says so:

```text
droidless could not read buildToolsVersion from app/build.gradle.kts; it installs build-tools;36.0.0, its pinned default
```

`platform-tools` and the emulator are not installed: a build does not use them. A project that
needs another package fails in Gradle with Gradle's own message; add it with `sdkmanager`, or edit
the build file and run `setup --download` again.

## `local.properties`

Gradle gets `ANDROID_HOME` and `ANDROID_SDK_ROOT`, both set to the SDK droidless chose. droidless
never writes `local.properties` (a tool it runs may: see [Tauri](tauri.md#what-is-not-verified)). When
the Gradle project's file names a different SDK than the one chosen,
`setup` and every stage that builds stop, because the two would disagree:

```text
[sdk] local.properties names the SDK /a, droidless chose /b (from --sdk) — remove sdk.dir from local.properties, or pass --sdk /a
```

## `--download`

`droidless setup --download` makes an SDK that has what the project needs.

1. It resolves the JDK first, because `sdkmanager` runs on it.
2. If `cmdline-tools/latest` is not in the target, it downloads Google's command-line tools, checks
   them against a pinned SHA-256 and unpacks them.
3. It runs the `sdkmanager` of those tools to install the packages that `needs` lists and the SDK
   lacks.

When there is nothing to do, it says `Nothing to install: <sdk> has what <project> needs.` and
exits 0. Under `--dry-run` it lists the download and the packages and goes no further.

### The licence is yours to accept

The SDK is under Google's licence agreement, and only you accept it. There are two gates, and
droidless answers neither for you.

1. **Before the command-line tools are downloaded**, droidless asks:

   ```text
   Google's Android SDK is under the Android Software Development Kit License Agreement (https://developer.android.com/studio/terms). Accept it and download the command-line tools (182 MB) into /Users/me/.local/share/droidless/sdk? [y/N]
   ```

2. **Then `sdkmanager` shows each package's licence itself.** At a terminal droidless gives it your
   terminal, so Google's own prompt reaches you unchanged and you type `y`.

`--yes` never answers either gate: it answers droidless's own questions, and a licence is not one.
`--accept-licenses` is you saying, on the command line, that you accept Google's licences. With it,
the first gate passes and droidless writes `y` to `sdkmanager`'s input for every question it asks;
`sdkmanager`'s output goes to droidless's standard error, so `--json` keeps the standard output for
the one document.

Without a terminal, with `--no-input` or with `--json`, and without `--accept-licenses`, nothing is
downloaded:

```text
[input] setup --download needs your acceptance of Google's SDK licences — run it at a terminal, or pass --accept-licenses if you accept them
```

(exit 23). Answering no to the first question is `[input] you did not accept the licence; nothing
was downloaded` (exit 23 as well).

`sdkmanager` reads its answers from your terminal while it also writes to it. A line typed ahead,
before its prompt appears, may be lost: if it asks again, type the answer again.

### Where it installs

At `--sdk <path>` when you give one, else at `~/.local/share/droidless/sdk` (droidless's data
directory, made private). It never installs into your `ANDROID_HOME` or Android Studio's SDK unless
you point `--sdk` at it. When the place chosen is one the order above would not pick by itself (for
example, `ANDROID_HOME` is set to another directory), droidless records `sdk.path` in your config so the
next command finds it.

### The download

The command-line tools come from `dl.google.com`, a host droidless never sends a token to. The file
is checked against the SHA-256 that Google's download page lists, and kept in the cache
(`~/.cache/droidless/downloads`, see [config](config.md)); one that is there with the right hash is
reused. A file whose hash differs is deleted:

```text
[sdk] the download of commandlinetools-mac-15859902_latest.zip has SHA-256 …, not the pinned … — run it again; if it repeats, report it
```

(exit 11). The archive is unpacked into `<sdk>/cmdline-tools/latest.partial` and renamed when it is
whole. An entry with a `..` segment, an absolute name, a backslash, a drive prefix or a symlink
stops the whole unpacking, and the archive may not hold more than 1 GiB unpacked.

## Windows and Linux on ARM

Builds run on Linux x86-64 and macOS. On Windows, `setup --download`, `prepare`, `build` and `run`
stop before they read anything:

```text
[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac
```

(exit 11). On Linux aarch64, where Google ships no build-tools, native builds and `setup --download`
stop with `[sdk] Google ships no Android build-tools for Linux arm64 — use --docker, or build on x86_64
or macOS`; `--docker` builds there, in an amd64 container (see [docker](docker.md) and
[systems](systems.md)). `setup` (the report), `check`, `sign`, `upload`,
`inspect`, `clean` and `signing` work on Windows and on Linux arm64: build elsewhere, copy the
bundle, and run the later stages there.

## The pins

`crates/droidless-core/versions.env`, the file that holds [Play's floors](release.md#versionsenv),
also holds what `setup` installs and checks. A change in Google's tools is a one-line change and a
release.

| Key | Meaning |
|---|---|
| `SDK_PLATFORM`, `SDK_BUILD_TOOLS` | The platform and build tools used when the build file cannot be read: `36` and `36.0.0`. |
| `SDK_NDK` | The NDK used when a project has native code and does not say which; every Tauri and Rust project's. |
| `SDK_CMAKE` | The CMake a React Native project needs: `3.22.1`, the Android Gradle plugin's default as far as droidless knows (Google's page still says 3.10.2; [acceptance G3](acceptance-m8.md) records what Gradle asks for). |
| `SDK_CMDLINE_TOOLS_BUILD` | The build number of the command-line tools that are downloaded. |
| `SDK_CMDLINE_TOOLS_SHA256_LINUX`, `…_MAC_X86_64`, `…_MAC_ARM64` | The SHA-256 of each system's download, from Google's page. |
| `SDK_CMDLINE_TOOLS_MB` | About how large the download is, for the licence question. |
| `JDK_MIN` | The oldest JDK major accepted: `17`. |

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or reported. |
| 10 | `config`: `droidless.yml` or an overlay cannot be read, or `sdk.path` or `jdk.path` is not an absolute path. |
| 11 | `sdk`: a place you named is not an SDK or a JDK, there is none, the JDK is too old or a JRE, `local.properties` names another SDK, the system does not build, the download or `sdkmanager` failed. |
| 23 | `input`: the licence was not accepted, or cannot be asked. |
