# M2b (credentials) — final whole-branch review

Range: `27fddf8..c1b56ae` (72 commits, 199 files, +19 781 / −874). Branch `m2/credentials`.
Reviewed in six passes by area, reading the source at HEAD and going to the diff only for what
changed in existing files: (1) `droidless-http`; (2) `droidless-google-auth`; (3) `droidless-cloud`;
(4) `droidless-cli` (`context.rs`, `commands/{auth,cloud,api,developer}.rs`, the registry, the
`secrets` helpers they share); (5) the `droidless-core`, `droidless-secrets` and testkit changes;
(6) the docs (`credentials.md`, `cloud.md`, `api.md`, `security.md`, `secrets.md`, `config.md`,
`architecture.md`, `AGENTS.md`). Then the ledger triage. No subagent was used.

## Verdict

**Ready with fixes.** 0 Critical, 1 Important, 11 Minor.

The transport is tight: one place checks the host, no redirect is followed, no proxy is read, the
bearer is added last and marked sensitive, and every error names a host or a redacted path, never a
body. Every token, key, assertion, refresh token and client secret is a `Secret` from the moment it
leaves JSON until it reaches the wire. A hostile federation file can make droidless fetch only from
Google's fixed STS and IAM Credentials URLs or from `*.actions.githubusercontent.com`, and it
executes nothing. Every loop is bounded and every wait goes through the `Sleeper`. The gate is
green. The one Important finding is at a task boundary: droidless's own rescue text leads to an
entry that `revoke` then removes without revoking.

## What was checked, and what was not

| Check | Result |
|---|---|
| `cargo nextest run --workspace --all-features --locked` on macOS (a `git worktree` under `/private/tmp`, build output outside the repository) | 853 passed, 1 skipped |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings`; `cargo check --workspace --all-targets --all-features` | clean; 0 warnings (the Task 0 ruling that the gate be warning-free at M2b's end holds) |
| `RUSTDOCFLAGS="-D warnings" cargo doc`, `cargo fmt --check`, `typos`, the doc-link check | clean; 112 links in 31 files |
| `lanekeep check --format agent`; `./lanekeep/selftest.sh` | no violations; no `FAIL` line |
| `cargo machete crates` | no unused dependency |
| `cargo deny check` | advisories, bans, licences and sources `ok`; two `duplicate` warnings (`getrandom` 0.2 from ring, `windows-sys`), accepted by `multiple-versions = "warn"` |
| CI of PR #3 at `97bef77` (code identical to `c1b56ae`; two ledger lines on top) | all four `test` legs (Windows included) and four `system-store` legs green, read with `gh pr view` |
| Linux in Docker, the Windows run time, any request to Google | **not run** by me; the ledger's runs and PR #3's CI stand; Google is the owner's acceptance run |
| Working tree after the review | unchanged; only this file is new; the worktree was removed |

## Strengths

- **One gate for every host** (`crates/droidless-http/src/ureq_transport.rs:68`): the host is
  checked before anything is built, the address is `route`d only after, and `max_redirects(0)` makes
  ureq hand back the 3xx (I read ureq 3.5.2: `max_redirects_do_error` is false at 0), which becomes a
  `Refused` naming only the `Location` host (`:77-89`, `:166-170`). `Retrying` never repeats a
  `Refused` (`retry.rs:118`), so a redirect is neither followed nor retried, and a test proves both
  (`retry_test.rs`, `send_does_not_repeat_a_redirect_when_wrapped_in_retrying`).
- **The bearer reaches the wire and nothing else.** It is the last header, wiped after encoding and
  marked sensitive (`ureq_transport.rs:117-124`); a caller's own `Authorization` is refused (`:109`).
  `Request`, `Url`, `Body`, `Response`, `AccessToken`, `Cached`, every key and login type print no
  secret under `Debug`. The tracer shows headers by allowlist and redacts JSON by the same word list
  as lanekeep's `secret-fields`, with a test that keeps the two lists one (`trace.rs:15-31`).
- **Credential files cannot name an endpoint.** A key's `token_uri` must be Google's
  (`service_account.rs:64-81`); the ADC `authorized_user` file's is ignored (`user.rs:87`); a
  federation file's `token_url` and impersonation URL are compared to Google's exactly, the email in
  the latter is restricted to one clean segment, and a URL source must be on GitHub's suffix
  (`external_account.rs:155-186`). `executable`, AWS and any other source is refused (`:187-191`).
- **Bounded everywhere:** 5 attempts with `Retry-After` capped at 60 s (`retry.rs:26-31`); one 401
  retry (`client.rs:54-59`); 1 000 pages and a repeated token stops paging (`paging.rs:37`); 150 polls
  of an operation (`operation.rs:9`); 15 settle retries (`lib.rs:38`). Every wait is `Sleeper`.
- **Ruling 6 is one wrapper, not call sites** (`context.rs:320-323`, `:713-749`), and `cloud.rs`
  restages the two paths that bypass it (`:156`, `:189`).
- **The bootstrap proves the store before Google makes a key** (`cloud.rs:79-84`), makes the key
  last (`apply.rs` step order), and rescues it on a failed put; the passphrase is asked once.
- **`auth status` and `api_credential` agree** on the order (variable, file, GitHub, store) and on
  the store's choice (developer's entry, else bare, else the only one): `auth.rs:463-529` mirrors
  `select.rs:81-106` and `resolve.rs:61-104`, and opens no secret.
- **Network confinement in tests:** every command test runs through `Home`'s `ScriptedTransport`;
  the transport tests and the binary test aim at `LoopbackServer` on `127.0.0.1`; the proxy test
  re-runs the binary with proxies pointed at a second loopback server. No test builds a transport
  without the test endpoint and sends.

## Findings

### Critical

None.

### Important

#### I1. The bootstrap's rescue text leads to an entry that `revoke` removes and does not revoke

- **Where:** `crates/droidless-secrets/src/rescue.rs:24` (the fix text: `secrets import … --kind
  service-account`); `crates/droidless-cli/src/commands/secrets.rs:251-264` (`secrets import`
  checks the file's `type` and stores only `--field` values: no `clientEmail`, `keyId`, `projectId`
  or `type`); `crates/droidless-cli/src/commands/auth.rs:297-305` and `:365-375` (`revoke` treats an
  entry without `type`/`keyId` as a workload identity: asks *Remove … from the store?*, removes it,
  says *Removed … from the store.*, exits 0).
- **Scenario:** `droidless cloud bootstrap` makes a key; the Keychain refuses the put; droidless
  prints the rescue fix and the user runs it as given. Months later the key leaks and the user runs
  `droidless auth service-account revoke`. The entry is deleted from the store, the key stays valid
  at Google, the only record of which key it was (the `private_key_id` inside the secret) is gone,
  and the command exits 0. `docs/credentials.md:153-155` warns about entries made by
  `secrets import`, but droidless's own error text sends the user there, and `docs/secrets.md:265`
  shows that text.
- **Why the per-task reviews missed it:** Task 20's review (its Minor 2) judged the gap "latent"
  because "every writer sets both fields"; `secrets import` is a writer of the same entry and does
  not. The rescue text is Task 2's.
- **Fix (both halves, small):**
  1. `secrets import` of kind `service-account` records the same four fields as
     `auth service-account import` (`auth::Account::of_key`, or `type: external_account` alone),
     from the parse `check_service_account` already does. Metadata only; nothing secret.
  2. `revoke` removes from the store alone only when `type == "external_account"`. Any other entry
     without `keyId` reads the secret (`revoke` is `MayAsk`), parses it with
     `ServiceAccountKey::parse` for the email and key ID, and revokes as usual; or, if the owner
     prefers no passphrase there, refuses with `[account] … does not say which key it is — delete it
     at <console page> and run droidless secrets rm …`.
  - Tests: rescue → the printed `secrets import` → `revoke` sends the `DELETE` at Google; an entry
    with no fields and a key secret is revoked, not just removed. Drop the paragraph at
    `docs/credentials.md:153-155` once both hold.

### Minor

| # | Where | What | When |
|---|---|---|---|
| M1 | `commands/auth.rs:556-559`, `:592-598`; `droidless-secrets/src/resolve.rs:92`, `:113-120` | "Several entries and no developer": `auth status --json` gives `credential: null`, the same as none (only the human text names them); `api` then fails `[config]` exit 10, the one store-shaped failure of an account command that is not 20, and `docs/api.md:120` does not list it. Add `"several": [names]` (or a `credential.ambiguous`) to the JSON; make the resolver's error `Usage` (it is "pass --developer") or restage it to `Account`; one docs row. (Ledger: Task 21's carry-over.) | **now** (JSON contract, before anyone reads it) |
| M2 | `commands/cloud.rs:55`, `:142-145`; `context.rs:499-507` | `cloud bootstrap` without `--github` under `DROIDLESS_NO_SECRET_STORE=1`, `--dry-run` included, fails `[account] the secret store is closed here … — give the secret in its NAME or NAME_FILE variable`: a fix about reading a secret, for a command that wants to store one. Give bootstrap its own fix (`run it where droidless may open the store, or use --github`), or plan `Wanted::Key` and stop only before the key is made. | **now** (text) |
| M3 | `droidless-http/src/google.rs:89`; `droidless-google-auth/src/client.rs:58-59`; `user.rs:27-38` | A 401 from a Cloud host (bootstrap, revoke) gets `check it with droidless auth status`, but `auth status` says nothing of the Cloud login. A token from `DROIDLESS_GCLOUD_ACCESS_TOKEN` is also "refreshed" and resent unchanged. Pick the 401 fix by host as 403 already does (`run gcloud auth application-default login again, or give a fresh DROIDLESS_GCLOUD_ACCESS_TOKEN`). | **now** (text) |
| M4 | `google.rs:52-57`, `token.rs:62-69`, `droidless-cloud/src/operation.rs:24-36` | Google's own text (`error.message`, `error_description`, an operation's `error.message`) goes into a cause as it is: a ` — ` or a newline in it breaks "one dash, one line", which `error_test.rs` checks only for droidless's own strings. Fold whitespace to one space and ` — ` to `; ` where Google's text is quoted. | M3 (the Play API client quotes much more of it) |
| M5 | `droidless-google-auth/src/external_account.rs:170-173`, `:321`; `droidless-core/src/fs.rs:46-52` | A federation file's `credential_source.file` may name any path: a FIFO or a terminal device blocks the command for ever; a relative path is resolved against the directory droidless runs in *at use*, not where the file was imported; any file of up to 64 KiB (an SSH key) is read and sent as `subject_token`, to Google's STS only. Require an absolute path at parse time and a regular file at read time (`fs::read_secret` itself, or a check before it). | **now** (two checks) |
| M6 | `droidless-http/src/message.rs:52-61`, `:124-135`; `external_account.rs:85-91` | A refused URL is echoed whole but for its user part: a query value (`?key=…`, `?access_token=…`) given to `api`, or inside a federation file's URL, is quoted in the error. Echo it through `shown_url`'s parameter rule, or without the query. | M3 |
| M7 | `commands/cloud.rs:233-238`, `:182-188`; `docs/credentials.md:129-131` | `auth service-account create` (and bootstrap over an existing entry under `create`) replaces the stored entry with no word about the old key: the plan says *A new key will be made and stored as …*, the old key ID is gone from droidless, and the key stays valid at Google. Say *replacing the stored key `<keyId>`, which stays valid at Google until you delete it* in the plan line and the result. | **now** (text) |
| M8 | `droidless-cloud/src/checklist.rs:38-71`; `docs/cloud.md:153-157` | `by_hand` with `--github` lists no pool, provider or grant. It is documented, but the printed checklist is incomplete and exit 20 says "do the steps above by hand". Add the three manual steps with their console pages, or refuse `--github` without a login with a fix to log in. | M3, or with M6's console work |
| M9 | `droidless-http/src/hosts.rs:38`, `external_account.rs:18`, `:233-234`, `client.rs:12` | `.actions.githubusercontent.com` is declared three times; the comment at `external_account.rs:233` says "no host is pinned" for GHES, but `Hosts::check` pins it (rightly, and the docs say GHES is unsupported). Export the suffix from `droidless-http` and fix the comment. | opportunistic (next touch of `google-auth`) |
| M10 | `droidless-cloud/src/apply.rs:166-173` | A plan step `apply` does not know is `Stage::Usage` (exit 64) with *report this as a bug*; the codebase's convention for a programming error is `Stage::Run` (`context.rs:604-609`). | opportunistic |
| M11 | `docs/architecture.md:47`; `docs/security.md:243`, `:256-260` | `architecture.md` says `droidless-http` exists with "rate limit … resumable and multipart upload" (planned for M3–M5). `security.md` says "Errors hide the same things" as `--verbose`; errors hide the path token and quote only `error`/`error_description`/`message`, which is safe but not the same rule. "Tokens: in memory only" should add that wiping is best-effort: the HTTP response buffer and the JSON parse that reads a token are not wiped (the carry-over ruling below). | **now** (docs) |

## Decisions asked for

### D1. The JSON copies of tokens (`serde_json::Value`, Tasks 11 and 12)

**Ruling proposed: accept, and say so in `docs/security.md` (M11).**

- The same bytes are already in `Response.body` (a plain `Vec<u8>`) and in ureq's and rustls's
  buffers. Wiping only the `Value`'s `String` buys nothing while those stay.
- Wiping every one means a zeroizing body in `droidless-http` and a hand-written token parser in
  `google-auth`: a day's work for a defence against reading droidless's own memory, which the
  process hardening (no core dumps, not dumpable, `PT_DENY_ATTACH` in the agent) already raises.
- An access token lasts an hour. The long-lived secrets (key, refresh token, client secret) never
  pass through a `Value`: they deserialize straight into `Secret`.
- Cost if wrong: an access token readable in freed heap for up to an hour by something that can
  already read droidless's memory.

### D2. The GitHub trust follows the repository's name (Task 16, Minor 6)

**Not decided here; needs the owner.** The provider's condition and the `principalSet` name
`assertion.repository`; a deleted repository recreated under the same name, or another provider
added to the pool, inherits `roles/iam.workloadIdentityUser`. Google's guidance pins
`repository_id`/`repository_owner_id`. droidless cannot look those numbers up (`api.github.com` is
not on its host list), so the fix needs either a new option (`--github-repository-id`, the user
pastes it) or a new host. It is documented (`docs/cloud.md:275-282`, `security.md:268`). I
recommend deciding it before the first release (M10) and before anyone outside the owner uses
`--github`; it does not block this merge.

## Triage of the ledger

**Must be fixed before merge**

| Ledger item | Reason | Finding |
|---|---|---|
| Final-review carry-over: `revoke` of a `secrets import` entry leaves the key at Google | droidless's own rescue text produces such an entry | I1 |
| Task 20 review, Minor 2: an incomplete `service_account` entry is only removed | the same gap | I1 |
| Task 21: "several" `credential: null`, exit 0 vs the resolver's error | a JSON contract, cheaper to set now | M1 |
| Final-review carry-over: tokens through `serde_json::Value` | decide once | D1; docs in M11 |

**Deferred to a named milestone**

| Ledger item | Milestone |
|---|---|
| Final-review carry-over: split `context.rs` (753 lines) into `context/api.rs` | M3, first task that adds to `Context` |
| Task 14: `ApiClient::send` clones the request (a bundle copied per call) | M4/M5, as the ledger says |
| Task 15: `apply` reads display text (subjects, `details`) as instructions; Task 16: the project number travels in `details` | M6, when the invitation step moves to `droidless-console` and `Step` is touched anyway |
| Task 17: `developer use` edge cases (empty value, tab before a comment, `\"`, LF into CRLF, invalid "nested" test YAML) and `--dry-run` previewing a change the file would refuse | M7, with `setup --sdk`, which needs the same line edit (ruling 3) |
| Task 19, Minor 3: `hide_path_secrets` replaces every occurrence of a short token segment (`tokens/1` hides every `1`) | M3 (purchases and orders come with M9, but the client lands in M3) |
| Task 13: a 5xx on refresh says "log in again"; empty credential strings accepted | M3 |
| Task 14: the no-credential fix omits `--developer` when the store holds other developers' entries | M3 |
| Task 3: `put_is_a_config_error_when_the_agent_holds_another_key_for_the_store` flagged LEAK once in 40 runs; Task 6: a dropped server's port can be reused under parallel tests, the proxy child test has no timeout | M3, first task (CI flake risk on four runners) |
| Task 22: the Play permission names in `docs/cloud.md`; Task 15: Resource Manager's 403 for a missing project; Task 13: `x-goog-user-project` with an `authorized_user` login | M2 acceptance run (the owner's) |

**Checked and closed, no change needed**

- Task 0 carry to Tasks 5/6/11 (`rsa::PrivateKey`, `try_sign_with_rng`, `.proxy(None)`): done; the
  proxy is proven by a test.
- Task 0 ruling, the gate warning-free at M2b's end: 0 cargo warnings; deny's remaining warnings
  are `duplicate` only.
- Task 1 carry (deflake the 32-connection test): done in Task 3 and fixed again in its round.
- Task 2 carry (rescue names the path when only the directory sync fails): done (`rescue.rs`).
- Task 10 carry (path tokens in errors) and the Task 19 carry (`error.message`, `Url`'s `Debug`):
  `shown_path` in every error and `Debug`; `hide_path_secrets` on Google's message.
- Tasks 12/13 carry (no fake `TokenSource` in testkit): followed.
- Task 12: `impersonate` names the file's origin in GitHub mode: unreachable, since `github()`
  checks the email first.
- Task 13 carry (errors name the credential file's path): `select::named`, `auth::in_file`,
  `user::bad_file`.
- Task 14 carries: `expect(dead_code)` removed (none left in the workspace); the context tests use
  a `ScriptedTransport` seam.
- Task 15: `apply` does not check `plan.project == request.project`: both come from one request in
  `cloud.rs:58-70`; `by_hand -> Result`: done.
- Task 18: the transport is built under `--no-verify`/`--dry-run`: it sends nothing; the external
  account nulls are documented.
- Task 19: `%3A` in the token segment (Google writes a literal `:`); Task 20: the no-login console
  link uses the email's project (display only).
- Task 22 carry: the 64 KiB limit is in the spec (`Credentials and secrets`).
- Task 4: `server.rs:59` calls `droidless_sys::user_id()` at a composition root, which is where a
  seam is built.
- Task 5: `http://127.0.0.1:80` refused with a misleading cause (test endpoint only); Task 6:
  timeouts are constants (nothing asks to configure them).

**Stay parked** (none changes the verdict)

- lanekeep (Tasks 1, 7): nested block comments, `\u{..}` escapes, `.expect` counts, the
  `HashMap<(A,B), Secret>` false positive, receiver-blind method bans, fixture-config drift, no
  fixture for `webpki-roots`/`rustls-pki-types`.
- Test shape and coverage: Tasks 2, 3, 4, 8, 9, 10, 11, 12, 16, 18, 19 (Minors 1, 2, 4, 5), 20
  (Minors 1, 3, 4, 5).
- Style: Task 8's two impl blocks and 4-tuple; Task 9's `Attempt` reshaping; Task 18's `in_file`
  beside `named`; Task 19's `message` ↔ `trace` module cycle; Task 16's `gone` calling any
  non-`ACTIVE` state "deleted"; Task 20's removal fix without `--store`.

## Fix now (one wave)

1. **`secrets import --kind service-account` records the account's fields; `revoke` revokes or
   refuses an entry without them.** Tests through the rescue path. (I1)
2. **`auth status --json` names the entries when several fit; the resolver's "several" error is not
   `[config]`.** One docs row each in `credentials.md` and `api.md`. (M1)
3. **Texts:** bootstrap's closed-store fix (M2); the 401 fix by host (M3); the replaced key named in
   `create`'s plan and result (M7).
4. **Federation file:** absolute `credential_source.file` at parse, regular file at read. (M5)
5. **Docs:** `architecture.md:47`; `security.md:243` and the Tokens bullet. (M11, D1)

Items 1 to 3 are in `droidless-cli` (item 1 also `droidless-secrets`'s rescue test, item 3's 401
text in `droidless-http/google.rs`); item 4 is `droidless-google-auth`; item 5 is docs.

## Declined to judge

- **`Retrying` repeats a `POST` answered 503** (the plan's decision). A 503 on IAM's key create
  that Google had in fact processed would leave an orphan key against the 10-key limit. Google
  documents 503 as not processed; the owner's table stands.
- **The GitHub `repository` claim's case.** The provider's condition compares
  `assertion.repository` exactly; if GitHub sends the repository's own capitals and the user types
  `--github acme/app` for `Acme/App`, STS refuses at CI time. I could not check GitHub's claim
  offline; the acceptance run's federation line (Task 22 step 6) will show it.
- **`cloud bootstrap` keeps a stored key for another project.** `Wanted::Nothing` follows the entry's
  name only, so a bootstrap of a new project with an existing `…@<developer>` entry makes the new
  account and no key. This is the plan's rule ("makes a key only when the store has no service
  account for that developer").
- **A federation file's subject token is sent to Google's STS** whatever file it names (M5 covers
  the device and relative-path cases). Google is the trusted party in this design.
- **`api` reads `--input -` to its end before a `DELETE`'s question** (Task 19, Minor 4): DELETE
  bodies are rare and `--yes` works; whether to document it is the owner's call.
- **The Windows run time** of the new crates (ring under MSVC builds and its tests pass on PR #3's
  Windows leg; nothing ran against Google there). Milestone 10, as the plan says.
- **Whether the Play permission names in `docs/cloud.md` are Google's current wording**: the
  acceptance run checks them.
