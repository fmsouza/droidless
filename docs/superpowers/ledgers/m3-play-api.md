# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m3-play-api.md

Branch `m3/play-api` from `main` at 08a56b0 (M2b merged as #3). Spec:
`docs/superpowers/specs/2026-11-30-droidless-design.md`.

Plan written by an opus subagent against M2b's code (22 tasks), then M2b's routed items folded in
(Task 0, parts 0.1–0.7, by an opus subagent; part 0.8 and the N2 closure by the controller).
Ruling: the plan writer's ten decisions are adopted as written (generator as a workspace binary with committed output and a regenerate-and-compare check; every generated field `Option`, `unknown_fields`, `Unlisted` enum variants, int64 as `String`; calls built not sent; uploads in `droidless-http` with same-host `/upload/` sessions; edits through `Play::read`/`Play::change` closures; `ApiClient::send` without the copy; `testers` takes Google Groups only; `tracks create` sends CLOSED_TESTING; `apps list` through the Reporting API's `apps.search`; the bundle acceptance step through `api --upload`) — each is argued from the spec and the code, and the three roadmap questions become acceptance items — a wrong guess about Google's behaviour costs a change after the owner's acceptance run.
Pre-flight: scan by an opus subagent ([report](m3-play-api-preflight.md)): 22 conflicts (F), 4 defects (D), 6 code mismatches (S), 2 notes (N), 7 environment (E); 48 pair rows, 30 task rows.
Ruling: every proposed ruling of the pre-flight report (F1–F22, D1–D4, S1–S6, N1–N2, E1–E7) is adopted as written — each is argued from the spec, the golden rules or the code, and the controller found none to overturn — the costs are those the report names per row.
Ruling (F5, F6): the spec's tracks (`tv:`, `android_xr:`) and testers (email lists) lines are narrowed to what the androidpublisher API can do, checked against the pinned discovery document at Task 8 (E1); what it cannot do is refused with a fix naming Play Console and routed to M6's web session — the spec is a vision of the commands' reach and its anti-goals forbid guessing at undocumented calls — if the pin shows the API can, the refusal becomes a mapping in Task 13 or 14.
Ruling: the rulings are applied to the plan text by one sonnet subagent before Task 0 — briefs are extracted from the plan, so the plan must carry them — one editing pass.
Pre-flight rulings applied to the plan (29c7eeb, sonnet). Ruling: the applier's two adjustments stand — `tempfile` lands in Task 7 (its first use; machete), and `address` takes the caller's refusal as `impl FnOnce() -> Error` (the ruling's one-argument signature could not carry the caller's wording) — both follow the ruling's own rule — none.
Task 0: dispatched (BASE bcb2c57, opus).
Task 0: implementer DONE_WITH_CONCERNS (ba41ff3..9107598; just check 886/886): the LEAK never reproduced in 1,600 runs, so `.config/nextest.toml` sets `leak-timeout = "1s"`; an extra test-only commit for `quoted` where two dashes meet; a fourth `replaces` test. Reviewer dispatched (sonnet).
Task 0: review round 0: spec ✅, quality approved, 0 Critical/Important, 5 Minor, 3 ⚠️.
Task 0: ⚠️ resolved by PR #4's CI (run 46560697416 on 27e3210, which holds 9107598): the full gate after the test-only commit, `ClosedPort` and `leak-timeout` on the Windows and Linux runners. Ruling: Task 1 starts while that run finishes; a red leg is fixed on the branch before Task 2 — CI is the only Windows check and waiting on it idles the run — a fix commit inside Task 1's range.
Task 0: minor (deferred): the duplicated revoke dry-run test; `quoted`'s cases in one test without per-case messages; `a — — b` → `a;; b`; the docs of the 5xx refresh and empty-field errors (Task 22); the nextest.toml comment names a test that never leaked here.
Task 0: complete (commits ba41ff3..9107598, review clean)
Task 1: dispatched (BASE b6cdddf, sonnet). Implementer DONE (36b713c..860585b; just check green). Reviewer dispatched (sonnet).
Task 1: review round 0: spec ✅, quality approved, 0 Critical/Important, 4 Minor, 2 ⚠️.
Task 1: ⚠️ resolved: `Retrying` retries only 429/503 and, when repeatable, 500/502/504 (retry.rs:120-122), so a 308 passes through; `Traced` only traces. The gate result is the implementer's `just check` and PR #4's CI.
Task 1: minor (deferred): a redundant `starts_with` assert; the short-token test's red not observed; `uploadId` (JSON) not covered by `hides_parameter`; a password with `?`/`#` leaks its head into `refused_text` (as before).
Task 1: complete (commits 36b713c..860585b, review clean)
Ruling: CI's concurrency cancels a run when the next push lands, so the ledger is pushed only with a task's completion and a red leg is fixed before the task after the one where it shows — every ledger push otherwise cancels the run that checks the code — a red leg found one task later.
Task 2: dispatched (BASE 2ff340a, sonnet).
CI on b6cdddf (Task 0): every test and system-store leg green, Windows included (lanekeep cancelled by the next push); Task 0's ⚠️ closed.
Task 2: implementer DONE (fda31e5..3d57348; just check green; started from 9b4ca17 after a ledger commit). Reviewer dispatched (sonnet).
Task 2: review round 0: spec ✅, quality approved, 0 Critical/Important, 4 Minor (task-2-review.md), 1 ⚠️.
Task 2: ⚠️ resolved: `UreqTransport::stream` returns a non-2xx answer whole through `read_all` (ureq_transport.rs:248-249) and `Retrying::stream` retries only when nothing was written, so a 401 retry on `stream` is safe.
Task 2: minor (deferred): the 4 Minors of task-2-review.md.
Task 2: complete (commits fda31e5..3d57348, review clean)
Task 3: dispatched (BASE 0ba9664, sonnet).
Task 3: implementer DONE (2aadb6c; just check, Linux Docker 42/42 fs, Windows clippy green): `OpenFile::is_empty` added for clippy; `open` follows a symlink per the brief and refuses pipes and devices. Reviewer dispatched (sonnet).
Task 3: review round 0: spec ✅, quality approved, 0 Critical/Important, 6 Minor (task-3-review.md), 1 ⚠️ (Windows run of `write_atomic_with`: closed by PR #4's Windows test leg on this push; a red leg is fixed before Task 5).
Task 3: minor (deferred): the 6 Minors of task-3-review.md.
Task 3: complete (commits 2aadb6c, review clean)
Task 4: dispatched (BASE 94fa397, opus).
Task 4: implementer DONE_WITH_CONCERNS (ce58e15; just check 925 passed): network failures not resumed by a status query (Retrying repeats the PUT); failures reset the stall count; 3 unnamed errors added; two session errors name no path (the brief's text); multipart part header takes the caller's content type as given (CR/LF matters for Task 20); UreqTransport copies a chunk once. Reviewer dispatched (opus).
CI on 94fa397 (Tasks 0–3): every leg green, Windows and lanekeep included; Task 3's ⚠️ closed.
Task 4: review round 0: spec ✅, quality approved, 0 Critical/Important, 5 Minor, 2 ⚠️.
Ruling (⚠️ decision 2): after any failed chunk PUT, `upload` sends one status query ("where did you stop?") and resumes from Google's answer, within the existing three-per-upload cap; a status query that itself fails returns the chunk's error — the plan says "after a failed chunk droidless asks where Google stopped", and a query is not a repeat of a refused write, so not telling network from refusal apart is harmless — one extra request after a refusal.
Ruling (⚠️ decision 4): the two session errors name the request through `shown_path` like every account failure — the Global Constraint binds over a brief's sample text — wording only.
Ruling: Minor 1 (a server moving the 308 offset back and forth loops for ever) joins the fix round: progress is measured against the furthest offset reached, so the stall cap ends it — the spec's bounded-loop rule; an unbounded loop is a defect, not a nicety — a few lines. Minors 3 (CR/LF in the part's content type is refused, `[usage]`) and 5 (`Stage::Upload` for the shrunk file) join it too — Task 20 will pass user text through — a few lines.
Task 4: minor (deferred): the quadratic boundary search on a crafted file; the untested 410, full-file status, bearer on chunks and first-request headers paths (the fix round adds tests only for what it changes).
Task 4: fix round 1 dispatched (resume implementer, opus).
Task 4: fix round 1 re-review: all 5 fixed, no new Critical/Important.
Task 4: complete (commits ce58e15..51b4fd1, review clean after 1 round)
Task 5: dispatched (BASE ac9c50b, sonnet).
Task 5: implementer DONE_WITH_CONCERNS (03459af; just check 944 passed): `wire_enum!` is #[macro_export] #[doc(hidden)] (generated code calls crate::wire_enum!); cargo warns the workspace dependency droidless-play unused until Task 10; Windows clippy blocked by ring (CI checks); architecture.md and AGENTS.md rows added. Reviewer dispatched (sonnet).
Task 5: review round 0: spec ✅, quality approved, 0 Critical/Important, 4 Minor, 3 ⚠️.
Task 5: ⚠️ resolved: the Decisions table (plan line 105) lists what `wire_enum!` makes; the query-value conversions are Task 7's (carried in its dispatch); the Windows build is PR #4's Windows leg on this push.
Carry-over to Task 6: `reveal`/`reveal_all` write `null` for `None`, so every generated `Option` field needs `skip_serializing_if` (plan line 103 says so); generated code calls `crate::wire_enum!` (`#[macro_export]`).
Task 5: minor (deferred): `Call<R>`'s derived `Debug` bound; `on_root` trims every leading slash and `new`/`upload` document the slash differently; duplicate `wire_enum!` literals only warn.
Task 5: complete (commits 03459af, review clean)
Task 6: dispatched (BASE bbba557, opus), with Task 5's carry-over (skip_serializing_if; crate::wire_enum!) and the scratchpad copy of the discovery document for reference only.
Task 6: implementer DONE_WITH_CONCERNS (53c7946; just check 978 passed; ran on the real document: 102 enums, 11 Secret fields, clippy clean; 24 bare_urls + 3 broken_intra_doc_links for Task 8 to allow): unguarded secret-named enums, colliding field names and prelude-named schemas (none in the pin); architecture.md and AGENTS.md rows. Reviewer dispatched (opus).
Task 6: review round 0: spec ✅, quality approved, 0 Critical/Important, 5 Minor, 3 ⚠️.
Task 6: ⚠️ routed: the `// @generated` header on types_rs/shapes_rs output → Task 7's `emit` (carried in its dispatch and review); the generated code compiling under clippy, rustdoc (by-name allows) and lanekeep `secret-fields` → Task 8's `just gen-api` + `just check`; secret-named parameters and parameter enums → Task 7.
Task 6: minor (deferred): secret-named enum strings become plain `Secret`; `shapes_rs` skips the `$ref`/secret checks; name collisions left to the compiler; the secret-refusal test covers only `$ref`; out-of-brief docs rows (kept).
Task 6: complete (commits 53c7946, review clean)
Task 7: dispatched (BASE b53a927, opus), with Task 6's carry-overs (emit adds the @generated header to every file; secret-named parameters and parameter enums).
Task 7: implementer DONE_WITH_CONCERNS (55c5ab1; just check 1002 passed; 149 functions for 149 methods on the real document, deterministic, clippy and lanekeep clean): repeated optional parameters as Option<Vec<T>>; a parameter enum shared within one module only; rustfmt leaves one long line; write creates a 0700 dir; Task 6's types.rs helpers made pub(crate). Reviewer dispatched (opus).
Task 7: review round 0: spec ✅, quality approved, 0 Critical/Important, 5 Minor, 4 ⚠️.
Task 7: ⚠️ resolved: a secret path segment is hidden after `tokens/` by `shown_path`/the tracer (every purchase-token path in the pin sits under `tokens/{token}`), and a `token=` query value by the tracer's secret words (trace.rs:15-33); message_test.rs:231-265 and google_test.rs:201-230 pin it.
Ruling (⚠️ 2): a method with `useMediaDownloadService: true` downloads from the `/download/` prefix of its path (`/download/androidpublisher/v3/…`), as Google's own generated clients do; the generator records the flag and `media_download()` uses that path — Task 16 (`builds download`) owns it, with the acceptance run (A-list) checking the real answer — the plain path with `alt=media` may answer JSON instead of the file.
Carry-over to Task 8: point `write` only at `crates/droidless-play/src/generated`; `write` deletes only `.rs` files that start with the `@generated` header (review Minor 5); `paging` requires `token` to be a query parameter, with the two negative cases tested (Minor 3); confirm clippy needs no allows and rustdoc needs only `bare_urls` and `broken_intra_doc_links` (⚠️ 3).
Task 7: minor (deferred): the sorted-query test cannot fail on input order; `has_metadata: true` untested; a non-UTF-8 secret is revealed lossily.
Task 7: complete (commits 55c5ab1, review clean)
Task 8: dispatched (BASE 9ff336b, opus), with Task 7's carry-overs (header-only deletion in write, paging token as query, the allows check) and E1 (check the plan's claims against the pin).
Task 8: implementer DONE_WITH_CONCERNS (7cfe678; just check 1017 passed; gen-api-check proven red on an edit). E1: 411 schemas, no cycles; 11 secret-named properties and 18 secret-named parameter uses, all strings; bundles maxSize 53687091200; Testers holds only googleGroups (email lists unsupported, per Google's own description); TrackConfig.formFactor has no TV or ANDROID_XR — the F5/F6 rulings stand; clippy needs no allows, rustdoc only bare_urls (26) and broken_intra_doc_links (3). Concerns: fixture lanekeep.json lacks the main.rs carve-outs; just pin-api fails on a fresh clone without target/; emit refuses a foreign rootUrl; main_test.rs added. Reviewer dispatched (opus, on the hand-written part).
Task 8: review round 0: spec ✅, quality approved, 0 Critical/Important, 3 Minor, 3 ⚠️.
Ruling (⚠️): the fixture lanekeep.json keeps no main.rs carve-outs — selftest.sh compares only the root config's call lists, and a carve-out naming a real crate path can never match a fixture — none. The unrequested `rootUrl` refusal, main_test.rs and the blank-line fixture stand (forced by clippy, tested). E1 facts re-checked by the reviewer with jq.
Controller fix: `just pin-api` gets `curl --create-dirs` (review Minor 1; one flag, no test can run it without the network).
Carry-over to Task 10: `previousPageToken` is generated as `Option<Secret>` because only `pagetoken`/`nextpagetoken` are public names; add `previouspagetoken` to the public names in trace.rs and lanekeep's secret-fields rule (their equality test keeps them together) and regenerate.
Task 8: minor (deferred): the foreign-rootUrl refusal's fix text should name ROOT_URL and call::ROOT.
Task 8: complete (commits 7cfe678 + the controller's pin-api fix, review clean)
Task 9: dispatched (BASE 9824ed8, sonnet).
Task 9: implementer DONE_WITH_CONCERNS (de9635b; just check 1023 passed): no red run recorded (tests and code in one pass); the workflow runs `canonical` on the live document before `drift`. Reviewer dispatched (sonnet).
Task 9: review round 0: spec ✅, quality needs fixes, 1 Important (the drift step fails open on any status other than 2), 5 Minor, 2 ⚠️.
Ruling: fix round 1 takes the Important and three Minors (a `concurrency` group so two runs cannot open two issues; revisions in backticks in the issue body; tests for `compare_files` false, the non-JSON error and `drift`'s `Done`) — the workflow is unattended and posts to GitHub — a few lines.
Ruling (TDD deviation): the round-0 code stands without a recorded red run; the fix round's tests are each shown red, by the fix or by a reverted mutation — rewriting working code to stage a red proves nothing — one task's history lacks a red step.
Task 9: minor (deferred): a nightly comment on an unchanged open issue; no detail for drift outside methods and schemas. ⚠️ the unexecuted workflow → the acceptance item A1 (run it by hand on main after the merge).
Task 9: fix round 1 dispatched (resume implementer, sonnet).
Task 9: fix round 1 re-review: all 6 items fixed, no new Critical/Important.
Task 9: complete (commits de9635b..8bab2e3, review clean after 1 round)
CI on 9824ed8 (Tasks 0–8, the generated surface included): green on every leg. Task 10: dispatched (BASE fdb0c2d, opus), with Task 8's previouspagetoken carry-over and the context.rs split.
Task 10: implementer DONE_WITH_CONCERNS (e526683..c05e0b3; just check 1052 passed): Context::play and require_app carry expect(dead_code) until Task 12; base64/tempfile dev-dependencies (approved crates); a page decode error locates the re-serialized page; --app and content type echoed as typed; the account store stays in context.rs. Reviewer dispatched (opus).
Task 10: review round 0: spec ✅, quality approved, 0 Critical/Important, 4 Minor, 2 ⚠️.
Carry-over to Task 12: remove the `expect(dead_code)` on `Context::play` and `require_app` (context/api.rs) once a command calls them; and the refusals of `--app` and of a content type (context/api.rs:126 and the octet-stream path) quote the typed value through `droidless_core::quoted`, so a " — " or a line break cannot break the error's one-dash, one-line shape (review Minor 1) — a test for each.
Carry-over to Task 20: `api --upload`'s content type is user-typed; `droidless_http::upload` already refuses CR/LF (upload.rs:86) before any send.
Task 10: minor (deferred): a page decode error locates the re-serialized page, not Google's bytes; the 2 other Minors of task-10-review.md.
Task 10: complete (commits e526683..c05e0b3, review clean)
Task 11: dispatched (BASE f1db1d9, opus).
Task 11: implementer DONE_WITH_CONCERNS (0b870ac; just check 1067 passed): any non-2xx read-back (5xx/429 too) reports 'closed by another change'; fixes read Google's text from api_error's message; Play::read does not read back. Reviewer dispatched (opus).
Task 11: review round 0: spec ✅, quality needs fixes, 2 Important (both plan-mandated), 6 Minor, 2 ⚠️.
Ruling (I1): the read-back counts the edit as closed only on 400, 404 or 410; any other failure of the read-back returns the original error unchanged; the plan's Decisions row is amended from "non-2xx" — a quota or outage answer must not be reported as another change — if Google answers a closed edit with another status, the user sees the original error (no worse than before), and the acceptance run records the real status.
Ruling (I2): a commit that failed without a status from Google (network failure after sending, or a 2xx that does not decode) is not read back; it fails `[account]` exit 20 with "the commit's outcome is unknown — check the app in Play Console before running the command again" — POST is not retried, so the edit may well be committed, and "run it again" invites a duplicate — one more message variant.
Ruling: `Play::read` does not read back (the brief names `change` only) — a read changes nothing, so "closed by another change" adds nothing there — none.
Task 11: minor (deferred): the 6 Minors of task-11-review.md (the Google-text parser could live beside `api_error`).
Carry-over to Tasks 12–21 reviews: each command's recorded calls show no write inside its closure under --dry-run.
Carry-over to Task 22 (acceptance): the status Google answers `edits.get` for a closed or expired edit; the wording the two commit fixes match.
Task 11: fix round 1 dispatched (resume implementer, opus).
Task 11: fix round 1 re-review: I1 and I2 fixed, no new Critical/Important; a token failure before the commit is sent reads "outcome unknown" (cautious, accepted).
Task 11: complete (commits 0b870ac..79869b1, review clean after 1 round)
Task 12: dispatched (BASE 2480c76, opus), with Task 10's carry-overs (remove the dead_code expects; quoted refusals) and Task 11's dry-run check.
Task 12: implementer DONE (e71ba72..b9e3a4d; just check 1088 passed): Task 10's carry-overs done; dry-run sends only the edit insert, a details GET and the delete. Reviewer dispatched (sonnet).
Task 12: review round 0: spec ✅, quality approved, 0 Critical/Important, 5 Minor, 3 ⚠️.
Task 12: ⚠️ resolved: the edit is deleted when the closure errors (Task 11's review checked every path); `committed` is `None` on `Discard` (tested); `displayName: null` follows Task 10's generated types (the list test pins the shape).
Ruling: `Ui` makes human text safe for a terminal — `result`'s human text, `message` and `line` replace C0 and C1 control characters other than newline and tab (ESC included) with U+FFFD; `--json` is unchanged (serde escapes them) — Google's text (names, reviews, error messages) reaches the terminal from Task 12 on, and reviews (Task 19) are written by strangers — a control character in a name shows as a replacement mark. Done in Task 13 as its own commit (`fix(core): keep control characters out of the terminal`), with tests in output_test.rs.
Task 12: minor (deferred): no test of a two-field PATCH or of clap refusing a bad --if-in-review; per-site MAX_SHOWN/MAX_CONTENT_TYPE constants.
Task 12: complete (commits e71ba72..b9e3a4d, review clean)
Task 13: dispatched (BASE 747cbdf, sonnet), with the Ui control-character ruling as its first commit.
Task 13: implementer DONE_WITH_CONCERNS (37e0bca, 2e62d39; just check 1106 passed): tracks tests and code written together (no red run; the control-character fix has one); an unknown prefix (phone:) refused [usage]; Messages::line strips control characters for message and error too; prompt/text/bytes unchanged. Reviewer dispatched (sonnet).
Task 13: review round 0: spec ✅, quality needs fixes, 1 Important (the unknown-prefix refusal quotes with {:?}, not `quoted`), 6 Minor, 4 ⚠️.
Task 13: ⚠️ resolved: errors print through `Messages::line` (`Ui::error`, output.rs:218); `Ui::text` carries clap's help and version (app.rs:48) and `api`'s raw answer (api.rs:109), which stays raw like curl's; the pin lists no TV/ANDROID_XR form factor (Task 8, E1).
Ruling: fix round 1 takes I1, review Minor 3 (`Messages::prompt` also replaces control characters: a confirmation names Google-sourced things) and Minor 4 (a CR followed by LF is kept as a line end; a lone CR is still replaced, since it can overwrite a line) — the terminal-safety ruling covers every human path — a few lines.
Ruling (TDD): as for Task 9, the tracks code stands without a recorded red run; the fix round's tests are each shown red — none.
Task 13: fix round 1 dispatched (resume implementer, sonnet).
Task 13: fix round 1 re-review: all 3 fixed, no new Critical/Important.
Task 13: complete (commits 37e0bca..defbc4a, review clean after 1 round)
Task 14: dispatched (BASE fe49401, sonnet), with an explicit red-first instruction and the quoted rule for echoed values.
Task 14: implementer DONE_WITH_CONCERNS (6a1f5f1; just check 1118 passed; red on stubs, 7 assertion failures): address with elided lifetimes (clippy); an extra decline test. Reviewer dispatched (sonnet).
Task 14: review — spec ✅, quality approved, 0 C / 0 I / 4 M, 2 ⚠️.
Task 14: ⚠️ testers.patch with `{"googleGroups": []}` may not clear the last group (proto3 reads an empty list as unset under PATCH) — confirmed as a real gap; the pin has `testers.update` (PUT), which replaces the whole resource. Enters fix round 1.
Task 14: ⚠️ raw `--track` in the confirm question — not a gap: `testers::get(…)?` checks the segment before any send, and `Messages::prompt` strips controls.
Task 14: minor (deferred): remove dry-run and decline tests assert only "no PATCH", not the full call list.
Task 14: minor (deferred): no test for `add --dry-run`, for `remove` with nothing to remove, or for an invalid `--track`.
Task 14: minor (deferred): on decline/dry run, `googleGroups` in remove's JSON is the would-be list (`committed: false`) — document in Task 22.
Task 14: minor (dropped): skipped-group messages inside the closure print twice on a retry — edit.rs never retries the closure.
Task 14: fix round 1/5 (2 addressed, 0 open — testers write is now PUT `testers.update`; dry-run/decline tests assert the full call list; commits 6a1f5f1..9fa96fc).
Task 14: Ruling: the tests renamed from the brief's "patches" names to "replaces" stand — the verb changed with the fix — none.
Task 14: minor (deferred): PUT replaces the whole Testers resource, so a field Play adds later would be dropped; only `googleGroups` exists in the pin.
Task 14: complete (commits cd833b0..9fa96fc, review clean)
Task 15: implementer dispatched (sonnet; BASE 356975d).
Task 15: implementer DONE_WITH_CONCERNS (15118e6; 8 builds tests + 2 refused_status tests, just check 1129 passed; red shown twice). Added public `refused_status` in droidless-play edit.rs.
Task 15: Ruling: `show` reads a 404 from generatedapks.list as no generated APKs when the bundle or APK exists — a build still processing, or an APK-only build, must still show — if wrong, `show` hides a real refusal as an empty list.
Task 15: reviewer dispatched (sonnet).
Task 15: review — spec ✅, quality approved, 0 C / 0 I / 5 M, 1 ⚠️.
Task 15: ⚠️ whether real Play answers generatedapks.list with 404 while a bundle is processing — carried to Task 22's acceptance list.
Task 15: minor (deferred): the APK sha-line logic is duplicated in `list` and `document`.
Task 15: minor (deferred): the new args structs in cli.rs sit after `mod tests`.
Task 15: minor (deferred): no test feeds an unparsable `--timeout`.
Task 15: minor (deferred): `read` rebinds `(mut bundles, mut apks)`.
Task 15: minor (deferred): a mistyped version code makes `wait` poll to the timeout (the brief's 404 rule).
Task 15: complete (commits 356975d..15118e6, review clean)
Task 16: implementer dispatched (sonnet). Carries the useMediaDownloadService ruling (`/download/` prefix).
Task 16: implementer DONE_WITH_CONCERNS (2b91cd3 generator `/download/` path via `Call::download_service`; 911af1f commands; 18 builds tests, 141 play/play-gen tests, gen-api-check clean, just check green). Concerns: symbols JSON `type` is the CLI value; `out`/`file` are the typed paths; two tests went green on first run.
Task 16: reviewer dispatched (sonnet).
Task 16: review — spec ✅, quality approved, 0 C / 0 I / 4 M, 4 ⚠️ (controller checked: `fs::exists` uses `symlink_metadata`; `CommitArgs::options` always commits; the rest below).
Task 16: minor (deferred): `fs::open(..).len()` for a size — confirm it reads metadata only.
Task 16: minor (deferred): the symbols type mapping falls through to Proguard for anything but `native-code` (clap limits the values).
Task 16: minor (deferred): a run whose commit has no `committed` reads "Would upload" — say "outcome unknown" instead.
Task 16: minor (deferred): the leftover-file test only looks for names containing "apk".
Task 16: minor (deferred): `--out` is checked then the download renames over it — a file appearing in between is replaced (Task 10's `Play::download`).
Task 16: complete (commits c2d8998..911af1f, review clean)
Task 17: implementer dispatched (sonnet).
Task 17: implementer DONE (3743512; 14 users tests, red shown; just check green). Reviewer dispatched (sonnet).
Task 17: review — spec ✅, quality approved, 0 C / 0 I / 6 M, 4 ⚠️ (controller checked: `users --help` lists the permissions; the rest are pinned by tests or go to acceptance).
Task 17: minor (deferred): `update` compares expiry as strings — an equal time formatted differently by Google sends a no-op PATCH (acceptance: the format Google returns).
Task 17: minor (deferred): missing `update` tests — `--yes`, decline, `--dry-run`, expiry-only mask, both fields.
Task 17: minor (deferred): one test covers three usage errors, two asserting only the exit code.
Task 17: minor (deferred): the permission list shows on `users --help` only, not on `invite`/`update`.
Task 17: minor (deferred): `--permission` help should say it replaces the current set.
Task 17: complete (commits 456757c..3743512, review clean)
Task 18: Ruling: grants' permission refusal names `droidless users grants --help`, whose help lists the app-level values; `permissions` may take the help command as a parameter — the users list is the wrong list for grants — a changed Task 17 signature.
Task 18: implementer dispatched (sonnet).
Task 18: implementer DONE_WITH_CONCERNS (ec26cfe; 26 users tests, just check 1167). Concerns: remove JSON has no appLevelPermissions; grants matched by packageName. Reviewer dispatched (sonnet).
Task 18: review — spec ✅, quality approved, 0 C / 0 I / 5 M, 2 ⚠️ (controller checked: `require_app` admits only `is_package` names — letters, digits, `_`, dots — and the generated `grants::{patch,delete}` check the name through `reserved`; not gaps).
Task 18: minor (deferred): `set` and `remove` JSON shapes differ (remove has no appLevelPermissions).
Task 18: minor (deferred): human messages print typed values unquoted.
Task 18: minor (deferred): a draft app's grant (empty packageName) is never matched.
Task 18: minor (deferred): `remove` builds the delete call before checking a grant exists.
Task 18: minor (deferred): declined paths and add-only `set` are untested.
Task 18: complete (commits 786870c..ec26cfe, review clean)
Task 19: implementer dispatched (sonnet).
Task 19: implementer DONE_WITH_CONCERNS (170a295; 14 reviews tests, red 0/14 on stubs; just check green). Command-level review-ID check added (generated segment encodes '/'). Reviewer dispatched (sonnet).
Task 19: review — spec ✅, quality approved, 0 C / 0 I / 6 M (in task-19-review.md), 3 ⚠️ (controller checked: a decline exits 0 with nothing sent in testers/users too — consistent; the generated segment's behaviour is pinned by call_test.rs).
Task 19: minor (deferred, final review): `without_controls` keeps Unicode format characters (bidi overrides such as U+202E are `Cf`, not `is_control`), so Google-supplied text can reorder what a terminal shows — a core output.rs change for all commands.
Task 19: minor (deferred): the 6 minors of task-19-review.md.
Task 19: complete (commits 4f2fc09..170a295, review clean)
Task 20: implementer dispatched (sonnet). Carries: `--content-type` is user-typed; upload already refuses CR/LF in it — test it from `api`.
Task 20: implementer DONE_WITH_CONCERNS (8d76fc2; api 43, +test-endpoint 45, just check green; red shown, binary test red by stash). Unreachable upload-specific paginate refusal (GET-only check comes first). Reviewer dispatched (sonnet).
Task 20: review — spec ✅, quality approved, 0 C / 0 I / 5 M, 3 ⚠️ (controller checked: the dry-run label's `> SIMPLE_LIMIT` matches upload.rs's `<= SIMPLE_LIMIT` for one request; `verify_upload` returns Ok without a string `sha256`).
Task 20: minor (deferred): `--upload --paginate` on POST hits the GET-only check first, whose fix says "use GET" — wrong advice; the upload-specific refusal is dead code.
Task 20: minor (deferred): the dry-run protocol label is re-derived in api.rs rather than shared with `upload`.
Task 20: minor (deferred): the binary test checks `U1` in stderr only; no test refuses `--resumable` without `--upload`; one doc comment wrapped badly.
Task 20: complete (commits c414789..8d76fc2, review clean)
Task 21: implementer dispatched (sonnet).
Task 21: implementer DONE_WITH_CONCERNS (e398ee6; shape 6, live_check 5, just check green; red shown). generatedapks.list runs after the edit is deleted; Edit::call_value added; map paths a{}.b. Reviewer dispatched (sonnet).
Task 21: review — spec ✅, quality approved, 0 C / 0 I / 5 M, 3 ⚠️ (controller checked: SHAPES keys are wire names, e.g. Track's `releases`; token skipping is Home's documented behaviour; `apps.search` through typed `search_apps` is as the brief asks).
Task 21: minor (deferred): when the bundles read fails or the edit never opens, the generatedapks check reports ok with "no bundle" (the run still fails overall).
Task 21: minor (deferred): a failed edit delete marks all five edit checks failed, losing their findings; a deserialization message is overwritten by the unknown-fields one.
Task 21: minor (deferred): no tests for a non-deserializing answer, `unknown_fields` on wrong JSON types, or missing `--app`/`--developer`.
Task 21: complete (commits 3ba6ced..e398ee6, review clean)
Task 22: implementer dispatched (sonnet), with the acceptance carry-overs.
Task 22: implementer DONE_WITH_CONCERNS (5caac89; just check green, 153 links). Code-vs-brief differences recorded in task-22-report.md. Reviewer dispatched (sonnet).
Task 22: review — spec ✅, needs fixes, 0 C / 1 I / 3 M, 4 ⚠️ (controller checked: `--resumable` has `requires = "upload"`; Task 16's tests pin the `/download/` URL; the rest are pinned by the commands' tests).
Task 22: Ruling: M1 (apps.md says `changes` is empty under --dry-run; it lists the planned changes) joins fix round 1 — a doc that states wrong behaviour is the same class as I1 — one more line in the fix.
Task 22: minor (deferred): AGENTS.md's new rows overlap two existing ones; empty-state lines undocumented.
Task 22: fix round 1/5 (2 addressed, 0 open — grants examples use app-level CAN_VIEW_FINANCIAL_DATA; apps.md dry-run note; commits 5caac89..144b6b9).
Task 22: complete (commits c5da0fe..144b6b9, review clean)
All tasks complete. Final whole-branch review dispatched (opus), report to docs/superpowers/ledgers/m3-play-api-final-review.md.
Final review: ready with fixes — 0 C / 0 I / 11 M (m3-play-api-final-review.md). Gate green in a worktree (1200 passed). M1–M8 before merge; M9 bidi → M4, M10 builds wait on a mistyped code → M5, M11 nightly drift comment → M4.
Final review: fix wave dispatched (opus), one subagent, M1–M8.
Final review: fix wave DONE_WITH_CONCERNS (60f6413..a02fed2, 9 commits; just check 1207 passed, gen-api-check clean). Scoped re-review dispatched (sonnet).
Final review: re-review — M1–M8 ADDRESSED, no new Critical/Important (final-rereview.md, workspace). Choices (a) reply `result` = Google's inner result, (b) every 5xx commit = outcome unknown, (c) `users remove` sends the typed address, (d) program.md link — all judged acceptable.
Final review: Ruling: `users remove` keeps the typed address (it never reads the list); the capitals question goes to acceptance A10 — Google may compare paths with case — a 404 on a differently cased address until M4 reads the list first.
Final review: minor (deferred, M4): new `# Errors` doc lines in testers.rs run past 100 columns; reviews.md should say the reply's `result` drops any top-level key Google adds.
Final review: complete. M3 ready to merge once CI is green.
