# Build, check and run (`prepare`, `build`, `check`, `run`, `inspect`, `clean`)

droidless builds a Gradle project into an Android App Bundle, checks it, signs it with your
[upload key](signing.md) and sends it to Play, as five stages that you can run one at a time or as
one command. [`setup`](setup.md) finds the SDK and the JDK they use.

New to droidless? [Get started](get-started.md) first: `upload` needs the service account it
sets up.

```bash
droidless run                         # prepare, build, check, sign, upload
droidless run --to check              # CI's first step: build and check
droidless run --from sign             # CI's second step: sign and upload
droidless build --version-code 120
droidless check --bundle app.aab
droidless inspect app-release.aab
droidless clean
```

Every command takes `--project <dir>` (the project; default the current directory), `--app`,
`--json`, `--yes`, `--no-input` and `--dry-run` where it changes something. `--config <overlay>`
instead of `--project` describes an app that is built in a work copy; see [overlays](overlays.md).
`droidless.yml` says what the project is; see [the keys it reads](config.md#what-droidlessyml-gives-the-commands).

## The project types

`type:` of `droidless.yml` (or of an overlay) says what the project is. It is `gradle` when absent.

| `type` | The Gradle project | `prepare` does | `build` runs | Docker image |
|---|---|---|---|---|
| `gradle` | the project, module `app`, variant `release` | `prepare.run` | `gradlew` | the base |
| `react-native` ([page](react-native.md)) | `android/`, `app`, `release` | the JavaScript install, `prepare.run`, `expo prebuild` for Expo with no `android/` | `gradlew` in `android/` | the node kit |
| `tauri` ([page](tauri.md)) | `src-tauri/gen/android`, `app`, `universalRelease` | the JavaScript install, `prepare.run`, `tauri android init` | `tauri android build --aab --ci` | the node-rust kit |
| `cargo` ([page](cargo.md)) | the shell droidless writes in `.droidless/build/prepare/shell`, `app`, `release` | `prepare.run`, `cargo metadata`, the shell | `cargo ndk`, then the shell's `gradlew` | the rust kit |

`gradle.dir` moves the Gradle project (a relative path inside the project; not for `cargo`),
`gradle.module` and `gradle.variant` change the module and variant. The project's
`local.properties` is looked for in the Gradle project, and so are the packages it needs.

## The stages

| Stage | Command | Reads | Writes |
|---|---|---|---|
| `prepare` | `prepare` | the project (an overlay's source, synced into its work copy) | `.droidless/build/prepare/` and what the type's steps make in the project |
| `build` | `build` | the project, the SDK, the JDK, Play (for the version code) | `.droidless/build/build/app.aab` (unsigned) |
| `check` | `check` | the built bundle | `.droidless/build/check/app.aab` |
| `sign` | `sign` | the checked bundle, the upload key, the JDK | `.droidless/build/sign/app.aab` |
| `upload` | `upload` | the signed bundle, Play | `.droidless/build/upload/upload.json` |

Each stage works in `<project>/.droidless/build/<stage>.partial/` and renames it to `<stage>/`
when it succeeds, so a directory without `.partial` is a stage that finished. A `.partial` left by
a killed run is removed when that stage starts again.

Starting a stage first removes the directories of every later stage. A signed bundle from an older
build can therefore never be uploaded after a new build.

Each stage writes `stage.json`:

```json
{
  "stage": "check",
  "droidless": "0.1.0",
  "startedAt": "2026-12-01T09:14:02Z",
  "finishedAt": "2026-12-01T09:14:03Z",
  "input": { "file": "…/.droidless/build/build/app.aab", "sha256": "9f86d081884c…" },
  "output": { "file": "app.aab", "sha256": "9f86d081884c…" }
}
```

A stage reads the stage before it and compares its bundle's SHA-256 with the one recorded there. A
bundle that was touched in between is refused:

```text
[check] .droidless/build/build/app.aab changed after droidless build wrote it — run droidless run --from build
```

The first stage that writes creates `.droidless/.gitignore` containing `*`, so nothing of this
directory is ever committed.

`.droidless` and `.droidless/build` must be real directories. When either is a symlink (a
repository can commit one), every stage, `clean` and `inspect` refuse before they remove or read
anything under `.droidless`:

```text
[config] /work/app/.droidless is a symlink — remove it; droidless keeps its build there
```

## `prepare`

`prepare` makes the project ready to build: it syncs an [overlay's work copy](overlays.md#the-work-copy),
checks the tools the type needs, and runs the type's steps. For a plain Gradle project with no
`prepare.run` it does nothing and marks its stage done:

```text
Nothing to prepare for a gradle project.
```

```bash
droidless prepare
droidless prepare --config ~/releases/shop/shop.overlay.yml
droidless prepare --docker
droidless prepare --dry-run
```

| Option | What it does |
|---|---|
| `--config <overlay>` | Prepare the overlay's app, in its work copy. A global option, in place of `--project`. |
| `--sdk <path>` | The SDK a Tauri project's `tauri android init` gets, with its NDK. No other type reads it. |
| `--docker` | Run each step in a container of the type's [kit](docker.md#the-kits), not with this system's tools. Conflicts with `--sdk`. |
| `--dry-run` | List the sync and the steps. Nothing runs and nothing is written; no work copy lock is taken. |

The steps of each type, in order:

| `type` | Steps |
|---|---|
| `gradle` | each `prepare.run` command |
| `react-native` | `npm ci` (or pnpm's or yarn's install), `prepare.run`, `expo prebuild` ([when](react-native.md#expo-and-bare-react-native)) |
| `tauri` | the install, `prepare.run`, `tauri android init --ci --skip-targets-install` when `src-tauri/gen/android` is absent |
| `cargo` | `prepare.run`, `cargo metadata`, and the shell written from it |

With `--docker`, `tauri` and `cargo` start with `rustup target add` for their targets. `prepare.run`
and `env:` are described in [overlays](overlays.md#env-and-preparerun); the checks of the native
tools (Node, corepack, the Tauri command line, `cargo-ndk`, the Rust targets) are the rows
[`setup`](setup.md#the-report) shows, and a missing one stops `prepare` before any step runs.

A step that fails stops the stage: `[prepare] <step> failed with exit <n> — read its output above, fix
it, then run droidless run --from prepare` (exit 19). Its output goes to droidless's standard error.

```json
{
  "type": "react-native",
  "dryRun": false,
  "workCopy": {
    "path": "/Users/me/.cache/droidless/work/shop.overlay",
    "source": "/Users/me/code/shop",
    "copied": 212,
    "removed": 0,
    "unchanged": 0
  },
  "steps": [
    { "what": "npm ci", "command": "npm ci --no-audit --no-fund" }
  ],
  "gradleDir": "/Users/me/.cache/droidless/work/shop.overlay/android"
}
```

`workCopy` is `null` without `--config`. `steps` lists each step's `what` and its program and
arguments, **never an `env:` value**. A Gradle project with nothing to do has `"steps": []`.

The stage's `stage.json` holds, besides the common fields, the project's `type`, whether it ran in
Docker (`docker`) and, for `cargo`, the app (`cargo`: `package`, `lib`, `version`, `manifestPath`).
`build` reads it: a project of any type but `gradle`, and any overlay, needs a finished `prepare` of
its own type and mode first.

```text
[build] droidless prepare has not finished for this tauri project — run droidless run --from prepare
[build] droidless prepare ran in Docker for this project, and this build does not — run droidless run --from prepare
[build] droidless prepare ran natively for this project, and this build runs in Docker — run droidless run --docker --from prepare
```

(exit 12): the other mode would use the other system's `node_modules` and Tauri binaries. A `gradle`
project in place keeps its old behaviour: `prepare` is optional there.

On Windows `prepare` is refused like `build` ([where `run` does not run](#where-run-does-not-run));
on Linux arm64 only `--docker` prepares.

## `build`

`build` chooses a version code, runs Gradle with an init script of droidless's, and keeps the one
unsigned bundle Gradle made. For a [`tauri`](tauri.md) or [`cargo`](cargo.md) project the first
command is the type's own ([below](#what-is-run)), and a project of any type but `gradle`, or an
overlay, must have been [prepared](#prepare).

```bash
droidless build
droidless build --version-code 120 --sdk ~/Android/Sdk --jdk /usr/lib/jvm/java-17
droidless build --dry-run
```

| Option | What it does |
|---|---|
| `--version-code <n>` | Build with this code, from 1 to 2 100 000 000, instead of the one `build:` gives. |
| `--sdk`, `--jdk` | Use this SDK or JDK for this run. See [setup](setup.md). |
| `--docker` | Build in a container of droidless's image (the type's [kit](docker.md#the-kits)), with the SDK pack, not with this system's SDK and JDK. Conflicts with `--sdk` and `--jdk`. See [docker](docker.md). |
| `--dry-run` | Say what would run. Gradle does not run and nothing is written. |

### The version code

`--version-code` wins. Else `build:` of `droidless.yml`, which is `next` when absent: an integer is
used as it is, and `next` and `dated` read Play once, in an [edit](edits.md) that is deleted, before
Gradle starts. See [version codes](release.md#version-codes). The API credential is found in
droidless and never reaches Gradle. `--dry-run` reads Play for `next` and `dated` too.

The version name is `version:` of `droidless.yml` when it sets one, else the project's own. A name
with a control character is `[config] version in droidless.yml holds a control character — remove it from version`.

### What is run

(With `--docker` the same Gradle command runs in a container; see [docker](docker.md#the-build-container).)

droidless runs the Gradle project's own wrapper, `<gradle dir>/gradlew`; it never runs a `gradle`
from `PATH`. (For a `cargo` project the wrapper is the shell's, which droidless embeds.)

```text
gradlew --init-script <stage>/droidless.init.gradle --console=plain -Pandroid.builder.sdkDownload=false :app:bundleRelease
```

- The task is `:<module>:bundle<Variant>`: `gradle.module` (default `app`) and `gradle.variant`
  (default `release`). A module path is `:` and segments of letters, digits, `_`, `.` and `-`.
- The working directory is the Gradle project. `ANDROID_HOME` and `ANDROID_SDK_ROOT` are both the
  SDK chosen, and `JAVA_HOME` the JDK.
- No wrapper is `[build] <project> has no Gradle wrapper (gradlew) — add one with gradle wrapper`
  (exit 12).
- Gradle's output goes to droidless's standard error, so `--json` keeps the standard output for
  its document. There is no timeout: a first build downloads Gradle and its dependencies. The
  Gradle daemon is allowed.
- A non-zero exit is `[build] gradle failed with exit <n> — read its output above, fix the build,
  then run droidless run --from build` (exit 12).
- `-Pandroid.builder.sdkDownload=false` switches off the Android Gradle plugin's own downloading of
  missing SDK packages. droidless's `setup --download` is the one place an SDK is filled, after you
  accept its licences, and the plugin downloads only what a licence you accepted already covers.

Gradle gets the environment of droidless without any `DROIDLESS_*` variable, any Google or CI
credential, and the names of your upload key (`signing.uploadKey` and its `_PASSWORD`, each with its
`_FILE` twin). A build script that wants a secret must be given it another way.

Two types run something before, or instead of, that command:

- **`cargo`** runs `cargo ndk -t <abi>… -P <minSdk> -o <shell>/app/src/main/jniLibs build --release
  --locked --manifest-path <Cargo.toml> -p <package>` first, with `ANDROID_NDK_HOME` set, and then
  the shell's wrapper as above ([how](cargo.md#what-prepare-and-build-do)).
- **`tauri`** runs `tauri android build --aab --ci`, which runs Gradle itself; droidless reaches that
  Gradle with its own Gradle home ([how](tauri.md#the-init-script-reaches-tauris-gradle-through-its-home)).
  `NDK_HOME`, `ANDROID_HOME` and `JAVA_HOME` are set.

`env:` of `droidless.yml` goes to every command of a build: the Gradle wrapper (natively and in
Docker), those two commands and `prepare`'s steps ([why it matters](react-native.md#no-secrets-and-what-a-build-script-reads)).

### The init script

droidless writes `droidless.init.gradle` into the stage directory, with the values in it, and passes
it with `--init-script`. For the module it builds, once the project applies
`com.android.application`, the script:

- sets `signingConfig` to nothing on the default config, every product flavor and every build type,
  before Gradle locks the DSL. The project's own release signing, and any keystore it names, are
  switched off: droidless signs in [its own stage](signing.md#sign). The Android Gradle plugin 9
  overloads the setter, so assigning `null` is ambiguous in Groovy; the script finds the DSL's own
  `setSigningConfig` that takes an `ApkSigningConfig`, by reflection, and calls it. If a signing
  config is still there afterwards, the build stops with a `GradleException`: `droidless could not
  switch the signing of <name> off`.
- sets the version code of every output, and the version name when `version:` gives one.

It works for Groovy and Kotlin build files alike, and needs Android Gradle plugin 8.0 or later (the
sample builds with 9.5.3; a build on 8.0 itself has not been run yet, [acceptance
G12](acceptance-m8.md)). The app's sources are not edited. It is the same script for every type.

### What is checked before it is kept

The init script failing silently is the one way this could ship the wrong bundle, so the bundle is
read before it is kept:

- Before Gradle runs, `build` removes the `.aab` files in `<module>/build/outputs/bundle/<variant>/`
  (a symlinked directory is refused), so a bundle a `prepare.run` step or an earlier build left there
  is never taken for this build's. Docker builds do the same on the mounted project.
- Likewise it removes `<module>/build/outputs/mapping/<variant>/mapping.txt` and
  `<module>/build/outputs/native-debug-symbols/<variant>/native-debug-symbols.zip`. Those Gradle
  wrote in this run are kept beside `app.aab` in `.droidless/build/build/`, with their SHA-256 in
  `build.json` under `debugFiles`, and [`upload`](release.md#the-mapping-and-the-native-debug-symbols)
  sends them with the bundle. A build that wrote neither (R8 off, no `ndk.debugSymbolLevel`) keeps
  neither, and that is not an error.
- It must be the one `.aab` under `<module>/build/outputs/bundle/<variant>/`. None or several is
  `[build] gradle wrote <k> bundles in <dir> — check gradle.module and gradle.variant in droidless.yml,
  or remove <dir> and build again` (exit 12).
- Its version code must be the one set, and its version name too when one was set: `[build] the
  bundle Gradle wrote has version code <a>, not <b>; droidless's init script did not take effect —
  check that <module> applies com.android.application, and report this`.
- It must be unsigned: `[build] the bundle Gradle wrote is signed although droidless switched signing
  off — remove android.injected.signing.* from gradle.properties or the build's own signing step`.
- It is copied into the stage directory, and the copy is compared with what was read.

### The result

```text
Built com.example.app 1.4.2 (120) into .droidless/build/build/app.aab.
```

```json
{
  "versionCode": 120,
  "versionName": "1.4.2",
  "module": "app",
  "variant": "release",
  "task": ":app:bundleRelease",
  "sdk": { "path": "/Users/me/Library/Android/sdk", "source": "ANDROID_HOME" },
  "jdk": { "path": "/Library/Java/…/Home", "major": 17, "source": "JAVA_HOME" },
  "docker": null,
  "packageName": "com.example.app",
  "bundle": ".droidless/build/build/app.aab",
  "dryRun": false
}
```

Under `--dry-run`, `bundle` is `null`, `packageName` is `droidless.yml`'s when there is one, and
`versionName` is `version:` of `droidless.yml`, if set. The human line is `Would run <task> with
version code <n>, the SDK <path> and the JDK <path>.`

With `--docker`, `sdk` and `jdk` are `null` and `docker` is `{ "image": "droidless:0.0.0-jdk17-…",
"pack": { "volume": "droidless-sdk", "packages": [ … ] } }`; the dry run says `Would run <task> with
version code <n> in Docker, with the image <image> and the SDK pack droidless-sdk (<packages>).` See
[docker](docker.md#the-build-container). Docker mode refuses a `local.properties` that names an
SDK other than the pack's own (`sdk.dir=/opt/android-sdk`, which a tool run in the container may
write), and is not a sandbox for a repository you do not trust. The JSON carries no `type`.

## `check`

`check` runs [the checks `upload` runs](release.md#upload), on the unsigned bundle, so a bad
bundle fails before you sign anything.

```bash
droidless check
droidless check --bundle app-release.aab
```

| Option | What it does |
|---|---|
| `--bundle <file>` | Check a bundle from elsewhere instead of the one `build` made. It is copied into the stage. |
| `--strict` | Fail on a check that would only warn. See [strict checks](release.md#strict-checks). |

The bundle's package must be the app; it must not be debuggable; its version code must be one Play
takes; the target API floor, the [16 KB rule](release.md#the-16-kb-rule) and
[native code for arm64-v8a](release.md#native-code-for-arm64-v8a) are warnings, as for `upload`,
unless the run is [strict](release.md#strict-checks) (`--strict`, or `checks.strict` in `droidless.yml`), when
they fail with exit 13. The one difference from `upload` is the signature: here the bundle must be **unsigned**, and
a signed one is refused with `[check] <file> is signed already — droidless signs it in the sign stage;
build it with droidless build` (exit 13). `upload` wants it signed.

```text
Checked com.example.app 1.4.2 (120): ready to sign.
```

```json
{
  "packageName": "com.example.app",
  "versionCode": 120,
  "versionName": "1.4.2",
  "warnings": [],
  "bundle": ".droidless/build/check/app.aab"
}
```

The stage directory also holds `check.json`, with the bundle's summary and the warnings. `check` does
not need a JDK or an SDK, and works on Windows.

## `sign` and `upload`

[`sign`](signing.md#sign) signs the checked bundle. `upload` with no file sends the signed one:

```bash
droidless upload
```

See [`upload`](release.md#upload) for what it does and [its record](release.md#the-record-of-upload-without-a-file).

When the upload key, or the credential `build: next` reads Play with, is in droidless's own
encrypted vault and no [`droidless unlock`](secrets.md#staying-unlocked) holds it open, `build`, `sign` and `run` ask
for the vault's passphrase once. With `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal they exit
23 (`[input]`) instead: run `droidless unlock` first, or give the key in the environment.

## `run`

`run` runs the stages in order, each exactly as its own command would.

```bash
droidless run                  # in the current directory
droidless run ../my-app        # the project, as --project names it
droidless run --from check --bundle app-release.aab
droidless run --to check
droidless run --from sign
droidless run --dry-run
```

| Option | What it does |
|---|---|
| `<dir>` | The project directory. The same as `--project`; giving both is `[usage]` (exit 64). |
| `--from <stage>` | The first stage: `prepare` (the default), `build`, `check`, `sign` or `upload`. |
| `--to <stage>` | The last stage; `upload` by default. |
| `--bundle <file>` | Only with `--from check`: check this bundle instead of the one `build` made. |
| `--version-code`, `--sdk`, `--jdk`, `--docker` | As for `build`. With `--docker`, `prepare`'s steps and `build` run in the type's kit and `sign` in its container too; the version code and the upload stay on this system. |
| `--config <overlay>` | Run the overlay's app, in its work copy, in place of `--project`. Not with `<dir>`. See [overlays](overlays.md). |
| `--track`, `--status`, `--fraction`, `--name`, `--hold-review`, `--if-in-review` | As for [`upload`](release.md#upload). |
| `--dry-run` | Say which stages would run. |

`--from` after `--to` is `[run] --from sign comes after --to check — pass a --from at or before
--to` (exit 2); `--bundle` without `--from check` is `[run] --bundle is only for --from check`.

A stage that fails stops the run with its own error and its own exit code, and its fix ends with
`then run droidless run --from <stage>`. droidless does not guess where to resume: you say, with
`--from`. Every such hint, of `run` and of each stage's own command, names the `--config <file>`
and the `--docker` the command was given, so it resumes the same project in the same mode:
`droidless run --config shop.yml --docker --from build`. A bundle that Play already holds, by SHA-256, is not sent again (see [`upload`](release.md#upload)),
so running `upload` again after a failure is safe.

### In CI

Building and uploading can run on different machines: build where the SDK is, sign and upload where
the key is.

```bash
droidless run --to check       # on the build machine: prepare, build, check
# …carry .droidless/build/check/ to the signing machine…
droidless run --from sign      # sign and upload
```

`run --from sign` reads `.droidless/build/check/`, which holds the bundle and its `stage.json`.

`sign` signs what `.droidless/build/check/` holds; never commit `.droidless/`; in CI, hand `check/`
from the job that built it as an artifact, never from the checkout.

### Dry run

`run --dry-run` lists the stages it would run, finds the SDK, the JDK and the upload key (it checks
that the key and its password are there, and never reads them), and runs, writes and sends nothing.
`prepare` is listed with its sync and steps. Its `build` is planned only where the build could run:
an overlay's work copy must exist and a type but `gradle` needs its prepare, so a first `run
--dry-run` of such a project stops at `build` with the error that says to run `prepare`.
Like `build --dry-run` and `sign --dry-run`, it fails with that stage's own error when the SDK, the
JDK or the key is missing. With `--docker` it needs no SDK or JDK: it finds Docker, says whether
droidless's image is there or would be built, checks that the SDK pack holds what the build needs,
and checks that the daemon is on this machine for `sign`. It builds and pulls nothing.

### The result

Each stage's line is a message on standard error; the result lists what every stage did.

```text
Ran prepare, build, check, sign and upload.
```

```json
{
  "stages": [
    { "stage": "prepare", "type": "gradle", "dryRun": false, "workCopy": null, "steps": [], "gradleDir": "/work/app" },
    { "stage": "build", "versionCode": 120, "bundle": ".droidless/build/build/app.aab", "dryRun": false },
    { "stage": "check", "versionCode": 120, "bundle": ".droidless/build/check/app.aab" },
    { "stage": "sign", "alias": "upload", "bundle": ".droidless/build/sign/app.aab", "dryRun": false },
    { "stage": "upload", "packageName": "com.example.app", "versionCode": 120, "track": "internal", "committed": true, "dryRun": false }
  ],
  "upload": { "packageName": "com.example.app", "versionCode": 120, "track": "internal", "committed": true, "dryRun": false },
  "dryRun": false
}
```

(each stage's entry holds all of its own fields; they are shortened here). `upload` repeats the last
stage's document when it ran, and is `null` otherwise or under `--dry-run`.

### Where `run` does not run

`run` builds, so on Windows it is refused before it reads anything, whatever `--from` and `--to` are:

```text
[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac
```

(exit 11). On Windows run `check`, `sign` and `upload` yourself. On Linux arm64 a range that holds
`prepare` or `build` is refused before anything is read, with the build-tools message of
[setup](setup.md#windows-and-linux-on-arm); `run --from check` or `--from sign` works there. `--docker` builds on Linux arm64, in an amd64
container, once the system can run those; see [systems](systems.md). On Windows, `--docker` is
`[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker` (exit 2).

## `inspect`

`inspect` reads and changes nothing, and never asks.

```bash
droidless inspect app-release.aab
droidless inspect app-release.apk
droidless inspect
```

### A bundle or an APK

With a file, `inspect` reads what it holds: the package, version, SDK levels, whether it is
debuggable, the ABIs of its native libraries, the [16 KB rule](release.md#the-16-kb-rule), the signer
and the file's SHA-256. The kind is read from the file itself: an `.aab` and an `.apk` are told apart
by their first bytes and name.

```text
Bundle /work/app-release.aab
Package: com.example.app
Version: 1.4.2 (120)
SDK: min 24, target 36, debuggable: no
Modules: base
ABIs: arm64-v8a, x86_64
16 KB pages: supported
Signer: certificate SHA-256 9f86d081884c…
SHA-256: 5c4e…
```

An APK adds the signature schemes it is signed with, `(v2, v3)`, and its 16 KB line also covers each
library's alignment in the file. The JSON holds the same facts, with `kind` set to `"bundle"` or
`"apk"`.

A file droidless cannot read is `[check]` (exit 13), and droidless executes nothing from it, as
[security](security.md#what-is-read-from-a-bundle) says. A signature block it cannot parse fails the
whole read: a bundle whose signature droidless cannot vouch for is one it will not call signed.

### The project

With no file, `inspect` reports what a build here would use, in a project that has a `droidless.yml`:

```text
SDK: /Users/me/Library/Android/sdk (from Android Studio's directory)
JDK: /Library/Java/…/Home, JDK 17 (from JAVA_HOME)
Type: gradle, module app, variant release
Gradle project: /work/app
Gradle task: :app:bundleRelease
Version: next
Upload key: found, from the store entry DROIDLESS_UPLOAD_KEYSTORE; password found
Stages complete: prepare, build, check
```

```json
{
  "kind": "project",
  "sdk": { "path": "…", "source": "…" },
  "sdkProblem": null,
  "jdk": { "path": "…", "major": 17, "source": "JAVA_HOME" },
  "jdkProblem": null,
  "type": "gradle",
  "overlay": null,
  "env": [],
  "gradleDir": "/work/app",
  "module": "app",
  "variant": "release",
  "task": ":app:bundleRelease",
  "taskProblem": null,
  "versionScheme": "next",
  "uploadKey": { "entry": "DROIDLESS_UPLOAD_KEYSTORE", "found": true, "origin": "the store entry DROIDLESS_UPLOAD_KEYSTORE", "passwordFound": true },
  "stages": ["prepare", "build", "check"]
}
```

`gradleDir` is the type's Gradle project. With `--config`, `overlay` is `{ "file", "source",
"workCopy" }`, and `env` lists the **names** of `env:`, never its values. A SDK or a JDK it cannot
find is `sdkProblem` or `jdkProblem`, not an error. The upload key is found
by name, never opened. Without a `droidless.yml` it is `[usage] no droidless.yml in <dir>` (exit
64). `--sdk` and `--jdk` apply to the project report, and are ignored when a file is given.

## `clean`

`clean` removes the project's `.droidless/build/` (an overlay's, in its work copy) and sweeps the keystore files that a killed droidless left
(see [the sweep](signing.md#when-droidless-is-killed)). It does not ask: `build` makes again
everything it removes. It never removes an SDK, a JDK or a secret. Of an overlay, it holds the work
copy's [lock](overlays.md#one-run-at-a-time) while it runs, so it never removes what another
droidless is building: `[prepare] another droidless is using <work> — …` (exit 19).

```bash
droidless clean
droidless clean --dry-run
droidless clean --all
```

| Option | What it does |
|---|---|
| `--all` | Also remove droidless's cache (`~/.cache/droidless`: the downloaded command-line tools, the Gradle home Tauri builds use and every overlay's work copy), after one question; when Docker runs, also its images and volumes (the kits, the Gradle, npm, cargo, rustup and `node_modules` volumes), and the SDK pack after a second question. See [docker](docker.md#clean---all). |
| `--dry-run` | List what would be removed. Nothing is removed, swept or asked. |

`--all` asks before it removes anything. A no leaves the build directory in place too (`Removed
nothing.`), and a question that cannot be asked, under `--no-input` or `--json` without `--yes`, is
`[input]` (exit 23) with nothing removed.

```text
Removed /work/app/.droidless/build.
```

```json
{
  "removed": ["/work/app/.droidless/build"],
  "wouldRemove": [],
  "images": [],
  "volumes": [],
  "staleKeystores": 0,
  "all": false,
  "docker": false,
  "dryRun": false
}
```

Under `--dry-run`, `wouldRemove` lists the directories, `removed` is empty and nothing is swept. The
sweep runs on every `clean` that is not a dry run. `docker` is `true` only when `--all` found Docker
running; `images` and `volumes` are what it listed or removed.

## Exit codes

| Code | When |
|---|---|
| 0 | Done. |
| 2 | `run`: `--from` comes after `--to`, or `--bundle` without `--from check`; with `--docker`, Docker is not running, there is no SDK pack or it lacks a package, or a container cannot start (see [docker](docker.md#exit-codes)). |
| 10 | `config`: `droidless.yml` or an overlay cannot be read or is not valid; `env:` names what it may not; `gradle:` in a `cargo` project; a version that holds a control character; `.droidless` or `.droidless/build` is a symlink; something to remove cannot be removed. |
| 11 | `sdk`: no SDK or JDK, `local.properties` names another SDK (with `--docker`, any but the pack's), the NDK Tauri needs is not in the SDK, the system does not build. See [setup](setup.md#exit-codes). |
| 12 | `build`: no wrapper, a wrapper that cannot be started (`chmod +x gradlew`), Gradle, Tauri's command or `cargo ndk` failed, the bundle it wrote is not the one asked for, an overlay's work copy does not exist yet, or `prepare` has not finished (for this type, or in this mode). |
| 13 | `check`: the bundle cannot be read, is debuggable, is signed already, has a wrong version code, or the stage before did not finish or its bundle changed. |
| 14 | `sign`: see [signing](signing.md#exit-codes). |
| 15 | `upload`: Google refused a request. |
| 19 | `prepare`: a native tool is missing, a step failed, an overlay's source is not in a git checkout or holds a symlink, or another droidless holds the work copy. See [overlays](overlays.md#what-is-checked-and-the-exit-codes). |
| 20 | `account`: no credential, or Google refused (`next` and `dated` read Play). |
| 23 | `input`: `clean --all` must ask and cannot; `build`, `sign` or `run` needs the passphrase of a locked vault and cannot ask (`--no-input`, `DROIDLESS_NO_INPUT=1`, no terminal). |
| 64 | `usage`: no `--app`, no `droidless.yml` for `inspect`, `<dir>` with `--project`, `<dir>` with `--config`, `--config` with `--project`, a production track. |
