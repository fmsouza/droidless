# M2a (secrets) — final fix wave re-review

Range `c04d558..889b6b2` (10 commits). Read in one pass: the contract, `final-review.md` (Fix now,
I1–I4, D1, D2, M1–M5), `final-fix-report.md` with its addendum (A, B), the diff file, and the source
at HEAD wherever a path left the diff (`context.rs`, `commands/{secrets,unlock,session}.rs`,
`droidless-agent/src/{cache,client,launch,stream,server}.rs`, `droidless-sys/src/linux.rs`,
`migrate.rs`, `docs/security.md`). No test was run: the report names the covering tests and shows
red and green output for each code item, and nothing in the code raised a doubt they leave open.
The working tree was not changed apart from this file.

## Finding verdicts

- **1. I1, D2: `secrets rm --store`, migrate's texts name it, a test follows the printed fix** —
  ADDRESSED.
  - `rm` opens exactly the named adapter: `crates/droidless-cli/src/commands/secrets.rs:346-351`
    (`context.open(adapter_named(label)?)`, else `context.store()`). An unknown label is `[usage]`,
    64 (`secrets.rs:460`, `adapter_named`; test `secrets_test.rs:1372`).
  - An adapter of another OS is refused: `open` sends `Keychain | CredentialManager |
    SecretService` to `system_store` (`context.rs:231-233`), which errors with "the X store is not
    this system's" (`context.rs:379-389`). No new test covers `rm --store` with it (Minor, below).
  - `--developer` kept: `entry_name` still runs first (`secrets.rs:347`, `:516-521`), whichever
    store is opened.
  - The texts name the right store each time: the clash fix names the target, where the clashing
    entries are (`migrate.rs:37-39`); a stopped copy names the target, which holds the copies and is
    not yet the store in use, the failed entry included when its `put` went through
    (`migrate.rs:54-60`, `:156-157`); a stopped removal names the source, since the target is
    already recorded (`migrate.rs:100-101`); "the originals stay" names the source
    (`secrets.rs:446-447`). Unit tests: `migrate_test.rs:118`, `:167-168`, `:319`.
  - The end-to-end test `migrate_names_a_fix_that_keeps_the_originals_when_a_copy_fails`
    (`secrets_test.rs:1436`) parses the printed command, runs it for A,
    B and C, finds the target empty and the vault still holding 3, and a retried `migrate` copies the
    original value. That is the scenario of I1, closed.
  - `docs/secrets.md:58`, `:64-71`: the table row and the paragraph are updated.

- **2. I2: `choose_store` and `open` refuse under `DROIDLESS_NO_SECRET_STORE=1`** — ADDRESSED.
  - `check_open` (`context.rs:356-367`) runs first in `choose_store` (`:314`), before `remembered`,
    the vault scan and the probe, and first in `open` (`:215`).
  - Every path checked: `store()` goes only through `choose_store` (`:171-180`); `vault()` goes
    through `store()` (`:190`); the helper is built only in `open` (`:218-229`); `system_store` and
    `probe` are reached only from `open` and from `choose_store` after its check; `migrate`'s
    direct `context.vault_store()` (`secrets.rs:415`) follows `context.store()` (`:385`), so it is
    never reached under the variable; `rm --store` goes through `open`. `places()` under the variable
    holds nothing (`cache.rs:114-117`), so `lock` still answers and `finish` writes no hint.
  - `secrets status` fails with the closed-store error, as the controller ruled (`secrets.rs:21`).
  - The `Resolver`'s own check is kept (`context.rs:294` passes through `store()`).
  - Tests: `context_test.rs` `store_is_a_config_error_naming_the_variable_when_the_secret_store_is_closed`,
    `open_is_a_config_error_for_every_adapter_when_the_secret_store_is_closed` (vault, helper,
    system), and the CLI-level `export_writes_nothing_when_the_secret_store_is_closed` (`secrets_test.rs:1475`).
  - Docs: `docs/secrets.md:7-10`, `:99`.

- **3. I3: Linux pin refuses a peer PID of 0 or less** — ADDRESSED.
  - `linux::peer_pid` refuses `pid <= 0` with `Unsupported`, "the caller is in another PID
    namespace" (`crates/droidless-sys/src/linux.rs:83-92`), and `pin` returns through it
    (`:73-77`); the pidfd is an `OwnedFd`, dropped on refusal.
  - The refusal closes the connection: `UnixSocket::caller` fails (`stream.rs:66-79`), and
    `converse` returns on `let Ok(caller) = stream.caller() else { return; }`
    (`server.rs:330-332`), dropping the stream before any request is read.
  - Test: `unix_test.rs:158` `peer_pid_is_unsupported_when_the_caller_is_in_another_pid_namespace`
    (0, −1, 42), Linux only; run green in Docker per the report.
  - The check sits in `pin`, which the client shares; see New breakage, Minor N1.

- **4. I4, M4: `docs/security.md` and `docs/secrets.md`** — ADDRESSED.
  - The two "defends against" bullets now claim what holds (`docs/security.md:11-16`); the
    "does not defend against" bullet names a program that runs as you changing config, `PATH` or the
    socket before an agent starts (`:24-28`); socket squatting is said after "Who may ask the agent"
    (`:134-137`); the variable is a guard, not a boundary (`:14-16`, `:147-148`).
  - A lease ends on sleep and (macOS) screen lock (`docs/security.md:167-168`,
    `docs/secrets.md:181-183`); the core-dump limit is inherited by `session`'s command, helpers and
    tools (`docs/security.md:206-209`, `docs/secrets.md:183`).

- **5. D1, M1: the lease holds for `unlock.maximum`** — ADDRESSED.
  - `crates/droidless-cli/src/commands/session.rs:52-56` (`duration: unlock.maximum`, `idle: None`,
    reason in a comment). Test `session_holds_the_key_for_the_maximum_when_the_config_sets_a_shorter_duration`
    (`session_test.rs:126`): 15m duration, 2d maximum, the put holds 2d.
  - Docs: `docs/secrets.md:179-181`, `docs/security.md:165-168`.

- **6. M2: `session` asks the kernel before the passphrase** — ADDRESSED.
  - `session.rs:31-39`: after `needs_a_lease`, before `context.vault()` and `vault.data_key()`.
    `needs_a_lease` reads only the vault's ID, which asks nothing.
  - Test `session_is_a_config_error_before_asking_when_the_kernel_cannot_pin_callers`
    (`session_test.rs:141`): exit 10, nothing asked, nothing run.

- **7. M3: agent transport errors are `[config]`** — ADDRESSED.
  - `crates/droidless-agent/src/wire.rs:95-97` (`write_frame`) and `:120` (`read_all`) are
    `Stage::Config`. Test `frames_are_config_errors_when_the_connection_fails`
    (`wire_test.rs:112`) checks both, exit 10. The server-side `Stage::Run` uses left in
    `stream.rs`/`pipe.rs` are not the client transport M3 named.

- **8. M5: `secret.rs` doc comments; `settings.rs` reason** — ADDRESSED.
  - `crates/droidless-core/src/secret.rs:21-22` (`from_zeroizing` its own line), `:26-27` (the doc
    back on `expose`); `crates/droidless-cli/src/settings.rs:18` ("--verbose is accepted, but no
    command has more to say yet").

- **A. No CLI unit test reaches the real kernel keyring; test vault IDs are unique** — ADDRESSED.
  - `Seams.system_keyring` (`context.rs:44-46`): `Context::places` takes the real
    `droidless_agent::places` (with `Keyring::System`) only when there is no holder and
    `system_keyring` is true (`context.rs:257-261`); otherwise `places_with(…, None, holder, …)`,
    i.e. `Keyring::Given(None)` (`:262-269`).
  - Every CLI unit-test `Seams` sets `system_keyring: false`: `unlock_test.rs:210` (also used by
    `session_test.rs`), `secrets_test.rs:187`, `context_test.rs:164`. The only `Seams::real` in a
    unit test, `context_test.rs:662`, runs a process and never builds places; `app_test.rs` runs
    `app::run` with real seams only for `--help`, `--version` and parse errors.
  - Vault IDs: every fixture vault and every run's random source is `OsRandom`
    (`unlock_test.rs:185`, `:198`; `secrets_test.rs:144`, `:180`; `context_test.rs:141`, `:157`).
    `SequenceRandom` is left only in direct `remember` calls (`context_test.rs:345`, `:363`,
    `:380`; `secrets_test.rs:311`, `:1009`, `:1041`, `:1269`), which write the state file, not a
    vault.
  - The binary test in `tests/cli.rs` runs real seams; the report says why it can only miss
    (an `OsRandom` vault, exit 23 before anything is held). That is an integration test, outside
    "CLI unit test".
  - Evidence in the report: 5 runs failing at `1bd18d3`, 3 × 5 runs green at `5dce6af`, Docker
    workspace 546/0.

- **B. "Nothing can hold the unlock here" through the pin seam on every system** — ADDRESSED.
  - `places_with` takes `pinned` (`crates/droidless-agent/src/cache.rs:74-83`); `Context::places`
    passes `(seams.pins_callers)()` (`context.rs:268`). `build`'s `!pinned` branch is not
    `cfg`-gated (`cache.rs:124-125`), so it gives `UNPINNED` on Linux, macOS and Windows alike.
  - `unlock_is_exit_10_before_asking_when_nothing_can_hold_the_unlock` (`unlock_test.rs:353`)
    and `finish_writes_no_hint_when_nothing_here_can_hold_an_unlock` (`context_test.rs:500`) use
    the seam with no holder; neither is `cfg`-gated now.
  - Removing the `kernel_pins_callers()` early return from
    `unlock_asks_the_passphrase_before_it_starts_the_agent_when_no_holder_is_given` is sound:
    `Places::start_agent` builds its `Launch` with `pinned: true` (`cache.rs:157-165`), so the real
    kernel is not asked on that path either, and the test behaves the same on a kernel older than 6.5.

## New seams: production values

- `Seams::real` sets `pins_callers: droidless_agent::kernel_pins_callers` and
  `system_keyring: true` (`context.rs:71-72`). `Seams` has no `Default` and no other constructor
  outside tests.
- With `Seams::real` (holder `None`, `system_keyring` true), `Context::places` takes the same
  `droidless_agent::places` call as at `c04d558`, whose `pinned` is still `kernel_pins_callers()`
  (`cache.rs:60-69`). No production path calls `places_with`; `launch::start` and `start_lease`
  still ask the real kernel (`launch.rs:74`, `:120`). `session`'s new check calls the real function
  in production. No test-only default reaches `Seams::real`.

## New breakage in the fix diff

- **N1 (Minor). The PID-0 refusal also stops a client from reaching an agent outside its PID
  namespace.** `linux::pin` is shared by the agent and the client: `client.rs:285-288` (`connect`)
  calls `peer(&stream).ok()?` only to compare the agent's UID. A droidless run inside a child PID
  namespace (`bwrap --unshare-pid`, a dev container) with the host's runtime directory sees the
  host agent's PID as 0. Before this wave that worked: the host agent sees the client's real PID
  and pins it. Now `connect` gives `None`, `unlock` tries to start an agent, the new agent's `bind`
  refuses because "an unlock agent already answers" (`stream.rs:139-144`), and the command falls
  back to the kernel keyring or fails with "nothing can hold the unlock here". It fails closed, in a
  setup the docs do not promise, so it is not Important. The I3 fix asked for "`linux::pin` (or
  `PinnedPeer::terminal`)". Putting the check in `PinnedPeer::terminal`, or in the agent's
  `UnixSocket::caller`, would refuse such a caller at the agent alone and leave the client's UID
  check as it was. Ledger for M2b.
- **N2 (Minor, tests).** No test runs `secrets rm --store` with an adapter of another OS, or with
  `--developer`. Both behaviours come from code this wave did not change (`system_store`,
  `entry_name`) and are correct as read.
- **N3 (Minor, cleanup).** `places_pinned` (`cache.rs:86-96`) is now identical to `places_with` and
  could be folded into it. `Context::vault_store` stays `pub(crate)` with no closed-store check. Its
  only callers check first today (`context.rs:204`, `:217`, `:319`; `secrets.rs:415` after
  `store()`), but an M2b caller that uses it directly would skip the check. Either put
  `check_open` in it or note the rule on it.
No Critical or Important breakage.

## Out-of-scope observations

None.

## Verdict

**Fix round: all findings addressed, no new Critical/Important breakage.** All ten items (1–8, A
and B) are ADDRESSED. N1 to N3 are Minor and go to the ledger. N1 (the PID-0 check
placed where the client shares it) is the one to carry into M2b.
