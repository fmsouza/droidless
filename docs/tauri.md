# Tauri v2 apps (`type: tauri`)

A Tauri v2 app is a web frontend and a Rust crate in `src-tauri/`, with an Android Gradle project
that Tauri's own command line generates in `src-tauri/gen/android`. droidless runs Tauri's command
line for Android, and gets its Gradle to apply the same init script every other type uses, so the
bundle is built, checked and signed as any other.

```yaml
# droidless.yml, next to package.json and src-tauri/
type: tauri
package: com.example.notes
```

```bash
droidless setup
droidless run --to check
droidless run --docker --to check
```

## The sample

[`samples/hello-tauri`](../samples/hello-tauri/README.md) is a Tauri v2 app with a vanilla frontend,
described only by [an overlay](overlays.md), `hello-tauri.overlay.yml`:

```yaml
type: tauri
source: .
package: io.github.fmsouza.droidless.sample
build: next
```

```bash
droidless run --config samples/hello-tauri/hello-tauri.overlay.yml --to check --version-code 1
```

It builds in a work copy, and `git status samples/hello-tauri` stays clean.

## The command line it runs

droidless runs `<JS root>/node_modules/.bin/tauri` when `package.json` names `@tauri-apps/cli` in
`dependencies` or `devDependencies`. Otherwise, natively, it runs `cargo tauri`, and `cargo tauri
--version` must answer:

```text
[prepare] cargo tauri does not answer, and package.json names no @tauri-apps/cli — add @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked
```

(exit 19). In Docker only the first works: `[prepare] droidless runs Tauri's CLI from node_modules in
Docker — add @tauri-apps/cli to devDependencies`. A project with no `src-tauri/` is `[prepare]
<project> has no src-tauri — set type: tauri only for a Tauri project`.

## What `prepare` does

1. **The JavaScript install** and **`prepare.run`**, as for [React Native](react-native.md#the-javascript-install),
   when the project has a `package.json`.
2. **`tauri android init --ci --skip-targets-install`**, only when `src-tauri/gen/android` is absent.
   Tauri's tool needs `ANDROID_HOME` and `NDK_HOME`, which droidless gives it: natively from the SDK
   found as [`setup`](setup.md#which-sdk) finds it and its `ndk/<version>`, in Docker from the SDK
   pack. A NDK that is not there is `[sdk] the NDK <version> is not in <sdk> — run droidless setup
   --download` (exit 11).

If you commit `src-tauri/gen/android`, as Tauri's guides advise, there is nothing to generate. In a
[work copy](overlays.md#the-work-copy) the generated project stays after the first `prepare`; remove
`<work>/<dir>/src-tauri/gen/android` to make it again.

Natively, before anything runs, `prepare` checks the tools ([`setup`](setup.md#the-report) reports
the same rows): Node (and corepack for pnpm and yarn), the Tauri command line, and, when `rustup`
answers, that `rustup target list --installed` holds the four Android targets:

```text
[prepare] the Rust targets aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android are not installed — run rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

droidless never installs a toolchain or a target on your machine.

## What `build` does

`build` runs `tauri android build --aab --ci`, which builds the Rust library for all four targets
(`aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android`,
Tauri's default) and runs Gradle on `src-tauri/gen/android`, module `app`, variant `universalRelease`.
The bundle is `gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab`.
`NDK_HOME`, `ANDROID_HOME` and `JAVA_HOME` are set, and `env:` is given to it. After it, droidless
reads the bundle and checks it as for every type ([what is checked](build.md#what-is-checked-before-it-is-kept)).

### The init script reaches Tauri's Gradle through its home

Tauri runs Gradle itself and passes it no init script, and the arguments it takes go to cargo, not
to Gradle. So droidless uses Gradle's own hook: every `*.init.gradle` file in
`$GRADLE_USER_HOME/init.d/` is run as an init script. For this build `GRADLE_USER_HOME` is
**droidless's own Gradle home**, `~/.cache/droidless/gradle` (the volume `droidless-gradle` at
`/gradle` in Docker), which holds:

- `init.d/droidless.init.gradle`, a fixed two-line applier that applies the init script named by the
  variable `DROIDLESS_GRADLE_INIT`. That variable names this run's own script (the same
  [init script](build.md#the-init-script) with this run's version code), so two builds at once never
  share values;
- `gradle.properties` with `android.builder.sdkDownload=false`, which keeps the setting that every
  other type gets as a `-P` argument, because the Gradle home's file wins over the project's.

The cost: **a Tauri build uses droidless's Gradle home, not `~/.gradle`**, so your own
`~/.gradle/gradle.properties` is not read, and a first build downloads Gradle and its dependencies
again.

### Signing and the version code

Tauri's template has no `signingConfig`, so a release is unsigned unless the project followed
[Tauri's signing guide](https://v2.tauri.app/distribute/sign/android/), whose `signingConfigs.release`
droidless's init script switches off. droidless signs the bundle in [its own stage](signing.md#sign).

The guide's `app/build.gradle.kts` reads `keystore.properties` while Gradle configures the project,
**before the init script can help**, so a project without that file fails there. Guard the read with
`exists()`:

```kotlin
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties()
if (keystorePropertiesFile.exists()) {
    keystoreProperties.load(FileInputStream(keystorePropertiesFile))
}
```

and create the `release` signing config only inside that `if`. Tauri derives a version code from
`version`; the init script overrides it, and `build` checks the bundle carries the one droidless set,
and is unsigned.

### What is not verified

- **Stripping.** Tauri's template names no `ndkVersion`, so the Android Gradle plugin's strip step
  looks for its default NDK. When that NDK is not in the SDK, the plugin probably only warns and ships
  the libraries unstripped. That is read from the plugin's behaviour, not observed; the Gradle log of
  [acceptance G6](acceptance-m8.md) is where it would show.
- **`local.properties`.** droidless refuses a build whose `src-tauri/gen/android/local.properties`
  names an SDK other than the one it chose (`[sdk]`, exit 11). Whether Tauri writes one is recorded by
  G6.

## Docker

`--docker` uses the **node-rust kit**: the build image with Node.js 24, Rust with the four targets,
and `cargo-ndk` ([the kits](docker.md#the-kits)). `prepare` first runs `rustup target add` for the
four targets in `src-tauri/`, because a `rust-toolchain.toml` may name a toolchain that lacks them;
the toolchain's volume is droidless's own. The SDK pack gives the NDK, so `prepare` needs the pack
too. In a work copy nothing of the host's is touched. In place, the containers mount the git
checkout's root at `/work` (the app alone when it is in no checkout), so a Cargo workspace whose
root is above the JavaScript root builds as it does natively.

**In place, a Docker build writes Linux artifacts into `src-tauri/target`, next to your host's.**
cargo keeps them apart by hash, so neither breaks the other, but the directory grows by a second
build's worth. Use an overlay, or accept that.

## Exit codes

| Code | When |
|---|---|
| 10 | `config`: `env:` names what it may not. |
| 11 | `sdk`: the NDK is not in the SDK; `local.properties` names another SDK. |
| 12 | `build`: Tauri's command or Gradle failed; the bundle is not the one asked for. |
| 19 | `prepare`: no `src-tauri`; no Tauri command line; a missing tool or target; a step failed. |
