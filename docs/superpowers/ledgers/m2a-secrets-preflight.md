# Pre-flight scan: plan 2a (secrets), tasks 0 to 32

Scanned against branch `m2/secrets` (Milestone 1 complete), the spec
`docs/superpowers/specs/2026-11-30-droidless-design.md` (binding), `lanekeep.json`, `lanekeep/rules/*`,
`lanekeep/selftest.sh`, `crates/*/src/*`, `ci.yml`, `justfile`, `deny.toml`, `committed.toml`, `clippy.toml`.
`ok` = checked, no conflict. `NOTE` = builder will meet it, plan text still works. `CONFLICT` = rule it (Rulings below).

Context rulings already given: branch is `m2/secrets`; no GitHub remote, so every "Push" and "open the pull request"
step is replaced by the local gate (`just check`, cross-target `cargo check`/`clippy` for windows-msvc and linux-gnu
(both targets are installed), Linux tests in Docker via colima).

## Table

| Rows | Produces / consumes | Found |
|---|---|---|
| **Per task (self-consistency)** | | |
| T0 | Files vs steps: spike crate, workspace deps, deny.toml bans | CONFLICT C19, C20: `cargo deny check` at the root never sees a workspace-excluded spike or workspace deps no member uses, so the licence/ban proof is vacuous; the spike misses calls later tasks depend on; `windows-sys` feature list likely lacks `Win32_System_IO` |
| T1 | `Os`, `Env::for_os`, Debug supertrait, `current_program`; tests vs rules | ok: both tests follow from the rules (Path/PATH merge gives 2 pairs). NOTE: `Env` derives `Default`, so `Os` needs a Default; `current_exe` must also go in the `restricted-imports` list (the plan says "both lists" = the two call lists, `use std::env::current_exe` would slip) |
| T2 | `Command`/`EnvPolicy`/`Streams`/`Child`/hooks; tests vs rules; commit | CONFLICT C1 (commit subject 75 chars, limit 72), C2 (test says "the four fixed names", rules list five). NOTE: Files omit `core/src/lib.rs` (new re-exports). Windows-only tests (`cmd /C`, DETACHED_PROCESS) cannot run locally (C21) |
| T3 | lanekeep rules and fixtures | CONFLICT C5, C6 (the new vocabulary and accepted-types list reject names and types the plan itself uses). Fixture counts check out (7, 2, 0, 1, 1, 1, 0, 1, 0). NOTE: `park_timeout` has no `from` carve-out in the call lists but is allowed in `process.rs` in the methods rule |
| T4 | Clock `monotonic`, `Secret: Deserialize`, clippy lints | ok: M1 non-test code has no indexing or `unreachable!` (grep), so "fix what they find" is empty. `Instant` for `SystemClock::monotonic` is allowed in `time.rs` |
| T5 | `fs`, `Random`, `Lock`, lanekeep `std::fs` restriction | CONFLICT C15 (`lock_exclusive` creates the file, not its directory). ok: plain `use std::fs` is restricted because the entry is not `renamed`; `UnixListener`, `std::os::unix::fs` unaffected. NOTE: fixtures file `lanekeep/fixtures/lanekeep.json` needs the `std::fs` entry too (Files says "fixtures") |
| T6 | `Messages`, `Ui`, `Interaction::confirm`, `Commands`, `REGISTRY`, `Settings`, `Io`, `run` | CONFLICT C5 (`Commands::Secrets` variant matches the new vocabulary). ok: the registry walk gives 12 leaves and the table has 12 (4 Never, 8 MayAsk). NOTE: Files omit `core/src/lib.rs` (export `Messages`, `Captured`) |
| T7 | `Dirs`, `parse_duration`, `rfc3339`, `parse_date` | CONFLICT C7 (the Windows test asserts `C:\A\droidless` but runs on Unix hosts). ok: `1_796_040_000 s` is `2026-11-30T12:00:00Z` (day 20787 + 12 h, checked by hand) |
| T8 | `UserConfig`, `Backend`, `UnlockConfig` | CONFLICT C5 (`pub secrets: SecretsConfig` matches `secret` + plural `s`). NOTE: `developer: 1234567890123456789` unquoted into a `String` is not covered by the T0 spike (C20) |
| T9 | `PassphraseSource`, `Interaction::passphrase`, `TtyPassphrase` | ok: error text matches T13's prompt "Secret store passphrase". CONFLICT C16 (the double lives in the testkit although the Global Constraint says it lives in the trait's crate) |
| T10 | `droidless-sys` API, hooks, `PinnedPeer` | CONFLICT C18 (`own_session` joins a new session keyring with `keyctl`; Docker's default seccomp denies it), C5 (`audit_token` field). ok: `own_session`/`kill_group` signatures fit `ProcessHooks`. NOTE: `SO_PEERPIDFD`, `LOCAL_PEERTOKEN`, `proc_pidinfo` constants may be missing from `libc`; not in the spike (C20) |
| T11 | `EntryName`, `Metadata`, `SecretStore`, contract, `MemoryStore` | CONFLICT C14 (contract names use "random hex" but `NAME` allows upper case only), C4 (`contract_passes_when_run_against_the_memory_store` has no assertion). ok: `run_concurrent` shape fits all adapters |
| T12 | `VaultFile` and crypto | ok: KDF bounds admit `STANDARD` (2^27 B) and the test params (log_n 10); the tamper strings match the escaped metadata in the rendered file |
| T13 | `VaultStore`, `KeyCache`, `Hold`, `Held`, `Place`, `VaultLocation` | CONFLICT C6 (a `data_key` field has to be interior-mutable, e.g. `Mutex<Option<Secret>>`), C16 (fake `KeyCache` has no stated home). NOTE: Files omit the vault `Cargo.toml` change (dev-deps: `droidless-secrets` with `contract`, testkit); `Seams` has no KDF knob, so command tests pay `STANDARD` (opt-level 3, well under 1 s each) |
| T14 | Keychain adapter, `justfile`, `system-store` job | CONFLICT C22 (acceptance needs the default keychain swapped). ok: recipe test filter `system_store` matches the test names; `ci` `needs` edit is repeated in T31 (harmless) |
| T15 | `Credentials`, `ChunkedStore`, sys `credentials`, Windows adapter | CONFLICT C13 (`chunks.rs` is compiled everywhere but used on Windows only: dead code under `-D warnings`), C4 (contract test), C21 (Windows run not possible). ok: 5000 bytes = 3 chunks + head = 4 writes, so the any-point test covers every write; 1024-byte inline head is about 1.6 KB, under 2560 |
| T16 | D-Bus client | CONFLICT C13 (module is `cfg(unix)` but only Linux uses it: dead code on the macOS leg). ok: every expected byte string in the marshal test checks out by hand (alignment of struct, variant, array) |
| T17 | Secret Service adapter | CONFLICT C17 (`over(bus: Bus, …)` is one connection; the rules say a connection per operation), C4 (contract test). ok: Docker substitutes the Linux `system-store` leg |
| T18 | `HelperStore` | ok: `AAH/` is base64 of `00 01 FF`; the real `sh` helper test needs `PATH` and `HOME` in the `Only` list, which are there. CONFLICT C4 (contract tests) |
| T19 | `choose`, `remember` | ok: the four rules and eight tests agree; `Backend` and `Adapter` labels are identical |
| T20 | `Resolver`, `store_or_rescue`, `migrate` | ok: rule 4 with a developer falls back to the bare `NAME`; the import hint in the rescue message parses as an `EntryName` |
| T21 | wire and `AgentState` | CONFLICT C8 (seven-day cap test arithmetic). NOTE: the idle and sleep tests must advance wall and awake time together or `lock_on_sleep` fires |
| T22 | `serve`, `Endpoint`, `Stream`, `authorize` | CONFLICT C9 (hello-timeout test needs a parameter `serve` does not have). ok: macOS `TMPDIR` plus `droidless-agent/agent.sock` is under 104 bytes |
| T23 | `AgentClient`, `start`, `start_lease` | ok: spawn arguments equal T30's `AgentArgs`; 100 tries of 50 ms give the 5 s the test sums |
| T24 | Windows pipe | CONFLICT C21 (no Windows host: nothing but compile checks) |
| T25 | `KernelKeyring` | CONFLICT C10 (idle refusal vs default idle), C18 (Docker blocks keyctl, tests skip silently unless `CI` is set). NOTE: `forget` needs list/search/read/revoke calls T0 does not prove (C20) |
| T26 | `Places` | CONFLICT C11 (no way to inject the keyring or the holder). ok: rule list gives one outcome per case |
| T27 | `Seams`, `Context`, `run_with` | CONFLICT C12 (no way to open a store other than the chosen one), C25 (Never vs Interaction ordering) |
| T28 | status, list, init, passwd | CONFLICT C3 (`the_unlock_hint_follows_a_command_that_asked_the_passphrase` has no `_when_`). NOTE: Files omit `commands/mod.rs` (dispatch) |
| T29 | import, export, rm, migrate | ok but depends on C12. CONFLICT C3 (`rm_is_exit_23_without_a_terminal_and_removes_with_yes`) |
| T30 | unlock, lock, session, `__agent` | CONFLICT C3 (three test names), C23 (the by-hand step needs a terminal). NOTE: the exit code for a signal death (2) vs `Output.status == -1` in M1 needs a mapping; `session` env policy outside the lease branch is unstated |
| T31 | hygiene grep, `ci` needs | ok: `cargo tree --target x86_64-unknown-linux-musl` needs no installed std; run it locally |
| T32 | docs | ok: `AGENTS.md` is 57 lines, so rules 11 and 12 plus rows fit under 90; `scripts/check-doc-links.py` exists. Open-PR step cannot run (no remote) |
| **Interfaces (producer to consumers)** | | |
| T1 to T2, T4, T22, T23 | `Debug` supertrait on `Clock`, `Sleeper`, `ProcessRunner` | ok: M1 impls and testkit doubles already derive `Debug` |
| T1 to T7, T19, T27 | `Env::os()`, `for_os` | ok |
| T1 to T27 | `Env::current_program` to `Seams::real` | ok |
| T2 to T18, T23, T27, T30 | `Command` builders, `EnvPolicy`, `Streams`, `spawn`, `stdin_secret` | ok; `Output.stdout` changes type to `Zeroizing`: M1 tests listed in T2 Files |
| T2 to T10 | `ProcessHooks { pre_spawn: fn(&mut std::process::Command), kill_tree: fn(u32) }` | ok: `own_session`, `kill_group` match |
| T2 to T3 | `recv_timeout` use in `process.rs` | ok: T3 allows exactly that file |
| T3 to T6, T8, T10, T13 | vocabulary and accepted types | CONFLICT C5, C6 |
| T3 to T29, T30 | `cli_test.rs` forbidden words | ok: no option contains `cookie`, `keystore`, `api-key`, `secret` or `token` |
| T4 to T27 | `FakeClock::monotonic`, `set_wall` | ok |
| T5 to T11, T12, T15, T19, T20 | `Random`, `OsRandom`, `SequenceRandom` | ok except C14 (case) |
| T5 to T8, T12, T13, T15, T18, T20, T22, T23 | `fs::*` | ok except C15 |
| T5 to M1 | `std::fs` restriction vs existing code | ok: no non-test M1 code uses `std::fs` |
| T6 to T9, T27, T28 | `Messages`, `Ui::confirm`, `Interaction::confirm(…, &Messages)` | ok: M1 `Ui::message` and `error` keep their shape |
| T6 to T28, T29, T30 | argument structs, `SecretsCommand` | ok: variants exist from T6, fields added later |
| T7 to T8, T13, T19, T20, T22, T27 | `Dirs` | ok except C7 |
| T7 to T8, T28, T29, T30 | `parse_duration`, `parse_date`, `rfc3339` | ok |
| T8 to T19, T27, T28, T30 | `Backend`, `UserConfig`, `UnlockConfig` | ok except C5 |
| T9 to T13, T27, T28 | `PassphraseSource`, `Interaction::passphrase`, `new_passphrase` | ok |
| T10 to T22, T27 | `peer`, `terminal`, `still_there`, `harden_process`, `deny_attach`, `leave_session`, `lock_memory`, `awake_time`, `screen_locked`, `user_id` | ok: names and types agree; `terminal()` pair equals `GrantKey` |
| T10 to T15, T24 | `windows.rs` split into modules | ok |
| T11 to T12, T14 to T20 | `Entry`, `EntryName`, `Metadata::describe`, `SecretStore`, `Adapter`, `StoreStatus` | ok |
| T11 to every adapter | `contract::run`, `run_concurrent` | CONFLICT C4 (assertions), C14 (names) |
| T11 to T20, T27, T28 | `MemoryStore` via `crate::` in secrets, via testkit elsewhere | ok (needs testkit to depend on secrets with `contract`: stated) |
| T12 to T13 | `new_vault`, `unwrap_key`, `rewrap`, `seal_entry`, `open_entry`, `remove_entry`, `VaultFile` | ok |
| T13 to T21, T25, T26, T30 | `KeyCache`, `Hold`, `Held`, `Place` | ok |
| T13 to T27, T28, T30 | `VaultStore::{init, change_passphrase, data_key, asked, id, has_entries}` | ok |
| T13, T26, T30 to testkit | fakes of `KeyCache` | CONFLICT C16 |
| T14 to T27 | `KeychainStore::probe` | ok |
| T15 to T27 | `CredentialManagerStore::new(lock, random)`; lock path `VaultLocation::lock()` | CONFLICT C15 |
| T16 to T17 | `Bus`, `Call`, `Value`, `wait_signal` | ok except C17 |
| T17, T18 to T27 | constructors | ok |
| T19 to T27, T28, T29 | `choose`, `remembered`, `remember` | ok |
| T20 to T27, T29, plan 2b | `Resolver`, `store_or_rescue`, `migrate`, `MigrateReport` | ok |
| T21 to T22, T23 | `Frame`, `Code`, `AgentState`, `Refusal`, `Tick` | ok |
| T22 to T23, T24, T30 | `Endpoint`, `serve`, `Stream`, `Listener` | CONFLICT C9 |
| T23 to T26, T30 | `AgentClient`, `start`, `start_lease`, `LeaseGuard` | ok |
| T25 to T26 | `KernelKeyring::{new, works}` | CONFLICT C10 |
| T26 to T27, T30 | `Places`, `places(dirs, env, deps)`, `start_agent` | CONFLICT C11 |
| T27 to T28, T29, T30 | `Context::{store, vault, places, resolver, confirm, developer, finish}` | CONFLICT C12 |
| T28 to T29 | same `secrets.rs` file | ok |
| T6 to T27 | `Never` registration vs `Interaction` `no_input` forcing | CONFLICT C25 |
| T0 to T14, T15, T17 | spike corrections "correct the name in the task that uses it" | ok as a process; C20 lists what is missing |
| T14 to T15, T17, T31 | `system-store` matrix grows; `ci` needs | ok |
| **Plan versus existing code and spec** | | |
| Starting point | ci.yml jobs `lint`, `test` (4 runners, clippy on each), `lanekeep`, `hygiene`, `ci` | ok, matches `.github/workflows/ci.yml` |
| Starting point | `restricted-macro-calls` rule, selftest comparing the lists | ok, `selftest.sh` does exactly that |
| Starting point | restrictions on `io::stdout`, `stderr`, `stdin`, `env::home_dir`, `temp_dir`, `current_dir` | ok in `lanekeep.json` (all three lists) |
| Starting point | redacting `Debug` for `Env`, `Command`, `Output`, `SystemProcessRunner` | ok in `env.rs`, `process.rs` |
| Starting point | `Clock`, `Sleeper`, `ProcessRunner` lack `Debug` supertrait | ok, as T1 says |
| Starting point | `Command.stdin: Option<Vec<u8>>`, `Output` fields | ok: T2 changes both to `Zeroizing`; derive `PartialEq` still holds |
| Starting point | `Ui::new(out, err, mode)` and `app::run(args, env, out, err)` | ok: T6 changes both, tests listed |
| Starting point | `Cli` has no subcommand | ok: T6 adds `Commands` |
| Starting point | `Cargo.toml`: `unsafe_code = "forbid"`, no `indexing_slicing`, no `droidless-testkit` workspace dep | ok: T4 and T0 add them |
| Starting point | `deny.toml` licences (MIT, Apache-2.0, Unicode-3.0) and bans (native-tls, openssl) | ok: T0 adds ISC, BSD-3-Clause, CDLA-Permissive-2.0 and the runtime bans; unused allowed licences only warn |
| Starting point | `clippy.toml` has the five `allow-*-in-tests` | ok: T4 adds the sixth |
| Starting point | lanekeep `include`/`exclude`, `approved-dependencies` rule needs `workspace = true` outside `[workspace.dependencies]` | NOTE: a spike crate with its own deps fails `just lanekeep` and the `lanekeep` CI job (C19) |
| Starting point | commit rules `committed.toml`: 72 characters, imperative, types list | CONFLICT C1; the other 32 commit subjects are within 72 |
| Spec | Exit codes: store failure `[config]` 10, input 23, usage 64 | ok (ruling 6); signal death 2 is a stretch of "run usage error", accepted |
| Spec | "`unlock`, `lock` and the agent apply to the vault only, and say so" | ok (T30) |
| Spec | Agent "ended on sleep or screen lock" | CONFLICT C24 (plan: macOS only) |
| Spec | "Every command is registered as prompting or not; a test fails if one is missing" | ok (T6 `registry_test.rs`) |
| Spec | "`secrets init \| passwd`: the vault", "`migrate` asks first" | ok (T28, T29) |
| Spec | Windows chunking is the builder's call; static Linux binary without libdbus | ok (T15, T16, T31) |
| Spec | "droidless-core: the only reader of environment and user config" | ok: `UserConfig` is in core (T8) |
| Plan 2b | uses `Messages`, `Resolver`, `store_or_rescue`, `Context`, `Seams`, `Settings`, `Io`, `REGISTRY`, `DryRun`, `fs`, `Clock::monotonic`, `UserConfig` | ok: all produced here; 2b never touches `config.secrets` (grep), so C5's rename costs it nothing |

## Conflicts and rulings

**C1** (T2 commit). Subject `feat(core): give child processes a policy for their environment and streams` is 75 characters; Global Constraints and `committed.toml` say 72.
Ruling: use `feat(core): give child processes an environment policy and streams` (66) — `committed` fails the commit hook otherwise — cost if wrong: one amended commit.

**C2** (T2). Test row says "the four fixed names"; the rule lists five (`GOOGLE_APPLICATION_CREDENTIALS`, `GOOGLE_OAUTH_ACCESS_TOKEN`, `CLOUDSDK_AUTH_ACCESS_TOKEN`, `ACTIONS_ID_TOKEN_REQUEST_TOKEN`, `ACTIONS_ID_TOKEN_REQUEST_URL`).
Ruling: the rule binds, the test sets all five — a test of four leaves one token name unprotected — cost if wrong: one untested scrub name.

**C3** (test names, T10, T17, T21, T28, T29, T30). `test-naming` needs `_when_` and bans bare stems. Banned: `debug_of_a_frame_shows_no_body_when_printed`, `lock_forgets_everything_when_called`, `put_sends_two_attributes_and_replaces_when_called`. No `_when_`: `spawn_returns_before_the_child_ends_and_kill_stops_it`, `a_child_in_its_own_session_cannot_read_the_parents_keyring_key`, `the_unlock_hint_follows_a_command_that_asked_the_passphrase`, `rm_is_exit_23_without_a_terminal_and_removes_with_yes`, `unlock_asks_the_passphrase_before_it_starts_the_agent`, `session_runs_the_command_with_the_session_variable_and_returns_its_code`.
Ruling: rename each to `outcome_when_<concrete condition>` of at most 90 characters (for example `…_shows_no_body_when_the_frame_is_formatted_with_debug`, `…_forgets_everything_when_a_lock_arrives`, `…_sends_two_attributes_when_an_item_is_put`) — the lanekeep job fails on the name — cost if wrong: red `just lanekeep` and a rename pass.

**C4** (T11, T15, T17, T18). `contract_passes_when_run_against_…` tests call `run` and `run_concurrent` and assert nothing in their own body; `lanekeep/no-assertionless-test` and `test-aaa` (needs `// Assert`) reject that.
Ruling: end each of those tests with `// Assert` and `assert!(store.list().unwrap().is_empty())` (the contract promises a clean store) — keeps the contract functions' internal asserts and satisfies the rule — cost if wrong: red `just lanekeep`.

**C5** (T3 vs T6, T8, T10). New vocabulary flags a name ending in `secret`+`s`, `token`: `UserConfig.secrets` (T8, and the private serde structs), the `Commands::Secrets` tuple variant (T6), `PinnedPeer.audit_token` (T10).
Ruling: Rust names `store: SecretsConfig` with `#[serde(rename = "secrets")]`, `Commands::Store(SecretsArgs)` with `#[command(name = "secrets")]`, and `audit` for the macOS token; the file keys and command words stay `secrets` — the rule is right for real secrets, the YAML key and command word are fixed by the spec — cost if wrong: a suppression or a rule exception later.

**C6** (T3 vs T13). Accepted types are `Secret`, `Option<Secret>`, `Vec<Secret>` and options and references of them; `VaultStore` must hold the data key behind `&self` (`Mutex<Option<Secret>>`, `OnceLock<Secret>`), which the rule would flag as `data_key`.
Ruling: widen T3's accepted types to those three wrappers (`Mutex`, `RwLock`, `OnceLock`, also `Arc`/`Box`) around an accepted type, with a `good/secret-fields` case — the alternative, renaming the field to dodge the rule, defeats it — cost if wrong: a rename to `key_slot`.

**C7** (T7). `dirs_use_the_profile_when_the_system_is_windows` asserts `C:\A\droidless` and runs on macOS and Linux; `PathBuf::join` would give `C:\A/droidless`, and `is_absolute` on a Unix host rejects `C:\A`.
Ruling: build Windows paths as strings joined with `\` chosen from `env.os()`, and test "absolute" per `Os` (drive letter or UNC on Windows) — the test is then real on every host — cost if wrong: mark the test `cfg(windows)` and lose host coverage.

**C8** (T21). `put_never_extends_past_seven_days_from_when_the_passphrase_was_typed`: a second put at +6 d for 8 h ends at +6 d 8 h, not `T0 + 7 d`, so the assertion fails as written.
Ruling: second put at +6 d for 2 d (within `maximum`), assert `until == T0 + 7 d` — tests the cap, which the plan means — cost if wrong: a cap bug passes unseen.

**C9** (T22). The hello-timeout test says "the limit is a parameter: 100 ms", but `serve`'s signature has none.
Ruling: public `serve` calls a crate-private `serve_with(…, hello_timeout)`, default 10 s, tests pass 100 ms — keeps the stated interface — cost if wrong: a test sleeping 10 s.

**C10** (T25 vs T8, T30). The keyring refuses any `hold.idle`, but `unlock` passes `Some(2 h)` by default (config default; no way to configure "none", `0` is not a duration), so the keyring fallback fails on every default run.
Ruling: `Places` clears `idle` when it routes a put to the keyring, and the `start_agent` note says idle time does not apply; `KernelKeyring::put` keeps its usage error for direct misuse — the fallback is otherwise unreachable — cost if wrong: the keyring path is dead code.

**C11** (T26, T27, T30). `places(dirs, env, deps)` has no parameter for the keyring or for `Seams.holder`, yet the tests inject both.
Ruling: add `places_with(dirs, env, deps, keyring: Option<Arc<dyn KeyCache>>, holder: Option<Arc<dyn KeyCache>>)`; `Context::places` passes `Seams.holder`, and `start_agent` skips spawning when a holder is set — T30's tests need it — cost if wrong: rework of T26 and T30 tests.

**C12** (T27, T28, T29). `Context::store()` builds only the configured adapter and `vault()` errors under another; `secrets migrate --to <adapter>` and `init` need an adapter that is not the chosen one.
Ruling: add `Context::open(adapter) -> Result<Arc<dyn SecretStore>>` that `store()` and `vault()` use, and let `migrate` call it for the target — otherwise T29 cannot be written — cost if wrong: a late interface change across T27 to T29.

**C13** (T15, T16). `chunks.rs`, `Credentials`, `ChunkedStore` compile on every system but only Windows uses them; `dbus/` is `cfg(unix)` but only Linux uses it. Non-test builds on the other legs hit `dead_code` under `RUSTFLAGS=-D warnings`, and T4 forbids `#[allow]`.
Ruling: gate `chunks` with `cfg(any(windows, test))` and `dbus` with `cfg(any(target_os = "linux", all(unix, test)))` — keeps the Mac-run tests and a clean build elsewhere — cost if wrong: red clippy on the macOS and Linux (or Windows) legs.

**C14** (T11). Contract entries are `DROIDLESS_CONTRACT_<random hex>@1`; `NAME` allows upper case only, so lower-case hex is rejected by `EntryName::parse`.
Ruling: upper-case hex digits — the name rule is a Windows constraint (Decisions table) — cost if wrong: every contract run fails at the first `put`.

**C15** (T5, T15, T18, T27). The writers' lock for the chunked and helper adapters is `<data>/vault/lock`, but `lock_exclusive` "creates it 0600" without its directory, which does not exist until `secrets init` (and never exists under a system store).
Ruling: `lock_exclusive` and `lock_shared` create the parent directory with `create_private_dir` first; `status` keeps deciding "not created" by the vault file — one place sets modes — cost if wrong: `put` fails on a fresh Windows or helper setup.

**C16** (Global Constraints, T5, T9, T13, T26, T30). "A test double of a trait lives in the crate that defines the trait" contradicts M1 and T5/T9, which put the doubles of core traits (`FakeClock`, `SequenceRandom`, `ScriptedPassphrase`) in the testkit; the dependency line "testkit → core, secrets" lacks the vault, where the `KeyCache` fakes live.
Ruling: the constraint governs traits defined outside core (`SecretStore`, `KeyCache`): their fakes sit in their crate behind a feature and the testkit re-exports them, so testkit also depends on `droidless-vault` (and `droidless-agent` if it adds one); core's doubles stay in the testkit and core's own tests define private ones, as T9 says — matches the architecture rule that core never depends on the testkit — cost if wrong: duplicate fakes or a dependency cycle.

**C17** (T17). `SecretServiceStore::over(bus: Bus, …)` takes one connection while the rules open a connection and a session per operation, and the contract makes dozens of calls.
Ruling: `over` takes a connector `Box<dyn Fn() -> Result<Bus> + Send + Sync>`; the scripted service accepts a new `UnixStream::pair()` per call — matches the real adapter — cost if wrong: the contract test cannot run past its first operation.

**C18** (T10, T25, local verification). `own_session` calls `keyctl(KEYCTL_JOIN_SESSION_KEYRING)`; Docker's default seccomp profile blocks `keyctl` and `add_key`. Task 10's keyring test has no skip, and T25's tests skip silently unless `CI` is set.
Ruling: `own_session` ignores `ENOSYS` and `EPERM` from that call (documented in `docs/security.md`); run the Linux acceptance of T10 and T25 in Docker with `--security-opt seccomp=unconfined` and `CI=1`, otherwise a pass proves nothing — cost if wrong: every tool spawn fails in a container, or a false green.

**C19** (T0). `cargo deny check` at the root reads only crates some member uses; `[workspace.dependencies]` entries nobody uses, and a workspace-excluded spike, are not in the graph, so "deny prints four ok" proves nothing about the new licences or bans. The spike's own `Cargo.toml` also fails `approved-dependencies` (no `workspace = true`) in `just lanekeep` and the `lanekeep` job while it exists.
Ruling: run `cargo deny --manifest-path spikes/deps/Cargo.toml check` (all targets) and do not run `just lanekeep` between Steps 3 and 5 — it checks the graph the spike builds — cost if wrong: a licence or ban failure surfaces in T10 to T25.

**C20** (T0). The spike omits calls and features that later tasks rely on: `serde-saphyr` reading an unquoted all-digit `developer` into a `String`; `linux-keyutils` search, read, revoke and link listing (T25 `forget`, `held`); `libc` constants `SO_PEERPIDFD`, `LOCAL_PEERTOKEN`, `proc_pidinfo` and the `pidfd_open` syscall (T10); `windows-sys` `CreateNamedPipeW`, `ConnectNamedPipe`, `ReadFile`/`WriteFile`, token calls (T24), and the feature `Win32_System_IO`, which I expect those need but the list lacks (from memory, unverified).
Ruling: add those lines to the spike, and `Win32_System_IO` to the feature list if the Windows check fails without it — "the stated behaviour binds, not the name" — cost if wrong: a feature or name correction mid-T10/T24.

**C21** (T2, T10, T15, T24 acceptance). No Windows host: the `system-store` (Credential Manager) leg of T15, T24's pipe tests, and the Windows-only parts of T2 and T10 cannot run; only `cargo check` and `clippy --target x86_64-pc-windows-msvc --all-targets` plus the fake-based `chunks` tests on the Mac can.
Ruling: accept that substitute and record in the acceptance note "Windows runtime not checked: Credential Manager contract, named pipe, `cmd /C` process tests, `VirtualLock`" — it is all the machine allows — cost if wrong: a Windows-only bug found after merge.

**C22** (T14). The acceptance is "contract test passed, not skipped" against a temporary default keychain; locally that means swapping the user's default keychain, which the plan says nobody does by hand.
Ruling: run it once through a script with a `trap` that restores `login.keychain-db` as default and in the search list, and ask the user before running — otherwise defer the macOS contract run and mark it "not checked" — cost if wrong: a stranded temporary default keychain (recoverable with `security default-keychain -s login.keychain-db`).

**C23** (T30). The by-hand step needs an interactive terminal and waits 30 s at a passphrase prompt (read from `/dev/tty`, never stdin), which an agent run cannot give.
Ruling: drive it with a pty (`script -q` or `expect`) for the two prompts, or hand the step to the user — same coverage — cost if wrong: the agent's idle, sleep and lease paths are untested end to end.

**C24** (spec vs plan). The spec says the agent is "ended on sleep or screen lock"; the plan ends it on screen lock on macOS only (builder's call; Linux and Windows `status` say so).
Ruling: accept the deviation, keep the `status` wording and the `docs/security.md` recipe for a Linux screen locker, and list it in the acceptance record — logind and WTS queries are a task each — cost if wrong: a held unlock survives a screen lock on Linux and Windows.

**C25** (T6, T9 vs T27). `Never` forces `no_input`, so `Interaction::passphrase` would answer `[input]` exit 23 before T27's "registered as never prompting" `[run]` check can fire.
Ruling: `Context::confirm` and its passphrase wrapper check the registry first and fail with `Stage::Run` (a programming error, exit 2), then call `Interaction` — the registry test is the guard against this and a wrong code would hide a missing registration — cost if wrong: a wrongly registered command shows as exit 23.
