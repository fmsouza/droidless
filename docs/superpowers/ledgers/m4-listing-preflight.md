# Pre-flight conflict scan: plan 4 (Listing as files), tasks 0 to 16

Plan: `docs/superpowers/plans/2026-12-01-m4-listing.md` (Task 0 parts 0.1–0.5, Tasks 1–16, Decisions
D1–D29). Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`. Branch `m4/listing` at `54e16c9`,
read 2026-12-01. Nothing in the plan or the code was changed.

Checked against the code: `crates/droidless-{core,http,google-auth,cloud,play,play-gen,cli,testkit}` (every
file:line, function, signature, type and test name the plan says exists, and every name in "What M1–M3
give every task"), the generated surface under `crates/droidless-play/src/generated/` (`edits::{details,
listings, images}`, `ImageType` and its `VALUES`, `UploadParams`, `applications::data_safety`, the seven
types and their `unknown_fields`), the pin `api/androidpublisher-v3.json` (one data-safety method, `POST`;
`images.upload` `maxSize` `15728640`, `accept` `image/*`; `ImageType`'s nine values; `Image.{sha256, url}`,
`url` described as "a preview"; `AppDetails` and `Listing` fields), `Cargo.toml`, `Cargo.lock`, `deny.toml`,
`committed.toml`, `typos.toml`, `rustfmt.toml`, `clippy.toml`, `.config/nextest.toml`, `lanekeep.json`,
`lanekeep/rules/{test-naming,approved-dependencies,secret-fields,http-confined}.rule.ts`, the `justfile`,
`.github/workflows/{ci,api-drift}.yml`, `crates/droidless-play-gen/src/drift.rs`, the roadmap's Milestone
4, `docs/superpowers/program.md`, `AGENTS.md`.

Checked mechanically over the plan text: every test name (158) against lanekeep `test-naming` (shape, at
most 90 characters, banned whole conditions; longest 89, one banned); every quoted error for exactly one
` — ` (all 23 full errors have one); every commit subject (21) against `committed.toml` (one over 72);
`serde-saphyr` 2.2.0's `serialize` feature in the local registry (it exists; it adds `base64`, `zmij`,
`nohash-hasher`, `num-traits`); every new exit code and stage against the spec's table and `error.rs`.

Checked on this machine (reads only): `committed` 1.1.12 run on every planned subject with the repository's
config (all pass, the 77-character one included: this `committed` refuses from 78 characters, not 73, so the
hook would not catch F13); `committed --dump-config` shows `subject_length = 72`.

**Not checked:** Google's help pages behind D5 and D8 (text limits, image rules) and the behaviour of
`*.googleusercontent.com` behind D4 (`=s0`, re-encoding, format, redirects) were not fetched; they stand
unverified until the acceptance run (B2, B4–B6). No advisory database was read for the one new transitive
crate (S11).

This file is not linked from `docs/README.md` or `program.md`; `just docs` fails once it is committed
unlinked. Link it from `program.md`'s pre-flight list, as M2a's, M2b's and M3's are.

Finding ids: F1–F24 conflicts, D1–D5 defects, S1–S12 spot-check mismatches, N1–N5 notes, E1–E6
environment. Each is ruled on under "Proposed rulings".

## 1. Pairs of tasks that share a file or an interface

| # | Tasks | Shared file or interface | Produced against consumed | Found |
|---|---|---|---|---|
| P1 | 0.1–12…15 | `output.rs` `without_controls` | 0.1 adds bidi and direction marks; the GC relies on it for every diff, finding and message | OK; JSON mode is untouched (N3) |
| P2 | 0.3–0.4 | `commands/users.rs`, `users_test.rs` | `update`'s `set_expiry` (line 303) and `remove` (line 390), separate commits | OK; 0.4's test list is short (F24) |
| P3 | 0.4–16 | `docs/users.md` | 0.4 adds the line; T16 "if 0.4 left it short" | OK |
| P4 | 0.2 – `drift.rs` | the drift summary | 0.2 compares whole summaries; the summary holds `- Live revision:`, which changes on every publication (`drift.rs:2`, `:56`) | **F1** |
| P5 | 1–4 | `fs::walk` and its symlink error | `load` refuses symlinks through it | OK |
| P6 | 1–11 | `fs::{create_dirs, create_file, rename, remove_tree, walk}` | `swap_in`, `leftovers`, the partial tree | OK; leftovers **F20**, files only S7 |
| P7 | 1–5, 7, 12, 13, 15 | `Stage::Listing` (20, `listing`) | validate's error; D22's prune refusal; `data-safety pull --from`'s CSV refusal | OK; N2 |
| P8 | 1–15 | `fs::create_dirs` | `play/` made when absent | OK |
| P9 | 2–4, 5 | testkit `png`, `jpeg`, `sha256_hex` | `image_info` reads IHDR / SOF only, so zero CRCs are fine | OK |
| P10 | 2–7, 9, 11 | testkit `api_client` | `fixture_test.rs`'s `play_over` | **F5** |
| P11 | 2–9 | `Play: Sync` | `each_group` shares `&Edit` across workers | OK; already `Sync` (S1, D3) |
| P12 | 2–10, 11 | `image_address`, `fetch_image`, `MAX_IMAGE` | `Target`'s download address; pull's fetch | OK apart from **F4** |
| P13 | 2 – `hosts.rs`, `ApiClient` | `Hosts::check` accepts `*.googleusercontent.com` for every request | `ApiClient::exchange` refuses only GitHub hosts before it mints a token | **D5** |
| P14 | 2 – live-check | `edits.listings.list`, `edits.images.list` after `edits.details.get` | the existing live-check tests rescript the two answers; the fallback id list grows | OK; wording S8 |
| P15 | 3–4 | `AppFile`, `load_app`, `Part` | `PlayDir.app`, `owner` | OK |
| P16 | 3–5 | `ProjectFile`, `Parts` | `validate(dir, project, parts)` | OK |
| P17 | 3–7, 10 | `Parts::web`, `WebPart::console` | `NotChecked` for push and pull | OK |
| P18 | 3–10 | `AppFile::to_yaml` (`serialize` feature, T3) | D14's rewrite of `app.yml` | OK |
| P19 | 3–5–12 | the two files' package rule | T5 finding `play/app.yml is for <a> but droidless.yml is for <b>`; T12 `[config] droidless.yml is for <a> but play/app.yml is for <b> — …` | **D4** |
| P20 | 3–12…15 | `Parts::only(&[String])` | `PartsArg.only: Vec<String>` | OK |
| P21 | 4–5 | `PlayDir`, `TextFile`, `ImageFile`, `Unread`, `DataSafetyFile` | validate | OK |
| P22 | 4–6 | `ImageKind`, `ImageFile` | `Step::ReplaceImages` | OK |
| P23 | 4–7, 8 | `normalise`, `TextField`, `MediaLock::play_hash`, the data-safety lock | text and media plans | OK |
| P24 | 4–9 | `MediaLock::{insert, retain, render, is_empty}`, `render_data_safety_lock`, `ImageFormat::content_type` | push's locks and uploads | OK; mode S4 |
| P25 | 4–10, 11 | `owner`, `image_name`, `text_file_bytes`, `image_info` | the pull plan and the written tree | OK; names S9 |
| P26 | 5–12, 13 | `validate`, `errors`, `Finding` | `store validate`, push's pre-check | OK |
| P27 | 5–15 | "the CSV checks of Task 5 on its bytes" | T5 offers `validate(&PlayDir, …)` and `csv_rows`, nothing over bytes not yet in `play/` | **F8** |
| P28 | 6–7, 8 | `StorePlan`, `StoreChange`, `Step`, `RemoteOnly`, `NotChecked` | built by `plan` | OK; dead code until T9 **F11** |
| P29 | 6–13 | `render`, `RenderOptions` | push's diff, dry-run result | OK; T6's own test **F2** |
| P30 | 6–10 | `Action`, `NotChecked` | `PullItem`, `PullPlan` | OK |
| P31 | 7–8 | `plan`, `Remote` | media and data safety in the same function | OK |
| P32 | 7–9 | `read_remote(edit, parts, Some(both sides' locales))` | push reads images only where both sides have the locale; a local-only locale's group is a Create | OK |
| P33 | 7–10, 11 | `Remote`, `read_remote(…, None)` | pull; an image without `sha256` | **F9** |
| P34 | 7 (D22) – D20 | the default-language guard | checked against Play's current default; details are patched before deletions in the same edit | **F7** |
| P35 | 8–9 | `Step::ReplaceImages { files, clear }`, `deletions()` | a shorter local group deletes Play's extra images without a question | **F6** |
| P36 | 9–13 | `push`, `PushOptions`, `Pushed`, `MEDIA_WORKERS` | `store push` | OK |
| P37 | 9–15 | `send_data_safety` | `store data-safety push` | OK |
| P38 | 10–11 | `pull_plan`, `Target` | `pull` writes it | OK; dead code until T11 **F11** |
| P39 | 10–14 | `PullItem.path` | printed `play/<path>`, JSON `items` | **F22** |
| P40 | 11–14 | `pull`, `PullOptions`, `Pulled` | `store pull` | OK |
| P41 | 12–13, 14, 15 | `cli.rs` `ListingCommand`, `registry.rs`, `commands/{mod,store}.rs`, `store_test.rs`, `listing_app`, `play_dir` | each appends; no store command has a required argument, so `registry_test.rs` needs no row (checked) | OK |
| P42 | 12 – `Seams` literals | `Seams::media_workers` | three literals: `home_test.rs:240`, `context_test.rs:154`, `commands/unlock_test.rs:195`; T12 lists only the first; first read in T13 | **F10** |
| P43 | 12–14 | `Home::bytes` | first used by T14 | **F10** |
| P44 | 13–14 | the round-trip test runs `store push` after `store pull` | two runs, two `ApiClient`s, two token requests; `with_play` scripts one | S2 |
| P45 | 2, 16 | `docs/security.md` | T16 writes the image-fetch line | OK |
| P46 | 0–16 | `AGENTS.md`, `docs/README.md`, `program.md` | only T16 | OK |

## 2. Each task against itself

| Task | Tests against code; files created against files touched | Found |
|---|---|---|
| 0.1 | Consistent: `without_controls` at `output.rs:46`; U+202E is `Cf`, so `is_control` keeps it today and the test is red | OK |
| 0.2 | The step is at `api-drift.yml:53`; the summary is `$RUNNER_TEMP/summary.md`; it holds the live revision | **F1** |
| 0.3 | Consistent: `set_expiry` at `users.rs:303`; `parse_rfc3339` (`text.rs:82`) reads `.000Z`; `expiry` writes `…T00:00:00Z`; the test is red today | OK |
| 0.4 | `find` (`users.rs:144`) errors when absent, so `remove` needs a lookup that does not; `found_name` exists (`:126`). Step 1 omits `users_remove_sends_nothing_when_declined` (needs the list now) and keeps the name `…_sends_nothing_when_dry_run` for a test that now sends a `GET` | **F24** |
| 0.5 | Consistent: lines 121 (124 columns) and 187 (135 columns) | OK |
| 1 | Consistent: `write_new_private`'s text checked (`fs.rs:218`); `std::fs::remove_dir_all` does not follow links; `symlink_metadata` is allowed in `fs.rs` | OK; S4 |
| 2 | `fetch_image`'s non-2xx through `api_error` quotes the path the same rule forbids, and gives a Cloud-login fix for a non-API host. `api_client` cannot `unwrap` in testkit, and its pre-scripted token is eaten by a test that only fetches. Commit subject 77. The `Sync` test is green on first run | **F4**, **F5**, **F13**, D3, D5, S10, S12 |
| 3 | Consistent with the spec's example (camelCase, kebab `react-native`, `BuildNumber` untagged). Tests need a temporary directory (`tempfile` lands only in T4) | **F12** |
| 4 | Consistent (`owner`, `image_name`, `load`, `image_info`) | S9 |
| 5 | Nothing checks CSV bytes outside a `PlayDir` | **F8**, D4 |
| 6 | `render`'s six-space indent of `line_diff`'s `"  …"` gives eight spaces; the test expects six. `Step` and `steps` unread until T9; `Step` names `droidless-play` types not in T6's manifest | **F2**, **F11**, **F12**, S5 |
| 7 | D22's fix cannot be followed in one push. `read_remote_reads_no_images_…` is negative-only | **F7**, D2, S6 |
| 8 | Consistent (`ImageType::VALUES`, `wire.rs:48`). A shrunk group deletes on Play without a question | **F6** |
| 9 | `Condvar::wait_timeout` is a restricted method outside `core/src/process.rs`, tests included. `push_reads_only_when_dry_run` is negative-only | **F3**, **F6**, D2, N4 |
| 10 | No rule for an image without `sha256`. `Target` unread until T11. `path` holds subjects (`listings/<l>/phoneScreenshots`) | **F9**, **F11**, **F22** |
| 11 | Any leftover stops pull. `pull_writes_nothing_when_dry_run`, `pull_fetches_nothing_…` negative-only | **F20**, D2, S7, N1 |
| 12 | `Seams` gains a field with two literals outside its Files, read only in T13; `Home::bytes` unused. Banned name. Tests of `require_app` without `--project` read the crate directory | **F10**, **F14**, D1, D2, D4, S3, **F23** |
| 13 | Consistent: `store push` `MayAsk`, `CommitArgs` flattened, the commit query holds `changesNotSentForReview=true` | **F6** |
| 14 | The round trip needs a second token | S2, **F22** |
| 15 | CSV checks on bytes; `--from` overwrites an existing CSV under a `Never` command; `…_push_sends_nothing_when_dry_run` negative-only | **F8**, **F21**, **F15**, D2 |
| 16 | Consistent; does not create `docs/acceptance-m4.md` (M3's precedent) | OK |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

| Id | Where | Conflict |
|---|---|---|
| F1 | 0.2 ("compare them as shell strings") vs `crates/droidless-play-gen/src/drift.rs:56` | The summary begins with `- Pinned revision:` and `- Live revision:`; `drift.rs:2` says the revision "change[s] on every publication". Comparing whole summaries comments on every publication, which is the nightly noise M11 asked to stop. |
| F2 | T6 test `render_shows_a_line_diff_…` (`      …`, six spaces) vs T6 rules (`line_diff` lines "indented six spaces") and test `line_diff_collapses_…` (`"  …"`) | Six spaces before `"  …"` is eight before `…`. The plan's own texts disagree. |
| F3 | T9 test `each_group_runs_two_groups_at_once_…` (`Condvar`, `wait_timeout` 5 s) vs `lanekeep.json` `droidless/restricted-methods` | `wait_timeout` is allowed only in `crates/droidless-core/src/process.rs`; `*_test.rs` is not exempt (unlike `metadata` and the like). `recv_timeout` and `park_timeout` are restricted too. |
| F4 | T2 rule "a non-2xx → `api_error`" vs T2 rule "The address's path is not quoted in an error" and `google.rs:64–97` | `api_error` writes `GET <shown_path> answered …`; for a host outside `API_HOSTS` its 401/403 fix speaks of a person's Cloud login. |
| F5 | T2 `api_client(transport) -> ApiClient` ("the token answer scripted first") vs workspace `unwrap_used`/`expect_used`/`panic` = deny and lanekeep `no-unwrap` (testkit `src/` is not exempt), and vs T2's `fetch_image_*` tests | `ServiceAccountKey::parse` returns `Result`; testkit cannot unwrap it. `fetch_image` mints no token, so a test that only fetches receives the scripted token JSON as the image's bytes. |
| F6 | D9, T8 ("Different → … `ReplaceImages { files: all local files, clear }`"), T9, T13 (`deletions()` counts `Delete` actions only) vs spec anti-goal "A command that deletes … without asking first", spec "What exists only on Play is … deleted only with `--prune`", GC "A command that removes something on Play … asks first" | A local group with fewer files than Play's (a screenshot removed from `play/`) is an `Update`; `images.deleteall` then removes Play's extra images with no question and no `--prune`. |
| F7 | D22 / T7 fix ("change `defaultLanguage` in play/app.yml first, or keep play/listings/<l>") vs D20 (details are patched before deletions) | The guard compares with Play's current `defaultLanguage`. A user who changes `app.yml` and runs `push --prune` is refused again; the fix works only as two pushes, which it does not say. |
| F8 | T15 ("the CSV checks of Task 5 on its bytes"; Consumes "through `validate` with `Parts::only(["data-safety"])`") vs T5 Produces | `validate` takes a `PlayDir`; `--from <file>` is outside `play/` until written. No function checks CSV bytes. |
| F9 | T10 rules vs D3 / T8 | Push leaves a group with a hash-less image alone; pull has no rule, so it downloads, cannot record a lock entry (Play's hash is `None`), and the group never compares equal: every pull rewrites it. |
| F10 | T12 Files (`context.rs`, `home_test.rs`) vs the code and clippy | `Seams` is built literally in `home_test.rs:240`, `context_test.rs:154` and `commands/unlock_test.rs:195`; the last two are not in Files (compile error). `media_workers` is first read in T13 and `Home::bytes` first used in T14: `dead_code` under `-D warnings --all-targets` at T12's commit. |
| F11 | T6 (`pub(crate) enum Step`, `#[serde(skip)] pub(crate) steps`), T10 (`pub(crate) struct Target`) vs clippy `-D warnings` | `Step` is constructed from T7 and read in T9; `steps` read in T9; `Target`'s fields read in T11. The library target warns `dead_code` at the commits of T6, T7, T8 and T10. |
| F12 | T3, T6–T9 manifests vs `cargo machete` (in `just check`) and the tests | T3's tests need `tempfile` (dev), declared only in T4. T6's `Step` holds `droidless-play`'s `Listing` and `AppDetails`; T6 names no manifest. The store's dev-dependencies (`droidless-testkit`, `tempfile`, `droidless-http` with `testing`) and its `droidless-http` and `sha2` are not placed in a task. The new crates' `[package]` (`license.workspace` and the rest, which `cargo deny` reads) and `[lints] workspace = true` are unsaid. |
| F13 | `committed.toml` `subject_length = 72` vs T2's subject | `feat(play): fetch play's images without a token and check image content types` is 77. |
| F14 | Golden rule 2 / lanekeep `test-naming` vs T12 | `store_validate_sends_nothing_and_reads_no_credential_when_run`: the whole condition `run` is banned. |
| F15 | D1, T15 vs spec "Commands › Listing" (`store data-safety pull \| push`, not marked `[web]`), "What Google's API does not cover" (Data safety: yes), "The declarative model" (push reads the remote state) | `data-safety pull` without `--from` becomes a `[web]` step (exit 24), and push compares the CSV with `play/data-safety.lock`, not with Play. The pin has one data-safety method, `POST` (checked). |
| F16 | D9 vs spec "Media uploads run four at a time" | Four groups at a time; one changed group of eight screenshots uploads one by one. |
| F17 | D10 vs spec crate table (`droidless-http`: "retry and rate limit") | The limiter deferred by M2b and M3 is closed as not built. |
| F18 | T3 `Parts` / `Parts::only` vs spec "Parts: `text`, `media`, `details`, `data-safety`, `products`, `subscriptions` (official API)" | `--only products` is `[usage] products is not a part`. |
| F19 | D15 vs spec shared option `--config <overlay>` (an overlay holds `package`) | `--config` is accepted globally and ignored by the app choice. |
| F20 | D18, T11 vs spec Goals ("`pull`, `validate` and `push` that diff, are idempotent and resume after a failure") | Any leftover stops the next pull until the user moves it by hand, even a `.partial` beside an intact `play/`, which is safe to remove. |
| F21 | GC "A command that removes … a local file the user wrote asks first" vs T15 (`store data-safety pull` registered `Never`) | `--from` replaces an existing `play/data-safety.csv` without a question. |
| F22 | GC "A path in a message or a JSON document is shown relative to the project directory (`play/listings/en-US/title.txt`)" vs T10 (`PullItem.path`: `listings/<l>/phoneScreenshots`, `listings/<l>/icon`) and T14 (prints `play/<path>`) | Pull prints paths that do not exist on disk (no `screenshots/`, no extension), and its JSON paths lack the `play/` that `Finding.path` and T15's `file` carry. |
| F23 | Same GC vs T12 `[config] <project>/play does not exist — …` and T1's fs errors (symlink, `rename`, leftovers) | With `--project /abs`, these name absolute paths. |
| F24 | 0.4 Step 1 vs the code | `users_remove_sends_nothing_when_declined` (`users_test.rs:339`) scripts no list and would fail after the change; `users_remove_sends_nothing_when_dry_run` now sends the list `GET`, so its name is false. |

## 4. What a reviewer would treat as a defect

| Id | Defect | Where |
|---|---|---|
| D1 | Test name | F14 |
| D2 | Negative-only tests: they pass if the code fails before doing anything | `read_remote_reads_no_images_when_only_text_is_asked` (T7), `push_reads_only_when_dry_run` (T9), `pull_writes_nothing_when_dry_run`, `pull_fetches_nothing_when_an_image_is_unchanged` (T11), `store_validate_sends_nothing_and_reads_no_credential_when_run` (T12), `store_data_safety_push_sends_nothing_when_dry_run` (T15) |
| D3 | Green on first run (GC asks it be reported) and an assertion that is true by construction | `play_is_sync_when_shared_between_threads` (T2): `Play` is already `Sync` (`ApiClient` = `Arc<dyn Transport: Send + Sync>` + `Cached { Mutex }`; `Arc<dyn Sleeper: Send + Sync>`); its runtime `assert!` cannot fail, only the compile can |
| D4 | One rule written twice with two wordings and two stages | the package mismatch of `droidless.yml` and `play/app.yml`: T5's finding and T12's `require_app` error (P19) |
| D5 | A widened host allow-list with no matching guard on the token path | T2 lets `Hosts::check` pass `*.googleusercontent.com` for every request; `ApiClient::exchange` (`client.rs`) refuses only `GITHUB_SUFFIX` before minting a token. No path sends a token there today; nothing stops one tomorrow. |

No test that asserts nothing is mandated: the blank "Assert" cells (T3 three, T4 two, T5 six, T6 one, T7
three, T8 four, T9 one, T10 two, T12 one, T13 one, T15's list) are gaps in the tables, and
`lanekeep/no-assertionless-test` is on.

## 5. Spot-check of what the plan consumes from the code

Every name in "What M1–M3 give every task" was found with the stated signature: `Error::{new, with_fix,
cause, fix, exit_code}`, `quoted`, `Stage` codes (2, 10, 20, 23, 24 labelled `web`, 64), `Ui::{result,
message}`, `render_json`, `Random`, `OsRandom`, `parse_rfc3339`, `rfc3339`, `parse_date`, `fs::{read,
read_optional, exists, is_dir, list, write_atomic, open, remove}` (every failure `[config]`), `Url::{parse,
host, path, query, as_str}`, `Request::new` (fields `bearer: Option<Secret>`, `body`), `Response { status,
headers, body }`, `Hosts`, `Transport::{send, stream}`, `testing::ScriptedTransport::{new, then, then_json,
sent}`, `Play::{new, call, call_value, all, upload, download, sleeper, read, change}`, `Changed { value,
committed: Option<AppEdit> }`, `Edit::{id, package, call, call_value, upload(call, &Path, content_type),
validate}`, `CommitOptions`, `IfInReview`, `call::segment`, `file_sha256`, `PAGE_LIMIT`, the generated
calls and types named, testkit `FakeClock`, `RecordingSleeper`, `SequenceRandom`, `service_account_json`,
`ScriptedTransport`, `Context::{play, require_app, require_developer, confirm, ui, seams, global}`,
`GlobalArgs.project` (`--project` exists), `cli::{DryRun, CommitArgs::options}`, `Home::{new, with_play, edit,
answer, empty, calls, file, run}`, `Ran::json`. `Commands::Store` is `secrets` (D13 holds). `accepts` is at
`client.rs:200`; `require_app` at `context/api.rs:114` with the test `require_app_is_a_usage_error_when_no_app_is_given`
(`api_test.rs:142`), the only test that quotes its text. testkit already depends on `droidless-google-auth`
and `droidless-http` (`testing`).

| Id | Mismatch |
|---|---|
| S1 | `Play` is already `Sync` (see D3); T2 adds no code for it. |
| S2 | T14's round trip runs two commands; each makes its own `ApiClient`, so the second needs a second scripted token (M3 F17: `calls()` skips every token request). "With the same answers" does not say so. |
| S3 | Without `--project`, `project_dir()` is `.`, which in `cargo nextest` is `crates/droidless-cli`; T12's `require_app_*` tests and every M3 test that runs without `--app` now read `./droidless.yml` and `./play/app.yml` there. |
| S4 | `fs::write_atomic` writes 0600 (`private_options`, `fs.rs:251`); T9 and T15 write `media.lock`, `data-safety.csv`, `data-safety.lock` with it, while T1's `create_file` uses the default mode because "a listing is shared files". Git keeps only the execute bit. |
| S5 | T6 does not say whether `Changes to <package>:` is printed when a plan has no change but has remote-only or not-checked lines. |
| S6 | T7 orders changes details-then-text; D20 and T9 send listings-then-details. Both stated; the diff and the send order differ. |
| S7 | `fs::walk` lists regular files only, and pull copies with `fs::read` + `create_file`: empty directories (`review/`) and file modes are not carried into the new `play/`. |
| S8 | live-check's existing skip text is `skipped: the app has no bundle …`; T2's is `no default language; skipped`. |
| S9 | `image_name`'s `<rest>` when the kept file has no `NN-` prefix is unsaid; screenshots sort by bytes, so a hand-named `9-a.png` sorts after `10-b.png`. |
| S10 | T2's test of `ApiClient::transport()` in `droidless-google-auth` cannot use testkit's `api_client`: testkit links its own copy of that crate in that crate's tests, and the types differ. |
| S11 | The `serialize` feature brings one crate new to `Cargo.lock`, `nohash-hasher` 0.2.0 (`Apache-2.0 OR MIT`, allowed by `deny.toml`); `base64` unifies at 0.23 (serde-saphyr takes `>=0.21, <0.24`); `zmij` and `num-traits` are already locked. |
| S12 | `ScriptedTransport::stream` turns a sink write failure into `[run] the download could not be written …` (`testing.rs:83`); `fetch_image`'s over-limit error (`[account]`, exit 20) must come from the counting sink's own flag, not from the transport's error. |

| Id | Note |
|---|---|
| N1 | `*.googleusercontent.com` may answer `=s0` with WebP or a redirect (droidless never follows one). T11 skips a non-PNG/JPEG answer with a warning, which leaves the group unequal: every pull and push would touch it. B2 and B4 record the host's answer. |
| N2 | `[listing]` (exit 20) also carries refusals that are not validate's findings: D22's prune guard and T15's CSV refusal. The spec's code 20 is "account error, or `store validate` found something"; both are the listing refusing itself. |
| N3 | 0.1 cleans human output only; `--json` prints Google's text with its bidi marks (escaped controls aside), as M3 does. |
| N4 | D9 re-uploads unchanged images of a changed group; an `aiGeneratedState` attestation set on them in Play Console is not sent again (`UploadParams.ai_generated_state` is left `None`). |
| N5 | Push asks its question while the edit is open; Google expires idle edits, so a question left for hours ends in the read-back error. |

## 6. Steps this environment cannot supply

| Id | Task, step | Needs | Proposal |
|---|---|---|---|
| E1 | D4, D5, D8 claims; N1 | Google's help pages and the image host's behaviour | The acceptance run (B2, B4–B6) records them; the implementer does not fetch them. |
| E2 | T16 B1–B10 | The owner's account and test app, a scratch address for B9 | Owner, in `docs/acceptance-m4.md`, in its own pull request. |
| E3 | T1 `rename` and `remove_tree` of directories, T11's swap on Windows | Windows | GitHub's Windows runner at the first push; recorded as not checked until then. |
| E4 | Linux checks | Docker (`rust:1.100-slim`) | As `program.md` says. |
| E5 | 0.2's change | a real drift with an open issue | Not checked (T16 says so). |
| E6 | The pull request, four green legs | GitHub remote | Controller pushes, per `program.md`. |

## Proposed rulings

The spec binds; the plan argues from it; where the code and the plan disagree on a name, the code wins unless
the plan says it changes it.

- **F1. Ruling:** 0.2 drops the `- Pinned revision:` and `- Live revision:` lines from both texts before it
  compares them (`grep -v '^- \(Pinned\|Live\) revision: '`), and comments when the rest differs. **Why:**
  `drift.rs` already ignores the revision for the same reason; without this M11 is not fixed. **Cost if
  wrong:** a drift that changes only the revision is not commented, which is the point.
- **F2. Ruling:** `render` indents each `line_diff` line by six spaces as it is; the test expects
  `        …` (eight spaces) and `      - b`, `      + B`. **Why:** `line_diff`'s `"  …"` aligns with `"- "` and
  `"+ "`; one rule, one test. **Cost if wrong:** test strings.
- **F3. Ruling:** the test proves overlap without a timed wait: each `work` call increments an
  `AtomicUsize`, then spins with `std::thread::yield_now()` until it reads 2 or 10 000 000 turns pass, and
  returns whether it read 2; the test asserts both did. **Why:** `wait_timeout` is restricted with no test
  exemption; a `Barrier` would hang if `each_group` ran serially. **Cost if wrong:** a bounded spin in one test.
- **F4. Ruling:** `fetch_image` makes its own error for a non-2xx answer:
  `[account] GET <host> answered <status> — run droidless store pull again; report it if it repeats`; its
  404 test also asserts the message holds no path. **Why:** T2's own rule and a fix that fits an
  unauthenticated image host. **Cost if wrong:** wording.
- **F5. Ruling:** testkit's `api_client(transport) -> droidless_core::Result<ApiClient>` scripts nothing;
  `testkit::token_answer(&transport)` scripts the token answer; `play_over` calls both; `fetch_image` tests
  call only `api_client`. **Why:** no unwrap outside tests, and a test that sends no token must not have one
  queued. **Cost if wrong:** one line per fixture.
- **F6. Ruling:** a media change counts each position whose `to` is `None` (an image Play has and the local
  group does not) in `StorePlan::deletions()`, so push asks before it sends a group that shrinks (exit 23
  under `--no-input` without `--yes`); `--prune` is not needed, as the group itself is managed. T9 or T13
  adds the test `store_push_asks_before_dropping_a_screenshot_when_the_local_group_is_shorter`. **Why:** the
  spec's anti-goal and the GC; the directory still owns the group. **Cost if wrong:** one question per
  shrunk group.
- **F7. Ruling:** the D22 guard compares with the default the edit will hold after `PatchDetails`: `app.yml`'s
  `defaultLanguage` when Details is asked and it differs from Play's, else Play's. T7 adds
  `plan_deletes_the_old_default_language_when_app_yml_moves_the_default_and_prune_is_on`. **Why:** D20 patches
  details first, so the fix then works in one push. **Cost if wrong:** Google refuses at commit and the edit
  is deleted.
- **F8. Ruling:** T5 also produces `pub fn data_safety_findings(bytes: &[u8], path: &str) -> Vec<Finding>`;
  `validate` uses it for `play/data-safety.csv`, T15 for the `--from` bytes (path `play/data-safety.csv`).
  **Why:** one CSV rule, usable before the file is in `play/`. **Cost if wrong:** none.
- **F9. Ruling:** T10 adds D3 to pull: a group with any image lacking `sha256` is carried as it is locally (no
  item), with the same `NotChecked` as push; T10 adds
  `pull_plan_leaves_a_group_alone_when_play_gives_no_sha256`. **Why:** symmetric with push; otherwise pull is
  not idempotent. **Cost if wrong:** such a group is not pulled until Google sends the hash.
- **F10. Ruling:** `Seams::media_workers` and the CLI's `droidless-store` dependency land in T13, whose Files
  gain `context_test.rs` and `commands/unlock_test.rs` (both literals set it to 1); `Home::bytes` lands in T14.
  **Why:** a field or helper arrives with its first reader; the literals must compile. **Cost if wrong:** none.
- **F11. Ruling:** T6 puts `#[cfg_attr(not(test), expect(dead_code, reason = "sent by Task 9"))]` on `Step`
  and on `StorePlan.steps`; T9 removes them; T10 does the same on `Target` ("written by Task 11"), removed in
  T11. **Why:** M3 F15's precedent. **Cost if wrong:** none.
- **F12. Ruling:** a dependency lands with its first use. T3: `droidless-core`, `serde`, `serde_json`,
  `serde-saphyr`; dev `tempfile`. T4: `sha2`; dev `droidless-testkit`. T6: `droidless-core`,
  `droidless-manifest`, `droidless-play`, `serde`; dev `serde_json`. T7: dev `droidless-testkit`, `tempfile`,
  `droidless-http` (`testing`). T10: `droidless-http` (`Url`). `sha2` only if the store hashes. Both new
  `Cargo.toml` files copy `droidless-play`'s `[package]` table and `[lints] workspace = true`. **Why:**
  `just check` runs machete and deny. **Cost if wrong:** none.
- **F13. Ruling:** T2's subject becomes `feat(play): fetch play's images without a token, check content types`
  (68). **Why:** `committed.toml`; the local `committed` would not catch it. **Cost if wrong:** none.
- **F14 / D1. Ruling:** rename to `store_validate_sends_nothing_and_reads_no_credential_when_play_is_valid`
  (71), keeping its assertion. **Cost if wrong:** none.
- **F15. Ruling:** keep D1. The pin has no read (checked), so `data-safety pull` without `--from` is a `[web]`
  step that exits 24 with the Console steps, and push compares with the lock. The ledger records the spec's
  rows as narrowed by the pin; M6 adds the Console read; `docs/listing.md` says a change made in Play Console
  is not seen. **Why:** the API decides what can be read; code 24 means exactly this. **Cost if wrong:** M6
  replaces the `[web]` refusal with a read.
- **F16. Ruling:** keep D9's four groups at a time; the ledger records the spec line as narrowed (a group's
  uploads stay in order because Play shows images in upload order); `docs/listing.md` says "four image groups
  at a time" (T16 already does). **Cost if wrong:** a push of one large group is slower.
- **F17. Ruling:** keep D10; the ledger records the spec's "rate limit" as not built, with `Retrying`'s 429
  and `Retry-After` handling in its place; B10 reopens it if the acceptance run sees 429s. **Cost if wrong:**
  a limiter in a later milestone.
- **F18. Ruling:** keep M4's four API parts; `products` and `subscriptions` arrive with M9 (roadmap). The
  usage error for those two names says so: `[usage] <name> is not managed yet — use text, media, details,
  data-safety, …`. The ledger records the spec line as staged. **Cost if wrong:** wording.
- **F19. Ruling:** overlays are M8's (roadmap); until then the store commands refuse `--config` with
  `[usage] overlays are not read yet — run the command in the app's project, or pass --project`. **Why:** a
  silently ignored overlay could pick the wrong app (Review Focus 1). **Cost if wrong:** one refusal M8
  removes.
- **F20. Ruling:** pull removes a leftover `<root>.<hex>.partial` itself when `play/` exists (it was never
  swapped in), with a message naming it; it stops with T11's config error only for a `.old`, or a `.partial`
  with no `play/`. T11 adds `pull_removes_a_partial_tree_and_goes_on_when_play_is_intact`. **Why:** the spec
  asks pull to resume after a failure; only the crash between the two renames needs a person. **Cost if
  wrong:** one branch and a test.
- **F21. Ruling:** keep `Never`: `--from` names the replacement explicitly and the file is the Console's
  export; the JSON's `changed` and a message (`Replaced play/data-safety.csv.`) say it happened;
  `docs/listing.md` says so. **Cost if wrong:** a later `MayAsk`.
- **F22. Ruling:** `PullItem.path` is a real path under the project: `play/listings/<l>/title.txt`, a group
  `play/listings/<l>/screenshots/<type>`, a single image its stem `play/listings/<l>/icon` (the extension is
  known only after the download); T14 prints it as it is. `StoreChange.subject` stays a subject (the GC binds
  paths, not subjects), but media subjects use the same `listings/<l>/screenshots/<type>` form, so one name
  means one place. **Cost if wrong:** test strings in T6, T8, T10, T14.
- **F23. Ruling:** the GC binds what droidless says about the listing (findings, plans, diffs, pull items,
  JSON); an `fs` error names the path as it was opened, which is what the user needs to find it. T12's message
  keeps `<project>/play`. **Cost if wrong:** wording.
- **F24. Ruling:** 0.4's Step 1 also changes `users_remove_sends_nothing_when_declined` to script the list, and
  renames the dry-run test `users_remove_deletes_nothing_when_dry_run`. **Cost if wrong:** none.
- **D2. Ruling:** each listed test also asserts success and one positive output: the returned plan's change
  (`push_reads_only_…`, `pull_writes_nothing_…`), exit 0 and `play/ is valid.` (`store_validate_…`),
  `dryRun: true` and the `sha256` (`store_data_safety_push_…`), the two `GET`s that were sent
  (`read_remote_reads_no_images_…`, `pull_fetches_nothing_…`). **Cost if wrong:** none.
- **D3. Ruling:** keep the test as a guard of `Edit` being shared by the workers; the implementer reports it
  "green on first run" (the reason above). **Cost if wrong:** none.
- **D4. Ruling:** T3 writes `pub fn package_conflict(project: Option<&ProjectFile>, app: Option<&AppFile>) ->
  Option<(String, String)>` in `droidless-manifest`; T5's finding and T12's error both use it and both read
  `droidless.yml is for <a> but play/app.yml is for <b>`. **Cost if wrong:** none.
- **D5. Ruling:** T2 makes `ApiClient::exchange` refuse a host ending `IMAGE_SUFFIX` as it does
  `GITHUB_SUFFIX` (`droidless sends no Google token to <host> — report this as a bug`), with a test in
  `client_test.rs`. **Why:** the allow-list widens for every request; the token must never follow. **Cost if
  wrong:** one line.
- **S1–S12, N1–N5. Ruling:** the implementer settles each in its task from the rule nearest to it: S2 scripts a
  second token; S3's tests pass `--project` at an empty temporary directory; S4 accepts 0600 (git ignores it);
  S5 prints the header only when there is a change; S6 is left as written; S7 and S9 go into
  `docs/listing.md`, and `<rest>` is the whole old name when it has no `NN-`; S8 uses
  `skipped: the app has no default language`; S10 builds the client in place; S12 reads the sink's flag;
  N1's answer is recorded at B2 and B4, and an `Accept: image/png, image/jpeg` header is the first fix if
  WebP comes back; N4 goes into `docs/listing.md`. **Cost if wrong:** a review comment in that task.

No defect blocks execution once these rulings are applied. As written, four tasks cannot pass `just check`:
T6 (F2, F11), T9 (F3), T12 (F10, F14), and T2's testkit helper cannot compile without a panic (F5).
