# Pre-flight conflict scan: plan 2b (credentials), tasks 0 to 22

Plan: `docs/superpowers/plans/2026-11-30-m2b-credentials.md` (refreshed against `889b6b2`).
Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Branch `m2/credentials`, read 2026-11-30.
Nothing in the plan or the code was changed.

Checked against the code: `crates/droidless-{core,secrets,vault,agent,sys,testkit,cli}`, `lanekeep.json`,
`lanekeep/rules/*.ts`, `lanekeep/selftest.sh`, `deny.toml`, `justfile`, `AGENTS.md` (on disk: 12 golden rules).
Checked against the registry and the advisory database (read today): `rsa` 0.10.0 is released, needs
`sha2 ^0.11` (one copy with the workspace's 0.11.3), and RUSTSEC-2023-0071 lists `patched = [">= 0.10.0"]`;
`ureq` 3.5.2 has the `rustls` (ring + webpki-roots) and `gzip` features the plan names.
Checked on this machine: a crate that depends on `ring` 0.17.14 does **not** build for
`x86_64-pc-windows-msvc` (`assert.h` not found) or `x86_64-unknown-linux-gnu` (`x86_64-linux-gnu-gcc` not
found) from the Mac. Docker (colima) is up; lanekeep, nextest, deny, typos, machete and just are installed.

Finding ids (F1 to F19 conflicts, D1 to D4 defects, S1 to S2 spot-check mismatches, E1 to E15
environment) are explained under "Proposed rulings".

## 1. Pairs of tasks that share a file or an interface

| # | Tasks | Shared file or interface | Produced against consumed | Found |
|---|---|---|---|---|
| P1 | 0–5 | `Cargo.toml`; `url` | T0 declares `url = "2"`; T5 wraps `url::Url` (`host_str`, `port`, `username`) | OK |
| P2 | 0–6 | ureq agent settings | T0 S3 finds `max_redirects(0)`, `http_status_as_error(false)`, timeouts, proxy off; T6 relies on them | OK; T6 depends on the proxy finding of T0 S3 |
| P3 | 0–11 | `rsa`, `sha2`, `Rng` | T0 S1 `rsa = { version = "0.10", features = ["sha2"] }`; T11 needs `pkcs1v15::SigningKey::<Sha256>`, `from_pkcs8_pem`, `sign_with_rng` | **F1** |
| P4 | 0–15 | `Cargo.toml` | appended crate lines | OK |
| P5 | 0–6, 0–11 | `deny.toml`, `cargo deny check` | T0 may add the ring clarify; T6 and T11 expect four `ok` | OK; T0 S2's stop-and-ask will not trigger (advisory patched) |
| P6 | 1–7 | `lanekeep.json`, `lanekeep/fixtures/lanekeep.json`, both call lists, `restricted-imports` | T1 and T7 each add entries identically to both lists | OK; `selftest.sh` enforces the two lists equal |
| P7 | 1–8 | secret-name vocabulary | T1's list after the change; T8 says its list is that list | **F6** |
| P8 | 1–2 | `crates/droidless-core/src/fs.rs` | T1 carves `fs.rs` out of the new methods; T2 adds `sync_dir` there | OK |
| P9 | 1–3 | new restricted methods vs agent code | T1 carves `keyring.rs` `metadata()` (verified: the only call today); T3 edits `keyring.rs`, `endpoint.rs` with `fs::owner_and_mode` (a free fn) | OK if T3 adds no `.metadata()` / `.is_dir()` method call |
| P10 | 1–22 | `AGENTS.md` | T1 edits golden rule 12; T22 adds rule 13 and rows | OK |
| P11 | 2–20 | `store_or_rescue` text | T2: fix `run droidless secrets import <NAME> --file <path> --kind <kind>` (+ runtime sentence); T20 test expects `droidless-rescued-…` and `droidless secrets import` in messages | OK (Home has no runtime dir: `<data>/rescued`) |
| P12 | 2–22 | `docs/secrets.md` rescue sentence | T22 repeats T2's sentence | OK |
| P13 | 3–4 | `droidless-vault/src/store.rs`, `store_test.rs`, `commands/secrets_test.rs`, `docs/secrets.md` | T3 changes `status`; T4 adds `check_passphrase` | OK, disjoint functions; T3 before T4 |
| P14 | 3–14 | `droidless_vault::Held` literals; KeyCache fakes; `Seams` literals | T3 adds `granted` to every `Held { … }`; T14 moves `secrets_test.rs`'s fake into `home_test.rs` | OK in order; T3's file list misses one literal (**F4**) |
| P15 | 3–21 | `Held.granted`; `status()` with no key fetch | T21 reads `places().held()`, `status().locked` | OK |
| P16 | 3–22 | `docs/security.md` ("Where the socket is") | append | OK |
| P17 | 4–14 | `context.rs`, `context_test.rs` | T4: `vault_store() -> Result`, `real_system_store` passes clock and user id; T14 adds fields and methods | OK, T4 first |
| P18 | 4–17 | `cli.rs`, `registry.rs`, `commands/mod.rs` | T4 `SecretsCommand::List(ListArgs)`; T17 four new `Commands` | OK; `registry_test.rs` needs rows for T17 (**F3**) |
| P19 | 4–18 | `commands/secrets.rs` | T4 edits `list`, `passwd`, `migrate`; T18 makes `delete_source(context, file, name, delete_file)` `pub(super)` | OK (today: private, `(context, &ImportArgs)`) |
| P20 | 4–20 | `Context::vault() -> Result<Arc<VaultStore>>`, `VaultStore::data_key()` | T20 consumes | OK (both exist) |
| P21 | 4–22 | `docs/secrets.md` `list` row | append | OK |
| P22 | 5–6 | `droidless-http/src/lib.rs`; `Hosts::{check, route}`, `Request`, `Response`, `Failure` | names match | OK |
| P23 | 5–7 | testkit `Cargo.toml` lists `droidless-http` (feature `testing`), not ureq | OK |
| P24 | 5–8 | `Transport`, `Body::SecretForm`, `Url` | OK |
| P25 | 5–9 | `Transport`, `Failure::{Refused, Network}`, `Method`, `crate::testing::ScriptedTransport` | OK (the http↔testkit dev cycle is avoided as the plan says) |
| P26 | 5–10 | `Request`, `Response`, `Url::with_query` | OK |
| P27 | 5–11 | `Request::new(Method::Post, Url::parse(TOKEN_URL)?).body(Body::SecretForm(..))`, `Response::json`, `ScriptedTransport` | OK |
| P28 | 5–12 | `Url::parse` on URLs read from a federation file or `ACTIONS_ID_TOKEN_REQUEST_URL` | T5 refuses as `Stage::Usage`; GC: a bad credential file is `Config` | **F16** |
| P29 | 5–13 | `Transport` | OK |
| P30 | 5–14 | `Hosts::from_env`, `impl Transport for Arc<dyn Transport>`, `ScriptedTransport` held as `Arc` in `Home` | receiver of `then*` unspecified | **F17** |
| P31 | 5–15 | `Request`, `Method`, `Url`, `Body::Json` | OK |
| P32 | 5–19 | `api_url(target) -> Result<(Url, &'static str)>`, `Method::{parse, changes}` | OK; `parse` must ignore case (T19 "in any case"; T5 silent) |
| P33 | 5–6–11 | testkit `lib.rs`, `Cargo.toml` | three appends (`transport`, `loopback`, `keys`) | OK |
| P34 | 5–22 | host list in `docs/api.md`, `docs/security.md` | OK |
| P35 | 6–7 | `TcpListener::bind` | T6's "closed port" test in `ureq_transport_test.rs`; T7 allows `TcpListener::bind` only in testkit | **F10** |
| P36 | 6–9 | `Retrying<UreqTransport>` against `LoopbackServer` (302) | OK |
| P37 | 6–14 | `UreqTransport::new(hosts, user_agent)` | OK; T6 tests pass `droidless/0.0.0` themselves |
| P38 | 6–19 | `LoopbackServer::{start, then, received, endpoint}`, `Received { target, headers }` | OK; the server must lower-case header names (T19 asserts `authorization`) |
| P39 | 8–14 | `Traced::new(inner, Arc<dyn TraceSink>, clock)`; `impl TraceSink for Messages` | OK (`Messages` is `Clone + Send + Sync + Debug`) |
| P40 | 8–19 | `--verbose` lines in the e2e test | OK: `access_token` redacted, `authorization` never traced |
| P41 | 9–14 | `Retrying::new(inner, Arc<dyn Sleeper>)` | OK (`seams.sleeper` is `Arc<dyn Sleeper>`) |
| P42 | 10–12 | `api_error(&Request, &Response) -> Error` | OK |
| P43 | 10–13 | 403 quota-project fix names `DROIDLESS_GCLOUD_ACCESS_TOKEN` | OK |
| P44 | 10–14 | 401 fix; T14 asserts `api_error` "ends `check it with droidless auth status`" | OK; fix holds a second ` — ` (**F15**) |
| P45 | 10–15 | `api_error` | OK |
| P46 | 10–19 | `pages(&mut dyn FnMut(&Request) -> Result<Response>, &Request, usize)` | OK: the closure clones into `ApiClient::send(Request, ..)` (`Request: Clone`) |
| P47 | 11–12 | `TokenSource`, `AccessToken`, `Identity`, `CREDENTIAL_MAX`; `google-auth/src/lib.rs` | OK |
| P48 | 11–13 | `ServiceAccountKey::parse`, `ServiceAccountSource::new(key, transport, clock, random)`, `TOKEN_URL` | OK |
| P49 | 11–14 | `TokenSource`, `Cached::new(Box<dyn TokenSource>, clock)`, `forget()` | OK |
| P50 | 11–18 | `parse(&Secret)` with pub `client_email`, `private_key_id`, `project_id`; `token(&[scope])`; `service_account_json` | OK |
| P51 | 11–19 | `service_account_json` in `tests/api.rs` | OK |
| P52 | 11–20 | `ServiceAccountKey::parse` of the new key | OK |
| P53 | 11–21 | `ServiceAccountKey::parse` for the email | OK for `service_account`; see T21 row |
| P54 | 12–13 | `ExternalAccount::parse`, `ExternalAccountSource::new(config, transport, clock)` | OK |
| P55 | 12–14 | `ExternalAccount::github(provider, sa, env)`; `Error::restaged` (T14) | `restaged` arrives after T12 needs it | **F16** |
| P56 | 12–18 | `ExternalAccount::parse` at import; email via `identity()` (fields private) | OK |
| P57 | 13–14 | `person(env, transport, clock, random) -> Result<Option<Box<dyn TokenSource>>>`; `quota_project()` | OK |
| P58 | 13–22 | the `x-goog-user-project` check moved to acceptance step 5 | OK |
| P59 | 14–15 | `ApiClient::send(Request, &[&str]) -> Result<Response>`; `ApiClient::new(transport, Box<dyn TokenSource>, clock)` | OK; cloud tests write their own fixed-token `TokenSource` (trait is pub) |
| P60 | 14–17 | `home_test.rs` (`Home`, `Ran`); `Context::developer` | OK |
| P61 | 14–18 | `require_developer`, `account_store`, `transport`, `SERVICE_ACCOUNT` | OK |
| P62 | 14–19 | `Context::api()`; `context.rs` (T19 adds `read_input`) | OK |
| P63 | 14–20 | `require_developer`, `account_store`, `cloud_login`; `droidless-cli/Cargo.toml` | OK |
| P64 | 14–21 | `account_store` never called under `DROIDLESS_NO_SECRET_STORE=1` | OK |
| P65 | 14–22 | lookup order in `docs/credentials.md` | OK |
| P66 | 15–16 | `plan.rs`, `apply.rs`; `Bootstrap`, `Wanted::Github`, `Step`, `Plan`, `Applied.federation`, polling | project number for a new project | **F18** |
| P67 | 15–20 | `Cloud::new(ApiClient, Arc<dyn Sleeper>)`, `plan`, `apply -> Result<Applied, Box<Failed>>`, `delete_key`, `by_hand`, `invitation`, `NewKey` | OK |
| P68 | 16–20 | `Applied.federation` printed as `DROIDLESS_WIF_PROVIDER=…`, `DROIDLESS_WIF_SERVICE_ACCOUNT=…` | OK, names match T14 |
| P69 | 17–18 | `commands/auth.rs` stub; `SaImportArgs` declared in T17 | OK |
| P70 | 17–19 | `commands/api.rs` stub; `ApiArgs` | OK |
| P71 | 17–20 | `commands/{auth,cloud}.rs`; `BootstrapArgs`, `SaRevokeArgs`; `run_bootstrap(context, args, always_new_key)` | OK |
| P72 | 17–21 | `auth::status`; `auth status` registered `Never` | OK |
| P73 | 18–20 | `auth.rs`, `auth_test.rs`; entry fields `clientEmail`, `keyId`, `projectId`, `type` | OK |
| P74 | 18–21 | `auth.rs`, `auth_test.rs`; metadata read by `status` | OK |
| P75 | 20–21 | `auth.rs`, `auth_test.rs` | OK |
| P76 | 17…21–22 | JSON shapes and exit codes the docs repeat | OK; docs land only in T22 (**F7**) |

## 2. Each task against itself

| Task | Tests against code; files created against files touched | Found |
|---|---|---|
| 0 | S1's `rsa` line cannot resolve; S3 needs a temporary CI job | **F1**, **F2**, E1 |
| 1 | Consistent. The fixture `bad/restricted-methods.path.rs` is said to be "in a file under `crates/droidless-cli/`", but cases are flat files under `lanekeep/fixtures/cases/bad/` (the `from` globs report it anyway) | minor: drop the phrase |
| 2 | Consistent; private `save` changes return type (allowed: "no signature changes" means public). Three tests pass before the change | **F19** |
| 3 | Files miss `crates/droidless-cli/src/context_test.rs` (its `HeldKeys` builds `droidless_vault::Held { … }`) and `crates/droidless-agent/src/client_test.rs` (four `start_lease(` calls gain `clock`). N1's test cannot build a `PinnedPeer` with PID 0 and duplicates `peer_pid_is_unsupported_when_the_caller_is_in_another_pid_namespace`. Two bad names | **F4**, **F14**, **F8** |
| 4 | Files miss `crates/droidless-secrets/src/secret_service_test.rs` (lines 669–670 call `SecretServiceStore::new(env, interaction)`; Linux-only, so the Mac will not see it). `list_is_a_usage_error_when_the_adapter_is_unknown` is green before the change (clap refuses an unknown `--store` with 64); the N2 `rm` tests are coverage | **F5**, **F19** |
| 5 | Consistent. One banned condition; `ScriptedTransport::then*` receiver unspecified; `Method::parse` case unspecified | **F8**, **F17** |
| 6 | Consistent; how the "closed port" is obtained collides with T7 | **F10** |
| 7 | Consistent; "the same carve-outs" for `std::net::UdpSocket` is ambiguous (three different carve-out sets above it) | minor: name them |
| 8 | Tests match rules; the vocabulary claim is false | **F6** |
| 9 | Two names without `_when_` | **F8** |
| 10 | Consistent; the exact-text test pins a fix with a second ` — ` | **F15** |
| 11 | One banned condition. "The RNG trait cannot fail" predates `rsa` 0.10 (`rand_core` 0.10, `signature` 3 offer fallible `TryCryptoRng` / `try_sign_with_rng`); S3 of T0 settles it. testkit → google-auth plus google-auth → (dev) testkit is a dev cycle: harmless while only strings cross | **F8**; note |
| 12 | `parse_rfc3339…` sits in the google-auth table but lives in `text_test.rs` (listed in Files). Step "check against Google's page and google-github-actions/auth" needs the web | **F16**, E4 |
| 13 | Consistent | OK |
| 14 | One name without `_when_`. "Home from Task 14 on" vs GC "Tasks 17 to 21": harmless. Rename the existing test to `account_resolver_reads_…` with the method | **F8** |
| 15 | Two bad names. "plan reads only" holds (T16's `:getIamPolicy` is a read by POST) | **F8** |
| 16 | `<number>` comes from "the project read", which is a 404 for a project this run creates | **F18** |
| 17 | Files miss `crates/droidless-cli/src/registry_test.rs`; its `path_of_names_the_registered_path_when_given_each_parsed_command` needs arguments for `developer use` (`ID`), `auth service-account import` (`--file f`), `auth service-account create` and `cloud bootstrap` (`--project-id p`), `api` (`GET /androidpublisher/v3/x`), else `try_parse_from(..).unwrap()` panics | **F3** |
| 18 | Tests match rules. Re-implements `secrets import`'s replace/confirm/document flow beside it. Reads the file with `VALUE_MAX`, while T11 defines `CREDENTIAL_MAX` for credential files (refresh note 12 chose this). One negative-only test | **D4**, **D2** |
| 19 | Creates `crates/droidless-cli/tests/api.rs`. One name without `_when_`. `--dry-run` on a `GET` is unspecified | **F9**, **F8** |
| 20 | Files omit `crates/droidless-cli/Cargo.toml`, which its step changes (gains `droidless-cloud`). One name without `_when_` | minor; **F8** |
| 21 | `credential` from `_FILE` is parsed with `ServiceAccountKey::parse`, which refuses an `external_account` file; the store case with no developer (Resolver: bare, else the only one, else "several") is unspecified. One banned, negative-only name | **F8**, **D2**; gap |
| 22 | Creates `docs/acceptance-m2.md` in Files, yet the record is "in its own pull request" by the owner after the merge. "On his Mac" vs acceptance item 7's `xss-lock` (Linux X11) | **F11**, **F12**, E6–E15 |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

| Id | Where | Conflict |
|---|---|---|
| F1 | T0 S1 vs the registry | `rsa` 0.10.0 has no `sha2` feature (sha2 is a plain dependency); `pkcs1v15` is a non-default feature the signer needs; the workspace's `sha2` has `default-features = false`, so `oid` (default in 0.11.3, needed for `SigningKey::<Sha256>::new`) is off. `cargo` refuses the line as written. |
| F2 | GC "CI" substitute vs this machine | The ledger's substitute (clippy for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` on the Mac) cannot build `ring` (verified). It breaks T0 S3 and every cross check once T6 puts ureq in the graph; the spec wants each account crate built and tested on Windows from its milestone. |
| F3 | T17 Files vs T17 step "registry_test passes" | `registry_test.rs` must change. |
| F4 | T3 Files vs code | `context_test.rs` and `droidless-agent/src/client_test.rs` stop compiling. |
| F5 | T4 Files vs code | `droidless-secrets/src/secret_service_test.rs` stops compiling on Linux. |
| F6 | T8 vs T1 | T8 says it uses T1's vocabulary but omits `keystore`, `api_key`/`apikey`, `signing_key`, `private_key_pem`, `data_key`. |
| F7 | GC "Every new command: … a docs page" vs T17–T21 | Commands land in 17–21, their pages in 22. |
| F8 | Golden rule 2 / lanekeep `test-naming` vs 12 mandated names | No `_when_`: `session_alive_is_true_for_this_session_and_false_for_a_wrong_start_time` (T3), `send_honours_retry_after_but_never_more_than_a_minute`, `send_does_not_repeat_a_refusal` (T9), `send_refuses_githubs_host_before_any_token_is_made` (T14), `by_hand_is_all_manual_with_a_console_link_per_step` (T15), `api_refuses_a_foreign_host_before_any_token_is_made` (T19), `revoke_is_exit_23_without_a_terminal_and_no_yes` (T20). Banned condition: `prune_…_when_called` (T3), `debug_of_a_response_…_when_printed` (T5), `debug_of_a_key_…_when_printed` (T11), `invitation_…_when_built` (T15), `status_shows_no_key_material_when_printed` (T21). None is over 90 characters (longest 89). |
| F9 | T19 vs `AGENTS.md` | "A test of the built binary → `crates/droidless-cli/tests/cli.rs`"; T19 creates `tests/api.rs`. |
| F10 | T7 vs T6 | A test that binds a `TcpListener` for a closed port in `droidless-http` breaks T7's rule (`!crates/droidless-testkit/**` only, no `!**/*_test.rs`). |
| F11 | T22 Files vs T22 last bullet | Who creates `docs/acceptance-m2.md`, and when. |
| F12 | T22 "on his Mac" vs item 7 | `xss-lock` is a Linux X11 screen locker. |
| F13 | GC "ureq, rustls and sockets appear in no other crate" vs code and T6 | The agent uses Unix sockets and named pipes; the testkit's `LoopbackServer` uses TCP. |
| F14 | T3 N1 test vs `droidless-sys` | `PinnedPeer` has a private `process` (pidfd or audit token) that no test can fake with PID 0; the PID check already has a Linux test that the new one repeats. |
| F15 | Golden rule 8 (`[stage] cause — fix`) vs T10's 401 and 403 fixes | Each fix holds its own ` — `, so the error reads `cause — a — b`. |
| F16 | T5 `Url::parse` (`Usage`, 64) vs GC "a bad credential file is `Config`" (T12) | A URL inside a federation file or `ACTIONS_ID_TOKEN_REQUEST_URL` that fails `Url::parse` would exit 64; `Error::restaged` arrives in T14, after T12. |
| F17 | T5 vs GC/T14 `Home` | `Home` holds `Arc<ScriptedTransport>` and scripts it in tests, so `then`, `then_json`, `then_failure` must take `&self`; the testkit's own precedent `ScriptedProcessRunner::then(self, …) -> Self` is by value. |
| F18 | T16 vs T15 | `<number>` "from the project read" does not exist when the plan step is `create project`; nothing says apply reads it after the create. |
| F19 | Golden rule 1 (red, then green) vs T2, T4 | `write_atomic_replaces_the_file_when_its_directory_can_be_synced`, `write_new_private_creates_the_file_when_its_directory_can_be_synced`, `rescue_says_nothing_of_logging_out_when_the_file_is_under_the_data_directory`, `list_is_a_usage_error_when_the_adapter_is_unknown`, and the two N2 `rm` tests pass before any code changes. |

## 4. What a reviewer would treat as a defect

| Id | Defect | Where |
|---|---|---|
| D1 | Test names | F8 (12 names) |
| D2 | Negative-only tests: pass if the command fails before printing anything | `debug_of_a_response_and_a_request_…` (T5), `debug_of_a_key_…` (T11), `no_stream_shows_the_private_key_when_a_key_is_imported_verbosely` (T18), `status_shows_no_key_material_when_printed` (T21) |
| D3 | Tests that cannot be red first | F19 |
| D4 | Duplication the plan invites | T3 repeats the PID-namespace test (F14); T18 re-implements the replace/confirm/JSON flow of `secrets::import` with only `delete_source` shared; T11, T12, T13 each format `(<error>: <error_description>)` cut at 200; T1 and T7 mirror two call lists (deliberate, enforced by `selftest.sh`) |

No test that asserts nothing is mandated (an empty "Assert" cell is a gap in the table, not an empty test;
`lanekeep/no-assertionless-test` is on).

## 5. Spot-check of what the plan consumes from the code

Every name in "What plan 2a's code gives this plan" was found with the stated signature: `Error::{new, with_fix,
stage, cause, exit_code}`, `Secret::{new, from, expose}` (+ `Deserialize`, redacted `Debug`/`Display`),
`Env::{get, os, no_secret_store, from_pairs}`, `Clock::{now, monotonic}`, `Sleeper::sleep`, `Random::fill`,
`Dirs`, `UserConfig::{load, parse(text, shown_path)}`, `Messages::{line, capture}`, `Ui::{result, text, message,
messages, mode}`, `render_json`, `rfc3339`, every `fs::` function named, `SecretStore` (with default `probe`),
`EntryName::{of, as_str, base, developer}`, `Entry`/`Metadata`, `Kind`, `Adapter`, `VALUE_MAX`,
`Resolver::new(env, open).resolve` → `Resolved { secret, source, entry }`, `store_or_rescue(store, entry,
secret, dirs, random)` (`Stage::Config`), `Seams` (11 fields, `real(&Env)`), `Context` fields and
`store`/`open`/`vault`/`confirm`/`developer`/`places`, `Settings`, `app::run_with`, `Io`, `cli::DryRun`, and the
testkit's `FakeClock::{at, advance}`, `RecordingSleeper::{new, slept}`, `SequenceRandom`,
`ScriptedPassphrase::{new, asked}`, `ScriptedProcessRunner`, `MemoryStore::{new, fail_puts, fail_removes,
answer}`. The things the plan says it changes are as it describes them today: `Held` without `granted`,
`AgentState::held(&self)`, `Code::Join` (15) and `encode_join`/`decode_join`/`join`, `places_pinned`,
`start`/`start_lease` with `&SystemClock`, `agent_dir(Option<&Path>, …)`, `linux::peer_pid`,
`SecretServiceStore::new(env, interaction)`, `Bus::session(env, clock, timeout)` calling
`droidless_sys::user_id()`, `vault_store() -> Arc<VaultStore>`, private `delete_source(context, &ImportArgs)`,
`passwd --dry-run` calling `data_key()`, `resolver()`/`developer()`/`Settings::verbose` under
`expect(dead_code)`, three `Seams` literals (`unlock_test.rs`, `secrets_test.rs`, `context_test.rs`), and
the `Home` fixture's methods.

| Id | Mismatch |
|---|---|
| S1 | `Stage::{Run = 2, Config = 10, …}` reads as discriminants; `Stage` has none (`Stage::Run as u8` is 0). The numbers come from `exit_code()`. |
| S2 | The testkit's scripted fakes are builders by value (`ScriptedProcessRunner::then(self, …)`); see F17. |

The `AGENTS.md` given to this session showed 10 golden rules; the file on disk has 12, so the plan's
"rule 12" (T1) and "rule 13" (T22) are right.

## 6. Steps this environment cannot supply

| Id | Task, step | Needs | Proposal |
|---|---|---|---|
| E1 | T0 S3: temporary CI job on four runners | GitHub remote and push | Local: run the spike natively on macOS, and in Docker on `linux/amd64` and `linux/arm64` (native gcc, so ring builds). Windows: not buildable here (F2); defer to the owner's first push, or the owner approves installing LLVM `clang-cl` plus an MSVC SDK (`cargo-xwin`, Microsoft's licence). |
| E2 | T0 end ("CI") | push and four green legs | Ledger substitute; Linux clippy and tests in Docker rather than cross. |
| E3 | T3 end ("CI") | push and four green legs | Ledger substitute works (no ring yet); Windows `prune(|_| true)` path compile-checked only. |
| E4 | T4 end ("CI") | push and four green legs | Ledger substitute; Linux tests (Secret Service) in Docker. |
| E5 | T6–T22: spec "every account crate builds and is tested on Windows from its milestone" | Windows build of ring | Defer the Windows build of `droidless-http`, `-google-auth`, `-cloud`, `-cli` to the first push; record it in `docs/acceptance-m2.md` as not checked until then. |
| E6 | T22: open the pull request; merge | GitHub remote; the owner | Owner. |
| E7 | T22 prerequisite: a service account invited to the developer account | Play Console | Owner. |
| E8 | Acceptance 1: `test` and `system-store` green on four runners | GitHub remote | Owner. |
| E9 | Acceptance 2: import a real key; `just test-system-store` on the real Keychain | the owner's key and login Keychain | Owner. |
| E10 | Acceptance 3: `api POST/GET/DELETE` of an edit | Play account; network to Google | Owner. |
| E11 | Acceptance 4: `secrets migrate --to vault`, then `session` running `api` twice | Play account; network to Google | Owner. |
| E12 | Acceptance 5 (and T13's deferred check): `cloud bootstrap --dry-run` on a scratch project, with and without `x-goog-user-project` | real Cloud project; the owner's gcloud login | Owner. |
| E13 | Acceptance 6: workload identity in a scratch GitHub repository | GitHub, a Cloud project, Google | Owner; or the line "federation has never run against Google". |
| E14 | Acceptance 7: `xss-lock` recipe; Keychain asks after an upgrade | a Linux X11 desktop; the owner's Mac | Owner; the `xss-lock` half needs a Linux desktop or VM, not the Mac (F12). |
| E15 | The acceptance record's own pull request | GitHub remote | Owner. |

Not blocked: T12's check of the two audiences against Google's page and `google-github-actions/auth`'s source
is a read-only web fetch, possible here (this machine reaches the internet); if the executing agent has no web
tool, the values stay as written and acceptance item 6 is their test. `cargo deny check` fetches the advisory
database from GitHub, which works here. T0 S2's "stop and ask the owner" will not fire (advisory patched).

## Proposed rulings

The spec binds; the plan argues from it; where the code and the plan disagree on a name, the code wins unless
the plan says it changes it.

- **F1. Ruling:** T0 S1 declares `rsa = { version = "0.10", features = ["pkcs1v15"] }` (defaults kept:
  `std`, `encoding`, `getrandom`), and `droidless-google-auth` (and the testkit, if it signs) takes
  `sha2 = { workspace = true, features = ["oid"] }`. S3's sign-and-verify proves it. **Why:** the registry
  has no `sha2` feature; RS256 needs the DigestInfo prefix, which needs `oid`. **Cost if wrong:** one
  manifest line in T0.
- **F2 / E1–E5. Ruling:** amend the ledger: for any check that builds `ring`, Linux clippy and tests run in
  Docker (native), and the Windows build of the ring-dependent crates is deferred to the owner's first push and
  listed as not checked; T0 S3's Windows leg is recorded the same way. Installing `clang-cl` or an MSVC SDK
  only with the owner's yes. **Why:** verified here that `ring` does not cross-build from the Mac; the spec's
  Windows requirement cannot be met locally. **Cost if wrong:** a Windows-only build error surfaces at the
  first push.
- **F3. Ruling:** add `crates/droidless-cli/src/registry_test.rs` to T17's files with the five argument rows.
  **Cost if wrong:** none.
- **F4. Ruling:** add `crates/droidless-cli/src/context_test.rs` and
  `crates/droidless-agent/src/client_test.rs` to T3's files. **Cost if wrong:** none.
- **F5. Ruling:** add `crates/droidless-secrets/src/secret_service_test.rs` to T4's files, and run T4's
  Linux clippy in Docker before its commit. **Cost if wrong:** a red Linux leg at the first push.
- **F6. Ruling:** T8 redacts a key that, lower-cased without `_` or `-`, ends in any word of T1's list
  (`secret`, `secretkey`, `password`, `passphrase`, `token`, `cookie`, `datakey`, `apikey`, `privatekey`,
  `privatekeypem`, `signingkey`, `keystore`, `credential`, `assertion`, `keydata`, plural allowed) or
  `privatekeydata`, or is `value`; `pagetoken` and `nextpagetoken` stay public. **Why:** the plan's own
  sentence says the two lists are one; the spec puts secrets out of every trace. **Cost if wrong:** a
  harmless field redacted in `--verbose`.
- **F7. Ruling:** the docs clause of the Global Constraints binds at the end of the plan; T22 meets it, and
  reviewers of T17–T21 do not ask for pages. **Cost if wrong:** none; T22 is in the same pull request.
- **F8 / D1. Ruling:** rename before execution, keeping each assertion:
  `session_alive_is_false_when_the_start_time_is_wrong` (with the true case as its own
  `session_alive_is_true_when_the_session_is_this_one`), `prune_drops_the_grants_of_terminals_that_are_gone_when_they_have_exited`,
  `debug_shows_no_body_or_token_when_a_request_and_response_are_formatted_with_debug`,
  `send_waits_at_most_a_minute_when_retry_after_asks_for_more`,
  `send_does_not_repeat_when_the_failure_is_a_refusal`,
  `debug_shows_no_private_key_when_a_key_is_formatted_with_debug`,
  `send_sends_nothing_when_the_host_is_githubs`,
  `by_hand_links_every_step_to_the_console_when_there_is_no_cloud_login`,
  `invitation_is_an_unchecked_web_step_when_made_for_a_developer`,
  `api_sends_nothing_when_the_host_is_foreign`,
  `revoke_is_exit_23_when_there_is_no_terminal_and_no_yes`,
  `status_shows_no_key_material_when_the_store_holds_a_key`. **Why:** golden rule 2, enforced by lanekeep
  (`_when_` required; `called`, `printed`, `built` banned as whole conditions). **Cost if wrong:** none.
- **F9. Ruling:** put the end-to-end test in `crates/droidless-cli/tests/cli.rs` as
  `#[cfg(feature = "test-endpoint")] mod api { … }`, as `mod session` is gated today. **Why:** `AGENTS.md`'s
  table; the gating works per module. **Cost if wrong:** none.
- **F10. Ruling:** T6 gets its closed port from the testkit (e.g. `LoopbackServer::start()` then drop it,
  keeping the endpoint, or a `closed_endpoint()` helper); T7's carve-outs stay as written. **Why:** keeps every
  socket of a test in the testkit, as the spec's testkit row says. **Cost if wrong:** a second carve-out
  for `**/*_test.rs`.
- **F11. Ruling:** T22 does not create `docs/acceptance-m2.md`; the owner's acceptance pull request creates it
  and links it from `docs/README.md`. **Why:** the spec: "the maintainer does by hand and records" it; an
  empty record would pass `just docs` while saying nothing. **Cost if wrong:** the owner writes one more file.
- **F12. Ruling:** item 7 records the `xss-lock` recipe as checked on a Linux desktop or VM, or as "not
  checked"; the Keychain half stays on the Mac. **Cost if wrong:** none.
- **F13. Ruling:** read the constraint as "ureq, rustls and TCP sockets appear only in `droidless-http` and,
  for the loopback server, `droidless-testkit`"; the agent's Unix sockets and pipes are out of scope.
  **Cost if wrong:** none.
- **F14 / D4 (first item). Ruling:** move `peer_pid` from `linux.rs` to `unix.rs`, call it in
  `PinnedPeer::terminal` before `getsid`, and keep the one existing test, now run on all Unix (PIDs 0 and −1
  refused, 42 accepted); add no second test. **Why:** a `PinnedPeer` with PID 0 cannot be built in a test;
  the check is what changes. **Cost if wrong:** none.
- **F15. Ruling:** a fix holds no ` — `: T10's 401 fix becomes
  `the credential was refused; check it with droidless auth status`, and the 403 fix
  `the account lacks a permission for this (<permission>); grant it in Play Console under Users and permissions`;
  T10's exact-text test and T14's "ends with" assertion follow. **Why:** golden rule 8 and the spec's
  `[stage] cause — fix`. **Cost if wrong:** wording only.
- **F16. Ruling:** move `Error::restaged` (and its test) from T14 to T12, and T12 restages every `Url::parse`
  failure of a federation file or GitHub variable from `Usage` to `Config`; T14 consumes it. **Why:** GC: a bad
  credential file is exit 10. **Cost if wrong:** one function moves two tasks earlier.
- **F17. Ruling:** `ScriptedTransport::{then, then_json, then_failure}` take `&self` (a `Mutex` inside), as
  `LoopbackServer::then` does. **Cost if wrong:** none.
- **F18. Ruling:** when the plan creates the project, `apply` takes the number from the finished create
  operation's `response.name` (else one `GET` of the project after it), before the pool, provider and grant;
  T16 adds a test with a new project and `--github`. **Why:** the spec's `cloud bootstrap` makes the project
  and the pool in one run. **Cost if wrong:** `--github` fails on a new project.
- **F19 / D3. Ruling:** keep them as coverage of review findings; the implementer reports each as "green on
  first run" with its reason. `list_is_a_usage_error_when_the_adapter_is_unknown` also asserts that the message
  names the adapter, which is red until `--store` exists. **Cost if wrong:** none.
- **D2. Ruling:** each negative-only test also asserts exit 0 (or the `Debug` output's `<redacted>`) and one
  positive line (`> POST https://oauth2.googleapis.com/token` in `messages` for T18). **Cost if wrong:** none.
- **D4 (rest). Ruling:** T11 owns one `oauth_refusal(&Response) -> String` that T12 and T13 call; T18 shares
  the store-from-a-file flow with `secrets::import` through a `pub(super)` helper in `commands/secrets.rs`,
  not only `delete_source`. The mirrored lanekeep lists stay. **Cost if wrong:** a little more code to review.
- **S1. Ruling:** read the numbers in the header as `exit_code()`; no change to the code. **Cost if wrong:** none.
- **Minor rows (T1 fixture wording, T7 `UdpSocket` carve-outs, T20 `Cargo.toml` in Files, T21 external-account
  `_FILE` and no-developer case, T19 `GET --dry-run`, T5 `Method::parse` case, T11 `Rng` fallibility, T18
  `VALUE_MAX`). Ruling:** the implementer settles each in its task from the rule stated nearest to it:
  `UdpSocket` takes the `TcpStream` carve-outs; T21 uses `ExternalAccount::parse` for an `external_account`
  file and the Resolver's own choice when no developer is set; `GET --dry-run` sends nothing and prints the
  same document; `Method::parse` ignores case; `Rng` follows what T0 S3 finds; `VALUE_MAX` stays (refresh
  note 12). **Cost if wrong:** a review comment in that task.
- **Rate limit (Decisions) vs spec crate table. Ruling:** keep the deferral; the roadmap's milestone 2
  interfaces list transport, fake, tracer, retry and paging only. **Cost if wrong:** a limiter added in
  milestone 3, as the plan says.
