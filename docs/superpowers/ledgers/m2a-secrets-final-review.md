# M2a (secrets) — final whole-branch review

Range: `19cb6e3..c04d558` (66 commits, 191 files, +32 846 / −235). Branch `m2/secrets`.
Reviewed in passes by area (agent, sys, core, vault, secrets, cli, docs), reading the source at HEAD
rather than the diff. No subagent was used.

## Verdict

**Ready with fixes.** 0 Critical, 4 Important, 15 Minor.

The design holds end to end: the crypto is sound, the agent's state machine cannot be made to hand a
key to a terminal that was not granted, the seams hold, and the gate is green. The four Important
findings are all at task boundaries, each small: one message that tells the user to delete the
wrong copy, one variable honoured on one path out of three, one fail-open in the Linux caller pin,
and one promise in `docs/security.md` the code cannot keep.

## What was checked, and what was not

| Check | Result |
|---|---|
| `cargo nextest run --workspace` on macOS (build output outside the repository) | 535 passed, 1 skipped, no compiler warning |
| `lanekeep check --format agent` | No violations |
| Working tree after the review | clean (only this file is new) |
| Cross-clippy for Windows and Linux, the Docker Linux runs | **not re-run**; the ledger's per-task runs stand |
| Ignored `system_store` tests, the real Keychain | **not run**, by instruction |
| Windows at run time (pipes, overlapped I/O, Credential Manager, handle inheritance) | **never run by anyone**; read only |

## Strengths

- **The agent's state is pure and tight** (`crates/droidless-agent/src/state.rs`). I tried to get a
  key to an ungranted caller through `Put`, `Join`, expiry and re-put orderings and could not: a
  store is renewed only under the same key (`:131`), grants left by an earlier key are cleared before
  a new key is held (`:138-141`), `get` checks the grant before anything else (`:175`), and every
  clock sum is checked.
- **A key leaves the agent only to a process still pinned** (`server.rs:356-359`): the `Get` answer
  is dropped, and wiped, when `still_there` is false. The macOS PID-reuse path the Task 10 ledger
  left open is closed: after the sender exits, `live_token` fails or its PID version differs
  (`macos.rs:86-91`); if another holder of the socket writes, the token differs (`:74`).
- **Vault crypto** (`crates/droidless-vault/src/crypto.rs`): the KDF parameters, salt and vault ID
  are in the wrapped key's associated data, so the cost cannot be lowered by editing the file; the
  parameters are range-checked before anything is derived; an entry is bound to its vault, name,
  format and metadata. What is not authenticated (rollback, `passwd` keeping the data key, the
  version fields) is said plainly in `docs/security.md:82-92`.
- **Secrets stay in wiped buffers end to end**: frames, the helper's request, the D-Bus message, a
  child's stdin and output, the `_FILE` read with its up-front reservation. Every `Debug` I read is
  redacting.
- **Nothing asks before it should** (Review Focus 2): the passphrase comes before any write in
  `init`, `put`, `passwd`, `unlock` and `session`; `--yes` never answers one; the registry check
  runs before every prompt.
- **`auto` never switches silently** (Review Focus 4): `choice.rs` is small, total and tested, and
  the copied-state-file case is an error with no probe.
- The Windows chunk layout (Review Focus 5) writes the head last and proves a read by length and
  hash; a torn read retries under the writers' lock.

## Decisions asked for

### D1. The session lease holds for `unlock.maximum`, not `unlock.duration`

**Ruling: `unlock.maximum`.** Fix now (Minor M1).

- A lease already ends when its command returns (`LeaseGuard`), on `droidless lock`, on sleep and on
  screen lock. The timer is only the backstop for a command that hangs.
- `unlock.duration` is a preference about a person at a terminal. Tying a script to it makes a
  security-minded setting (`unlock.duration: 15m`) cut a 20-minute release mid-run. The next
  droidless command in the script then needs a passphrase nobody can type and exits 23, possibly
  after the bundle is uploaded and before the track is set.
- `unlock.maximum` is documented as the bound nothing exceeds, and the agent already enforces it.
- Cost: a hung command in your own terminal keeps the key for up to 7 days by default instead of 8
  hours. `droidless lock` ends it, and so do sleep and screen lock.

Change `session.rs:44`, `docs/secrets.md:176-177`, `docs/security.md:152`, and the Task 30 test.

### D2. `secrets rm` gains `--store <adapter>`

**Ruling: yes, in this fix wave.** It is the fix for Important I1.

- Without it there is no droidless command that reaches a store other than the one in use, and
  `migrate` produces exactly that situation in three ways: a copy that fails part-way, a declined
  removal, a removal that fails part-way.
- "The old store's own tool" does not exist for the vault, and for the Credential Manager it means
  `cmdkey /delete` once per 2 KiB chunk.
- `migrate`'s own error text already tells the user to use `droidless secrets rm` on the target
  (I1), where today it removes the original instead.
- Cost: one option, about 20 lines in `commands/secrets.rs` (`rm` takes `context.open(adapter)`
  instead of `context.store()`), its tests and one docs row. `secrets list --store` can wait for
  M2b: `migrate` names every entry it leaves behind.

## Findings

### Critical

None.

### Important

#### I1. A failed `migrate` tells the user to run a command that deletes the original

- **Where:** `crates/droidless-secrets/src/migrate.rs:147-163` (the text at `:153-155`), the clash
  check at `:27-38`; `crates/droidless-cli/src/commands/secrets.rs:345-375` (`rm`) and `:423-432`
  (the target is recorded only once every copy is read back).
- **Scenario:** `droidless secrets migrate --to vault` from the Keychain. Entry 3 of 5 fails its
  read-back ("the copy differs from the original"). The error says: *nothing was removed from
  keychain; the copies in vault (A, B, C) stay there, and you can remove them by hand or with
  `droidless secrets rm`, then try again.* At that moment the store in use is still the Keychain,
  because the target is remembered only after all copies succeed. So `droidless secrets rm C`
  removes the **original** from the Keychain and leaves the copy that just failed verification. The
  secret is lost. If the user skips `rm` and retries, `migrate` stops at "vault already has A, B —
  remove them there first", which no droidless command can do.
- **Why the per-task reviews missed it:** Task 20 wrote the text assuming `rm` reaches the target.
  Task 29 then ruled that `rm` reaches only the store in use.
- **Fix:** add `--store <adapter>` to `secrets rm` (D2) and name it in both `migrate` texts
  (`migrate.rs:153-155`, `:96-102`) and in `secrets.rs:444-447`, for example *remove them with
  `droidless secrets rm NAME --store vault`*. Add a test that follows the printed fix after a
  failed copy and finds the original still in the source.

#### I2. `DROIDLESS_NO_SECRET_STORE=1` does not close the store

- **Where:** `crates/droidless-cli/src/context.rs:163-172`, `:206-226`, `:300-340` open a store
  without looking at the variable. Only `crates/droidless-agent/src/cache.rs:113` (nothing held) and
  `crates/droidless-secrets/src/resolve.rs:73` (the unwired `Resolver`) honour it. The promise is in
  `docs/security.md:131-135` and `docs/config.md:55`.
- **Scenario:** a tool droidless starts, or a CI job that sets the variable, runs
  `droidless secrets export DROIDLESS_SERVICE_ACCOUNT --out /tmp/k`. With the Keychain, the Secret
  Service or a helper as the store, it gets the secret: `Context::store()` opens the store
  regardless. On macOS this is the confused-deputy case the variable exists for: the Keychain item's
  access list trusts the droidless binary, so no prompt appears. `docs/security.md` says such a
  droidless "finds no store".
- **Why it matters beyond M2a:** the check lives in the `Resolver`, not where stores are opened.
  Any M2b command that calls `context.store()` directly (as `store_or_rescue` takes a store) will
  open it under the variable too.
- **Fix:** refuse in `Context::choose_store` and `Context::open` when `env.no_secret_store()`:
  `[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — give the secret in its
  NAME or NAME_FILE variable`. `secrets status` may still answer. Keep the `Resolver`'s own check.
  Then the two docs lines are true as written; drop the Task 32 deferred minor about their tense.
- **Note:** a tool can unset the variable, so this is a guard against accident and against a tool
  that simply calls `droidless`, not a boundary. `docs/security.md` should say that (see I4).

#### I3. On Linux, a caller outside the agent's PID namespace is taken for the agent's own session

- **Where:** `crates/droidless-sys/src/unix.rs:48-63` (`getsid(self.pid)`), fed by
  `crates/droidless-sys/src/linux.rs:53-74`. Deferred in the ledger as a Task 10 minor
  ("pid 0 from another PID namespace → reject").
- **Scenario:** `SO_PEERCRED` reports PID 0 for a peer that is not in the reader's PID namespace or
  below it. `getsid(0)` is the **caller of `getsid`**, that is, the agent. So every such peer gets
  the same grant key: the agent's own session and start time. The agent runs in a dev container or
  a `bwrap --unshare-pid` sandbox whose runtime directory is shared with the host or a sibling
  container under the same user. Once one outside terminal unlocks, every outside process of that
  user is "that terminal", including a build tool in a session of its own. The pidfd check passes,
  since the pidfd does name the real peer.
- **Why fix now:** the pin is the mechanism the owner's ruling 1 rests on, the failure is open, not
  closed, and the fix is one line.
- **Fix:** in `linux::pin` (or `PinnedPeer::terminal`), a PID of 0 or less is an error
  (`io::ErrorKind::Unsupported`, "the caller is in another PID namespace"), with a unit test on the
  mapping. `stream.rs` already turns a failed `caller()` into a closed connection.

#### I4. `docs/security.md` promises more against same-user programs than the client can deliver

- **Where:** `crates/droidless-agent/src/client.rs:256-288` and `launch.rs:90-93` accept any process
  of the same user as the agent; `cache.rs:232-237` then sends it the data key. The promises are
  `docs/security.md:10-13` ("A program that is not yours, or not in your terminal", "Build tools and
  scripts droidless starts. They get no secret and no way to the store") and `:125-127`.
- **Scenario:** a tool droidless started earlier runs as you, in a session of its own. No agent is
  running (or it has just been locked). The tool binds `…/droidless-agent/agent.sock` itself; the
  directory is yours, so it may. Your next `droidless unlock` finds an "agent" that answers `Hello`
  as your user, and `Put`s the vault's data key to it. The vault file is readable by the same user,
  so every secret follows.
- **Assessment:** this is not a new class of attack. The same program can edit your shell profile,
  put a `droidless` earlier in `PATH`, or set `secrets.helper` in `config.yml` to a program of its
  own. No executable check fixes it either: a same-user parent can drive the real binary. It is the
  line where the threat model stops, and the page draws that line in the wrong place. What the
  agent's two checks do deliver is narrower and true: **while it runs, a program outside your
  terminal cannot read an unlock that is held.**
- **Fix (now, docs only):** in `docs/security.md`, reword the two bullets to that claim, and add
  under "does not defend against": a program that runs as you can change what droidless reads later
  (its config, your `PATH`, the agent's socket before an agent starts), so a tool you do not trust
  must not run as you. Say that `DROIDLESS_NO_SECRET_STORE` is a guard, not a boundary.
- **Later (M10, with Developer ID signing):** the client can check the agent's code signature on
  macOS, which is the one place a same-user check has an anchor.

### Minor

| # | Where | What | When |
|---|---|---|---|
| M1 | `crates/droidless-cli/src/commands/session.rs:44` | The lease holds for `unlock.duration`; see D1. | **now** |
| M2 | `session.rs:30-39` | On Linux before 6.5 (Ubuntu 22.04, Debian 12, RHEL 9), `session` asks the passphrase and only then fails with "the unlock agent cannot run here". Task 26 made `kernel_pins_callers()` public for exactly this pre-check; ask it before `vault.data_key()`. | **now** |
| M3 | `crates/droidless-agent/src/wire.rs:85`, `:121` | A failed read or write to the agent is `Stage::Run`, so `droidless unlock` can exit 2. The owner's ruling 6 and `docs/secrets.md:96-99` say a store failure from `unlock`, `lock` and `session` is `[config]`, 10, and 2 means the program or the session's command could not start. Make both `Stage::Config`. | **now** |
| M4 | `docs/secrets.md:174-179`, `docs/security.md:146-153`, `:185-189` | Not said: a lease also ends on sleep and on screen lock (`AgentSettings` carries both to the lease agent), so a release left running behind a locked Mac screen fails mid-run. Not said: the core-dump limit of 0 is inherited by the `session` command and by helpers. | **now** (docs) |
| M5 | `crates/droidless-core/src/secret.rs:21-27`; `crates/droidless-cli/src/settings.rs:16` | `expose` lost its doc comment to `from_zeroizing`, on the one type everybody reads. The `dead_code` reason names Tasks 28 to 30, which are done; `--verbose` still does nothing. | **now** |
| M6 | `crates/droidless-vault/src/store.rs:270-274` | `secrets status` computes `locked` with `cached_key`, a `Get`: it pulls the data key into a command that needs none, and renews the idle deadline. A status line in a shell prompt keeps an unlock from ever going idle. Use the agent's `Status` (plus a grant check) instead. | M2b |
| M7 | `crates/droidless-agent/src/wire.rs:180-193`, `server.rs:154-160`, `state.rs:188-201` | `Join` has a server and no client: a `Put` under the same key already grants. Remove it, or use it where a command has the key and wants no renewal. | M2b |
| M8 | `crates/droidless-secrets/src/secret_service.rs:69`, `dbus/mod.rs:107`, `crates/droidless-agent/src/launch.rs:72`, `:118` | Seams passed by: `SystemClock` built in place and `droidless_sys::user_id()` called, though the caller holds `seams.clock` and `seams.user_id`. lanekeep cannot see it because the seam type itself is used. | M2b |
| M9 | `crates/droidless-cli/src/commands/secrets.rs:174-180` | `passwd --dry-run` prints "The passphrase is right" when a held unlock answered and no passphrase was typed. (Deferred in Task 28.) | M2b |
| M10 | `crates/droidless-core/src/fs.rs:179-191` | No fsync of the directory after the rename. With `import --delete-file`, a power cut seconds later can lose both copies. It matters once M2b stores secrets Google gives only once. (Deferred in Task 5.) | M2b |
| M11 | `lanekeep/rules/lib/rust.ts` (`stripLiterals`), rule 12 | Enforcer holes: `//` inside a string hides the rest of the line from two rules, and `Path::exists`, `metadata`, `read_dir` pass the file seam. M2b brings URLs into macro strings. (Deferred in Tasks 3 and 32.) | M2b, first task |
| M12 | `crates/droidless-agent/src/state.rs:142`, `:244-253` | Grants of closed terminals are never pruned and a refused `Put` leaves one: 64 terminals within one agent's life (tmux panes over 7 days) give `Full`. The fix text works. (Deferred in Task 21.) | M2b |
| M13 | `crates/droidless-agent/src/endpoint.rs:186-194`, `crates/droidless-core/src/dirs.rs:44-48` | On macOS with `TMPDIR=/tmp`, the agent's directory is `/tmp/droidless-agent` for every user: the second user gets "belongs to another user". Fails closed. Add the user ID when the runtime directory is not per-user. | M2b |
| M14 | `crates/droidless-agent/src/launch.rs:221-246`, `crates/droidless-cli/src/context.rs:50-54`, all of `crates/droidless-sys/src/windows.rs` | Windows, read but never run: the agent starts with an empty environment (no `SystemRoot`); there is no `kill_tree`, so a timeout ends only the helper itself; the PID-reuse window between `GetNamedPipeClientProcessId` and `OpenProcess`; `blob.fill(0)` is not a volatile wipe (`windows.rs:157`). | M2 acceptance (first Windows CI run) |
| M15 | `crates/droidless-cli/src/context.rs:288-298`, `crates/droidless-agent/src/server.rs:148`, `crates/droidless-core/src/fs.rs:186` | Housekeeping: `finish` builds `Places` again and probes the kernel keyring (a key added and revoked) after each command that asked; `mlock` is never undone; a kill between write and rename leaves a `.tmp` (sealed) in the vault directory. | M10 |

## Triage of the deferred minors

**Must be fixed before merge**

| Ledger item | Reason | Finding |
|---|---|---|
| Task 10: PID 0 from another PID namespace | Fails open in the caller pin | I3 |
| Task 29: `rm --store` | `migrate`'s own fix text needs it; following today's text deletes the original | I1, D2 |
| Task 30: lease = `unlock.duration` | A documented contract; cheaper to change before anything builds on it | D1, M1 |
| Task 32: `DROIDLESS_NO_SECRET_STORE` in the present tense | The claim is false for `secrets *`; make it true | I2 |
| Task 20: `secret.rs` doc comments swapped | Trivial, on the central type | M5 |

**Checked and closed, no change needed**

- Task 10, macOS PID reuse when the sender exits while another process holds the socket: closed by
  `still_there` (see Strengths).
- Task 25, a `get` between the placeholder and the update returns one byte: the vault verifies a
  cached key (`store.rs:206-208`), so it is discarded.
- Task 18, `resolve_helper` canonicalizes twice: swapping the link needs write access to a `PATH`
  directory that was just checked as writable by you or root alone.
- Task 14, `get`'s value read is not scoped to the default keychain: the attributes are, and adding
  a keychain to your search list takes your own account. Confirm in the owner's Keychain run.
- Task 32, "`lock` help text says this terminal": `cli.rs:27-28` and `docs/secrets.md:60` both say
  every unlock; only an internal comment (`unlock.rs:82`) says otherwise.

**Stay parked** (none changes the verdict)

- Test shape and coverage: Tasks 1, 4, 5, 7, 8, 11, 12, 13, 17, 22, 23, 28, 29, 30.
- Process seam (Task 2): `kill_tree` on a reused PID, `std::thread::spawn` can panic, unreaped
  children on error paths. Revisit in M7, which builds the streaming child.
- lanekeep `secret-fields` false positives and negatives (Task 3): M2b, with M11.
- Output (Task 6): two-write lines, `--json --help`, help as an error.
- Passphrase (Task 9): `Interrupted` reads as "this would ask"; a partial line at EOF is accepted.
- Vault (Tasks 12, 13): duplicate entry names accepted on parse; scrypt under the exclusive lock;
  the key mutex held while typing.
- Credential Manager (Task 15): the head's hash in plain strings; `list` decodes inline values into
  wiped memory; cleanup after a head write that "fails after succeeding".
- D-Bus and Secret Service (Tasks 16, 17): GUID not checked; `NoSuchObject` mid-list; errors quote
  the service's text.
- Helper (Task 18): unwiped serde scratch and partial decode; `remove` fetches the secret; the lock
  held for up to 240 s.
- Choice (Task 19): `since: 0` before the epoch; an existing loose state directory stays loose.
- Agent (Tasks 22, 23, 24, 26): the stale-socket and lease-name races, the `/tmp` fallback being
  squatted by another user (fails closed), 32 × 256 KiB pinned by same-user peers, an older keyring
  entry beside an agent's, `held` hiding agent errors.
- CI (Task 14): the restore step hard-codes `login.keychain-db`. Fix with the owner's Keychain run.

## Fix now (one wave)

1. **`secrets rm --store <adapter>`**, and `migrate`'s three texts name it; a test follows the
   printed fix after a failed copy. (I1, D2)
2. **`Context::choose_store` and `Context::open` refuse under `DROIDLESS_NO_SECRET_STORE=1`.** (I2)
3. **Linux pin refuses a peer PID of 0 or less.** (I3)
4. **`docs/security.md`**: the two "defends against" bullets reworded, the same-user limit and the
   guard-not-boundary note added; a lease ends on sleep and screen lock; the core-dump limit is
   inherited. `docs/secrets.md` likewise. (I4, M4)
5. **The lease holds for `unlock.maximum`**: code, test, two docs lines. (D1, M1)
6. **`session` asks `kernel_pins_callers()` before the passphrase.** (M2)
7. **Agent transport errors are `[config]`.** (M3)
8. **`secret.rs` doc comments; `settings.rs` reason.** (M5)

Items 1, 2, 5, 6 and 8 are in `droidless-cli`; 3 is in `droidless-sys`; 7 is in `droidless-agent`;
4 is docs. None touches another's files except item 1's text in `droidless-secrets/migrate.rs`.

## Later milestone

| Item | Milestone |
|---|---|
| M6 `status` without a `Get`; M7 `Join`; M8 seams; M9 `passwd --dry-run`; M12 grants; M13 macOS agent directory | M2b (credentials) |
| M10 directory fsync after rename | M2b, before `auth service-account create` stores a key |
| M11 lanekeep holes (`stripLiterals`, `Path` methods, `secret-fields`) | M2b, first task |
| `secrets list --store` | M2b |
| Wire `Resolver`, `store_or_rescue`, `Context::developer` (all `expect(dead_code)` today, marked planned in the docs) | M2b, as planned |
| Rescue file on Linux is in a tmpfs runtime directory and is gone at logout: say so in its error text | M2b, with the rescue wiring |
| M14 Windows run-time checks; the owner's Keychain contract run (C22); the Linux CI legs on GitHub; the `xss-lock` recipe; the Keychain-after-upgrade claim | M2 acceptance record, at the owner's first push |
| Screen lock on Linux (logind `LockedHint`) and Windows (WTS) | M10, or its own task if the owner wants it sooner |
| Process seam leftovers (Task 2) and a `kill_tree` for Windows (job objects) | M7 |
| `--verbose`, `--app`, `--project`, `--config` are accepted and ignored by every command so far | M3 (`--verbose`, `--app`), M7 (`--project`, `--config`) |
| Client checks the agent's code signature (I4) | M10, with Developer ID signing |
| M15 housekeeping | M10 |

## Declined to judge

- **The session lease ends on sleep and screen lock.** The spec says so for "the agent"; whether a
  script's lease should be exempt is the owner's call. I only ask that the docs say it (M4).
- **`session` on Linux before 6.5 cannot work with the vault at all** (owner ruling I2 of Task 10).
  A fallback (hold the key in the kernel keyring for the command's life) is possible; not judged.
- **Declined confirmations exit 0** (`import` replace, `rm`). The spec is silent; xless was not read.
- **`auto` on macOS over SSH** picks the Keychain, whose probe answers while the login keychain is
  locked; the first read then fails with a fix that names `secrets.backend`. The spec lists "a
  server over SSH" as a vault case; whether that means macOS too is not said.
- **The state directory wiped while the Secret Service is down** gives an empty vault with a reason
  that says why. Review Focus 4 names each condition, not both at once.
- **Metadata fields (`--field KEY=VALUE`) come from argv and are stored in clear.** They are notes,
  and the docs say what is in clear; a user can still put a secret there.
- **The M2b plan** (`docs/superpowers/plans/2026-11-30-m2b-credentials.md`, in this diff) was not
  reviewed. I1, I2 and D1 change interfaces it builds on; re-run its pre-flight after the fix wave.
