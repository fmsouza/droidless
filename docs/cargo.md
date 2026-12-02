# Pure-Rust apps (`type: cargo`)

A `cargo` project is an Android app written in Rust alone: no Java, no Kotlin, no Gradle project of
its own. droidless builds the Rust library for Android with
[cargo-ndk](https://github.com/bbqsrc/cargo-ndk), writes a small Gradle project around it (the
**shell**), and builds that shell as any other [Gradle project](build.md#build): the same init
script, the same checks, the same signing.

```yaml
# droidless.yml, next to Cargo.toml
type: cargo
package: com.example.game
cargo:
  label: My Game
  permissions:
    - android.permission.INTERNET
```

```bash
droidless setup                       # cargo-ndk and the Rust targets are reported
droidless run --to check
droidless run --docker --to check
```

## The sample

[`samples/hello-cargo`](../samples/hello-cargo/README.md) is a `cdylib` using `android-activity`,
described only by [an overlay](overlays.md), `hello-cargo.overlay.yml`:

```yaml
type: cargo
source: .
package: io.github.fmsouza.droidless.sample
cargo:
  label: Hello droidless
```

```bash
droidless run --config samples/hello-cargo/hello-cargo.overlay.yml --to check --version-code 1
```

## What the app must be

The app is a Cargo package whose library is a `cdylib` that uses
[`android-activity`](https://github.com/rust-mobile/android-activity) with its `native-activity`
feature, and exports `android_main`:

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
android-activity = { version = "0.6", features = ["native-activity"] }
```

```rust
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) { /* … */ }
```

The shell's one activity is Android's `NativeActivity`, which loads the library and calls it.

`prepare` reads `cargo metadata --format-version 1 --no-deps --offline --manifest-path Cargo.toml` in
the project and picks the package: `cargo.package` when set, else the **only** package of the
workspace with a `cdylib` target. The library's name is that target's `name`. When no package, or
several, qualify:

```text
[prepare] no package of the Cargo project has a cdylib target — add crate-type = ["cdylib"] to the app's [lib], or set cargo.package
[prepare] the packages a and b of the Cargo project each have a cdylib target — set cargo.package
[prepare] cargo.package names x, which is not a package of the Cargo project — set cargo.package to a
[prepare] the package a is outside the project <dir>, in <path> — point dir: at a directory that holds it, or build it from there
```

(exit 19). The package may be a member of a workspace, whose root may be above the project; the
package's own `Cargo.toml` must be inside the project. In Docker in place, the containers mount the
git checkout's root at `/work`, so a workspace root, a `Cargo.lock` or a `path` dependency above the
project is there as it is natively; never anything above the checkout. A project in no git
checkout mounts only itself, so its workspace root must be in it. With an
[overlay](overlays.md), the containers mount the work copy: its `source` must hold the workspace.

`cargo metadata` runs offline, so it asks for no network only when the project's
`rust-toolchain.toml` names a toolchain that is installed; otherwise rustup downloads it first.
Natively a failure is `[prepare] cargo metadata failed with exit <n> — install the project's
toolchain with rustup toolchain install, then run droidless run --from prepare`; in Docker the
toolchain volume allows the download.

## The `cargo:` keys

All are optional, and in a `droidless.yml` or an [overlay](overlays.md). `package:` (the app's
package name, as for every type) and `version:` (the version name; else the Cargo package's
version) are the project's own keys.

| Key | Default | Meaning |
|---|---|---|
| `cargo.package` | the only package with a `cdylib` | The Cargo package that is the app. |
| `cargo.abis` | `[arm64-v8a, armeabi-v7a, x86_64]` | What `cargo ndk` builds for: `arm64-v8a`, `armeabi-v7a`, `x86_64` or `x86`. Play requires 64-bit; 32-bit x86 is optional. Another name is `[config] cargo.abis in <file> names <abi>, which droidless does not build — use arm64-v8a, armeabi-v7a, x86_64 or x86`. |
| `cargo.minSdk` | `24` | The shell's `minSdk` and cargo-ndk's API level. At least 21 (`… the NDK builds for 21 or later — raise it`) and at most the platform droidless builds with, 36 (`… above the platform 36 droidless builds with — lower it`). |
| `cargo.label` | the Cargo package's name | The name under the icon. |
| `cargo.permissions` | none | Android permission names, one `<uses-permission>` each: letters, digits, `_` and `.`. |
| `cargo.res` | none | A directory of the project, copied to the shell's `res`. A `mipmap-*/ic_launcher.png` in it becomes the launcher icon. A relative path that stays in the project, and a directory: `[config] cargo.res names <path>, which is not a directory — fix cargo.res`. |

`gradle:` has no meaning here, because the shell is droidless's: `[config] gradle in <file> does not
apply to a cargo project — remove it` (exit 10). `package:` is required, from `droidless.yml`, the
overlay or `--app`.

## What `prepare` and `build` do

`prepare` runs `prepare.run`, then `cargo metadata`, then writes the shell into its stage directory,
`.droidless/build/prepare/shell/`, and records the app in the stage's `stage.json`:

```json
{
  "stage": "prepare",
  "type": "cargo",
  "docker": false,
  "cargo": {
    "package": "hello-cargo",
    "lib": "hello_cargo",
    "version": "0.1.0",
    "manifestPath": "Cargo.toml"
  }
}
```

(shortened; the record also has the fields every [`stage.json`](build.md#the-stages) has). The shell is:

- `settings.gradle` and `build.gradle`: one module, the Android Gradle plugin pinned
  (`SHELL_AGP` in [`crates/droidless-core/versions.env`](setup.md#the-pins), 9.5.3);
- the Gradle wrapper (`gradlew` and `gradle-wrapper.jar`, Apache-2.0, Gradle Inc.), embedded in droidless
  and the same files as `samples/hello-gradle`, with `gradle-wrapper.properties` pinning Gradle
  (`SHELL_GRADLE`, 9.6.0) and its SHA-256;
- `app/build.gradle`: the package as `namespace` and `applicationId`, `compileSdk` and `targetSdk` the
  platform droidless builds with, `minSdk` from `cargo.minSdk`, `ndkVersion` the pinned NDK, version
  code `1` (the init script sets the real one), no signing config, `jniLibs` from
  `src/main/jniLibs` and no Kotlin library;
- `app/src/main/AndroidManifest.xml`: `android:hasCode="false"`, one exported `NativeActivity` with
  the launcher intent filter and `android.app.lib_name` naming the library, the label, the
  permissions, and the icon when `cargo.res` has one.

`build` then removes the shell's `jniLibs`, so only this build's ABIs reach the bundle, runs

```text
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 24 -o <shell>/app/src/main/jniLibs build --release --locked --manifest-path Cargo.toml -p hello-cargo
```

with `ANDROID_NDK_HOME` set, and then the shell's wrapper with droidless's init script. A directory
on the way to `jniLibs` that is a symlink (a container can write below the project) is never
followed: the build stops with `[build] <dir> is a symlink, which droidless does not follow to
remove … — remove .droidless/build in the project, then run droidless run --from prepare` (exit
12). The result
is the same as any other build (see [`build`](build.md#the-result)). `build` before a finished
`prepare` is `[build] droidless prepare has not finished for this cargo project — run droidless run
--from prepare`. The shell's manifest holds the `cargo.minSdk` that `prepare` read, and the
libraries must be built for the same level, or devices the manifest admits could not load them: a
`cargo.minSdk` changed since is `[build] cargo.minSdk is 28, and droidless prepare wrote the shell
for 24 — run droidless run --from prepare` (exit 12). The other keys of `cargo:` (`label`,
`permissions`, `res`) also reach the app only through `prepare`. `--locked` means a `Cargo.lock` that does not match `Cargo.toml` fails the build:
commit it.

### What it needs

Natively: `cargo-ndk` (`cargo install cargo-ndk --locked`; `[prepare] cargo-ndk is not installed —
run cargo install cargo-ndk --locked`), the Rust target of each ABI (`aarch64-linux-android`,
`armv7-linux-androideabi`, `x86_64-linux-android`, `i686-linux-android`; `[prepare] the Rust
targets <t…> are not installed — run rustup target add <t…>`), and the SDK with the pinned NDK
(`setup --download`). droidless never installs a toolchain or a target for you. [`setup`](setup.md)
reports them.

`--docker` uses the **rust kit** (Rust with the four targets and `cargo-ndk`; [the
kits](docker.md#the-kits)), and `prepare` runs `rustup target add` for the project's ABIs first,
for a toolchain pinned by the project's own `rust-toolchain.toml`.

## What is not supported

- **C++, and `libc++_shared.so`.** The shell packages the libraries `cargo ndk` builds and nothing
  else.
- **GameActivity.** Only `NativeActivity`.
- **Java or Kotlin code, and a Gradle project of your own.** An app that needs them has a Gradle
  project; use `type: gradle`, and build its Rust with your own Gradle plugin.
- **Windows.** droidless builds on Linux and macOS ([systems](systems.md)).

## Exit codes

| Code | When |
|---|---|
| 10 | `config`: a `cargo:` key is not valid; `gradle:` in a cargo project; `cargo.res` is not a directory. |
| 12 | `build`: no finished prepare; `cargo ndk` or Gradle failed. |
| 19 | `prepare`: `cargo metadata` failed, or no package, or several, is the app; `cargo-ndk` or a target is missing. |
| 64 | `usage`: no `--app` and no `package:`. |
