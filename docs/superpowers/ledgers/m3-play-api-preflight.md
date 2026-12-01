# Pre-flight conflict scan: plan 3 (Play API client), tasks 0 to 22

Plan: `docs/superpowers/plans/2026-12-01-m3-play-api.md` (Task 0 parts 0.1–0.8, Tasks 1–22).
Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Branch `m3/play-api` at `9d92a75`, read
2026-12-01. Nothing in the plan or the code was changed.

Checked against the code: `crates/droidless-{core,http,google-auth,cloud,cli,testkit}` (every file:line,
function, signature, type and test name the plan says exists), `Cargo.toml`, `deny.toml`, `clippy.toml`,
`rustfmt.toml`, `rust-toolchain.toml`, `typos.toml`, `committed.toml`, `lefthook.yml`, `justfile`,
`lanekeep.json`, `lanekeep/rules/*.ts`, `lanekeep/selftest.sh`, `lanekeep/fixtures/lanekeep.json`,
`.github/workflows/{ci,pr-title}.yml`, `scripts/`, `docs/{security,credentials,cloud,architecture}.md`,
the roadmap's Milestone 3, `docs/superpowers/program.md`, `AGENTS.md` (on disk: 13 golden rules, so T22's
"golden rule 14" is right).

Checked mechanically over the plan text: every test name against lanekeep `test-naming` (shape, ≤ 90
characters, banned whole conditions; longest is 83); every quoted error for exactly one ` — ` and none in a
fix; every commit subject against `committed.toml` (`subject_length = 72`, enforced by the `commit-msg`
hook and `pr-title.yml`).

Checked on this machine and on GitHub (reads only): `just`, `lanekeep` 0.14.0, `cargo-nextest` 0.9.140
(has `--stress-count`), `cargo-deny`, `typos`, `cargo-machete`, `committed`, `jq`, `curl`, `gh`, `docker`
(colima up; `rust:1.100-slim` present) are installed; `rustfmt` comes with the pinned toolchain
(`components = ["rustfmt", "clippy"]`), so `just gen-api` and CI's `hygiene` job (`rustup toolchain
install`) have it. The repository's default workflow permission is `read`, `allowed_actions` is `all`,
issues are on, the default branch is `main`. `just docs` passes today.

**Not checked:** Google's discovery document was not fetched (the brief forbids network reads of Google
APIs), so the plan's claims about it (411 schemas, no `any`, no cycles, 11 secret-named properties, the
bundle upload limit `53687091200`, `Testers` without `emailLists`, `TrackConfig.formFactor` values) stand
unverified until Task 8 pins it (E1).

This file is not linked from `docs/README.md` or `program.md`; `just docs` fails once it is committed
unlinked. Link it from `program.md`'s pre-flight list, as M2a's and M2b's are.

Finding ids: F1–F22 conflicts, D1–D4 defects, S1–S6 spot-check mismatches, N1–N2 notes, E1–E7
environment. Each is ruled on under "Proposed rulings".

## 1. Pairs of tasks that share a file or an interface

| # | Tasks | Shared file or interface | Produced against consumed | Found |
|---|---|---|---|---|
| P1 | 0.1–0.2 | `crates/droidless-http/src/ureq_transport_test.rs` | 0.1 adds `transport_to`, changes `nothing_listens`; 0.2 adds `.timeout` to the proxy child | OK, one commit |
| P2 | 0.1–1 | `ureq_transport_test.rs` | T1 adds the two 308 tests after 0.1's helper | OK |
| P3 | 0.1–20 | testkit `lib.rs` exports | `ClosedPort` added; T20 uses `LoopbackServer` only | OK |
| P4 | 0.4/0.5–10 | `context_test.rs` `credential_is_no_api_credential_…` | 0.5 runs it (cause only, checked: `starts_with`); T10 moves it to `context/api_test.rs` | OK |
| P5 | 0.6–1 | `google.rs` `detail` → `hide_path_secrets` (`trace.rs`) | 0.6 wraps the result in `quoted`; T1 changes which occurrences `hide_path_secrets` replaces | OK, disjoint |
| P6 | 0.6–4, 0.6–10 | `api_error` | T4's non-2xx POST and T10's `call` use it with 0.6's one-line message | OK |
| P7 | 0.6–0.7 | `crates/droidless-cloud/src/apply_test.rs` | both append tests | OK |
| P8 | 0.8–10 | `commands/{cloud,auth}.rs` call `Context::{cloud_login, account_store, …}` | T10 moves the account half to `context/api.rs`, methods stay on `Context` | OK |
| P9 | 0.8–22 | `docs/{cloud,credentials}.md` | 0.8 adds `replaces` and the dry-run line; T22 does not touch them | OK |
| P10 | 1–2 | `crates/droidless-http/src/{hosts,lib}.rs` | T1 widens `api_url`'s bare targets; T2 exports `GITHUB_SUFFIX` | OK, disjoint |
| P11 | 1–4 | 308 passthrough, `upload_id` hidden, `Url::append_query` | T4 relies on all three | OK |
| P12 | 1–5 | `Paging`, `Url::append_query` | T5's `Call::{paged, query}` | OK |
| P13 | 1–6 | `droidless_http::is_secret_field` | T1: the tracer's word list without `value`/`privatekeydata` (ends-with on the name stripped of `_`/`-`); lanekeep `secret-fields` matches only after `^` or `_` on the snake name, so T1's set ⊇ lanekeep's: a generated field is never too lax | OK; see F21 for its type |
| P14 | 1–10, 1–19 | `pages_by(…, Paging)` | `Play::all`; reviews' `TokenPagination` sets `token` with `with_query` | OK |
| P15 | 1–20 | bare `/upload/androidpublisher/` targets; `upload_id` hidden under `--verbose` | e2e test asserts no `U1` on stderr; `location` is not in `SHOWN_HEADERS` (checked) | OK |
| P16 | 2–4–10–20 | `ApiClient::send(Request, …)` by value vs `upload(send: &mut dyn FnMut(&Request) …)` | T10's and T20's closure must clone every 8 MiB chunk to call `send` | **F1** |
| P17 | 2–10 | `ApiClient::stream` | `Play::download` inside `fs::write_atomic_with` | OK; a 401 or non-2xx writes nothing (`ScriptedTransport::stream` checked) |
| P18 | 3–4 | `fs::open`, `OpenFile::{len, read_at}` | `Media.file: &mut OpenFile` (`OpenFile: Debug`, needed by `Media`'s derive) | OK |
| P19 | 3–10, 3–20 | `fs::{open, write_atomic_with}` | `file_sha256`, `download`, `api --upload --dry-run` (`bytes`) | OK |
| P20 | 4–10 | `upload`, `Media`, `Protocol`, `CHUNK`, `SIMPLE_LIMIT` | `Play::upload`, `Edit::upload` (`Auto`) | OK apart from F1 |
| P21 | 4–20 | same | `api --upload --resumable`; e2e file 614 400 bytes is under `SIMPLE_LIMIT`, so `--resumable` is what makes it a session | OK |
| P22 | 5–6, 5–7 | emitted text: `crate::wire::{reveal, wire_enum!}`, `crate::call::{Call, segment, reserved, MediaSpec, Empty, Download, FieldShape}`, `Paging` | where generated code imports `Paging` from is unsaid | S6 |
| P23 | 5–8 | `lib.rs` `pub mod generated;` (T5: "only from Task 8") | T8 adds it under named lint allows | OK |
| P24 | 5–10 | `Call` fields, `Empty`, `Download`, `SCOPE` | OK; T5's manifest declares crates only T10 uses | **F14** |
| P25 | 5–21 | `FieldShape` in `call.rs` | `shapes.rs` (T6) and `shape.rs` (T21) | OK |
| P26 | 6–7 | `Document`, `snake`, `pascal`, `ident`; enum naming (property enums in `types.rs`, parameter enums in the resource module) | OK |
| P27 | 6–8 | `types_rs`, `shapes_rs` → `generated/{types,shapes}.rs`; `mod_rs` declares them | OK |
| P28 | 6–7 vs 8–11–12 | query parameter order: T6 "everything is emitted in sorted order", the pin is canonical (keys sorted) | T8, T11 (and T12's "the commit query") expect `changesNotSentForReview=…&changesInReviewBehavior=…` (not sorted) | **F2** |
| P29 | 7–8–11 | `resource_rs` per top-level resource, `generated::edits::tracks::create` | T7's test expects `pub mod edits { … pub mod tracks … }` inside `edits.rs` | **F3** |
| P30 | 6–8–9 | `crates/droidless-play-gen/src/main.rs` (T6 creates, T8 and T9 add subcommands) | T8's lanekeep carve-outs cover stdout/stderr, not `env::args` | **F4**; T6–T7 dead code **F15** |
| P31 | 8–9 | `api/androidpublisher-v3.json` canonical; `drift` compares parsed values minus `revision`/`etag` | OK |
| P32 | 8–22 | `just {pin-api, gen-api, gen-api-check}`, `generated-header` rule | `docs/generated-api.md`, `AGENTS.md` rule 14 | OK |
| P33 | 9 – `ci.yml` | `actions/checkout@3d3c42e5… # v7.0.1` | the SHA `ci.yml` uses (checked) | OK; exit-code handling **F20** |
| P34 | 10–11 | `Play::{call, upload}`, `PAGE_LIMIT` | `Edit::{call, upload}` | OK |
| P35 | 10–12…21 | `Context::{play, require_app}`, `Home::{with_play, edit, answer, empty, calls}` | `with_play` scripts one token; T21 needs a reporting token then a publisher token (`Cached` keys by scopes) | **F17** |
| P36 | 10–15 | `Play::sleeper()` | `builds wait` polls through it; `Home.sleeper` records | OK |
| P37 | 10–16 | `Play::download(call, out, random)` | `context.seams.random` (exists) | OK |
| P38 | 10–20 | `verify_upload(file, answer)` | `api --upload` when the answer has a string `sha256` | OK |
| P39 | 10–21 | `call_value`, `search_apps` | OK; `call.answer` read before `call_value` consumes the call |
| P40 | 11–12, 13, 14, 16, 21 | `Play::{read, change}`, `Change`, `Changed`, `CommitOptions`, `IfInReview` | OK; commit-fix match **F18** |
| P41 | 12–13, 14, 16 | `CommitArgs` (T12, `cli.rs`) | flattened into each committing command | OK |
| P42 | 12…21 | `cli.rs`, `registry.rs`, `commands/mod.rs` | each appends; `registry_test.rs` needs argument rows for T13–T21's commands | **F11** |
| P43 | 14–17 | the address rule ("one `@`, no whitespace, no `/`") | T14 writes it for groups; T17 writes `address()` again | **D4** |
| P44 | 15–16 | `builds.rs`, `BuildsCommand`, `BuildArgs.version_code: i32` | OK |
| P45 | 17–18 | `permissions`, `developer_id`, `address` (`pub(super)`, same file) | OK |
| P46 | 12–21 | `Play::search_apps` scope `…/auth/playdeveloperreporting` | `API_HOSTS` has that host and scope; `cloud bootstrap` enables `playdeveloperreporting.googleapis.com` (checked), so T12's 403 fix is right | OK |
| P47 | 1, 20, 22 | `docs/security.md` | T1 drops the "query when they refuse a URL" clause (line 247, checked); T22 adds the upload and `Secret` lines | OK; T1's Files omit it (minor) |
| P48 | 0–22 | `AGENTS.md` | only T22 | OK |

## 2. Each task against itself

| Task | Tests against code; files created against files touched | Found |
|---|---|---|
| 0.1 | Consistent: `LoopbackServer.address` is private but `loopback_test.rs` is its `#[path]` child; `--stress-count` exists in nextest 0.9.140. Lines: helper at 10–13, test at 151–175 (plan 9–12, 150–174) | S1 |
| 0.2 | Consistent: `Command::timeout` exists (`process.rs:130`), the timeout error is `[run] <program> did not finish within 60 s — check what <program> is waiting for` (checked). No red step, said so | OK |
| 0.3 | Consistent; lines 277–296, 122–126 and `ci.yml:60` match | OK |
| 0.4 | Consistent: `UserSource::token` 101–108, `from_file`'s arm 196–198, `bad_file` exists | OK |
| 0.5 | Consistent. The new `api_credential_names_no_developer_in_the_fix_when_none_is_given` is green today (that is today's text); Step 2 rightly expects only the changed test to fail | D3 (acknowledged) |
| 0.6 | Consistent; every expected string re-derived from the rule ("abc —def", 5 → "abc"); the Step 2 filter catches all four tests | OK |
| 0.7 | Consistent: `Step`'s six fields, `apply` skips only `action == "none"`, `Failed.done` | OK |
| 0.8 | `create_json_names_a_replaced_workload_identity_file` has no `_when_` and is missed by Step 2's `test(replaces)`; `create_json_replaces_is_null_…` passes today (a missing key indexes as `Null`); `Replaced.r#type: String` has no value for an entry with neither `keyId` nor `type`; the existing `create` tests live in `auth_test.rs` (harmless) | **F8**, **D3**; minor |
| 1 | Consistent. Files omit `docs/security.md`, which a rule edits. `send_is_refused_when_a_308_names_a_location` is green today (every 3xx is refused) | minor; **D3** |
| 2 | Consistent with the code (lines 12, 47, 18, 188, 245–246 checked). `send_adds_the_quota_header_once_…` is green today (each attempt adds the header to a fresh clone) | **D3** |
| 3 | Consistent; `read` follows symlinks (`sys::read`), so `open` doing so matches | OK |
| 4 | `upload_sends_the_file_in_chunks_when_it_is_over_the_limit` uses a 614 400-byte file, under `SIMPLE_LIMIT`, so the rules send one media request, not the asserted POST + 3 PUTs. The `&Request` closure | **F10**, **F1** |
| 5 | Name banned (`_when_built`). Manifest lists `sha2`, `droidless-google-auth` that only T10 uses. `Call::upload` gets a path with a leading slash, `ROOT` ends in one | **F8**, **F14**, S5 |
| 6 | Creates `main.rs` whose modules nothing calls until T8 (bin target: `dead_code` under `-D warnings`). "Today: 11 properties" names 8. A secret-named non-string or array property is unspecified | **F15**, S3, **F21** |
| 7 | The nesting test contradicts the interface and the Decisions; `write`'s test needs `tempfile` (not in T6's manifest) | **F3**, **F14** |
| 8 | Three banned names (`_when_called`). The lanekeep carve-out list misses `env::args`. "through `render_json`" vs "the sort is explicit". Clippy (not only rustdoc) lints may fire on generated code. The expected commit query order | **F8**, **F4**, **F16**, **F22**, **F2** |
| 9 | Consistent; `drift` exit 1 fails a plain `run:` step | **F20** |
| 10 | Files omit `crates/droidless-play/src/lib.rs` (`mod client; mod reporting;`) and the crate's dev-dependencies (`droidless-testkit`, `droidless-http` with `testing`) its tests need | **F14** |
| 11 | Files omit `lib.rs` (`mod edit;`). Commit-fix match on the whole cause. Query order of the holding-review test | **F14**, **F18**, **F2** |
| 12 | Consistent; error without a fix | **F13** |
| 13 | Spec lists `tv:` and `android_xr:` tracks; the plan refuses creating them. Error without a fix. `registry_test.rs` rows | **F5**, **F13**, **F11** |
| 14 | Spec says email lists and Groups; the plan does Groups only. Address rule duplicated by T17. Error without a fix and quoting the group. `registry_test.rs` rows | **F6**, **D4**, **F12**, **F13**, **F11** |
| 15 | Consistent (`--timeout 1m --every 30s` → three polls, two sleeps; `parse_duration` exists). `registry_test.rs` rows | **F11** |
| 16 | Consistent (`…/generatedApks/12/downloads/u1:download?alt=media`, `…/deobfuscationFiles/proguard?uploadType=media`). `registry_test.rs` rows. `builds_download_sends_nothing_when_the_out_file_exists` is negative-only | **F11**, **D2** |
| 17 | Errors quote the email and the permission. `registry_test.rs` rows. Negative-only `…_sends_nothing_…` | **F12**, **F11**, **D2** |
| 18 | Consistent (`grants` is a top-level resource; `GrantAppLevelPermissions` follows the naming rule). `registry_test.rs` rows | **F11**, **D2** |
| 19 | Consistent; `reviews.list`'s `token` parameter becomes `Option<Secret>` in `ListParams` (secret-named) while `pages_by` sets it itself: harmless. `registry_test.rs` rows | **F11**, **D2** |
| 20 | Consistent (e2e: one 614 400-byte chunk, 308 at 299 999, second PUT `bytes 300000-614399/614400`; `mod api` gated on `test-endpoint` exists in `tests/cli.rs`). The `&Request` closure | **F1**, **D2** |
| 21 | Needs a second scripted token. `registry_test.rs`: `live-check` takes no required argument, so no row | **F17** |
| 22 | Consistent: does not create `docs/acceptance-m3.md` (M2b F11's ruling); rule 14 is next; A1's `workflow_dispatch` works only once `api-drift.yml` is on `main` | E5 |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

| Id | Where | Conflict |
|---|---|---|
| F1 | T4 `upload(send: &mut dyn FnMut(&Request) -> Result<Response>, …)` vs T2 `ApiClient::send(request: Request, …)` | `Play::upload` (T10) and `api --upload` (T20) send through `ApiClient`, which takes the request by value, so their closure must `clone()` each request, an 8 MiB `Body::Bytes` per chunk: exactly the copy T2 and the M2b carry-over remove. |
| F2 | T6 ("Everything is emitted in sorted order"; the pin's keys are sorted) vs T8 `edits_commit_puts_its_parameters_in_the_query_when_given_them`, T11 `change_sends_changes_not_sent_for_review_when_holding_review`, T12 `apps_update_holds_review_and_cancels_when_both_options_are_given` | Sorted emission gives `changesInReviewBehavior=…&changesNotSentForReview=true` (`I` < `N`); the three tests expect the reverse. |
| F3 | T7 test `methods_nests_sub_resources_as_modules_when_generated` (`pub mod edits { … pub mod tracks { … } }`) vs Decisions (`generated::edits::tracks::create`), T7's `resource_rs` and `mod_rs` (`pub mod <resource>;`), T11 (`edits::{insert, …}`) | Wrapping the file's content in `pub mod edits` makes `generated::edits::edits::…` and trips `clippy::module_inception` (`clippy::all` is deny). |
| F4 | T8 Rules (carve-outs for `io::stderr`, `io::stdout`) vs `lanekeep.json` | `*env::args*` (both call lists) and `std::env::args*` (imports) allow only `crates/droidless-cli/src/main.rs`; `droidless_core::Env` has no argument reader (checked). `droidless-play-gen generate <document> <out-dir>` cannot read its arguments without a third carve-out. |
| F5 | T13 / Decisions (`tv:`, `android_xr:` refused) vs spec Commands table | Spec: "`tracks list \| show \| create` — Including form-factor tracks (`wear:`, `tv:`, `automotive:`, `android_xr:`)". |
| F6 | T14 / Decisions (Google Groups only; `notChecked: ["emailLists"]`) vs spec Commands table | Spec: "`testers list \| add \| remove --track <t>` — Email lists and Google Groups". |
| F7 | T8 (`droidless-play-gen`'s `main.rs` opens stdout/stderr and returns an `ExitCode`) vs spec Repository | Spec: "`droidless-cli` alone may print and exit, through one output module." |
| F8 | Golden rule 2 / lanekeep `test-naming` vs five mandated names | `call_new_puts_the_path_on_the_publisher_host_when_built` (T5), `edits_get_builds_the_edit_url_when_called`, `users_patch_encodes_the_address_inside_the_name_when_called`, `bundles_upload_targets_the_upload_path_when_called` (T8): banned whole conditions; `create_json_names_a_replaced_workload_identity_file` (0.8): no `_when_`. |
| F9 | `committed.toml` `subject_length = 72` (commit-msg hook, `pr-title.yml`) vs seven subjects | 0.4 (90), 0.5 (80), T1 first (73), T1 second (74), T8 (83), T10 (78), T17 (76). |
| F10 | T4 test table vs T4 rules | See row 4 of section 2. |
| F11 | `registry_test.rs` `path_of_names_the_registered_path_when_given_each_parsed_command` (`try_parse_from(..).unwrap()`) vs T13–T20 Files | Commands with required arguments (`tracks show/create`, `testers *`, `builds show/wait/download/symbols upload`, `users show/invite/update/remove`, `users grants set/remove`, `reviews show/reply`) panic without a row; no task lists the file (M2b F3 again). |
| F12 | GC "a path value or a body value is never quoted in an error" vs T10 (`<value> is not a package name`), T14 (`<group> is not …`), T17 (`<p> is not a permission …`, `<email> has no access to developer <id>`) | The mandated texts quote values that become path segments. |
| F13 | Golden rule 8 / spec "Every error is `[stage] cause — fix`" vs fixless mandated errors | T3 `[config] <path> is not a file`; T4 `<file> is <n> bytes; Google takes at most <max> for this upload`; T12 `[usage] give at least one of …`; T13 `[usage] the API creates closed tracks only …`; T14 `[usage] <group> is not a Google Group's address`; T10's package-name fix is `…`. (The code has fixless errors and `display_has_no_dash_when_no_fix_is_given` allows them; the spec still binds.) |
| F14 | T5, T6, T10, T11 Files and manifests vs `cargo machete` (in `just check` and CI `hygiene`) and the tests | T5 declares `sha2` and `droidless-google-auth`, first used in T10: machete is red from T5 to T9. T10 and T11 create modules without `lib.rs` in Files; T10's tests need `droidless-testkit` and `droidless-http` (`testing`) as dev-dependencies; T7's `write` test needs `tempfile`. |
| F15 | T6–T7 vs clippy `-D warnings --all-targets` | `droidless-play-gen` is a binary; its `pub(crate)` functions are called only from tests until T8 wires `main`, so the non-test target warns `dead_code`. |
| F16 | Decisions ("the sort is explicit") vs T8 (`canonical` is "`render_json` of the parsed document") | `render_json` sorts only because `serde_json`'s `preserve_order` is off (its own doc comment says so); nothing explicit. |
| F17 | GC ("the first request of every command test is the token request; `calls()` starts after it") vs T21 | `live-check` asks a reporting-scope token for `apps.search`, then a publisher-scope token (`Cached` keys by scopes): two token requests, one scripted by `with_play`. |
| F18 | T11 commit-fix rule ("its cause contains `review`") vs `api_error`'s cause | The cause starts with the request path, which holds the package: `com.example.reviews` makes every 400/409 commit refusal read "changes are in review". |
| F19 | Decisions ("A rate limiter: None") vs spec crate table (`droidless-http`: "retry and rate limit") | M2b deferred it to M3 "if uploads or paging need one"; M3 says neither does. |
| F20 | T9 workflow vs `drift`'s exit codes | A `run:` step exits on status 1, so every drift turns the nightly red and skips the issue step unless the status is captured. |
| F21 | Decisions ("A property or parameter whose name the vocabulary matches is `Secret`") vs lanekeep and `Secret` | The rule ignores the JSON type: a secret-named boolean or number would become `Option<Secret>`, which deserialises only from strings (lanekeep exempts plain types), and an array would be `Option<Vec<Secret>>`, which `reveal(&Option<Secret>, …)` cannot serialise. |
| F22 | T8 ("rustdoc lints allowed by name … no `clippy::all`") vs workspace `clippy::all = deny` on generated code | Clippy lints may fire too: `enum_variant_names` (a parameter enum named after its parameter, such as `DeobfuscationFileType`, whose `…Unspecified` value starts with that name), `upper_case_acronyms`, `empty_docs` (an empty description). The plan names no clippy allows. |

## 4. What a reviewer would treat as a defect

| Id | Defect | Where |
|---|---|---|
| D1 | Test names | F8 (5 names) |
| D2 | Negative-only tests: they pass if the command fails before doing anything (no `--app`, a parse error) | `builds_download_sends_nothing_when_the_out_file_exists` (T16), `tracks_create_sends_no_create_when_dry_run` (T13), `testers_remove_sends_no_patch_when_dry_run` (T14), `users_remove_sends_nothing_when_dry_run` (T17), `grants_remove_sends_nothing_when_dry_run` (T18), `reviews_reply_sends_nothing_when_dry_run` (T19), `api_upload_sends_nothing_when_dry_run`, `api_sends_nothing_when_the_upload_target_is_not_an_upload_path` (T20), `builds_symbols_upload_opens_no_edit_when_dry_run` (T16) |
| D3 | Tests green before the change (golden rule 1) | `send_is_refused_when_a_308_names_a_location` (T1), `send_adds_the_quota_header_once_when_the_token_is_refused_and_retried` (T2), `create_json_replaces_is_null_when_the_store_holds_no_entry` (0.8), `api_credential_names_no_developer_in_the_fix_when_none_is_given` (0.5, acknowledged), 0.2 (acknowledged) |
| D4 | Duplication the plan invites | T14's group-address check and T17's `address()` are one rule written twice |

No test that asserts nothing is mandated: the blank "Assert" cells (T4 `upload_gives_up_…`; five in T6;
three in T7; T8 `canonical_…`; T10 `call_returns_…`, `all_follows_…`, `verify_upload_…`; T11's two commit
tests) are gaps in the table, and `lanekeep/no-assertionless-test` is on.

## 5. Spot-check of what the plan consumes from the code

Every name in "What M1 and M2 give this plan" was found with the stated signature: `Error::{new, with_fix,
restaged, stage, cause, fix, exit_code}`, `Stage` exit codes (2, 10, 20, 22, 23, 64; `InReview` labels as
`release`), `Secret::{new, from(String), expose}` (`Clone`, `Deserialize`, no `Serialize`, no `PartialEq`,
no `Default`), `Env::get`, `Clock`, `Sleeper`, `Random`, `OsRandom`, `render_json`, `rfc3339`,
`parse_date`, `parse_duration`, `Ui::{result, text, bytes, message, mode}`, `OutputMode`, `fs::{read,
read_optional, exists, list, write_atomic, write_new_private, remove}`, `Method::{as_str, parse (any case),
changes}`, `Url::{parse, host, path, query, as_str, with_query}`, `Body` (four variants), `Request` builders,
`Response::{header, json, ok}`, `Failure`, `Transport::{send, stream}`, `Hosts`, `API_HOSTS`, `api_url`,
`api_error`, `pages`, `shown_path`, `shown_url`, `Retrying::new`, `Traced::new(inner, sink, clock)`,
`UreqTransport::new(hosts, ua)`, `ScriptedTransport::{new, then(Response), then_json, then_failure, sent}`
(`&self`), `ApiClient::{new, send}`, testkit `LoopbackServer::{start, endpoint, then, received}`,
`Received`, `RecordingSleeper`, `FakeClock`, `service_account_json(email)`, `SequenceRandom`, `Context::{api,
transport, developer, require_developer, confirm, read_input}` and fields `ui`, `seams`, `env`, `global.app`,
`Home::{new, with_env, file, config, run}`, `Home.{transport, sleeper}`, `Ran::json`, `cli::DryRun`.
`context.rs` is 754 lines. Every Task 0–2 line reference was found at or within one line of its number.

| Id | Mismatch |
|---|---|
| S1 | Off by one: `ureq_transport_test.rs` helper 10–13 and `nothing_listens` 151–175; `message.rs` `without_userinfo` 125–135. The plan says to find each by name. |
| S2 | "Tasks 0–9 do not touch `droidless-cli`" (Carried table): 0.8 edits `commands/{cloud,auth}.rs` and their tests, 0.5 runs a `droidless-cli` test. `Context` itself is untouched before T10, so the split's timing holds. |
| S3 | "Today: 11 properties" names eight. |
| S4 | `wire_enum!` must also derive `Debug`, `Clone`, `PartialEq`, `Eq`: the structs derive `Debug, Clone`, `Params` derive `Debug, Clone`, and T8 compares `Unlisted("paused")`. The Decisions list omits them. |
| S5 | `Call::new` takes a path without a leading slash, `Call::upload` one with it, and `ROOT` ends in `/`: the join must not double the slash. |
| S6 | Generated code emits `Paging::…`; T5 does not say `call.rs` re-exports `droidless_http::Paging` or that generated files import it from `droidless_http`. |

| Id | Note |
|---|---|
| N1 | `reveal` makes a generated type's `Serialize` print its secrets; `--json` of such a type would print a purchase token. No M3 command prints one (`live-check` prints only field paths); the milestone that adds purchases must print a redacted form. |
| N2 | `Play::change` reads the edit back after any failure, also a usage error or a refused question (exit 23), costing one `edits.get`; the tests' "last call `DELETE`" still holds. |

## 6. Steps this environment cannot supply

| Id | Task, step | Needs | Proposal |
|---|---|---|---|
| E1 | T8 pin (`just pin-api`), and every claim about the document (S3, F5, F6, F21, F22) | a fetch of Google's public discovery document | The implementer fetches it (public, no credential); the controller checks the claims against the pin before T8's commit. |
| E2 | T5–T22: `droidless-play` and `droidless-play-gen` depend on `droidless-http` (ring) | Windows build | As `program.md` says: GitHub's Windows runner at the first push; recorded as not checked until then. |
| E3 | Linux checks in Docker (`rust:1.100-slim`) | `rustfmt` 1.100.1 in the container for `just gen-api-check` | Check once (`rustup component list --installed` in the container) before relying on it; CI `hygiene` has it. |
| E4 | 0.3 Step 1: the LEAK reproduction under load | a second concurrent `cargo nextest` | Local, in the background; no owner input. |
| E5 | A1: `api-drift.yml` run by hand; the nightly | the workflow on `main` (schedule and `workflow_dispatch` run only from the default branch) | After the merge. Permissions are fine: default `read`, the job's `issues: write` elevates it, issues are on. |
| E6 | A2–A11 | the owner's account, test app, a scratch Google Group and address | Owner, recorded in `docs/acceptance-m3.md`. |
| E7 | The pull request, four green legs | GitHub remote | Controller pushes, per `program.md`. |

Not an issue: `diff -r` runs only in `scripts/gen-api-check.sh`, which only `just check` (Mac, Linux) and
CI's `hygiene` (ubuntu-24.04) run, never a Windows leg. `hygiene` will now build `droidless-play-gen`
(with ureq and ring) without a cache: minutes, inside its 15-minute timeout. `actions/checkout` in
`api-drift.yml` takes `ci.yml`'s pinned SHA, which `actions-pinned` accepts.

## Proposed rulings

The spec binds; the plan argues from it; where the code and the plan disagree on a name, the code wins unless
the plan says it changes it.

- **F1. Ruling:** T4's `upload` takes `send: &mut dyn FnMut(Request) -> Result<Response>` and builds each
  request (the POST, every chunk, every status query) fresh, moving it into `send`; T10 passes
  `|request| client.send(request, &[SCOPE])`, T20 the same with its scope; T4's tests use
  `|request| transport.send(&request)`. `pages_by` keeps `&Request` (small bodies). **Why:** T2's purpose and
  the M2b carry-over ("an 8 MiB chunk must not be copied per call"). **Cost if wrong:** one signature in T4.
- **F2. Ruling:** generated code appends optional query parameters in sorted wire-name order, as T6 says; the
  T8, T11 and T12 expectations become `changesInReviewBehavior=…&changesNotSentForReview=true`. **Why:** one
  deterministic rule beats a hand-chosen order. **Cost if wrong:** test strings only.
- **F3. Ruling:** `resource_rs(doc, "edits")` emits `edits`' functions at the file's top level and
  `pub mod tracks { … }` nested; the test asserts `pub mod tracks {` and the absence of `pub mod edits {`.
  **Why:** the Decisions table and T11's names; `module_inception` is denied. **Cost if wrong:** none.
- **F4. Ruling:** T8 also adds `!crates/droidless-play-gen/src/main.rs` to the `*env::args*` entries of both
  call lists and to the `std::env::args*` import entry. **Why:** the generator has command-line arguments and
  no seam reads them. **Cost if wrong:** none.
- **F5. Ruling:** keep the plan: `tracks list | show` show every form factor; `tracks create` refuses `tv:` and
  `android_xr:` with a fix that names Play Console, *if* the pinned `TrackConfig.formFactor` lists no such
  value (E1); if it does, map them as for `wear:`. T22's `docs/tracks.md` says what the API creates, and the
  ledger records the spec's line as narrowed by Google. **Why:** the spec's row is about the commands' reach;
  the API decides what can be made. **Cost if wrong:** a refusal becomes a mapping.
- **F6. Ruling:** keep Groups only, verified against the pin (E1); email lists are reported as not checked
  with the Console link, routed to M6 (`[web]`), and A7 records Google's answer. The ledger records the spec
  line as narrowed. **Why:** the API resource does not take them; the spec's anti-goals forbid guessing.
  **Cost if wrong:** M6 adds the email-list half.
- **F7. Ruling:** allowed: `droidless-play-gen` is a developer tool (`publish = false`), never in the
  shipped binary; its carve-outs name its `main.rs` only, and T22's architecture row says so. **Why:** the
  spec's sentence is about what ships. **Cost if wrong:** none.
- **F8 / D1. Ruling:** rename, keeping each assertion: `call_new_puts_the_path_on_the_publisher_host_when_given_a_relative_path`,
  `edits_get_builds_the_edit_url_when_given_a_package_and_an_edit`,
  `users_patch_encodes_the_address_inside_the_name_when_it_holds_an_at_sign`,
  `bundles_upload_targets_the_upload_path_when_given_a_package_and_an_edit`,
  `create_json_replaces_a_workload_identity_file_when_the_store_holds_one` (now caught by `test(replaces)`).
  **Cost if wrong:** none.
- **F9. Ruling:** 0.4 `fix(google-auth): say when google fails a refresh; refuse empty fields`; 0.5
  `fix(google-auth): name the developer in the missing credential's fix`; T1
  `feat(http): pass google's resume-incomplete answer, page nested tokens` and
  `fix(http): hide a refused url's query and only whole path tokens`; T8
  `feat(play): generate the androidpublisher v3 surface from the pin`; T10
  `feat(play): send generated calls, pages, uploads and downloads`; T17
  `feat(cli): list, invite, update and remove developer account users`. **Cost if wrong:** none.
- **F10. Ruling:** rename the test `upload_sends_the_file_in_chunks_when_resumable_is_asked` with
  `Protocol::Resumable` and its asserted ranges; add `upload_opens_a_session_when_the_file_is_over_the_simple_limit`
  (a `SIMPLE_LIMIT + 1`-byte temporary file, `Auto`, `chunk = CHUNK`: the first request is
  `uploadType=resumable`, one PUT). **Cost if wrong:** one 5 MiB temporary file in a test.
- **F11. Ruling:** each of T13–T20 adds `crates/droidless-cli/src/registry_test.rs` to its Files with rows:
  `tracks show` `["internal"]`, `tracks create` `["beta"]`, `testers list` `["--track", "t"]`,
  `testers add|remove` `["--track", "t", "g@x.example"]`, `builds show|wait` `["1"]`, `builds download`
  `["1", "--out", "f"]`, `builds symbols upload` `["1", "--file", "f"]`, `users show|invite|update|remove`
  `["a@x.example"]`, `users grants set` `["a@x.example", "--permission", "p"]`, `users grants remove`
  `["a@x.example"]`, `reviews show|reply` `["r1"]`. **Cost if wrong:** none.
- **F12. Ruling:** the Global Constraint covers values that may be secret: Google's answers, request bodies,
  and secret-named path segments (purchase tokens); a package, group, address, permission or developer ID the
  user typed may be echoed. `segment`'s refusal still quotes nothing. **Why:** the rule exists for tokens; an
  error that hides the user's own typo helps no one. **Cost if wrong:** wording.
- **F13. Ruling:** every mandated error gets a fix: T3 `name a file, not a directory`; T4 `upload a smaller
  file`, and the other T4 usage refusals name theirs; T10 `pass the package name, such as com.example.app`;
  T12 `name the detail to change`; T13 `create tv and android_xr tracks in Play Console`; T14 `pass the
  group's email address, such as testers@example.com`. **Why:** spec and golden rule 8. **Cost if wrong:**
  wording.
- **F14. Ruling:** a dependency lands with its first use: T5 declares `droidless-core`, `droidless-http`,
  `serde`, `serde_json`; T10 adds `droidless-google-auth`, `sha2` and the dev-dependencies `droidless-testkit`
  and `droidless-http` (`testing`); T6 gives `droidless-play-gen` the dev-dependency `tempfile`; T10 and T11
  add `crates/droidless-play/src/lib.rs` (and T10 `Cargo.toml`) to their Files. **Why:** `just check` runs
  machete. **Cost if wrong:** none.
- **F15. Ruling:** T6 and T7 put `#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]`
  on the modules `main` does not call yet; T8 removes it. **Why:** M2b's precedent (`expect(dead_code)`).
  **Cost if wrong:** none.
- **F16. Ruling:** keep `render_json` (one rule for every JSON droidless writes) and strike "the sort is
  explicit"; `canonical_sorts_keys_and_ends_with_a_newline_when_written` (with an unsorted fixture) is the
  guard against `preserve_order` being switched on. **Cost if wrong:** the test goes red the day it happens.
- **F17. Ruling:** `Home::calls()` skips every token request (`POST https://oauth2.googleapis.com/token`), not
  only the first; T21's tests script a second token before the edit's answers; the Global Constraint is read
  that way. **Cost if wrong:** none.
- **F18. Ruling:** the commit fixes match Google's own text (the `Detail` message and reason that `api_error`
  appends after the status), not the cause's path: in-review when it holds `in review` or
  `changesInReviewBehavior`, hold-review when it holds `changesNotSentForReview`. **Cost if wrong:** a fix
  missing on a reworded refusal; A9 records Google's text.
- **F19. Ruling:** keep the deferral; route the limiter to M4, whose media uploads run four at a time (spec).
  **Cost if wrong:** a limiter in M4, as M2b's ruling already allowed.
- **F20. Ruling:** the workflow step runs `status=0; … drift … || status=$?`, exits on 2, and gates the issue
  step on 1; the job is green on "differs". **Cost if wrong:** a red nightly per drift.
- **F21. Ruling:** `Secret` only for a string-typed property or parameter whose name matches; a secret-named
  array of strings is `Option<Vec<Secret>>` with a `reveal_all` beside `reveal`; a secret-named non-string is
  its plain type (lanekeep exempts it); anything else is a generator error naming the schema and property.
  **Cost if wrong:** one more helper in `wire.rs`.
- **F22. Ruling:** the generator writes no empty doc line; any clippy lint the generated code trips is allowed
  by name on `pub mod generated;`, one line each, as the rustdoc lints are (never `clippy::all`). **Cost if
  wrong:** none.
- **D2. Ruling:** each listed test also asserts the exit code and one positive output: the dry-run document
  (`dryRun: true` and its fields), or for a refusal the usage message. **Cost if wrong:** none.
- **D3. Ruling:** keep them as guards of the new code path; the implementer reports each as "green on first
  run" with its reason. `create_json_replaces_is_null_…` asserts the key is present
  (`as_object().unwrap().contains_key("replaces")`), which is red today. **Cost if wrong:** none.
- **D4. Ruling:** T14 writes `pub(super) fn address(text: &str) -> Result<&str>` in
  `crates/droidless-cli/src/commands/mod.rs` with the wording of its caller passed in; T17 reuses it
  (its interface's `address` is that function). **Cost if wrong:** none.
- **S1–S6, N1–N2, minor rows (T1 Files and `docs/security.md`; 0.8 `Replaced.type` and test location).
  Ruling:** the implementer settles each in its task from the rule nearest to it: find lines by name;
  `wire_enum!` derives `Debug, Clone, PartialEq, Eq`; `Call::upload` joins without a double slash; `call.rs`
  re-exports `Paging` and generated code imports it from `crate::call`; `Replaced.r#type` is
  `Option<String>` (`null` when the entry records none) and 0.8's tests may sit in `cloud_test.rs` beside
  `document`; T1's Files gain `docs/security.md`. **Cost if wrong:** a review comment in that task.
