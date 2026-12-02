# React Native and Expo apps (`type: react-native`)

A React Native app is a JavaScript project with an Android Gradle project in `android/`. droidless
installs the JavaScript packages, makes `android/` when the project has none (Expo), and builds
`android/` as it builds any [Gradle project](build.md#build): the same init script, the same
checks, the same signing.

```yaml
# droidless.yml, next to package.json
type: react-native
package: com.example.shop
```

```bash
droidless setup                       # Node, the NDK and CMake are reported with the SDK
droidless run --to check              # prepare, build, check
droidless run --docker --to check     # the same, in containers
```

Or describe the app from outside with an [overlay](overlays.md): `type: react-native` and a `source`.

The samples are [`samples/hello-expo`](../samples/hello-expo/README.md), an Expo app with no
`android/`, and [`samples/hello-react-native`](../samples/hello-react-native/README.md), a bare app
with a committed `android/`. Both are built in place (`--project`).

## What `prepare` does

`prepare` runs these steps in order; `prepare --dry-run` lists them.

1. **The JavaScript install**, from the lockfile ([below](#the-javascript-install)).
2. **`prepare.run`**, if the project has it (see [overlays](overlays.md#env-and-preparerun)).
3. **`expo prebuild`**, only for an Expo project that has no `android/` of its own
   ([below](#expo-and-bare-react-native)).

```text
$ droidless prepare --dry-run
Would run npm ci: npm ci --no-audit --no-fund.
Would run expo prebuild: /work/shop/node_modules/.bin/expo prebuild --platform android --no-install --clean.
Would prepare the react-native project.
```

```json
{
  "type": "react-native",
  "dryRun": false,
  "workCopy": null,
  "steps": [
    { "what": "npm ci", "command": "npm ci --no-audit --no-fund" },
    { "what": "expo prebuild", "command": "/work/shop/node_modules/.bin/expo prebuild --platform android --no-install --clean" }
  ],
  "gradleDir": "/work/shop/android"
}
```

## Expo and bare React Native

A project is **Expo** when `package.json`'s `dependencies` or `devDependencies` names `expo`.

| The project | What `prepare` does |
|---|---|
| Expo, with `android/` tracked by git | No prebuild. The project owns its `android/`; it builds as a Gradle project. |
| Expo, with no tracked `android/` | **Continuous Native Generation**: `expo prebuild --platform android --no-install --clean` makes `android/`. |
| Bare React Native, with `android/` | No prebuild. |
| Bare, without `android/` | `[prepare] <project> is a React Native project without android/ — add the android project, or add expo and let droidless run expo prebuild` (exit 19). |

"Tracked" means what `git ls-files -- android` lists; for an [overlay](overlays.md) it means the
files the sync copied from under `<dir>/android/`. Outside a git checkout, an `android/` that
exists is the project's own.

The prebuild runs with `CI=1`, `EXPO_NO_TELEMETRY=1` and `EXPO_NO_GIT_STATUS=1`. `CI` makes Expo's
command line fail where it would prompt, rather than wait on a terminal nobody is at; the other two
keep it from reporting usage and from warning about uncommitted files. It uses the project's own
Expo (`node_modules/.bin/expo`) and `--no-install`, so it never installs anything: the install
already ran.

**What prebuild needs** is Node, the installed `node_modules` and the npm registry (it fetches the
template `expo-template-bare-minimum` from it). It needs no Expo account, no `EXPO_TOKEN` and no EAS
credential: those belong to EAS Build and Submit, which droidless does not use. That is read from
Expo's documentation, not yet seen; [acceptance G4](acceptance-m8.md) records whether prebuild asked
for anything or reached any host but npm's.

**In place, `--clean` deletes `android/` and makes it again, so an in-place `prepare` of an Expo
project with no tracked `android/` loses every edit made there.** `android/` of a Continuous Native
Generation project is generated, and the usual practice is to ignore it in git; if you edit it, commit
it, and droidless will build it as it is. In a [work copy](overlays.md#the-work-copy) nothing of
yours is there, and `android/` is made on every `prepare`.

droidless refuses to delete what is not a generated project: an `android/` that is a symlink, or
holds its own `.git` (a submodule or a checkout), is `[prepare] <path> is a symlink, which expo
prebuild --clean would replace — remove it, or commit a real android/ project` (or `… a git submodule
or a checkout of its own, which expo prebuild --clean would delete`), exit 19.

## The JavaScript install

The **JavaScript root** is the nearest directory at or above the project that holds `package.json`
and a lockfile. It is never above the git checkout's root, or above an overlay's work copy, so a
monorepo's root is found when the app is in a package of it.

| Lockfile | Install |
|---|---|
| `package-lock.json` | `npm ci --no-audit --no-fund` |
| `pnpm-lock.yaml` | `corepack pnpm install --frozen-lockfile` |
| `yarn.lock`, `packageManager` names yarn 2 or later | `corepack yarn install --immutable` |
| `yarn.lock`, otherwise | `corepack yarn install --frozen-lockfile` |

The pnpm and yarn steps run with `COREPACK_ENABLE_DOWNLOAD_PROMPT=0`, so corepack never waits for an
answer. A lockfile is required, so the install is exactly what the project committed:

```text
[prepare] <dir> has package.json but no lockfile — commit package-lock.json, pnpm-lock.yaml or yarn.lock
[prepare] droidless installs with npm, pnpm or yarn, not bun — commit one of their lockfiles
```

(exit 19). bun is not supported.

**When it runs.** In a work copy and in Docker the install always runs: that `node_modules` is
droidless's own. In place, natively, it runs only when `node_modules` is absent or empty; otherwise
`prepare` says `Using the project's node_modules.` and leaves it alone, so droidless never wipes a
developer's `node_modules`. The cost is that a stale `node_modules` builds as your own would; run
`npm ci` yourself when the lockfile moved.

## The native requirements

Natively, a React Native build needs these on this machine, and [`setup`](setup.md) reports them:

- **Node.js 22 or later** on `PATH`. React Native's Gradle plugin runs Node to bundle the
  JavaScript, so Node is needed by `build` as well as `prepare`:
  `[prepare] node is not on PATH — install Node.js 22 or later`.
- **corepack** when the lockfile is pnpm's or yarn's. Node 25 and later no longer bundle it:
  `[prepare] corepack is not on PATH — install it with npm install -g corepack, or use Node.js 24`.
- **The Android SDK and a JDK**, as for [any build](setup.md), with the NDK and CMake. React
  Native builds its C++ with CMake, and its Gradle plugin names no CMake version, so the Android
  Gradle plugin's default is used. droidless installs `cmake;3.22.1` (`SDK_CMAKE` in
  [`versions.env`](setup.md#the-pins)) beside the platform, the build tools and the NDK
  (`setup --download`). That version is AGP's default as far as droidless knows; Google's page still
  says 3.10.2, so [acceptance G3](acceptance-m8.md) records what Gradle asked for.

`setup` reads these from the project's Gradle files without running Gradle
([what a project needs](setup.md#what-a-project-needs)). It reads **the app module only**: a library
module that pins its own `externalNativeBuild.cmake.version` (Reanimated has done so) is not seen, and
Gradle itself reports the missing package. Install it with `sdkmanager`.

Before `expo prebuild` has made `android/`, droidless does not know the project's own values and
uses the pins: `<dir> does not exist yet; droidless uses the pinned packages — run droidless
prepare, then droidless setup, for the project's own`. A `setup --download` before `prepare` may
therefore install a package the project does not use.

## No secrets, and what a build script reads

droidless gives no secret to a prepare or a build tool: [`env:`](overlays.md#env-and-preparerun)
refuses the names that look like one, and the upload key is never in a build's environment. A project
whose `app.config.js` reads an API key, or whose Gradle plugin uploads something (Sentry's, for
instance, uploads source maps and symbols), gets none from droidless and **does not build with
droidless unless that step can be switched off**. Sentry's own switch is
`SENTRY_DISABLE_AUTO_UPLOAD=true`.

How a variable reaches the tools matters:

- Natively, a tool inherits your shell's environment, minus `DROIDLESS_*`, Google's credential
  variables and the upload key's names. So `SENTRY_DISABLE_AUTO_UPLOAD=true droidless run …` reaches
  Gradle, and so would an `EXPO_TOKEN` or a `SENTRY_AUTH_TOKEN` you had exported. Run the build in a
  shell that holds none.
- `env:` goes to `prepare`'s steps, `tauri android build` and `cargo ndk`, **not** to the Gradle
  wrapper of a React Native build. A variable the Gradle step must see is set in your shell
  (natively), or in the project's own build configuration, which is the only way in Docker, where a
  container gets only the variables droidless names and none of yours.

## Docker

`--docker` runs every step in droidless's **node kit**, the build image with Node.js 24 and corepack
on it (see [docker](docker.md#the-kits)), with the project mounted at `/work`:

```bash
droidless setup --docker --image-only      # builds the base image and the node kit
droidless setup --docker --download        # the SDK pack, with the NDK and CMake
droidless run --docker --to check
```

In place, droidless mounts a Docker volume over `<JS root>/node_modules`, so Linux's packages never
mix with your Mac's; the directory on your machine stays empty (droidless makes it so Docker does not
make it root-owned). npm's cache is the volume `droidless-npm`. In a work copy no `node_modules`
volume is needed. See [docker](docker.md#caches-shared-between-projects) for what the shared caches
mean.

A prepare made in Docker is built in Docker: `build` without `--docker` after it is `[build]
droidless prepare ran in Docker for this project, and this build does not — run droidless run --from
prepare`, and the reverse is `… ran natively for this project, and this build runs in Docker — run
droidless run --docker --from prepare`. Their `node_modules` are not interchangeable.

## What `build` does

`build` is [`build`](build.md#build) of the Gradle project in `android/`, module `app`, variant
`release`; `gradle.dir`, `gradle.module` and `gradle.variant` change them. The init script switches
the project's signing off (the React Native template signs release with a debug keystore, which
[the sample](../samples/hello-react-native/README.md) leaves out so that a green build proves it) and
sets the version code. `build` needs a finished `prepare` of its own mode.
