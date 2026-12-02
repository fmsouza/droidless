# M7a final fix wave re-review (fbbdb79..5b7fe12)

Branch `m7/build-sign`, 13 commits and 29 files. Inputs:

- The final review: `docs/superpowers/ledgers/m7a-build-sign-final-review.md`.
- The fixer's report: `.superpowers/sdd/2026-12-01-m7a-build-sign/final-fix-report.md`. That
  directory is not committed.
- The review package: `review-fbbdb79..5b7fe12.diff`, in the same directory.

The controller's rulings for this wave:

- I1: `build`, `sign` and `run` become `MayAsk`.
- M19-1: the limit stays at 1 GiB, and the docs follow the code.
- New Minor 3 and `upload`'s `Never` registration stay open. The controller rules on them.

I read the whole diff. I also read the code around it:

- `BuildDir` and every caller of it (`check`, `sign`, `upload`, `prepare`, `build`, `clean`,
  `inspect`), and `fs::remove_tree`.
- Every `run_tool` caller in `droidless-sign`, and the start, timeout and stream errors in
  `process.rs`.
- The whole Unix signal handler.
- `resolve_upload_key`'s old and new code, D17–D22 of the plan, `signing.rs` `keep`,
  `secrets import`, and the docs that send users to it.
- `inspect`'s no-file path, and every question in the stage commands. There are none.

I ran no tests, because the fixer's gate run (nextest 2250 passed, clippy, rustdoc, lanekeep) and
the diff answered every doubt. The new Important finding below comes from the fixer's own test
fixture, so it needs no extra run.

## Finding verdicts

- **I1, a locked vault gives the bug message in `build`, `sign` and `run`.** ADDRESSED.
  - `crates/droidless-cli/src/registry.rs` registers the three as `MayAsk`. `registry_test.rs`
    pins `build`, `sign` and `run` as `MayAsk`, and `prepare` and `check` as `Never`.
  - Covering tests:
    - `sign_asks_the_vault_passphrase_once_when_the_key_is_in_a_locked_vault`: exit 0, one
      question, the bundle signed.
    - `sign_is_exit_23_and_runs_nothing_when_the_vault_is_locked_under_no_input`: `[input]`, no
      question, no tool run.
    - `run_asks_the_vault_passphrase_once_when_from_is_sign_and_the_vault_is_locked`.
  - None of the six stage commands asks any other question. I grepped for `confirm`, `ask` and
    `accept_licence`. So `MayAsk` opens only the vault's passphrase.
  - `inspect` stays `Never`, and it still reads no value and asks nothing:
    - Its no-file path only uses `Resolver::locate`, for the key and for `<key>_PASSWORD`
      (`inspect.rs:178-186`).
    - `require_sdk` and `require_jdk` ask nothing.
    - `inspect_finds_the_key_without_asking_when_it_is_in_a_locked_vault` would fail with exit 2
      if a value were read.
  - Still open, as ruled: `upload` and the M3–M5 API commands are `Never`.
- **I2, a symlinked `.droidless` or `.droidless/build`.** ADDRESSED.
  - `BuildDir::refuse_links` (`crates/droidless-build/src/stages.rs:153`) runs first in `begin`,
    `bundle`, `record`, `input` (through `record`), `complete` and the now fallible `root()`
    (`:146`).
  - Every caller goes through one of these before it removes or writes anything. `clean.rs:24`
    calls `root()?` before the dry-run branch and before the removals. `check`, `sign` and
    `upload` read through `input`, `complete` or `bundle` before `begin`. `prepare` and `build`
    call `begin`.
  - Symlinks deeper in the path:
    - Under `.droidless/build`, a symlinked `<stage>` or `<stage>.partial` is the last component
      of `remove_tree`. `std::fs::remove_dir_all` unlinks that link and does not follow it. The
      new `.partial` is then made fresh.
    - The components above the project are the user's own, not the repository's.
  - `clean --all`: `dirs.cache` comes only from `XDG_CACHE_HOME` or `LOCALAPPDATA`
    (`droidless-core/src/dirs.rs`), never from the project. A symlinked cache directory is
    unlinked, not followed.
  - Races: the check and the removal are two calls, so a process writing the project at the same
    moment could swap a directory in between. That needs a program running as the user, and
    `security.md` places such a program outside what droidless defends against. I do not count it
    as a gap.
  - `fs::is_symlink` uses `symlink_metadata`, so a dangling link counts. On Windows std's
    `is_symlink` is also true for junctions, as the rustdoc says.
  - Each test plants a `precious` file outside the project and checks that it survives. All of
    them, and their helpers, are `#[cfg(unix)]`.
- **I3, the redaction reveals the password.** ADDRESSED.
  - `failed` (`crates/droidless-sign/src/lib.rs`) no longer substitutes. When a password could
    show, it withholds all of the output. `could_show` (`:123`) is true for a non-empty password
    shorter than 16 bytes, or one whose bytes appear in stdout + `\n` + stderr.
  - It matches the raw bytes, before `from_utf8_lossy` and `quoted`, so neither truncation nor
    escaping hides a match.
  - Every `run_tool` caller passes every password it gave the child:
    - `create_key`: the new password.
    - `import_key`: the source store and key passwords and the new password.
    - `only_alias` and `export`: the store password.
    - `sign_bundle`: the store and key passwords, for the verify step too.
  - The other error paths carry no password:
    - `start_error` holds the program path and the OS reason.
    - The timeout error holds the program name.
    - The stream refusals hold the program name.
    - `only_alias` and `export` quote only aliases from output that succeeded.
    - Passwords reach the child only through `secret_env`.
  - Residual risk, which I accept:
    - A password of 16 bytes or more of which only a part appears in the output (a path part, for
      example) is quoted with that part.
    - A non-UTF-8 password reaches the tool lossily (M1-4), so an echo of it would not match the
      raw bytes. Tools do not echo passwords.
    - Both are beyond the review's own suggested direction.
- **M3-2, PID 1 drops the re-raise.** ADDRESSED.
  - After `sigaction(SIG_DFL)` and `raise`, the handler builds a set holding only `signal` and
    calls `pthread_sigmask(SIG_UNBLOCK)` (`crates/droidless-sys/src/cleanup/unix.rs:80`). It then
    calls `_exit(128 + signal)` (`:85`).
  - Every call is in POSIX's async-signal-safe list: `sigemptyset`, `sigaddset`,
    `pthread_sigmask`, `_exit`, as well as `unlink`, `kill`, `sigaction` and `raise`. There is no
    allocation and no lock. The SAFETY comments are accurate: `pthread_sigmask` only reads the
    set, and POSIX delivers a pending unblocked signal before it returns.
  - `_exit` is reached only when the raised signal was dropped:
    - `raise` targets the calling thread, and the signal stays pending there because the handler
      blocks it.
    - Unblocking it under `SIG_DFL` ends the process with SIGINT, SIGTERM or SIGHUP, whose
      default action is to terminate.
    - The process continues only if the kernel discarded the signal at send time. That happens
      to a namespace's init whose action is `SIG_DFL`.
    - Other SIGNALS pending at the same time stay blocked by `sa_mask`.
  - The existing `cleanup_test` tests assert death by signal on the host, so they would catch an
    `_exit` on a normal process. No test runs droidless as PID 1, and the report explains why.
- **M3-3, `FileGuard` needs `#[must_use]`.** ADDRESSED. The attribute is at `cleanup.rs:80`.
  The only non-test caller binds the guard (`keystore.rs:148`). The fixer's probe showed the
  warning. There is no compile-fail harness.
- **M11-9, the key password variable and a stored key.** ADDRESSED. The fixer took the wider
  direction:
  - `key.rs:58-73` ignores `DROIDLESS_UPLOAD_KEY_PASSWORD(_FILE)` when the keystore's source is
    `Source::Store`.
  - The environment form CI uses still works. When the keystore comes from the environment or a
    `_FILE`, the variable is read:
    `resolve_upload_key_takes_the_key_password_variable_when_the_keystore_is_in_the_env` and the
    existing `_FILE` test.
  - A key that `signing upload-key create` or `import` stored has one password (D22), so it is
    unaffected.
  - **But see N1:** a keystore stored with `secrets import` regresses.
- **M17-5, `inspect`'s JSON error has no fix.** ADDRESSED. `inspect.rs` `to_json` adds
  `report this as a bug`. `to_json_is_a_run_error_with_one_fix_when_the_value_cannot_be_shown`
  checks it with a map whose keys are not strings.
- **M19-1, the 1 GiB limit.** ADDRESSED in the docs. `docs/setup.md:220` says 1 GiB unpacked,
  which matches `install.rs:22` `max_total: 1 << 30`. No other doc says 2 GiB.
  - Still for the controller: the plan's D31
    (`docs/superpowers/plans/2026-12-01-m7a-build-sign.md:88`) still says `2 GiB`. Record a
    ledger ruling that amends it.
- **M19-5, the sweep claim.** ADDRESSED.
  - The new `security.md` and `signing.md` text matches the code:
    - `create` (`signing.rs:57`) and `import` (`:97`) sweep before their dry-run branch.
    - `exported_with` (`:524`) sweeps. It serves `export` and `enroll`'s
      `stored_upload_certificate`.
    - `sign_stage` sweeps first.
    - `clean` sweeps last, and not under `--dry-run`.
    - `show` and `rotate` do not sweep.
  - Nit: `enroll` exports whenever `locate` finds the key, in the environment too, not only for a
    "stored" key. This is harmless.
- **New Minor 1, a tool that cannot start exits 2.** ADDRESSED.
  - `build.rs:219-229` restages a `Run` error from Gradle's `runner.run` to `[build]` with the
    `chmod +x gradlew` fix. Gradle's command has no timeout, so every `Run` error there is a
    `start_error`.
  - `run_sdkmanager` restages `Run` to `Sdk`.
  - Tests: `build_is_exit_12_naming_chmod_when_gradlew_cannot_be_started` (unix) and
    `run_sdkmanager_is_exit_11_when_it_cannot_be_started`.
- **New Minor 2, `run` on Linux arm64.** ADDRESSED.
  - `run.rs:45` refuses Windows first, whatever the range. `run.rs:50-55` refuses Linux arm64
    only when the parsed range holds `prepare` or `build`. Both happen before anything is read.
  - Tests: `run_signs_when_from_is_sign_and_the_platform_is_linux_arm64`, and
    `run_is_exit_11_before_reading_anything_when_it_builds_on_linux_arm64`, which uses
    unparsable YAML to prove nothing is read.
  - The fixer took D11's text as the intent. The controller may confirm it.
- **New Minor 3, a custom `signing.uploadKey` name reaches other tools.** OPEN, left for the
  controller's ruling as agreed.
- **New Minor 4, `fs::copy` names `play/`.** ADDRESSED. `fs.rs` `copy` has its own refusal text:
  `name the file itself; droidless does not copy through a link`.
  `copy_is_a_config_error_not_naming_play_when_the_source_is_a_symlink` (unix) covers it. `walk`
  keeps `linked`.
- **New Minor 5, AGENTS.md lists the crates twice.** ADDRESSED. The three duplicate rows are gone,
  and "installing SDK packages" is folded into the first SDK row.

## New breakage in the fix diff

### N1 (Important): a JKS stored with `secrets import` can no longer be signed when its key password differs

- **Where:** `crates/droidless-sign/src/key.rs:58,66`. `stored_keystore` is keyed on
  `Source::Store` alone.
- **Scenario:**
  1. A user follows `docs/secrets.md:14` and `:56`
     (`droidless secrets import DROIDLESS_UPLOAD_KEYSTORE --file upload.jks`), or the
     `upload-key` area of `provision`, whose manual step is `droidless secrets import`
     (`docs/provision.md:30,87`).
  2. Their JKS has a key password that differs from its store password. Android Studio's wizard
     asks for the two separately.
  3. The entry holds the raw JKS bytes, with kind `UploadKey` from `Kind::for_name` and no
     fields.
  4. At `fbbdb79` they set `DROIDLESS_UPLOAD_KEY_PASSWORD` and `sign` worked. Now the variable is
     ignored, so no path gives the key password at all. `jarsigner` fails with exit 14 and
     `check signing.alias and the upload key's passwords` (`jarsigner.rs:130`), which does not
     point to the way out, `signing upload-key import`.
- **Evidence:** the fixer's own test fixture,
  `resolve_upload_key_ignores_the_key_password_variable_when_the_keystore_is_stored`
  (`key_test.rs:173`), is exactly this entry: kind `UploadKey`, empty fields. It asserts that
  `key_password` is `None`.
- **Why it matters:** the fix trades one failure for another. M11-9's failure was a stale variable
  breaking a droidless-made key. The new one breaks a documented setup with no workaround named.
- **Fix direction:** ignore the variable only for a key that droidless itself stored.
  - `signing.rs` `keep` (`:656-670`) writes `certificateSha256`, `keyAlgorithm` and `notAfter`.
    `secrets import` writes none of them unless the user passes `--field`.
  - So: ignore the variable when the source is `Store` and the entry carries `certificateSha256`,
    and apply it otherwise. Add a test for a stored entry with no fields plus the variable.
  - Alternatively, or as well, point `secrets.md` and `provision`'s manual step at
    `signing upload-key import` for an upload key.

### N2 (Minor): `docs/build.md`'s exit-code table still gives 23 to `clean --all` only

`docs/build.md:462` says `` `input`: `clean --all` must ask and cannot. `` The new paragraph at
`docs/build.md:245-248` says that `build`, `sign` and `run` exit 23 for a locked vault under
`--no-input`. The table row should say so too.

### N3 (Minor): the symlink paragraph overstates `inspect`

`docs/build.md:62` says every stage, `clean` and `inspect` "refuse before they remove or read
anything". `inspect` reads `droidless.yml`, the SDK and the JDK, and runs `java -version`, before
`complete()` refuses. Say "before they remove or read anything under `.droidless`".

### Windows gating

Every new test that makes a symlink is `#[cfg(unix)]`, along with its helper:

- `stages_test.rs` `outer_with_precious` and its three tests.
- `clean_test.rs` `beside_precious` and its two tests.
- The `fs_test.rs` symlink tests.

`build_is_exit_12_naming_chmod…` is unix-only, like the other tests that run Gradle. No import
was added for the gated tests only. `PathBuf` and `Stage` are used elsewhere in their files, so
Windows gets no unused-import warning.

The ungated new tests use only what other ungated tests in the same files already use: the `run`
tests with the `Home` seams on Linux x86-64, `with_tools`, `fake_jdk`, `vault`, and the keytool
fixtures.

## Out-of-scope observations

- **The repository can supply a "checked" bundle.**
  - `.droidless/.gitignore` is written only by droidless. A repository can therefore commit real
    `.droidless/build/check/{stage.json,app.aab}`, with a consistent SHA-256.
  - `sign`, or `run --from sign`, then signs that bundle with the user's upload key, and `upload`
    sends it. This is not a symlink, so I2's check does not apply.
  - This is low likelihood: a user signs their own repository. Worth a thought for M7b's CI path,
    for example refusing a stage directory that git tracks.
- The finding the controller already holds: `upload` and the M3–M5 API commands registered
  `Never` still show the "registered as never prompting" bug message with a locked vault.

## Verdict

**Fix round:** every finding the fixer reports as fixed is addressed (I1, I2, I3, M3-2, M3-3,
M11-9, M17-5, M19-1, M19-5, new Minors 1, 2, 4 and 5). New Minor 3 stays open by agreement.

The round is not clean: the M11-9 fix introduces one new Important regression, **N1**. Fix N1
before merge. N2 and N3 are docs Minors. The controller also still owns the D31 ledger ruling,
the `upload` `Never` registration and new Minor 3.

## Round 2 (5b7fe12..489d9dd)

Read the two commits' diff, `resolve_upload_key`, `Resolver::resolve` and `resolve_outside_store`
(`droidless-secrets/src/resolve.rs`), `keep` (`signing.rs:656`), and `failed` in
`droidless-sign/src/lib.rs`. I ran no tests: the diff answered every doubt.

### Finding verdicts

- **N1, a raw stored JKS cannot sign with its own key password.** ADDRESSED.
  - Gate: `made_by_droidless` (`key.rs:62-66`) is true only for `Source::Store` and an entry whose
    fields hold `certificateSha256`. `Resolver::resolve` returns `entry: Some` for every store hit
    (`resolve.rs:129-132`) and `None` for the env and file forms (`:86`, `:191`), so no path
    reaches the gate with a missing entry on a store source.
  - Paths:
    - Stored with the field: the variable is ignored, `key_password` is `None`.
    - Stored without it (`secrets import`): the variable is read through `resolve_outside_store`.
    - Environment and `_FILE`: the gate is false, the variable is read as before.
  - `keep` (`signing.rs:656-670`) writes the field for both `create` and `import`.
  - Edge, not a finding: a user who passes `--field certificateSha256=…` to `secrets import`
    trips the gate. No one has a reason to.
- **M11-9 stays fixed.** ADDRESSED. A droidless-made key always carries the field, so a stray
  `DROIDLESS_UPLOAD_KEY_PASSWORD` does not reach it. The test
  `resolve_upload_key_ignores_the_key_password_variable_when_droidless_stored_the_key`
  (`key_test.rs:173`) uses an entry shaped like `keep`'s and asserts `None`.
- **Jarsigner error, one " — ".** ADDRESSED. The new fix text (`jarsigner.rs:~133`) holds no
  " — " and uses parentheses and a comma. `failed` adds the single separator through `with_fix`.
  `sign_bundle_names_upload_key_import_in_its_one_fix_when_jarsigner_refuses_the_key` asserts
  `matches(" — ").count() == 1` on the whole error and that the text names
  `droidless signing upload-key import`.
- **Tests prove the behaviour.** ADDRESSED.
  - `resolve_upload_key_takes_the_key_password_variable_when_a_raw_keystore_is_stored` covers the
    raw entry.
  - The new `sign` test stores a raw JKS with no fields, sets the variable, and asserts that
    `DROIDLESS_JARSIGNER_KEYPASS` reaches `jarsigner`.
  - The env-form test stays. The fixer's red runs match the diff.
- **N2, exit-23 row.** ADDRESSED. `docs/build.md:462` now names `build`, `sign` and `run` with a
  locked vault that cannot ask.
- **N3, `inspect` overstated.** ADDRESSED. `docs/build.md:62` now says "remove or read anything
  under `.droidless`". `docs/signing.md:40` matches the code.

### New breakage in the fix diff

None.

### Out of scope

None new. The round-1 items stay with the controller: the D31 ledger ruling, `upload`'s `Never`
registration, new Minor 3, and the repository-supplied "checked" bundle note.

### Verdict

**Fix round:** all findings addressed, no new Critical or Important breakage.
