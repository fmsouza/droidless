# M7a (build and sign): final whole-branch review

Range `3557e80..fbbdb79` on `m7/build-sign` (53 commits, plan Tasks 0–19). Plan:
`docs/superpowers/plans/2026-12-01-m7a-build-sign.md` (Decisions D1–D40, Global Constraints, Review
Focus). Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Ledger:
`docs/superpowers/ledgers/m7a-build-sign.md`; pre-flight: `m7a-build-sign-preflight.md`.

Reviewed in passes, by area, with `git diff 3557e80..fbbdb79 -- <path>` and the files at HEAD:
`droidless-build` (stages, init script, Gradle command), the cli stage commands (`prepare`, `build`,
`check`, `sign`, `upload`, `run`, `inspect`, `clean`, `setup`, `signing`), `droidless-sign`
(keystore, key resolution, keytool, jarsigner), `droidless-sys` cleanup (Unix and Windows),
`droidless-sdk` (install, build host, local.properties), `droidless-artifact` extraction and the
streaming ZIP copy, core (`process.rs`, `interaction.rs`, `fs.rs`), the resolver, the registry, CI,
`versions.env`, AGENTS.md and the user docs (`setup.md`, `build.md`, `signing.md`, `security.md`).
Task bodies were not re-read except where a finding needed one. A scripted scan of every changed
non-test `.rs` file listed each `Error::new` without `.with_fix`; only `inspect.rs:48` is new (the
others are pre-existing `output.rs` lines and `io::Error`s in `droidless-sys`).

Run locally (macOS arm64): `cargo nextest run -p droidless-build -p droidless-sign -p droidless-sdk
-p droidless-sys` — 155 passed, 2 skipped. Finding I1 was confirmed with a throwaway test in a
scratch worktree (removed afterwards; nothing in this checkout changed).

## Strengths

- **No password ever reaches an argument.** Every `keytool`/`jarsigner` password goes through
  `-…pass:env NAME` with the value only in `Command::secret_env`, which `Debug` prints by name and
  `child_env` (what tests read) never contains (`crates/droidless-core/src/process.rs:61-80,363-372`;
  `crates/droidless-sign/src/keytool.rs:57-75,113-137`, `jarsigner.rs:102-124`). The leak tests were
  made able to fail (Task 15 fix round).
- **The keystore file's life is well bounded.** A name is reserved and registered with the signal
  cleanup before anything is written (`crates/droidless-sign/src/keystore.rs:139-152`), written 0600
  with `O_EXCL`, removed by `Drop` before the guard is released, and swept by an exact-pattern match
  (`droidless-sign-<digits>-<16 lowercase hex>.p12`) only when its pid is dead (`keystore.rs:56-83`).
  The directory is refused when it is a symlink, another user's or group/other-accessible.
- **The signal handler is genuinely async-signal-safe**: a fixed slot table with a
  `FREE → WRITING → READY → CLEANING` protocol, acquire/release ordering, no allocation, `unlink`
  and `kill` only (`crates/droidless-sys/src/cleanup.rs`, `cleanup/unix.rs`).
- **The stage chain is sound.** `BuildDir::begin` removes the stage's own finished directory, its
  `.partial` and every later stage before work starts; `input` re-hashes the predecessor's output
  against its `stage.json` and refuses a non-plain file name; `in_stage` removes a failed `.partial`
  (`crates/droidless-build/src/stages.rs:162-264`, `crates/droidless-cli/src/commands/mod.rs`).
  Play is read for `build: next` before `begin`, so a Play failure leaves the old stages intact.
- **D13 is enforced on every build**: version code, version name and "unsigned" are checked on the
  bundle Gradle wrote (`crates/droidless-build/src/gradle.rs:199-234`), so a silently ignored init
  script fails loudly. The init script's only interpolated text is Groovy single-quoted with `\`
  and `'` escaped, control characters refused, and the version code bounded by clap and the
  manifest to `MAX_VERSION_CODE` (closing M13-5).
- **Licence handling is right**: `--yes` never answers (`Interaction::accept_licence`), `--json`,
  `--no-input` and no terminal are exit 23 before any download, gate (a) names the target, the
  target is only `--sdk` or `<data>/sdk`, and nothing writes under `licenses/`. CI's `sample` job is
  gated on the owner's variable and out of `ci`'s needs; CI runs no `sdkmanager`.
- **Extraction (D31)** refuses every listed hostile name, symlink entries and over-limit totals
  before writing; each entry streams with its declared size (+1) and CRC checked, into
  `<dest>.partial`, files created with `O_EXCL`.
- The new error texts follow `[stage] cause — fix` with one exception (M17-5 below); the docs are
  detailed and mostly accurate.

## Issues

### Critical (must fix)

None.

### Important (should fix)

#### I1. `sign`, `run` and `build` fail with "report this as a bug" when the key or credential is in a locked vault

- **Where:** `crates/droidless-cli/src/registry.rs:73,75,77` (`build`, `sign`, `run` are
  `Prompts::Never`); the refusal is `crates/droidless-cli/src/context.rs:579-588` reached through
  `Asker::read` (`context.rs:598-603`) when the vault needs its passphrase.
- **Failure scenario (confirmed):** a user whose store is droidless's vault (Linux without a Secret
  Service, a headless box, WSL) runs `droidless signing upload-key create` (MayAsk: it asks the
  passphrase and stores the key), then `droidless run` or `droidless sign` without a running
  `droidless unlock`. The sign stage's `resolve_upload_key` asks the vault for the key; the vault
  asks for the passphrase; the registry says `sign` never prompts; the command ends with
  `[run] sign is registered as never prompting — report this as a bug` (exit 2). A throwaway test
  with `Home` (vault backend holding both entries, a checked bundle) produced exactly that. `build`
  with `build: next` meets the same through the API credential.
- **Why it matters:** it is the milestone's headline flow, the message blames droidless and points
  at a bug report, and exit 2 is not the spec's meaning (spec "Output, errors, exit codes"). It is
  also inconsistent with the pre-flight's own ruling 18, which made `signing upload-key export`
  `MayAsk` precisely because it reads the same keystore from the store. The same path exists for
  M5's `upload` (also `Never`); this milestone makes it the default path for signing.
- **Fix direction:** register `sign`, `run` and `build` as `MayAsk` (and `upload`, carried from M5):
  at a terminal the passphrase is asked once; without one the vault's own `[input]` exit 23 says a
  question was needed. Alternatively keep `Never` and turn a vault passphrase request from a
  `Never` command into a user-facing `[config] the secret store is locked — run droidless unlock`
  rather than the bug message. Either way add a test with the vault backend and no unlock.

#### I2. A `.droidless` (or `.droidless/build`) symlink makes `clean` and every stage delete outside the project

- **Where:** `crates/droidless-build/src/stages.rs:135-179` (`BuildDir::new`, `begin`),
  `crates/droidless-cli/src/commands/clean.rs:23-29,71-75`.
- **Failure scenario:** a repository commits `.droidless` as a symlink (git stores symlinks), e.g.
  `.droidless -> ..`, or `.droidless/build -> ~`. `droidless clean` then removes `<parent>/build`;
  `check`, `sign` or `upload` (none of which run project code) call `begin`, which removes
  `~/build`, `~/check`, `~/sign`, `~/upload` and their `.partial`s in the second case.
  `fs::remove_tree` does not follow a symlink that is the last component, but every intermediate
  component is followed, and nothing checks `.droidless` or `.droidless/build` themselves.
- **Why it matters:** golden rule 12 promises that files go through `droidless_core::fs`, "which
  refuses symlinks"; here the target of a recursive delete is chosen by repository content, in
  commands a user expects to be harmless (`clean`, `check`). Data loss outside the project.
- **Fix direction:** in `BuildDir` (one place serves `begin`, `input`, `complete` and `clean`),
  refuse with `[config] <project>/.droidless is a symlink — remove it; droidless keeps its build
  there` when `fs::symlink_metadata` of `.droidless` or `.droidless/build` is a symlink; give
  `clean` the same check through `BuildDir`. A test per case.

#### I3. Redacting the password inside quoted tool output reveals it (was M10-3)

- **Where:** `crates/droidless-sign/src/lib.rs:69-78` (`failed`).
- **Failure scenario:** a CI user's upload keystore password is a word or a path part (`android`,
  `password`, the app's directory name, the user name). `jarsigner` or `keytool` fails and prints
  `keytool error: java.io.IOException: keystore password was incorrect`, or a path such as
  `/home/runner/work/myapp/…`. `failed` replaces every occurrence of the password with
  `<password>`, so the error reads `keystore <password> was incorrect` or `/home/runner/work/<password>/…`,
  which states the password. CI logs of public repositories are public.
- **Why it matters:** Review Focus 1 and the Global Constraints say no password reaches an error;
  without the redaction the text would be innocuous, so the redaction itself is the leak.
- **Fix direction:** never quote tool output when any password is shorter than, say, 16 characters
  or appears in it; or quote only lines that do not contain the password (dropping them, with
  "a line was withheld"). The generated passwords (43 characters of base64url) are unaffected.
  Add a red test with a password equal to a word of the output.

### Minor (nice to have)

1. **Child start failures exit 2, not the stage's code.** `crates/droidless-cli/src/commands/build.rs:217`
   passes `runner.run`'s `[run] could not run …/gradlew: Permission denied — check that … is
   installed and on PATH` (exit 2) straight through; `crates/droidless-sdk/src/install.rs:237` does
   the same for `sdkmanager`. Scenario: a project unpacked from a ZIP whose `gradlew` lost its
   execute bit. The spec gives 2 to `run` usage; D14 gives Gradle failures 12. Fix: restage
   `Run → Build` (as `run_tool` restages to `Sign`) with a fix such as `chmod +x gradlew`; `Run → Sdk`
   for `sdkmanager`.
2. **`run` is refused on Linux aarch64 for ranges that build nothing.** `crates/droidless-cli/src/commands/run.rs:44`
   calls `require_native_build_host` for every range. The Windows ruling (ledger, Task 16) made that
   literal for Windows, but D11 refuses only "native builds and `setup --download`" on Linux
   aarch64, and D26's second CI step `run --from sign` on an `ubuntu-24.04-arm` runner is refused
   although `sign` and `upload` work there. `docs/build.md:315-322` documents the current code.
   Executor: confirm the intent; if D11 is meant, refuse on aarch64 only when the range holds
   `prepare` or `build`.
3. **A custom `signing.uploadKey` name reaches tools other than Gradle.** Only the Gradle command
   scrubs `<name>` and `<name>_PASSWORD` (`crates/droidless-build/src/gradle.rs:124`); `sdkmanager`
   (`crates/droidless-sdk/src/install.rs:214-218`), `keytool`/`jarsigner` (`crates/droidless-sign/src/lib.rs:42-45`)
   and `/usr/libexec/java_home` inherit `MY_KEY`/`MY_KEY_PASSWORD` when the user exported them.
   `docs/security.md` says droidless trusts no tool "with a secret it can avoid giving". Fix: pass
   the same scrub list to those commands.
4. **`fs::copy`'s symlink refusal talks about `play/`.** `crates/droidless-core/src/fs.rs:307-310`
   (`linked`) is reused by the new `fs::copy` (`fs.rs:260-264`), so `check --bundle link.aab` ends
   with `[config] … is a symlink — replace it with the file itself; droidless does not follow links
   in play/` (exit 10). Fix: a fix text that does not name `play/`, or a `copy`-specific one.
5. **AGENTS.md lists the three new crates twice.** `AGENTS.md:48-50` and `:52-54` are two versions
   of the same rows ("Finding the SDK or JDK…", "The upload key…", "A pipeline stage…"). Keep one
   set (the first is the fuller one).

## Deferred minors: triage

Must-fix-before-merge rows are bold. "Can wait" means no user-visible defect worth blocking the
merge, or a test/style item; such rows may go to a follow-up issue or M7b.

| ID | Item | Ruling | Reason |
|---|---|---|---|
| M0-1 | `fix_16kb`'s `Unknown` advice contradicts `problems()`, untested | can wait | Wording on a rare value; no wrong action follows |
| M0-2 | Unknown sentence bypasses `stated` | can wait | Style |
| M0-3 | 4 GiB test cannot prove no over-read | can wait | Inherent; no action |
| M1-1/5/6 | Style | can wait | Style |
| M1-2 | `ended` hook untested on timeout/error path | can wait | It is a `Drop` guard; test gap only |
| M1-3 | scrubbed-name `secret_env` not through the real runner | can wait | Test gap |
| M1-4 | `secret_env` alters non-UTF-8 bytes (lossy) | can wait | Fails closed (the tool rejects the password); refuse with `[secret]` later |
| M2-1 | `accept_licence` duplicates `confirm`'s ask | can wait | Style |
| M2-2 | no context test for a typed `n` | can wait | Test gap; core test covers it |
| M2-3 | replacing `path:` drops a comment; `yaml_quoted` keeps control chars | can wait | User's own input, and the path must be an SDK |
| M2-4 | test helper placement, test name | can wait | Style |
| M2-5 | errors named `setup --sdk` before Task 9 | resolved | Task 9 landed in this branch |
| M2-6 | no red run (process) | no action | Process note |
| M2-7 | a `C:\…` `sdk.path` passes on Unix | can wait | D7's "is not an Android SDK" catches it, naming the source |
| M2-8 | config.md could name both OS forms | can wait | Docs polish |
| M3-1 | two overlapping handler instances | can wait | Needs two signals on two threads at once; slots are claimed by CAS, the window is one `unlink` |
| **M3-2** | **as PID 1 the re-raise is dropped and droidless runs on** | **must fix (confirmed)** | `cleanup/unix.rs:61-68`: SIG_DFL signals to a namespace's init are ignored, so Ctrl-C or `docker stop` cleans up, kills the children, then droidless continues half torn down until SIGKILL. Fix as ruled: after `raise`, `pthread_sigmask(SIG_UNBLOCK, …)`, then `_exit(128 + sig)`; a few lines, async-signal-safe |
| **M3-3** | **`FileGuard` lacks `#[must_use]`** | **must fix (confirmed)** | `cleanup.rs:79-82`: dropping the guard at once silently unregisters a secret file from the signal cleanup; one attribute guards the D18 invariant |
| M3-4 | SIGINT test leaks `sleep 30` | can wait | Test hygiene; the process ends by itself |
| M3-5 | SIGHUP untested | can wait | Same code path as SIGINT/SIGTERM |
| M3-6 | second Act inside Asserts | can wait | Style |
| M4-1 | dead `..`/`/` branch in `plan` | can wait | Defence in depth; harmless |
| M4-2 | beyond-D31 refusals untested | can wait | Test gap |
| M4-3 | `dest` existence checked only at the final rename | can wait | Wasted work only; the rename refuses |
| M4-4 | extraction write errors are `[config]` 10, not `[sdk]` 11 | can wait | Consistent with every `fs` failure in the project |
| M4-5 | swallowed `.partial` cleanup failure | can wait | The next run removes it first |
| M4-6 | M5 wording change | can wait | Wording |
| M4-7 | `copy` tests thin | can wait | Test gap |
| M4-8 | AAA in a helper | can wait | Style |
| M5-1 | unchecked `ext + start + index * size` (`axml.rs:364`) | can wait | All factors are `u16`; cannot overflow a 64-bit `usize`, and droidless ships 64-bit only |
| M5-2 | too-small signing block error says the opposite | can wait | Wording on a hostile file |
| M5-3 | `Certificate` error text not `quoted` | can wait | Untrusted parts already go through `escape_debug` |
| M5-4 | `rfc3339` accepts impossible dates | can wait | Display of a hostile certificate's date only |
| M5-5 | failure paths untested | can wait | Test gap |
| M5-6 | a test compares the function with itself | can wait | Vacuous test; fix with the next artifact change |
| M5-7 | APK 16 KB problem in bundle terms | resolved | `inspect` shows only "16 KB pages: supported/not supported" (`inspect.rs:114-119`) |
| M6-2 | `World` helpers duplicated | can wait | Style |
| M6-3 | OS read from two sources | can wait | Style; tests pass on all four OSes |
| M6-4 | `resolved` swallows canonicalize errors | can wait | Wrong wording ("names another SDK") only for an unreadable path |
| M6-5, M7-7, M10-7, M13-7 | unused-workspace-dependency warnings | resolved | Every new crate now has its user |
| M7-1..M7-6 | `needs` scan gaps and a nested-module path in a message | can wait | Each falls back to the pin with D5's message; no wrong install |
| M8-1 | failed `.partial` delete hides the exit-11 error | can wait | Needs a delete failure in the user's own cache |
| M8-2 | status checked after a non-2xx body is streamed | can wait | The body goes to `.partial` and is removed |
| M8-3 | `map_err` closure | can wait | Style |
| M9-4 | setup repeats the JSON refusal | can wait | Style |
| M9-5 | macOS `java_home` may run before exit 23 | can wait | A read-only process, not a download |
| M9-6 | "Ready to build" outside a project | can wait | Wording |
| M9-7, M9-10 | test gaps | can wait | Test gaps |
| M9-8 | `download()` long | can wait | Style |
| M9-9 | unreadable `local.properties` gives a non-11 exit from `report` | can wait | Rare; D40 exception wording |
| M10-2 | alias lookup counts trusted-cert entries | can wait | Fails safe: asks for `--alias` |
| **M10-3** | **redacting a short password reveals it** | **must fix (escalated to I3)** | A secret in (public) CI logs; see I3 |
| M10-4 | long stderr can push the cause out of the 20 lines | can wait | Diagnostic quality |
| M10-5 | paths in errors not `quoted` | can wait | Paths are the user's own |
| M10-6 | untested error paths | can wait | Test gap |
| M11-2 | `import --dry-run` reports alias `upload` when unknown | can wait | Dry-run wording |
| M11-3 | default dname swallows errors | can wait | Falls back to a valid dname |
| M11-4, M11-5 | test gaps | can wait | Test gaps |
| M11-6 | `show` omits the alias when unknown | can wait | Accurate: it is unknown |
| M11-7 | dry runs create the keystore dir and sweep | can wait | Only removes dead droidless keystore files |
| M11-8 | `signing.rs` reaches into `setup` | can wait | Coupling |
| **M11-9** | **`DROIDLESS_UPLOAD_KEY_PASSWORD(_FILE)` not in create/import's refusal list** | **must fix (confirmed, direction widened)** | A stale value from a JKS setup makes every `sign` of the new single-password key fail with "check signing.alias and the upload key's passwords". Add it to `refuse_existing` (`signing.rs:585-590`) as ruled; better still, `resolve_upload_key` (`crates/droidless-sign/src/key.rs:60-62`) should apply it only when the keystore came from the environment or a file, since a stored key always has one password |
| M12-1 | `--kms-key` shape check | keep | Cheap usage error before an irreversible call |
| M12-2 | rustdoc says `config` for a >1 MiB file, code says `usage` | can wait | Rustdoc only |
| M12-3, M12-6 | test gaps | can wait | Test gaps |
| M12-4 | upload entry resolved twice | can wait | Efficiency |
| M12-5 | size checked then read | can wait | A file growing mid-read; Google refuses a truncated PEM |
| M12-7 | whitespace in `--kms-key` folded in the question | can wait | Google refuses a resource name with whitespace; refusing it locally is a polish |
| M13-4 | `find_output` joins `variant` unvalidated | can wait | Its only caller validates through `bundle_task` first |
| M13-5 | version code above `i32::MAX` | resolved | clap range and manifest cap at `MAX_VERSION_CODE`; `next_code` caps too |
| M13-6 | `input` test gaps | can wait | Test gap |
| M13-8 | temp dir inside the crate | can wait | Test hygiene |
| M13-9 | `\\?\` working directory on Windows | can wait | Moot while D11 refuses native Windows builds |
| M14-1 | `build --dry-run` skips the wrapper check | can wait | Dry-run completeness |
| M14-2 | `check --bundle .droidless/build/check/app.aab` deletes its own input | can wait | Only droidless's own copy; the build stage's copy remains |
| M14-3..M14-7 | tests, helpers, `input.file` as a path | can wait | Test gaps and style |
| M15-1, M15-2 | sign dry run alias and missing password exit 0 | can wait | JSON carries `passwordHeld: false` |
| M15-3, M15-10, M15-11 | style | can wait | Style |
| M15-4 | failed `finish` leaves the partial | can wait | Removed when the stage starts again |
| M15-5 | `upload.json` records a machine path | can wait | In a git-ignored directory |
| M15-7, M15-8, M15-9 | test gaps | can wait | `keystore_test.rs` proves the file exists, then is removed |
| M16-1 | the dry run checks less than the stages | can wait | Dry-run completeness |
| M16-2 | `BUILT` restates the layout | can wait | Style |
| M16-3 | flags of stages outside the range ignored | can wait | Nothing wrong is done |
| M16-4 | multi-segment joins in `run_test.rs` | can wait | CI green on Windows; `run` is refused there |
| M16-5 | registry test unlabelled green | no action | Process |
| M17-1, M17-3 | duplicated JSON, long function | can wait | Style |
| M17-2 | "no" to `clean --all` leaves the build dir too | can wait | Documented in the code ("a no leaves everything") |
| M17-4 | `--sdk`/`--jdk` ignored with a file | can wait | Harmless |
| **M17-5** | **`inspect.rs:48` error with no fix** | **must fix (confirmed)** | Golden rule 8; the only new error without a fix (scripted scan). The ledger's `:559` is stale; the line is 48 |
| M18-1 | no `pipefail` on `setup --json \| tee` | can wait | The next `jq -e` step fails on a missing or false `ready` |
| M18-2 | add-mask note | can wait | Docs in a comment |
| **M19-1** | **tools archive limit: 1 GiB in code, 2 GiB in D31 and `docs/setup.md:220`** | **must fix (confirmed)** | Docs must agree with code. Direction: keep the stricter 1 GiB (`install.rs:21-24`; the real tools unpack to a few hundred MB), change `docs/setup.md:220`, and record a ledger ruling amending D31; or raise the code to 2 GiB. Either, as long as they agree |
| M19-2 | enroll's `--entry`/`--sdk`/`--jdk` missing from the table | can wait | Omission, not a contradiction |
| M19-3 | no Windows data directory in docs | can wait | Docs polish |
| M19-4 | run JSON example and dry-run claim | can wait | The example is marked "shortened" |
| **M19-5** | **`security.md:241` says every `sign`, `signing` and `clean` starts with the sweep** | **must fix (added)** | A security claim the code contradicts: `clean` sweeps last (`clean.rs:76`), and `upload-key show`, `enroll` and `rotate` do not sweep. One sentence |

## Recommendations

- Treat I1 as a project-wide question: every `Never` command that reads a stored secret
  (`upload`, the M3–M5 API commands) shows the same bug message with a locked vault. A single
  user-facing "the store is locked" error for `Never` commands may be cheaper than re-registering.
- Give `BuildDir` the only access to `.droidless/` (it nearly is) so I2's check lives in one place.
- When M7b adds the container path, re-check M3-2 inside the image (droidless may be PID 1 there).

## Declined to judge

- **Gradle daemon environment.** A daemon started earlier by the user's own `./gradlew` (with
  secrets in that shell) may be reused by droidless's build; Gradle applies the client's (scrubbed)
  environment to the build, but the daemon process itself holds the earlier one. D14 allows the
  daemon natively; outside the plan.
- **`store_or_rescue` writes the keystore and password to a rescue file when the store refuses
  them.** An M2 mechanism (0600, private directory), not a new path in this milestone.
- **The stale sweep and PID namespaces.** A droidless in another PID namespace that shares the same
  runtime directory would see a live keystore's pid as dead and remove it mid-sign (the sign then
  fails; nothing leaks). Uncommon setup; D18 is silent.
- **`dl.google.com` redirects.** The transport follows none; whether the pinned URL redirects is
  acceptance E3, not reviewable here.
- **Whether AGP 9.5 honours the init script's `finalizeDsl`/`onVariants` and
  `-Pandroid.builder.sdkDownload=false`.** Acceptance E5; D13 makes a failure loud.
- **The spec edit** (`signing upload-key create` drives `keytool`): the spec marks it a builder's
  call and the edit matches D19.
- **Real-JDK and Windows CI on the later pushes** (`401b1b8` onward): still running; CI was green
  on `8aaca80` on all four OSes.

## Assessment

**Ready to merge?** With fixes.

**Reasoning:** The design holds together across tasks: the stage chain, the hash hand-off, the
keystore's life and the licence gates are correct and well tested. Before merge, fix I1 (the
signing flow fails with a bug message for vault users), I2 (a symlinked `.droidless` turns
`clean` and every stage into deletes outside the project) and I3 (password redaction that reveals
the password), plus the must-fix minors M3-2, M3-3, M11-9, M17-5, M19-1 and M19-5.
