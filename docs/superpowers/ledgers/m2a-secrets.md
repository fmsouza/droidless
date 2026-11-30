# SDD ledger — plan: docs/superpowers/plans/2026-11-30-m2a-secrets.md

Spec: docs/superpowers/specs/2026-11-30-droidless-design.md (reachable).
Workspace: main checkout, branch m2/secrets (stacked on build/foundation 19cb6e3; plan commit 643ab16).
Ruling: branch is m2/secrets stacked on build/foundation, not feat/secrets from main — main has no M1 until the owner merges — cost: rename at PR time.
Ruling: tasks marked **CI** cannot push (no remote until the owner's yes). Substitute per task: `cargo check` + `cargo clippy --all-targets -D warnings` for x86_64-pc-windows-msvc and x86_64-unknown-linux-gnu (rustup targets) on the Mac; Linux tests (incl. Secret Service via gnome-keyring, kernel keyring) run in a Docker container (colima is up); Windows runtime tests are written and compile-checked but first run at the owner's first push. Temporary CI jobs the plan adds and deletes in the same task are skipped. — cost if wrong: Windows-only runtime bugs surface late, at the first push.

## Pre-flight (97 rows, table in preflight.md): 25 conflicts
P: Ruling: use `feat(core): give child processes an environment policy and streams` (66) — `committed` fails the commit hook otherwise — cost if wrong: one amended commit.
P: Ruling: the rule binds, the test sets all five — a test of four leaves one token name unprotected — cost if wrong: one untested scrub name.
P: Ruling: rename each to `outcome_when_<concrete condition>` of at most 90 characters (for example `…_shows_no_body_when_the_frame_is_formatted_with_debug`, `…_forgets_everything_when_a_lock_arrives`, `…_sends_two_attributes_when_an_item_is_put`) — the lanekeep job fails on the name — cost if wrong: red `just lanekeep` and a rename pass.
P: Ruling: end each of those tests with `// Assert` and `assert!(store.list().unwrap().is_empty())` (the contract promises a clean store) — keeps the contract functions' internal asserts and satisfies the rule — cost if wrong: red `just lanekeep`.
P: Ruling: Rust names `store: SecretsConfig` with `#[serde(rename = "secrets")]`, `Commands::Store(SecretsArgs)` with `#[command(name = "secrets")]`, and `audit` for the macOS token; the file keys and command words stay `secrets` — the rule is right for real secrets, the YAML key and command word are fixed by the spec — cost if wrong: a suppression or a rule exception later.
P: Ruling: widen T3's accepted types to those three wrappers (`Mutex`, `RwLock`, `OnceLock`, also `Arc`/`Box`) around an accepted type, with a `good/secret-fields` case — the alternative, renaming the field to dodge the rule, defeats it — cost if wrong: a rename to `key_slot`.
P: Ruling: build Windows paths as strings joined with `\` chosen from `env.os()`, and test "absolute" per `Os` (drive letter or UNC on Windows) — the test is then real on every host — cost if wrong: mark the test `cfg(windows)` and lose host coverage.
P: Ruling: second put at +6 d for 2 d (within `maximum`), assert `until == T0 + 7 d` — tests the cap, which the plan means — cost if wrong: a cap bug passes unseen.
P: Ruling: public `serve` calls a crate-private `serve_with(…, hello_timeout)`, default 10 s, tests pass 100 ms — keeps the stated interface — cost if wrong: a test sleeping 10 s.
P: Ruling: `Places` clears `idle` when it routes a put to the keyring, and the `start_agent` note says idle time does not apply; `KernelKeyring::put` keeps its usage error for direct misuse — the fallback is otherwise unreachable — cost if wrong: the keyring path is dead code.
P: Ruling: add `places_with(dirs, env, deps, keyring: Option<Arc<dyn KeyCache>>, holder: Option<Arc<dyn KeyCache>>)`; `Context::places` passes `Seams.holder`, and `start_agent` skips spawning when a holder is set — T30's tests need it — cost if wrong: rework of T26 and T30 tests.
P: Ruling: add `Context::open(adapter) -> Result<Arc<dyn SecretStore>>` that `store()` and `vault()` use, and let `migrate` call it for the target — otherwise T29 cannot be written — cost if wrong: a late interface change across T27 to T29.
P: Ruling: gate `chunks` with `cfg(any(windows, test))` and `dbus` with `cfg(any(target_os = "linux", all(unix, test)))` — keeps the Mac-run tests and a clean build elsewhere — cost if wrong: red clippy on the macOS and Linux (or Windows) legs.
P: Ruling: upper-case hex digits — the name rule is a Windows constraint (Decisions table) — cost if wrong: every contract run fails at the first `put`.
P: Ruling: `lock_exclusive` and `lock_shared` create the parent directory with `create_private_dir` first; `status` keeps deciding "not created" by the vault file — one place sets modes — cost if wrong: `put` fails on a fresh Windows or helper setup.
P: Ruling: the constraint governs traits defined outside core (`SecretStore`, `KeyCache`): their fakes sit in their crate behind a feature and the testkit re-exports them, so testkit also depends on `droidless-vault` (and `droidless-agent` if it adds one); core's doubles stay in the testkit and core's own tests define private ones, as T9 says — matches the architecture rule that core never depends on the testkit — cost if wrong: duplicate fakes or a dependency cycle.
P: Ruling: `over` takes a connector `Box<dyn Fn() -> Result<Bus> + Send + Sync>`; the scripted service accepts a new `UnixStream::pair()` per call — matches the real adapter — cost if wrong: the contract test cannot run past its first operation.
P: Ruling: `own_session` ignores `ENOSYS` and `EPERM` from that call (documented in `docs/security.md`); run the Linux acceptance of T10 and T25 in Docker with `--security-opt seccomp=unconfined` and `CI=1`, otherwise a pass proves nothing — cost if wrong: every tool spawn fails in a container, or a false green.
P: Ruling: run `cargo deny --manifest-path spikes/deps/Cargo.toml check` (all targets) and do not run `just lanekeep` between Steps 3 and 5 — it checks the graph the spike builds — cost if wrong: a licence or ban failure surfaces in T10 to T25.
P: Ruling: add those lines to the spike, and `Win32_System_IO` to the feature list if the Windows check fails without it — "the stated behaviour binds, not the name" — cost if wrong: a feature or name correction mid-T10/T24.
P: Ruling: accept that substitute and record in the acceptance note "Windows runtime not checked: Credential Manager contract, named pipe, `cmd /C` process tests, `VirtualLock`" — it is all the machine allows — cost if wrong: a Windows-only bug found after merge.
P: Ruling: run it once through a script with a `trap` that restores `login.keychain-db` as default and in the search list, and ask the user before running — otherwise defer the macOS contract run and mark it "not checked" — cost if wrong: a stranded temporary default keychain (recoverable with `security default-keychain -s login.keychain-db`).
P: Ruling: drive it with a pty (`script -q` or `expect`) for the two prompts, or hand the step to the user — same coverage — cost if wrong: the agent's idle, sleep and lease paths are untested end to end.
P: Ruling: accept the deviation, keep the `status` wording and the `docs/security.md` recipe for a Linux screen locker, and list it in the acceptance record — logind and WTS queries are a task each — cost if wrong: a held unlock survives a screen lock on Linux and Windows.
P: Ruling: `Context::confirm` and its passphrase wrapper check the registry first and fail with `Stage::Run` (a programming error, exit 2), then call `Interaction` — the registry test is the guard against this and a wrong code would hide a missing registration — cost if wrong: a wrongly registered command shows as exit 23.
Ruling: all 25 preflight rulings adopted as proposed, except C22: the Keychain acceptance that swaps the default keychain is deferred to the owner (a system setting change) and marked not checked — cost: Keychain runtime unverified until then.
Task 0: dispatched (BASE 643ab16, sonnet, agent a4ef07dd).
Task 0: implementer DONE_WITH_CONCERNS (68aecfe; API notes in task-0-api-notes.md: scrypt Params 3 args; Keychain via passwords::set_generic_password_options + update_item for comment/label; Nonce::<U12>; Windows calls compile-only). Real Keychain spike item cleaned up (verified absent). Review dispatched.
Task 0: Ruling: spec ❌ on Win32_System_IO is the controller's C20 ruling (named pipes in Task 24), not a defect — cost: one unused feature if Task 24 doesn't need it (Task 24 removes it then).
Task 0: minor (deferred → Task 10/12): libc and sha2 reason comments name wrong uses; fix the comments in the task that first uses each crate.
Task 0: complete (commits 643ab16..68aecfe, review clean)
Task 1: dispatched (BASE 68aecfe, sonnet).
Task 1: DONE_WITH_CONCERNS 0878139 (child_env case left to Task 2; no fixture for current_exe).
Task 1: minors (deferred): merged "// Arrange / Act" header in env_test current_program test; os test asserts two behaviours; no docs on Os/os()/from_pairs. Carry child_env case-insensitivity into Task 2.
Task 1: complete (commits 68aecfe..0878139, review clean)
Task 2: dispatched (BASE 0878139, opus).
Task 2: DONE_WITH_CONCERNS abc7afb (10ms poll w/ timeout; stdin thread not joined; 1 rename; win child = ping).
Task 2: review spec ✅, quality 1 Important (scripted runner doesn't refuse Captured spawn / Null run). Fix round 1 sent to implementer.
Task 2: minor (deferred): kill_tree may hit a reused pid and runs for Trusted/Empty; Windows Null creation_flags overwrite pre_spawn's; read_to_end regrows Zeroizing buffer leaving unwiped copies; std::thread::spawn can panic (use thread::Builder); try_wait failure leaves child unreaped, wait failure uses start_error's PATH fix, failed kill dropped silently; spawn-at-once test untimed; no test for early-exit child with grandchild holding pipes; dropped spawned child → zombie undocumented.
Ruling: cargo's unused_workspace_dependencies warnings from Task 0's pre-admitted crates are accepted until each crate's first use; M2's final review checks none remain — M1 Ruling 4's "no cargo warning" holds at milestone end — cost: noisy builds for a few tasks.
Task 2: fix round 1/5 (1 addressed, 0 open; commits abc7afb..027e2b2). minor (deferred): long doc line on ScriptedProcessRunner; stream-check helpers lack direct core tests.
Task 2: complete (commits 0878139..027e2b2, review clean after 1 round)
Task 3: dispatched (BASE 027e2b2, sonnet).
Task 3: DONE_WITH_CONCERNS 738f632 (secret_key explicit; restricted-methods misses methods inside macro args).
Task 3: review spec ✅, 1 Important (restricted-methods misses method calls inside macro token trees). Fix round 1 sent.
Task 3: minor (deferred → whoever first hits it, else M2 final review): secret-fields false positives on `max_tokens: u32`, `has_password: bool`, `keystore: PathBuf`, `Token(String)` tokenizer, config section `secrets`/`keystore` (skip bool/int/Path/PathBuf/Duration types); rejects &[Secret], [Secret;N], HashMap<_,Secret>; misses private_key_pem, apikey, signing_key, APIKey tuple; macro-call value paths flag `std::env::VarError::NotPresent` in matches!; restricted-methods name-only (flags own Stopwatch::elapsed, misses Instant::elapsed(&t) UFCS and turbofish); several older no-restricted-calls fixtures lack .expect.
Task 3: fix round 1/5 (2 addressed, 0 open; commits 738f632..dd3a4e1). minor (deferred): stripLiterals strips `//` before strings, so "http://…" in a macro string hides the rest of the line (calledPaths and restricted-methods).
Task 3: complete (commits 027e2b2..dd3a4e1, review clean after 1 round)
Task 4: dispatched (BASE dd3a4e1, sonnet).
Task 4: DONE fc714fa.
Task 4: minor (deferred): Secret doc overclaims (serde_json escape scratch not zeroized); visit_string/visit_byte_buf untested; set_wall test starts at monotonic ZERO; deserialize_any rejects non-self-describing formats.
Task 4: complete (commits dd3a4e1..fc714fa, review clean)
Task 5: dispatched (BASE fc714fa, sonnet).
Task 5: DONE_WITH_CONCERNS 1aa6d73 (umask not settable; no parent fsync; Windows: reparse-only).
Task 5: review: 2 Important (errors without fix; partial file left by write_new_private). Ruling: golden rule 8 (every error has a fix) binds over the brief's cause-only wording — cost: none.
Task 5: minor (deferred): write_atomic removes the temp on AlreadyExists (not ours) and names the .tmp path; read_secret follows symlinks (TOCTOU after check_private) and std::fs::read's buffer isn't zeroized on error; Windows: no ACL, runtime dir must be in the profile — say so in docs/security.md (Task 32); existing dir accepted whatever its mode; no parent fsync after rename; umask test doesn't set umask; lock tests weak (no shared-vs-exclusive check, 0700 of new dir unasserted); one test with two acts; no renamed-std::fs fixture.
Task 5: fix round 1/5 (2 addressed, 0 open; commits 1aa6d73..fe42138). minor (deferred): removal error swallowed; generic fallback fix text; random test checks via helper not OsRandom::fill.
Task 5: complete (commits fc714fa..fe42138, review clean after 1 round)
Task 6: dispatched (BASE fe42138, opus).
Task 6: DONE_WITH_CONCERNS 6f33394 (Store/SecretsCommand naming; droidless secrets → help exit 64; expect(dead_code) on Settings fields until T28-30).
Task 6: Ruling: bare `droidless secrets` prints the group's help to the messages and exits 64 (as bare `droidless`) — a group alone is an incomplete command, matching clap's default and xless — cost: none.
Task 6: minor (deferred): Messages::line uses writeln! (two writes; use one write_all); poison recovery untested; help-as-error not `[stage] cause — fix`; `--json --help` writes plain help to stdout; help write failure says "result"; prompts_of falls back to Never; output.rs ↔ interaction.rs mutual import.
Task 6: complete (commits fe42138..6f33394, review clean)
Task 7: dispatched (BASE 6f33394, sonnet).
Task 7: DONE_WITH_CONCERNS ccfd19e. Ruling: implementer wrote tests and code together (no red run) — accepted for pure table-driven functions whose tests are the plan's rules; no rework — cost: TDD discipline gap on one small task; reinforced in later dispatches.
Task 7: review 1 Important (parse_date panics on SystemTime overflow, e.g. year 1 on Windows). Fix round 1 sent.
Task 7: minor (deferred): rfc3339 of pre-epoch sub-second instant truncates instead of flooring; no leap-century / pre-1970 / round-trip tests; macOS runtime = TMPDIR verbatim (callers must make a private 0700 subdir — carry to Task 21/26 agent socket); relative/empty HOME says "not set"; one dirs test mixes concerns.
Task 7: fix round 1/5 (1 addressed, 0 open; commits ccfd19e..8b23db0). minor: overflow test only proves no panic on Windows.
Task 7: complete (commits 6f33394..8b23db0, review clean after 1 round)
Task 8: dispatched (BASE 8b23db0, sonnet).
Task 8: DONE f23b40c.
Task 8: review 1 Important (serde-saphyr error is a multi-line snippet echoing file values). Fix round 1 sent.
Task 8: minor (deferred): echoed values unbounded in length; helper names `.`, `..`, `-x` pass; refusal table asserts prefix only; no tests for invalid UTF-8, wrong-typed bool, non-map top level. Ruling: idle > duration / idle > maximum stay accepted — spec silent, duration and maximum still cap the unlock — cost: a confusing but harmless config.
Task 8: fix round 1/5 (1 addressed, 0 open; commits f23b40c..7bcad89). Probe: saphyr short messages carry no values; only unknown key names echo. minor: no test for a value type mismatch.
Task 8: complete (commits 8b23db0..7bcad89, review clean after 1 round)
Task 9: dispatched (BASE 7bcad89, sonnet).
Task 9: DONE_WITH_CONCERNS b169da2 (tty path untested; rpassword buffer copies unwipeable; methods in passphrase.rs).
Task 9: minor (deferred): Interrupted maps to "this would ask"; short passphrase detected only after both entries; partial line + EOF accepted as a passphrase; no multibyte length test.
Task 9: complete (commits 7bcad89..b169da2, review clean)
Task 10: dispatched (BASE b169da2, opus).
Task 10: DONE_WITH_CONCERNS cda5bc6 (sys tests may read env; unsafe-confined reads comment blocks; macOS still_there uses saved token; Linux fallback can't catch pid reuse <6.5; audit_token→identity).
Task 10: review: 1 Critical (plan-mandated: proc_pidinfo EPERM on root-owned session leader → terminal() fails for every Terminal.app caller), 2 Important (LOCAL_PEERTOKEN is live, ENOTCONN branch trusts saved token = PID-reuse path; plan-mandated: Linux fallback's 2nd SO_PEERCRED is cached → no-op).
Task 10: Ruling: C1 — read the leader's start time via sysctl KERN_PROC_PID (kp_proc.p_starttime) instead of proc_pidinfo — the spec's "granted terminal" check must work for normal terminals; the plan named one API — cost: none.
Task 10: Ruling: I2 — on Linux without SO_PEERPIDFD (kernel < 6.5) `peer` returns ErrorKind::Unsupported; the agent then is not used and unlock routes to the kernel keyring (Task 25/26 must take "peer pin unsupported" as a trigger) — owner ruling 1 says the pin is what makes the terminal rule hold; a fake pin is worse than none — cost if wrong: on Ubuntu 22.04/Debian 12/RHEL 9 the unlock lives in the kernel keyring rather than the agent.
Task 10: minor (deferred): pid 0 from another PID namespace → reject; kill_group must precede reaping (doc); cloned socket keeps connection alive; getsockopt returned length unchecked; selftest compares only rust+clippy tables and needs Python ≥3.11 tomllib; keyring test should check EACCES by serial; screen_locked test cannot fail.
Task 10: fix round 1/5 (3 addressed, 0 open; commits cda5bc6..189ce74). minor (deferred): 648 kinfo_proc size twice, name it once; wrong message for odd lengths; EINVAL also hides malformed calls (fails closed); possible narrower macOS PID-reuse path when the sender exits while another process holds the socket — final review to check.
Task 10: complete (commits b169da2..189ce74, review clean after 1 round)
Task 11: dispatched (BASE 189ce74, sonnet).
Task 11: DONE_WITH_CONCERNS 4e7916e. Ruling: contract.rs (test-support code under the `contract` feature) may unwrap/expect/index/panic, allowed by a file-level clippy allow and a lanekeep no-unwrap allow for that one file — it is a test harness that real adapters' tests call; panicking is how it fails — cost: one non-test file exempt from the no-panic rule, compiled only with the feature.
Task 11: review spec ✅, 6 Important (no drop-guard; prefix-wide leftover check races; weak concurrency check; tautological step-4 assert; size/empty rules not in contract; describe escaping unpinned). Fix round 1 sent with all.
Task 11: Ruling: contract step 4 "nothing of another program" is tested per adapter (each adapter test seeds a foreign item), not in the trait-level suite — the trait cannot seed foreign items — cost: each adapter task must remember it (carry into Tasks 14, 15, 17, 18 dispatches).
Task 11: minor (deferred): from_description accepts missing developer/expires; errors echo raw untrusted text (newlines); assert_eq on 64 KiB Vec prints it all; no negative test that the suite fails on a broken store; one memory test acts in Assert.
Task 11: fix round 1/5 (5 addressed + I4 by ruling, 0 open; commits 4e7916e..05f9af2). minor: step 7 count check weaker (>=1); put never interleaved with list/remove; scope hides thread panic message.
Task 11: complete (commits 189ce74..05f9af2, review clean after 1 round)
Task 12: dispatched (BASE 05f9af2, opus).
Task 12: DONE_WITH_CONCERNS 916d9dc (KDF error lacks a fix; verify_key reuses wrong-passphrase text; remove_entry can't refuse newer-reader files → Task 13 checks writable()).
Task 12: Ruling: the KDF-range error gets a fix (`— the file is damaged or was not written by droidless; restore it from a backup`) — golden rule 8 binds over the brief's text — cost: none. Folded into the review's fix round.
Task 12: review spec ✅, quality Approved (crypto sound). The KDF-error fix part (ruled) is carried into Task 13's dispatch as a one-line change.
Task 12: minor (deferred): version/minimumReaderVersion not in any AAD (lowering allows a downgraded write); entry/file rollback undetectable and rewrap keeps the data key → state in docs/security.md threat model (Task 32); parse accepts duplicate entry names; no test refusing duplicate wrappedKey/entries keys; altered-field test asserts stage only; derive returns key by value; tests went red/green as one batch.
Task 12: complete (commits 05f9af2..916d9dc, review clean)
Task 13: dispatched (BASE 916d9dc, opus).
Task 13: DONE_WITH_CONCERNS 47ee359 (KDF fix ruling), 05f5174.
Task 13: Ruling: `VaultLocation::check(&self, user_id: u32)` takes the injected user id (the brief's no-arg form would read the OS around the seam) — cost: one signature differs from the plan; later tasks use this one.
Task 13: Ruling: the fake KeyCache stays in store_test.rs — the testkit must not depend on the vault crate (C16 allowed it, but a local fake is simpler) — cost: none.
Task 13: review spec ✅, 1 Important (forget() failure after passwd returns raw error). Fix round 1 sent (+ hold key after unwrap_key).
Task 13: minor (deferred): new_vault runs scrypt under the exclusive lock; key mutex held while the user types (status on another thread waits); no tests for two concurrent inits or get→put→remove asking once; umask test name overclaims; clock unused.
Task 13: fix round 1/5 (2 addressed, 0 open; commits 05f5174..4ca3f31).
Task 13: complete (commits 916d9dc..4ca3f31, review clean after 1 round)
Task 14: dispatched (BASE 4ca3f31, sonnet). Real-Keychain contract run deferred to owner (C22).
Task 14: DONE_WITH_CONCERNS 419db06 (locked always None; put is two Keychain steps + in-process mutex → cross-process interleave possible; CI job unverified).
Task 14: review 1 Important (two-step put tears across processes / remove / Ctrl-C; the in-process mutex hides it from the contract). Ruling: adopt core-foundation 0.10 (already in the lockfile via security-framework) for a single atomic update_item; drop the mutex — the alternative leaves a torn-entry window on every put — cost: one more approved crate (no new code in the build). Fix round 1 sent with 4 cheap minors.
Task 14: minor (deferred): CI restore step hard-codes login.keychain-db instead of restoring the previous default.
Task 14: fix round 1/5 (1 addressed, 0 open; commits 419db06..e06e60b). minor (deferred, final review to weigh): get's value read is unscoped while attribute reads are scoped to the default keychain; update_item with keychains() scope + CFData unverified until owner run.
Task 14: complete (commits 4ca3f31..e06e60b, review clean after 1 round)
Task 15: dispatched (BASE e06e60b, opus).
Task 15: DONE_WITH_CONCERNS ba2a0dd (Windows code compile-only; 513 writes for 1 MiB; failed put cleans its chunks; blobs zeroed).
Task 15: minor (deferred): cleanup after failed put untested; a head write that errors after succeeding → cleanup deletes live chunks → entry reads incomplete; inline value's sha256 in plain Strings (crackable for short secrets — keep in Secret or skip hash inline); list/status decode inline secrets (doc says "opens no secret"); status during put counts new chunks as leftovers; windows.rs:92 zeroing should be volatile/zeroize; ≤1 KiB value with big metadata refused while 1025 B accepted (plan-mandated). Watch 1 MiB contract (513 writes) vs 15-min CI timeout.
Task 15: complete (commits e06e60b..ba2a0dd, review clean)
Task 16: dispatched (BASE ba2a0dd, opus).
Task 16: DONE_WITH_CONCERNS a195b20 (1122 code lines; AddMatch after prompt starts → race; no overall deadline; sender-field bug fixed).
Task 16: review spec ✅, 2 Important: (1, plan-mandated) a prompt's Completed signal is lost before AddMatch and while call() skips non-replies; (2) peer-closed / connect-failed / auth line too long / over-16-MiB errors carry no fix (rule 8).
Task 16: Ruling: split the signal wait — `subscribe(&Match)` (AddMatch, waits for its reply) before the triggering call; `call()` keeps matching signals in a bounded pending queue; `wait_signal(&Match, budget)` drains it first; Task 17 runs subscribe → Prompt → wait_signal — the plan's one-step design loses fast prompts, which the spec's unlock flow cannot tolerate — cost: one more Bus method than the plan.
Task 16: Ruling: every D-Bus error gets a fix (rule 8 binds; the brief's texts were incomplete, not exempt) — cost: none.
Task 16: Ruling: fold into round 1 the minors Task 17 builds on or that are one-liners: overall deadline from Clock::monotonic per call / own budget for wait_signal; Bus marked broken after any I/O error; signals matched by sender; DATA/ERROR auth answers named truly; signature >255 refused; message type 0 / header field 0 refused; sub-second timeouts not printed "0 s"; a test for a peer closing mid-message — cost: a larger round.
Task 16: minor (deferred): OK GUID not checked against the address (optional in the D-Bus spec).
Task 16: minor (deferred): no framing tests for wrongly typed header fields or non-zero padding; property-test bound unchanged; sender name pinned at subscribe (a service restart waits out the budget).
Task 16: fix round 1/5 (2 addressed + 7 folded minors addressed, 0 open; commits a195b20..ee21898).
Task 16: minor (deferred): set_read_timeout error swallowed on every OS, not only macOS EINVAL; a wait_signal timeout marks the Bus broken (fine: one connection per operation); duplicate subscribe adds a second entry.
Task 16: complete (commits ba2a0dd..ee21898, review clean after 1 round)
Task 17: dispatched (BASE ee21898, opus). C3/C4/C17 carried; local substitutes: Docker unit run + Docker gnome-keyring system-store run.
Task 17: DONE_WITH_CONCERNS aa99ec0 (gnome-keyring 48 race: Ping + ReadAlias retry before OpenSession; 25 s per-call timeout; replace proven in Docker, no fallback; touched Task 16 visibility).
Task 17: review spec ✅ quality approved, 0 Critical/Important.
Task 17: Ruling: accept the Ping + ReadAlias-retry before OpenSession (gnome-keyring 48 race; bounded, no sleep, harmless on other services) and the 25 s per-call timeout (libdbus default) — cost if wrong: one extra round trip per operation.
Task 17: minor (deferred): NoSuchObject mid-list/get/remove fails the op instead of treating the item as gone (needs peer_error to expose the name); tests missing for two "/" answers → no OpenSession, CreateItem returning a prompt, no-terminal text, metadata with spaces; Linux CI legs unverified on GitHub (Docker: Debian, gnome-keyring 48).
Task 17: complete (commits ee21898..aa99ec0, review clean)
Task 18: dispatched (BASE aa99ec0, sonnet). C4, C15 carried; $XL = ~/projects/personal/xless.
Task 18: DONE_WITH_CONCERNS a92e062 (symlinked helper refused: owner_and_mode doesn't follow links; not-found only for get; Windows compile-only).
Task 18: review spec ✅ (letter), 1 Important: owner_and_mode lstats, so a symlinked helper is always refused on Linux and its target never checked on macOS.
Task 18: Ruling: resolve links — check the PATH dir and the link (owner), then canonicalize and check the resolved target and its parent with the same rules, then run the resolved path; add `fs::canonicalize` to droidless-core fs.rs — refusing links breaks Homebrew/Nix installs and checking the link alone defeats the spec's "writable by you alone" — cost: one more fs function.
Task 18: Ruling: fold cheap minors into round 1: a PATH match must be a regular executable file; metadata parse errors from helper output quote nothing; dedupe the prefix format; tests for symlink (good target, world-writable target), description escaping with `"`/control chars, first match across two PATH dirs — cost: none.
Task 18: minor (deferred): serde_json scratch buffer for escaped values and failed decode's partial Vec are unwiped; remove fetches the whole secret to test existence; ancestors of the helper dir unchecked, check runs once in new(); lock held up to 240 s in remove; not-found text on non-get verbs counts as failure.
Task 18: fix round 1/5 (1 Important + folded minors addressed, 0 open; commits a92e062..7188810). Added fs::canonicalize, fs::is_executable_file.
Task 18: minor (deferred): resolve_helper canonicalizes twice (check vs run could differ if a link is swapped between) — check `program` directly.
Task 18: complete (commits aa99ec0..7188810, review clean after 1 round)
Task 19: dispatched (BASE 7188810, sonnet).
Task 19: DONE af1c918.
Task 19: review spec ✅ (brief), 1 Important: a remembered system adapter of another OS (state file copied via dotfiles) is probed and may be returned or give a misleading migrate error.
Task 19: Ruling: before probing, a remembered system adapter ≠ system_adapter(os) is a [config] error naming the state file as copied from another system; fix "delete <path>, or set secrets.backend to vault"; no probe, no fall-through, no migrate hint — the old store is unreachable and the spec forbids a silent switch — cost: none.
Task 19: Ruling: fold minors: other-system fix text says "auto or vault" (helper needs setup), test asserts it; exhaustive match instead of `_ => "Linux"`; tests for rule 2 beating rule 3, remembered helper not probed, rule 4 probes system_adapter(os), empty/non-UTF8 state file; confirm create_private_dir tightens an existing 0755 dir — cost: none.
Task 19: carry to Task 27: when secrets.backend names an adapter other than the remembered one, print a note that the remembered store's entries stay there and name `droidless secrets migrate` (rule 1 stands; explicit config is not silent, but entries are stranded).
Task 19: minor (deferred): since:0 on a pre-epoch clock.
Task 19: minor (deferred): create_private_dir leaves an existing loose (0755) state dir loose; the state file is 0600 (pinned by test).
Task 19: fix round 1/5 (1 Important + folded minors addressed, 0 open; commits af1c918..800173c). choose() takes state_file: &Path; state_file(dirs) exported.
Task 19: minor (deferred): remembered/remember join STATE_FILE themselves instead of calling state_file() (same path today).
Task 19: complete (commits 7188810..800173c, review clean after 1 round)
Task 20: dispatched (BASE 800173c, sonnet).
Task 20: Ruling: the _FILE unreadable error gains "— check the path and its permissions" (rule 8; brief text had no fix); rescue error takes only the store error's cause; a failed migrate leaves earlier copies in the target and says so in the fix — cost: none.
Task 20: DONE_WITH_CONCERNS f07693a, 0b07785 (Error::cause added; empty NAME_FILE treated as unset; DROIDLESS_NO_SECRET_STORE read via env.get).
Task 20: review spec ✅, 3 Important: rescue always lost on Windows (runtime dir never exists, no fallback); migrate read-back failure leaves an uncounted copy and a false "nothing was copied"; fs::read/read_secret grow unwiped buffers on pipes and have no size cap (/dev/zero).
Task 20: Ruling: empty NAME_FILE = unset (spec silent; matches rule 1 and CI usage); add a test — cost: none.
Task 20: Ruling: rescue uses dirs.runtime only when it exists as a private dir, else <data>/rescued (0700) — the brief's "when there is none" read None only; Windows always has Some — cost: none.
Task 20: Ruling: fs::read_secret reads into a Zeroizing buffer reserved up front to a cap (the store's max value size + 1) and refuses more with [config] … — fix; no realloc — cost: a _FILE over the cap is refused.
Task 20: Ruling: fold minors — Env::no_secret_store() accessor (shares process.rs's constant); removal failure part-way returns an error naming removed/kept; remove Ok(false) not counted as removed — cost: none.
Task 20: minor (deferred): OS error obtained by stripping the path from fs's message (private format coupling).
Task 20: fix round 1/5 (3 Important + 3 folded minors addressed, 0 open; commits 0b07785..76cf927). Added fs::is_dir, Env::no_secret_store, read_secret(path, max).
Task 20: minor (deferred): secret.rs — `from_zeroizing` inserted between `expose` and its doc comment (expose undocumented, from_zeroizing has two docs).
Task 20: complete (commits 800173c..76cf927, review clean after 1 round)
Task 21: dispatched (BASE 76cf927, sonnet). C3, C8 carried; malformed text gains a fix.
Task 21: DONE_WITH_CONCERNS fbcedf7 (idle from Hold.idle; expiry keeps grants, put on empty store clears its old grants; put with a different key → NotGranted; join with nothing → NotHeld; two brief tests use idle: None).
Task 21: carry to Task 22: body-field codecs (u32-prefixed byte strings, BE integers) live in wire.rs as pub fns with tests.
Task 21: review spec ✅, 1 Important: SystemTime + Duration overflow panics (state.rs:143,150,171); one same-user Put with a huge idle kills the agent (panic=abort).
Task 21: Ruling: checked_add everywhere, overflow → TooLong, with a test; fold minors: put whose end is already past → TooLong; join and get drop expired items first; fix test name at state_test.rs:105 and the Act inside Assert at :398; architecture.md rows for sys, secrets, vault → present — cost: none.
Task 21: carry to Task 22: the server calls tick(now, awake, screen_locked) before handling every request, so a Get after a wake or screen lock never gets the key.
Task 21: minor (deferred): grants of closed terminals never pruned (Full possible on a long hold; plan-mandated refuse); clean EOF before the header reported as malformed.
Task 21: Ruling: join takes `now` (join(caller, store_id, key, now)) so it can drop expired items — cost: one parameter more than the plan; Tasks 22/23 pass it.
Task 21: carry to Task 23: a put with a different key while one is held is NotGranted (e.g. after `secrets passwd`); the client must lock (or forget that store) then put, never leave the old key held.
Task 21: fix round 1/5 (1 Important + folded minors addressed, 0 open; commits fbcedf7..6ef02b9).
Task 21: minor (deferred): put grants before the TooLong checks, so a refused put leaves a grant (cleared by the next put on an empty store; can fill MAX_GRANTS).
Task 21: complete (commits 76cf927..6ef02b9, review clean after 1 round)
Task 22: dispatched (BASE 6ef02b9, opus). C9 (serve → serve_with without process hardening for tests), tick before each request, body codecs in wire.rs, join(now).
Task 22: DONE_WITH_CONCERNS dd785c5 (serve returns up to one tick after stop — keys wiped, socket removed at once; Stream::set_read_timeout added; leave_session failure ignored; no connection cap; stale-socket bind race). Linux kernel 6.8 in Docker, SO_PEERPIDFD real.
Task 22: Ruling: accept the stop rule "nothing held after the request AND (tick said Exit OR request was Lock)" over my literal "stop on Exit" — mine would drop a just-put key at the 60 s first-key edge — cost: none.
Task 22: review spec ✅, 2 Important: (1) writes have no timeout and ignore stop → a non-reading same-user peer blocks a thread forever, serve never returns, a key copy outlives Lock; (2) the other-user close and still_there guards are untested (deleting either passes all tests).
Task 22: Ruling: fold minors 3 (stop() wipes keys; answer checks the stop flag under the state guard), 5 (cap concurrent connections at 32, refuse the rest by closing; per-request read deadline 10 s after Hello), 7 (a deterministic test that a Get after a sleep-sized wall jump is Refused), 10 (4 KiB Hello limit test) — cost: a larger round.
Task 22: minor (deferred): first `Hello lease` sender owns the lease (same user only); stale-socket bind/remove/wake compare-then-act race — compare (dev, ino); /tmp/droidless-agent-<uid> fallback can be squatted by another user (fails safe).
Task 22: ⚠ for Task 23: the client must check the endpoint dir (check_private) when it comes from DROIDLESS_SESSION.
Task 22: carry to Task 23: connect the lease connection (Hello lease) right after spawning the lease agent; serve_with takes Timeouts{hello,idle,write}; the lease connection has no idle limit.
Task 22: fix round 1/5 (2 Important + 4 folded minors addressed, 0 open; commits dd785c5..51767d9). Ticker in 100 ms steps; serve returns ~100 ms after stop.
Task 22: minor (deferred): Act work inside Assert at server_test.rs:919-921; FakeListener fix text "none" (test only); same-user peers can pin 32 × 256 KiB.
Task 22: complete (commits 6ef02b9..51767d9, review clean after 1 round)
Task 23: dispatched (BASE 51767d9, opus). Carried: endpoint check even from DROIDLESS_SESSION; LeaseGuard is the first connection; Put refused for another key → config error; answering = Hello/Welcome.
Task 23: DONE_WITH_CONCERNS 25145e3 (agent not spawned in its own session: process seam applies the pre-spawn hook only to Tool/Only children; lease path collision unchecked; client answer timeout 5 s).
Task 23: review spec ✅, 1 Important: forget swallows a failed Lock (Welcome then timeout/refuse/garble → skipped; non-private dir → Ok(0)); the vault's passwd warning relies on forget erroring.
Task 23: Ruling: forget skips only "no agent here" (connect refused / no socket); after Welcome any failure is an error; a non-private dir is an error; a missing dir is Ok(0) — cost: none.
Task 23: Ruling: fold minors — core process.rs runs the pre-spawn hook for Streams::Null spawns too (as the Windows branch does), doc + recording-hook test; start checks the lease path is free before spawning; start's tries use a short per-try answer timeout (200 ms) so the 5 s budget holds; TooLong/TooLarge texts fixed; start/start_lease refuse an endpoint of the other kind — cost: a core change inside an agent task.
Task 23: carry to Task 27/30: the CLI's ProcessRunner must be built with hooks wiring droidless_sys::unix::own_session (with_hooks has no caller yet); __agent arguments in cli.rs:81 are still empty.
Task 23: Ruling: start_lease takes `random: &dyn Random`; AgentClient::endpoint() added — cost: one parameter more than the plan; Task 30 passes it.
Task 23: Ruling: a bare Refused answer to Lock counts 0 (only a stopping agent sends it; its keys are already wiped) — two simultaneous `droidless lock` runs must not report failure — cost: none.
Task 23: minor (deferred): lease name can be taken between the free check and bind (32-bit collision in a tiny window); full fix: a distinct Welcome body for a granted lease.
Task 23: fix round 1/5 (1 Important + 5 folded minors + Refused-to-Lock ruling addressed, 0 open; commits 25145e3..3379656).
Task 23: minor (deferred): post-Welcome failure tests cover only a hang-up (no Refused-with-reason, timeout, garbled count); one try can take ~400 ms (read+write 200 ms each); is_free connects without a timeout.
Task 23: complete (commits 51767d9..3379656, review clean after 1 round)
Task 24: dispatched (BASE 3379656, opus). C21 compile-only; ruling: overlapped I/O for pipe timeouts; endpoint check on Windows = pipe-name form + SID match.
Task 24: DONE_WITH_CONCERNS 8e6777f (Windows runtime never run; wake via event; still_there reopens PID; lease listing via \.\pipe\ may fail → skip).
Task 24: review spec ✅ quality approved-with-fixes, 1 Important: std's Windows spawn always inherits handles, so the detached agent inherits the CLI's inheritable handles (CI/PowerShell stdout pipe) and readers hang until the agent exits.
Task 24: Ruling: before a detached (Streams::Null) spawn on Windows, clear HANDLE_FLAG_INHERIT on the process's std handles through a droidless-sys function (SetHandleInformation) — std duplicates child stdio itself, so other spawns are unaffected; fold minors: never retry a timed-out write (drop the connection), still_there holds the process handle opened at accept, tests get bounded waits and a truthful name for the PID-0 case — cost: none.
Task 24: minor (deferred): a failed replacement instance can let the pipe name vanish (squatting = DoS only); 600 ms busy-window test may flake; elevated clients refused (fails closed).
Task 24: fix round 1/5 (1 Important + folded minors addressed, 0 open; commits 8e6777f..a73b71c).
Task 24: minor (deferred): a stalled client delays the old listener's exit up to 5 s — a relaunched agent's bind can fail in that window (START_WAIT 5 s just covers it); PID reuse between GetNamedPipeClientProcessId and OpenProcess; the inheritance test changes process-wide state (safe under nextest).
Task 24: Windows runtime not checked (C21): named pipe, overlapped I/O, handle inheritance — owner's Windows CI leg.
Task 24: complete (commits 3379656..a73b71c, review clean after 1 round)
Task 25: dispatched (BASE a73b71c, sonnet). C10 (put keeps usage error; Task 26 clears idle), C18 (Docker seccomp=unconfined, CI=1), C20 (linux-keyutils API gaps reported).
Task 25: DONE_WITH_CONCERNS 2a4a4d4 (until kept in the description droidless:<id>:<until>; .config/nextest.toml serializes keyring tests; two-syscall window with default perms; works() true in Docker seccomp=unconfined).
Ruling: controller commit 8-line lockfile bump `build(deps): move off the yanked sha2 0.11.2` (sha2 0.11.2 was yanked upstream; cargo-deny failed the gate) — environment change, not a review fix; verified by `just check` green — cost: none.
Task 25: review spec ✅, 2 Important: (I1) add_key with default perms — a crash before set_perms leaves a same-uid-readable key with no timeout; (I2) tests' forget revokes every droidless:* key in the developer's real session keyring and count asserts fail if one exists.
Task 25: Ruling I1: add a placeholder payload, set_perms + set_timeout, then update with the real key (if linux-keyutils lacks update, say so and use the nearest equivalent) — cost: two more syscalls.
Task 25: Ruling I2: a crate-private constructor targets a given keyring; tests create a fresh keyring linked under the session keyring, run against it, and revoke it at the end — real code still uses the session keyring; drop the nextest group and mutex if no longer needed — cost: none.
Task 25: Ruling: fold minors M1 (read errors → error; a read longer than the length → error), M2 (works() exercises set_perms/set_timeout/read/get_links), M3 (cap measured from now, not typed_at), M4 (newest until wins; foreign keys whose suffix is not digits skipped), M5 (more than 1024 links → error), M6 (doc: readable by processes of the login session), M7 (an expired key during forget is not an error) — cost: none.
Task 25: Ruling: tests use the thread keyring (linux-keyutils 0.2.5 cannot create a keyring; no unsafe outside sys) with a drop guard — meets I2's aim (never the session keyring) — cost: none.
Task 25: fix round 1/5 (2 Important + 7 folded minors addressed, 0 open; commits 2a4a4d4..4909aae incl. controller f30c5c8).
Task 25: minor (deferred): a concurrent get between add_key(placeholder) and update returns the 1-byte placeholder (same session only; get could skip a 1-byte payload); M5 untested.
Task 25: complete (commits a73b71c..4909aae, review clean after 1 round)
Task 26: dispatched (BASE 4909aae, sonnet). C10, C11, pin-unsupported probe → keyring, fix text for 'nothing can hold'.
Task 26: DONE_WITH_CONCERNS 0ff8f85 (no passphrase env var in spec → fix text says type it each time or use a system store; pin probe injectable via places_pinned; places creates the agent dir on every call).
Task 26: review spec ✅, 1 Important: where the kernel cannot pin, a lease start fails only after ~5 s with "the unlock agent did not start — run droidless unlock again" (misleading); the probe is private so `session` cannot pre-check.
Task 26: Ruling: one shared pub probe `kernel_pins_callers()` (dedupe stream.rs/cache.rs); `start` and `start_lease` check it before spawning and fail with a clear [config] error whose fix names `droidless unlock` (keyring fallback); test with pinned=false — cost: none.
Task 26: Ruling: fold minors — defer agent-dir creation and the keyring works() probe until start_agent/put need them (read-only commands create nothing); a smoke test of the real places(); fix text also names NAME / NAME_FILE variables for build tools and CI — cost: none.
Task 26: minor (deferred): an Err from the agent's get skips the keyring (kept: hiding agent errors is worse); a put to the agent leaves an older keyring entry so held may list one unlock twice.
Task 26: fix round 1/5 (1 Important + folded minors addressed, 0 open; commits 0ff8f85..f9e00db).
Task 26: minor (deferred): the real-places smoke test assumes none()==None (fails on Linux < 6.5 without a working keyring); none() triggers the keyring probe.
Task 26: complete (commits 4909aae..f9e00db, review clean after 1 round)
Task 27: dispatched (BASE f9e00db, opus). C11, C12, C25, Task 19 migrate note, Task 23 hooks wiring.
Task 27: DONE_WITH_CONCERNS 4750c7a (places() in prod, places_with(None, holder) in tests; serde/serde_json deferred to first use; sys::unix::group_has_a_process added; mod context dead_code expect until Task 28).
Task 27: carry to Task 28: remove `#[cfg_attr(not(test), expect(dead_code))]` on `mod context;` and add serde/serde_json when first used.
Task 27: carry to Task 29: `secrets migrate --to <x>` must take as source the remembered store when it differs from the chosen one (so the Task 19 note's command works); the note's command text must match.
Task 27: review spec ✅, 1 Important: app.rs:77 builds a Context for `__agent` too; the agent runs with EnvPolicy::Empty, so Dirs::from_env fails (HOME unset) and the agent dies — breaks unlock.
Task 27: Ruling: dispatch `__agent` before building a Context (it needs none; its endpoint comes by argument) — cost: none.
Task 27: Ruling: fold minors — probe the system store with the adapter's probe() (opens, never searches/prompts) instead of status(); a state-file write failure after a stored put is a warning message, not Err (no needless rescue); the unlock hint only when the command succeeded; Seams::real defers a current_exe failure to first use so --help works; tests for hint suppression (unlock/session, places none) — cost: the brief's "status is the probe" replaced by probe(), per the spec's "probe triggers no prompt".
Task 27: minor (deferred): vault() hands out the raw VaultStore so a put through it never remembers (all puts go through store() today).
Task 27: carry to Task 30: call context.program()? before start_agent / start_lease (an unknown program gives places() an empty path).
Task 27: fix round 1/5 (1 Important + 5 folded minors addressed, 0 open; commits 4750c7a..881ce91). SecretStore::probe() added (default via status()).
Task 27: minor (deferred): HelperStore::probe doc says "reads no entry" but lists entries (scan); --help with an unknown program untested directly.
Task 27: complete (commits f9e00db..881ce91, review clean after 1 round)
Task 28: dispatched (BASE 881ce91, sonnet). C3 rename; hint test uses a vault command of this task (export is Task 29); remove dead_code expect; screenLock by env.os().
Task 28: DONE_WITH_CONCERNS c8144a4 (locked from VaultStore::status; screenLock config-first; per-item dead_code expects on unused context items).
Task 28: Ruling: Docker runs use `--init` from now on — without an init, PID 1 does not reap the killed grandchild and kill(-pgid,0) sees the zombie — cost: none; minor (deferred): the grandchild test could poll briefly for reaping instead of one check.
Task 28: review spec ✅ quality approved, 0 Critical/Important.
Task 28: minor (deferred): status test checks 5 keys and an always-empty held; untested: init over a remembered store, init --dry-run on an existing vault, passwd --dry-run wrong passphrase; locked false for non-vault adapters; passwd --dry-run says "right" when a held unlock answered and skips ensure_writable; held().unwrap_or_default() hides agent errors; init re-opens/re-probes the store; pub(super) on not_implemented.
Task 28: complete (commits 881ce91..c8144a4, review clean)
Task 29: dispatched (BASE c8144a4, sonnet). Ruling: migrate source = remembered store when it differs from the chosen one, else the chosen store (makes the Task 19/27 note work); C3 split rm test; C12 open(); SA check parses only `type`.
Task 29: DONE_WITH_CONCERNS bb51145 (--yes on a terminal deletes the imported file; declined replace/rm exit 0; --developer also for export/rm; VALUE_MAX public).
Task 29: review spec ❌ (developer from config appended; --yes deletes the imported file), 4 Important: --yes deletes a credential file only on a TTY; a removal failure skips remember(to); config developer appended makes plain NAME unreachable for rm/export; --no-input migrate copies, remembers, exits 0 and its "pass --yes" hint then fails.
Task 29: Ruling: deletion of the imported file only with --delete-file or a typed "y" at its own question — --yes never deletes it (spec: --yes answers the command's question, not an opt-in to destroy a credential) — cost: none.
Task 29: Ruling: remember(to) once every copy is read back (before asking about removal); --no-input without --yes fails 23 before copying; a declined removal says the originals stay in <from> and names `droidless secrets rm`; append only the --developer flag (brief), for import, export and rm — cost: none.
Task 29: Ruling: fold minors — reject a key file whose first non-space byte is not `{` before serde (a bare JSON string would land the value in serde's error String); the secrets.backend hint before removal; a file-deletion failure says the entry was stored; export --dry-run checks existence via list, not get; tests: --yes on a terminal keeps the file, migrate's kept path, a removal failure — cost: none.
Task 29: minor (deferred): import JSON after a declined replace looks like a fresh store (brief's fixed keys); no test answers "y"/"n" to a prompt (harness feeds empty stdin).
Task 29: fix round 1 implemented (d6c08b7), DONE_WITH_CONCERNS: --yes = keep; "kept" message hedged because rm reaches only the store in use; MemoryStore::fail_removes test double; Context::developer back to expect(dead_code).
Task 29: Ruling: the hedged "kept" message stands; `rm --store <adapter>` (reach a non-current store) is deferred to M2a's final review triage — truthful text now, no new surface mid-task — cost: a user cleaning up after migrate under auto uses the old store's own tool.
Task 29: fix round 1/5 (4 Important + 4 folded minors addressed, 0 open; commits bb51145..d6c08b7).
Task 29: minor (deferred): dead second fs::exists in export --dry-run; backend hint prints even if remember() then fails; migrate no-terminal-without---yes path untested; "hunter22" test passes without the guard; rm --store for post-migrate cleanup.
Task 29: complete (commits c8144a4..d6c08b7, review clean after 1 round)
Task 30: dispatched (BASE d6c08b7, sonnet). Carry: context.program()? before start_agent/start_lease; fill AgentArgs (cli.rs:81); start_lease(…, random); DROIDLESS_SESSION from AgentClient::endpoint(); pinning unsupported → [config] error from places; P ruling: by-hand step via script/expect pty.
Task 30: DONE_WITH_CONCERNS 4297361 (lease hold = config unlock.duration, no idle; holder seam in session skips the agent; Context.exit carries the child code, out-of-byte → 2; two test names gained _when_; app_test __agent tests replaced by a binary test; pty by-hand run passed). Controller removed the subagent's stale /tmp/dlh.7EFF0P (no live process).
Task 30: Ruling: a session lease holds for unlock.duration with no idle — the lease ends when the command returns (LeaseGuard), so idle would only cut a long quiet build mid-run — cost: a hung command keeps the key up to unlock.duration.
Task 30: review spec ✅ quality approved, 0 Critical/Important. Cannot-verify checked by controller: app.rs dispatch unchanged (Task 27); a signal death gives status -1 (process.rs:492,547) → exit 2; the lease agent ends when its first connection closes, which a kill of the session process does (LeaseConnection in server.rs).
Task 30: minor (deferred): wrong-passphrase test doesn't assert the ask and can fail at none() on non-pinning hosts; ordering test doesn't check order and returns early when unpinned; session lease = unlock.duration not maximum (final review to decide); program() after the passphrase; session_test imports unlock_test fixtures; fake KeyCache belongs in testkit.
Task 30: complete (commits d6c08b7..4297361, review clean)
Task 31: dispatched (BASE 4297361, haiku). No push (no remote): run the hygiene line locally instead.
Task 31: DONE 0e34316. Ruling: close the implementer's concern now — Actions' bash runs -eo pipefail, so a failing cargo tree makes `! cargo tree | grep` pass; split into a tree to a file, then the grep — cost: two lines.
Task 31: review spec ❌, 1 Critical: ci.yml:148 bare `run: ! grep` — YAML reads ! as a tag and drops it, inverting the check. Fix round 1: run: | block with if grep …; then exit 1; fi, verified by parsing the YAML.
Task 31: fix round 1/5 (1 Critical addressed, 0 open; commits 70dd0d0..29a0d29). Ruling: the scoped re-review is the controller's parse of ci.yml (Ruby YAML: both hygiene steps intact, no tag loss) plus the implementer's three pipefail runs — a 4-line YAML change with a deterministic check — cost: none.
Task 31: complete (commits 4297361..29a0d29, review clean after 1 round)
Task 32: dispatched (BASE 29a0d29, sonnet). Carry: docs/security.md notes from P ruling 26 (own_session ignores ENOSYS/EPERM), P 32 (Linux screen-locker recipe), Task 5 (Windows runtime dir relies on the profile ACL), Task 7 (macOS runtime under TMPDIR, private 0700 subdir), Task 12 (vault rollback undetectable, rewrap keeps the data key, version not in AAD); session lease = unlock.duration no idle; post-migrate originals removed with the old store's tool. PR deferred to the owner (no remote).
Task 32: DONE_WITH_CONCERNS e17ad37. Gaps → final review: lock help text says "this terminal" but the agent forgets every unlock of the user; rule 12 misses Path::exists/metadata/read_dir; no enforcer for adapters passing contract::run; store_or_rescue and Resolver have no caller yet (M2b); unlock has no --remember (documented as code).
Task 32: review spec ❌, 1 Important: library-only behaviour (Resolver lookup order, store_or_rescue/rescue file, `auth login`) described as live. Ruling: mark them "from the credentials milestone (plan 2b); no command does this yet"; fold minors (migrate --yes removes without asking; /run/user fallback only when it exists; nested session no-op; --idle cap; architecture "every tool droidless drives" → planned) — cost: none. Keychain-upgrade claim and xss-lock recipe → owner's acceptance list.
Task 32: fix round 1/5 (1 Important + 6 folded minors addressed, 0 open; commits e17ad37..c04d558).
Task 32: minor (deferred): docs/config.md:55 and docs/security.md:133 state DROIDLESS_NO_SECRET_STORE for started tools in the present tense (planned).
Task 32: complete (commits 29a0d29..c04d558, review clean after 1 round)
All tasks complete. Final review: base 19cb6e3 (M1 tip, build/foundation), dispatched on the most capable model.
Final review (fable, 19cb6e3..c04d558): Ready with fixes. 0 Critical, 4 Important (I1 migrate's fix text deletes the original; I2 DROIDLESS_NO_SECRET_STORE doesn't close the store; I3 Linux peer pid 0 across PID namespaces maps to the agent's own session; I4 security.md over-promises against same-user programs), 15 Minor. Fix-now list: 8 items (final-review.md "Fix now").
Ruling: adopt the reviewer's D1 — a session lease holds for unlock.maximum (it ends with its command, lock, sleep, screen lock; unlock.duration is a terminal preference that would cut a release mid-run) — cost: a hung command keeps the key up to 7 days by default; supersedes the Task 30 ruling.
Ruling: adopt D2 — `secrets rm --store <adapter>` in this wave as I1's fix — cost: one option the spec did not list.
Ruling: the "Later milestone" table routes as written (M2b gets M6–M13, lanekeep holes first, list --store, Resolver/store_or_rescue wiring; M7 process leftovers; M10 signature check, Linux/Windows screen lock); M2b's pre-flight is re-run after this wave — cost: none.
Fix wave dispatched (FIX_BASE c04d558, opus): the 8 fix-now items.
Fix wave: DONE_WITH_CONCERNS c04d558..1bd18d3 (8 commits). Docker Linux: 1 failure pre-existing at c04d558 (unlock_starts_no_agent_when_the_passphrase_is_wrong: holder-less tests use the container's real kernel keyring and fixed vault ids, so a leftover key opens the next vault).
Ruling: fix that test isolation inside this wave (same fixer) — it would turn the first Linux CI run red and breaks Task 25's "tests never touch the real keyring" ruling; and restore Linux/Windows coverage of "nothing can hold" through the new pins_callers seam — cost: a wave a little past "one", recorded here.
Ruling: `secrets status` under DROIDLESS_NO_SECRET_STORE=1 fails with the closed-store error — the variable is a guard for started tools, which have no reason to read status — cost: a script can't probe status under the guard.
Task 32: minor (deferred) about DROIDLESS_NO_SECRET_STORE present tense — closed by the wave (I2 made it true).
Fix wave: +2 commits (5dce6af, 889b6b2): Seams.system_keyring (false in tests), OsRandom vault ids, places_with takes pinned; Docker Linux 546/0 failed, 15 loop runs green. One scoped re-review over c04d558..889b6b2.
Final re-review (opus): all 10 items ADDRESSED, 0 open Critical/Important. Minor (→ M2b): N1 the pid-0 check in linux::pin also blocks a client in a child PID namespace from the host's agent (move it to PinnedPeer::terminal / the agent's caller); N2 rm --store untested for another OS's adapter and with --developer; N3 places_pinned duplicates places_with, Context::vault_store has no closed-store check of its own.
M2a: complete locally at 889b6b2. Workspace kept until the owner merges.
