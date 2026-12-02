# Milestone 8 acceptance: other project types and overlays

Milestone 8: the react-native, tauri and cargo project types and overlays, natively on the owner's Mac
and in Docker.

The owner runs these, on the owner's SDK and the test app only, and records each result here in a
pull request of its own. The commands are in [overlays](overlays.md), [React Native](react-native.md),
[Tauri](tauri.md), [cargo](cargo.md), [build](build.md), [setup](setup.md) and [docker](docker.md).
Nothing here was run by droidless's own CI or by the agent that wrote the milestone: no real tool, no
licence and no network is touched by its tests.

| # | Criterion | Result |
|---|---|---|
| G1 | CI green, the `image` job building and scanning the base and the three kits; the `sample` matrix (`hello-gradle`, `hello-tauri`, `hello-cargo`; the react-native samples wait for the runner's `cmake;3.22.1`, D19) too if the owner has set `DROIDLESS_CI_ANDROID_SDK`. | waiting on the owner |
| G2 | `droidless setup` in each sample (and `--config` for the two overlays) lists the tools (D12) ready; record what it found. | waiting on the owner |
| G3 | `setup --download` on the owner's SDK for `hello-react-native` and `hello-cargo`: the owner accepts the licences; record which NDK and CMake packages were installed and whether Gradle then asked for another CMake than 3.22.1 (D7, unverified). | waiting on the owner |
| G4 | `run --project samples/hello-expo --to check --version-code 1`: record the prebuild's duration, whether Expo asked for anything, any login or token prompt, and the hosts it reached (the Expo prebuild question, D9). | waiting on the owner |
| G5 | `run --project samples/hello-react-native --to check --version-code 1`: green without `debug.keystore` proves signing off (D18). | waiting on the owner |
| G6 | `run --config samples/hello-tauri/hello-tauri.overlay.yml --to check --version-code 1`: record whether D13's check passed (the init.d hook took effect), whether Tauri wrote a `local.properties`, and that `git status samples/hello-tauri` is clean. | waiting on the owner |
| G7 | `run --config samples/hello-cargo/hello-cargo.overlay.yml --to check --version-code 1`: record the 16 KB result (`check`), and, with the owner's own `bundletool`, that the app starts on a device or emulator. | waiting on the owner |
| G8 | The same four with `--docker` after `setup --docker --download` (the owner accepts): record each kit's build time under emulation, whether an in-place `node_modules` volume kept the Mac's `node_modules` untouched (`ls` before and after), and the sign container on the base image. | waiting on the owner |
| G9 | Overlay rules: a second overlay file of the same name pointing elsewhere is refused (19); a file deleted from the source disappears from the work copy on the next `prepare`. | waiting on the owner |
| G10 | **The owner chooses one real app per type** (react-native, tauri, cargo) and runs each to `check`, through an overlay or a `droidless.yml`; record the app, the type, the command and the result. droidless's plan does not choose them. | waiting on the owner |
| G11 | Only if the owner wants: `run --config samples/hello-cargo/hello-cargo.overlay.yml` to the test app's internal track (code from `next-build`). | waiting on the owner |
| G12 | `samples/hello-gradle` built with droidless's init script on the plan's Android Gradle plugin floor, 8.0 (the sample on AGP 8.0 and its Gradle): the script's reflection call and its `GradleException` guard were fixed on AGP 9.5.3 and never run on 8.0. | waiting on the owner |

## Steps

Run from the repository root, with `droidless` built (`cargo build -p droidless-cli`). A scratch SDK
(`--sdk <dir>`) keeps your Android Studio's untouched. Never put a real key in `env:`.

1. **G1.** Read CI's last run on the milestone's pull request: `lint`, `test`, `image` (the log has
   the five images it built and scanned), and `sample (hello-gradle)`, `sample (hello-tauri)`,
   `sample (hello-cargo)` if `DROIDLESS_CI_ANDROID_SDK` is `accepted`. Say which ran.
2. **G2.** `droidless setup --project samples/hello-gradle`, `… samples/hello-expo`, `… samples/hello-react-native`,
   `droidless setup --config samples/hello-tauri/hello-tauri.overlay.yml` and the same for
   `hello-cargo`. Record `Tools:` and `ready` of each, with `--json`.
3. **G3.** `droidless setup --download --project samples/hello-react-native --sdk <scratch>`, then the same for
   `--config samples/hello-cargo/hello-cargo.overlay.yml`. Accept both gates yourself. Record the
   packages installed, and, after G5 below, whether Gradle's output asks for a CMake other than
   `3.22.1`.
4. **G4.** `droidless run --project samples/hello-expo --to check --version-code 1`. Time the
   prebuild step; watch for a prompt and a login; record the hosts it reached (for example from the
   machine's network log). `git status samples/hello-expo` is unchanged, `android/` ignored.
5. **G5.** The same for `samples/hello-react-native`. It has no `android/app/debug.keystore`.
6. **G6.** `droidless run --config samples/hello-tauri/hello-tauri.overlay.yml --to check --version-code 1`.
   Record whether `build` ended on the version-code or signing check of
   [`verify_built`](build.md#what-is-checked-before-it-is-kept), whether
   `~/.cache/droidless/work/hello-tauri.overlay/src-tauri/gen/android/local.properties` exists, whether
   Gradle's log warns that it could not strip libraries, and that `git status samples/hello-tauri`
   is empty.
7. **G7.** The same for `hello-cargo`. Record `check`'s 16 KB result. With your own `bundletool`,
   `build-apks --connected-device` and `install-apks`, and start the app.
8. **G8.** `droidless setup --docker --image-only --project samples/hello-react-native`, the same
   for the tauri and cargo samples, noting each kit's build time; `droidless setup --docker --download`
   (accept both gates); then `droidless run --docker …` for the four samples of G4 to G7. `ls
   samples/hello-expo/node_modules` before and after, and `docker volume ls`. `sign --docker` of one
   result runs in the base image.
9. **G9.** Copy `samples/hello-cargo/hello-cargo.overlay.yml` to a second directory as the same file
   name with another `source:`, run `prepare --config` on both: the second is `[prepare] the work
   copy … was synced from …` (exit 19). Then `git rm` a tracked file of a throwaway source, `prepare`,
   and check it is gone from `~/.cache/droidless/work/<name>`.
10. **G10.** For each of react-native, tauri and cargo, one of your own apps through an overlay or a
    `droidless.yml`: `droidless run … --to check`. Record the app, the type, the command, the result.
11. **G11.** Only if you want it: `droidless next-build --config …`, then `droidless run --config
    samples/hello-cargo/hello-cargo.overlay.yml --version-code <that code>`; record the track's state.
12. **G12.** A copy of `samples/hello-gradle` with its Android Gradle plugin and Gradle wrapper set
    to 8.0 and its matching Gradle (the wrapper's SHA-256 changes with it): `droidless run --to check`.
    Record whether `build` kept a bundle with the version code you gave and no signature, and the
    plugin's and Gradle's versions. M7a's own acceptance runs (E5 and E7) exercise the fix on 9.5.3.

## Not checked

- Native Linux builds (CI's gated job, if enabled), and Windows, which never builds.
- bun, as a package manager (refused).
- GameActivity, and `libc++_shared.so`, in a `cargo` project.
- Tauri with `cargo tauri` in Docker (refused).
- A monorepo workspace's nested `node_modules` in Docker, in place.
- Podman.
