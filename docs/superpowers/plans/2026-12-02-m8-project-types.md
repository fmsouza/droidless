# droidless Milestone 8 (Other project types) Implementation Plan

Amended by the pre-flight ([docs/superpowers/ledgers/m8-project-types-preflight.md](../ledgers/m8-project-types-preflight.md), rulings 1–50).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `droidless run` builds React Native (Expo and bare), Tauri and plain Cargo apps as it builds
Gradle apps, natively on a Mac or Linux and in Docker, with the version code set and Gradle's
signing switched off by the same init script; an overlay (`--config <file>`) describes an app
without writing into its repository, building it from a work copy; a sample of each type lives under
`samples/`.

**Architecture:** No new crate. `droidless-manifest` gains the overlay file and the new
`droidless.yml` keys. `droidless-build` gains the type logic: a neutral `Step`/`Tool` description of
every command a prepare or build stage runs (turned into a host `Command` or a `docker run`), the
work copy sync, the per-type layout (where the Gradle project is, which module and variant), and one
module per type (`node.rs`, `tauri.rs`, `cargo.rs`). `droidless-sdk` learns what each type needs
from the SDK (NDK, CMake) and builds "kit" images (Node, Rust) on top of M7b's base image, still with
nothing of Google's SDK inside. The CLI's `prepare` and `build` dispatch on the type; every command
accepts `--config`.

**Tech Stack:** Rust 2024, **no new external crate** (`serde_json` reads `package.json` and
`cargo metadata`; `serde-saphyr` the overlay). Child processes, all through `ProcessRunner`: `git`
(work copy), `node`/`npm`/`corepack` and Expo's CLI, Tauri's CLI, `cargo`/`cargo-ndk`/`rustup`, the
Gradle wrapper. Docker kits: Node.js 24 LTS from nodejs.org, `rustup-init` from static.rust-lang.org,
`cargo-ndk` from crates.io, each pinned by version and SHA-256 or `--locked`.

**Spec:** [`docs/superpowers/specs/2026-11-30-droidless-design.md`](../specs/2026-11-30-droidless-design.md)
("Project files" for `type:` and overlays, "Build, check, sign, upload" for the prepare stage and
the project types table, "Commands" for `--config <overlay>`, "Goals", "Constraints", "Tests and
acceptance"). Roadmap: [`2026-11-30-roadmap.md`](2026-11-30-roadmap.md) ("Rules for every
milestone", "Milestone 8"). M7: [M7a](2026-12-01-m7a-build-sign.md) and
[M7b](2026-12-01-m7b-docker.md); their Decisions are cited as "M7a Dn" and "M7b Dn" and their Global
Constraints hold. M8 runs on a branch `m8/project-types` cut from `main` after M7's squash merge
(`f259139`). Where this plan and the code disagree about a name or a signature, the code is right
unless a step here says to change it.

## Carried from M7

| Item | Where |
|---|---|
| Flaky `session_refuses_before_the_script_runs_when_there_is_no_terminal` (times out under load; M7a and M7b CI runs, [M7b ledger](../ledgers/m7b-docker.md) line 79) | Task 0, part 0.1 |
| M7a M8-1: a failed delete of `<file>.partial` on a hash mismatch hides the exit-11 error ([ledger](../ledgers/m7a-build-sign.md) line ~74, [final review](../ledgers/m7a-build-sign-final-review.md) ~L202) | Task 0, part 0.2 |
| M7a M8-2: the status is checked after a non-2xx body is streamed to `.partial` | **Kept** (D20): fixing it changes `Transport::stream`'s contract for every caller; the body lands in `.partial` and is removed |
| M7a M8-3: `.map_err(\|failure: Failure\| Error::from(failure))` | Task 0, part 0.2 |
| M7b N6: the build container runs droidless's own image without `--pull never` ([re-review](../ledgers/m7b-docker-final-rereview.md), "N6") | Task 0, part 0.3 |
| M7b re-review Minor 1 (the `setup --docker` report's probe depends on the base being in the store), Minor 3 (`sign_image`'s stale doc comment; `Context::require_amd64` picks its base by another rule than the sign container), Minor 4 (the exit-127 text names a virtual machine on Linux) | Task 0, part 0.3 |
| M7b re-review Minor 2 (the early probe changes the order of some refusals on Linux arm64) | **Kept**: moving the probe after the cheap local refusals touches every Docker entry point, the probe sends no secret, and the probe must still precede `own_image`, `build_image` and the pack read |

## Decisions

Each line is a ruling: what — why — cost if wrong.

| # | Ruling |
|---|---|
| D1 | **An overlay is a `droidless.yml` kept outside the app, plus where the app is.** Its keys are every key of `droidless.yml` plus `source` (required: the app's directory) and `dir` (the project inside `source`, default `.`); `type` is required in an overlay. Relative paths resolve against the overlay file's directory; a leading `~/` is the user's home as `Dirs` finds it (`HOME`, `USERPROFILE` on Windows), because the store and release commands read `--config` on every system. Unknown keys are refused (as `droidless.yml`). `source` or `dir` in a `droidless.yml` is `[config] source and dir belong to an overlay — remove them from droidless.yml, or pass the file with --config` (10). With `--config`, a `droidless.yml` in the source is not read, and a line says so. `--config` conflicts with `--project` (clap, 64). The spec lists `type`, `source`, `package`, `env`, `prepare.run`; the overlay takes every key because it describes the app instead of `droidless.yml` — cost: none. |
| D2 | **`env:` and `prepare.run` are keys of `droidless.yml` too.** `env:` is a map of plain variables given to every prepare and build tool; names match `^[A-Za-z_][A-Za-z0-9_]*$`; refused are the names droidless sets (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, `ANDROID_NDK_HOME`, `NDK_HOME`, `JAVA_HOME`, `GRADLE_USER_HOME`, `PATH`, `HOME`, `CI`, `CARGO_HOME`, `RUSTUP_HOME`, `COREPACK_HOME`, `npm_config_cache`, any `DROIDLESS_*`) and any name `looks_secret_name` matches (broader on purpose than `droidless-http`'s `SECRET_WORDS` and lanekeep's `secret-fields`, and kept apart from them): `[config] env in <file> names <NAME>, which looks like a secret; droidless gives a build no secret — remove it` (10). Values are never printed (`inspect` lists names). `prepare.run` is a list of shell commands run with `sh -c` in the project, after the JS install and before `expo prebuild`/`tauri android init`/the shell (xless's order), with no secret — none. |
| D3 | **The work copy.** `--config <dir>/<name>.yml` builds in `<cache>/work/<name>` (`<name>` is the file name without its last extension, `[A-Za-z0-9._-]{1,64}`, else `[config] the overlay's file name <x> cannot name a work copy — rename it with letters, digits, ., _ and -` (10)); the project is `<work>/<dir>`. `prepare` syncs it: the files `git -C <source> ls-files -z` lists (tracked, with their working-tree content; the source must be in a git checkout, else `[prepare] <source> is not in a git checkout; droidless copies an overlay's tracked files — commit the app to git, or build it in place with droidless.yml` (19)), copied when absent or when size, SHA-256 or executable bit differs, with mode 0755 when the source file is executable else 0644; a tracked file deleted from the working tree (still listed by `ls-files`) is skipped with a line saying so, not an error; the sync never follows a link in the work copy: it removes the link and copies afresh; files listed by the last sync (`<work>/.droidless/synced`, one path per line) and no longer tracked are removed, each path read from `synced` first passing the check git's paths pass (relative, no `..`, no root, no prefix), else `[prepare] <work>/.droidless/synced names <path>, outside the work copy — remove <work>` (19), because every prepare and build tool (and a container at `/work`) can write that file and must not steer a host deletion; everything else in the work copy (`node_modules`, a generated `android/`, `target/`, `.droidless/build`) is kept. A tracked symlink or submodule is `[prepare] <path> in <source> is a symlink (or a submodule); droidless copies files only — replace it with a file, or build in place` (19). The first sync writes the canonical source to `<work>/.droidless/source`; another source is `[prepare] the work copy <work> was synced from <a>, not <b> — rename one overlay file, or remove <work>` (19). Prepare and build of an overlay hold `<work>/.droidless/lock` (`create_new`) while they run; two runs of one overlay at once would share the work copy, so the second is `[prepare] another droidless is using <work> — wait for it, or remove <work>/.droidless/lock` (19). Nothing is ever written under `source` (xless's rule) — none. |
| D4 | **`play/` of an overlay is the overlay's directory's `play/`.** Store, release, provision, testing and `upload`'s release notes read `<overlay dir>/play`; `.droidless/build` lives in the work copy. `docs/overlays.md` says to keep each overlay in its own directory — cost: two overlays in one directory share a listing. |
| D5 | **One description for every tool droidless runs.** `Tool { program, args, dir (relative to the prepare's root: the work copy, or the topmost of the project and the JS root; never `..`), env, capture }` and `Step { what, tool }` in `droidless-build`; `host_command` makes a `Command` (`EnvPolicy::Tool`, scrubbing the upload key's names as M7a D14, plus `ANDROID_HOME`, `ANDROID_SDK_ROOT`, `JAVA_HOME`, `ANDROID_NDK_HOME`/`NDK_HOME` when an NDK is needed, plus `env:`; `Streams::Stderr` unless `capture`); `tool_container_command` makes the `docker run` (Task 9). A failed step is `[prepare] <what> failed with exit <n> — read its output above, fix it, then run droidless run --from prepare` (19) or `[build] … --from build` (12); `<what>` holds `prepare.run` text, so it goes through `quoted`. `host_command(root, …)` and every step maker take that one root. `--dry-run` lists each step's `what` and its program and arguments, never an `env:` value — none. |
| D6 | **Where each type's Gradle project is** (`gradle.dir`, new, relative, no `..`, overrides the default; `gradle.module` and `gradle.variant` as in M7): `gradle` `.`/`app`/`release`; `react-native` `android`/`app`/`release`; `tauri` `src-tauri/gen/android`/`app`/`universalRelease` (Tauri's output `gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab`, source: https://v2.tauri.app/distribute/google-play/); `cargo` `.droidless/build/prepare/shell`/`app`/`release`, and any `gradle:` key in a cargo project is `[config] gradle in droidless.yml does not apply to a cargo project — remove it` (10). The project's `local.properties` check (M7a D8), SDK discovery's `sdk.dir` candidate (`places`, spec L591–593) and M7b's Docker refusal look in the Gradle directory — none. |
| D7 | **What each type needs from the SDK.** `Requires { ndk, cmake }` joins `project_needs`: `gradle` detects native code as M7a D9; `react-native` always needs the NDK (React Native builds the app's C++ through CMake: its Gradle plugin sets `externalNativeBuild.cmake.path` and no CMake version, `NdkConfiguratorUtils.kt` in facebook/react-native) and `cmake;<SDK_CMAKE>`, `SDK_CMAKE=3.22.1` in `versions.env`, AGP's default when a project names none **(unverified: Google's page still says 3.10.2; acceptance G3 records what Gradle asked for)**; `tauri` and `cargo` always need the NDK. The scan reads the app module only: a library module that pins its own `externalNativeBuild.cmake.version` (Reanimated has done so) is not seen, Gradle reports it, and `docs/react-native.md` says so. When a value in the module's file is not a literal, the scan also reads the Gradle root's `build.gradle(.kts)` assignments `compileSdkVersion`, `buildToolsVersion`, `ndkVersion` (React Native's template keeps them in `buildscript.ext`, source: react-native-community/template `android/build.gradle`). Before `expo prebuild` or `tauri android init` has made the Gradle project, the pins are used with the message `<dir> does not exist yet; droidless uses the pinned packages — run droidless prepare, then droidless setup, for the project's own` — cost: a `setup --download` before `prepare` may install a package the project does not use. |
| D8 | **The JavaScript install.** The JS root is the nearest directory at or above the project holding `package.json` and a lockfile, never above the work copy or the git checkout's root. `package-lock.json` → `npm ci --no-audit --no-fund`; `pnpm-lock.yaml` → `corepack pnpm install --frozen-lockfile`; `yarn.lock` → `corepack yarn install --immutable` when `packageManager` names yarn 2 or later, else `corepack yarn install --frozen-lockfile`; the pnpm and yarn steps get `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` in their `env`, so corepack never waits on the terminal natively; `bun.lock`/`bun.lockb` alone is `[prepare] droidless installs with npm, pnpm or yarn, not bun — commit one of their lockfiles` (19); `package.json` without a lockfile is `[prepare] <dir> has package.json but no lockfile — commit package-lock.json, pnpm-lock.yaml or yarn.lock` (19). It always runs in a work copy and in Docker; in place, natively, only when `node_modules` is absent or empty (else `Using the project's node_modules.`), so droidless never wipes a developer's `node_modules` — cost: a stale in-place `node_modules` builds as the developer's own would. |
| D9 | **Expo and bare React Native** (settles the roadmap's Expo prebuild question). A `react-native` project is Expo when `package.json`'s `dependencies` or `devDependencies` names `expo`. Expo with no tracked `android/` (for an overlay, no synced path under `<dir>/android/`; in place, `git ls-files -z -- android` empty, or no checkout and no `android/`; git never runs in a work copy) is Continuous Native Generation: prepare runs `<js root>/node_modules/.bin/expo prebuild --platform android --no-install --clean` with `CI=1`, `EXPO_NO_TELEMETRY=1`, `EXPO_NO_GIT_STATUS=1` (sources: https://docs.expo.dev/workflow/prebuild/ for the flags, https://docs.expo.dev/more/expo-cli/ for the variables: `CI` makes the CLI "fail on non-optional prompts"). In place, `EXPO_NO_GIT_STATUS=1` removes Expo's own warning before `--clean` deletes `android/`; for CNG `android/` is generated, and `docs/react-native.md` says that an in-place prepare regenerates it and loses edits there. Prebuild needs Node, the installed `node_modules` and the npm registry (the template `expo-template-bare-minimum`), and **no Expo account, `EXPO_TOKEN` or EAS credential**: neither page names one for prebuild, and EAS credentials belong to EAS Build and Submit, which droidless does not use. So prebuild meets the build stage's no-secrets rule. A project whose app config or config plugins read a secret (an `app.config.js` reading an API key, Sentry's upload during Gradle) gets none from droidless: `env:` refuses secret names (D2), and `docs/react-native.md` names `SENTRY_DISABLE_AUTO_UPLOAD=true` as the usual answer. Expo with a tracked `android/`, and bare React Native, skip prebuild and build as Gradle in `android/`; bare without `android/` is `[prepare] <project> is a React Native project without android/ — add the android project, or add expo and let droidless run expo prebuild` (19). React Native's Gradle runs Node to bundle the JavaScript, so `node` must be on `PATH` (natively) or in the image (Docker) — cost: a project needing a build-time secret does not build with droidless, which the spec intends. |
| D10 | **Tauri v2** (settles "Tauri v2's requirements and its signing" below). The CLI is `<js root>/node_modules/.bin/tauri` when `package.json` names `@tauri-apps/cli`, else natively `cargo tauri` (`cargo tauri --version` must answer), and in Docker `[prepare] droidless runs Tauri's CLI from node_modules in Docker — add @tauri-apps/cli to devDependencies` (19). Prepare runs `tauri android init --ci --skip-targets-install` when `src-tauri/gen/android` is absent (no `src-tauri/` is `[prepare] <project> has no src-tauri — set type: tauri only for a Tauri project` (19)); prepare gives `tauri android init` `ANDROID_HOME` and `NDK_HOME` (cargo-mobile2's check: "The NDK_HOME environment variable isn't set"), natively from the SDK found as `build_tools` finds it and its `ndk/<project_needs(…).ndk>` (the pins before `gen/android` exists), a missing NDK being `[sdk] the NDK <v> is not in <sdk> — run droidless setup --download` (11), and in Docker from the pack. Build runs `tauri android build --aab --ci` (all four targets, Tauri's default) with `NDK_HOME` and `ANDROID_HOME` set (source: https://v2.tauri.app/start/prerequisites/: JAVA_HOME, ANDROID_HOME, NDK_HOME; targets `aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android`). Tauri runs Gradle itself and passes it no init script, and its `[ARGS]` go to cargo, not Gradle (`crates/tauri-cli/src/mobile/android/build.rs`). So droidless uses Gradle's own hook: the files in `$GRADLE_USER_HOME/init.d/` are run as init scripts, listed as `*.init.gradle(.kts)` (source: https://docs.gradle.org/current/userguide/init_scripts.html). Tauri's build gets `GRADLE_USER_HOME=<cache>/gradle` (natively; `/gradle` in Docker), whose `init.d/droidless.init.gradle` (a name both readings accept) is a fixed applier, `def s = System.getenv('DROIDLESS_GRADLE_INIT'); if (s) { apply from: s }`, and `DROIDLESS_GRADLE_INIT` names the run's own init script (M7a D12), so two builds at once never share values; and `gradle.properties` = `android.builder.sdkDownload=false` (the Gradle home's file wins over the project's), which keeps M7a's `-Pandroid.builder.sdkDownload=false` for the one type whose Gradle droidless does not run. Signing: Tauri's template has no `signingConfig` (`crates/tauri-cli/templates/mobile/android/app/build.gradle.kts`), so a release is unsigned unless the project followed https://v2.tauri.app/distribute/sign/android/, whose `signingConfigs.release` the init script nulls (M7a D12) and M7a D13 verifies; its `keystore.properties` read runs at configuration, before the init script can help, so the docs say to guard it with `exists()`. The version code: Tauri derives one from `version` (same Google Play page); the init script overrides it and D13 checks — cost: natively Tauri builds use droidless's Gradle home, not `~/.gradle` (its `gradle.properties` is not read), which `docs/tauri.md` says. |
| D11 | **The Cargo-to-Gradle shell** (settles roadmap question 1). A pure-Rust app is a `cdylib` using `android-activity` with its `native-activity` feature and `#[unsafe(no_mangle)] fn android_main(app: AndroidApp)` (source: https://github.com/rust-mobile/android-activity, which recommends a Gradle build with cargo-ndk). Prepare reads `cargo metadata --format-version 1 --no-deps --offline --manifest-path <project>/Cargo.toml` (captured; no network only when the project's `rust-toolchain.toml` names an installed toolchain, else rustup downloads one first: natively a failure is `[prepare] cargo metadata failed with exit <n> — install the project's toolchain with rustup toolchain install, then run droidless run --from prepare` (19), and in Docker D15's rustup volume allows the download) and picks `cargo.package`, else the only package with a `cdylib` target (none or several is `[prepare] … — set cargo.package` (19)); the library's name is that target's `name`. It writes the shell into `prepare.partial/shell/`: `settings.gradle` (`pluginManagement { repositories { google(); mavenCentral() } }`, `dependencyResolutionManagement` with `FAIL_ON_PROJECT_REPOS` and `google()`, `mavenCentral()`, `include ':app'`, as `samples/hello-gradle/settings.gradle.kts`), `build.gradle` (`plugins { id 'com.android.application' version '<SHELL_AGP>' apply false }`), `gradle/wrapper/gradle-wrapper.properties` (`SHELL_GRADLE` with `distributionSha256Sum` `SHELL_GRADLE_SHA256`), `gradlew` and `gradle/wrapper/gradle-wrapper.jar` embedded in droidless from `crates/droidless-build/shell/` (the same files as `samples/hello-gradle`, Apache-2.0, Gradle Inc.; checked by CI's wrapper validation), and `app/build.gradle` (`namespace` and `applicationId` the package, `compileSdk`/`targetSdk` `SDK_PLATFORM`, `minSdk` `cargo.minSdk` default 24, `ndkVersion` `SDK_NDK`, `versionCode 1`, `versionName` `version:` else the Cargo package's version, no signing config, `jniLibs.srcDirs = ['src/main/jniLibs']`, `enableKotlin = false` as the sample has with AGP 9, so no Kotlin library is downloaded) and `app/src/main/AndroidManifest.xml`: `android:hasCode="false"`, one `android.app.NativeActivity` exported with the launcher intent filter, `<meta-data android:name="android.app.lib_name" android:value="<lib>"/>` (source: https://developer.android.com/reference/android/app/NativeActivity, `META_DATA_LIB_NAME`), `android:label` `cargo.label` (default the Cargo package name, XML-escaped), one `<uses-permission>` per `cargo.permissions`, and `android:icon="@mipmap/ic_launcher"` only when `cargo.res` (a directory copied to `app/src/main/res`) holds `mipmap-*/ic_launcher.png`. Build removes `<shell>/app/src/main/jniLibs` (`fs::remove_tree`), so only this build's ABIs reach the bundle, then runs `cargo ndk -t <abi>… -P <minSdk> -o <shell>/app/src/main/jniLibs build --release --locked --manifest-path <Cargo.toml> -p <package>` with `ANDROID_NDK_HOME` (source: https://github.com/bbqsrc/cargo-ndk: `-t`, `-o` "in the layout expected by Android", `ANDROID_NDK_HOME`, rustup targets needed), then the shell's wrapper with M7a's init script, so the version code and name and signing-off go through the same path. ABIs: `cargo.abis`, default `[arm64-v8a, armeabi-v7a, x86_64]` (Play requires 64-bit; 32-bit x86 is optional, `x86` accepted). C++ (`libc++_shared.so`) and GameActivity are not supported (docs) — cost: an app needing Java code needs a Gradle project of its own, `type: gradle`. |
| D12 | **Native tool checks run in `prepare`, and `setup` reports them.** `react-native`: `node --version`, and `corepack --version` when the lockfile is pnpm's or yarn's (Node 25 and later no longer bundle corepack); `tauri`: the CLI of D10 and, when `rustup` answers, `rustup target list --installed` holding the four targets; `cargo`: `cargo ndk --version` and the targets of its ABIs. Missing: `[prepare] node is not on PATH — install Node.js 22 or later`; `[prepare] corepack is not on PATH — install it with npm install -g corepack, or use Node.js 24`; `[prepare] cargo-ndk is not installed — run cargo install cargo-ndk --locked`; `[prepare] the Rust targets <t…> are not installed — run rustup target add <t…>` (19). Natively droidless never installs a toolchain or target for the user. `setup`'s report gains `tools: [{name, found, version, fix}]` and `ready` counts them — none. |
| D13 | **Build needs a finished prepare for every type but `gradle` in place.** Prepare's `stage.json` gains `type`, `docker` (whether prepare ran in Docker) and, for `cargo`, `cargo: {package, lib, version, manifestPath}` (`manifestPath` relative to the project; Task 7); `build` of a non-`gradle` project, or of any overlay, without a prepare record of the same type (or, for `cargo`, without its `cargo`) is `[build] droidless prepare has not finished for this <type> project — run droidless run --from prepare` (12). Such a build in the other mode than its prepare would use the other system's `node_modules` and Tauri CLI binaries: `[build] droidless prepare ran in Docker for this project, and this build does not — run droidless run --from prepare` (12), and conversely `[build] droidless prepare ran natively for this project, and this build runs in Docker — run droidless run --docker --from prepare` (12). A `gradle` project in place keeps M7's behaviour (prepare optional) — none. |
| D14 | **Kit images.** M7b's image stays the base. Three kits are built on it, on demand, as M7b D10 builds the base: `node` (react-native), `rust` (cargo), `node-rust` (tauri: `rust` built on `node`). `crates/droidless-sdk/docker/node.Dockerfile`: `apt-get install -y --no-install-recommends ca-certificates curl xz-utils`, Node.js `NODE_VERSION` (24 LTS) `linux-x64` tarball from `https://nodejs.org/dist/v<v>/` checked with `sha256sum -c` against `NODE_SHA256_LINUX_X64`, `corepack enable`, `ENV npm_config_cache=/npm COREPACK_HOME=/npm/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0`, `mkdir -m 1777 /npm`. `rust.Dockerfile`: `ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH` (as the official rust image), `gcc libc6-dev` (build scripts link on the host), `rustup-init` `RUSTUP_VERSION` from `https://static.rust-lang.org/rustup/archive/<v>/x86_64-unknown-linux-gnu/rustup-init` checked against `RUSTUP_INIT_SHA256_LINUX_X64`, `--profile minimal --default-toolchain IMAGE_RUST --target ${RUST_TARGETS}`, `cargo install cargo-ndk --version ${CARGO_TOOL_VERSION} --locked` (the build argument is `ARG CARGO_TOOL_VERSION`, passed by the host from the pin `CARGO_NDK_VERSION`, so no argument name holds `ndk`; no comment in a kit Dockerfile names Android), then `rm -rf /usr/local/cargo/registry`, `mkdir -m 1777 /usr/local/cargo/registry /usr/local/cargo/git`, `chmod -R a+rwX /usr/local/rustup` (so `--user` can add a project-pinned toolchain's targets), and `chmod 1777 /usr/local/cargo` (cargo takes its lock `$CARGO_HOME/.package-cache` in `CARGO_HOME`'s root, which `--user` must write). The Rust targets come in as the build argument `RUST_TARGETS` from `pub const RUST_ANDROID_TARGETS: [&str; 4]` in `droidless-sdk`'s `docker.rs` (`droidless-build` depends on `droidless-sdk`, not the reverse; `tauri.rs` uses it as `TAURI_TARGETS`). The tag is `droidless:<version>-jdk<major>-<kit>-<12 hex of SHA-256(every Dockerfile of the chain ‖ base pin ‖ the kit's pins ‖ RUST_ANDROID_TARGETS for a rust layer)>`, labelled as M7b D10; the base's tag has no kit segment and stays M7b's `droidless:<version>-jdk<major>-<12 hex>`. The pins (`versions.env`, each with the date read): `NODE_VERSION`, `NODE_SHA256_LINUX_X64` (from `https://nodejs.org/dist/latest-v24.x/SHASUMS256.txt`), `RUSTUP_VERSION`, `RUSTUP_INIT_SHA256_LINUX_X64` (the `.sha256` beside the file), `IMAGE_RUST` (the workspace's `rust-toolchain.toml` channel), `CARGO_NDK_VERSION` (crates.io; 4.1.2 when this plan was written). M7b D3's word scan runs on every Dockerfile after removing exactly the token `cargo-ndk` (a crates.io tool that drives the pack's NDK and holds none of it), the only token ever removed; the word list is never widened without a ruling; the image scan runs on every kit in CI. The sign container keeps the base image — cost: a kit build takes minutes once per pin change. |
| D15 | **Container caches and `node_modules`.** Volumes: `droidless-gradle` (M7b), `droidless-npm` at `/npm`, `droidless-cargo` at `/usr/local/cargo/registry`, and `droidless-rustup-<12 hex of the kit recipe>` at `/usr/local/rustup` (a new kit gets a new volume, so a stale toolchain never shadows the image's). In place, Docker mounts `droidless-node-<12 hex of SHA-256(canonical JS root)>` over `<JS root>/node_modules`, so the container's Linux packages never mix with the host's; before that container droidless creates `<JS root>/node_modules` with `fs::create_dirs` as the user, so Docker never makes it a root-owned, empty mount point (which `npm` could not write, and a native run would take for an install); a work copy needs none (its `node_modules` is never the host's). In Docker the JS install always runs (D8) and prepare runs `rustup target add <targets>` in the project before cargo or Tauri (a project's `rust-toolchain.toml` may name a toolchain without them; the volume is droidless's own). `clean --all` lists and removes `droidless-npm`, `droidless-cargo`, `droidless-rustup-*`, `droidless-node-*` with M7b D13's images and `droidless-gradle` — none. |
| D16 | **`local.properties` in Docker.** A Gradle directory whose `local.properties` says `sdk.dir=/opt/android-sdk` (the pack's path, which a tool run in the container may write) is accepted; any other `sdk.dir` keeps M7b D9's refusal — none. |
| D17 | **`run --docker` runs prepare's tools in containers.** The work copy sync stays on the host (files only); every `Step` of prepare and build runs through `tool_container_command` in the type's kit (or the project's `image:`), with the project's root mounted at `/work`, a network, no secret, `--pull never` for droidless's own images (Task 0's N6), the pack read-only, the volumes of D15 and `env:` as `-e NAME` with the value in the `docker` CLI's own environment (`EnvPolicy::Only` plus `Command::env`), so no value sits on `docker`'s argv, visible in `ps` (D2: values are never printed). Sign and upload are M7b's, unchanged — none. |
| D18 | **Samples.** `samples/hello-expo` (Expo, no `android/`, `droidless.yml`), `samples/hello-react-native` (bare, committed `android/` without `ios/`, `droidless.yml`), `samples/hello-tauri` (Tauri v2, vanilla frontend with no bundler, no `gen/android`, `@tauri-apps/cli` in devDependencies, described only by `samples/hello-tauri/hello-tauri.overlay.yml` with `source: .`), `samples/hello-cargo` (android-activity 0.6 native-activity, described only by `samples/hello-cargo/hello-cargo.overlay.yml`). Every sample's package is the test app's, `io.github.fmsouza.droidless.sample`; lockfiles committed; versions are the latest stable when the task runs, named in each `README.md` with the date. A sample with a release signing config (React Native's template signs release with `debug.keystore`) keeps it and drops the keystore file, so a green build proves the signing-off. The root `Cargo.toml` gains `exclude = ["samples"]`; `lanekeep.json` excludes `samples/**`; `typos.toml` excludes `samples/**/package-lock.json`, `samples/**/gradle-wrapper.jar` and `crates/droidless-build/shell/gradle-wrapper.jar`; `.gitattributes` gains `samples/**/package-lock.json linguist-generated=true -diff` and the same for `samples/**/Cargo.lock`. The controller's review package for Tasks 5–7 leaves out those lockfiles, `*.jar` and the Tauri icons with pathspecs and lists their paths, sizes and SHA-256s instead; GitHub's dependency graph will raise Dependabot alerts on the samples' npm packages, which are samples, not shipped code (`program.md` says so) — none. |
| D19 | **CI.** The `image` job builds and scans the base (17, 21) and the three kits (`setup --docker --image-only` on a scratch project of each type). The `sample` job stays gated on `vars.DROIDLESS_CI_ANDROID_SDK == 'accepted'` (M7a D33, the owner's answer is still pending) and becomes a matrix over `hello-gradle`, `hello-tauri` and `hello-cargo`, adding `actions/setup-node` (pinned SHA) and, for `tauri` and `cargo`, the Rust targets and `cargo install cargo-ndk --locked --version <pin>`. The runner's preinstalled SDK must hold `ndk;<SDK_NDK>` and `cmake;<SDK_CMAKE>`: the implementer checks the runner image's software list, names them in the job's comment; the react-native samples are left out of the matrix while the runner lacks `cmake;<SDK_CMAKE>` (image 20261122.23.1 has 3.31.5 and 4.1.2); CI never runs `sdkmanager`, and overriding CMake through `local.properties` or a sample's build file would prove a build no user runs — cost: no CI proof of a React Native build until GitHub's image carries CMake 3.22.1 (G4, G5 and G8 cover it). |
| D20 | **M7a M8-2 is kept** (Carried) — none. |

## The roadmap's "settle first" questions

1. **The Gradle shell `cargo` generates:** D11. A one-module AGP project with a `NativeActivity`
   (`hasCode="false"`, `android.app.lib_name` naming the cdylib), `jniLibs` filled by `cargo ndk`,
   Gradle and AGP pinned as in `samples/hello-gradle` (`SHELL_GRADLE=9.6.0`, `SHELL_AGP=9.5.3`), the
   wrapper embedded; version code and name and signing-off through M7a's init script. Sources:
   android-activity's README, cargo-ndk's README, the `NativeActivity` reference.
2. **Whether Expo's prebuild needs anything the build stage's no-secrets rule forbids:** D9. No:
   prebuild needs Node, the installed packages and the npm registry, and no Expo login, `EXPO_TOKEN`
   or EAS credential. Bare React Native has no prebuild and builds as Gradle in `android/`.
   Acceptance G4 records whether prebuild asked for anything or reached any host besides npm's.
3. **Tauri v2's requirements and its signing:** D10. NDK (`NDK_HOME`), the four Rust targets, Node
   for the npm CLI; Tauri's template is unsigned, the init script reaches Tauri's Gradle through
   `GRADLE_USER_HOME/init.d`, and droidless signs with `jarsigner` afterwards as for every type.
4. **Which of the owner's apps is the acceptance app for each type:** the owner's call, not decided
   here; it is G10 under "Waiting on the owner" (Task 11).

## Global Constraints

- The Global Constraints of M7a and M7b hold, with "How every task runs": tests first and failing;
  implement; the named tests pass with clippy clean; commit.
- **No new external crate.** Internal edges within M7a's ceiling: `droidless-build` gains
  `droidless-manifest` (already allowed). If a task seems to need more, stop and report.
- **No test runs a real tool.** `git`, `node`, `npm`, `corepack`, `expo`, `tauri`, `cargo`,
  `cargo-ndk`, `rustup`, Gradle and `docker` are scripted through `ScriptedProcessRunner` in every
  unit and CLI test; no test reaches the network. Real tools run only in CI's gated `sample` job, the
  `image` job's kit builds, and the owner's acceptance run.
- **Nobody but the user accepts a licence** (M7a D3, M7b D6): no task, test or CI job runs
  `sdkmanager` or `setup --download` for real; a kit Dockerfile installs nothing of Google's.
- **No secret reaches a prepare or build tool.** Every test that builds a step's command (host or
  container) asserts that no argument or `-e` holds an upload key name or password set through
  `child_env` (`droidless-build` unit tests: `child_env(&Env::from_pairs([...]), &command)`) or
  `Home::with_env` (CLI tests), and that `DROIDLESS_GRADLE_INIT` and `DROIDLESS_NO_SECRET_STORE=1`
  are the only `DROIDLESS_*` names a child gets.
- **The overlay's source is never written.** Every test that syncs or prepares from an overlay
  asserts the source tree's files and their contents unchanged.
- Test names `outcome_when_condition`, at most 90 characters; `// Arrange`, `// Act`, `// Assert`;
  sibling `*_test.rs`. Unix-only tests (modes, `sh`) are `#[cfg(unix)]`; paths are joined one part
  at a time; program names compared by `file_stem`.
- Every error `[stage] cause — fix` with exactly one ` — `. Exit codes: `[config]` 10, `[sdk]` 11,
  `[build]` 12, `[prepare]` 19, `[run]` and Docker 2, usage 64.
- **No new command.** Changed commands (`prepare`, `build`, `run`, `setup`, `inspect`, `clean`, and
  every command that refused `--config`) keep their registry rows (the registry test stays green);
  their docs, JSON and exit codes are written in Task 11; the reviews of Tasks 0–10 do not ask for
  docs pages. `prepare` changes files now, so its `--dry-run` lists the sync and the steps and
  changes nothing.
- **Nothing dead at a commit**: an item built in one task and read later carries
  `#[cfg_attr(not(test), expect(dead_code, reason = "<who reads it>"))]`, removed by the reader.
- A test found green on its first run is reported as "green on first run" with its reason.

**What M1–M7 give every task** (use without a "Consumes" line): everything listed in M7a's Global
Constraints, plus `droidless_build::{BuildDir, Partial, StageName, StageRecord, FileRecord,
GradleBuild, gradle_command, init_script, find_output, verify_built, BuildContainer,
build_container_command, build_container_failed, GRADLE_VOLUME}`; `droidless_sdk::{Docker, OwnImage,
ImageChoice, Pull, require_pack, pack_exists, PACK_VOLUME, PACK_PATH, project_needs, Needs,
Installed, missing, local_properties_sdk, check_local_properties, require_sdk, require_jdk}`;
`Context::{project_file, project_dir, play_dir, require_no_overlay, require_amd64}`;
`commands::{StageOutcome, stage_record, in_stage}`; `Home::project`.

## Review Focus

1. **An overlay's source written to**: the sync, `expo prebuild --clean`, `tauri android init`,
   Gradle or cargo run against the source instead of the work copy, a `dir:` with `..`, or a
   `synced` entry or a link that steers the sync outside the work copy (D3). Tasks 1, 3, 5, 6, 7
   each assert the source unchanged after their step.
2. **A secret in a prepare or build tool**: `env:` naming a secret, the upload key's custom name
   reaching `npm`/`expo`/`tauri`/`cargo`, a `-e` of a container holding one, an `env:` value on
   `docker`'s argv, or a `DROIDLESS_*` name other than `DROIDLESS_GRADLE_INIT` and
   `DROIDLESS_NO_SECRET_STORE`. Tasks 1, 3, 9.
3. **A bundle with the wrong version code, or signed**, from a tool droidless does not call Gradle
   through (Tauri): the init.d applier and `DROIDLESS_GRADLE_INIT` must reach Gradle, and M7a D13
   must still run on every type. Tasks 6, 7.
4. **Host and container files mixed**: a Mac `node_modules` used by the Linux container, a Linux
   `node_modules` left for a native build in a work copy, a build in the other mode than its
   prepare (D13), a root-owned `node_modules` mount point left in place (D15), a `local.properties`
   written in the container refused on the next run. Tasks 5, 9.
5. **Something of Google's SDK in a kit image**: an npm or cargo package bringing the NDK or
   `sdkmanager` in. Task 8 (the Dockerfile scan and CI's image scan of every kit).

## File structure

| Path | Responsibility |
|---|---|
| `crates/droidless-cli/tests/cli.rs`, `crates/droidless-sdk/src/install.rs`, `crates/droidless-build/src/container.rs`, `crates/droidless-cli/src/commands/{setup/docker,sign}.rs`, `crates/droidless-cli/src/context.rs` | carried items (Task 0) |
| `crates/droidless-core/src/{secret,fs,versions}.rs`, `crates/droidless-manifest/src/{project,overlay}.rs` | the model: keys, overlay, pins (Task 1; pins also Tasks 4, 7, 8) |
| `crates/droidless-cli/src/context.rs`, `context/api.rs`, `cli.rs`, every command calling `require_no_overlay` | `--config` (Task 2) |
| `crates/droidless-build/src/{steps,workcopy}.rs`, `crates/droidless-cli/src/commands/prepare.rs` | steps, the work copy, `prepare.run` (Task 3) |
| `crates/droidless-build/src/{layout,tools}.rs`, `crates/droidless-sdk/src/needs.rs`, `commands/{build,setup,inspect}.rs` | layout and needs per type (Task 4) |
| `crates/droidless-build/src/node.rs`, `samples/hello-expo`, `samples/hello-react-native` | React Native (Task 5) |
| `crates/droidless-build/src/tauri.rs`, `samples/hello-tauri` | Tauri (Task 6) |
| `crates/droidless-build/src/cargo.rs`, `crates/droidless-build/shell/`, `samples/hello-cargo` | Cargo (Task 7) |
| `crates/droidless-sdk/docker/{node,rust}.Dockerfile`, `crates/droidless-sdk/src/docker.rs`, `scripts/check-image-sdk-free.sh`, `.github/workflows/ci.yml` (`image`) | kits (Task 8) |
| `crates/droidless-build/src/container.rs`, `commands/{prepare,build,run,clean}.rs` | the types in Docker (Task 9) |
| `.github/workflows/ci.yml` (`sample`) | the gated sample matrix (Task 10) |
| `docs/{overlays,react-native,tauri,cargo}.md` and others, `docs/acceptance-m8.md`, `docs/superpowers/program.md`, `AGENTS.md` | Task 11 |

---

### Task 0: Carried from M7

#### Part 0.1: the flaky `session` test made deterministic

**Files:** `crates/droidless-cli/tests/cli.rs:272` (`session` module) and whatever the cause lives in
(`crates/droidless-cli/src/commands/session.rs`, `crates/droidless-cli/src/context.rs:364` `places`,
`crates/droidless-agent/src/`, `crates/droidless-vault/src/store.rs:192` `key_for`).

**Rules:** Use superpowers:systematic-debugging; find the cause before changing anything. The test
spawns the real binary with `env_clear`, no `XDG_RUNTIME_DIR` and no terminal, expecting exit 23
before the script runs; it has a 60 s `assert_cmd` timeout. Candidates to rule in or out, in order:
`vault.data_key()` → `cached_key` probing the agent or the kernel keyring through `places` (a
connect with retries through the real `Sleeper`); `pins_callers`; the runtime directory falling back
to a path whose probe waits. Reproduce under load first (e.g. `cargo nextest run -p droidless-cli
--test cli -E 'test(session_refuses)' --retries 0` 100 times in a loop while
`cargo nextest run --workspace --test-threads 64` runs), and time the binary's phases with
`--verbose`. The fix removes the wait at its cause (for example: no agent probe when the command
will refuse for want of a terminal, or a probe with no retry when no agent socket exists); raising
the timeout or `#[ignore]` is not a fix. If the binary is simply slow to start under load and no
wait exists to remove, record the measurements in the ledger and change no code: 0.1 then ends
without a commit, the test stays carried to M9, and M8 goes on (the program's stop criteria are
irreversible, security or outward actions, not a carried flaky test).

**Tests:** the existing test, unchanged in what it asserts; plus a unit test at the cause, named for
it (e.g. `data_key_asks_no_agent_when_no_terminal_and_no_socket`).

- [ ] Reproduce, measure, find the cause; write the unit test; see it fail.
- [ ] Fix; run the loop above 200 times under load: 0 failures, the test under 5 s each.
- [ ] Commit, with the subject chosen once the cause is known: `fix(<crate>): <what was removed>`.
  (No wait found: no code change, no commit; the ledger holds the measurements.)

#### Part 0.2: the tools download's two minors (M8-1, M8-3)

**Files:** `crates/droidless-sdk/src/install.rs:131–160`, `install_test.rs`.

**Rules:** on a hash mismatch, the `.partial` delete is best effort (`let _ = fs::remove(&partial);`)
and the exit-11 mismatch error is returned whatever the delete did; `.map_err(Error::from)`.

**Tests:** `fetch_reports_the_hash_mismatch_when_the_partial_cannot_be_deleted` (`#[cfg(unix)]`: a
test-local `Transport` whose `stream` writes the body and then makes the `downloads` directory
read-only, because `ScriptedTransport` has no hook between the stream and the answer; it asserts
exit 11 with the mismatch text whatever the delete did, and its comment says that a read-only
directory does not stop root, so under root (CI's Linux containers) the failed delete is not
exercised).

- [ ] Test red; fix; `cargo nextest run -p droidless-sdk` green.
- [ ] Commit: `fix(sdk): keep the hash mismatch error when cleanup fails`.

#### Part 0.3: M7b's N6 and Minors 1, 3, 4

**Files:** `crates/droidless-build/src/container.rs` (`BuildContainer`, `build_container_command`,
`build_container_failed`), `container_test.rs`; `crates/droidless-cli/src/commands/build.rs`
(`in_docker` sets the flag); `crates/droidless-cli/src/commands/setup/docker.rs:109` (the report's
probe); `crates/droidless-cli/src/commands/sign.rs` (`sign_image`'s doc comment, `jdk_major`);
`crates/droidless-cli/src/context.rs:279` (`require_amd64`); their tests.

**Interfaces:**

```rust
pub struct BuildContainer<'a> { /* M7b's fields */ pub own_image: bool }   // --pull never when true
pub(crate) fn jdk_major(jdk: Option<u32>) -> u32;   // sign.rs, now pub(crate): 21 for any jdk: above 17, else 17; Context::require_amd64 uses it
```

**Rules:** N6: `--pull never` before the image when `own_image`, as the sign container. Minor 1: the
`setup --docker` report probes with droidless's own tag when `image.present`, else the base. Minor 3:
the stale doc comment goes; `require_amd64` picks its base with `jdk_major`. Minor 4: the exit-127
fix names a virtual machine only when the host is macOS; on Linux it says `the image has no /bin/sh
for gradlew's shebang, or the project directory is not visible to docker`. These gradlew texts stay
the Gradle step's only; Task 9 maps a tool step's statuses.

**Tests:** `build_container_runs_only_an_image_that_is_here_when_the_image_is_droidless_own`;
`build_container_may_pull_when_the_image_is_the_projects_own`;
`setup_docker_report_probes_with_droidless_image_when_it_is_here` (Linux arm64 seams);
`require_amd64_probes_the_21_base_when_jdk_is_25`;
`build_container_failed_names_no_virtual_machine_when_the_host_is_linux`.

- [ ] Tests red; fix; `cargo nextest run -p droidless-build -p droidless-cli` green.
- [ ] Commit: `fix(build): never pull droidless's own image for a build`.

---

### Task 1: The model: new keys, the overlay, secret names

**Files:** Modify `crates/droidless-core/src/secret.rs`, `secret_test.rs`, `fs.rs`, `fs_test.rs`;
`crates/droidless-manifest/src/project.rs`, `project_test.rs`, `lib.rs`; create
`crates/droidless-manifest/src/overlay.rs`, `overlay_test.rs`.

**Interfaces (Produces):**

```rust
// droidless-core
pub fn looks_secret_name(name: &str) -> bool;   // secret.rs: case-insensitive, split on `_` and `-`; any word in
    // SECRET PASSWORD PASSWD PASSPHRASE TOKEN COOKIE KEY KEYSTORE CREDENTIAL CREDENTIALS PRIVATE AUTH;
    // its doc comment says why it is broader than droidless-http's SECRET_WORDS and lanekeep's
    // secret-fields (whole words, KEY, AUTH), so a reviewer does not merge the three
pub fn copy_with_mode(from: &Path, to: &Path, mode: u32) -> Result<u64>;   // fs.rs: as `copy`, then `set_permissions(mode)` so the
    // umask cannot narrow it (Unix; ignored on Windows)

// droidless-manifest project.rs: ProjectFile gains
pub source: Option<String>, pub dir: Option<String>,                  // overlay only (D1)
pub env: Option<BTreeMap<String, String>>, pub prepare: Option<PrepareSection>, pub cargo: Option<CargoSection>,
// GradleSection gains `pub dir: Option<String>`
#[serde(deny_unknown_fields)] pub struct PrepareSection { pub run: Vec<String> }
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CargoSection { pub package: Option<String>, pub abis: Option<Vec<String>>, pub min_sdk: Option<u32>,
                          pub label: Option<String>, pub permissions: Option<Vec<String>>, pub res: Option<String> }
pub fn relative_dir(value: &str, key: &str, file: &str) -> Result<PathBuf>;   // refuses by `Path::components` a `Prefix`, `RootDir`,
    // `ParentDir` or an empty path (so `C:x` and `\x` on Windows): [config] <key> in <file> must be a relative path inside the project — fix <key> (10)

// overlay.rs
#[derive(Debug, Clone)]
pub struct Overlay { pub file: PathBuf, pub name: String, pub source: PathBuf, pub dir: PathBuf, pub project: ProjectFile }
pub fn load_overlay(path: &Path, home: &Path) -> Result<Overlay>;   // `home`: `Dirs`' home, against which `~/` resolves (D1)
```

**Rules:** D1, D2, D3's name rule, D6's `gradle.dir`/cargo rule. `load_project` refuses `source`/`dir`
(D1's text) and checks `env:` (D2); `load_overlay` requires `type` (`[config] <file> names no type —
add type: gradle, react-native, tauri or cargo` (10)) and `source` (an existing directory after
resolution, else `[config] source in <file> is <path>, which is not a directory — fix source` (10)),
checks `env:`, `dir` through `relative_dir`, the name rule, and a cargo project's `gradle:` (D6).
`cargo.abis` values must be `arm64-v8a`, `armeabi-v7a`, `x86_64` or `x86`; `cargo.minSdk` must be
at least 21 (`[config] cargo.minSdk in <file> is <n>; the NDK builds for 21 or later — raise it` (10));
its ceiling, `SDK_PLATFORM`, is checked by the shell in Task 7.

**Tests:** `looks_secret_name_is_true_when_a_word_is_token_or_key` (`GITHUB_TOKEN`, `MAPS_API_KEY`,
`db-password`; false for `KEYBOARD_LAYOUT`, `MONKEY`, `FEATURE_X`);
`copy_with_mode_keeps_the_mode_given_when_copying` (`#[cfg(unix)]`, 0o755 asserted under the
process's own umask);
`load_project_reads_env_prepare_and_cargo_when_the_file_has_them`;
`load_project_is_exit_10_when_droidless_yml_names_source`;
`load_project_is_exit_10_naming_the_variable_when_env_holds_a_secret_name`;
`load_project_is_exit_10_when_env_names_android_home`;
`load_project_is_exit_10_when_gradle_dir_climbs_out_with_dotdot`;
`load_project_is_exit_10_when_a_cargo_project_has_a_gradle_section`;
`load_project_is_exit_10_when_cargo_abis_names_mips`;
`load_overlay_resolves_source_against_the_overlay_directory_when_relative`;
`load_overlay_expands_a_leading_tilde_to_home_when_source_starts_with_it`;
`load_overlay_is_exit_10_when_type_is_missing`;
`load_overlay_is_exit_10_when_source_is_not_a_directory`;
`load_overlay_is_exit_10_when_the_file_name_cannot_name_a_work_copy` (`my app.yml`);
`load_overlay_is_exit_10_when_a_key_is_unknown`;
`load_overlay_names_the_work_copy_after_the_file_when_it_ends_in_yml` (`hello-tauri.overlay.yml` →
`hello-tauri.overlay`).

- [ ] Tests red: `cargo nextest run -p droidless-core -p droidless-manifest` fails on the new names.
- [ ] Implement; the same command passes; clippy clean.
- [ ] Commit: `feat(manifest): read overlays and the env and prepare keys`.

### Task 2: Every command takes `--config`

**Files:** Modify `crates/droidless-cli/src/context.rs` and `context/api.rs` (remove
`require_no_overlay`), `cli.rs` (`GlobalArgs.config` `conflicts_with = "project"`), every command
file that calls `require_no_overlay` (list: `grep -rn require_no_overlay crates/droidless-cli/src`),
`commands/inspect.rs`, `commands/store.rs` (its direct `load_project` reads), and their tests;
`crates/droidless-cli/src/cli_test.rs`; `crates/droidless-manifest/src/project.rs` and
`commands/prepare.rs` (`type_name` moves to `ProjectType::name`).

**Interfaces:**

```rust
impl Context<'_> {
    pub(crate) fn overlay(&self) -> Result<Option<&Overlay>>;   // loaded once from --config, with `Dirs`' home (D1)
    pub(crate) fn work_copy(&self) -> Result<Option<PathBuf>>;  // <cache>/work/<name>, the sync root (D3); Task 3 makes it
                                                                // call droidless_build::work_copy_path(&self.dirs.cache, &name)
    // changed: project_file() → the overlay's ProjectFile when --config; project_dir() → <work>/<dir>
    //          (now Result<PathBuf>); play_dir() → <overlay dir>/play (D4)
}
// droidless-manifest: ProjectType derives no Serialize; the JSON `type` is its name
impl ProjectType { pub fn name(self) -> &'static str; }   // moved from prepare.rs's `type_name`
```

**Rules:** D1, D4. `project_dir` becomes fallible; every caller follows. `store.rs`'s direct
`load_project(&context.project_dir())` reads (`:28`, `:76`, `:387`) each become
`context.project_file()?`, so with `--config` no command reads the work copy's synced
`droidless.yml` (D1). A droidless.yml in the source is not read; `prepare` (Task 3) prints the line. `inspect` (project) gains `type`,
`overlay: {file, source, workCopy} | null` and `env: [names]` in its JSON; no value of `env:`.

**Tests:** `config_conflicts_with_project_when_both_are_given` (64, in `cli_test.rs`);
`next_build_reads_the_package_from_the_overlay_when_config_is_given`;
`store_validate_reads_play_beside_the_overlay_when_config_is_given`;
`store_validate_takes_the_package_from_the_overlay_when_the_source_has_droidless_yml`;
`release_status_takes_the_app_from_the_overlay_when_config_is_given`;
`check_reads_the_staged_work_copy_when_config_is_given`;
`inspect_lists_env_names_without_values_when_the_overlay_has_env`;
`project_file_ignores_droidless_yml_in_the_source_when_config_is_given`.

- [ ] Tests red; implement; `cargo nextest run -p droidless-cli` green (every former
  "overlays are not read yet" test is rewritten to its overlay behaviour, not deleted).
- [ ] Commit: `feat(cli): describe an app with an overlay through --config`.

### Task 3: Steps, the work copy and `prepare.run`

**Files:** Create `crates/droidless-build/src/{steps,workcopy}.rs` and their `_test.rs`; modify
`crates/droidless-build/src/lib.rs`, `Cargo.toml` (`droidless-manifest`, a comment);
`crates/droidless-cli/src/commands/prepare.rs`, `prepare_test.rs`; `crates/droidless-cli/src/context.rs`
(`Context::work_copy` calls `work_copy_path`, so one function computes the path).

**Interfaces (Produces):**

```rust
// steps.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool { pub program: String, pub args: Vec<String>, pub dir: PathBuf, pub env: Vec<(String, String)>, pub capture: bool }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step { pub what: String, pub tool: Tool }
#[derive(Debug)]
pub struct HostTools<'a> { pub sdk: Option<&'a Sdk>, pub jdk: Option<&'a Jdk>, pub ndk: Option<PathBuf>,
                           pub env: &'a [(String, String)], pub scrub: Vec<String> }
pub fn host_command(root: &Path, tool: &Tool, host: &HostTools<'_>) -> Command;   // D5
pub fn step_failed(stage: StageName, what: &str, status: i32) -> Error;           // D5's two texts
pub fn shown(tool: &Tool) -> String;   // program and args, space-joined, for dry runs and messages
pub fn run_steps(steps: &[Step], stage: StageName, run: &mut dyn FnMut(&Step) -> Result<Output>) -> Result<()>;
pub fn prepare_run_steps(commands: &[String]) -> Vec<Step>;   // `sh -c <cmd>`, what: "prepare.run: <cmd>"
// workcopy.rs
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Synced { pub copied: usize, pub removed: usize, pub unchanged: usize,
                    #[serde(skip)] pub tracked: Vec<PathBuf> }   // tracked: git's list, relative to the work copy (D9 reads it)
pub fn work_copy_path(cache: &Path, name: &str) -> PathBuf;   // <cache>/work/<name>, joined one part at a time
pub fn sync(runner: &dyn ProcessRunner, source: &Path, work: &Path, dry_run: bool) -> Result<Synced>;   // D3
#[derive(Debug)]
pub struct WorkCopyLock { /* the lock file's path */ }   // removes <work>/.droidless/lock when dropped
pub fn lock_work_copy(work: &Path) -> Result<WorkCopyLock>;   // D3: `create_new`; held → D3's 19
// commands/prepare.rs: prepare's own record, read by build with `BuildDir::record` (D13)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PrepareRecord { #[serde(flatten)] pub(crate) stage: StageRecord,
                                  #[serde(rename = "type")] pub(crate) kind: String }   // ProjectType::name; Task 7 adds
                                  // `cargo`, Task 9 adds `docker`
```

**Rules:** D3, D5, D13 (the record), D2's `prepare.run`. `sync` runs `git -C <source> ls-files -z`
(`EnvPolicy::Tool`, captured, 60 s) and `git -C <source> rev-parse --show-toplevel` (not a checkout →
D3's 19); paths with `..` or absolute from git are refused as a symlink is, and so is a path read
from `<work>/.droidless/synced` that fails the same check (D3's `synced` text, 19); the sync never
follows a link in the work copy (it removes the link and copies afresh). Prepare for every type
now: overlay → `lock_work_copy`, then sync (`Synced <c> files from <source> into <work> (<r>
removed).`); then the type's steps, which hold `prepare.run` at D2's place (for `gradle`,
`prepare.run` alone): the CLI runs `prepare_run_steps` itself only for `gradle`. Every step maker of
Tasks 5–7 takes the prepare's root (D5) and sets `Tool.dir` relative to it. The dry run lists the
sync (`would sync from <source> into <work>`, nothing written) and the steps. JSON: `{type, dryRun,
workCopy: {path, source, copied, removed, unchanged} | null, steps: [{what, command}], gradleDir}`;
Task 3 writes `gradleDir: null`, and Task 4 fills it from `layout`. Until Task 9, `run --docker` of
a non-`gradle` type is refused in prepare with `[prepare] droidless prepares a <type> project in
Docker from milestone 8's last step — leave out --docker` (19), so Tasks 5–7 never run host tools
under `--docker`.

**Tests:** `host_command_strips_the_upload_key_names_when_droidless_yml_names_a_custom_key`
(`MY_KEY`, `MY_KEY_PASSWORD` given to `child_env(&Env::from_pairs([...]), &command)`);
`host_command_passes_env_values_when_droidless_yml_has_env`;
`host_command_sets_both_ndk_variables_when_an_ndk_is_given`;
`step_failed_is_exit_19_naming_run_from_prepare_when_the_stage_is_prepare`;
`sync_copies_tracked_files_and_keeps_the_executable_bit_when_the_work_copy_is_new`
(`#[cfg(unix)]`; scripted `git` output; `gradlew` 0755);
`sync_removes_a_file_untracked_since_the_last_sync_when_run_again`;
`sync_keeps_node_modules_and_droidless_build_when_run_again`;
`sync_leaves_the_source_unchanged_when_it_copies`;
`sync_is_exit_19_when_the_work_copy_came_from_another_source`;
`sync_is_exit_19_when_the_source_is_not_in_a_git_checkout`;
`sync_is_exit_19_when_a_tracked_path_is_a_symlink` (`#[cfg(unix)]`);
`sync_is_exit_19_when_the_synced_list_names_a_path_outside_the_work_copy`;
`sync_replaces_a_link_in_the_work_copy_with_a_file_when_run_again` (`#[cfg(unix)]`);
`sync_skips_a_tracked_file_with_a_line_when_it_is_deleted_from_the_working_tree`;
`sync_recopies_a_file_when_only_its_executable_bit_changed` (`#[cfg(unix)]`);
`sync_writes_nothing_when_dry_run`;
`prepare_is_exit_19_when_another_droidless_holds_the_work_copy_lock`;
`prepare_runs_prepare_run_in_order_without_secrets_when_droidless_yml_has_it`;
`prepare_is_exit_19_naming_the_command_when_prepare_run_fails`;
`prepare_syncs_the_work_copy_then_runs_steps_there_when_config_is_given`;
`prepare_records_the_type_in_stage_json_when_it_finishes`;
`prepare_dry_run_lists_the_sync_and_steps_and_writes_nothing_when_config_is_given`.

- [ ] Tests red: `cargo nextest run -p droidless-build -p droidless-cli -E 'test(/sync_|host_command|prepare_/)'`.
- [ ] Implement; the same command passes; `cargo nextest run --workspace` green.
- [ ] Commit: `feat(build): sync an overlay's work copy and run prepare steps`.

### Task 4: Layout and SDK needs per type; `build`, `setup` and `inspect` follow the type

**Files:** Create `crates/droidless-build/src/{layout,tools}.rs` and tests; modify
`crates/droidless-sdk/src/needs.rs`, `needs_test.rs` (`Requires`, CMake, the root scan),
`crates/droidless-sdk/src/{install,pack}.rs` (CMake ids), `versions.env` (`SDK_CMAKE=3.22.1` with
its D7 comment), `crates/droidless-core/src/versions.rs` (`SdkPins.cmake`, `KEYS`) and its test;
`crates/droidless-cli/src/commands/{build,setup,inspect,prepare,run}.rs` and tests (`require_gradle`
goes; `run.rs` calls it at `:17`, `:161`, `:197`).

**Interfaces (Produces):**

```rust
// droidless-sdk needs.rs
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)] pub struct Requires { pub ndk: bool, pub cmake: bool }
pub fn project_needs(gradle_dir: &Path, module: &str, pins: &SdkPins, requires: Requires) -> Result<Needs>;   // absent dir → pins + D7's message
// Needs gains `pub cmake: Option<String>`; Installed gains `pub cmake: BTreeSet<String>` (from `cmake/<v>` and `cmake;<v>`)
// droidless-build layout.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout { pub kind: ProjectType, pub gradle_dir: PathBuf, pub module: String, pub variant: String, pub requires: Requires }
pub fn layout(file: Option<&ProjectFile>, project: &Path) -> Result<Layout>;   // D6, D7; gradle_dir absolute
pub const SHELL_DIR: &str = "shell";   // under .droidless/build/prepare
// tools.rs
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolStatus { pub name: String, pub found: bool, pub version: Option<String>, pub fix: Option<String> }
pub fn tool_report(kind: ProjectType, project: &Path, runner: &dyn ProcessRunner) -> Vec<ToolStatus>;   // empty for gradle; Tasks 5–7 add rows
pub fn require_tools(report: &[ToolStatus]) -> Result<()>;   // first missing → its D12 [prepare] error (19)
```

**Rules:** D6, D7, D12 (the report shape), D13. `build` uses `layout` for the Gradle directory
(`GradleBuild.project` is the Gradle directory), the `local.properties` check there, and refuses
D13's case; `gradle` in place is unchanged byte for byte (M7's build tests stay green). SDK
discovery's `sdk.dir` candidate reads the Gradle directory's `local.properties`: `build` and `setup`
pass `layout.gradle_dir` to `places` (D6). `build` of an overlay holds `lock_work_copy` (D3).
`run`'s `planned` follows `layout`, and its dry run of a non-`gradle` type says D13's refusal.
`setup`'s report and `--download` use `layout` and `Requires`; its JSON gains `tools` and `type`.
`inspect` (project) gains `gradleDir`, `module`, `variant` from `layout`; prepare's JSON
`gradleDir` (null since Task 3) is `layout.gradle_dir`. A type whose steps come in a later task
builds its Gradle part only.

**Tests:** `project_needs_adds_cmake_and_the_ndk_when_required_for_react_native`;
`project_needs_reads_compile_sdk_from_the_root_ext_when_the_module_uses_a_variable` (RN template's
`rootProject.ext.compileSdkVersion` → 37, `ndkVersion = "28.2.13676358"` from the root);
`project_needs_takes_the_pins_with_a_message_when_the_gradle_dir_is_absent`;
`installed_counts_cmake_when_the_sdk_has_a_cmake_directory`;
`missing_names_cmake_when_the_pack_lacks_it`;
`layout_is_android_app_release_when_the_type_is_react_native`;
`layout_is_tauri_gen_android_universal_release_when_the_type_is_tauri`;
`layout_is_the_prepare_shell_when_the_type_is_cargo`;
`layout_takes_gradle_dir_when_droidless_yml_sets_it`;
`build_is_exit_12_naming_prepare_when_a_react_native_project_was_not_prepared`;
`build_is_exit_12_when_the_prepare_record_is_of_another_type`;
`build_runs_gradle_in_android_when_the_type_is_react_native` (scripted wrapper in `android/`, the
bundle found under `android/app/build/outputs/bundle/release/`);
`setup_download_installs_the_ndk_and_cmake_when_the_type_is_react_native` (scripted `sdkmanager`
ids, the licence gates of M7a unchanged);
`setup_reports_type_and_tools_when_run_in_a_project`;
`inspect_reports_the_gradle_dir_when_the_type_is_tauri`;
`prepare_json_names_the_gradle_dir_when_the_type_is_tauri`.

- [ ] Tests red: `cargo nextest run -p droidless-sdk -p droidless-build -p droidless-cli`.
- [ ] Implement; green; `cargo nextest run --workspace` green.
- [ ] Commit: `feat(build): find each project type's gradle project and sdk needs`.

### Task 5: React Native (Expo and bare)

**Files:** Create `crates/droidless-build/src/node.rs`, `node_test.rs`; modify `tools.rs`,
`crates/droidless-cli/src/commands/prepare.rs` and tests; create `samples/hello-expo/` and
`samples/hello-react-native/` (D18; each with `droidless.yml` `type: react-native`, `package`,
`build: next`, `release: {track: internal}`, and a `README.md` naming the Expo SDK / React Native
version, the `ndkVersion` its template names, and the date); modify root `Cargo.toml`
(`exclude = ["samples"]`), `lanekeep.json`, `typos.toml`, `.gitattributes` (D18).

**Interfaces (Produces):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum JsManager { Npm, Pnpm, Yarn { berry: bool } }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsProject { pub root: PathBuf, pub manager: JsManager, pub expo: bool, pub tauri_cli: bool }
pub fn js_project(project: &Path, stop: &Path) -> Result<Option<JsProject>>;   // D8; `stop` = work copy or git root
pub fn install_step(js: &JsProject, root: &Path) -> Step;                       // D8's commands, `dir` relative to `root` (D5)
pub fn should_install(js: &JsProject, in_work_copy: bool, docker: bool) -> bool;   // D8 (in place natively: node_modules absent or empty)
pub fn needs_prebuild(tracked: Option<&[PathBuf]>, project: &Path, js: &JsProject) -> Result<bool>;   // D9; `tracked`: the sync's
    // list for an overlay, or in place git's `ls-files -z -- android` from the checkout's root; None: no checkout
pub fn prebuild_step(js: &JsProject, root: &Path, project: &Path) -> Step;      // D9's command and three variables
pub fn react_native_steps(runner: &dyn ProcessRunner, root: &Path, project: &Path, stop: &Path, synced: Option<&[PathBuf]>,
                          prepare_run: &[String], docker: bool) -> Result<Vec<Step>>;   // install, prepare.run, prebuild;
    // `synced`: `Synced.tracked` in a work copy (git never runs there), None in place (git runs through `runner`)
```

**Rules:** D8, D9, D12 (`node --version` row, and the `corepack --version` row for a pnpm or yarn
lockfile; the build's Gradle needs `node` too). A project with
no `package.json` is `[prepare] <project> has no package.json — set type: react-native only for a
React Native project` (19). `package.json` is read with `serde_json`; an unreadable one is
`[config] <file> is not JSON: <quoted> — fix it` (10).

**Tests:** `js_project_picks_npm_ci_when_package_lock_json_is_there`;
`js_project_picks_corepack_yarn_immutable_when_package_manager_is_yarn_4`;
`js_project_picks_pnpm_frozen_lockfile_when_pnpm_lock_yaml_is_there`;
`js_project_finds_the_lockfile_in_the_monorepo_root_when_the_app_is_below_it`;
`js_project_stops_at_the_work_copy_root_when_a_lockfile_is_above_it`;
`js_project_is_exit_19_when_only_bun_lock_is_there`;
`js_project_is_exit_19_when_there_is_no_lockfile`;
`should_install_is_false_when_in_place_natively_with_node_modules_present`;
`should_install_is_true_when_in_a_work_copy_with_node_modules_present`;
`needs_prebuild_is_true_when_expo_and_android_is_not_tracked`;
`needs_prebuild_is_false_when_expo_and_android_is_tracked`;
`needs_prebuild_is_true_when_a_work_copy_kept_an_android_from_last_time`;
`install_step_turns_off_the_corepack_prompt_when_the_lockfile_is_pnpm_lock_yaml`;
`prebuild_step_is_clean_android_only_and_non_interactive_when_expo`;
`prepare_is_exit_19_when_bare_react_native_has_no_android_directory`;
`prepare_is_exit_19_when_node_is_not_on_path`;
`prepare_runs_install_then_prepare_run_then_prebuild_when_the_project_is_expo` (the order of scripted
commands);
`prepare_runs_no_prebuild_when_the_project_is_bare_react_native`;
`prepare_leaves_the_source_unchanged_when_an_expo_overlay_is_prepared`.

- [ ] Create the two samples with the official generators on a development machine, with
  non-interactive flags (a subagent cannot answer a prompt; check each flag against the generator's
  `--help` on the day): `npx create-expo-app@latest hello-expo --template blank --no-install`, then
  `npm install`; `npx @react-native-community/cli@latest init HelloReactNative --package-name
  io.github.fmsouza.droidless.sample --skip-git-init --pm npm`; `npm install` for the lockfile, `ios/` removed, `android/app/debug.keystore` removed (D18); the
  package set in `app.json` / `android/app/build.gradle`. No test reads them.
- [ ] Tests red; implement; `cargo nextest run -p droidless-build -p droidless-cli` green;
  `just check` green (lanekeep, typos and machete ignore the samples).
- [ ] Commit: `feat(build): prepare and build react native and expo apps`.

### Task 6: Tauri

**Files:** Create `crates/droidless-build/src/tauri.rs`, `tauri_test.rs`; modify `tools.rs`,
`crates/droidless-sdk/src/docker.rs` (`RUST_ANDROID_TARGETS`),
`crates/droidless-cli/src/cli.rs` (`PrepareArgs.tools`), `cli_test.rs`,
`crates/droidless-cli/src/commands/{prepare,build,run}.rs` and tests (`run.rs:118,119,188` pass
`args.tools`); create `samples/hello-tauri/`
with `hello-tauri.overlay.yml` (`type: tauri`, `source: .`, `package`, `build: next`) and
`README.md`.

**Interfaces (Produces):**

```rust
// droidless-sdk docker.rs (the rust kit's recipe hashes it with the pins, Task 8)
pub const RUST_ANDROID_TARGETS: [&str; 4] = ["aarch64-linux-android", "armv7-linux-androideabi", "i686-linux-android", "x86_64-linux-android"];
// droidless-build tauri.rs
pub const TAURI_TARGETS: [&str; 4] = droidless_sdk::RUST_ANDROID_TARGETS;
pub const GRADLE_INIT_VARIABLE: &str = "DROIDLESS_GRADLE_INIT";
pub const GRADLE_INIT_APPLIER: &str = "…";   // D10's two lines, with a `// Written by droidless` header
pub fn tauri_cli(runner: &dyn ProcessRunner, js: Option<&JsProject>, docker: bool, project: &Path) -> Result<Vec<String>>;   // program + leading
    // args (D10); natively runs `cargo tauri --version` through `runner` when there is no npm CLI
pub fn tauri_steps(cli: &[String], root: &Path, project: &Path, prepare_run: &[String], js_install: Option<Step>) -> Result<Vec<Step>>;   // install,
    // prepare.run, init when gen/android is absent; `dir` relative to `root` (D5)
pub fn tauri_build_step(cli: &[String], init_script: &str, gradle_home: &str) -> Step;   // `android build --aab --ci`, GRADLE_USER_HOME, DROIDLESS_GRADLE_INIT
pub fn write_gradle_home(cache: &Path) -> Result<PathBuf>;   // <cache>/gradle with init.d/droidless.init.gradle = GRADLE_INIT_APPLIER and
    // gradle.properties = `android.builder.sdkDownload=false` (D10), each rewritten when it differs
// droidless-cli cli.rs: PrepareArgs gains `#[command(flatten)] pub(crate) tools: ToolFlags` (--sdk, --jdk)
```

**Rules:** D10, D12 (rows: the CLI; the four targets when `rustup` answers). A Tauri prepare
natively finds the SDK as `build_tools` does (honouring `PrepareArgs.tools`), takes its NDK at
`<sdk>/ndk/<project_needs(...).ndk>` (the pins before `gen/android` exists) and gives both to
`HostTools`, so `tauri android init` gets `ANDROID_HOME` and `NDK_HOME`; a missing NDK is D10's
`[sdk]` text (11). `host_command` passes
`DROIDLESS_GRADLE_INIT` through `Command::env`, which `EnvPolicy::Tool` does not strip (assert it on
the built `Command`'s child environment). The build stage writes the init script into
`build.partial/` (M7a), points `DROIDLESS_GRADLE_INIT` at its absolute path, finds the bundle with
`find_output(<gradle dir>, "app", "universalRelease")`, then M7a D13.

**Tests:** `tauri_cli_uses_node_modules_bin_when_package_json_names_tauri_cli`;
`tauri_cli_falls_back_to_cargo_tauri_when_native_and_no_npm_cli`;
`tauri_cli_is_exit_19_when_in_docker_and_no_npm_cli`;
`tauri_steps_runs_init_when_gen_android_is_absent`;
`tauri_steps_skips_init_when_gen_android_exists`;
`prepare_is_exit_19_when_the_project_has_no_src_tauri`;
`prepare_is_exit_19_naming_rustup_target_add_when_a_tauri_target_is_missing`;
`prepare_gives_tauri_init_the_sdk_and_ndk_when_the_type_is_tauri`;
`prepare_is_exit_11_naming_setup_when_the_ndk_is_missing_for_tauri`;
`write_gradle_home_writes_the_applier_into_init_d_when_the_home_is_new` (the file is
`init.d/droidless.init.gradle`);
`write_gradle_home_turns_off_sdk_downloads_when_it_writes_the_home`;
`tauri_build_step_points_gradle_at_the_init_script_when_the_run_has_one`;
`build_hands_the_init_script_to_tauri_through_the_environment_when_type_is_tauri` (the child env holds
`GRADLE_USER_HOME` and `DROIDLESS_GRADLE_INIT`, and no other `DROIDLESS_*` than
`DROIDLESS_NO_SECRET_STORE=1`);
`build_is_exit_12_when_tauris_bundle_has_another_version_code` (M7a D13 on Tauri's output);
`build_keeps_the_universal_release_bundle_when_tauri_succeeds`;
`build_leaves_the_source_unchanged_when_a_tauri_overlay_is_built`.

- [ ] Create the sample with non-interactive flags (check each against the generator's `--help` on
  the day): `npm create tauri-app@latest -- hello-tauri --template vanilla --manager npm
  --identifier io.github.fmsouza.droidless.sample --yes` (vanilla, TypeScript off, no bundler), `src-tauri/gen/` not committed, `Cargo.lock` and
  `package-lock.json` committed. No test reads it.
- [ ] Tests red; implement; green; `just check` green.
- [ ] Commit: `feat(build): prepare and build tauri apps`.

### Task 7: Cargo and the Gradle shell

**Files:** Create `crates/droidless-build/src/cargo.rs`, `cargo_test.rs`,
`crates/droidless-build/shell/{gradlew,gradle-wrapper.jar,SOURCES.txt}` (copied byte for byte from
`samples/hello-gradle`; `SOURCES.txt` names their origin, Gradle 9.6.0, Apache-2.0); modify
`tools.rs`, `crates/droidless-build/src/init_script.rs` (`groovy_string` becomes `pub(crate)`), `versions.env` (`SHELL_GRADLE=9.6.0`, `SHELL_GRADLE_SHA256=bbaeb2fef8710818cf0e261201dab964c572f92b942812df0c3620d62a529a01`,
`SHELL_AGP=9.5.3`, comments naming `samples/hello-gradle`), `crates/droidless-core/src/versions.rs`
(`ShellPins`, `shell_pins()`, `KEYS`) and test; `crates/droidless-cli/src/commands/{prepare,build}.rs`
and tests; create `samples/hello-cargo/` (`Cargo.toml` with `[lib] crate-type = ["cdylib"]` and
`android-activity = { version = "0.6", features = ["native-activity"] }`, `src/lib.rs` polling events
until `Destroy`, `Cargo.lock`, `hello-cargo.overlay.yml` (`type: cargo`, `source: .`, `package`,
`cargo: {label: Hello droidless}`), `README.md`).

**Interfaces (Produces):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Abi { Arm64V8a, ArmeabiV7a, X86_64, X86 }
impl Abi { pub fn parse(name: &str) -> Option<Self>; pub fn name(self) -> &'static str; pub fn triple(self) -> &'static str; }
pub const DEFAULT_ABIS: [Abi; 3] = [Abi::Arm64V8a, Abi::ArmeabiV7a, Abi::X86_64];
pub const DEFAULT_MIN_SDK: u32 = 24;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CargoApp { pub package: String, pub lib: String, pub version: String,
                      pub manifest_path: PathBuf }   // relative to the project, so it holds on the host and at /work
pub fn metadata_step(root: &Path, project: &Path) -> Step;   // captured `cargo metadata --format-version 1 --no-deps --offline --manifest-path …`
pub fn cargo_app(metadata: &[u8], wanted: Option<&str>) -> Result<CargoApp>;   // D11's choice
#[derive(Debug)]
pub struct Shell<'a> { pub package: &'a str, pub label: &'a str, pub lib: &'a str, pub min_sdk: u32, pub version_name: &'a str,
                       pub permissions: &'a [String], pub res: Option<&'a Path>, pub pins: &'a ShellPins, pub sdk: &'a SdkPins }
pub fn write_shell(dir: &Path, shell: &Shell<'_>) -> Result<()>;   // D11's files; gradlew 0755; min_sdk above `sdk`'s platform → 10
pub fn ndk_step(app: &CargoApp, root: &Path, project: &Path, abis: &[Abi], min_sdk: u32, jni_libs: &str) -> Step;   // `dir` relative to `root` (D5)
// commands/prepare.rs: PrepareRecord gains `cargo: Option<CargoApp>` (D13), which build reads
// droidless-core versions.rs
#[derive(Debug, Clone, PartialEq, Eq)] pub struct ShellPins { pub gradle: String, pub gradle_sha256: String, pub agp: String }
pub fn shell_pins() -> Result<ShellPins>;
```

**Rules:** D11, D12 (rows: `cargo ndk --version`; the ABIs' targets). Groovy values go through
M7a's `groovy_string` (made `pub(crate)`); the label and permissions are XML-escaped (`&`, `<`, `>`, `"`, `'`); a
permission must match `^[A-Za-z0-9_.]+$` else `[config] cargo.permissions holds <p>, which is not a
permission name — fix it` (10). `cargo.minSdk` above `SDK_PLATFORM` is `[config] cargo.minSdk in
<file> is <n>, above the platform <p> droidless builds with — lower it` (10). The shell's Gradle
files match `samples/hello-gradle`'s as D11 says (`pluginManagement`, `FAIL_ON_PROJECT_REPOS`, the
plugin `apply false`, `enableKotlin = false`). Prepare: tool check, `prepare.run`, metadata (a
native failure is D11's `rustup toolchain install` text, 19), `write_shell` into
`prepare.partial/shell`, and the record's `cargo: {package, lib, version, manifestPath}`
(`manifestPath` relative to the project). Build: reads `cargo` from the prepare record with
`BuildDir::record` (a record without it is D13's text, 12), removes `<shell>/app/src/main/jniLibs`
(`fs::remove_tree`), runs `ndk_step` into the finished prepare's shell, then the shell's
wrapper with the init script; `find_output(<shell>, "app", "release")`; M7a D13.

**Tests:** `cargo_app_picks_the_only_cdylib_package_when_none_is_named`;
`cargo_app_is_exit_19_naming_cargo_package_when_two_packages_have_a_cdylib`;
`cargo_app_takes_the_targets_name_as_lib_when_lib_name_differs_from_the_package`;
`abi_triples_are_the_rust_android_targets_when_every_abi_is_listed` (`Abi::triple` against
`RUST_ANDROID_TARGETS`);
`write_shell_declares_native_activity_with_the_lib_name_when_the_package_is_the_test_app`;
`write_shell_has_no_signing_config_and_version_code_1_when_the_package_is_the_test_app`;
`write_shell_pins_gradle_and_its_sha256_when_the_package_is_the_test_app`;
`write_shell_escapes_the_label_when_it_holds_an_ampersand`;
`write_shell_adds_the_icon_only_when_res_has_ic_launcher`;
`write_shell_writes_the_same_wrapper_jar_as_hello_gradle_when_the_package_is_the_test_app`
(SHA-256 equality);
`write_shell_is_exit_10_when_min_sdk_is_above_the_platform`;
`ndk_step_builds_each_abi_for_min_sdk_into_jni_libs_when_defaults_apply`;
`prepare_is_exit_19_when_cargo_ndk_is_not_installed`;
`prepare_writes_the_shell_into_the_prepare_stage_when_the_type_is_cargo`;
`build_takes_the_cargo_package_from_the_prepare_record_when_the_type_is_cargo`;
`build_clears_jni_libs_before_cargo_ndk_when_the_type_is_cargo`;
`build_runs_cargo_ndk_then_the_shells_gradle_when_the_type_is_cargo` (order; `ANDROID_NDK_HOME`);
`build_leaves_the_source_unchanged_when_a_cargo_overlay_is_built`;
`shell_pins_reads_the_three_keys_when_versions_env_has_them`.

- [ ] Create the sample (no generator; ~30 lines of Rust); `cargo generate-lockfile` in it.
- [ ] Tests red; implement; green; `just check` green.
- [ ] Commit: `feat(build): build pure rust apps in a generated gradle shell`.

### Task 8: Kit images

**Files:** Create `crates/droidless-sdk/docker/{node,rust}.Dockerfile`; modify
`crates/droidless-sdk/src/docker.rs`, `docker_test.rs`, `versions.env` (D14's pins, each with the
date and source read), `crates/droidless-core/src/versions.rs` (`ToolPins`, `tool_pins()`, `KEYS`
to 28) and test, `crates/droidless-cli/src/commands/setup/docker.rs` (`--image-only` builds the
project type's kit; JSON `image`, `kit`), `crates/droidless-cli/src/commands/{build,sign}.rs` (their
`image_for`/`ensure_image`/`own_image` calls at `build.rs:255,277` and `sign.rs:188,244`: sign
passes `Kit::Base`, build passes `kit(layout.kind)`), `scripts/check-image-sdk-free.sh` (unchanged
list; if a kit trips it, stop and report: the list is never narrowed without a ruling),
`.github/workflows/ci.yml` (`image`: one step per kit on a scratch project with
`type: react-native`, `tauri`, `cargo`; `timeout-minutes` from 30 to 45 for two bases, three kits
and the sign test).

**Interfaces (Produces):**

```rust
pub const NODE_DOCKERFILE: &str = include_str!("../docker/node.Dockerfile");
pub const RUST_DOCKERFILE: &str = include_str!("../docker/rust.Dockerfile");
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Kit { Base, Node, Rust, NodeRust }
impl Kit { pub fn name(self) -> &'static str; }   // "", "node", "rust", "node-rust"; image_tag omits an empty
    // segment, so the base keeps M7b's `droidless:<v>-jdk<n>-<hex>` (no `--`)
pub const NPM_VOLUME: &str = "droidless-npm"; pub const CARGO_VOLUME: &str = "droidless-cargo";
pub fn rustup_volume(recipe: &str) -> String;           // droidless-rustup-<recipe>
pub fn node_modules_volume(js_root: &Path) -> String;   // droidless-node-<12 hex>
// changed: own_image(jdk_major, kit), image_for(project_image, jdk_major, kit), ensure_image(project_image, jdk_major, kit, ui),
//          image_tag(version, jdk_major, kit, recipe); OwnImage gains `kit` and `chain: Vec<OwnImage>` (the images under it);
//          a rust layer's recipe hashes RUST_ANDROID_TARGETS (Task 6) with the pins
// droidless-core
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPins { pub node: String, pub node_sha256_linux_x64: String, pub rustup: String,
                      pub rustup_init_sha256_linux_x64: String, pub rust: String, pub cargo_ndk: String }
pub fn tool_pins() -> Result<ToolPins>;
// droidless-build layout.rs
pub fn kit(kind: ProjectType) -> Kit;   // gradle Base, react-native Node, tauri NodeRust, cargo Rust
```

**Rules:** D14, M7b D2, D3, D10. Each layer is built `FROM` the one under it with
`--build-arg BASE=<tag below>`, the pins and `RUST_TARGETS` (from `RUST_ANDROID_TARGETS`) as build
arguments, `cargo-ndk`'s pin as `CARGO_TOOL_VERSION=<CARGO_NDK_VERSION>`, the Dockerfile on
stdin, no context, `--platform linux/amd64`; each layer labelled with its own recipe; a missing or
stale layer is rebuilt with its layers above. No kit Dockerfile comment names Android; the scan
removes only `cargo-ndk` (D14). The sign container still uses `Kit::Base`. `setup --docker
--image-only` on a typed project still returns before `setup`'s report and the `tools` report, so
no step reads the runner's SDK; its JSON `image` is the top layer's tag, so CI's
`check-image-sdk-free.sh "$image"` scans the kit.

**Tests:** `kit_dockerfiles_name_no_android_sdk_when_cargo_ndk_is_set_aside` (M7b D3's words on both
files after removing `cargo-ndk`);
`node_dockerfile_checks_the_node_tarball_sha256_when_the_kit_dockerfile_is_scanned`;
`rust_dockerfile_installs_cargo_ndk_locked_when_the_kit_dockerfile_is_scanned`;
`rust_dockerfile_leaves_cargo_home_writable_when_the_kit_is_scanned`;
`ensure_image_builds_base_then_node_then_rust_when_tauris_kit_is_absent` (three `docker build`s in
order, the right `BASE` each);
`ensure_image_builds_only_the_rust_layer_when_the_base_is_here`;
`image_tag_changes_when_a_kit_pin_changes`;
`image_tag_holds_the_kit_name_when_the_kit_is_node` (and asserts the base's tag has no kit segment
and no `--`);
`setup_docker_image_only_builds_the_cargo_kit_when_the_type_is_cargo`;
`tool_pins_reads_the_six_keys_when_versions_env_has_them`. CI: the `image` job scans each kit.

- [ ] Read the pins (nodejs.org SHASUMS256, static.rust-lang.org's `.sha256`, crates.io) and write
  them with the date. Build each kit once locally with `docker` if available (not a test) to check
  the Dockerfiles; record the times.
- [ ] Tests red; implement; `cargo nextest run -p droidless-sdk -p droidless-core -p droidless-cli` green.
- [ ] Commit: `feat(sdk): build node and rust kit images with no android sdk`.

### Task 9: The types in Docker

**Files:** Modify `crates/droidless-build/src/container.rs`, `container_test.rs`;
`crates/droidless-cli/src/commands/{prepare,build,run,clean}.rs` and tests;
`crates/droidless-cli/src/commands/build.rs` (`refuse_local_sdk` per D16);
`crates/droidless-cli/src/cli.rs` (`PrepareArgs.docker`), `cli_test.rs`.

**Interfaces (Produces):**

```rust
#[derive(Debug)]
pub struct ToolContainer<'a> {
    pub image: &'a str, pub own_image: bool, pub kit: Kit,
    pub root: &'a Path,                  // mounted at /work: the work copy, or the topmost of project and JS root
    pub user: Option<(u32, u32)>,
    pub recipe: &'a str,                 // for rustup_volume
    pub node_modules: Option<(&'a str, &'a Path)>,   // (volume, JS root relative to root): in place only (D15)
    pub gradle_init_d: Option<&'a Path>, // <cache>/gradle/init.d, bound read-only at /gradle/init.d, and its sibling
                                         // gradle.properties read-only at /gradle/gradle.properties (Tauri, D10)
    pub ndk: Option<&'a str>,            // /opt/android-sdk/ndk/<v>: ANDROID_NDK_HOME and NDK_HOME
}
pub fn tool_container_command(docker: &Docker<'_>, container: &ToolContainer<'_>, tool: &Tool) -> Result<Command>;   // `env:` as
    // `-e NAME`, values in the docker CLI's own environment (D17)
pub fn rustup_targets_step(targets: &[&str]) -> Step;   // `rustup target add …`, Docker only (D15)
// build_container_command keeps its signature and builds through tool_container_command for `gradle`
// droidless-cli cli.rs: PrepareArgs gains `#[arg(long, conflicts_with_all = ["jdk", "sdk"])] pub(crate) docker: bool`
// commands/prepare.rs: PrepareRecord gains `docker: bool` (D13)
```

**Rules:** D15, D16, D17, M7b D9's flags (`--rm --init --platform linux/amd64 --network bridge`,
`--mount type=bind,…`, the pack `:ro`, `-e ANDROID_HOME/ANDROID_SDK_ROOT/GRADLE_USER_HOME`,
`HOME=/tmp`, `--user` rule, `EnvPolicy::Only` for the CLI) plus the D15 volumes by kit (`Node`:
npm; `Rust`: cargo, rustup; `NodeRust`: all), `-w /work/<tool.dir>`, `env:` and the tool's env as
`-e NAME` with the values in the `docker` CLI's environment (D17), `--pull never` when `own_image`.
In Docker the init script and `DROIDLESS_GRADLE_INIT` are container paths (`/work/…`), and
`<cache>/gradle/gradle.properties` is bound read-only at `/gradle/gradle.properties` next to
`init.d` (D10). A tauri prepare container mounts the pack as the build container does and sets
`ANDROID_HOME`/`ANDROID_SDK_ROOT`/`NDK_HOME` (D10); `require_pack` checks the NDK first. In place,
before a container that lays the `node_modules` volume, droidless creates `<JS root>/node_modules`
with `fs::create_dirs` as the user (D15). A tool step's exit status maps 125 to M7b's Docker text
and every other status to D5's `step_failed(stage, what, status)` (127 there is the shell's
"command not found", not a sharing problem); only the Gradle step keeps M7b's gradlew texts.
`prepare --docker` (new flag on `PrepareArgs`, `conflicts_with_all = ["jdk", "sdk"]` as `build`'s
is, `cli.rs:1270`): M7b's `prepare_for_docker` (`prepare.rs:65`) becomes its body, and `run` sets
`docker: args.docker` (`run.rs:118,192`) instead of choosing the function; Task 3's refusal of a
non-`gradle` type under `--docker` goes. It syncs on the host, then runs each step in a container;
for `tauri` and `cargo`, `rustup_targets_step` first. Prepare's record holds `docker`, and `build`
in the other mode is D13's refusal (12). `build --docker` per type: React Native's Gradle and
Tauri's CLI in the kit; cargo's `ndk_step` then the shell's Gradle. `clean --all` (D15): `docker
volume ls --filter name=droidless- --format '{{.Name}}'`, then the listed names of D15 removed with
M7b D13's images, `--dry-run` listing them.

**Tests:** `tool_container_mounts_npm_and_runs_in_the_steps_dir_when_the_kit_is_node`;
`tool_container_mounts_cargo_and_the_recipes_rustup_volume_when_the_kit_is_rust`;
`tool_container_lays_a_volume_over_node_modules_when_building_in_place`;
`tool_container_has_no_node_modules_volume_when_building_a_work_copy`;
`tool_container_binds_init_d_read_only_when_the_type_is_tauri` (and `gradle.properties`);
`tool_container_passes_env_but_no_secret_or_key_name_when_both_are_set` (args checked against
the names and values given to `child_env(&Env::from_pairs([...]), &command)`; no `env:` value on
the argv);
`tool_container_creates_node_modules_on_the_host_before_mounting_over_it`;
`tool_container_runs_only_an_image_that_is_here_when_the_image_is_droidless_own`;
`prepare_docker_syncs_on_the_host_and_installs_in_the_node_kit_when_the_type_is_expo`;
`prepare_docker_adds_rust_targets_before_cargo_metadata_when_the_type_is_cargo`;
`prepare_docker_names_the_step_when_its_command_is_not_found`;
`build_is_exit_12_when_prepare_ran_in_docker_and_the_build_does_not`;
`build_docker_accepts_local_properties_naming_the_pack_when_tauri_wrote_it`;
`build_docker_is_exit_11_when_local_properties_names_an_sdk` (M7b's, `build_test.rs:799`, kept: its
`sdk.dir` is a macOS path, so it stays valid under D16);
`build_docker_requires_the_ndk_and_cmake_in_the_pack_when_the_type_is_react_native`;
`run_docker_prepares_builds_and_signs_in_containers_when_the_type_is_tauri` (the container order,
the sign container on the base image);
`clean_all_removes_the_npm_cargo_rustup_and_node_volumes_when_they_exist`.

- [ ] Tests red; implement; `cargo nextest run --workspace` green.
- [ ] Commit: `feat(cli): prepare and build every project type in docker`.

### Task 10: CI's gated sample matrix

**Files:** Modify `.github/workflows/ci.yml` (`sample`).

**Rules:** D19. The job keeps `if: vars.DROIDLESS_CI_ANDROID_SDK == 'accepted'` and stays out of
`ci`'s `needs`. Matrix `sample: [hello-gradle, hello-tauri, hello-cargo]`, with a comment naming
the runner's CMake versions (3.31.5 and 4.1.2 in image 20261122.23.1) and the missing
`cmake;3.22.1`, `include` giving each `how` (`--project samples/<s>` or `--config
samples/<s>/<s>.overlay.yml`) and whether it needs Node and Rust. Steps: checkout; wrapper
validation (covers every wrapper jar in the repository, the RN sample's and
`crates/droidless-build/shell/` included); setup-java 17;
setup-node (`actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1 # v7.1.0`, released
2026-10-08, `node-version: 24`) when needed; the Rust targets and `cargo-ndk` come from `run:` steps,
so no other new action; `rustup target add` of the four targets and
`cargo install cargo-ndk --locked --version <CARGO_NDK_VERSION>` when needed; `cargo build -p
droidless-cli --locked`; `droidless setup <how> --json` with `.ready == true`; `droidless run <how>
--to check --version-code 1`; for an overlay, `git status --porcelain samples/` empty afterwards
(the source untouched). Every new `uses:` pinned to a 40-character SHA with its tag (rule 9). The
comment names the runner's NDK and CMake packages matched to `SDK_NDK` and `SDK_CMAKE` (D19); a
react-native sample joins the matrix only when the runner lists `cmake;<SDK_CMAKE>` and its
template's `ndkVersion`.

- [ ] Write the job; `lanekeep check` (actions pinned) and `actionlint` if installed pass.
- [ ] Commit: `ci: build every sample in the gated sample job`.

### Task 11: Docs, the program page and the acceptance record

**Files:** Create `docs/overlays.md`, `docs/react-native.md`, `docs/tauri.md`, `docs/cargo.md`,
`docs/acceptance-m8.md`. Modify `docs/build.md` (the types table, `prepare`'s steps, `prepare`'s
options `--docker`, `--sdk`, `--jdk`, `--config`,
the JSON of `prepare` and `build`, exit codes), `docs/docker.md` (kits, D15's volumes and
`node_modules`, D16, `clean --all`), `docs/setup.md` (needs per type, CMake, `tools` in the report),
`docs/config.md` if it lists `droidless.yml` keys (else `docs/build.md`'s key list), `docs/security.md`
(`env:` and `prepare.run` run with no secret; an overlay's source is never written; Docker mode is
still no sandbox, M7b), `docs/architecture.md` (the `droidless-build` and `droidless-manifest` rows),
`docs/README.md` (every new page reachable), `AGENTS.md` (rows: "A project type's prepare and build
steps → `crates/droidless-build/src/{steps,layout,node,tauri,cargo}.rs`"; "The work copy of an
overlay → `crates/droidless-build/src/workcopy.rs`"; "The overlay file → `crates/droidless-manifest/src/overlay.rs`";
"The Gradle shell's wrapper → `crates/droidless-build/shell/`"), `docs/superpowers/program.md`.

- [ ] **The four new pages**, in the house style (one page per task, "you" form, examples, the JSON
  shape, exit codes): `overlays.md` (D1–D4: keys, paths, the work copy and its rules, `play/` beside
  the overlay, `env:`'s refusals); `react-native.md` (D8, D9: Expo CNG vs committed `android/`, bare,
  the lockfiles, no secrets and `SENTRY_DISABLE_AUTO_UPLOAD`, the native requirements, Docker; an
  in-place prepare of a CNG project regenerates `android/` and loses edits there; the CMake scan
  reads the app module only, so a library pinning its own CMake is Gradle's to report);
  `tauri.md` (D10: the CLI, `gen/android`, the init.d hook and droidless's Gradle home, guarding
  Tauri's signing snippet with `exists()`, targets; an in-place Docker build writes Linux artifacts
  into `src-tauri/target` beside the host's, which cargo keeps apart by hash but doubles the
  directory; Tauri's template names no `ndkVersion`, so AGP's strip step looks for AGP's default
  NDK and, when it is absent, probably only warns and ships unstripped libraries, E4); `cargo.md` (D11: what the app must be, the
  `cargo:` keys, the shell, ABIs, what is not supported). Each names its sample.
- [ ] **`docs/acceptance-m8.md`**: scope line ("Milestone 8: the react-native, tauri and cargo
  project types and overlays, natively on the owner's Mac and in Docker"); a `# | Criterion | Result`
  table with every Result `waiting on the owner`; the steps; "Not checked". Criteria:
  - G1. CI green, the `image` job building and scanning the base and the three kits; the `sample`
    matrix (`hello-gradle`, `hello-tauri`, `hello-cargo`; the react-native samples wait for the
    runner's `cmake;3.22.1`, D19) too if the owner has set `DROIDLESS_CI_ANDROID_SDK`.
  - G2. `droidless setup` in each sample (and `--config` for the two overlays) lists the tools
    (D12) ready; record what it found.
  - G3. `setup --download` on the owner's SDK for `hello-react-native` and `hello-cargo`: the owner
    accepts the licences; record which NDK and CMake packages were installed and whether Gradle
    then asked for another CMake than 3.22.1 (D7, unverified).
  - G4. `run --project samples/hello-expo --to check --version-code 1`: record the prebuild's
    duration, whether Expo asked for anything, any login or token prompt, and the hosts it reached
    (the Expo prebuild question, D9).
  - G5. `run --project samples/hello-react-native --to check --version-code 1`: green without
    `debug.keystore` proves signing off (D18).
  - G6. `run --config samples/hello-tauri/hello-tauri.overlay.yml --to check --version-code 1`:
    record whether D13's check passed (the init.d hook took effect), whether Tauri wrote a
    `local.properties`, and that `git status samples/hello-tauri` is clean.
  - G7. `run --config samples/hello-cargo/hello-cargo.overlay.yml --to check --version-code 1`:
    record the 16 KB result (`check`), and, with the owner's own `bundletool`, that the app starts
    on a device or emulator.
  - G8. The same four with `--docker` after `setup --docker --download` (the owner accepts): record
    each kit's build time under emulation, whether an in-place `node_modules` volume kept the Mac's
    `node_modules` untouched (`ls` before and after), and the sign container on the base image.
  - G9. Overlay rules: a second overlay file of the same name pointing elsewhere is refused (19);
    a file deleted from the source disappears from the work copy on the next `prepare`.
  - G10. **The owner chooses one real app per type** (react-native, tauri, cargo) and runs each to
    `check`, through an overlay or a `droidless.yml`; record the app, the type, the command and the
    result. droidless's plan does not choose them.
  - G11. Only if the owner wants: `run --config samples/hello-cargo/hello-cargo.overlay.yml` to the
    test app's internal track (code from `next-build`).
  - Not checked: native Linux builds (CI's gated job, if enabled), Windows (never builds), bun,
    GameActivity and `libc++_shared`, Tauri with `cargo tauri` in Docker (refused), monorepo
    workspaces' nested `node_modules` in Docker in place, Podman.
- [ ] **`docs/superpowers/program.md`**: the M8 row in "Where it stands"; under "Waiting on the
  owner" the milestone 8 acceptance run with G1–G11 as above, G10 stated as the owner's choice of
  one app per type; under "Notes for M10" the shell's embedded `gradle-wrapper.jar` and `gradlew`
  (Apache-2.0) on the notices list, and the kits' downloads (Node.js MIT, rustup and cargo-ndk
  MIT/Apache-2.0) named for the image docs; a note that GitHub's dependency graph raises
  Dependabot alerts on the samples' npm packages, which are samples, not shipped code (D18).
- [ ] `just check` passes. Commit: `docs: explain overlays and the react native, tauri and cargo types`.

---

## Self-review notes

- Spec coverage: `type:` for `react-native` (Expo and bare), `tauri`, `cargo` (Tasks 4–7); overlays
  with `type`, `source`, `package`, `env`, `prepare.run`, synced into `~/.cache/droidless/work/<name>`
  (Tasks 1–3); the prepare stage's overlay sync, `expo prebuild`, `tauri android init`, the Cargo to
  Gradle shell (Tasks 3, 5–7); the build table's rows (Tasks 5–7); `--config <overlay>` on every
  command (Task 2); Docker for each type with nothing of Google's SDK in any image (Tasks 8, 9);
  samples (Tasks 5–7) and their CI (Task 10); acceptance (Task 11).
- Narrowed or added: the overlay takes every `droidless.yml` key (D1); `env:` and `prepare.run` in
  `droidless.yml` too (D2); Tauri's init script through `GRADLE_USER_HOME/init.d` (D10); `cargo.*`
  keys (D11); kits as layers of the base image (D14); `play/` beside the overlay (D4).
- Not in M8: Flutter and the other later types (spec "Later"); GameActivity; bun; publishing any
  image (M10).
