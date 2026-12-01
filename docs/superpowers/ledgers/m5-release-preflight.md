# Pre-flight conflict scan: plan 5 (Release), tasks 0 to 15

Plan: `docs/superpowers/plans/2026-12-01-m5-release.md` (Task 0 parts 0.1–0.8, Tasks 1–15, Decisions
D1–D32, Global Constraints, Review Focus). Spec: `docs/superpowers/specs/2026-11-30-droidless-design.md`.
Roadmap: `docs/superpowers/plans/2026-11-30-roadmap.md`, Milestone 5. Branch `m5/release` at `1dc199c`,
read 2026-12-01. The plan's header names `7a90e3b` as the scan base; `git diff 42f3258..1dc199c` touches
only docs and `typos.toml`, so the code read is `main` after M4. Nothing in the plan or the code was
changed.

Checked against the code: `crates/droidless-{core,http,play,manifest,store,cli,cloud,secrets,testkit}`
(every file:line, function, signature, type and test name the plan says exists, and every name in "What
M1–M4 give every task"): `error.rs` (`Stage`, `label`, `restaged`), `google.rs` (`api_error`), `edit.rs`
(`answered`, `refused_status`, `commit_fix`, `Commit`), `client.rs` (`upload`, `download`, `file_sha256`,
`verify_upload`), `push.rs` (`was_refused_as_wrong`, `declined`, `in_edit`, `push`, `send_data_safety`,
`PushOptions`), `pull.rs` (`PullOptions`), `remote.rs` (`read_remote`), `pool.rs` and `pool_test.rs`,
`plan.rs` (`StorePlan::deletions`), `upload.rs` (`boundary`, 404/410) and `upload_test.rs`, `fs.rs`
(`write_atomic_with`, `OpenFile`), `builds.rs` (`wait`, `download`, `read`, `find`) and `builds_test.rs`,
`context.rs`, `context/api.rs`, `auth.rs`, `tracks.rs` (`form_factor`), `live_check.rs`, `registry.rs`,
`registry_test.rs`, `cli.rs`, `cli_test.rs`, `home_test.rs`, `project.rs`, `validate.rs`, `tree.rs`,
`text.rs`, `parts.rs`, `config.rs` (`parse_yaml`), `time.rs`, `text.rs` (core), `droidless-cloud/src/{lib,
checklist}.rs`, the testkit's `lib.rs`, `transport.rs`, `play.rs` and `Cargo.toml`, `droidless-secrets`'s
`Cargo.toml`, every chmod site. The generated surface under `crates/droidless-play/src/generated/`
(`edits::{bundles::{list, upload, UploadParams}, apks::list, tracks::{list, get, update, create},
testers::{get, update}, details::get}`, `applications::tracks::releases::list(parent)`,
`internalappsharingartifacts::{uploadbundle, uploadapk}` and their `MediaSpec`s, the types `Track`,
`TrackRelease`, `TrackReleaseStatus`, `LocalizedText`, `Bundle`, `BundlesListResponse`, `ApksListResponse`,
`Apk`, `Testers`, `TrackConfig`, `TrackConfigFormFactor`, `TrackConfigType`, `ListReleaseSummariesResponse`,
`ReleaseSummary`, `ArtifactSummary`, `ReleaseSummaryReleaseLifecycleState`, `InternalAppSharingArtifact`),
and the pin `api/androidpublisher-v3.json` (revision `20261130`; `releaseLifecycleState`'s seven values and
their descriptions; `TrackRelease.userFraction` "only when status is inProgress or halted"; `Track.releases`
"In an update request, represents desired changes"; `TrackConfig.formFactor` `DEFAULT | WEAR | AUTOMOTIVE`;
`releases.list`'s `parent` pattern; both bundle uploads' `accept` and `maxSize`). Also `Cargo.toml`,
`Cargo.lock` (`flate2` 1.1.11 with `miniz_oxide` and `zlib-rs`; `ureq` 3.5.2 takes `flate2` with default
features, so the workspace's `flate2 = "1.1"` adds nothing), `typos.toml` (`flate` is already there),
`committed.toml`, `clippy.toml`, `lanekeep.json`, `lanekeep/rules/{test-naming,approved-dependencies,
secret-fields,http-confined}.rule.ts`, the `justfile`, `AGENTS.md`, `docs/superpowers/program.md`, the
roadmap's Milestone 5 and its "Rules for every milestone".

Checked mechanically over the plan text: every test name (152, plus Task 5's `check_<id>_passes_when_…`
pattern) against lanekeep `test-naming` (shape, at most 90 characters, banned whole conditions): longest
82, none banned, **28 without `_when_`**; every quoted error (20): 13 have exactly one ` — `, 6 have no
fix, 1 has `…—` with no space; every commit subject (24) against `committed.toml` and with `committed`
1.1.12 run locally: two are over 72 (74, 75; the tool refuses only from 78), two are refused for the
imperative mood; the one new dependency against `approved-dependencies` and `[workspace.dependencies]`;
every new option and struct field against `secret-fields` and `cli_test.rs`'s word list (one field fails);
every new command against `registry.rs`'s `Never`/`MayAsk` and `registry_test.rs`'s required-argument
rows; every exit code against the spec's table (all are in it).

Checked against the ledgers: the carried-items table against `m4-listing-final-review.md` (Minor table,
"Deferred to a named milestone"), the M4 ledger's last lines (`m4-listing.md:138–144`),
`m4-listing-final-rereview.md`, `m3-play-api-final-review.md` (Minor table, deferred table) and
`m3-play-api-final-rereview.md`.

**Not checked:** Google's pages behind D5–D7 (16 KB rules, the target API floors and their dates), D16
(the 2 100 000 000 ceiling), D24 (the two-screenshot minimum) and D9's reference page were not fetched.
The field numbers of D2 were compared with aapt2's `Resources.proto` and bundletool's `config.proto` as
remembered, not as fetched; Task 2's own test settles them once the files are vendored. No advisory
database was read for `flate2` 1.1.11.

This file is reachable from `docs/README.md` through `program.md` → `ledgers/m5-release.md`, which links it.
`program.md`'s list of pre-flight scans (line 77–79) should gain M5, as M2a's to M4's are there.

Finding ids: F1–F15 conflicts, D1–D7 defects, C1–C8 code mismatches, N1–N14 notes, E1–E5 environment.
Each is ruled on under "Proposed rulings".

## 1. Pairs of tasks that share a file or an interface

| # | Tasks | Shared file or interface | Produced against consumed | Found |
|---|---|---|---|---|
| P1 | 0.1–0.7 | `push.rs`, `push_test.rs` | 0.1 rewrites `was_refused_as_wrong` (`push.rs:332`); 0.7 changes `in_edit`'s `read_remote` call (`:213`); separate commits | OK |
| P2 | 0.1–13 | `Error::status()` | `observe_play` maps 403/404 to `None`; `api_error` builds the open's refusal (`edit.rs:179` → `call`) | OK for the open; **F8** for reads inside the edit |
| P3 | 0.1–11 | the commit's in-review refusal | T11 restages it to `InReview`; `commit_fix` is private and returns `Commit::Explained` in `Account` (`edit.rs:286–310`) | **C4** |
| P4 | 0.1–0.5 | `upload.rs`'s own 404/410 errors (`:350`) and `image.rs`'s | built without `api_error`, so `status()` is `None` for them | N14 |
| P5 | 0.2 – the chmod tests | `ModeGuard` in testkit | `rescue_test.rs` is in `droidless-secrets`, which has no testkit dev-dependency, and testkit depends on it (`contract`) | **C2** |
| P6 | 0.3–4–9 | the 2 100 000 000 ceiling | 0.3's visitor bound, T4's `MAX_VERSION_CODE`, T9's clap `range(1..=2_100_000_000)` | **D4** |
| P7 | 0.3–6, 7, 9, 11 | `BuildNumber`, `ReleaseSection`, `ReleaseStatus` | read through `project_file()` | OK; sections are `Option` (C8) |
| P8 | 0.6 – `builds.rs`, `builds_test.rs` | `write_new_with`, `Play::download` | "builds download drops its own exists check" against `builds_download_sends_nothing_when_the_out_file_exists` (`builds_test.rs:371`) | **F11** |
| P9 | 0.7–11, 13, 14 | `read_remote(…, image_locales, workers)` | `SubmitOptions.workers`, `observe_play(…, workers)`, `ApplyOptions.workers` | OK; pull's side **C3**; default language **F9** |
| P10 | 0.8–6, 9, 11, 12, 13 | `Context::{developer, project_file}` | D29's `Result<Option<String>>` | OK; `credential()` reads it too **F7**, C8 |
| P11 | 1–2–3 | `Archive`, `read_prefix`, `MAX_ENTRY` | ELF headers through `read_prefix`, `BundleConfig.pb` and the manifest through `read` | OK; Task 2's items dead until T3 (N6) |
| P12 | 1–2–3 | testkit `bundle.rs` | `BundleFixture` grows (`entry`, `deflated`, then `manifest`, `native_lib`, `config`, `signed`), `ManifestFixture`, `elf_with_alignments`, `pkcs7_with_certificate` | OK; testkit gains `flate2` in T1 |
| P13 | 1 – Task 1's 4 GiB test | per-entry ZIP64 sizes | the reader's rules and the fixture's ZIP64 switch cover the EOCD record and locator only | **D7** |
| P14 | 2–3 | `Manifest`, `Attr<T>`, `Sdk` | `BundleInfo` derives `Serialize`, `PartialEq`, `Eq` over them; T2 gives them no `Serialize`; the crate has no `serde` | **F12** |
| P15 | 3–5, 6, 8, 11 | `read_bundle`, `BundleInfo`, `PageSize::{passes, has_64_bit_code, problems}`, `Signer` | the bundle checks, D18, D17 | OK |
| P16 | 4–5 | `release_notes`, `form_factor` | the `release-notes` and `bundle-target-api` checks | OK; both rules exist elsewhere **D4** |
| P17 | 4–6, 9, 10, 11 | `Wanted`, `new_release`, `write_release`, `choose_release`, `rolled_out`, `refuse_production`, `is_production` | upload, create, promote, notes, rollout, submit | OK; notes' `can` **F4**; resume **F3** |
| P18 | 4–7 | `codes_on_play`, `next_code` | `next-build` | OK |
| P19 | 4–14 | `form_factor` (five values) | `tracks.create`'s `formFactor` has three (`types.rs:6794`); `tracks.rs:91` already maps and refuses | **C5** |
| P20 | 5–11 | `Inputs`, `checks`, `failed`, `Check`, `Severity` | filled inside one read edit | OK; `store_plan`'s parts **D5**; default language **F9** |
| P21 | 5–12 | `WebStep`, `console_url` | `Step.checklist` | OK |
| P22 | 5 – core | `versions.env` through `include_str!` of `../../versions.env` | `play_floors()` returns no `Result` | N4 |
| P23 | 6–9, 11 | `ReleaseFlags` | `--status`, `--fraction`, `--name` | OK; mixed sources N3 |
| P24 | 6–11 | `send_bundle`, `SentBundle` | submit's upload and its resume | OK; the hash check **C7** |
| P25 | 6–8 | `verify_upload(file, &serde_json::Value)` | typed answers (`Bundle`, `InternalAppSharingArtifact`) | **C7** |
| P26 | 6, 7, 8, 9, 10, 11, 13, 14 | `cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs` | each appends; rows for required arguments in 6, 8, 9, 10, 11; none needed in 7, 13, 14 (checked) | OK; resume `Never` **F3** |
| P27 | 9–10–11 | `commands/release.rs`, `release_test.rs` | created in 9, extended in 10 and 11 | OK |
| P28 | 10 – `live_check.rs` | `releases.list` on `internal` (`live_check.rs:17` already uses `internal`) | a shape check | OK |
| P29 | 12–13–14 | `Step`, `ProvisionPlan`, `Observed`, `PlaySeen`, `plan`, `to_do`, `AREAS` | observe, the CLI, apply | OK; `Observed.credential` **F10**; `store_plan` without `play/` **F9** |
| P30 | 13 – `Play::read` | `observe_play`'s `Ok(None)` | a 404 from `testers.get` of a closed track Play lacks is indistinguishable from the open's | **F8** |
| P31 | 14 – `push`, `send_data_safety` | apply's `listing` and `data-safety` steps | `push` with every API part sends data safety too; `approve` always true lets a shrunk group delete | **F6**, **D5** |
| P32 | 12 – `droidless-cloud::Step` | D27 "is `droidless_cloud::Step`'s" | T12 defines a second `Step` with the same fields plus `checklist`; the store also has `plan::Step` | N9 |
| P33 | 11, 14 – JSON | GC "`dryRun` … `committed` on every command that may commit" | apply's spec JSON lacks both; rollout's JSON is unsaid; `testing share` has neither | **F5**, **F13** |
| P34 | 2 – `typos.toml` | `extend-exclude` of `crates/droidless-artifact/proto/` | `flate` is already in `[default.extend-words]` (GC) | OK |
| P35 | 0–15 | `AGENTS.md`, `docs/README.md`, `program.md` | only T15 | OK |

## 2. Each task against itself

| Task | Tests against code; files created against files touched | Found |
|---|---|---|
| 0.1 | `restaged` and `with_fix` must keep the status; `answered` keeps its prefix check (`edit.rs:319`); `push.rs:334` is the only other `" answered "` parse and is the one replaced | OK; N1, N14 |
| 0.2 | "find each by `set_mode(0o5`" matches nothing: every site is `set_permissions(…, from_mode(0o500 \| 0o300))` (`push_test.rs:560, 590, 630`, `swap_test.rs:129`, `context_test.rs:628`, `secrets_test.rs:1078`, `rescue_test.rs:197`); the counts (3+1+1+1+1) agree. `droidless-secrets/Cargo.toml` is not in Files | **C2** |
| 0.3 | Consistent: the untagged `Raw` is at `project.rs:46–57`; `parse_yaml` at `config.rs:303` | OK |
| 0.4 | Consistent: `read` (`builds.rs:271`), `find` (`:287`) and `show`'s error (`:73`) exist | OK |
| 0.5 | The boundary test's input (100 000 × `droidless-1`) is not the quadratic case: today's code returns `droidless-0` after one pass. A test cannot count comparisons inside the private `boundary` without a seam. `upload_queries_the_whole_file_status_…` repeats `upload_asks_google_where_it_stopped_when_a_chunk_fails` (`upload_test.rs:228`, `is_status_query`); the `X-Upload-*` headers are asserted at `:164–165`. Subject 74. One name without `_when_` | **D2**, **D6**, **F1**, **F2** |
| 0.6 | `write_atomic_with` (`fs.rs:313`) is the base; `std::fs::hard_link` is allowed in `fs.rs`. Dropping `builds download`'s check breaks `builds_download_sends_nothing_when_the_out_file_exists` (not in Files) | **F11** |
| 0.7 | `PullOptions` has no `workers` (`pull.rs:445`); its literals are in `pull_test.rs:397` and `commands/store.rs:207`, neither in Files. `ScriptedTransport` is `droidless-http/src/testing.rs` (testkit re-exports it, `transport.rs:3`), not in Files; it is a FIFO queue (`testing.rs:27–49`). Subject 75 | **C3**, **F2** |
| 0.8 | `developer()` is also called by `credential()` (`context/api.rs:45`); `require_developer`'s callers are `auth.rs:116, 308`, `users.rs:37`, `cloud.rs:49`. One name without `_when_` | **F7**, C8, **F1** |
| 1 | Root `Cargo.toml` needs no member line (`members = ["crates/*"]`). The 4 GiB declared size needs the ZIP64 extra field. One name without `_when_` | C6, **D7**, **F1** |
| 2 | `read_manifest`, `fields` and the types are unread until T3; Task 1's `expect(dead_code)` covers `Archive` only. Two names without `_when_` | N6, **F1** |
| 3 | `BundleInfo` derives `Serialize` over T2's types (no `Serialize`) and the crate's dependencies are `core, flate2, sha2` (no `serde`). The ELF error has no fix | **F12**, **D3** |
| 4 | `release_notes` repeats `validate.rs:252`'s limit and UTF-8 rule; `form_factor` repeats `tracks.rs:91`. Three names without `_when_`. The `[account] … answered in a shape …` error has no fix | **D4**, **F1**, **D3** |
| 5 | `PlayFloors`, `Inputs` show no `Debug` (`missing_debug_implementations` under `-D warnings`). `listing-pushed` with `play/` absent is unsaid. Subject refused by `committed` (imperative). Two names without `_when_` | N7, **F9**, **F2**, **F1** |
| 6 | `crates/droidless-store/src/lib.rs` is not in Files (`mod upload`). `verify_upload` takes a `Value`. Unresolved or absent `versionCode` in `upload` is unsaid. One name without `_when_` | C6, **C7**, N11, **F1** |
| 7 | Consistent: no arguments, `Never`, read-only | OK |
| 8 | No `--dry-run`, no `dryRun`. One name without `_when_`. The `.zip` error has no fix | **F5**, **F1**, **D3** |
| 9 | `notes`' `can: any` against D12's "any not completed, else the completed one". Two names without `_when_` | **F4**, **F1** |
| 10 | `resume` is `Never` yet completes a release that has no fraction. Rollout's JSON is unsaid. `rollout_resume_sends_nothing_…` is negative-only. Three names without `_when_` | **F3**, **F13**, **D1**, **F1** |
| 11 | `[preflight]` and `[in-review]` are not labels the code prints. The in-review commit cannot be told apart. The default language's images may not be read. `submit_never_marks_a_web_check_ok` passes vacuously. Two names without `_when_` | **C1**, **C4**, **F9**, **D1**, **F1** |
| 12 | `Observed.credential` fails `secret-fields`. `plan_never_marks_data_safety_checked` passes vacuously. Subject refused by `committed`. Four names without `_when_` | **F10**, **D1**, **F2**, **F1** |
| 13 | `provision/mod.rs` not in Files. `Ok(None)` on any 403/404 inside the read edit. A refused token propagates against "exit 0 whatever it found". Two names without `_when_` | C6, **F8**, N10, **F1** |
| 14 | The listing step can delete; data safety is sent twice; `tv:`/`android_xr:` cannot be created. `provision/mod.rs` not in Files. Three names without `_when_` | **F6**, **D5**, **C5**, **F13**, **F1** |
| 15 | Consistent; leaves `docs/acceptance-m5.md` to the owner (M3's and M4's precedent) | OK; N13 |

## 3. Conflicts (task against task, Global Constraints, spec, or code)

| Id | Where | Conflict |
|---|---|---|
| F1 | Golden rule 2 / lanekeep `test-naming` (`NAME_RE` requires `_when_`) vs 28 named tests | 0.5 `upload_opening_request_carries_the_upload_type_and_length_headers`; 0.8 `developer_flag_wins_over_droidless_yml`; T1 `read_prefix_returns_the_first_bytes_of_a_deflated_entry`; T2 `read_manifest_marks_a_resource_reference_unresolved`, `vendored_protos_hold_every_field_number_the_decoder_reads`; T4 `codes_on_play_joins_bundles_apks_and_track_releases`, `refuse_production_refuses_a_form_factor_production_track`, `write_release_sends_only_the_changed_release_keeping_unknown_fields`; T5 `check_16kb_is_a_warning_before_the_date_and_an_error_from_it`, `play_floors_parse_from_versions_env`; T6 `upload_sends_the_bundle_then_the_release_then_commits`; T8 `testing_share_uploads_an_apk_without_reading_it`; T9 `release_promote_copies_codes_name_and_notes_to_the_closed_track`, `release_notes_replaces_the_notes_of_the_draft_release`; T10 `rollout_set_writes_in_progress_with_the_fraction`, `rollout_halt_is_exit_23_and_writes_nothing_under_no_input`, `live_check_reads_the_internal_releases`; T11 `submit_is_exit_23_under_no_input_without_yes`, `submit_never_marks_a_web_check_ok`; T12 `plan_asks_to_create_a_closed_track_that_droidless_yml_names`, `plan_makes_internal_testers_a_web_step_with_a_checklist`, `plan_reports_a_language_only_play_has_as_drift`, `plan_never_marks_data_safety_checked`; T13 `provision_plan_prints_the_plan_and_sends_no_change`, `provision_plan_shows_drift_for_an_extra_group`; T14 `provision_apply_is_exit_23_and_changes_nothing_under_no_input`, `provision_apply_stops_at_the_first_failure_and_lists_the_rest_as_left`, `provision_apply_never_removes_a_group_play_has_beyond_the_file`. |
| F2 | GC "commit subjects at most 72 characters" and `committed.toml` (`imperative_subject = true`) vs four subjects | 0.5 `fix(http): find a multipart boundary in one pass and test the upload paths` (74); 0.7 `perf(store): read only the images a push compares, four languages at a time` (75); T5 `feat(store): the release pre-flight as independent checks` and T12 `feat(store): the provision plan over the eleven areas` — `committed` 1.1.12 refuses both: "Subject should be in the imperative mood but found `the`". The hook stops those two commits; the two long ones pass the local tool (it refuses from 78) and break the rule. |
| F3 | D13 ("`resume` … without one, `completed`"), T10 (`release rollout resume` `Never`) vs GC "A command that … completes something on Play asks first" and `Context::confirm` (`context.rs:158`: a `Never` command that asks fails in the `run` stage) | Resuming a halted release that has no fraction completes it with no question, and the command cannot ask. |
| F4 | D12 (`notes`: "any not `completed`, else the `completed` one") vs T9 (`notes`: "D12 (`can`: any)") | A track holding a completed and an in-progress release: D12 picks the in-progress one, T9's `can` finds two and asks for `--version-code`. |
| F5 | Spec shared options ("`--dry-run` (on every command that changes something)"), roadmap "Rules for every milestone", GC "`dryRun` on every command that changes something" vs T8 (`TestingShareArgs { file }` only; JSON without `dryRun`) | `testing share` uploads to Google and has no dry run. |
| F6 | Spec "`provision apply` … never deletes or revokes" vs T14 (`listing` runs `push` "with the API parts, no prune, `approve` always true") and `StorePlan::deletions` (`plan.rs:82–98`: a shrunk media group drops Play's positions) | A local screenshot group shorter than Play's deletes Play's extra images inside apply, after a question that named "listing: send", not a deletion. |
| F7 | D29 ("a broken `droidless.yml` is a `[config]` error only for a command that needs a developer and was given no `--developer`") vs `credential()` (`context/api.rs:45`), which calls `developer()` for every API command, and `auth status` (`auth.rs:641, 670, 679`) | With D29's signature every API command without `--developer` reads `droidless.yml`, so a broken one fails `apps list --app x` too, and `auth status`, which is meant to "still answer". |
| F8 | D26 (a closed track `droidless.yml` names and Play lacks is a `create` step) and T12's `plan_asks_to_create_a_closed_track_…` vs T13 (`observe_play` is `Ok(None)` "when Google answers 403 or 404 to opening it", through `error.status()`) | `observe_play` runs in one `Play::read`; a `testers.get` of the missing track answers 404 inside the same closure, and `status()` cannot tell it from the open's 404. The plan then reports "the app does not open" with one blocker instead of a create step. |
| F9 | D24 / T5 `listing-complete` ("reads Play's side … for the default language") vs T11 ("`read_remote` (local languages)") and T5/T12 with `play/` absent | When `play/` lacks the default language, or is absent, its images are never read and the check reports no icon, no feature graphic and no screenshots that Play may hold. With `play/` absent, `listing-pushed` (T5) and `PlaySeen.store_plan: StorePlan` (T12) have no plan to show. |
| F10 | Golden rule 6 / lanekeep `secret-fields` (`SECRET_NAME_RE` matches a field named `credential`; only `Secret`, `bool`, numbers, `Duration`, `Path` pass) vs T12 `Observed { pub credential: CredentialSeen, … }` | The rule fails at T12's commit. |
| F11 | M3's behaviour and its test `builds_download_sends_nothing_when_the_out_file_exists` (`builds_test.rs:371`, `[usage] … exists — choose another path`, no request), `docs/builds.md` vs 0.6 ("`builds download` drops its own `exists` check") | An existing `--out` would become a `[config]` refusal after a token, two reads and the whole download. |
| F12 | T3 `#[derive(…, serde::Serialize)] pub struct BundleInfo { …, manifest: Manifest, … }` and GC ("`droidless-artifact` (`core`, `flate2`, `sha2` as used)"; "Crate dependencies: `artifact → core, flate2, sha2`") vs T2 (`Manifest`, `Attr<T>`, `Sdk` derive `Debug, Clone, PartialEq, Eq` only) | T3 does not compile as written: no `serde` in the crate, no `Serialize` on its fields' types. `LibraryAlignment`, `ZipAlignment` and `Signer` show no derives either. |
| F13 | GC "`dryRun` on every command that changes something; `committed` on every command that may commit" vs spec's apply JSON `{plan, done, drift, failed, left}` (T14) and T10 (rollout's JSON not given) | Apply commits and has `--dry-run`, but its document has neither key; rollout's document is not specified at all. |
| F14 | Spec "`release submit` … then sends only what is missing" vs D22 (listing and data safety are left to `store push`) | A narrowing; the self-review lists it, D22 does not carry "Narrows the spec". |
| F15 | GC / D20 / Review Focus 5 ("a check that could not run is `ok: null`"; "says yes without looking") vs D25 (`data-safety` is `ok: true` from `play/data-safety.lock`) and D23 (`bundle-signed` is `ok: true` without verifying the signature) | Both pass on evidence droidless holds, not on what Play holds; the messages do not say what was looked at. |

## 4. What a reviewer would treat as a defect

| Id | Defect | Where |
|---|---|---|
| D1 | A test that passes when the code does nothing: negative-only, or vacuous when the list it walks is empty | `rollout_resume_sends_nothing_when_the_release_is_already_in_progress` (T10, nothing sent only); `submit_never_marks_a_web_check_ok` (T11: "every `web: true` has `ok: null`" holds over zero checks); `plan_never_marks_data_safety_checked` (T12, the same over zero steps) |
| D2 | A test that cannot fail against the bug it pins, and cannot see what it measures | 0.5 `boundary_finishes_quickly_…`: 100 000 × `droidless-1` excludes only 1, so today's `boundary` (`upload.rs:196`) tries 0 once and returns; the quadratic case is `droidless-0`, `droidless-1`, … `droidless-<k>`. "Count comparisons through a counter in the test" has nothing to count in a private function with no seam |
| D3 | Errors that break `[stage] cause — fix` (golden rule 8) | `[usage] <track> has no release that can …` (no fix); `[usage] <track> holds <k> releases …— pass --version-code` (no space before the dash); `[usage] <file> is a bundle of <x>, not <app>` (no fix); `[check] <entry> is not a 64-bit little-endian ELF file` (no fix, and not in T1's `<path> is not a readable bundle: <what> — …` form); `[account] … answered in a shape droidless does not know` (no fix); `[usage] testing share takes an .aab or an .apk` (no fix) |
| D4 | One rule written twice or three times | release notes' 500-character and UTF-8 rule (`validate.rs:252–266` and T4's `release_notes`; T4 adds "empty is an error", validate does not); the track prefix (`tracks.rs:91` and T4's `form_factor`); the ceiling 2 100 000 000 (0.3, T4's `MAX_VERSION_CODE`, T9's clap range) |
| D5 | One send made twice, one change reported twice | T14: `push` "with the API parts" includes `data-safety` (`Part::ALL`, `parts.rs:32`), so the `listing` step sends the form and the `data-safety` step sends it again; T5/T11: a `plan` over every API part puts a changed CSV in `store_plan`, so `listing-pushed` and `data-safety` both fail for one cause |
| D6 | Tests that repeat existing ones | 0.5 `upload_queries_the_whole_file_status_when_a_chunk_fails` (`upload_test.rs:228` asserts the `bytes */614400` query); `upload_opening_request_carries_…` (`:164–165` assert both `X-Upload-*` headers) |
| D7 | A test whose input the reader and the fixture do not support | T1 `read_refuses_before_inflating_when_the_declared_size_is_over_max` declares 4 GiB, which does not fit the 32-bit size field; the ZIP64 extended-information extra field is in neither the reader's rules nor the fixture's ZIP64 switch |

No test that asserts nothing is mandated: the blank "Assert" cells (T1 seven, T2 nine, T3 ten, T4 fourteen,
T6 three, T11 two) are gaps in the tables, and `lanekeep/no-assertionless-test` is on (N8).

## 5. Spot-check of what the plan consumes from the code

Every name in "What M1–M4 give every task" was found with the stated signature, apart from C1 and C8:
`Error::{new, with_fix, cause, fix, stage, exit_code, restaged}`, `quoted`, `Stage` codes (2, 10, 13, 15,
20, 20, 21, 22, 23, 24, 64), `Ui::{result, message}`, `Random`, `Clock::now`, `rfc3339`, `parse_date`,
`parse_rfc3339`, `fs::{read, read_optional, exists, is_dir, list, open, write_atomic, write_atomic_with,
remove}` and `OpenFile::{len, path, read_at}`, `Request`, `Response`, `Protocol::{Auto, Resumable}`,
`SIMPLE_LIMIT` (5 MiB), `CHUNK` (8 MiB), `SEND_TIMEOUT` (60 s, `ureq_transport.rs:18`),
`testing::ScriptedTransport`, `Play::{call, call_value, all, upload, download, read, change, search_apps}`
(`search_apps` in `reporting.rs:38`), `Changed`, `Edit::{id, package, call, call_value, upload, validate}`,
`CommitOptions`, `IfInReview`, `call::segment`, `file_sha256`, `verify_upload`, `refused_status`,
`PAGE_LIMIT`, every generated call and type listed, `ProjectFile`, `BuildNumber`, `ReleaseStatus`,
`load_project`, `PlayDir` (`release_notes: BTreeMap<String, TextFile>`, `TextFile.text` already
normalised), `load`, `validate(dir, project, parts)`, `Finding`, `Severity`, `RELEASE_NOTES_LIMIT`,
`char_count`, `normalise`, `Parts`, `Part`, `WebPart::console`, `StorePlan::{is_empty, deletions, in_edit}`,
`plan`, `read_remote`, `push`, `send_data_safety`, `MEDIA_WORKERS`, testkit `FakeClock`,
`RecordingSleeper`, `SequenceRandom`, `sha256_hex`, `png`, `api_client`, `token_answer`,
`Context::{play, require_app, require_developer, confirm, project_dir, play_dir, require_no_overlay}`,
`cli::{DryRun, CommitArgs::options, TrackName}`, `Home::{new, with_play, edit, answer, empty, bytes, calls,
file, project, run}`. The carried-items table's closed row holds: `api.rs:44` tests `--upload` first and
`api_is_a_usage_error_when_paginate_comes_with_upload` is at `api_test.rs:499`. `registry_test.rs`'s
`path_of_names_the_registered_path_when_given_each_parsed_command` is at `:44`; `pool_test.rs`'s spin-wait
test at `:35`. D3's six resource ids match `android.R.attr`. D9's states and D32's numbers match the pin
and the code.

| Id | Mismatch |
|---|---|
| C1 | `Stage::Preflight` and `Stage::InReview` both print `[release]` (`error.rs:66`); T11's `[preflight] <k> check(s) failed — …` and `[in-review] a release of <app> is in review — …` cannot be printed as written. |
| C2 | 0.2's search string finds nothing (the sites use `set_permissions` with `from_mode`, listed in §2). `rescue_test.rs` is in `droidless-secrets`, whose `Cargo.toml` has no testkit dev-dependency; testkit depends on `droidless-secrets` (`features = ["contract"]`), so adding it is a dev-dependency cycle (Cargo allows it; two copies of the crate link in that test). |
| C3 | `PullOptions { parts, dry_run }` has no `workers` (`pull.rs:445`); `pull_test.rs:397` and `commands/store.rs:207` build it. `answer_by_path` belongs in `droidless-http/src/testing.rs`; neither file is in 0.7's Files. |
| C4 | `commit_fix` (`edit.rs:286`) is private and returns `Commit::Explained(error.with_fix(…))` in `Account`; `Play::change` closes and returns it (`edit.rs:162–165`). `restaged(Account, InReview)` would restage every account error of the edit. Nothing public tells the in-review refusal apart. |
| C5 | `TrackConfigFormFactor` is `FORM_FACTOR_UNSPECIFIED`, `DEFAULT`, `WEAR`, `AUTOMOTIVE` (`types.rs:6794`; the pin agrees); `tracks.rs:91–110` refuses `tv:` and `android_xr:` with "the API creates closed tracks only for the default, wear and automotive form factors". T14's "`formFactor` by prefix" has no value for two of T4's five `FormFactor`s. |
| C6 | Files lists that miss a file or name one that needs no change: T1 "member" (`members = ["crates/*"]`); T6 omits `crates/droidless-store/src/lib.rs`; T13 and T14 omit `provision/mod.rs`. |
| C7 | `verify_upload(file, answer: &serde_json::Value)` (`client.rs:309`) re-hashes the file and reads a JSON value; `Edit::upload` and `Play::upload` return typed `Bundle` and `InternalAppSharingArtifact`, and `droidless-store` has `serde_json` only as a dev-dependency. `BundleInfo.sha256` already holds the file's hash. |
| C8 | `developer()` today is `Option<&str>` (`context.rs:179`); D29's `Result<Option<String>>` reaches `credential()` (`context/api.rs:45`, in Files) and `require_developer` (`context.rs:312`), whose callers `users.rs:37` and `cloud.rs:49` are not in Files if its return type changes. `ProjectFile`'s `signing`, `release`, `testing` are `Option` sections (`project.rs:13–25`), not the bare structs "What M1–M4 give" shows; `ReleaseStatus` has no `Serialize` and no parser from flag text. |

## 6. Notes

| Id | Note |
|---|---|
| N1 | Carried items: every row has a task or a reason. The closed row is right but its source is not a routing: M3 review M5 was a "now" item fixed in M3's own wave (`m3-play-api-final-rereview.md:9`); "M5" there is the finding's id. One M3 item touches 0.1 and is not in the table: "the parser of `api_error`'s cause lives in `edit.rs`; Google's message capped before a keyword — with M2's fix, if it touches `answered`; otherwise opportunistic" (`m3-play-api-final-review.md`, deferred table). 0.1 touches `answered`. |
| N2 | D22's `submit` declined by the user ends as outcome `dryRun` with "Sent nothing."; a script cannot tell a decline from `--dry-run`. `release submit --hold-review` (CommitArgs is flattened) would commit a production release kept out of review, against "sends to review". |
| N3 | D14 per field: `--status completed` with `droidless.yml`'s `userFraction: 0.1` is a usage error the user did not write. |
| N4 | `include_str!` of `../../versions.env` from `droidless-core` reads outside the crate: `cargo package` of `droidless-core` fails (M10's concern). `play_floors()` returns no `Result`, so a parse failure needs a path that is neither a panic nor a silent default. |
| N5 | D10, D31 and C5's tracks stand until acceptance C3, C6 and C10 record Google's answers. |
| N6 | GC "Nothing is dead at a commit": T2's `wire` and `manifest` items are unread outside tests until T3, as T1's are; T1's step names only `Archive`. |
| N7 | Several public types show no derives (`PlayFloors`, `Inputs`, `SubmitOptions`, `Observed`, `PlaySeen`, `CredentialSeen`, `DataSafetySeen`, `ApplyOptions`, `LibraryAlignment`, `ZipAlignment`, `Signer`); `missing_debug_implementations` is `warn`, and `just check` runs clippy with `-D warnings`. |
| N8 | Blank Assert cells (§4 last paragraph). |
| N9 | Names: the store's new `preflight::Severity` beside `droidless_manifest::Severity`; `provision::Step` beside the store's `plan::Step` (`pub(crate)`) and `droidless_cloud::Step` (`lib.rs:61`, the same fields less `checklist`). `droidless_cloud::checklist::invitation` already writes the `users-and-permissions` step D21 and the `access` area need. |
| N10 | T13 catches a missing credential at `context.play()` only; a stored credential Google refuses fails at the first call inside `observe_play` and propagates, against "Exit 0 whatever it found" and D26's "gives a token — else a blocker". |
| N11 | T6: a bundle whose `versionCode` is `Unresolved` or `Absent` (D3) has no rule; `upload` needs the code for D17 and the release. |
| N12 | T11 "`validate` (when `local`)" may be read as `Edit::validate` (Google's) or the manifest's `validate`; T5's `findings` says the latter. |
| N13 | `program.md`'s pre-flight list (lines 77–79) lacks M5. |
| N14 | 0.1 gives a status only to `api_error`'s errors; `upload.rs`'s 404/410 and `image.rs`'s answers stay without one. No M5 consumer needs them. |

## 7. Steps this environment cannot supply

| Id | Task, step | Needs | Proposal |
|---|---|---|---|
| E1 | T2, the vendored `.proto` files | an HTTPS read of `android.googlesource.com` and `github.com/google/bundletool` | The implementer fetches them (GC); if the session has no network, the controller fetches them once and hands them over. |
| E2 | Google's pages behind D5–D7, D16, D24 | the pages | Not fetched here; acceptance C4, C8, C11 record what Google does. |
| E3 | T15's C1–C11 | the owner's account, test app and a signed bundle they built | Owner, in `docs/acceptance-m5.md`, in its own pull request. |
| E4 | `droidless-artifact` on Windows; `fs::hard_link` on Windows (0.6) | Windows | GitHub's Windows runner at the first push. |
| E5 | Linux checks, as root | Docker (`rust:1.100-slim`) | As `program.md` says. |

## Proposed rulings

The spec binds; the plan argues from it; where the code and the plan disagree on a name, the code wins unless
the plan says it changes it.

- **F1. Ruling:** rename each to `outcome_when_condition`, keeping its assertion:
  `upload_opening_request_carries_its_headers_when_resumable`;
  `developer_comes_from_the_flag_when_droidless_yml_names_another`;
  `read_prefix_returns_the_first_bytes_when_the_entry_is_deflated`;
  `read_manifest_marks_the_attribute_unresolved_when_it_is_a_reference`;
  `vendored_protos_hold_every_field_number_when_the_decoder_reads_them`;
  `codes_on_play_joins_bundles_apks_and_releases_when_play_has_each`;
  `refuse_production_refuses_when_the_track_is_a_form_factor_production`;
  `write_release_sends_one_release_and_unknown_fields_when_writing_a_track`;
  `check_16kb_is_a_warning_then_an_error_when_the_date_passes`;
  `play_floors_parse_when_read_from_versions_env`;
  `upload_sends_the_bundle_the_release_and_the_commit_when_play_lacks_the_bundle`;
  `testing_share_uploads_an_apk_unread_when_the_file_is_an_apk`;
  `release_promote_copies_codes_name_and_notes_when_promoting_to_alpha`;
  `release_notes_replaces_the_notes_when_the_track_holds_a_draft`;
  `rollout_set_writes_in_progress_and_the_fraction_when_given_one`;
  `rollout_halt_is_exit_23_and_writes_nothing_when_no_input_is_set`;
  `live_check_reads_the_internal_releases_when_the_app_has_them`;
  `submit_is_exit_23_and_commits_nothing_when_no_input_without_yes`;
  `submit_marks_every_web_check_not_checked_when_all_others_pass`;
  `plan_asks_to_create_a_closed_track_when_droidless_yml_names_one_play_lacks`;
  `plan_makes_internal_testers_a_web_step_when_droidless_yml_lists_emails`;
  `plan_reports_drift_when_a_language_is_only_on_play`;
  `plan_leaves_data_safety_unchecked_when_the_lock_matches`;
  `provision_plan_sends_no_change_when_every_area_is_read`;
  `provision_plan_shows_drift_when_play_has_an_extra_group`;
  `provision_apply_is_exit_23_and_changes_nothing_when_no_input_is_set`;
  `provision_apply_lists_the_rest_as_left_when_a_step_fails`;
  `provision_apply_keeps_a_group_play_has_when_the_file_lacks_it`. All are at most 90 characters; none
  ends in a banned condition. **Cost if wrong:** names only.
- **F2. Ruling:** `fix(http): find a multipart boundary in one pass, test upload paths` (67);
  `perf(store): read only the images a push compares, in parallel` (62);
  `feat(store): check a release before it goes to production review` (64);
  `feat(store): plan what a project needs over the eleven areas` (60). **Why:** `committed.toml` and the
  hook. **Cost if wrong:** none.
- **F3. Ruling:** `resume` stays `Never` and never completes: a halted release with no fraction is
  `[usage] <codes> on <track> has no fraction to resume to — run droidless release rollout complete --track <track>`,
  before any write; D13's "without one, `completed`" goes. T10 adds
  `rollout_resume_is_exit_64_when_the_halted_release_has_no_fraction`, and T4's
  `rolled_out_resumes_to_completed_…` becomes `rolled_out_is_an_error_when_resuming_a_release_without_a_fraction`.
  **Why:** GC; the one command that completes, `complete`, asks. **Cost if wrong:** one more command for
  that case.
- **F4. Ruling:** D12 wins: T9's `notes` picks the only release not `completed`, else the only `completed`
  one, else asks for `--version-code`. T9's test `release_notes_replaces_…` scripts a track holding a
  completed and a draft release. **Why:** the notes of a new release are what a user changes; D12 is the
  decision, T9 its use. **Cost if wrong:** one test's script.
- **F5. Ruling:** `TestingShareArgs` gains `DryRun`; a dry run reads the file (D18 for an `.aab`), makes no
  token and sends nothing, and prints `Would share <file> for <app>.`; the JSON always has `dryRun`. T8 adds
  `testing_share_sends_nothing_when_dry_run_and_names_the_file`. **Why:** spec, roadmap, GC. **Cost if
  wrong:** one flag.
- **F6. Ruling:** apply never sends a plan with deletions: when the `listing` plan's `deletions()` is above
  0, T12 makes it drift (`subject` the media group, fix `droidless store push`, which asks) and no `send`
  step; T14's push re-plans and stops the step with `[listing] the listing now drops images on Play — run
  droidless store push, which asks first` if `deletions()` is above 0. T14 adds
  `provision_apply_sends_no_listing_when_a_screenshot_group_got_shorter`. **Why:** the spec's "never
  deletes". **Cost if wrong:** one more command for that user.
- **F7. Ruling:** `credential()` takes `developer()?`, and D29 reads: "a broken `droidless.yml` is a
  `[config]` error for every command that reads the project without `--developer`"; `auth status` shows the
  error as its `developer` line (`developer: droidless.yml cannot be read: <cause>`) and goes on. 0.8 adds
  `api_commands_are_exit_10_when_droidless_yml_is_broken_and_no_developer_is_given`. **Why:** the
  project's file chooses the credential; `require_app` already fails the same way without `--app`.
  **Cost if wrong:** one more refusal while the file is broken.
- **F8. Ruling:** `observe_play` maps a 403 or 404 to `Ok(None)` only when `refused_status(&error,
  &shown)` names the `edits.insert` request (`refused_status` checks request identity); it reads
  `testers.get` only for tracks `tracks.list` lists. T13 adds
  `observe_play_lists_a_missing_closed_track_when_testers_get_would_answer_404`. **Why:** D26; the
  request-identity check is M3's own tool for this. **Cost if wrong:** one helper call.
- **F9. Ruling:** `read_remote` reads the images of Play's default language (from `details`) whenever media
  is asked, besides `image_locales`; with `play/` absent, `listing-pushed` is `ok: null` (`no play/
  directory`), `PlaySeen.store_plan` becomes `Option<StorePlan>` and the `listing` step is `manual`
  (`run droidless store pull to start play/`). T11 adds
  `submit_reads_the_default_languages_images_when_play_dir_lacks_it`. **Why:** D24 reads Play's side.
  **Cost if wrong:** eight more reads per push when the default language is not local.
- **F10. Ruling:** rename the field `api_access: CredentialSeen` (and `CredentialSeen` keeps its name: an
  enum is not checked). **Why:** golden rule 6. **Cost if wrong:** none.
- **F11. Ruling:** `builds download` keeps its early `[usage]` check and its test; `Play::download` uses
  `write_new_with`, whose `[config] … exists — …` covers the file that appears during the download. 0.6's
  Files gain nothing else. **Why:** fail before the token and the transfer; the race is closed either way.
  **Cost if wrong:** none.
- **F12. Ruling:** T2's `Manifest`, `Attr<T>`, `Sdk` derive `serde::Serialize` (`Attr` as
  `#[serde(tag = "kind", content = "value", rename_all = "camelCase")]`), and T2 adds `serde` to the crate
  ("first use"); `LibraryAlignment`, `ZipAlignment`, `Signer` derive what `BundleInfo` derives, with
  `#[serde(rename_all = "camelCase")]`. The GC and the crate line read `artifact → core, flate2, serde, sha2`.
  **Cost if wrong:** none.
- **F13. Ruling:** apply's JSON is the spec's five keys plus `committed` and `dryRun`; rollout's JSON is
  T9's (`packageName`, `track`, `release`, `changed`, `committed`, `dryRun`). **Why:** the GC; added keys do
  not break the spec's shape. **Cost if wrong:** two keys.
- **F14. Ruling:** keep D22; the ledger records the spec line as narrowed: `submit` sends the bundle, the
  release and the commit, and the pre-flight tells the user to push the listing and data safety first.
  `docs/release.md` says so (T15 already does). **Cost if wrong:** one command before the first submit.
- **F15. Ruling:** keep D25 and D23; each check's message names its evidence: `data-safety`: "sent from
  this project (play/data-safety.lock matches play/data-safety.csv); Play's form is not read";
  `bundle-signed`: "signed by <fingerprint>; the signature is not verified". **Why:** what droidless holds is
  real evidence, but the user must see it is not Play's. **Cost if wrong:** wording.
- **D1. Ruling:** the resume test also asserts `changed: false`, exit 0 and the edit's `DELETE`; the submit
  test asserts three `web: true` checks (`declarations`, `upload-key`, `production-access`) before their
  `ok`; the data-safety test asserts the step exists. **Cost if wrong:** none.
- **D2. Ruling:** `boundary` becomes `boundary_counted(parts, &mut steps) -> String`, which `boundary` calls;
  the test feeds one part holding `droidless-0droidless-1…droidless-19999`, asserts `droidless-20000`, and
  asserts `steps` below 20 × the part's length. It is red against today's code. **Cost if wrong:** one
  internal function.
- **D3. Ruling:** `[usage] <track> has no release that <purpose> — pass --version-code, or run droidless
  release status --track <track>`; `[usage] <track> holds <k> releases that <purpose> — pass
  --version-code`; `[usage] <file> is a bundle of <x>, not <app> — pass --app <x>, or build the bundle of
  <app>`; the ELF error is T1's: `[check] <path> is not a readable bundle: <entry> is not a 64-bit
  little-endian ELF file — build it again, or pass the .aab file`; `[account] Play listed version code
  <text>, which droidless cannot read — run droidless live-check, and report it`; `[usage] testing share
  takes an .aab or an .apk — pass the bundle or the APK file`. **Cost if wrong:** wording.
- **D4. Ruling:** T4's `release_notes` reads `validate`'s findings for `play/release-notes/` (no second
  limit check), and validate gains the empty-file error (`release notes are empty; write them or remove the
  file`), so `store validate` and the release commands agree. T4's `form_factor` moves the prefix rule into
  `droidless-store` and `tracks.rs` calls it (its `tv`/`android_xr` refusal stays in `tracks.rs`).
  `droidless_manifest::MAX_VERSION_CODE` is the one constant; 0.3's visitor, T4 and T9's value parser
  read it. **Cost if wrong:** one call site each.
- **D5. Ruling:** apply's `listing` step and the `listing-pushed` check plan `text`, `media` and `details`
  only; data safety is its own step and its own check. **Cost if wrong:** none.
- **D6. Ruling:** drop `upload_queries_the_whole_file_status_when_a_chunk_fails`; the headers test asserts
  only what is new, the target's own headers on the opening request. Each test that passes at once is still
  reported "green on first run". **Cost if wrong:** none.
- **D7. Ruling:** the reader reads the ZIP64 extended-information extra field (ID `0x0001`) of a central
  directory entry whose sizes or offset are `0xFFFFFFFF`, and the testkit's ZIP64 switch writes it; T1 adds
  `archive_reads_an_entry_size_when_it_is_in_the_zip64_extra_field`. **Why:** a real bundle over 4 GiB needs
  it, and the test does. **Cost if wrong:** about 30 lines.
- **C1. Ruling:** the code wins: `[release] <k> check(s) failed — fix them and run it again` and `[release] a
  release of <app> is in review — wait for it to end, or run it again with --if-in-review cancel`; exit
  codes 21 and 22 as planned. **Cost if wrong:** wording.
- **C2. Ruling:** 0.2 finds the sites by `from_mode(0o5` / `from_mode(0o3`; `droidless-secrets` gains
  `droidless-testkit` as a dev-dependency (the cycle is dev-only and no type crosses it), or, if `cargo`
  refuses, `rescue_test.rs` keeps a local guard of four lines. **Cost if wrong:** none.
- **C3. Ruling:** `PullOptions` gains `workers`; 0.7's Files gain `pull_test.rs`, `commands/store.rs`
  (`context.seams.media_workers`) and `droidless-http/src/testing.rs` (`answer_by_path`, test-only
  feature). **Cost if wrong:** none.
- **C4. Ruling:** `droidless-play` exports `pub fn is_in_review_refusal(error: &Error) -> bool` (the
  commit's status 400 or 409 through 0.1's `status()`, and `commit_fix`'s text test, moved into it); T11
  restages on it. **Why:** one place knows Google's wording. **Cost if wrong:** one function.
- **C5. Ruling:** apply's `create` of a `tv:` or `android_xr:` track is a `manual` step with
  `tracks.rs`'s reason; T12's plan makes it so. **Cost if wrong:** none.
- **C6. Ruling:** the Files lists are corrected as §5 says. **Cost if wrong:** none.
- **C7. Ruling:** `send_bundle` compares Google's `Bundle.sha256` with `BundleInfo.sha256` (case-insensitive)
  with `verify_upload`'s wording; T8 does the same with `InternalAppSharingArtifact.sha256`, hashing an
  `.apk` with `file_sha256`. **Cost if wrong:** none.
- **C8. Ruling:** `require_developer` keeps `Result<&str>`, borrowed from the cached project file or the
  flag, so `users.rs` and `cloud.rs` are untouched. **Cost if wrong:** none.
- **N1–N14. Ruling:** the implementer settles each in its task from the nearest rule: N1's M3 item is left
  as it is (commit_fix still needs the text; C4 moves it once); N2: a decline is outcome `dryRun` with
  `declined: true` in the JSON, and `submit` refuses `--hold-review` with a usage error; N3: when `--status`
  is given, `droidless.yml`'s fraction is not read; N4: `play_floors()` returns `Result<PlayFloors>` with a
  `[run] … — report this as a bug` failure, and M10's plan lists the `include_str!`; N6, N7: the
  implementer adds the attributes and derives; N9: names stay, `provision` may reuse
  `droidless_cloud::checklist::invitation` text; N10: a refused token is a `cloud` blocker
  (`CredentialSeen::Missing`), not an exit; N11: `Unresolved` or `Absent` is `[check]` before any token;
  N12: the manifest's `validate`; N13: T15 adds the link; N5, N8, N14 need no change. **Cost if wrong:** a
  review comment in that task.

No defect blocks execution once these rulings are applied. As written, these cannot pass `just check`:
every task with a name in F1 (0.5, 0.8, 1, 2, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14); T5 and T12 cannot be
committed through the hook (F2); T3 does not compile (F12); T12 fails `secret-fields` (F10); 0.6 breaks an
existing test (F11); 0.7 does not compile without C3's files; T11 cannot print its two errors (C1) or
restage the in-review commit (C4); T14 cannot create a `tv:` or `android_xr:` track (C5).
