# Pre-flight conflict scan: plan 7a (Build and sign), tasks 0 to 19

Plan: `docs/superpowers/plans/2026-12-01-m7a-build-sign.md` (Task 0 parts, Tasks 1–19, Decisions
D1–D40, Global Constraints, Review Focus). For M7b (`docs/superpowers/plans/2026-12-01-m7b-docker.md`)
only the interfaces it takes from M7a were read. Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`,
binding. Roadmap: `docs/superpowers/plans/2026-11-30-roadmap.md`, Milestone 7 and "Rules for every
milestone". Branch `m7/build-sign` at `cd3a66d`, read 2026-12-01; the code read is `main` after M5
(`3557e80`). Nothing in the plan or the code was changed.

Checked against the code (every file:line, function, signature, type and test name the plan says
exists, and every name in "What M1–M5 give every task"):
`crates/droidless-core/src/{process,os,dirs,versions,interaction,fs,error,env}.rs` and their tests;
`crates/droidless-cli/src/{main,context,cli,registry,home_test}.rs`, `cli_test.rs`, `registry_test.rs`,
`context_test.rs`, `commands/upload.rs`, `upload_test.rs`, `settings.rs`;
`crates/droidless-store/src/{upload,submit,codes}.rs`, `upload_test.rs`, `preflight_test.rs`;
`crates/droidless-artifact/src/{zip,bundle,signer,config}.rs` and `Cargo.toml`;
`crates/droidless-http/src/{hosts,transport}.rs`; `crates/droidless-secrets/src/{resolve,kind,memory,rescue}.rs`,
`choice_test.rs`, `rescue_test.rs`; `crates/droidless-vault/src/store_test.rs`;
`crates/droidless-play/src/generated/appsigning.rs` and the pin `api/androidpublisher-v3.json`
(revision `20261130`: `enrollApp`, `rotateAppSigningKey`, the reason enum of D23);
`crates/droidless-manifest/src/project.rs` (`MAX_VERSION_CODE`); `crates/droidless-sys/` (`Cargo.toml`,
`unix.rs`, `unix_test.rs`, the `windows-sys` features); `crates/droidless-testkit/src/{process,bundle,
transport}.rs`; `.github/workflows/ci.yml`; `lanekeep.json`, `lanekeep/rules/{test-naming,secret-fields,
approved-dependencies}.rule.ts`; `committed.toml`; the workspace `Cargo.toml`; `AGENTS.md`;
`docs/superpowers/program.md`.

Checked mechanically over the plan text:
- every test name (about 169) against lanekeep `test-naming` (shape, at most 90 characters, banned
  whole conditions): longest 81 characters; **21 fail** (finding 22);
- every commit subject (20 in M7a, 5 in M7b) through `committed --commit-file -`: all pass, the
  longest 62 characters;
- every error the plan writes out against golden rule 8 (`[stage] cause — fix`, one ` — `): six leave
  the fix as `…` (finding 23); the rest have exactly one;
- every option name against `cli_test.rs`'s forbidden words (`--kms-key`, `--accept-licenses`,
  `--upload-certificate`, `--version-code`, `--entry`, `--out`, `--bundle`): none forbidden;
- every `keytool`/`jarsigner` password option the plan names against the `:env` form: all have one
  (`-storepass:env`, `-keypass:env`, `-srcstorepass:env`, `-deststorepass:env`).

Checked against the owner's binding rules: no licence or terms accepted for the owner (D3, D33,
Task 8, Task 9, Task 18); no sign-in for the owner (Tasks 12, 18, 19); no test touches the real
macOS Keychain (every signing test uses `Home`'s memory store); no secret in argv (D17, D18, Tasks
1, 10, 13, 18), Windows included.

Not checked: anything that needs the network or another machine (section 7).

## 1. Pairs of tasks that share a file or an interface

| Pair | Shared | Agree? |
|---|---|---|
| 0 ↔ 14 | `crates/droidless-store/src/upload.rs`: 0.1 adds `OnPlay::Taken`, 14 adds `Expect` to `check_bundle` | Yes in substance; neither lists every caller (findings 9, 11) |
| 0 ↔ 15 | M5's `upload` flow: 0.1 changes `bundle_on_play`, 15 reuses the flow with `Expect::Signed` | Yes, if `would_send` maps `Taken` (finding 9) |
| 1 ↔ 3 | `ProcessHooks.{started, ended}` (1) wired to `cleanup::{watch_group, forget_group}` (3) in `Seams::real` | Yes; Task 1 leaves no-ops until Task 3 (L308) |
| 1 ↔ 8 | `Streams::Stderr`/`Inherited`, `stdin_bytes` for `sdkmanager` | Yes |
| 1 ↔ 10 | `Command::secret_env` carries the keystore passwords to `keytool`/`jarsigner` | Yes |
| 1 ↔ 13 | `secret_env`, `scrub`, `EnvPolicy::Tool` for Gradle | Only with custom names listed (finding 13) |
| 2 ↔ 6 | `Os`/`Arch`, `Dirs.cache`, `sdk.path`/`jdk.path` | `Os` duplicates `droidless_core::Os` (finding 15) |
| 2 ↔ 8, 9 | `versions::sdk_pins`, `Interaction::accept_licence` | Signature mismatches (finding 15); pins block tests (finding 2) |
| 3 ↔ 10 | `FileGuard`, `process_alive` used by `TempKeystore`, `sweep_stale` | Dependency not in the GC (finding 4); `remove_on_signal` not a `Result` (finding 5) |
| 4 ↔ 5 | `crates/droidless-artifact/src/zip.rs`: 4 adds entry attributes, 5 needs data and directory offsets | 5 does not list `zip.rs` (finding 8) |
| 4 ↔ 8 | `extract_zip` of the command-line tools zip | Yes, once `zip.rs`'s refusals are restaged (finding 7) |
| 5 ↔ 17 | `ApkInfo` for `inspect` | Yes |
| 6 ↔ 7, 8, 9, 13, 14 | `Sdk`, `Jdk`, `Places`, `check_local_properties` | Yes; `Places` collides by name with `droidless_agent::Places` in `context.rs` (note 25) |
| 6 ↔ 10 | `&Jdk` in `droidless-sign`'s signatures | Forces `sign → sdk → http` against the GC (finding 4) |
| 7 ↔ 9, 14 | `Needs` (compileSdk, build-tools, NDK) | Yes |
| 8 ↔ 9 | `fetch`, `tools_download`, `sdkmanager`, `Licences` | Yes; the fetch tests cannot pass with the real pins (finding 2) |
| 10 ↔ 11 | `create_key`, `import_key`, `certificate`, `write_keystore` | `keytool` refuses an empty pre-made keystore (finding 6) |
| 10 ↔ 15 | `resolve_upload_key`, `sign_bundle`, `TempKeystore` | Yes; presence-only `--dry-run` needs a lookup that does not exist (finding 17) |
| 11 ↔ 17 | presence without reading (`show`, `inspect`'s "read counter is 0") | Neither exists (finding 17) |
| 13 ↔ 14, 15, 16 | `BuildDir`, `StageName`, `Partial::finish`, `StageRecord` | `begin` leaves `<stage>/` so the second `finish` fails (finding 12) |
| 14 ↔ 15 ↔ 16 | `StageOutcome`, the stage functions | 16 calls `sign_stage`/`upload_stage`, which 15 never produces (finding 16) |
| 14 ↔ M7b | `BuildArgs` | Collides with `cli.rs:1138` (finding 10); M7b inherits the name |
| 15 ↔ M5 `upload` | `UploadArgs.file` optional; `registry_test`'s `"upload" => vec!["app.aab"]` row | Yes; the row still parses with a file |
| 18 ↔ 19 | the sample, the CI jobs, the acceptance criteria | 18's `sample` job conflicts with the no-licence rule (finding 1) |
| 2, 9 ↔ GC L130–133 | `accept_licence`, `--accept-licenses` in tests with fakes | The GC's wording forbids what the tests do (finding 3) |

## 2. Each task against itself

| Task | Agrees with itself? |
|---|---|
| 0 | Mostly. 0.1's Files omit `crates/droidless-store/src/upload.rs` and `upload_test.rs`, where `bundle_on_play` lives (finding 9). 0.3 is green on its first run (note 33). |
| 1 | Mostly. Four test names fail lanekeep (finding 22); "as M1's stream tests do" names tests that do not exist in `process_test.rs` (note 24); the `io::stderr` exception breaks golden rule 5 as written (finding 14). |
| 2 | No: `Os { Linux, MacOs, Windows }` beside the existing `droidless_core::Os`; `accept_licence(&self, asker: &dyn Asker, …)` names a trait core does not have; `sdk_pins() -> SdkPins` where `play_floors()` returns `Result`; "M5's `parse_refuses_an_unknown_key_when_one_is_added`" does not exist; Files miss three `Dirs` literals (finding 15). |
| 3 | No: `remove_on_signal(path) -> FileGuard` cannot be the `Err` of its own rule, and `droidless-sys` has no `droidless-core` to make a `[sign]` error (finding 5). |
| 4 | No: "Errors are `Stage::Sdk`", but `Archive::open` already refuses `..` and a leading `/` as `[check] … pass the .aab file` (exit 13), and `read` is capped at 16 MiB in memory while the rules stream (finding 7). |
| 5 | Mostly. Needs `zip.rs` offsets it does not list, a real X.509 fixture, and the fingerprint format of `Signer` (finding 8). |
| 6 | Yes. |
| 7 | Yes. |
| 8 | Yes, apart from the pins (finding 2). |
| 9 | No: its fetch tests need the real zip's SHA-256 (finding 2); the download target departs from the spec without saying so (finding 21); `setup` alone exits 0 where the spec stops with 11 (finding 19). |
| 10 | No: `&Jdk` and `cleanup::FileGuard` need crates the GC line forbids or omits (finding 4); `create`/`import` pre-make the file `keytool` refuses (finding 6). Three test names fail (finding 22). |
| 11 | Mostly. `show` never reads the value, with no API for it (finding 17); `create` and `export` are `Never` but may need the vault's passphrase (finding 18). |
| 12 | Yes. The pin has `enrollApp` and `rotateAppSigningKey` with D23's shapes. |
| 13 | No: `begin` removes `<stage>.partial` and later stages but not `<stage>/`, so `finish`'s `fs::rename` refuses on the second build (finding 12); the scrub test is vacuous with the default names (finding 13). |
| 14 | No: `BuildArgs` already exists (finding 10); `PrepareArgs` is used and never defined; `check_bundle` gains a parameter and its six store callers and the cli's `upload.rs` are not in Files (finding 11). |
| 15 | No: `SignArgs`, `sign_stage` and `upload_stage` returning `StageOutcome` are what Task 16 calls but are not produced; `commands/mod.rs` is missing from Files (finding 16). |
| 16 | Yes, once 15 produces its stage functions. |
| 17 | Mostly. The memory store's "read counter" does not exist (finding 17); `clean` without `--all` destroys without asking (note 31). |
| 18 | No: the `sample` job uses the runner's preinstalled SDK, whose licences someone other than the owner accepted, on the owner's repository (finding 1); "Both jobs join the `ci` aggregator's `needs`" (L943). |
| 19 | Yes. |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

Findings 1, 3, 4, 13, 14, 19, 20 and 21 below. In short: D33 against the no-licence rule; the
Global Constraint on licences against the plan's own fake-runner tests; `droidless-sign`'s
dependency line against Tasks 3 and 10; D14's scrub against what `child_env` already does; golden
rule 5 against Task 1's lanekeep exception; D40 against the spec's exit 11; D11 against the spec's
"no Linux arm64 build-tools"; Task 9's download target against the spec.

## 4. What a reviewer would treat as a defect

Findings 2, 5, 6, 12 and 22: tests that cannot pass (2), a signature that cannot carry its own error
(5), a file `keytool` refuses (6), a stage that cannot be built twice (12), and 21 test names lanekeep
rejects (22).

## 5. Spot-check of what the plan consumes from the code

Present and matching: every `fs` function in "What M1–M5 give" (`check_private`, `write_new_with`,
`rename` refusing an existing target, `remove_tree`, `remove`, `read_secret`, `write_new_private`);
`Command::{new, arg, env, env_policy, streams, scrub, timeout, stdin_secret}`; `ProcessHooks` and
`NONE`; every stage and exit code (Sdk 11, Build 12, Check 13, Sign 14, Upload 15, Prepare 19, Input
23); `store_or_rescue`; `Kind::for_name` (`DROIDLESS_UPLOAD_KEYSTORE` → `UploadKey`, a name with
`PASSWORD` → `Password`); `Metadata`; `codes_on_play`/`next_code`; `Play::{read, change, call}`;
`Ui::{result, message}`; `Home`'s `with_play`, `edit`, `answer`, `empty`, `calls`, `run_seams`;
`ScriptedProcessRunner::{new, then, ran, killed}`; `BundleFixture`; `pkcs7_with_certificate`;
`MAX_VERSION_CODE`; `UploadArgs` and `upload`'s JSON keys; `ZipAlignment`, `PageSize`; `Signer`;
the generated `appsigning` calls.

Missing or different: `droidless_core::Os` already exists as `{Linux, Macos, Windows}`; no `Asker`
in core (`Interaction::confirm(&self, question, input: &mut dyn BufRead, messages)`); `versions` is
private with `play_floors() -> Result<PlayFloors>` and a private `KEYS`, not `versions::{floors, KEYS}`;
`cli.rs:1138` `BuildArgs` (for `builds show`); `Resolver` has no presence-only lookup and
`MemoryStore` no read counter; `zip.rs`'s `Entry` has no external attributes or made-by and its
offsets are private; `fake_certificate` is a bare DER `SEQUENCE`, not an X.509 certificate;
`Seams::real` sets hooks under `cfg(unix)` only; `Home` has no runner field (`seams()` makes a fresh
`ScriptedProcessRunner`); `home_test.rs` sets no `XDG_CACHE_HOME`; no "test binary as a child of
itself" stream test in `process_test.rs` (only `crates/droidless-sys/src/unix_test.rs`).

## 6. Notes

Findings 23–38.

## 7. Steps this environment cannot supply

- **E1.** The NDK, AGP and Gradle versions to pin in `versions.env` (D35): needs the network.
- **E2.** The `ubuntu-24.04` image's Android SDK contents (D33): needs GitHub's software list.
- **E3.** Whether `dl.google.com` redirects (the transport follows none) and the real zips' SHA-256.
- **E4.** Windows behaviour of `SetConsoleCtrlHandler` and `DeleteFileW` against a file `jarsigner`
  holds open: GitHub's Windows runner only (the MSVC precedent in `program.md`).
- **E5.** Any real `sdkmanager`, `setup --download` or SDK licence: only the owner, on their machine.
- **E6.** The owner's answer to finding 1.

## Proposed rulings

Severity counts: **2 blocking, 20 should fix, 16 notes.**

1. **Blocking.** D33 and Task 18's `sample` job (plan L90, L936–943; spec L62, L599–601, L692)
   against the rule that only the owner accepts the Android SDK licence. The plan's own D3 says that
   using the SDK accepts its agreement, so a CI job that builds with the image's preinstalled SDK
   uses it under a licence someone else accepted, on the owner's repository and in the owner's name.
   The MSVC precedent in `program.md` ("Waiting on the owner") suggests runners may be acceptable,
   but only the owner can say so. Also: D33 ("pin to what the image has") and D34 (compileSdk 36)
   can disagree; L940's throwaway `keytool -genkeypair` must take its password by `-storepass:env`.
   **Ruling:** write the job, gated `if: vars.DROIDLESS_CI_ANDROID_SDK == 'accepted'`, and leave it
   out of the `ci` aggregator's `needs` (a skipped job fails the aggregator, `ci.yml` L156–167); add
   the question to "Waiting on the owner"; acceptance criterion E5 builds the sample on the owner's
   own SDK. **Cost if wrong:** the spec's "builds one sample Gradle project" in CI waits for one
   answer.
2. **Blocking.** Task 9's `setup_download_asks_then_fetches_and_installs_when_the_user_types_y`
   (L617) and every test that reaches `fetch` (L562): `fetch` checks the pinned SHA-256 of Google's
   zip, and a scripted transport cannot produce those bytes. **Ruling:** `Seams` gains `sdk_pins`
   (real: `versions::sdk_pins()?`; `Home`: pins whose hash matches a small testkit zip). **Cost:** one
   seam field.
3. **Should fix.** GC L130–133 ("no agent, test, fixture or CI step runs `setup --download`, passes
   `--accept-licenses`, runs `sdkmanager`") against Tasks 2, 8 and 9, whose tests do all three with a
   scripted runner and fake trees (M7b's GC likewise). **Ruling:** reword to "against a real SDK,
   Google's servers or a real `sdkmanager`". **Cost:** wording.
4. **Should fix.** `droidless-sign`'s dependencies (GC L127–129) against Task 10 (L643–648 take
   `&Jdk` from `droidless-sdk`, which depends on `http`) and Task 3 (`FileGuard`, `process_alive` in
   `droidless-sys`). **Ruling:** `droidless-sign` takes `java_home: &Path` (or its own small `Tools`
   struct); the GC line adds `sys`. **Cost:** one parameter type.
5. **Should fix.** Task 3 (L382, L391): `remove_on_signal(path) -> FileGuard` cannot be the
   promised `Err`, and `droidless-sys` has no `droidless-core`. **Ruling:** `-> io::Result<FileGuard>`,
   mapped to `[sign] … — report this as a bug` by `droidless-sign`; `watch_group` ignores a pid ≤ 1.
   **Cost:** none.
6. **Should fix.** D18 (L75) has `create`/`import` write the keystore with `fs::write_new_private`
   first, but `keytool -genkeypair`/`-importkeystore` refuse an existing empty file ("Keystore file
   exists, but is empty"). **Ruling:** for `create`/`import`, reserve a fresh name in the 0700
   directory, register the guard, let `keytool` create it, then read it back with `fs::read_secret`;
   `sign`/`export` keep D18. **Cost:** none.
7. **Should fix.** Task 4 (L404–437, D31 L88) against `crates/droidless-artifact/src/zip.rs`:
   `Archive::open` already refuses `..` and a leading `/` as `[check] <path> is not a readable
   bundle … pass the .aab file` (exit 13), not `[sdk]` (11); `Entry` has no external attributes or
   made-by; `read` holds an entry in memory, capped at 16 MiB. **Ruling:** `Archive` takes the
   refusal's stage, noun and fix (or `extract_zip` restages and rewords); `Entry` gains `made_by` and
   `external`; add a streaming `copy_entry`. **Cost:** about 40 lines.
8. **Should fix.** Task 5 (L438–476): its Files omit `zip.rs`, whose stored entries' data offsets and
   central-directory offset (for the APK Signing Block) are private; the X.509 parse needs a
   real-shaped certificate builder in testkit (`fake_certificate` is a bare `SEQUENCE`); the
   `Certificate.sha256` format must equal `Signer`'s (upper-case, colon-separated). **Ruling:** add
   `zip.rs` and `crates/droidless-testkit/src/bundle.rs` to Files and state the format. **Cost:** none.
9. **Should fix.** Task 0.1 (L250–256): Files omit `crates/droidless-store/src/upload.rs` and
   `upload_test.rs`, where `bundle_on_play`, `would_send` and an `Inputs` literal live; `would_send`
   must map `Taken` to the `[check] … other contents` error or `upload --dry-run` regresses.
   **Ruling:** add both files and the mapping; the exit-21 test goes in the cli's `release_test.rs`.
   **Cost:** none.
10. **Should fix.** Task 14 (L802): `BuildArgs` already exists at `cli.rs:1138` (`builds show`);
    `PrepareArgs` (L805) is never defined. **Ruling:** name it `BuildStageArgs` (M7b follows) and
    define `PrepareArgs`. **Cost:** a rename.
11. **Should fix.** Task 14 (L793, L801) changes `check_bundle`'s signature, but its Files omit the
    cli's `commands/upload.rs` and the store's `upload_test.rs` (six calls). **Ruling:** add them;
    existing calls pass `Expect::Signed`. **Cost:** none.
12. **Should fix.** Task 13 (L747–748): `begin` removes `<stage>.partial` and later stages but not
    `<stage>/`, so `Partial::finish`'s `fs::rename` refuses the existing target on the second build;
    Task 14's `build_is_exit_12_when_gradle_fails` (L827) expects no `build/` left. **Ruling:**
    `begin` removes `<stage>`, `<stage>.partial` and every later stage. **Cost:** none.
13. **Should fix.** D14 (L71) and Task 13 (L763, L782): `EnvPolicy::Tool` already strips every
    `DROIDLESS_*` name, and `scrub` only removes a name and its `_FILE` twin, so a test with the
    default names proves nothing. **Ruling:** `scrub` lists the project's `signing.uploadKey` name and
    `<name>_PASSWORD`; the test uses a custom name (`MY_KEY`) and asserts through `child_env`, as must
    `build_never_passes_the_api_credential_or_upload_key_to_gradle`. **Cost:** none.
14. **Should fix.** Golden rule 5 ("the standard streams open only in `main`") against Task 1's
    lanekeep exception for `*io::stderr` in `process.rs` (L279). **Ruling:** amend AGENTS.md rule 5 in
    Task 1 to name `process.rs` (a child's streams), or pass a `fn() -> Stdio` from `main`. **Cost:**
    one line.
15. **Should fix.** Task 2 (L324–359) against core. **Ruling:** use the existing
    `droidless_core::Os::{Linux, Macos, Windows}` and add only `Arch`; `accept_licence` takes
    `input: &mut dyn BufRead, messages: &Messages` like `confirm`; `sdk_pins() -> Result<SdkPins>`;
    the M5 test is `parse_names_the_line_when_a_key_is_unknown_or_repeated`; Files add the `Dirs`
    literals in `crates/droidless-secrets/src/{choice_test,rescue_test}.rs` and
    `crates/droidless-vault/src/store_test.rs`; the `--json` refusal lives in `context`, not core.
    **Cost:** none.
16. **Should fix.** Task 15 (L842–871) produces no `SignArgs`, `sign_stage` or `upload_stage`
    returning `StageOutcome`, which Task 16 calls; Tasks 12 and 15 omit `commands/mod.rs`.
    **Ruling:** Task 15 produces all three; add `commands/mod.rs` to both. **Cost:** none.
17. **Should fix.** Presence without reading: Task 15's `sign --dry-run` (L852), Task 11's `show`,
    Task 17's "read counter is 0". `Resolver` has only `resolve` (reads the value); `MemoryStore`
    counts nothing. **Ruling:** Task 11 adds `Resolver::locate` (environment names, then the store's
    list) and `MemoryStore::gets()`. **Cost:** two small functions.
18. **Should fix.** Task 11 (L685–686): `signing upload-key create` (puts into the store) and
    `export` (reads the keystore) are `Never`, so a locked vault fails with "[run] … registered as
    never prompting — report this as a bug" (`context_test.rs:261`); precedent: `auth service-account
    import` and `secrets export` are `MayAsk`. **Ruling:** `MayAsk` for both. **Cost:** none.
19. **Should fix.** D40 (L97, `setup` alone exits 0 whatever it finds) against the spec (L606: a
    `local.properties` naming another SDK, "`setup` and `build` say so and stop (stage `sdk`, exit
    11)") and D8. **Ruling:** the spec wins for that case; everything else stays a report. **Cost:**
    one test.
20. **Should fix.** D11 (L68) refuses only Windows, but Google ships no Linux arm64 build-tools
    (spec L623) and the test matrix includes `ubuntu-24.04-arm`. **Ruling:** native builds and
    `--download` on Linux aarch64 are `[sdk] … — use --docker, or build on x86_64 or macOS` (11).
    **Cost:** one branch and one test.
21. **Should fix.** Task 9 (L600–601): the download target is "`--sdk`, else the SDK D7 finds, else
    `<data>/sdk`", while the spec (L599) says "droidless's own directory when none is given". Writing
    into an `ANDROID_HOME` the user did not name departs from it unannounced. **Ruling:** name the
    departure in the Decisions table, and licence gate (a) names the target directory. **Cost:**
    wording.
22. **Should fix.** 21 M7a test names fail lanekeep `test-naming`. Banned conditions (13):
    `stderr_streams_send_child_stdout_to_stderr_when_run`, `secret_env_is_set_in_the_child_when_run`,
    `debug_names_secret_env_without_its_value_when_formatted`, `run_accepts_stderr_streams_when_checked`,
    `spawn_refuses_stderr_streams_when_checked`, `sdkmanager_passes_sdk_root_and_packages_when_built`,
    `create_key_passes_the_password_by_env_and_never_in_argv_when_run`,
    `import_key_passes_src_and_dest_passwords_by_env_when_run`,
    `bundle_task_capitalises_the_variant_when_built`,
    `gradle_command_sets_both_sdk_variables_and_java_home_when_built`,
    `gradle_command_scrubs_the_upload_key_names_when_built`,
    `sign_puts_no_password_in_any_argument_when_run`,
    `clean_removes_the_build_directory_without_asking_when_run`. No `_when_` (8):
    `sign_bundle_refuses_a_signed_input_without_running_jarsigner`,
    `write_keystore_makes_a_0600_file_that_drop_removes`,
    `sweep_stale_removes_files_of_dead_pids_and_keeps_live_ones`,
    `create_refuses_an_existing_entry_without_running_keytool`, `export_refuses_an_existing_out_file`,
    `finish_renames_partial_and_writes_stage_json`,
    `init_script_escapes_quotes_and_backslashes_in_the_name`,
    `build_never_passes_the_api_credential_or_upload_key_to_gradle`. **Ruling:** the implementer
    renames each to a real condition (e.g. `…_when_the_command_has_a_secret_env`); M7b's six likewise.
    **Cost:** none.
23. **Note.** Six errors leave the fix as `…` (L67 JDK too old, L69 control character, L70 Gradle
    wrote k bundles, L83 `--from` after `--to`, L350 `sdk.path` not absolute, L656 signed already);
    the implementer writes one each, checked by `error_test.rs`.
24. **Note.** Task 1 (L311–313) cites "M1's stream tests" running the test binary as a child of
    itself; `process_test.rs` has none (only `crates/droidless-sys/src/unix_test.rs`). Write the
    helper in Task 1. `inherited_children_keep_the_terminal_group_when_spawned` should exercise `run`,
    the path `sdkmanager` takes.
25. **Note.** New crates are `members` by the `crates/*` glob already; what each needs is a path
    entry in `[workspace.dependencies]` with a comment (L481, L631, L737). `StageName` deriving
    `clap::ValueEnum` (L742) brings `clap` into `droidless-build`; the GC's dependency lines are a
    ceiling (`machete`). `droidless_sdk::Places` collides with `context.rs`'s `places()` returning
    `droidless_agent::Places`: import one under an alias.
26. **Note.** Task 3's handler: registration must write the `CString` slot before publishing it with
    a release store, and the handler read with acquire, or it may see a half-written path. Windows
    has no process groups: the console handler kills no child.
27. **Note.** Windows: `DeleteFileW` may fail while `jarsigner` holds the keystore open; E8's kill
    test is macOS only. Leave to E4.
28. **Note.** D18's fallback to `<state>/sign` when there is no runtime directory narrows the spec's
    "0600 file in the runtime directory" (L578); say so in D18.
29. **Note.** `main`'s buffered stdin may hold typed-ahead bytes that an inherited `sdkmanager` then
    misses; harmless (the user retypes), worth a sentence in `docs/setup.md`.
30. **Note.** The transport follows no redirect (E3); a `.partial` left in `<cache>` must be removed
    before the rename, as `fs::rename` refuses an existing target.
31. **Note.** `clean` without `--all` removes `.droidless/build/` without asking, against the
    roadmap's "a confirmation if it destroys anything" (L25). Build output is regenerated by
    `build`; keep it, and say so in `docs/build.md`.
32. **Note.** Task 17's `sweep_stale` on `clean --all`: say which directory it sweeps (the keystore
    directory of D18).
33. **Note.** `Home` has no runner field; Task 9 on needs `Home::with_runner` or `run_seams`
    (which exists). Task 0.3's test is green on its first run, which is expected for a guard test.
34. **Note.** `setup --download --json` with nothing to install: say whether it is exit 0 with an
    empty list. `find_output` may see a stale bundle from an earlier Gradle run, and a module with a
    custom `projectDir`; D13's `verify_built` catches the first.
35. **Note.** `secret_env` values are copied into std's `Command` (not zeroized), and a child's
    environment is readable by the same user on every system, Windows included; both are as the spec
    allows (L538).
36. **Note.** `PageSize.zip` describes the bundle's alignment and cannot express per-entry APK
    offsets; Task 5's `ApkInfo` needs its own field.
37. **Note.** `sign`, `run` and `build` are `Never` (L793, L846, L875), following M5's `upload`;
    they read a secret only from the environment or an unlocked store.
38. **Note.** M7b's interfaces: the sign container needs `sigalg` on the host, so M7a should expose
    `fn sigalg(&KeyAlgorithm)` and keep `keyAlgorithm` in the store metadata (D20 does); M7b's
    `check_local_properties` for Docker refuses any `sdk.dir`, unlike M7a's; the `BuildArgs` rename
    carries over; M7b has six failing test names and the same GC wording as finding 3; its
    `setup --docker --download` tests have finding 2's pin problem; "M7a's real-JDK test helper" is
    not defined in M7a.
