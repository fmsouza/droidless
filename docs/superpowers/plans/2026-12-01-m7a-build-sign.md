# droidless Milestone 7a (Build and sign) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Gradle app goes from source to a build on Play's internal track with one command on
Linux or macOS: `droidless run` builds the bundle with the project's own Gradle wrapper (version
code and name set by droidless, signing switched off), checks it, signs it with the upload key from
the secret store, and uploads it; `setup` finds or installs the Android SDK, where Google's licence
is shown to the user and accepted only by them; `signing upload-key create | import | show |
export` keeps the upload key in the store, and `signing enroll | rotate` reach Play App Signing's
API; `prepare`, `build`, `check`, `sign`, `upload`, `inspect` and `clean` are the stages and tools
around it. Docker is M7b ([plan](2026-12-01-m7b-docker.md)).

**Architecture:** Three new crates. `droidless-sdk` finds the SDK and the JDK, reads what a project
needs, and installs the command-line tools and packages through Google's `sdkmanager`.
`droidless-sign` turns the upload key into a short-lived keystore file and drives `keytool` and
`jarsigner` with every password in the child's environment, never in its arguments.
`droidless-build` owns `.droidless/build/<stage>/`, writes the Gradle init script and the Gradle
command, and checks what Gradle made. `droidless-artifact` gains APK reading and safe ZIP
extraction; `droidless-core` gains the seams these need (a stream mode for long children, secret
environment variables, the cache directory, a licence question that `--yes` cannot answer).
Commands stay in `droidless-cli`.

**Tech Stack:** Rust 2024; no new external crate (everything needed is in the workspace: `sha2`,
`base64`, `serde`, `serde_json`, `flate2`, `zeroize`). The JDK's `keytool` and `jarsigner` and the
project's Gradle wrapper are run as child processes; Google's `sdkmanager` from the command-line
tools.

**Spec:** `docs/superpowers/specs/2026-11-30-droidless-design.md` ("Build and pipeline", "The SDK
and the JDK", "Signing", "Docker" (M7b), "Project files" for `droidless.yml`'s `type`, `version`,
`build`, `gradle`, `jdk`, `signing`, "Output, errors, exit codes", "Testing"). Roadmap:
`docs/superpowers/plans/2026-11-30-roadmap.md` ("Rules for every milestone", "Milestone 7"). M7 runs
on `m7/build-sign`, cut from `main` at `3557e80` after M5 merged; M7a's tasks run first, then M7b's,
on the same branch and in the same pull request. Where this plan and the code disagree about a name
or a signature, the code is right unless a step here says to change it.

## Carried from M5

Items routed to M7 by M5's whole-branch review (`docs/superpowers/ledgers/m5-release-final-review.md`,
"Deferred Minors: triage" and "For M7") and the program page's notes for M10.

| Item | Where |
|---|---|
| M5 review M5: `submit` stops on a version code Play holds with other contents instead of listing it as a failing check | Task 0, part 0.1 |
| M5 Task 3: an unknown `PageAlignment` value fails all of `read_bundle` | Task 0, part 0.2 |
| M5 Task 2: no red test pins the protocol buffer decoder's bounded memory | Task 0, part 0.3 |
| M5 Task 1: ZIP entry names with `\`, a drive prefix, an empty name or NUL are accepted | Task 4 (extraction refuses them; reading for checks still accepts them, as no name becomes a path there) |
| M5 Task 3: any signer parse failure fails `read_bundle` | **Kept** (D37): a bundle whose signature block droidless cannot read is one it cannot vouch for; acceptance E9 reads the owner's bundles signed by Gradle, by droidless and by Play |
| Program "Notes for M10": `versions.env` read with `include_str!` outside the crate breaks `cargo package` | **Unchanged, extended** (D35): M7 adds SDK and JDK pins to the same file; M10 moves it once. M7's own new embedded file (M7b's Dockerfile) sits inside its crate so it adds no second case |

## Decisions

Each line is a ruling: what — why — cost if wrong. Rulings that settle the roadmap's "settle
first" questions name their source.

| # | Ruling |
|---|---|
| D1 | **M7 is two plans.** M7a (this one) builds and signs on the host; M7b adds the image, the SDK pack and the containers. M7b's parts (a Dockerfile, a volume, `docker run` command lines, a CI image check) touch none of M7a's crates' logic, only add a way to run the same stages, and M7a alone is a working milestone with its own acceptance run (E); one plan would be over thirty tasks — cost: one more plan page. |
| D2 | **SDK packages are installed with `sdkmanager`**, from the command-line tools (source: https://developer.android.com/tools/sdkmanager: `sdkmanager [--sdk_root=path] packages`, packages named `"platforms;android-36"`, `"build-tools;36.0.0"`, `"ndk;<version>"`; the tools live in `<sdk>/cmdline-tools/latest/`). The page now calls `sdkmanager` deprecated in favour of the Android CLI (`android sdk install`, https://developer.android.com/tools/agents/android-cli.md.txt), but that tool documents no licence handling, collects usage data by default and is fetched from a short link with no checksum; `sdkmanager` documents `--licenses` and prompts per licence. droidless runs `sdkmanager` from the pinned tools build — cost: when Google removes `sdkmanager` from the tools, `setup --download` moves to the Android CLI (one module, `crates/droidless-sdk/src/install.rs`). |
| D3 | **The licence is shown to the user and accepted only by them.** Two gates. (a) Before the command-line tools are downloaded, droidless asks `Google's Android SDK is under the Android Software Development Kit License Agreement (https://developer.android.com/studio/terms). Accept it and download the command-line tools (<n> MB) into <sdk>?` — the download page says "Before downloading, you must agree to the following terms and conditions" (https://developer.android.com/studio#command-line-tools-only), and the agreement's 2.1 and 2.2 say you accept it by clicking or by using the SDK (https://developer.android.com/studio/terms). (b) `sdkmanager` then shows each package's licence itself. At a terminal droidless runs it with `Streams::Inherited`: Google's prompt reaches the user's terminal unchanged and the user types `y`. Gate (a) and (b) are answered only by a person typing at a terminal or by the person passing `--accept-licenses` on the command line; **`--yes` never answers a licence** (it answers droidless's own questions); `--no-input`, no terminal, or `--json` without `--accept-licenses` is exit 23 before anything is downloaded. With `--accept-licenses`, gate (a) passes and droidless writes `y\n` 64 times to `sdkmanager`'s stdin (`Command::stdin_secret` is not needed; a plain `stdin` of those bytes) while `sdkmanager`'s output, licence texts included, goes to droidless's stderr (`Streams::Stderr`), so the texts are still shown. No agent, test or CI job passes `--accept-licenses`, runs `sdkmanager --licenses`, or writes under `<sdk>/licenses/` (Global Constraints) — cost: none; the user can always accept with Google's tools themselves. |
| D4 | **The command-line tools come from `https://dl.google.com/android/repository/commandlinetools-<os>-<build>_latest.zip`**, build `15859902`, checked against the SHA-256 the download page lists (Linux `4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583`, macOS x86-64 `c5a6378ab5cf7e0d5701921405115befff13e9ff7417fb588389338f8bd050f3`, macOS arm64 `835b62a26162b229b441d1f6d4680383815a270809eb33522c0d480fa5002c4e`; source: https://developer.android.com/studio, "Command line tools only"). The page shows the file names and hashes; the host behind its links is not in its text, so the host is the one Google's SDK repository has always used — acceptance E3 records the real link — cost: a one-line change of `CMDLINE_TOOLS_BASE` in `install.rs`. A file whose hash differs is `[sdk] the download of <file> has SHA-256 <got>, not the pinned <want> — run it again; if it repeats, report it` (11) and is deleted. |
| D5 | **What is installed.** `platforms;android-<compileSdk>`, `build-tools;<buildToolsVersion>`, and `ndk;<ndkVersion>` when the module has native code (`externalNativeBuild` in its build file, or `src/main/cpp/`), read from the module's `build.gradle` or `build.gradle.kts` by a token scan (D9); a value the scan cannot read falls back to `versions.env`'s `SDK_PLATFORM=36`, `SDK_BUILD_TOOLS=36.0.0`, `SDK_NDK=<pinned>` with the message `droidless could not read <key> from <file>; it installs <package>, its pinned default`. `platform-tools` and emulators are not installed (a build does not use them) — cost: a project that needs another package fails in Gradle with Gradle's own message; `setup --download` again after editing the build file. |
| D6 | **The Android Gradle plugin's own SDK download is switched off** with `-Pandroid.builder.sdkDownload=false` on every Gradle command. The property is not on a reference page droidless could find; AGP downloads a missing package only when its licence is already accepted in `<sdk>/licenses/`, which only the user writes (D3), so even if the property were ignored nothing is accepted for the user. Acceptance E5 records whether a build with a missing platform downloads it or fails — cost: if ignored, AGP installs a package the user had accepted the licence for, silently. |
| D7 | **The SDK is found in the spec's order:** `--sdk`; `DROIDLESS_ANDROID_SDK`; `sdk.path` in the user config; `ANDROID_HOME`; `ANDROID_SDK_ROOT`; `sdk.dir` in the project's `local.properties`; `<data>/sdk` (`~/.local/share/droidless/sdk`); Android Studio's place (macOS `~/Library/Android/sdk`, Linux `~/Android/Sdk`, Windows `%LOCALAPPDATA%\Android\Sdk`; source for macOS: https://developer.android.com/tools/variables). A directory is an SDK when it holds one of `platforms/`, `build-tools/`, `cmdline-tools/` or `platform-tools/`. An explicit place (the first six) that is not an SDK is `[sdk] <path> (from <source>) is not an Android SDK — fix <source>, or run droidless setup --download --sdk <path>` (11); the two defaults are skipped when absent. Without any: `[sdk] no Android SDK found — run droidless setup --download, or droidless setup --sdk <path>` (11) — none. |
| D8 | **The build sees one SDK.** Gradle gets `ANDROID_HOME` and `ANDROID_SDK_ROOT` both set to the chosen SDK (AGP checks the two agree; source: https://developer.android.com/tools/variables). droidless never writes `local.properties`; when it names another SDK than the chosen one, `setup` and `build` stop: `[sdk] local.properties names the SDK <a>, droidless chose <b> (from <source>) — remove sdk.dir from local.properties, or pass --sdk <a>` (11). Paths are compared after `fs::canonicalize` — none. |
| D9 | **What a project needs is read, not run.** A token scan of `<module>/build.gradle(.kts)` for `compileSdk = N`, `compileSdk N`, `compileSdkVersion N`, `compileSdk { version = release(N) }` (AGP 9's form), `buildToolsVersion "x"`/`= "x"`, `ndkVersion "x"`/`= "x"`, and `externalNativeBuild`. Comments (`//`, `/* */`) are skipped. A value from a variable or a version catalog is "could not read" (D5). Running Gradle to ask would need the SDK it is asking about — cost: a pinned default where the project uses a variable. |
| D10 | **The JDK is found in the spec's order:** `--jdk`; `DROIDLESS_JDK`; `jdk.path` in the user config; `JAVA_HOME`; `java` on `PATH` (resolved through `fs::canonicalize` to `<home>/bin/java`; on macOS, `/usr/bin/java` is Apple's stub, so droidless asks `/usr/libexec/java_home` instead). A home is a JDK when `<home>/release` has `JAVA_VERSION="<major>.…"` and `bin/java`, `bin/keytool` and `bin/jarsigner` exist (`.exe` on Windows). Its major must be at least `droidless.yml`'s `jdk:` when set, else `JDK_MIN=17` from `versions.env` — AGP 9 needs JDK 17 (source: https://developer.android.com/build/releases/gradle-plugin, "JDK 17"; Gradle 9 runs on JVM 17 to 27: https://docs.gradle.org/9.9.0/userguide/compatibility.html). **Narrows the spec**, which reads the AGP version for the floor: droidless does not parse the plugin version. Errors: `[sdk] no JDK found — install a JDK <n> or later and set JAVA_HOME, or pass --jdk <path>`; `[sdk] <path> (from <source>) is a JDK <m>; this project needs <n> or later — …`; `[sdk] <path> (from <source>) has no jarsigner; it is a JRE — install a JDK` (11). droidless never downloads a JDK (spec) — cost: an older project that needs JDK 11 sets `jdk: 11` and `--jdk`. |
| D11 | **Builds run on Linux and macOS only** (spec). `setup --download`, `prepare`, `build` and `run` on Windows are `[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac` (11) before reading anything; `setup` (the report), `check`, `sign`, `upload`, `inspect`, `clean` and `signing …` work on Windows — none. |
| D12 | **The init script.** Groovy (`droidless.init.gradle`, applied with `--init-script`; Groovy init scripts work for Kotlin-DSL builds too), written into the build stage's `.partial` directory with its values in it: `gradle.beforeProject { p -> if (p.path == ':<module>') { p.plugins.withId('com.android.application') { def ac = p.extensions.getByName('androidComponents'); ac.finalizeDsl { ext -> ext.defaultConfig.signingConfig = null; ext.productFlavors.each { it.signingConfig = null }; ext.buildTypes.each { it.signingConfig = null } }; ac.onVariants(ac.selector().all()) { v -> v.outputs.each { o -> o.versionCode.set(<code>); <o.versionName.set('<name>')> } } } } }`. `finalizeDsl` changes the DSL before it locks and `onVariants` sets each output's `versionCode`/`versionName` properties (source: https://developer.android.com/build/extend-agp; `signingConfig` is on `ApplicationBuildType`, `ApplicationDefaultConfig` and `ApplicationProductFlavor` through `ApplicationVariantDimension`: https://developer.android.com/reference/tools/gradle-api/9.5/com/android/build/api/dsl/ApplicationBuildType). The version name is single-quoted with `\` and `'` escaped; a name with a control character is `[config] version in droidless.yml holds a control character — …` (10). A module path is `:` plus segments of `[A-Za-z0-9_.-]`, else `[config]`. AGP 8.0 or later (the APIs are older; 8.0 is the floor droidless tests against) — cost: if Google changes these APIs, D13 catches it at once. |
| D13 | **What Gradle made is checked before it is kept.** The build stage reads the one `.aab` under `<module>/build/outputs/bundle/<variant>/` with `read_bundle`: none or several is `[build] gradle wrote <k> bundles in <dir> — …` (12); its `versionCode` must equal the code droidless set and `versionName` the name when set (`[build] the bundle Gradle wrote has version code <a>, not <b>; droidless's init script did not take effect — check that <module> applies com.android.application, and report this`), and it must be unsigned (`[build] the bundle Gradle wrote is signed although droidless switched signing off — remove android.injected.signing.* from gradle.properties or the build's own signing step`) — the init script failing silently is the one way this design ships the wrong code — none. |
| D14 | **The Gradle command.** `<project>/gradlew` (droidless never runs a `gradle` on `PATH`; no wrapper is `[build] <project> has no Gradle wrapper (gradlew) — add one with gradle wrapper` (12)) with `--init-script <abs> --console=plain -Pandroid.builder.sdkDownload=false :<module>:bundle<Variant>` (`<Variant>`: the variant with its first letter upper-cased; source for `bundle<Variant>`: https://developer.android.com/build/building-cmdline), working directory the project, `EnvPolicy::Tool` plus `ANDROID_HOME`, `ANDROID_SDK_ROOT`, `JAVA_HOME`, with the upload key's entry names in `scrub` (so neither `DROIDLESS_UPLOAD_KEYSTORE` nor its `_PASSWORD` reach Gradle even when the user exported them), `Streams::Stderr`, no timeout (a first build downloads Gradle and dependencies). The Gradle daemon is allowed natively. A non-zero exit is `[build] gradle failed with exit <n> — read its output above, fix the build, then run droidless run --from build` (12) — none. |
| D15 | **Stage directories.** `<project>/.droidless/build/{prepare,build,check,sign,upload}/`, each written as `<stage>.partial/` and renamed when the stage succeeds; a `.partial` left by a killed run is removed when that stage starts. Starting a stage removes the directories of every later stage first, so a signed bundle of an older build can never be uploaded after a new build. Each stage writes `stage.json` `{stage, droidless, startedAt, finishedAt, input: {file, sha256} | null, output: {file, sha256} | null}` plus its own fields; a stage reads its predecessor's `stage.json` and refuses an input file whose SHA-256 differs from the one recorded (`[<stage>] .droidless/build/<prev>/app.aab changed after droidless <prev> wrote it — run droidless run --from <prev>`). The first write creates `.droidless/.gitignore` holding `*`. The `upload/` directory holds only `upload.json` and `stage.json` — none. |
| D16 | **The version code of a build.** `--version-code <n>` wins; else `droidless.yml`'s `build:` (absent → `next`): an integer is used as is (above 0, at most `MAX_VERSION_CODE`); `next` and `dated` read Play once (M5's `codes_on_play` and `next_code`, read-only, an edit opened and deleted) before Gradle starts. The API credential is resolved in droidless and never reaches Gradle (`EnvPolicy::Tool` scrubs it). The version name: `droidless.yml`'s `version`, else the project's own — none. |
| D17 | **No password and no keystore ever reach an argument.** `keytool` and `jarsigner` take every password as `-storepass:env NAME`, `-keypass:env NAME`, `-srcstorepass:env NAME`, `-srckeypass:env NAME`, `-deststorepass:env NAME` (sources: https://docs.oracle.com/en/java/javase/21/docs/specs/man/jarsigner.html and https://docs.oracle.com/en/java/javase/21/docs/specs/man/keytool.html, the `:env` and `:file` modifiers), with `NAME` one of `DROIDLESS_KEYTOOL_STOREPASS`, `DROIDLESS_KEYTOOL_SRCSTOREPASS`, `DROIDLESS_KEYTOOL_SRCKEYPASS`, `DROIDLESS_JARSIGNER_STOREPASS`, `DROIDLESS_JARSIGNER_KEYPASS`, set only in that child's environment through `Command::secret_env` (Task 1). The keystore is a file the child reads by path (D18). **Windows the same**: the variable is in the child's environment block passed to `CreateProcessW`, not its command line, and no other user can read another's process environment. Gradle never sees a key: the project's signing is switched off (D12) and the entry names are scrubbed (D14). `apksigner` is not used (D21) — cost: none. |
| D18 | **The keystore file.** For each `sign`, `create`, `import` or `export`, the key is written with `fs::write_new_private` (0600, refusing an existing file) as `droidless-sign-<pid>-<16 hex>.p12` into the runtime directory when it exists and is private, else `<state>/sign/` (0700). It is removed by a guard's `Drop` on every return, by the signal cleanup (Task 3) on SIGINT, SIGTERM and SIGHUP (and Windows console control events), and, after SIGKILL or a power loss, by a sweep at the start of every `sign`, `signing …` and `clean` that removes such files whose pid is not alive. The spec's "removed also when killed" — cost: none. |
| D19 | **`signing upload-key create` drives `keytool`. Departs from the spec**, which leaves "RSA key and self-signed certificate made in Rust, checked by keytool in CI" to the builder: the JDK is needed to sign anyway, and `keytool -genkeypair` makes the key, the certificate and the PKCS #12 file Google's own tools make, where Rust would need hand-built PKCS #12 and X.509 encoding. `keytool -genkeypair -keystore <tmp> -storetype PKCS12 -storepass:env DROIDLESS_KEYTOOL_STOREPASS -alias <alias> -keyalg RSA -keysize 4096 -validity 10000 -dname <dname>` (`-validity 10000` as Google's own example: https://developer.android.com/build/building-cmdline); `alias` `upload` unless `--alias`; `dname` `CN=<package>` (else `CN=droidless upload key`) unless `--dname`; the password is 32 random bytes, base64url. Acceptance E10 uploads a bundle signed by such a key to a fresh test app's internal track only if the owner wants a second app; otherwise E10 checks the key with `keytool -printcert` — cost: `create` needs a JDK. |
| D20 | **Where the upload key lives.** The entry `signing.uploadKey` (default `DROIDLESS_UPLOAD_KEYSTORE`) holds the PKCS #12 bytes, kind `UploadKey`, fields `alias`, `certificateSha256`, `keyAlgorithm`, `notAfter`; the entry `<name>_PASSWORD` holds its password (kind `Password`), both `@<developer>` when a developer is set, both stored with `store_or_rescue`. The resolver's order holds (`NAME`, `NAME_FILE`, the store): in the environment `DROIDLESS_UPLOAD_KEYSTORE` is the keystore in base64 (standard alphabet, padding optional, whitespace ignored), `DROIDLESS_UPLOAD_KEYSTORE_FILE` a path to the raw file; `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD(_FILE)` its password (`as_password()`); an optional `DROIDLESS_UPLOAD_KEY_PASSWORD(_FILE)` the key's own password when it differs (a JKS from CI). The alias: `droidless.yml`'s `signing.alias`, else the entry's `alias` field, else `upload`. Errors: `[sign] no upload key: droidless found no <name> in the environment or the store — run droidless signing upload-key create or import, or set <name>` (14) — none. |
| D21 | **Bundles are signed with `jarsigner`, never `apksigner`** ("You cannot use apksigner to sign your app bundle": https://developer.android.com/build/building-cmdline). `jarsigner -keystore <tmp> -storepass:env DROIDLESS_JARSIGNER_STOREPASS [-keypass:env DROIDLESS_JARSIGNER_KEYPASS] -digestalg SHA-256 -sigalg SHA256withRSA|SHA256withECDSA -signedjar <out> <in> <alias>`; the algorithm follows the certificate's key (RSA OID 1.2.840.113549.1.1.1, EC 1.2.840.10045.2.1; anything else is `[sign] the upload key is a <alg> key — Play needs an RSA or EC upload key; make one with droidless signing upload-key create`). No `-storetype`: the JDK detects JKS and PKCS #12. SHA-256 is chosen over jarsigner's SHA-384 default (same page) because it is what Android Studio writes. Then `jarsigner -verify <out>` (no `-strict`: a self-signed upload certificate is a strict-mode warning, code 4), and droidless reads the signed file back with `read_bundle`: its signer's SHA-256 must equal the certificate's (`keytool -exportcert -rfc`, parsed in Rust). Failures are `[sign]` (14). Acceptance E6 records that Play accepts the signature — cost: if Play refused SHA-256, one constant. |
| D22 | **`import` converts.** `signing upload-key import <file>` reads the store password from `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD(_FILE)` or the terminal (no echo, the passphrase seam), the key password from `DROIDLESS_UPLOAD_KEY_PASSWORD(_FILE)` or a second question (`Key password (press Enter if it is the store's):`), and runs `keytool -importkeystore -srckeystore <file> -srcstorepass:env … [-srckeypass:env …] -srcalias <alias> -destkeystore <tmp> -deststoretype PKCS12 -deststorepass:env DROIDLESS_KEYTOOL_STOREPASS` with a new random password, so the stored keystore holds only that alias with one password (PKCS #12 has one). `--alias` is required when the file holds more than one key; droidless reads the aliases with `keytool -list -rfc` and only the `Alias name:` lines it needs are taken as the JDK prints them in English (`-J-Duser.language=en`) — none. |
| D23 | **`signing enroll` and `signing rotate`** call the pin's `applications.appSigning.enrollApp` and `rotateAppSigningKey` (revision 20261130; both only for a Google Cloud KMS key the developer hosts; standard enrollment has no API). `enroll --kms-key <cryptoKeyVersion> [--certificate <pem>] [--upload-certificate <pem>]`: with `--certificate` an `enrollNewApp{cloudKmsKeyAndCert}`, else `enrollExistingApp{cloudKmsKey}`; `--upload-certificate` defaults to the stored upload key's certificate. `rotate --kms-key <v> --certificate <pem> --lineage <file> --reason compromised|stronger|multiple-apps|routine|other`. Both ask first (`MayAsk`; neither can be undone), `--dry-run` prints the body and sends nothing; the answer's fingerprints are shown. Not run in acceptance — cost: an API shape droidless never ran against Google; Google's error is shown as is. |
| D24 | **`check` is M5's `check_bundle` at its own stage.** It gains an expectation: `Expect::Unsigned` in the check stage (an already signed bundle is `[check] <file> is signed already — droidless signs it in the sign stage; build it with droidless build`), `Expect::Signed` in `upload` (M5's rule). Package against `require_app`, not debuggable, version code within range, target API floor and 16 KB as M5 (warnings stay warnings); its record `check.json` holds the `BundleInfo` summary and the warnings. `check --bundle <file>` checks a bundle from elsewhere and copies it into the stage — none. |
| D25 | **`upload` with no file** uploads `.droidless/build/sign/app.aab` and writes `upload/upload.json` `{packageName, versionCode, sha256, track, status, userFraction, reused, committed, file, uploadedAt}` (M5 D30's fields plus the last two); with a file, M5's behaviour, unchanged, and no `upload.json`. `--dry-run` writes nothing — none. |
| D26 | **`run [<dir>]`** runs the stages from `--from` (default `prepare`) to `--to` (default `upload`) in order, each exactly as its own command would; `--from` after `--to` is `[run] --from <a> comes after --to <b> — …` (2); `<dir>` with `--project` is a usage error (64). `--bundle <file>` only with `--from check`. A failing stage stops the run with its own error and exit code and the hint `then run droidless run --from <stage>`. Resuming is `--from` plus M5's reuse of a bundle already on Play (by SHA-256); droidless does not guess which stage to resume. `--dry-run` says which stages would run, reads the SDK, JDK and key's presence, and runs nothing. CI's two steps are `run --to check` then `run --from sign` (spec) — none. |
| D27 | **`prepare` in M7** knows only `type: gradle` (the default), for which it does nothing (`Nothing to prepare for a gradle project.`, stage marked done). `react-native`, `tauri` and `cargo` are `[config] droidless.yml's type <t> is not supported yet — use type: gradle and point gradle.module at the Android project` (10) (M8); a `--config` overlay is refused as M4 does — none. |
| D28 | **`inspect`.** `inspect <file>`: an `.aab` gives M5's `BundleInfo`, an `.apk` the new `ApkInfo` (D30), by the file's first bytes and name. `inspect` with no file reports the project: SDK (path, source), JDK (path, major, source), type, module, variant, the Gradle task, the version scheme, whether the upload key entry is found (by name, never read), and which stages are complete. Never asks; changes nothing — none. |
| D29 | **`clean`** removes the project's `.droidless/build/`; `clean --all` also removes `<cache>` (downloads, M7b's Gradle cache) and, in M7b, droidless's images and the SDK pack. It never removes an SDK, a JDK or a secret. `--all` asks (`MayAsk`); `--dry-run` lists — none. |
| D30 | **APKs are read** (closes M5 D4's narrowing). Android's binary XML (`RES_XML_TYPE` 0x0003; string pool 0x0001 in UTF-8 or UTF-16 with every offset and length bounds-checked; resource map 0x0180; start element 0x0102 with typed attribute values: int dec 0x10, int hex 0x11, boolean 0x12, string 0x03, reference 0x01 read as `Unresolved` as M5's D3), native libraries under `lib/<abi>/`, the 16 KB rule on each `.so` (`p_align` and the stored entry's data offset modulo 16384, a compressed library passes), and the signer: v1 (`META-INF`, M5's reader) or the APK Signing Block before the central directory (magic `APK Sig Block 42`, v2 ID `0x7109871a`, v3 ID `0xf05368c0`; first certificate of the first signer). Source: https://source.android.com/docs/security/features/apksigning/v2 — none. |
| D31 | **Extraction is refused, not repaired.** An entry whose name is empty, holds NUL, `\`, a `..` segment, starts with `/`, or has a drive prefix (`C:`), or whose external attributes mark a symlink (made-by Unix and `S_IFLNK`), stops the whole extraction: `[sdk] <archive> holds an entry droidless will not extract (<reason>) — download it again` (11). Sizes and CRC are checked as they stream; the declared sizes may not sum above the limit (`2 GiB` for the tools); files get 0o755 when made-by Unix with any execute bit, else 0o644. Extraction goes into `<dest>.partial`, renamed on success — none. |
| D32 | **Long children write to droidless's stderr.** `Streams::Stderr`: stdin is the null device unless the command has stdin bytes; the child's stdout and stderr both go to droidless's stderr, so `--json` keeps stdout for droidless's one JSON document. Gradle, `sdkmanager` with `--accept-licenses`, `keytool` and `jarsigner` diagnostics use it; only the interactive `sdkmanager` inherits all three — none. |
| D33 | **CI builds the sample with the runner's own SDK.** GitHub's `ubuntu-24.04` image ships an Android SDK at `ANDROID_HOME` with its licences accepted by the image's maintainers (https://github.com/actions/runner-images); droidless's CI never runs `sdkmanager` and accepts nothing. The `sample` job pins the sample's `compileSdk` and build tools to what the image has (the implementer reads the image's software list and names it in the job's comment). A JDK 17 comes from `actions/setup-java` (Temurin), pinned by SHA — cost: if the owner does not want CI to use an SDK whose licence a third party accepted, the job is removed and the sample is built only in acceptance (E5). |
| D34 | **The sample.** `samples/hello-gradle`: one module `app`, package `io.github.fmsouza.droidless.sample`, one Java `MainActivity` without AndroidX (no dependency downloads beyond AGP), `compileSdk 36`, `minSdk 24`, `targetSdk 36`, `versionCode 1`, the latest AGP 9.5.x and the Gradle version its table names, the wrapper jar with `distributionSha256Sum` set and checked (`gradle/actions/wrapper-validation`, pinned), and a `release` signing config naming a keystore that does not exist — a build that succeeds proves droidless switched signing off. Its `droidless.yml`: `type: gradle`, `build: next`, `gradle: {module: app, variant: release}`, `release: {track: internal}`. The package is the test app's, so acceptance uploads it there — none. |
| D35 | **Pins.** `versions.env` gains `SDK_PLATFORM=36`, `SDK_BUILD_TOOLS=36.0.0`, `SDK_NDK=<the current LTS from https://developer.android.com/ndk/downloads, fetched by Task 2's implementer and named with the date in a comment>`, `SDK_CMDLINE_TOOLS_BUILD=15859902`, `SDK_CMDLINE_TOOLS_SHA256_LINUX`, `…_MAC_X86_64`, `…_MAC_ARM64` (D4), `JDK_MIN=17`. `droidless_core::versions` keeps refusing an unknown key; its `KEYS` list grows. The `include_str!` outside the crate stays an M10 item (Carried) — none. |
| D36 | **`dl.google.com` joins the hosts droidless may reach**, as a host that never gets a bearer token (the rule `.googleusercontent.com` has), in `droidless-http`'s `hosts.rs`. Downloads stream to `<cache>/downloads/<file>.partial` through `Transport::stream`, hashed while written, renamed on a matching hash; one already there with the right hash is reused — none. |
| D37 | **A signer droidless cannot parse still fails `read_bundle`** (Carried). `sign` reads its own output and must find its own certificate; a reader that skipped an unreadable block would let a corrupt signature through `upload`'s `Expect::Signed` — cost: a bundle signed by a tool droidless does not understand is refused; E9 records the owner's real ones. |
| D38 | **A cache directory.** `Dirs.cache`: `$XDG_CACHE_HOME/droidless` when absolute, else `~/.cache/droidless` on Linux and macOS; `%LOCALAPPDATA%\droidless\cache` on Windows. Only downloads and (M7b) the container Gradle cache live there; `clean --all` empties it — none. |
| D39 | **User config keys** `sdk.path` and `jdk.path` (absolute paths, written by `setup --sdk` and `setup --jdk`), rows in `docs/config.md`. `setup --download` records `sdk.path` when it installed into a place D7 would not find by default — none. |
| D40 | **`setup` alone reports and changes nothing**: the SDK and JDK chosen (path, source) or why none, what the project needs and which packages are missing, and the next command. It exits 0 whatever it finds; the JSON has `ready: true | false` — a report that fails would stop `setup` being the first command a user runs — cost: a script must read `ready`. |

## The roadmap's "settle first" questions

1. **How the init script sets the version code and name and switches signing off on current AGP.**
   Settled by D12 from the AGP extension guide and the 9.5 DSL reference: `finalizeDsl` nulls
   `signingConfig` on the default config, every flavor and every build type; `onVariants` sets
   every output's `versionCode` and `versionName`. D13 checks the result in every build, so an AGP
   that ignores it fails loudly. Acceptance E5 builds the sample (whose release signing config
   points at a missing keystore) with the owner's AGP 9.5.
2. **Google's current SDK install tool and its licence prompt.** Settled by D2–D4 from the
   `sdkmanager` page, the Android CLI pages and the download page: `sdkmanager` from the pinned
   command-line tools; droidless's own question before the download, then Google's prompt reaching
   the user's terminal unchanged (or `--accept-licenses`, typed by the user, never `--yes`).
   Acceptance E3 records the real download link, the hash and how `sdkmanager`'s prompts looked.
3. **The keystore to `jarsigner` with no password in argv, on Windows too.** Settled by D17–D18
   and D21 from the `jarsigner` and `keytool` manual pages: the keystore is a 0600 file removed on
   every exit path; every password goes through `-…pass:env NAME` with `NAME` only in the child's
   environment; Windows passes the environment block, not the command line. Gradle never sees a key.
   Tests assert no argument holds a password or a keystore byte (Review Focus 1); CI's `real-jdk`
   job runs the real tools on Linux, macOS and Windows.
4. **The Docker image base and the CI check that nothing of Google's SDK is in it.** M7b, D1–D4.

## Global Constraints

- The Global Constraints of the M1–M5 plans hold, with "How every task runs": tests first and
  failing; implement; the named tests pass with clippy clean; commit.
- **No new external crate.** If a task seems to need one, stop and report.
- **New crates `crates/droidless-sdk`, `crates/droidless-sign`, `crates/droidless-build`**, each
  copying `droidless-store`'s `[package]` table with `[lints] workspace = true`, created in the task
  of their first code. Dependencies: `sdk → core, http, artifact`; `sign → core, secrets, artifact`;
  `build → core, sdk, sign, artifact, manifest, store`; `cli → sdk, sign, build`. `droidless-sign`
  never depends on `droidless-http`: it reaches no network.
- **Nobody but the user accepts a licence.** No agent, test, fixture or CI step runs
  `setup --download`, passes `--accept-licenses`, runs `sdkmanager` (with or without `--licenses`),
  or writes a file under any `licenses/` directory of an SDK. Tests that exercise `sdkmanager` use
  the scripted runner and fake SDK trees in a temp directory.
- **No test touches the real macOS Keychain or another system store**; signing tests use the
  memory store (`Home`). **No test reaches the network**: downloads go through
  `ScriptedTransport`.
- **No password, keystore byte or token in argv, a log line, an error, JSON or `Debug`.** Every
  test that builds a `keytool`, `jarsigner`, `sdkmanager` or Gradle `Command` asserts that no
  argument contains the password (or any 8-byte run of the keystore) and that the secret's only way
  in is `secret_env` or stdin.
- **Real tools only in marked tests.** Tests that run a real `keytool`/`jarsigner` are `#[ignore]`
  and run where `DROIDLESS_TEST_REAL_JDK=1` (CI's `real-jdk` job); a real Gradle build only in CI's
  `sample` job.
- **A dependency lands in the task of its first use** (`cargo machete`). **Nothing is dead at a
  commit**: an item built in one task and read later carries
  `#[cfg_attr(not(test), expect(dead_code, reason = "<who reads it>"))]`, removed by the reader.
  Every public type derives `Debug` at least.
- **A test that asserts something was not sent or not run also asserts one positive result.** Test
  names follow `test-naming` (`outcome_when_condition`, at most 90 characters); commit subjects at
  most 72 characters.
- Every error is `[stage] cause — fix` with exactly one ` — `. Exit codes: SDK and JDK `Stage::Sdk`
  (11); Gradle `Stage::Build` (12); bundle checks `Stage::Check` (13); signing `Stage::Sign` (14);
  Google's refusals in `upload` `Stage::Upload` (15); `prepare` `Stage::Prepare` (19); `run`'s own
  usage `Stage::Run` (2); a licence or question without a terminal `Stage::Input` (23).
- Every new command: a registry row, an arm in `path_of`, its docs page with examples, JSON and exit
  codes (Task 19), `--dry-run` when it changes anything.
- The docs clause binds at the end: Task 19 writes the pages; the reviews of Tasks 1–18 do not ask
  for them.
- A test found green on its first run is reported as "green on first run" with its reason.

**What M1–M5 give every task** (use without a "Consumes" line):

```rust
// droidless-core
Error::new(Stage, cause).with_fix(fix); Stage::{Run 2, Config 10, Sdk 11, Build 12, Check 13, Sign 14, Upload 15, Prepare 19, Input 23, Usage 64, …}
Command::{new, arg, env, env_policy, streams, scrub, timeout, stdin_secret}; EnvPolicy::{Tool, Only, Trusted, Empty}; Streams::{Captured, Inherited, Null}
ProcessRunner::{run, spawn}; Output{status, stdout, stderr}; ProcessHooks{pre_spawn, kill_tree}; Secret; Random; Clock; Env; Dirs{config, data, state, runtime}
fs::{read, read_optional, read_secret, read_secret_file, is_dir, exists, canonicalize, is_executable_file, list, create_private_dir, write_new_private,
     create_dirs, create_file, rename, remove, remove_tree, walk, write_atomic, write_new_with, open, check_private}
Interaction{yes, no_input, terminal}::confirm; UserConfig::{load, set_developer}; versions::{floors, KEYS}; Ui::{result, message}
// droidless-http
Transport::{send, stream(request, sink)}; Request; hosts::{API_HOSTS, OTHER_HOSTS, IMAGE_SUFFIX}; testing::ScriptedTransport
// droidless-secrets
Resolver::resolve(base, developer) -> Option<Resolved{secret, source: Source::{Env, File, Store}, entry}>; Resolved::as_password()
Kind::{UploadKey, Password, …}::for_name; Metadata{kind, developer, created, expires, fields}; Entry; store_or_rescue(store, entry, secret, dirs, random)
// droidless-artifact
read_bundle(path) -> BundleInfo{…, signer: Option<Signer{certificate_sha256, files}>, page_size, …}; ZipAlignment; Archive{open, entries, find, read, read_prefix}
// droidless-store
upload::{check_bundle, bundle_on_play, send_bundle, OnPlay::{Held, Missing}}; codes::{codes_on_play, next_code}; preflight::{Inputs, checks}
// droidless-play
Play::{read, change, call}; generated::appsigning::{enroll_app, rotate_app_signing_key}; types::{EnrollAppRequest, RotateAppSigningKeyRequest, …}
// droidless-manifest
ProjectFile{package, developer, kind: ProjectType, version, build, gradle: {module, variant}, jdk, image, signing: {upload_key, alias}, release, …}; MAX_VERSION_CODE
// droidless-testkit
ScriptedProcessRunner::{new, then(Output), ran(), killed()}; BundleFixture; ManifestFixture; fake_certificate; pkcs7_with_certificate; ScriptedTransport; FakeClock
// droidless-cli
Context::{confirm, read_input, developer, project_file, store, places, require_app, play, project_dir, global, seams{runner, asker, transport, random, …}}
Home::{new, with_env, with_play, edit, answer, empty, calls, file, project, config, run, run_typing}
```

**How a command is added** (unchanged): a variant with its `clap::Args` struct in `cli.rs`; a row
in `REGISTRY` and an arm in `path_of` in `registry.rs`; an arm in `commands::run`; the handler
`pub(crate) fn <name>(context: &mut Context<'_>, args: &<Args>) -> Result<()>` ending in
`context.ui.result(&human, &json!({…}))`. A command with required arguments also gets a row in
`registry_test.rs`'s `path_of_names_the_registered_path_when_given_each_parsed_command`. No option
name may contain a word `cli_test.rs` forbids (`keystore`, `password`, …): the key's entry is
`--entry`, never `--keystore`.

## Review Focus

1. **A secret reaching an argument, Gradle, a log, an error or JSON.** The keystore password typed
   at import, the generated one at create, `DROIDLESS_UPLOAD_KEYSTORE(_PASSWORD)` exported in the
   user's shell while Gradle runs, the API credential during a build with `build: next`, a
   `jarsigner` failure whose stderr names the alias: no argument, Gradle environment, message or
   `Debug` holds a secret. Tasks 1, 10, 11, 13, 14.
2. **A keystore left on disk, or the wrong bundle signed or uploaded.** Ctrl-C during `jarsigner`;
   a crash after the keystore is written; a stale `.droidless/build/sign/` after a new build; a
   bundle changed by hand between stages; an already signed bundle given to `sign`; a signature
   whose certificate is not the upload key's: the file is gone, later stages are removed, the hash
   chain refuses, `[sign]` refuses. Tasks 3, 10, 13, 15.
3. **The init script silently not taking effect.** A module that applies the plugin through a
   convention plugin, a Kotlin-DSL build, a release build type with its own signing config, a
   `local.properties` naming another SDK, AGP downloading what is missing: the version code is
   verified, an unsigned bundle is required, the two SDK paths are compared. Tasks 7, 13, 14.
4. **A licence accepted without the user.** `--yes`, `--no-input`, no terminal, `--json`, an
   `sdkmanager` that prompts again after droidless's question: nothing is downloaded or run unless a
   person typed `y` or passed `--accept-licenses`. Tasks 2, 8, 9.
5. **Hostile archives.** A cmdline-tools ZIP (or APK) with `../`, `C:\`, an absolute name, a NUL, a
   symlink entry, a declared size of 4 GiB, a CRC mismatch, a binary XML string pool whose offsets
   point past its chunk: a bounded `[sdk]` or `[check]` error, nothing written outside the
   destination, never a panic. Tasks 4, 5.

## File structure

| Path | Responsibility |
|---|---|
| `crates/droidless-store/src/{submit,preflight}.rs`, `droidless-artifact/src/{config,bundle,wire}.rs` | carried items (Task 0) |
| `crates/droidless-core/src/process.rs`, `lanekeep.json`, `droidless-testkit/src/process.rs` | `Streams::Stderr`, `secret_env`, child hooks; the scripted runner's side effects (Task 1) |
| `crates/droidless-core/src/{dirs,config,versions,interaction,env}.rs`, `versions.env`, `docs/config.md` | cache dir, `sdk.path`/`jdk.path`, SDK and JDK pins, the licence question, `Platform` (Task 2) |
| `crates/droidless-sys/src/{lib,unix,windows}.rs` | signal cleanup, `process_alive` (Task 3) |
| `crates/droidless-artifact/src/extract.rs`, `droidless-core/src/fs.rs` | ZIP extraction; `fs::copy`, `fs::create_with_mode` (Task 4) |
| `crates/droidless-artifact/src/{axml,apk,signing_block,certificate}.rs`, `droidless-testkit/src/apk.rs` | APK reading (Task 5) |
| `crates/droidless-sdk/src/{lib,sdk,jdk,needs}.rs`, `droidless-testkit/src/trees.rs` | finding the SDK and JDK; what a project needs (Tasks 6, 7) |
| `crates/droidless-sdk/src/install.rs`, `droidless-http/src/hosts.rs` | downloads, the tools, `sdkmanager` (Task 8) |
| `crates/droidless-cli/src/commands/setup.rs` | Task 9 |
| `crates/droidless-sign/src/{lib,key,keystore,keytool,jarsigner}.rs` | Task 10 |
| `crates/droidless-cli/src/commands/signing.rs` | Tasks 11, 12 |
| `crates/droidless-build/src/{lib,stages,init_script,gradle}.rs` | Task 13 |
| `crates/droidless-cli/src/commands/{prepare,build,check}.rs`, `droidless-store/src/upload.rs` | Task 14 |
| `crates/droidless-cli/src/commands/{sign,upload}.rs` | Task 15 |
| `crates/droidless-cli/src/commands/run.rs` | Task 16 |
| `crates/droidless-cli/src/commands/{inspect,clean}.rs` | Task 17 |
| `samples/hello-gradle/`, `.github/workflows/ci.yml` | Task 18 |
| `docs/build.md`, `docs/signing.md`, `docs/setup.md` and others | Task 19 |

---

### Task 0: Carried items

**Files:** Modify `crates/droidless-store/src/{submit,preflight}.rs` and their tests;
`crates/droidless-artifact/src/{config,bundle}.rs`, `config_test.rs`, `bundle_test.rs`,
`wire_test.rs`.

- [ ] **0.1 `submit` lists a taken version code.** `bundle_on_play` gains `OnPlay::Taken` (a bundle
  with the file's code and another SHA-256) instead of returning `Err`; `upload`'s `send_bundle`
  keeps its error by mapping `Taken` to the same `[check] version code <n> is on Play with other
  contents — build it with droidless next-build's code`. `preflight::Inputs` gains
  `bundle_taken: bool`; the `bundle-version-code` check fails with message
  `version code <n> is on Play with other contents` and that fix; the other checks still run.
  Tests: `submit_lists_a_taken_version_code_with_the_other_failures_when_play_holds_it` (exit 21,
  `bundle-version-code` `ok: false`, at least one other check present),
  `upload_is_exit_13_when_the_version_code_is_on_play_with_other_contents` (M5's, still green).
- [ ] **0.2 An unknown `PageAlignment` is a failing reading.** `ZipAlignment::Unknown(u64)`;
  `read_alignment` returns it instead of `Err`; `passes()` is false for it; `problems()` names
  `page alignment <n>, which droidless does not know — update droidless, or build with
  PAGE_ALIGNMENT_16K`. Tests: `read_bundle_reads_an_unknown_page_alignment_as_failing_when_config_has_7`,
  `problems_names_the_unknown_alignment_when_it_is_unknown`.
- [ ] **0.3 The decoder's bounded memory.** Tests only:
  `fields_returns_slices_of_its_input_when_decoding` (every `Value::Bytes` slice lies within the
  input's address range) and `fields_is_an_error_without_reading_when_a_length_claims_4_gib`
  (a length varint of 2^32 on a 16-byte input: an error, and nothing past the input read). Green on
  first run is expected and is reported so.
- [ ] Commit: `fix(store): list a taken version code in the pre-flight`.

### Task 1: Process seams for long children and secret variables

**Files:** Modify `crates/droidless-core/src/process.rs`, `process_test.rs`;
`crates/droidless-testkit/src/process.rs`; `crates/droidless-cli/src/context.rs` (`Seams::real`
hooks); `lanekeep.json` (`*io::stderr` allowed in `crates/droidless-core/src/process.rs`).

**Produces:**

```rust
pub enum Streams { Captured, Inherited, Null, /// stdin null (or the command's bytes); stdout and stderr to droidless's stderr
                   Stderr }
impl Command {
    /// Sets `name` in this child's environment only; the value is zeroized on drop and never shown.
    pub fn secret_env(self, name: impl Into<String>, value: &Secret) -> Self;
    /// Plain bytes on stdin (not a secret), for `sdkmanager --accept-licenses`'s answers.
    pub fn stdin_bytes(self, bytes: Vec<u8>) -> Self;
}
pub struct Command { …, pub secret_env: Vec<(String, Zeroizing<String>)> }   // added after env filtering, like `env`
pub struct ProcessHooks { pub pre_spawn, pub kill_tree, /// a child started / ended (for the signal cleanup)
                          pub started: fn(u32), pub ended: fn(u32) }
// testkit
impl ScriptedProcessRunner { pub fn then_doing(self, output: Output, effect: Box<dyn Fn(&Command) -> std::io::Result<()> + Send + Sync>) -> Self; }
```

**Rules:**
- `run` accepts `Stderr` (`check_run_streams` allows it); `spawn` refuses it as it refuses
  `Captured`. `pre_spawn` (own session) runs for `Tool`/`Only` children unless the streams are
  `Inherited` (an interactive child must stay in the terminal's foreground group, so Ctrl-C and its
  prompt reach it).
- `Debug` of `Command` lists `secret_env` by name only; `child_env` (the function tests read) never
  returns secret values — a separate `child_secret_env` used only by the real runner does.
- A `secret_env` name equal to a scrubbed or `DROIDLESS_*` name is still set (it is the command's
  own, as `env` is).
- `Seams::real` sets `started`/`ended` to Task 3's `droidless_sys::cleanup::{watch_group,
  forget_group}` once Task 3 lands; until then no-ops (Task 3 wires them).

**Tests:** `stderr_streams_send_child_stdout_to_stderr_when_run` (a real `sh -c 'echo out'`
under `cfg(unix)`, droidless's stdout captured empty by running the test binary as a child of
itself, as M1's stream tests do); `secret_env_is_set_in_the_child_when_run` (`sh -c 'printf %s
"$X"'` captured equals the value); `debug_names_secret_env_without_its_value_when_formatted`;
`child_env_leaves_out_secret_env_when_listed`; `run_accepts_stderr_streams_when_checked`;
`spawn_refuses_stderr_streams_when_checked`; `inherited_children_keep_the_terminal_group_when_spawned`
(the pre-spawn hook not called); `then_doing_runs_the_effect_before_answering_when_scripted`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(core): stream long children and pass secrets by env`.

### Task 2: Cache directory, SDK config keys, pins, the licence question

**Files:** Modify `crates/droidless-core/src/{dirs,config,versions,interaction,env}.rs` and their
tests; `versions.env`; `docs/config.md` (two rows); `crates/droidless-cli/src/context.rs`
(`accept_licence`); `crates/droidless-cli/src/cli.rs` (shared `ToolFlags`).

**Produces:**

```rust
pub struct Dirs { …, pub cache: PathBuf }                     // D38
pub struct UserConfig { …, pub sdk_path: Option<PathBuf>, pub jdk_path: Option<PathBuf> }
impl UserConfig { pub fn set_sdk_path(dirs, &Path, random) -> Result<()>; pub fn set_jdk_path(dirs, &Path, random) -> Result<()>; }
pub struct SdkPins { pub platform: u32, pub build_tools: String, pub ndk: String, pub cmdline_tools_build: String,
                     pub cmdline_tools_sha256_linux: String, pub cmdline_tools_sha256_mac_x86_64: String,
                     pub cmdline_tools_sha256_mac_arm64: String, pub jdk_min: u32 }
pub fn versions::sdk_pins() -> SdkPins;                       // D35
pub enum Os { Linux, MacOs, Windows } pub enum Arch { X86_64, Aarch64 }
pub struct Platform { pub os: Os, pub arch: Arch } impl Platform { pub fn current() -> Self }   // in env.rs
impl Interaction {
    /// A licence: answered only by a typed `y` at a terminal or by `accepted` (the user's --accept-licenses); never by `yes`.
    pub fn accept_licence(&self, asker: &dyn Asker, question: &str, accepted: bool) -> Result<bool>;
}
// cli.rs: shared by setup, build, run, sign, signing upload-key create|import|export
ToolFlags { #[arg(long, value_name = "PATH")] sdk: Option<PathBuf>, #[arg(long, value_name = "PATH")] jdk: Option<PathBuf> }
// context.rs
pub(crate) fn accept_licence(&mut self, question: &str, accepted: bool) -> Result<()>;   // false → Err below
```

**Rules:** `sdk.path`/`jdk.path` must be absolute (`[config] sdk.path in <file> is not an absolute
path — …`). `accept_licence` without a terminal, under `--no-input`, or under `--json` with
`accepted` false: `[input] setup --download needs your acceptance of Google's SDK licences — run it
at a terminal, or pass --accept-licenses if you accept them` (23). A typed answer other than `y`/
`yes`: `[input] you did not accept the licence; nothing was downloaded — run it again to accept` (23).

**Tests:** `cache_is_under_xdg_cache_home_when_it_is_absolute`; `cache_is_dot_cache_when_xdg_is_unset`;
`cache_is_under_localappdata_when_on_windows`; `parse_reads_sdk_and_jdk_paths_when_set`;
`parse_is_a_config_error_when_sdk_path_is_relative`; `sdk_pins_parse_when_read_from_versions_env`;
`parse_refuses_an_unknown_key_when_one_is_added` (M5's, still green);
`accept_licence_is_false_with_yes_alone_when_there_is_no_terminal` (exit 23);
`accept_licence_is_true_when_the_flag_is_given_without_a_terminal`;
`accept_licence_asks_and_takes_a_typed_y_when_at_a_terminal`;
`accept_licence_is_exit_23_under_json_without_the_flag_when_at_a_terminal`;
`set_sdk_path_keeps_the_other_keys_when_written`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(core): add the cache, sdk pins and a licence question`.

### Task 3: Removing secrets when killed

**Files:** Create `crates/droidless-sys/src/cleanup.rs` (with `unix.rs`/`windows.rs` halves) and
`cleanup_test.rs`; modify `crates/droidless-sys/src/lib.rs`; `crates/droidless-cli/src/main.rs`
(`cleanup::install()` once); `crates/droidless-cli/src/context.rs` (`started`/`ended` hooks).

**Produces:**

```rust
pub mod cleanup {
    /// Installs SIGINT, SIGTERM and SIGHUP handlers (Windows: SetConsoleCtrlHandler) once.
    pub fn install();
    /// Registers a file to unlink if droidless is killed; the guard unregisters on drop.
    pub fn remove_on_signal(path: &Path) -> FileGuard;
    pub fn watch_group(pid: u32); pub fn forget_group(pid: u32);
}
pub fn process_alive(pid: u32) -> bool;   // unix kill(pid, 0) == 0 or EPERM; windows OpenProcess + GetExitCodeProcess STILL_ACTIVE
```

**Rules:** The handler touches only pre-built state: a fixed array of 16 `CString` paths and 16
pids behind atomics (no allocation, no lock), calls `unlink` and `kill(-pid, SIGTERM)`, restores
the default disposition and re-raises, so the exit status still says "killed by signal". Registering
a 17th file is `Err` (`[sign] too many keystore files at once — report this as a bug`). Windows: the
console handler deletes the files (`DeleteFileW`) and returns `FALSE` so the default handler ends
the process. `unsafe` stays in this crate.

**Tests:** `remove_on_signal_unlinks_the_file_when_the_process_gets_sigterm` (`cfg(unix)`: a child
copy of the test binary registers a temp file and raises SIGTERM; the file is gone and the child's
status is signal 15); `guard_drop_unregisters_the_file_when_dropped`;
`process_alive_is_true_when_asked_for_itself` and `process_alive_is_false_when_the_pid_has_ended`
(a spawned and reaped child); `remove_on_signal_is_an_error_when_sixteen_are_held`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(sys): remove secret files when droidless is killed`.

### Task 4: Extracting a ZIP safely; `fs::copy`

**Files:** Create `crates/droidless-artifact/src/extract.rs`, `extract_test.rs`; modify
`crates/droidless-artifact/src/{lib,zip}.rs`; `crates/droidless-core/src/fs.rs`, `fs_test.rs`;
`crates/droidless-testkit/src/bundle.rs` (an entry with external attributes and a made-by).

**Produces:**

```rust
pub struct ExtractLimits { pub max_total: u64, pub max_entries: usize }
pub struct Extracted { pub files: usize, pub bytes: u64 }
/// D31. Strips `strip` leading path segments (1 for the tools' `cmdline-tools/`).
pub fn extract_zip(archive: &Path, dest: &Path, strip: usize, limits: ExtractLimits) -> Result<Extracted>;
// fs.rs
pub fn create_with_mode(path: &Path, mode: u32) -> Result<File>;   // create_new, refuses symlinks; mode ignored on Windows
pub fn copy(from: &Path, to: &Path) -> Result<u64>;                // streams; refuses an existing `to` and symlinks
```

**Rules:** Entries stream through `flate2` in 64 KiB buffers (bounded memory, whatever the size);
the declared sizes are summed from the central directory before anything is written; directories
are made with `fs::create_dirs`. Errors are `Stage::Sdk` with the archive path. The reader for
checks (`read_bundle`) is unchanged.

**Tests:** `extract_zip_writes_every_file_under_dest_when_the_archive_is_clean`;
`extract_zip_strips_the_first_segment_when_strip_is_1`;
`extract_zip_refuses_the_archive_when_a_name_has_dot_dot` (and one test each for a leading `/`, `\`,
`C:`, an empty name, NUL, a symlink entry), each asserting nothing exists at `dest` or `dest.partial`;
`extract_zip_is_an_error_when_declared_sizes_exceed_the_limit`;
`extract_zip_is_an_error_when_a_crc_differs`; `extract_zip_keeps_the_execute_bit_when_made_by_unix`
(`cfg(unix)`); `copy_refuses_an_existing_target_when_copying`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(artifact): extract a zip without leaving its directory`.

### Task 5: Reading an APK

**Files:** Create `crates/droidless-artifact/src/{axml,apk,signing_block,certificate}.rs` with
tests; `crates/droidless-testkit/src/apk.rs` (`ApkFixture`); modify `lib.rs`, `signer.rs` (its DER
walk moves into `certificate.rs`).

**Produces:**

```rust
#[derive(Debug, Clone, Serialize)] #[serde(rename_all = "camelCase")]
pub struct ApkInfo { pub path: PathBuf, pub sha256: String, pub manifest: Manifest, pub abis: Vec<String>,
                     pub page_size: PageSize, pub signer: Option<Signer>, pub schemes: Vec<u8> }   // [1, 2, 3] as found
pub fn read_apk(path: &Path) -> Result<ApkInfo>;
pub enum Artifact { Bundle(BundleInfo), Apk(ApkInfo) }
pub fn read_artifact(path: &Path) -> Result<Artifact>;        // a ZIP with BundleConfig.pb → bundle; AndroidManifest.xml at root → APK
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Certificate { pub sha256: String, pub key_algorithm: KeyAlgorithm, pub not_after: String }   // not_after RFC 3339
pub enum KeyAlgorithm { Rsa, Ec, Other(String) }             // the OID when other
impl Certificate { pub fn parse(der: &[u8]) -> Result<Self>; pub fn from_pem(text: &str) -> Result<Self>; }
```

**Rules:** D30. Binary XML: every chunk header's size within its parent; string pool offsets and
lengths within the pool; at most 65 536 strings and 1 MiB of manifest. `Signer` keeps its fields;
`BundleInfo` is unchanged. `UTCTime`/`GeneralizedTime` both read for `notAfter`.

**Tests:** `read_apk_reads_package_versions_and_sdks_when_the_manifest_is_utf16`; the same `…_utf8`;
`read_apk_reads_a_reference_as_unresolved_when_version_code_is_a_resource`;
`read_apk_finds_the_v2_signer_when_the_signing_block_has_one`;
`read_apk_finds_the_v1_signer_when_only_meta_inf_signs`;
`read_apk_is_unsigned_when_there_is_neither`;
`read_apk_is_an_error_when_a_string_offset_points_past_the_pool`;
`read_apk_is_an_error_when_a_chunk_claims_more_than_its_parent`;
`read_artifact_tells_a_bundle_from_an_apk_when_reading_each`;
`certificate_parse_reads_rsa_and_not_after_when_given_a_fixture`;
`certificate_from_pem_is_an_error_when_the_base64_is_broken`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(artifact): read apks: binary manifest, abis, signers`.

### Task 6: `droidless-sdk`: finding the SDK and the JDK

**Files:** Create `crates/droidless-sdk/` (`Cargo.toml`, `src/{lib,sdk,jdk}.rs`, tests);
`crates/droidless-testkit/src/trees.rs` (`fake_sdk(dir, packages)`, `fake_jdk(dir, version)`);
workspace `Cargo.toml` members.

**Produces:**

```rust
pub enum SdkSource { Flag, DroidlessEnv, UserConfig, AndroidHome, AndroidSdkRoot, LocalProperties, DroidlessData, AndroidStudio }
pub struct Sdk { pub path: PathBuf, pub source: SdkSource }
pub struct Places<'a> { pub env: &'a Env, pub dirs: &'a Dirs, pub config: &'a UserConfig, pub platform: Platform, pub project: Option<&'a Path> }
pub fn find_sdk(places: &Places<'_>, flag: Option<&Path>) -> Result<Option<Sdk>>;   // D7
pub fn require_sdk(places: &Places<'_>, flag: Option<&Path>) -> Result<Sdk>;
pub fn local_properties_sdk(project: &Path) -> Result<Option<PathBuf>>;            // sdk.dir, with Java-properties escapes (\: \\)
pub fn check_local_properties(project: &Path, sdk: &Sdk) -> Result<()>;           // D8
pub enum JdkSource { Flag, DroidlessEnv, UserConfig, JavaHome, Path }
pub struct Jdk { pub home: PathBuf, pub major: u32, pub version: String, pub source: JdkSource }
impl Jdk { pub fn tool(&self, name: &str) -> PathBuf; }                            // bin/<name>[.exe]
pub fn require_jdk(places: &Places<'_>, flag: Option<&Path>, minimum: u32, runner: &dyn ProcessRunner) -> Result<Jdk>;   // D10
pub fn refuse_windows_builds(platform: Platform) -> Result<()>;                    // D11
```

**Rules:** D7, D8, D10, D11. Reading the environment only through `Env`; files only through `fs`.
`java_home` is run as `Command::new("/usr/libexec/java_home").arg("-v").arg("<min>+")`, captured,
`EnvPolicy::Tool`, timeout 10 s.

**Tests:** `find_sdk_takes_the_flag_first_when_every_place_has_one`;
`find_sdk_takes_android_home_when_nothing_before_it_is_set`;
`find_sdk_is_an_error_naming_the_source_when_android_home_is_not_an_sdk`;
`find_sdk_skips_android_studios_place_when_it_is_absent`;
`find_sdk_reads_local_properties_when_only_it_names_one`;
`check_local_properties_is_exit_11_when_it_names_another_sdk`;
`check_local_properties_passes_when_it_names_the_same_sdk_through_a_symlink`;
`require_jdk_takes_java_home_when_no_flag_is_given`;
`require_jdk_is_exit_11_when_the_jdk_is_older_than_the_minimum`;
`require_jdk_is_exit_11_when_the_home_has_no_jarsigner`;
`require_jdk_asks_java_home_when_path_java_is_apples_stub` (scripted runner, macOS platform);
`refuse_windows_builds_is_exit_11_when_on_windows`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(sdk): find the android sdk and the jdk`.

### Task 7: What a project needs

**Files:** Create `crates/droidless-sdk/src/needs.rs`, `needs_test.rs`.

**Produces:**

```rust
pub struct Needs { pub platform: u32, pub build_tools: String, pub ndk: Option<String>, pub defaults: Vec<String> }  // messages for D5's fallbacks
pub fn project_needs(project: &Path, module: &str, pins: &SdkPins) -> Result<Needs>;   // D9
pub struct Installed { pub platforms: BTreeSet<u32>, pub build_tools: BTreeSet<String>, pub ndk: BTreeSet<String>, pub cmdline_tools: bool }
pub fn installed(sdk: &Path) -> Result<Installed>;          // directories: platforms/android-N, build-tools/V, ndk/V, cmdline-tools/latest/bin/sdkmanager
pub fn missing(needs: &Needs, installed: &Installed) -> Vec<String>;   // sdkmanager ids, in that order
```

**Rules:** D5, D9. A module with neither build file is `[config] <module> has no build.gradle or
build.gradle.kts in <project> — set gradle.module in droidless.yml` (10). A native module with no
`ndkVersion` takes the pinned NDK.

**Tests:** `project_needs_reads_compile_sdk_when_kotlin_dsl_assigns_it`;
`project_needs_reads_the_agp9_release_form_when_compile_sdk_is_a_block`;
`project_needs_reads_groovy_compile_sdk_version_when_spaced`;
`project_needs_ignores_a_value_in_a_comment_when_scanning`;
`project_needs_falls_back_to_the_pin_with_a_message_when_compile_sdk_is_a_variable`;
`project_needs_asks_for_the_ndk_when_src_main_cpp_exists`;
`missing_lists_only_absent_packages_when_some_are_installed`;
`installed_reads_versions_from_directories_when_listing`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(sdk): read what a gradle project needs from the sdk`.

### Task 8: Downloading the tools and running `sdkmanager`

**Files:** Create `crates/droidless-sdk/src/install.rs`, `install_test.rs`; modify
`crates/droidless-http/src/hosts.rs`, `hosts_test.rs`; `crates/droidless-sdk/Cargo.toml` (`http`,
`artifact`).

**Produces:**

```rust
pub const CMDLINE_TOOLS_BASE: &str = "https://dl.google.com/android/repository/";
pub struct ToolsDownload { pub file: String, pub url: String, pub sha256: String }
pub fn tools_download(platform: Platform, pins: &SdkPins) -> Result<ToolsDownload>;  // Linux any arch → linux zip; macOS by arch; Windows → D11
pub fn fetch(transport: &dyn Transport, download: &ToolsDownload, cache: &Path) -> Result<PathBuf>;   // D36, D4
pub fn install_tools(zip: &Path, sdk: &Path) -> Result<()>;                       // extract_zip strip 1 into cmdline-tools/latest
pub enum Licences { AtTerminal, AcceptedByFlag }
pub fn sdkmanager(sdk: &Path, jdk: &Jdk, packages: &[String], licences: Licences) -> Command;
pub fn run_sdkmanager(runner: &dyn ProcessRunner, command: &Command) -> Result<()>;
```

**Rules:** `sdkmanager` is `<sdk>/cmdline-tools/latest/bin/sdkmanager` with
`--sdk_root=<sdk> --install <packages…>`, `JAVA_HOME` set, `EnvPolicy::Tool`.
`AtTerminal` → `Streams::Inherited`, no stdin; `AcceptedByFlag` → `Streams::Stderr` with
`stdin_bytes(b"y\n".repeat(64))`. A non-zero exit: `[sdk] sdkmanager failed with exit <n> — read its
output above; if you declined a licence, nothing was installed` (11). `cmdline-tools/latest`
already present → `install_tools` is not called. `hosts.rs`: `dl.google.com` in `OTHER_HOSTS`;
`check_request` refuses a bearer to it as to `IMAGE_SUFFIX`.

**Tests:** `fetch_streams_to_the_cache_and_renames_when_the_hash_matches`;
`fetch_deletes_the_file_and_is_exit_11_when_the_hash_differs`;
`fetch_reuses_a_cached_file_when_its_hash_matches` (no request sent, one positive: path returned);
`tools_download_picks_the_arm64_mac_zip_when_on_apple_silicon`;
`sdkmanager_inherits_the_terminal_when_licences_are_at_the_terminal`;
`sdkmanager_answers_y_on_stdin_and_streams_to_stderr_when_accepted_by_flag`;
`sdkmanager_passes_sdk_root_and_packages_when_built`;
`check_request_refuses_a_bearer_token_when_the_host_is_dl_google_com`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(sdk): download the command-line tools and run sdkmanager`.

### Task 9: `setup`

**Files:** Create `crates/droidless-cli/src/commands/setup.rs`, `setup_test.rs`; modify `cli.rs`,
`registry.rs` (`setup` `MayAsk`), `registry_test.rs`, `commands/mod.rs`, `Cargo.toml` (`sdk`).

**Produces:** `SetupArgs { #[command(flatten)] tools: ToolFlags, #[arg(long)] download: bool,
#[arg(long)] accept_licenses: bool, #[command(flatten)] dry: DryRun }` (`--docker` is M7b's).

**Rules:**
- `setup` alone: D40's report. `setup --sdk <p>` / `--jdk <p>` without `--download`: checks the
  place (D7/D10's tests), records it (D39), says so; `--dry-run` records nothing.
- `setup --download [--sdk <p>]`: D11; the target is `--sdk`, else the SDK D7 finds, else
  `<data>/sdk` (created 0700); D8 against the project when in one. When
  `cmdline-tools/latest` is absent: `accept_licence` with D3's question (size from
  `CMDLINE_TOOLS_MB=182`), then `fetch`, `install_tools`. Then the missing packages (Task 7)
  through `sdkmanager` with `Licences::AtTerminal`, or `AcceptedByFlag` under `--accept-licenses`;
  none missing → `Nothing to install: <sdk> has what <project> needs.` and no `sdkmanager` run.
  `--json` without `--accept-licenses` is exit 23 before any download (D3). `--dry-run` lists what
  would be downloaded and installed, asks nothing, sends nothing.
- JSON: `{sdk: {path, source} | null, jdk: {path, major, source} | null, needs, missing: [id],
  installed: [id], downloaded: bool, recorded: bool, ready, dryRun}`.

**Tests:** `setup_reports_without_changing_anything_when_run_alone` (no request, no process run,
config unchanged; `ready` false with an empty SDK);
`setup_records_the_sdk_path_when_given_sdk_without_download`;
`setup_download_is_exit_23_and_downloads_nothing_when_yes_without_terminal` (transport calls empty,
runner ran nothing, the error text);
`setup_download_is_exit_23_when_json_without_accept_licenses`;
`setup_download_asks_then_fetches_and_installs_when_the_user_types_y` (`run_typing("y\n")`; one
download; `sdkmanager` ran with `Inherited`);
`setup_download_runs_nothing_when_the_user_answers_no` (exit 23, no request);
`setup_download_skips_the_tools_when_cmdline_tools_is_present`;
`setup_download_uses_stdin_answers_when_accept_licenses_is_given` (no question asked);
`setup_download_is_exit_11_when_on_windows`;
`setup_download_lists_and_sends_nothing_when_dry_run`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): set up the android sdk with the user's consent`.

### Task 10: `droidless-sign`

**Files:** Create `crates/droidless-sign/` (`Cargo.toml`, `src/{lib,key,keystore,keytool,jarsigner}.rs`
with tests); workspace `Cargo.toml` members.

**Produces:**

```rust
pub struct UploadKey { pub keystore: Secret, pub password: Secret, pub key_password: Option<Secret>, pub alias: String, pub origin: String }  // origin: "the store entry X", "DROIDLESS_UPLOAD_KEYSTORE", …
pub fn resolve_upload_key(resolver: &Resolver<'_>, entry: &str, developer: Option<&str>, alias: Option<&str>) -> Result<UploadKey>;   // D20
pub fn keystore_dir(dirs: &Dirs) -> Result<PathBuf>;                       // D18
pub fn sweep_stale(dir: &Path) -> Result<usize>;                           // pid not alive → removed
pub struct TempKeystore { /* path, cleanup::FileGuard */ } impl TempKeystore { pub fn path(&self) -> &Path; }   // Drop removes
pub fn write_keystore(dir: &Path, bytes: &Secret, random: &dyn Random) -> Result<TempKeystore>;
pub struct Made { pub keystore: Secret, pub password: Secret, pub certificate: Certificate, pub alias: String }
pub fn create_key(runner: &dyn ProcessRunner, jdk: &Jdk, dir: &Path, alias: &str, dname: &str, random: &dyn Random) -> Result<Made>;          // D19
pub fn import_key(runner: &dyn ProcessRunner, jdk: &Jdk, dir: &Path, source: &Path, store_password: &Secret,
                  key_password: Option<&Secret>, alias: Option<&str>, random: &dyn Random) -> Result<Made>;                                   // D22
pub fn certificate(runner: &dyn ProcessRunner, jdk: &Jdk, keystore: &TempKeystore, key: &UploadKey) -> Result<(Certificate, String)>;      // (parsed, PEM)
pub struct Signed { pub sha256: String, pub signer_sha256: String }
pub fn sign_bundle(runner: &dyn ProcessRunner, jdk: &Jdk, key: &UploadKey, keystore: &TempKeystore,
                   certificate: &Certificate, input: &Path, output: &Path) -> Result<Signed>;                                                 // D21
```

**Rules:** D17–D22. Every `keytool`/`jarsigner` `Command`: `EnvPolicy::Tool`, `Streams::Captured`
(the output is read for the PEM, or shown on failure after the password and alias pass through
`Ui`'s quoting), timeout 120 s, passwords by `secret_env` only. On failure the error quotes the
tool's last 20 stderr lines, never stdin. `sign_bundle` refuses a signed input before running
anything (`[sign] <file> is signed already — …`). After `jarsigner`, `jarsigner -verify` must exit
0 and `read_bundle(output).signer.certificate_sha256` must equal `certificate.sha256`, else
`[sign] the signed bundle's certificate <a> is not the upload key's <b> — check signing.alias`
and the output is deleted.

**Tests (scripted runner):** `create_key_passes_the_password_by_env_and_never_in_argv_when_run`
(argv contains no password substring; `secret_env` names `DROIDLESS_KEYTOOL_STOREPASS`);
`create_key_removes_the_keystore_file_when_keytool_fails`;
`import_key_passes_src_and_dest_passwords_by_env_when_run`;
`import_key_requires_an_alias_when_the_file_holds_two`;
`resolve_upload_key_decodes_base64_when_the_keystore_is_in_the_environment`;
`resolve_upload_key_is_exit_14_naming_the_entry_when_nothing_holds_it`;
`resolve_upload_key_takes_the_alias_from_metadata_when_droidless_yml_has_none`;
`sign_bundle_refuses_a_signed_input_without_running_jarsigner`;
`sign_bundle_picks_sha256_with_ecdsa_when_the_key_is_ec`;
`sign_bundle_is_exit_14_and_deletes_the_output_when_the_fingerprint_differs`
(`then_doing` writes a bundle signed by another fake certificate);
`write_keystore_makes_a_0600_file_that_drop_removes` (`cfg(unix)`);
`sweep_stale_removes_files_of_dead_pids_and_keeps_live_ones`.
**Real JDK (`#[ignore]`, `DROIDLESS_TEST_REAL_JDK=1`):**
`create_then_sign_gives_a_bundle_whose_signer_is_the_new_key_when_real_tools_run` (a `BundleFixture`
bundle; `read_bundle` signer equals the made certificate); `import_converts_a_jks_with_its_own_key_password_when_real_tools_run`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(sign): sign bundles with jarsigner, passwords by env`.

### Task 11: `signing upload-key create | import | show | export`

**Files:** Create `crates/droidless-cli/src/commands/signing.rs`, `signing_test.rs`; modify
`cli.rs`, `registry.rs` (`signing upload-key create` `Never`, `import` `MayAsk`, `show` `Never`,
`export` `Never`), `registry_test.rs`, `commands/mod.rs`, `Cargo.toml` (`sign`).

**Produces:** `UploadKeyArgs::{Create{entry, alias, dname, tools, dry}, Import{file, entry, alias,
tools, dry}, Show{entry}, Export{entry, out: Option<PathBuf>, tools}}`; `--entry <NAME>` defaults to
`droidless.yml`'s `signing.uploadKey`, else `DROIDLESS_UPLOAD_KEYSTORE`.

**Rules:** `sweep_stale` first. `create`/`import` refuse an existing entry (`[sign] the store already
holds <entry> — remove it with droidless secrets rm <entry>, or pass --entry <other>`) before
running `keytool`; store both entries (D20) with `store_or_rescue`; result: `Made upload key <alias>
in <entry> (certificate SHA-256 <fp>). Register it in Play Console: …` and the PEM is not printed.
`show` prints the entry's metadata (never reads the secret value). `export` writes the certificate
PEM to stdout or `--out` (`fs::write_new_with`, refusing an existing file); it reads the keystore
through a temp file and `keytool -exportcert -rfc`. JSON: `{entry, alias, certificateSha256,
keyAlgorithm, notAfter, dryRun}` (`create`, `import`), plus `certificate` (PEM) for `export`.

**Tests:** `create_stores_the_keystore_and_its_password_when_keytool_succeeds` (memory store has
both entries, kind and fields); `create_refuses_an_existing_entry_without_running_keytool`;
`create_prints_no_password_when_run_with_json`;
`import_reads_the_password_without_echo_when_at_a_terminal` (asker scripted, two answers);
`import_takes_the_password_from_the_environment_when_set`;
`show_prints_metadata_without_opening_the_value_when_asked`;
`export_writes_the_pem_when_out_is_given`; `export_refuses_an_existing_out_file`;
`create_runs_nothing_when_dry_run`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): create, import, show and export the upload key`.

### Task 12: `signing enroll | rotate`

**Files:** Modify `crates/droidless-cli/src/commands/signing.rs`, `signing_test.rs`, `cli.rs`,
`registry.rs` (`signing enroll` `MayAsk`, `signing rotate` `MayAsk`), `registry_test.rs`.

**Rules:** D23. `--reason` maps to `COMPROMISED_KEY`, `USE_STRONGER_KEY`,
`USE_SAME_KEY_FOR_MULTIPLE_APPS`, `ROUTINE_KEY_UPGRADE`, `OTHER`; PEM and lineage files read with
`fs::read` (at most 1 MiB) and sent as the pin's base64 `bytes`. Questions: `Enroll <app> in Play
App Signing with <kms key>? This cannot be undone.` / `Rotate <app>'s app signing key to <kms key>?
This cannot be undone.` Human result names the answer's SHA-256 fingerprints.

**Tests:** `enroll_sends_enroll_existing_app_when_no_certificate_is_given`;
`enroll_sends_enroll_new_app_with_the_pem_when_a_certificate_is_given`;
`enroll_is_exit_23_without_sending_when_no_input_and_no_yes`;
`enroll_prints_the_body_and_sends_nothing_when_dry_run`;
`rotate_sends_the_reason_and_lineage_when_confirmed`;
`rotate_is_exit_64_when_the_reason_is_unknown`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): enroll and rotate play app signing keys`.

### Task 13: `droidless-build`: stages, the init script, the Gradle command

**Files:** Create `crates/droidless-build/` (`Cargo.toml`, `src/{lib,stages,init_script,gradle}.rs`
with tests); workspace `Cargo.toml` members.

**Produces:**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, clap::ValueEnum)]
pub enum StageName { Prepare, Build, Check, Sign, Upload }       // as_str(): "prepare"…
pub struct BuildDir { /* <project>/.droidless/build */ }
impl BuildDir {
    pub fn new(project: &Path) -> Self;
    /// Removes `<stage>.partial` and every later stage's directory; makes `<stage>.partial`.
    pub fn begin(&self, stage: StageName) -> Result<Partial>;
    pub fn bundle(&self, stage: StageName) -> Result<Option<PathBuf>>;          // <stage>/app.aab
    pub fn record<T: DeserializeOwned>(&self, stage: StageName) -> Result<Option<T>>;
    pub fn input(&self, stage: StageName) -> Result<PathBuf>;                   // the predecessor's bundle, hash-checked (D15)
    pub fn complete(&self) -> Result<Vec<StageName>>;
}
pub struct Partial { /* dir, stage */ }
impl Partial { pub fn path(&self) -> &Path; pub fn finish<T: Serialize>(self, record: &T) -> Result<PathBuf>; }
#[derive(Serialize, Deserialize)] #[serde(rename_all = "camelCase")]
pub struct StageRecord { pub stage: StageName, pub droidless: String, pub started_at: String, pub finished_at: String,
                         pub input: Option<FileRecord>, pub output: Option<FileRecord> }
pub struct FileRecord { pub file: String, pub sha256: String }
pub fn init_script(module: &str, version_code: u32, version_name: Option<&str>) -> Result<String>;   // D12
pub fn bundle_task(module: &str, variant: &str) -> Result<String>;                                  // ":app:bundleRelease"
pub struct GradleBuild<'a> { pub project: &'a Path, pub module: &'a str, pub variant: &'a str, pub sdk: &'a Sdk,
                             pub jdk: &'a Jdk, pub init_script: &'a Path, pub scrub: Vec<String> }
pub fn gradle_command(build: &GradleBuild<'_>) -> Result<Command>;                                  // D14
pub fn find_output(project: &Path, module: &str, variant: &str) -> Result<PathBuf>;                 // D13
pub fn verify_built(info: &BundleInfo, version_code: u32, version_name: Option<&str>) -> Result<()>; // D13
```

**Rules:** D12–D15. `.droidless/.gitignore` written once. Directories through `fs` only. A module
`:a:b` lives in `a/b`.

**Tests:** `begin_removes_later_stages_when_an_earlier_stage_starts`;
`begin_removes_a_leftover_partial_when_starting`; `finish_renames_partial_and_writes_stage_json`;
`input_is_an_error_when_the_bundle_changed_after_its_stage`;
`begin_writes_a_gitignore_of_star_when_first_run`;
`init_script_sets_code_and_name_and_nulls_signing_when_rendered` (exact text against a fixture
file `init_script_expected.gradle`);
`init_script_escapes_quotes_and_backslashes_in_the_name`;
`init_script_is_exit_10_when_the_name_has_a_control_character`;
`bundle_task_capitalises_the_variant_when_built`; `bundle_task_is_exit_10_when_the_module_has_a_space`;
`gradle_command_sets_both_sdk_variables_and_java_home_when_built`;
`gradle_command_scrubs_the_upload_key_names_when_built`;
`gradle_command_is_exit_12_when_there_is_no_wrapper`;
`find_output_is_exit_12_when_gradle_wrote_two_bundles`;
`verify_built_is_exit_12_when_the_code_differs`; `verify_built_is_exit_12_when_the_bundle_is_signed`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(build): stage directories, the init script and gradle`.

### Task 14: `prepare`, `build`, `check`

**Files:** Create `crates/droidless-cli/src/commands/{prepare,build,check}.rs` with tests; modify
`crates/droidless-store/src/upload.rs` (`Expect`), `cli.rs`, `registry.rs` (all three `Never`),
`registry_test.rs`, `commands/mod.rs`, `crates/droidless-cli/src/home_test.rs` (`Home::with_runner`,
`fake_sdk`/`fake_jdk` in the home), `Cargo.toml` (`build`).

**Produces:**

```rust
pub enum Expect { Unsigned, Signed }
pub fn check_bundle(bundle: &BundleInfo, package: &str, track: &str, now: …, expect: Expect) -> Result<Vec<String>>;   // existing callers pass Signed
BuildArgs { #[command(flatten)] tools: ToolFlags, #[arg(long, value_name = "CODE")] version_code: Option<u32>, #[command(flatten)] dry: DryRun }
CheckArgs { #[arg(long, value_name = "FILE")] bundle: Option<PathBuf> }
// shared by the stage commands, called by run (Task 16):
pub(crate) fn prepare_stage(context, &PrepareArgs) -> Result<StageOutcome>;
pub(crate) fn build_stage(context, &BuildArgs) -> Result<StageOutcome>;
pub(crate) fn check_stage(context, &CheckArgs) -> Result<StageOutcome>;
pub(crate) struct StageOutcome { pub stage: StageName, pub human: String, pub json: serde_json::Value }
```

**Rules:** `prepare`: D27. `build`: D11; `require_no_overlay`; `droidless.yml`'s `type` must be
`gradle`; module (default `app`) and variant (default `release`); `require_sdk`,
`check_local_properties`, `require_jdk`; the version code (D16; Play read before Gradle, its edit
deleted); `begin(Build)`; `init_script` into the partial; `gradle_command`; `find_output`;
`read_bundle`; `verify_built`; `fs::copy` to `build.partial/app.aab`; `build.json` `{versionCode,
versionName, module, variant, task, sdk, jdk}`; `finish`. `--dry-run`: says the task, the code and
the SDK and JDK; runs nothing; reads Play only when the scheme needs it. `check`: input
`BuildDir::input(Check)` or `--bundle`; `check_bundle(…, Expect::Unsigned)`; the package against
`require_app`; warnings as messages; copy to `check.partial/app.aab`; `check.json`. Human results:
`Built <package> <versionName> (<code>) into .droidless/build/build/app.aab.`,
`Checked …: ready to sign.`.

**Tests:** `build_runs_gradle_with_the_init_script_and_keeps_the_bundle_when_gradle_succeeds`
(`then_doing` writes an unsigned `BundleFixture` with code 43 where Gradle would; `build.json` holds
43); `build_reads_next_from_play_and_deletes_the_edit_when_build_is_next`;
`build_takes_the_flag_code_without_reading_play_when_version_code_is_given` (no request; Gradle ran);
`build_is_exit_12_when_gradle_fails` (no `build/` directory left, no `.partial`);
`build_is_exit_12_when_the_code_gradle_wrote_differs`;
`build_is_exit_11_when_local_properties_names_another_sdk` (Gradle not run);
`build_never_passes_the_api_credential_or_upload_key_to_gradle` (the Gradle command's env and
`secret_env` hold none of the names or values set in `Home::with_env`);
`build_removes_the_old_sign_stage_when_it_starts`;
`build_runs_nothing_when_dry_run`; `prepare_is_exit_10_when_the_type_is_react_native`;
`check_is_exit_13_when_the_built_bundle_is_signed`;
`check_copies_the_bundle_and_records_warnings_when_the_target_is_below_the_floor`;
`check_takes_the_given_bundle_when_bundle_is_passed`;
`check_is_exit_13_naming_droidless_build_when_there_is_no_built_bundle`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): prepare, build and check stages`.

### Task 15: `sign`; `upload` from the pipeline

**Files:** Create `crates/droidless-cli/src/commands/sign.rs`, `sign_test.rs`; modify
`commands/upload.rs`, `upload_test.rs`, `cli.rs` (`UploadArgs.file: Option<PathBuf>`),
`registry.rs` (`sign` `Never`).

**Rules:** `sign`: `sweep_stale`; input `BuildDir::input(Sign)` (the checked bundle; none is
`[sign] no checked bundle in .droidless/build/check — run droidless check` (14));
`resolve_upload_key` (D20); `require_jdk`; `write_keystore`; `certificate`; `sign_bundle` into
`sign.partial/app.aab`; the guard drops; `sign.json` `{alias, certificateSha256, keyOrigin}`.
`--dry-run` resolves the key's presence (not its value) and the JDK and runs nothing. `upload`
without a file: D25 (input `BuildDir::input(Upload)`; none is `[upload] no signed bundle in
.droidless/build/sign — run droidless sign, or pass the .aab file` (15)); then M5's flow with
`Expect::Signed`; `upload.json` after the commit.

**Tests:** `sign_signs_the_checked_bundle_and_removes_the_keystore_when_jarsigner_succeeds` (the
keystore directory empty afterwards; `sign.json` fingerprint);
`sign_removes_the_keystore_when_jarsigner_fails` (exit 14);
`sign_puts_no_password_in_any_argument_when_run` (every `ran()` command's args checked against the
password and every 8-byte window of the keystore);
`sign_is_exit_14_naming_droidless_check_when_nothing_is_checked`;
`sign_runs_nothing_when_dry_run`;
`upload_sends_the_signed_bundle_and_writes_upload_json_when_no_file_is_given`;
`upload_writes_no_upload_json_when_a_file_is_given`;
`upload_is_exit_15_naming_droidless_sign_when_there_is_no_signed_bundle`;
`upload_writes_nothing_when_dry_run`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): sign the checked bundle and upload it`.

### Task 16: `run`

**Files:** Create `crates/droidless-cli/src/commands/run.rs`, `run_test.rs`; modify `cli.rs`,
`registry.rs` (`run` `Never`), `registry_test.rs`, `commands/mod.rs`.

**Produces:** `RunArgs { #[arg(value_name = "DIR")] dir: Option<PathBuf>, #[arg(long)] from:
Option<StageName>, #[arg(long)] to: Option<StageName>, #[arg(long, value_name = "FILE")] bundle:
Option<PathBuf>, #[arg(long, value_name = "CODE")] version_code: Option<u32>, #[command(flatten)]
tools: ToolFlags, #[arg(long)] track: Option<String>, #[command(flatten)] release: ReleaseFlags,
#[command(flatten)] commit: CommitArgs, #[command(flatten)] dry: DryRun }`.

**Rules:** D26. Each stage calls the stage function of Tasks 14–15 and M5's upload; each stage's
human line is a message; the result is one JSON `{stages: [{stage, …}], upload: {…} | null, dryRun}`.
A failing stage's error gains the fix suffix `; then run droidless run --from <stage>` only when its
own fix does not already name `run` (one ` — ` kept).

**Tests:** `run_goes_from_prepare_to_upload_when_given_no_range` (Gradle and `jarsigner` ran, Play
calls end in `:commit`); `run_stops_after_check_when_to_is_check` (no `jarsigner`, no request
after the build's codes read); `run_starts_at_sign_when_from_is_sign` (no Gradle);
`run_is_exit_2_when_from_comes_after_to`; `run_is_exit_64_when_dir_and_project_are_both_given`;
`run_is_exit_2_when_bundle_is_given_without_from_check`;
`run_stops_with_the_stages_exit_and_names_from_when_sign_fails`;
`run_lists_the_stages_and_runs_nothing_when_dry_run`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): run the pipeline from source to play`.

### Task 17: `inspect`, `clean`

**Files:** Create `crates/droidless-cli/src/commands/{inspect,clean}.rs` with tests; modify
`cli.rs`, `registry.rs` (`inspect` `Never`, `clean` `MayAsk`), `registry_test.rs`,
`commands/mod.rs`.

**Rules:** D28, D29. `inspect` with a file never needs a project or a credential. `clean` removes
with `fs::remove_tree`; `--all` asks `Remove droidless's cache (<size>) at <cache>?` (exit 23 under
`--no-input` without `--yes`), and runs `sweep_stale`.

**Tests:** `inspect_prints_bundle_info_when_given_an_aab`; `inspect_prints_apk_info_when_given_an_apk`;
`inspect_reports_sdk_jdk_and_stages_when_given_no_file` (the key's entry reported `found` without
its value read: the memory store's read counter is 0);
`clean_removes_the_build_directory_without_asking_when_run`;
`clean_all_is_exit_23_and_removes_nothing_when_no_input`;
`clean_all_lists_and_removes_nothing_when_dry_run`; `clean_never_touches_the_sdk_when_all`.

- [ ] Tests (red first), implementation.
- [ ] Commit: `feat(cli): inspect bundles and projects, clean the build`.

### Task 18: The sample and CI

**Files:** Create `samples/hello-gradle/` (D34: `settings.gradle.kts`, `build.gradle.kts`,
`app/build.gradle.kts`, `app/src/main/AndroidManifest.xml`, `app/src/main/java/…/MainActivity.java`,
`gradlew`, `gradlew.bat`, `gradle/wrapper/gradle-wrapper.{jar,properties}`, `droidless.yml`,
`README.md` of three lines); modify `.github/workflows/ci.yml`, `typos.toml` (exclude the wrapper
jar), `deny.toml`/`lanekeep` only if they read `samples/`.

**Rules:**
- The implementer fetches AGP's latest 9.5.x and its Gradle version from
  https://developer.android.com/build/releases/gradle-plugin, generates the wrapper with that Gradle
  (`gradle wrapper --gradle-version <v> --gradle-distribution-sha256-sum <sum>`, the sum from
  https://gradle.org/release-checksums/), and records both sources in the job comment. No
  `local.properties` is committed.
- Job `real-jdk` (matrix ubuntu-24.04, macos-15, windows-2025): `actions/setup-java` Temurin 17
  pinned by SHA; `cargo nextest run -p droidless-sign --run-ignored only` with
  `DROIDLESS_TEST_REAL_JDK=1`.
- Job `sample` (ubuntu-24.04): `actions/setup-java` Temurin 17; `gradle/actions/wrapper-validation`
  pinned by SHA; builds droidless; `droidless setup` (report; must say `ready`); then
  `droidless build --project samples/hello-gradle --version-code 1`, `droidless check --project …`
  with `--app io.github.fmsouza.droidless.sample`; a throwaway key made by `keytool -genkeypair`
  into `$RUNNER_TEMP` with a generated password, passed as `DROIDLESS_UPLOAD_KEYSTORE_FILE` and
  `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD` (`DROIDLESS_NO_SECRET_STORE=1`); `droidless sign …`;
  `jarsigner -verify` on the result; `droidless inspect` on it. Nothing uploads. D33's comment.
- Both jobs join the `ci` aggregator's `needs`.

**Tests:** the jobs themselves; `lanekeep check` (`actions-pinned`); `just check` green locally
except the jobs that need GitHub's runner.

- [ ] Sample, jobs.
- [ ] Commit: `ci: build and sign the sample gradle app`.

### Task 19: Docs, the program page and the acceptance criteria

**Files:** Create `docs/build.md`, `docs/signing.md`, `docs/setup.md`. Modify `docs/release.md`
(`upload` without a file, `upload.json`), `docs/config.md` (`sdk.path`, `jdk.path`; `droidless.yml`'s
`type`, `version`, `gradle`, `jdk`, `signing` now read), `docs/security.md` (the keystore file and
its removal, passwords by environment, licences accepted only by the user, what droidless runs),
`docs/architecture.md` (three crates and their dependency lines), `docs/README.md`, `AGENTS.md`
rows, the spec's line on `upload-key create` (D19's departure), `docs/superpowers/program.md`
(the plan links are already there, committed with this plan). This task does not create
`docs/acceptance-m7a.md`; the owner's run does.

- [ ] **`docs/setup.md`:** SDK and JDK resolution (D7, D10) with the table of places; `setup`'s
  report; `--download` with both licence gates told plainly (D3): you are asked, Google's own prompt
  follows, `--yes` never accepts, `--accept-licenses` means you accept; Windows (D11); `local.properties`
  (D8); the pins (D35).
- [ ] **`docs/build.md`:** the stages and their directories (D15), `prepare` (D27), `build` (D12–D14,
  D16; what the init script does; `.droidless/` and its `.gitignore`), `check` (D24), `run` (D26,
  CI's two steps), `inspect`, `clean`; each command's JSON and exit codes.
- [ ] **`docs/signing.md`:** the upload key (D19, D20, D22), the environment forms for CI, how
  passwords reach `keytool`/`jarsigner` (D17, D18), `sign` (D21), `enroll`/`rotate` (D23).
- [ ] **`AGENTS.md`** rows: "Finding the SDK or JDK, installing SDK packages →
  `crates/droidless-sdk/src/`"; "The upload key, `keytool`, `jarsigner` → `crates/droidless-sign/src/`";
  "A pipeline stage, the init script, the Gradle command → `crates/droidless-build/src/`";
  "Removing a file when killed → `crates/droidless-sys/src/cleanup.rs`".
- [ ] **`docs/superpowers/program.md`:** the M7 row's state; "Notes for M10":
  `versions.env` now also holds SDK and JDK pins (same fix), the sample's Gradle wrapper jar is a
  third-party binary for the notices list; under "Waiting on the owner" the milestone 7a acceptance
  run, recorded in `docs/acceptance-m7a.md` (scope line, `# | Criterion | Result`, the steps, what
  was not checked), in its own pull request. On the owner's Mac and the test app only:
  - E1. CI green, including `real-jdk` on three systems and `sample`.
  - E2. `droidless setup` in `samples/hello-gradle`: record the SDK and JDK it finds and their
    sources against Android Studio's settings.
  - E3. `droidless setup --download --sdk <a scratch directory>`: the owner reads and accepts both
    licence gates himself. Record the download link and size, whether the hash matched (D4), what
    `sdkmanager`'s prompts looked like, and which packages it installed.
  - E4. `signing upload-key import <the owner's upload keystore>`, typing the passwords; `signing
    upload-key show`: the SHA-256 against the upload key certificate on the Console's app signing
    page.
  - E5. `droidless run samples/hello-gradle`: a new build on the test app's internal track with the
    code `next-build` gave. Record whether the sample's release signing config was switched off
    (D12), the Gradle and AGP versions, whether AGP tried to download anything (D6) — run once with
    a platform missing from the scratch SDK.
  - E6. Play accepted the bundle signed with SHA256withRSA (D21): record `builds list` afterwards.
  - E7. The two steps: `run --to check`, then `run --from sign`: one more build (code + 1).
  - E8. Ctrl-C during `sign` (a slow `jarsigner` is not needed: Ctrl-C right after the "Signing"
    line): no `droidless-sign-*.p12` left in the runtime directory; then `kill -9` during `sign` and
    run `sign` again: the sweep removes the stale file.
  - E9. `inspect` on a bundle from `builds download`, on an APK from the same, and on the bundles of
    E5: compare with `bundletool dump manifest` / `aapt2 dump badging` run by the owner; record any
    signer droidless could not parse (D37).
  - E10. `signing upload-key create --entry DROIDLESS_SCRATCH_KEYSTORE`, `export`, then
    `keytool -printcert -file` on the export: RSA 4096, validity, alias (D19); then
    `secrets rm DROIDLESS_SCRATCH_KEYSTORE` and its `_PASSWORD`.
  - E11. JDK 17 builds AGP 9.5's sample (D10): record the JDK used.
  - Not checked: `signing enroll` and `rotate` (irreversible, need a Cloud KMS key); Windows
    `sign` against the real account (CI's `real-jdk` covers the tools); an NDK project (M8's samples).
- [ ] `just check` passes. Commit: `docs: explain setup, build, check, sign and run`.

---

## Self-review notes

- Spec coverage: `setup` with `--sdk` and `--download` and the licence (Tasks 2, 8, 9), the SDK and
  JDK orders (Task 6), what a project needs (Task 7), `prepare`/`build`/`check`/`sign`/`upload`/
  `run` with stage directories and `.partial` renames (Tasks 13–16), the init script (Task 13),
  `build: next | dated` (Task 14), the keystore 0600 file removed when killed (Tasks 3, 10), no
  password in argv (Tasks 1, 10), `signing upload-key create | import | show | export`, `enroll |
  rotate` (Tasks 11, 12), `inspect`, `clean` (Task 17), the gradle type (Task 14), the sample and CI's
  real `jarsigner`/`keytool` and one sample Gradle build (Task 18). Docker, `--docker` and the SDK
  pack: M7b.
- Departures and narrowings named in Decisions: `upload-key create` through `keytool` (D19), the
  JDK floor from `jdk:` or `JDK_MIN` rather than the AGP version (D10), `prepare` for gradle only
  (D27, M8 adds the rest).
- Carried items: every row of "Carried from M5" has a task or a closing reason.
- Type names used across tasks: `StageName`, `BuildDir`, `Partial`, `Expect`, `UploadKey`,
  `TempKeystore`, `Certificate`, `Sdk`, `Jdk`, `Needs`, `Licences`, `ToolFlags`, `StageOutcome`,
  `Streams::Stderr`, `Command::secret_env` — each defined once, in the task named in the File
  structure.
- Not in M7a: containers, the image, the SDK pack (M7b); `react-native`, `tauri`, `cargo` types and
  overlays (M8); PEPK key export (later); JDK download (never).
