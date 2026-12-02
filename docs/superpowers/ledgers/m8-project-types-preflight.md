# Pre-flight conflict scan: plan 8 (project types), tasks 0 to 11

Plan: `docs/superpowers/plans/2026-12-02-m8-project-types.md` (824 lines: Carried from M7, Decisions
D1–D20, the roadmap's questions, Global Constraints, Review Focus, Tasks 0–11). M7a's and M7b's
decisions are cited as "M7a Dn" and "M7b Dn", and their Global Constraints hold. Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`, binding, in particular "Project files"
(L345–378, overlays L376–378), "Build, check, sign, upload" (L561–636: the stages, the sidecar SDK,
"Where a build runs", the project types table L626–636), "Output, errors, exit codes" (L313–343)
and the anti-goals (L53–65). Roadmap: `2026-11-30-roadmap.md` "Milestone 8" (L215–227). Branch
`m8/project-types` at `1d8061e`, read 2026-12-02. Nothing in the plan or the code was changed.

Checked against the code (every function, type, signature, path, helper, fixture and CI job the
plan says it takes from M1–M7):
`crates/droidless-core/src/{fs,secret,versions,process,env}.rs`;
`crates/droidless-manifest/src/project.rs` and `Cargo.toml`;
`crates/droidless-build/src/{lib,stages,gradle,init_script,container}.rs` and `Cargo.toml`;
`crates/droidless-sdk/src/{lib,needs,install,docker}.rs`, `docker_test.rs`, `docker/Dockerfile`;
`crates/droidless-cli/src/{context,cli,registry,home_test,cli_test}.rs`, `context/api.rs`,
`commands/{mod,prepare,build,run,sign,setup,setup/docker,clean,store,signing,session}.rs`,
`build_test.rs`, `tests/cli.rs` (the `session` module);
`crates/droidless-vault/src/store.rs`; `crates/droidless-http/src/{trace,testing}.rs`;
`crates/droidless-testkit/src/{process,trees,transport}.rs`; `samples/hello-gradle/`;
`versions.env`; the workspace `Cargo.toml`; `justfile`; `typos.toml`; `lanekeep.json`;
`lanekeep/rules/{test-naming,approved-dependencies}.rule.ts`; `.github/workflows/ci.yml`;
`.github/dependabot.yml`; `.gitattributes`; `scripts/check-image-sdk-free.sh`; `AGENTS.md`;
`docs/superpowers/program.md`; `docs/architecture.md`; the M7b ledger and pre-flight; M7a's plan
(its dependency ceiling, L128–131).

Checked mechanically over the plan text:
- **Test names.** All 132 checked against lanekeep `test-naming` (shape, at most 90 characters,
  banned whole conditions). 131 pass, the longest 83 characters
  (`prepare_docker_syncs_on_the_host_and_installs_in_the_node_kit_when_the_type_is_expo`).
  **One fails**: `tauri_build_step_points_gradle_at_the_runs_init_script_when_built` ends in the
  banned condition `built` (finding 7). Ten pass but name a vague condition (`when_written` ×4,
  `when_read` ×2, `when_given` ×2, `when_absent`, plus the failing one; note 38). None collides
  with an existing test; the only existing one named is the carried `session` test.
- **Commit subjects.** All 14 pass `committed --commit-file -`, the longest 66 characters. A
  malformed subject was refused, so the tool was live.
- **Error texts.** Every one of the 26 the plan writes out has exactly one ` — `. Each exit code is
  in the spec's table: `[config]` 10, `[sdk]` 11, `[build]` 12, `[prepare]` 19, `[run]`/Docker 2,
  usage 64. Texts that quote user input (`<what>`, `<path>`, `<source>`) must go through `quoted`
  (M7b final review M2-5); see note 37.
- **Dependencies.** No new external crate. `droidless-build → droidless-manifest` is inside M7a's
  ceiling (M7a plan L130). Path dependencies pass `approved-dependencies` (`LOCAL_RE`).
- **Commands.**
  - No new command. `prepare` gains `--docker` (Task 9) and, by finding 2, `--sdk`/`--jdk`.
  - The registry rows are unchanged: `prepare` Never, `build`/`run`/`clean`/`setup` MayAsk,
    `inspect` Never (`registry.rs:72–91`).
  - No new option trips `cli_test.rs`'s forbidden words.
- **Actions.** Task 10 adds one action, `actions/setup-node`, whose latest release is v7.1.0
  (2026-10-08) `949feb2413d6458794dcd2491c4babbbce0c15c1`, read with `gh api`. The other pins are
  reused from `ci.yml`.
- **Baseline.** `lanekeep check --format agent` at `1d8061e`: no violations. `typos` on the plan:
  clean.
- **Paths, platforms and seams.**
  - Windows paths: `work_copy_path` and the sync join one part at a time. `relative_dir` and `~/`
    need Windows care (note 36).
  - Unix-only tests are gated `#[cfg(unix)]` (`copy_with_mode`, the sync's mode and symlink tests,
    0.2's read-only directory). The mode test fails under a restrictive umask (finding 18).
  - No `std::fs`, `std::env` or `std::process` is mandated outside the seams.
  - `git`, `node` and the rest go through `ProcessRunner`, and `HOME` through `self.env`.

Checked against the owner's rules:
- No licence is accepted: no task or test runs `sdkmanager`.
- CI's `image` job still returns before any SDK is read (item 6 below).
- The `sample` job stays behind D33 (`ci.yml:201`, Task 10 L732).
- No test reaches the network or a real tool. The real tools run only in the gated job, the
  `image` job's kit builds, the implementer's sample generation (Tasks 5–7) and the owner's
  acceptance run.

Not checked: anything needing the network to build, Docker, Node, Tauri or a real SDK (section 7).

## 1. Pairs of tasks that share a file or an interface

| Pair | Shared: produced vs consumed | Agree? |
|---|---|---|
| 0 ↔ 8 | `own_image`, `require_amd64`, `jdk_major`. 0.3 makes `jdk_major(Option<u32>) -> u32` `pub(crate)` for `require_amd64`; Task 8 changes `own_image(jdk_major, kit)` | Yes; 0.3's call sites take `Kit::Base` in Task 8 (finding 9) |
| 0 ↔ 9 | `container.rs`: 0.3 adds `BuildContainer.own_image` and the platform-aware exit-127 text; Task 9 routes `build_container_command` through `tool_container_command` | Partly: 125/126/127 from a tool container are not gradlew's (finding 22) |
| 1 ↔ 2 | `Overlay`, `load_overlay(path, home)` → `Context::overlay` with `HOME` from `self.env` | Yes; `~/` on Windows (note 36) |
| 1 ↔ 3 | `copy_with_mode` for the sync; `PrepareSection.run` → `prepare_run_steps`; `env` map → `HostTools.env` | Yes; `copy_with_mode` under umask (finding 18) |
| 1 ↔ 4 | `GradleSection.dir` through `relative_dir` → `layout`; `CargoSection` | Yes |
| 1 ↔ 7 | `cargo.minSdk` floor 21 (Task 1) vs `DEFAULT_MIN_SDK` 24 and the `SDK_PLATFORM` ceiling "checked by the shell" | Partly: no text or test for the ceiling (note 40) |
| 2 ↔ 3 | `Context::work_copy` (`<cache>/work/<name>`) vs `work_copy_path(cache, name)` | Two producers of one path (note 27) |
| 2 ↔ store | Task 2 rewrites every `require_no_overlay` caller; `store.rs:28,76,387` read `load_project(&context.project_dir())` directly | No: with `--config` they read the work copy's `droidless.yml` (finding 10) |
| 3 ↔ 4 | prepare's JSON `gradleDir` (Task 3 L373) vs `layout` (Task 4) | No: Task 3 cannot fill it (note 26) |
| 3 ↔ 5/6/7 | `prepare.run`: Task 3 runs it before "the type's steps"; Tasks 5–7 put it inside the type's steps (L477, L526, L595) | No: run twice, and D2's order broken (finding 11) |
| 3 ↔ 9 | `Tool.dir` "relative to the project root" vs `ToolContainer.root` "the topmost of project and JS root" and `-w /work/<tool.dir>` | No for a JS root above the project (finding 12) |
| 4 ↔ run | Task 4 removes `require_gradle`; `run.rs:17,161,197` call it | Task 4's Files omit `run.rs` (finding 8) |
| 4 ↔ 5/6/7 | `tools.rs` rows; `Layout.requires`; D13's prepare record | Yes |
| 5 ↔ 3 | `needs_prebuild(runner, project, js)` runs `git ls-files` in the project; in a work copy there is no `.git` | No (finding 3) |
| 5 ↔ 6 | `JsProject.tauri_cli`, `install_step` handed to `tauri_steps` | Yes; `tauri_cli` needs a runner (note 25) |
| 6 ↔ 4 | Tauri's Gradle needs the SDK and NDK at `prepare` (`tauri android init`) | No: prepare resolves no SDK and takes no `--sdk` (finding 2) |
| 6 ↔ M7a | `GRADLE_INIT_APPLIER`, `DROIDLESS_GRADLE_INIT`, the init script in `build.partial`, `-Pandroid.builder.sdkDownload=false` (`gradle.rs:117`) | Partly: the init.d file name (finding 5), and no `sdkDownload=false` (finding 6) |
| 6 ↔ 8 | `TAURI_TARGETS` (droidless-build) → `RUST_TARGETS` of the rust kit (droidless-sdk) | No: droidless-sdk cannot depend on droidless-build (finding 20) |
| 6 ↔ 9 | `<cache>/gradle/init.d` bound read-only at `/gradle/init.d` inside the `droidless-gradle` volume | Yes (Docker nests a bind in a volume) |
| 7 ↔ 7 (prepare → build) | `CargoApp` (package, lib, manifest path) made by prepare's metadata, used by build's `ndk_step` | No: nothing carries it (finding 13); stale `jniLibs` (finding 14) |
| 7 ↔ 9 | `ndk_step(…, jni_libs: &str)` and `manifest_path` host paths vs container `/work` paths | Only with finding 13's relative record |
| 8 ↔ callers | `image_for`/`ensure_image`/`own_image` gain `kit`; callers in `build.rs:255,277`, `sign.rs:188,244`, `setup/docker.rs:70,110,242,424` | Task 8's Files omit `build.rs` and `sign.rs` (finding 9) |
| 8 ↔ 9 | `Kit`, `NPM_VOLUME`, `CARGO_VOLUME`, `rustup_volume`, `node_modules_volume`, `kit(kind)` | Yes; `CARGO_HOME` writability (finding 21) |
| 8 ↔ 10 | `CARGO_NDK_VERSION` read by CI for `cargo install` | Yes |
| 9 ↔ cli | `PrepareArgs.docker`; `run.rs:118,119,188` build `PrepareArgs` literals; `prepare_for_docker` exists | Task 9's Files omit `cli.rs` (finding 9); `prepare_for_docker` not named (note 34) |
| 5/6/7 ↔ 10 | the samples, their NDK and CMake on the runner | No: the runner has no `cmake;3.22.1` (finding 1) |
| 3/5 ↔ 9 | prepare natively then build in Docker (or the reverse) on one work copy or project | No guard (finding 15) |
| 11 ↔ 1–10 | docs, `AGENTS.md` rows, `program.md` | Yes |

## 2. Each task against itself

| Task | Agrees with itself? |
|---|---|
| 0 | Mostly. 0.1 "stop and report" can halt the milestone over a flaky test (finding 24). 0.2's read-only directory proves nothing as root, and `ScriptedTransport` has no mid-stream hook (note 31). 0.3 matches the code (`context.rs:279`, `setup/docker.rs:109`, `container.rs` 127 text). |
| 1 | Mostly. `copy_with_mode`'s 0o755 test fails under umask 077 (finding 18). `relative_dir` and `~/` need Windows care (note 36). `ProjectType` has no `Serialize` for `type` in JSON (note 48). |
| 2 | Mostly. `store.rs`'s direct reads (finding 10). `places` reads `local.properties` in the project, not the Gradle directory (note 43). |
| 3 | No. prepare.run's place (finding 11). `gradleDir` before `layout` (note 26). The `host_command` tests name `Home::with_env` in a build-crate test (note 28). The sync trusts the work copy (finding 17). |
| 4 | No. `run.rs` missing from Files (finding 8). D7's "module's file cannot be read" vs its test's "the module uses a variable" (note 29). |
| 5 | No. `needs_prebuild` in a work copy (finding 3). corepack's prompt natively (finding 23). An in-place Docker `node_modules` mount point (finding 16). |
| 6 | No. No SDK or NDK for `tauri android init` (finding 2). The init.d name (finding 5). `sdkDownload` (finding 6). A banned test name (finding 7). The DROIDLESS_* assertion vs `child_env` (finding 4). |
| 7 | No. `CargoApp` not carried to build (finding 13). Stale `jniLibs` (finding 14). The minSdk ceiling (note 40). The shell's Gradle files vs `hello-gradle`'s; `groovy_string` is private (note 42). |
| 8 | No. Files omit `build.rs`, `sign.rs` (finding 9). The word scan trips on `CARGO_NDK_VERSION` (finding 19). `TAURI_TARGETS` lives in the wrong crate (finding 20). The rust kit's `CARGO_HOME` (finding 21). `Kit::Base` "" in the tag (note 35). |
| 9 | No. Files omit `cli.rs` (finding 9). `-w` with a JS root above the project (finding 12). Exit 127 (finding 22). Mode mismatch (finding 15). `env:` values on `docker`'s argv (note 37). |
| 10 | No. Its own rule stops it: the runner holds no `cmake;3.22.1` (finding 1). |
| 11 | Yes. `docs/systems.md` exists since M7b. |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

Findings 1, 2, 3, 4, 8, 9, 10, 11, 12, 13, 20:
- **Task against the runner image:** Task 10's rule against GitHub's software list (1).
- **D10 against Tauri's CLI:** prepare without an SDK (2).
- **D9 against D3:** no git in a work copy (3).
- **The Global Constraints against the code:** `child_env` (4).
- **Tasks against the code they leave uncompiled:** 8, 9.
- **Task 2 against D1:** 10.
- **Task 3 against D2 and Tasks 5–7:** 11.
- **D5 against Task 9:** 12.
- **Task 7's prepare against its build:** 13.
- **Task 8 against the crate graph:** 20.

## 4. What a reviewer would treat as a defect

Findings 4, 6, 7, 14, 15, 16, 17, 18, 21:
- **4:** a mandated test that cannot pass.
- **6:** Tauri's Gradle may download SDK packages that M7a forbids.
- **7:** a test name lanekeep rejects.
- **14:** a removed ABI still shipped.
- **15:** a Linux `node_modules` used natively.
- **16:** a root-owned `node_modules` left in the user's project on Linux.
- **17:** a container that writes `.droidless/synced` makes the host delete outside the work copy.
- **18:** a test red under umask 077, which the spec's "any umask" forbids.
- **21:** every rust-kit build under `--user` failing on `CARGO_HOME`.

Nothing the plan mandates puts a secret in argv or reaches the network from a test.

## 5. Spot-check of what the plan consumes from the code

Present and matching:
- **Core:**
  - `fs::{copy, create_with_mode, exists, is_dir, read_optional, walk, canonicalize, remove_tree}`
    (`fs.rs`). `copy` makes the target 0o644 through `create_with_mode`, which the umask narrows
    (`fs.rs:256–268`).
  - `versions.rs`: `KEYS` has 18 entries (`:141`). +1 (`SDK_CMAKE`), +3 (shell), +6 (tools) = 28,
    as Task 8 says.
  - `SdkPins` literals: `testkit/trees.rs:67` (`..sdk_pins()?`), `needs_test.rs:10` (full, in
    Task 4's files) and `install_test.rs:57`.
- **SDK needs:**
  - `project_needs(project, module, pins)` (`needs.rs:77`), called at `build.rs:253` and
    `setup.rs:496`.
  - `Installed::from_ids` and `installed`.
  - `fake_sdk` turns `cmake;3.22.1` into `cmake/3.22.1`.
- **CLI context and arguments:**
  - `Context::{project_file (:262), require_amd64 (:279), places (:364)}` in `context.rs`.
  - `require_no_overlay (:157)`, `project_dir (:166, returns PathBuf)` and `play_dir (:174)` in
    `context/api.rs`.
  - 13 command files call `require_no_overlay`.
  - `GlobalArgs.config` exists, `global = true` (`cli.rs:1077`); `PrepareArgs` holds only `dry`
    (`cli.rs:1252`).
  - `Seams.group_id` exists (used at `build.rs:293`).
- **Build:**
  - `build_tools (:113)`, `refuse_local_sdk (:213)`, `in_docker (:241)`,
    `planned_in_docker (:313)` and `build_stage (:351)` in `build.rs`.
  - The init script is written into `build.partial` (`build.rs:441`).
  - Gradle and the build container get `-Pandroid.builder.sdkDownload=false` (`gradle.rs:117`,
    `container.rs:107`).
- **Init script, stages and container:**
  - `init_script(module, code, name)` sets every variant's version and nulls every signing config.
    It targets `p.path == ':app'`, which fits Tauri's and React Native's module.
  - `StageRecord` has no `type`; `Partial::finish<T: Serialize>` and `BuildDir::record<T>` are
    generic, so prepare can write its own record.
  - `BuildContainer { image, project, module, variant, init_script, user }`.
  - `build_container_failed(docker, image, status, host)`: its 127 text always names a virtual
    machine, which is 0.3's Minor 4.
- **Sign, setup and Docker:**
  - `sign.rs`: `jdk_major(context)` is private (`:227`), `sign_image` at `:242`.
  - `setup/docker.rs:109–110` is the report's probe.
  - `docker.rs`: `image_tag(version, major, base_pin)`, `own_image(major)`, `image_for`,
    `ensure_image`, `OWN_NAMES`; the Dockerfile makes `/gradle` mode 1777.
  - `docker_test.rs:18`: `SDK_WORDS`, 13 words, matched as case-insensitive substrings.
- **The 0.2 site:** `install.rs:111` `fetch`; `:131` `fs::remove(&partial)?` on a mismatch;
  `:160` `.map_err(|failure: Failure| Error::from(failure))`.
- **The process seam:** `child_env` (`process.rs:338–365`). Under `Tool` it drops the parent's
  `DROIDLESS_*` and scrubbed names, lets `Command::env` win, then **adds
  `DROIDLESS_NO_SECRET_STORE=1`** (`env.rs:10`).
- **Tests and test helpers:**
  - `ScriptedProcessRunner::{then, then_doing, ran}`.
  - `Home::{with_env, with_runner, project, with_play, edit, answer, empty, calls}`.
  - The session test (`tests/cli.rs:272`, 60 s `assert_cmd` timeout, real binary, `env_clear`).
  - `key_for` (`vault/src/store.rs:192`).
- **CI:**
  - `sample` is gated at `ci.yml:201` and kept out of `ci`'s needs (`:299`).
  - `image` (`:253`) builds with `setup --docker --image-only` and scans with
    `scripts/check-image-sdk-free.sh` (`:273`, `:281`).
- **Repository gates:**
  - `justfile`: machete scans `crates` only; typos scans the repository with `*.lock` excluded;
    lanekeep includes `**/Cargo.toml`, so the samples need D18's exclusion.
  - The workspace `Cargo.toml` has no `exclude` yet.
- **`samples/hello-gradle`:**
  - Kotlin DSL, AGP 9.5.3, Gradle 9.6.0, `enableKotlin = false`.
  - `pluginManagement` and `dependencyResolutionManagement` with `google()`/`mavenCentral()`.
  - Its `distributionSha256Sum` equals D11's `SHELL_GRADLE_SHA256`.

Missing or different:
- `store.rs:28,76,387` call `load_project(&context.project_dir())` directly (finding 10).
- `require_gradle` is used in `run.rs:17,161,197` (finding 8).
- `own_image`/`image_for`/`ensure_image` are called in `build.rs` and `sign.rs` (finding 9).
- `prepare_for_docker` (M7b) exists, and `run --docker` calls it (`run.rs:118,192`) (note 34).
- `jdk_major` takes a `Context` today; 0.3 changes it to `Option<u32>`. That is consistent with
  0.3's own interface.
- `groovy_string` is private to `init_script.rs:8` (note 42).
- `looks_secret_name` does not exist. `droidless-http`'s `is_secret_field` and lanekeep's
  `secret-fields` hold another vocabulary (note 47).
- `ProjectType` derives `Deserialize` only (note 48).
- M7b's Docker `local.properties` test is
  `build_docker_is_exit_11_when_local_properties_names_an_sdk` (`build_test.rs:799`), not the
  `…names_another_sdk` the plan calls "M7b's, kept" (note 44). It stays valid under D16: it uses
  a macOS path.
- `ScriptedTransport` (`droidless-http/src/testing.rs`) has no hook between the stream and the
  answer (note 31).

## 6. The plan writer's concerns (a)–(f)

**(a) Tauri reaching the init script through `GRADLE_USER_HOME/init.d` and a pointer variable.**
- **Sound in principle.** Gradle runs init scripts from `$GRADLE_USER_HOME/init.d/`. An init script
  may `apply from:` another script (`Script.apply(Map)`). The applier reads an environment
  variable, and Gradle's daemon takes the client's environment for each build. So two builds at once
  get their own script.
- **The file name.** Gradle's current page
  (https://docs.gradle.org/current/userguide/init_scripts.html) says "Any \*.init.gradle(.kts) in
  $GRADLE_USER_HOME/init.d/". D10's `init.d/droidless.gradle` has no `.init` infix (finding 5).
- **No leak into the user's Gradle home.** The home is droidless's own `<cache>/gradle`, never
  `~/.gradle`. The cost the plan names is real: `~/.gradle/gradle.properties` (proxies,
  `org.gradle.jvmargs`) is not read for Tauri, and Gradle and its dependencies download once more.
- **No secret in the build.** `DROIDLESS_GRADLE_INIT` is a path, not a secret, and M7a's
  no-secrets rule holds.
- **But M7a's other guarantee does not reach Tauri.** `-Pandroid.builder.sdkDownload=false`
  (`gradle.rs:117`) is never passed, because Tauri runs the wrapper itself (finding 6).
- **The plan's own assertion.** "no other `DROIDLESS_*`" contradicts `child_env` (finding 4).

**(b) AGP's default CMake.**
- **Google's pages do not settle it.** The DSL reference
  (https://developer.android.com/reference/tools/gradle-api/com/android/build/api/dsl/Cmake) says
  only "the version of CMake available from the SDK manager". The install page still says 3.10.2.
- **Field reports point to 3.22.1.** AGP's own failure
  `[CXX1300] CMake '3.22.1' was not found in SDK, PATH, or by cmake.dir property` is reported in
  `configureCMakeDebug` of React Native apps that name no version (facebook/react-native #47720,
  expo/eas-cli #2574). So 3.22.1 is what current AGP asks for.
- **Ruling:** keep `SDK_CMAKE=3.22.1` with its "unverified" comment. Name these two reports in
  `versions.env`, and keep G3 — the pin is what AGP asks when a project names none, and the
  evidence is field error text, not a spec — cost if wrong: a React Native build stops with
  CXX1300 and G3 records the version.
- **Not covered:** a library module that pins its own CMake is not scanned (note 30).

**(c) The gated runner lacking the pinned NDK or CMake.** GitHub's `ubuntu-24.04` list (image
20261122.23.1, read with `gh api` from actions/runner-images `Ubuntu2404-Readme.md`):
- NDK 27.3.13750724 (default), 29.0.14206865, **30.0.16248370**, so `SDK_NDK` is there.
- CMake **3.31.5 and 4.1.2 only**, so `cmake;3.22.1` is not.
- Node 22.23.5, Rust and rustup 1.100.0.

D19 and Task 10 say "stop and report if either is missing". It is missing, so Task 10 stops as
written (finding 1). The React Native templates also name their own `ndkVersion` (React Native's
root `ext`, Expo's prebuild template), which must be among the runner's three.

**(d) Large sample lockfiles.**
- An Expo blank app's and a React Native app's `package-lock.json` run to hundreds of kilobytes;
  Tauri's `Cargo.lock` is ~450 crates.
- **The gates are already covered:**
  - typos: `*.lock` is already excluded, and D18 adds `package-lock.json`;
  - lanekeep: D18 adds `samples/**`, which it needs because it scans `**/Cargo.toml`;
  - machete and deny: they scan `crates` or the workspace only;
  - the root `exclude` is in D18.
- **What is not covered:**
  - the per-task review package, which would carry tens of thousands of lockfile lines to each
    reviewer;
  - GitHub's dependency graph, which raises Dependabot alerts on sample npm packages;
  - linguist and diff noise.

See note 33.

**(e) `prepare --docker` changing a command's arguments.**
- **Acceptable:** it is a new flag, not a new command; the registry row is unchanged; `build
  --docker` set the precedent in M7b; and the spec's `--docker` is a run mode (L232, L620–622).
- **What is missing:**
  - Task 9's Files omit `cli.rs` (finding 9).
  - The plan does not say that M7b's `prepare_for_docker` becomes this flag (note 34).
  - Tauri's prepare also needs `--sdk` natively (finding 2).

**(f) The flaky `session` test plan step.**
- **The diagnosis rules are good:** cause first, no timeout raise, no `#[ignore]`.
- **Plausible candidates.** The test runs the real binary with `env_clear` and no
  `XDG_RUNTIME_DIR`, so `places` → `droidless_agent::places` probes the kernel keyring and an
  agent endpoint. The candidates the plan lists are plausible.
- **What is wrong:** the "stop and report" when no wait exists would halt M8 over a carried flaky
  test; the commit subject presumes the outcome; and 0.2's sibling test is vacuous as root
  (finding 24, note 31).

**Item 6 (owner's rules in CI).**
- **The image scan is kept.** Task 8 keeps `scripts/check-image-sdk-free.sh` unchanged and adds
  one `image` step per kit. Its "if a kit trips it, stop and report; the list is never narrowed
  without a ruling" keeps M7b D3(b).
- **What the kit steps must keep:**
  - `--image-only` must still return before `setup`'s report and the new `tools` report, so no step
    reads the runner's preinstalled SDK;
  - the step reads `.image`, which must be the top kit's tag (note 32).
- **D33 holds.** Task 10 keeps `if: vars.DROIDLESS_CI_ANDROID_SDK == 'accepted'` and keeps the job
  out of `ci`'s needs.
- **One wording problem.** D14's "removing exactly the token `cargo-ndk`" makes the Dockerfile
  word test fail on a correct Dockerfile (finding 19). That pushes an implementer toward widening
  the exception ad hoc, so it is ruled here.

## 7. Steps this environment cannot supply

- **E1.** Node 24's and rustup-init's SHA-256 and the current `cargo-ndk` version: Task 8's
  implementer reads them (nodejs.org, static.rust-lang.org, crates.io).
- **E2.** Whether a kit trips the image scan (a `platforms` or `ndk` directory inside Node's
  tarball or the Rust toolchain): only CI's `image` job tells.
- **E3.** The `ndkVersion` the current React Native and Expo templates name: Task 5, when the
  samples are generated.
- **E4.** Whether AGP fails or only warns when a Tauri module names no `ndkVersion` and AGP's
  default NDK is missing (strip step): G6, G8.
- **E5.** Whether `tauri android init` writes `local.properties`: G6.
- **E6.** Build times of the kits under amd64 emulation on Apple silicon: G8.

## 8. Owner-only actions

- **Nothing makes an implementer or CI accept a licence.** No step runs `sdkmanager` or signs in.
  The generators of Tasks 5–7 and Task 8's local kit builds download from npm, crates.io,
  nodejs.org and static.rust-lang.org, which accept no agreement. Task 10's job uses the runner's
  SDK only behind D33.
- **G10 is the owner's choice** (roadmap question 4), not settled here.

## Proposed rulings

Severity counts: **3 blocking, 21 should fix, 26 notes.**

1. **Blocking.** D19 (L72), Task 10 (L741–743).
   - **What is wrong:** the `sample` job's rule "stop and report if `ndk;<SDK_NDK>` or
     `cmake;<SDK_CMAKE>` is missing" fires for certain. The runner image has CMake 3.31.5 and 4.1.2,
     not 3.22.1. The two React Native samples also need the NDK their templates name.
   - **Ruling:** the gated matrix is `hello-gradle`, `hello-tauri`, `hello-cargo`. The two React
     Native samples are left out, with a comment naming the runner's CMake versions and the
     missing `cmake;3.22.1`. They are covered by G4, G5 and G8 and join the matrix when the
     runner lists that CMake. — CI never runs `sdkmanager`, and overriding CMake through
     `local.properties` or the sample's build file would prove a build no user runs. — Cost: no CI
     proof of a React Native build until GitHub's image carries CMake 3.22.1.
   - **Plan text:**
     - D19: replace "and stops and reports if either is missing (CI never runs `sdkmanager`)" with
       "the react-native samples are left out of the matrix while the runner lacks
       `cmake;<SDK_CMAKE>` (image 20261122.23.1 has 3.31.5 and 4.1.2); CI never runs
       `sdkmanager`".
     - Task 10: matrix `sample: [hello-gradle, hello-tauri, hello-cargo]`; replace "if either is
       missing, stop and report" with "a react-native sample joins the matrix only when the
       runner lists `cmake;<SDK_CMAKE>` and its template's `ndkVersion`".
     - Task 5's README of each React Native sample records the `ndkVersion` it names.
2. **Blocking.** D10 (L63), D12 (L65), Task 6 (L512–556), Task 9 (L701).
   - **The need:** `tauri android init` needs `ANDROID_HOME` and `NDK_HOME`. cargo-mobile2's
     environment check fails with "The NDK_HOME environment variable isn't set" (docs.rs
     cargo-mobile2 `android/ndk.rs`).
   - **What prepare has:** it resolves no SDK, and `PrepareArgs` holds only `dry` (`cli.rs:1252`).
     So every Tauri prepare fails, natively and in Docker.

   **Ruling:**
   - `PrepareArgs` gains `#[command(flatten)] tools: ToolFlags` in Task 6, with `run.rs:118,119,188`
     passing `args.tools`.
   - A Tauri prepare natively finds the SDK as `build_tools` does. Its NDK is
     `<sdk>/ndk/<project_needs(...).ndk>` (the pins before `gen/android` exists). It is given to
     `HostTools`. A missing NDK is
     `[sdk] the NDK <v> is not in <sdk> — run droidless setup --download` (11).
   - In Docker (Task 9) the Tauri prepare container mounts the pack read-only and sets
     `ANDROID_HOME`/`ANDROID_SDK_ROOT`/`NDK_HOME` as the build container does. `require_pack`
     checks the NDK first.

   — Tauri's init reads both variables. — Cost: one flag group on `prepare` and one test.
   - **Plan text:**
     - D10: add "prepare gives `tauri android init` `ANDROID_HOME` and `NDK_HOME` (cargo-mobile2's
       check)".
     - Task 6 Files: add `crates/droidless-cli/src/cli.rs` (`PrepareArgs.tools`) and `run.rs`.
     - Task 6 Tests: add `prepare_gives_tauri_init_the_sdk_and_ndk_when_the_type_is_tauri` and
       `prepare_is_exit_11_naming_setup_when_the_ndk_is_missing_for_tauri`.
     - Task 9 Rules: add "a tauri prepare container mounts the pack as the build container does".
3. **Blocking.** D9 (L62), Task 5 (L474, L494–495).
   - **What is wrong:** `needs_prebuild` runs `git -C <project> ls-files -z android`. A work copy
     is a copy of tracked files with no `.git` (D3).
   - **What git then does:**
     - It walks up into any repository holding `<cache>` (a dotfiles repository in `$HOME` is
       common) and answers for it.
     - With no repository, D9's fallback "no git and no `android/`" sees the `android/` the last
       prebuild left (D3 keeps it). So a second `prepare` of an Expo overlay skips prebuild and
       builds a stale `android/`.

   **Ruling:**
   - `needs_prebuild(tracked: Option<&[PathBuf]>, project: &Path, js: &JsProject) -> Result<bool>`.
   - For an overlay, `android/` is tracked when the sync's list (D3's `git -C <source> ls-files`,
     relative to the work copy) holds a path under `<dir>/android/`.
   - In place, `git -C <project> rev-parse --show-toplevel` then `ls-files -z -- android`. With no
     checkout in place, an absent `android/` means prebuild.
   - Git never runs in a work copy.

   — The source is the only truth about what is tracked. — Cost: a changed signature.
   - **Plan text:**
     - D9: replace "(`git -C <project> ls-files -z android` empty, or no git and no `android/`)"
       with "(for an overlay, no synced path under `<dir>/android/`; in place, `git ls-files -z --
       android` empty, or no checkout and no `android/`; git never runs in a work copy)".
     - Task 5's interface as above.
     - Task 5 Tests: add `needs_prebuild_is_true_when_a_work_copy_kept_an_android_from_last_time`.
4. **Should fix.** Global Constraints (L104–106), Task 6 test (L546–547). "`DROIDLESS_GRADLE_INIT`
   is the only `DROIDLESS_*` name a child gets" is false for every `EnvPolicy::Tool` child:
   `child_env` adds `DROIDLESS_NO_SECRET_STORE=1` (`process.rs:352–354`). The mandated assertions
   cannot pass. **Ruling:** the constraint reads "`DROIDLESS_GRADLE_INIT` and
   `DROIDLESS_NO_SECRET_STORE=1` are the only `DROIDLESS_*` names a child gets", and the Task 6
   test's parenthesis likewise. — The marker keeps a child from opening the store (M2). — Cost:
   none.
5. **Should fix.** D10 (L63), Task 6 (L524, L528, L544).
   - **What is wrong:** `init.d/droidless.gradle`. Gradle's page lists init.d files as
     `*.init.gradle(.kts)`, so a name without `.init` may be ignored. Tauri bundles would then keep
     Tauri's version code. D13 would catch it (exit 12), but every Tauri build would fail.
   - **Ruling:** the applier is `init.d/droidless.init.gradle`, a name that both readings accept.
     — The plan's own source says so. — Cost: none.
   - **Plan text:** in D10 and Task 6, `droidless.gradle` becomes `droidless.init.gradle`.
6. **Should fix.** D10 (L63), Task 6 Rules (L531–535).
   - **What is wrong:** M7a passes `-Pandroid.builder.sdkDownload=false` on every Gradle command
     (`gradle.rs:117`, `container.rs:107`). Tauri runs the wrapper itself, so its Gradle may
     install SDK packages through licences already in the SDK. That is the download M7a forbids
     and a build changing the user's SDK.

   **Ruling:**
   - `write_gradle_home` also writes `<cache>/gradle/gradle.properties` holding exactly
     `android.builder.sdkDownload=false`. The Gradle home's file wins over the project's.
   - In Docker, Task 9 binds it read-only at `/gradle/gradle.properties` beside `init.d`.

   — It keeps M7a's guarantee for the one type Gradle is not run by droidless. — Cost: one file,
   one bind.
   - **Plan text:**
     - D10: add "and `gradle.properties` = `android.builder.sdkDownload=false`".
     - Task 6 Tests: add `write_gradle_home_turns_off_sdk_downloads_when_it_writes_the_home`.
     - Task 9 Rules: bind it next to `init.d`.
7. **Should fix.** Task 6 (L545). `tauri_build_step_points_gradle_at_the_runs_init_script_when_built`
   fails lanekeep `test-naming`: `built` is a banned whole condition. **Ruling:** rename it to
   `tauri_build_step_points_gradle_at_the_init_script_when_the_run_has_one` (72 characters). —
   lanekeep is the gate. — Cost: none.
8. **Should fix.** Task 4 Files (L400–405). "`require_gradle` goes", but `run.rs` uses it (`:17`,
   `:161`, `:197`) and is not in Files, so the crate stops compiling. **Ruling:** Task 4's Files add
   `crates/droidless-cli/src/commands/run.rs`. Its `planned` follows `layout`, and its dry run of
   a non-gradle type says D13's refusal. — Cost: none.
9. **Should fix.** Two tasks change signatures without listing the files that call them:
   - Task 8 (L621–627, L639) changes `own_image`, `image_for`, `ensure_image` and `image_tag`.
     `build.rs:255,277` and `sign.rs:188,244` call them and are not in Files.
   - Task 9 (L674–676, L701) adds `PrepareArgs.docker` without `cli.rs`.

   **Ruling:**
   - Task 8's Files add `commands/{build,sign}.rs`: sign passes `Kit::Base`, as Task 8's rule
     says, and build passes `kit(layout.kind)`.
   - Task 9's Files add `cli.rs` and `cli_test.rs`. The flag `--docker` on `prepare` is
     `conflicts_with_all = ["jdk", "sdk"]`, as `build`'s is (`cli.rs:1270`).

   — Cost: none.
10. **Should fix.** Task 2 (L305–335), D1 (L54).
    - **What is wrong:** `store validate` and two other store paths read
      `load_project(&context.project_dir())` directly (`store.rs:28,76,387`). With `--config`,
      `project_dir` is `<work>/<dir>`, so they read the work copy's synced `droidless.yml`, which
      D1 says is never read, or nothing before the first sync.
    - **Ruling:** Task 2 replaces each with `context.project_file()?`. — D1. — Cost: none.
    - **Plan text:** Task 2 Files add `commands/store.rs`. Tests add
      `store_validate_takes_the_package_from_the_overlay_when_the_source_has_droidless_yml`.
11. **Should fix.** Task 3 Rules (L370–371) against D2 (L55) and Tasks 5–7.
    - **What is wrong:** Task 3 runs "`prepare.run` steps; then the type's steps", while
      `react_native_steps`, `tauri_steps` and Task 7's order put `prepare.run` inside the type's
      steps, after the JS install (D2: "after the JS install and before `expo prebuild`").
      Followed literally, `prepare.run` runs twice, the first time before `node_modules` exists.

    **Ruling:**
    - The CLI's prepare runs `prepare_run_steps` itself only for `gradle`.
    - For every other type the type's step list carries it at D2's place, and Task 3's text says
      so.

    — One list per type is the order D2 fixes. — Cost: none.
    - **Plan text:** in Task 3 Rules, "then `prepare.run` steps; then the type's steps (Tasks 5–7;
      `gradle` has none)" becomes "then the type's steps, which hold `prepare.run` at D2's place
      (for `gradle`, `prepare.run` alone)".
12. **Should fix.** D5 (L58), Task 5 (L472), Task 9 (L684, L699).
    - **What is wrong:** `Tool.dir` is "relative to the project root", but the JS root may sit
      above the project (D8's monorepo case), so `install_step`'s `dir` is `../..`. Task 9 mounts
      "the topmost of project and JS root" at `/work` and runs `-w /work/<tool.dir>`, which is
      then wrong.

    **Ruling:**
    - `Tool.dir` is relative to a `root` that every step of one prepare shares: the work copy, or
      in place the topmost of the project and the JS root.
    - It never holds `..`, and `host_command(root, …)` already takes that root.
    - `install_step(js, root)` and the other step makers take the same root.

    — One base for host and container. — Cost: a parameter rename.
    - **Plan text:** in D5, "`dir` (relative to the project root)" becomes "`dir` (relative to the
      prepare's root: the work copy, or the topmost of the project and the JS root; never `..`)".
13. **Should fix.** Task 7 (L579–597).
    - **What is wrong:** prepare computes `CargoApp` from `cargo metadata` and writes the shell.
      Build runs `ndk_step(app, …)`, but nothing carries `CargoApp` from prepare to build.
      `manifest_path` is an absolute host path, wrong in a container.

    **Ruling:**
    - Prepare's `stage.json` gains `cargo: {package, lib, version, manifestPath}`, with
      `manifestPath` relative to the project.
    - Build reads it with `BuildDir::record` and refuses a prepare record without it (D13's text,
      12).

    — Build must use the package prepare wrote the shell for. — Cost: one record field.
    - **Plan text:** Task 7 Rules add the record. Tests add
      `build_takes_the_cargo_package_from_the_prepare_record_when_the_type_is_cargo`.
14. **Should fix.** D11 (L64), Task 7 (L586, L596).
    - **What is wrong:** `cargo ndk -o <shell>/app/src/main/jniLibs` writes into the finished
      prepare's shell. A second build after `cargo.abis` drops an ABI still packages the old one's
      `.so`, and a failed build leaves partial libraries.
    - **Ruling:** the build stage removes `<shell>/app/src/main/jniLibs` (`fs::remove_tree`) before
      `ndk_step`. — Only this build's ABIs reach the bundle. — Cost: a full `cargo ndk` link each
      build, which cargo's cache keeps short.
    - **Plan text:** Task 7 Rules add it. Tests add
      `build_clears_jni_libs_before_cargo_ndk_when_the_type_is_cargo`.
15. **Should fix.** D8 (L61), D13 (L66), D15 (L68).
    - **What is wrong:** a work copy or a project prepared in Docker holds a Linux `node_modules`
      (and Linux `@tauri-apps/cli` binaries). Prepared natively, it holds the host's. `build` in
      the other mode uses them: Review Focus 4's "host and container files mixed". Nothing records
      the mode.

    **Ruling:**
    - Prepare's `stage.json` gains `docker: bool`.
    - A `build` in the other mode is
      `[build] droidless prepare ran in Docker for this project, and this build does not — run droidless run --from prepare` (12),
      with the converse text.

    — Cost: one field, two lines, one test
    (`build_is_exit_12_when_prepare_ran_in_docker_and_the_build_does_not`).
16. **Should fix.** D8 (L61), D15 (L68), Task 9 (L687).
    - **What is wrong:** mounting `droidless-node-<hash>` over `<JS root>/node_modules` makes Docker
      create the mount point in the bind mount when it is absent. On a Linux host it is root-owned
      and empty. Then:
      - a native run sees `node_modules` present and skips the install ("Using the project's
        node_modules.");
      - `npm` cannot write into it either.

    **Ruling:**
    - Before the container, droidless creates `<JS root>/node_modules` with `fs::create_dirs` as
      the user.
    - D8's native rule becomes "only when `node_modules` is absent or empty".

    — Cost: one call. Test:
    `tool_container_creates_node_modules_on_the_host_before_mounting_over_it`.
17. **Should fix (security).** D3 (L56), Task 3 (L363).
    - **What is wrong:** D3 removes "files listed by the last sync" from
      `<work>/.droidless/synced`, a file in the work copy, which every prepare and build tool can
      write. A container in Docker mode sees the work copy at `/work`.
    - **The escape:** a container, or a repository's `postinstall`, that writes
      `../../.ssh/authorized_keys` into `synced` makes the **host's** next sync delete outside the
      work copy. A planted symlink at a tracked path is the same.

    **Ruling:**
    - Each path read from `synced` passes the check git's paths pass (relative, no `..`, no root,
      no prefix).
    - The sync never follows a link in the work copy: it removes a link and copies afresh.
    - A bad entry is
      `[prepare] <work>/.droidless/synced names <path>, outside the work copy — remove <work>` (19).

    — A container must not steer a host deletion. — Cost: one check. Test:
    `sync_is_exit_19_when_the_synced_list_names_a_path_outside_the_work_copy`.
18. **Should fix.** Task 1 (L253, L282).
    - **What is wrong:** `copy_with_mode` is "as `copy`", whose `create_with_mode` lets the umask
      narrow the mode (`fs.rs:256`). Under umask 077 the file is 0o700, and
      `copy_with_mode_keeps_the_mode_given_when_copying` (0o755) fails. The spec requires tests that
      pass "under any umask" (L696).
    - **Ruling:** `copy_with_mode` sets the mode with `set_permissions` after writing (Unix), so it
      is exact. The test runs once with the process umask and asserts 0o755. — Cost: one call.
19. **Should fix.** D14 (L67), Task 8 (L655).
    - **What is wrong:** `SDK_WORDS` match case-insensitive substrings (`docker_test.rs:18–32,
      104–107`). A build argument named after the pin `CARGO_NDK_VERSION` contains `ndk` after
      `cargo-ndk` is removed. A comment saying "Android" trips `android`. The test then fails on a
      correct Dockerfile.

    **Ruling:**
    - The rust Dockerfile's argument is `ARG CARGO_TOOL_VERSION`, and the host passes it from
      `CARGO_NDK_VERSION`.
    - No comment names Android.
    - The only token removed before the scan is `cargo-ndk`, as D14 says.

    — The word list is never widened without a ruling. — Cost: an argument name.
20. **Should fix.** D14 (L67: "`RUST_TARGETS` from `TAURI_TARGETS` in Rust"), Task 6 (L522),
    Task 8 (L650–651).
    - **What is wrong:** `TAURI_TARGETS` is in `droidless-build`, but the kit is built in
      `droidless-sdk`, which `droidless-build` depends on, so `droidless-sdk` cannot read it.
    - **What else follows:** the targets are not part of the kit's recipe, so a target change would
      not rebuild the kit.

    **Ruling:**
    - `pub const RUST_ANDROID_TARGETS: [&str; 4]` lives in `droidless-sdk` (`docker.rs`).
    - `tauri.rs` uses it as `TAURI_TARGETS`, and `Abi::triple` is tested against it.
    - The recipe hashes it with the pins.

    — Cost: a moved constant.
21. **Should fix.** D14 (L67), D15 (L68).
    - **What is wrong:** `rustup-init` installs into the user's home unless `RUSTUP_HOME` and
      `CARGO_HOME` are set, and D14 sets neither. Under `--user` (Linux), cargo takes its lock
      `$CARGO_HOME/.package-cache` in `CARGO_HOME`'s root, which D14 leaves root-owned 0755.
      Every rust-kit build on Linux then fails.
    - **Ruling:** `rust.Dockerfile` has
      `ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH`,
      and ends with `chmod 1777 /usr/local/cargo` beside D14's registry, git and rustup modes.
      Task 8 Tests add `rust_dockerfile_leaves_cargo_home_writable_when_the_kit_is_scanned`.
      — The official rust image does the same. — Cost: two lines.
22. **Should fix.** Task 0.3 Minor 4 (L226–228), Task 9 (L691–693).
    - **What is wrong:** `build_container_failed` maps 125/126/127 to "docker could not start",
      "could not run ./gradlew" and "found no ./gradlew". In a tool container, 127 is the shell's
      "command not found" (a `prepare.run` line, `node_modules/.bin/expo` missing), not a sharing
      problem.
    - **Ruling:** tool steps map 125 to M7b's Docker text and every other status to D5's
      `step_failed(stage, what, status)`. Only the Gradle step keeps M7b's gradlew texts. Test:
      `prepare_docker_names_the_step_when_its_command_is_not_found`. — Cost: none.
23. **Should fix.** D8 (L61), D12 (L65).
    - **What is wrong:**
      - Natively, `corepack pnpm …` and `corepack yarn …` may ask "Corepack is about to download …
        continue?" on the inherited terminal and wait. D14 sets
        `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` only in the image.
      - Node 25 and later no longer bundle corepack, while D12's fix says "Node.js 22 or later".

    **Ruling:**
    - `install_step`'s `env` holds `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` for pnpm and yarn.
    - D12 gains a `corepack --version` row when the lockfile is pnpm's or yarn's, fixed by
      `[prepare] corepack is not on PATH — install it with npm install -g corepack, or use Node.js 24` (19).

    — Cost: one variable, one row.
24. **Should fix.** Task 0.1 (L186–194).
    - **The stop:** "If the binary is simply slow to start under load and no wait exists, record
      that … and stop and report" halts M8, a milestone about project types, over a carried flaky
      test.
    - **The commit subject:** `fix(cli): refuse a session without a terminal without waiting`
      presumes the cause.

    **Ruling:**
    - Without a wait to remove, the implementer records the measurements in the ledger and
      changes no code. 0.1 then ends without a commit, and the test stays carried to M9.
    - The commit subject is chosen after the cause is known (`fix(<crate>): <what was removed>`).

    — The program's stop criteria are irreversible, security or outward actions. — Cost: the flake
    may remain.
25. **Note.** Task 6 (L525). `tauri_cli` must run `cargo tauri --version` natively but takes no
    runner. Give it `runner: &dyn ProcessRunner`, or move that check into `tool_report` and pass
    its result.
26. **Note.** Task 3 (L373). prepare's JSON `gradleDir` needs `layout` (Task 4). Task 3 writes
    `gradleDir: null`, and Task 4 fills it, with its test in Task 4.
27. **Note.** Tasks 2 and 3 (L315, L362). `Context::work_copy` and `work_copy_path` compute one
    path. `Context::work_copy` calls `droidless_build::work_copy_path(&self.dirs.cache, &name)`.
28. **Note.** Task 3 (L375–377), Global Constraints (L104–105). `host_command`'s tests are
    `droidless-build` unit tests and cannot use `Home::with_env` (a `droidless-cli` test helper).
    In the build crate they assert through `child_env(&Env::from_pairs([...]), &command)`; the CLI
    tests (`prepare_…`, `build_…`) use `Home::with_env`. Reword the constraint to "through
    `child_env` or `Home::with_env`".
29. **Note.** D7 (L60). It says "When the module's file cannot be read", but the test (L434–435)
    is a module whose *value* is a variable (`rootProject.ext.compileSdkVersion`). Write "When a
    value in the module's file is not a literal".
30. **Note.** D7. The scan reads the app module only. A library module that pins its own
    `externalNativeBuild.cmake.version` (Reanimated has done so) is not seen, and Gradle reports
    it. `docs/react-native.md` says so. Keep `SDK_CMAKE=3.22.1` per (b).
31. **Note.** Task 0.2 (L203–204). Two problems with
    `fetch_reports_the_hash_mismatch_when_the_partial_cannot_be_deleted`:
    - **The hook:** "the `downloads` directory made read-only after the stream" needs a test-local
      `Transport` whose `stream` writes and then sets the mode, because `ScriptedTransport` has no
      hook.
    - **As root:** a read-only directory does not stop root (CI's Linux containers), so the test
      passes without exercising the failed delete.

    Say both in the test's comment, or assert the error text whatever the delete did.
32. **Note.** Task 8 (L625–627), D19.
    - `setup --docker --image-only` with a typed scratch project must still return before the
      report and the `tools` report, so no step reads the runner's SDK.
    - Its JSON `image` is the top layer's tag, so `check-image-sdk-free.sh "$image"` scans the kit.
    - Raise the `image` job's `timeout-minutes` from 30 to 45 for two bases, three kits and the
      sign test.
33. **Note.** D18 (L71), concern (d).
    - `.gitattributes` gains
      `samples/**/package-lock.json linguist-generated=true -diff` and the same for
      `samples/**/Cargo.lock`.
    - The controller's review package for Tasks 5–7 excludes those lockfiles, `*.jar` and the
      Tauri icons with pathspecs, and lists their paths, sizes and SHA-256s instead.
    - `program.md` notes that GitHub's dependency graph will raise Dependabot alerts on the samples'
      npm packages, which are samples, not shipped code.
34. **Note.** Task 9 (L701), concern (e). M7b's `prepare_for_docker` (`prepare.rs:65`, called at
    `run.rs:118,192`) becomes the body of `prepare --docker`. `run` sets `docker: args.docker`
    instead of choosing the function. Until Task 9, `run --docker` of a non-gradle type is refused
    in prepare with `[prepare] droidless prepares a <type> project in Docker from milestone 8's last
    step — leave out --docker` (19), so Tasks 5–7 never run host tools under `--docker`. Docs:
    `docs/build.md`'s `prepare` options.
35. **Note.** Task 8 (L635–639). `Kit::Base.name()` is `""`. `image_tag` must omit the segment, so
    the base keeps M7b's `droidless:<v>-jdk<n>-<hex>` and has no `--`. Add an assertion to
    `image_tag_holds_the_kit_name_when_the_kit_is_node` for the base.
36. **Note.** Task 1 (L263, L268). `relative_dir` refuses by `Path::components`: `Prefix`,
    `RootDir`, `ParentDir` and an empty path, so `C:x` and `\x` are refused on Windows. `~/`
    resolves against `Dirs`' home (`USERPROFILE` on Windows), not a literal `HOME`, because
    `--config` is read on every system by the store and release commands.
37. **Note.** D17 (L70), D5 (L58). `env:` values as `-e NAME=value` sit on `docker`'s argv, visible
    in `ps`. They are plain, but D2 promises "values are never printed". Use `-e NAME` with the
    value in the `docker` CLI's own environment (`EnvPolicy::Only` plus `Command::env`). Quote
    `<what>` (it holds `prepare.run` text) through `quoted` in D5's error.
38. **Note.** Vague conditions that pass lanekeep (M7b note 39's kind). Suggested renames:

    | Name | Suggested condition |
    |---|---|
    | `host_command_passes_env_values_when_given` | `…_when_droidless_yml_has_env` |
    | `load_project_reads_env_prepare_and_cargo_when_given` | `…_when_the_file_has_them` |
    | `node_dockerfile_checks_the_node_tarball_sha256_when_read` | `…_when_the_kit_dockerfile_is_scanned` |
    | `rust_dockerfile_installs_cargo_ndk_locked_when_read` | `…_when_the_kit_dockerfile_is_scanned` |
    | `write_gradle_home_writes_the_applier_into_init_d_when_absent` | `…_when_the_home_is_new` |
    | the four `write_shell_…_when_written` | `…_when_the_package_is_the_test_app` |

39. **Note.** D3 (L56). Three gaps in the sync:
    - **Deleted files:** a tracked file deleted in the working tree (still listed by `ls-files`)
      is skipped with a line saying so, not an error.
    - **Mode-only changes:** a change of the executable bit alone recopies, so compare the mode
      too.
    - **Concurrency:** two runs of one overlay at once share a work copy. Take
      `<work>/.droidless/lock` (`create_new`) for prepare and build, refused with `[prepare] …
      another droidless is using <work> — wait for it, or remove the lock` (19).
40. **Note.** Task 1 (L276–278), Task 7. "its ceiling, `SDK_PLATFORM`, is checked by the shell in
    Task 7" has no text or test in Task 7. Add
    `[config] cargo.minSdk in <file> is <n>, above the platform <p> droidless builds with — lower it`
    (10) and `write_shell_is_exit_10_when_min_sdk_is_above_the_platform`.
41. **Note.** Tauri, beyond the plan:
    - **In-place Docker:** a build writes Linux artifacts into the user's `src-tauri/target`, next
      to the Mac's. Cargo keeps them apart by hash, but the directory doubles. A
      `droidless-target-<hash>` volume over `target/` (as `node_modules`) or a line in
      `docs/tauri.md` settles it.
    - **The strip step:** Tauri's template names no `ndkVersion`, so AGP's strip step looks for
      AGP's default NDK. If that NDK is absent, AGP probably only warns and ships unstripped
      libraries (E4). `docs/tauri.md` says so.
42. **Note.** D11, Task 7. What the shell must match, and one access change:
    - **Settings:** the shell's `settings.gradle` holds `pluginManagement { repositories {
      google(); mavenCentral() } }` and `dependencyResolutionManagement` with
      `FAIL_ON_PROJECT_REPOS`, as `samples/hello-gradle/settings.gradle.kts` does.
    - **The plugin:** its `build.gradle` has `plugins { id 'com.android.application' version
      '<SHELL_AGP>' apply false }`.
    - **Kotlin:** `app/build.gradle` sets `enableKotlin = false`, as the sample does with AGP 9,
      so no Kotlin library is downloaded.
    - **`groovy_string`:** it is private (`init_script.rs:8`); Task 7 makes it `pub(crate)`.
43. **Note.** D6 (L59). Besides the `local.properties` check, SDK discovery's `sdk.dir` candidate
    (`places(context, &project, …)`, spec L591–593) reads the Gradle directory's
    `local.properties`, not the project root's. Task 4 passes `layout.gradle_dir` to `places`.
44. **Note.** Task 9 (L719). M7b's test is
    `build_docker_is_exit_11_when_local_properties_names_an_sdk` (`build_test.rs:799`). Keep that
    name. It stays valid under D16, because its `sdk.dir` is a macOS path.
45. **Note.** D9 (L62). In place, `expo prebuild --clean` with `EXPO_NO_GIT_STATUS=1` removes
    Expo's own warning before it deletes `android/`. For CNG, `android/` is generated, but
    `docs/react-native.md` says that an in-place prepare regenerates it and loses edits there.
46. **Note.** Tasks 5–7 (L504–506, L552–554). A subagent cannot answer a generator's prompts.
    Name non-interactive flags:
    - `npx create-expo-app@latest hello-expo --template blank --no-install`, then `npm install`;
    - `npx @react-native-community/cli@latest init HelloReactNative --package-name
      io.github.fmsouza.droidless.sample --skip-git-init --pm npm`;
    - `npm create tauri-app@latest -- hello-tauri --template vanilla --manager npm --identifier
      io.github.fmsouza.droidless.sample --yes`.

    Check each flag against the generator's `--help` on the day.
47. **Note.** Task 1 (L251–252). `looks_secret_name` adds a third secret vocabulary beside
    `droidless-http`'s `SECRET_WORDS` and lanekeep's `secret-fields`, which a test ties together
    (`trace_test.rs:228`). It is broader on purpose (whole words, `KEY`, `AUTH`). Its doc comment
    says why it differs, so a reviewer does not merge them.
48. **Note.** Tasks 2–4. `ProjectType` derives no `Serialize`. The JSON `type` uses `prepare.rs`'s
    existing `type_name`, which moves to `droidless-manifest` as `ProjectType::name`. Prepare's
    record is its own struct with `#[serde(flatten)] StageRecord` plus `type` (and findings 13 and
    15's fields), which `BuildDir::record` reads.
49. **Note.** Task 10. The new action is
    `actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1 # v7.1.0` (released 2026-10-08).
    The Rust targets and `cargo-ndk` come from `run:` steps, so no other action is needed.
50. **Note.** D11 (L64). `cargo metadata --no-deps` is "no network" only when the project's
    `rust-toolchain.toml` names an installed toolchain; otherwise rustup downloads one first. Add
    `--offline` and, natively, a `[prepare]` fix naming `rustup toolchain install` when it fails.
    In Docker, D15's rustup volume allows the download.
