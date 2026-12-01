# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m4-listing.md

Branch `m4/listing` from 639d0e0 (main after M3 #4). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
Plan written by an opus subagent (17 tasks, 0–16; rulings D1–D29 in its Decisions table).
Pre-flight dispatched (opus) → ledgers/m4-listing-preflight.md.
Pre-flight (opus): 24 conflicts F1–F24, 5 defects D1–D5, 12 code mismatches S1–S12, 5 notes N1–N5, 6 environment items E1–E6; none blocking once ruled (ledgers/m4-listing-preflight.md).
Ruling: adopt every ruling the pre-flight proposes (F1–F24, D1–D5, S1–S12, N1–N5), applied into the plan text before Task 0 so each brief carries them — the scan read the code at HEAD and each ruling is the smallest change that makes its task pass `just check` or keep a spec rule — cost: a ruling that turns out wrong surfaces in that task's review.
Ruling: the spec narrowings (F15 data-safety pull as a [web] step with a lock file, F16 groups four at a time, F17 no rate limiter, F18 products/subscriptions in M9, F19 `--config` refused by store commands until M8, F20 pull removes a leftover `.partial` itself) are recorded in the plan's Decisions and in docs at Task 16 — each is forced by the API or a later milestone — cost: the spec reads wider than M4 until those milestones.
Plan amendment dispatched (sonnet).
Plan amended with every pre-flight ruling (d74ab8a).
Draft PR #5 opened. Task 0: implementer dispatched (sonnet; BASE 8c8bbec).
Task 0: implementer DONE (78d6c1c..0729d67, 5 commits; just check 1211 passed; red shown for 0.1/0.3/0.4). Reviewer dispatched (sonnet).
Task 0: review — spec ✅, approved, 0 C / 0 I / 5 M (task-0-review.md), 2 ⚠️ (messages and questions go to stderr in every mode, so stripping there is right; just check from the report).
Task 0: minor (deferred → Task 16 docs): `users remove`'s doc comment and docs/users.md say nothing is sent under --dry-run/decline, but the list GET is; its `# Errors` misses a failed list read.
Task 0: minor (deferred): no test for the no-access human message, no-access under --dry-run, or --no-input with a found user; `users::delete(..)?` used only to validate the address.
Task 0: minor (deferred): a hand-written comment on the drift issue makes the next run post a duplicate (by design).
Task 0: complete (commits cc302c2..0729d67, review clean)
Task 1: implementer dispatched (sonnet).
Task 1: implementer DONE (00020a4; core 149 passed, just check green; red = compile). Reviewer dispatched (sonnet).
Task 1: review — spec ✅, approved, 0 C / 1 I / 6 M, 2 ⚠️. I1: `create_file` duplicates `write_new_private`'s create-new path. ⚠️ confirmed as a gap: `walk` follows a symlinked root (`play/` itself). Both enter fix round 1.
Task 1: minor (deferred): `rename` checks then renames — a target appearing in between is replaced on unix (fixing needs renameat2/`unsafe`, droidless-sys).
Task 1: minor (deferred, acceptance/M10): Windows junctions under `is_symlink`, and rename onto an existing directory, are reasoned from std, not run.
Task 1: fix round 1/5 (2 addressed, 0 open — one create-new path for create_file and write_new_private; walk refuses a linked root; commits 00020a4..e948fdf).
Task 1: minor (deferred): two tests in fs_test.rs still named `write_new_with_*` after the helper was removed.
Task 1: complete (commits 3fd80ff..e948fdf, review clean)
Task 2: implementer dispatched (sonnet).
Task 2: implementer DONE_WITH_CONCERNS (06b5a0a; just check green; red shown). Token refused in ApiClient::exchange for image hosts; Play.client pub(crate). Reviewer dispatched (opus — token safety).
Task 2: review (opus) — spec ❌ (Minor: two transport errors quote the image path), quality approved; no Google token can reach an image host. 0 C / 0 I / 4 M, 3 ⚠️.
Task 2: Ruling: M1 (no bearer guard at the transport; the GitHub request token could reach `*.bc.googleusercontent.com`, third-party servers; stale comment at external_account.rs:244) enters fix round 1 with the spec item and M3 (live-check skip text when details failed) — a token leak path is worth closing now though its holder already has the token — cost: one round.
Task 2: minor (deferred): `live_check_reads_the_listings_and_the_default_icon_when_asked` repeats an existing test's assertions.
Task 2: ⚠️ → Task 16 docs: docs/security.md:207-220 (host list) and docs/credentials.md:298-299 are out of date with image hosts. D4 `=s0` and sha256 equality stay with acceptance B3/B4.
Task 2: fix round 1/5 (3 addressed, 0 open — transport refuses a bearer to an image host; github() checks its host; image paths out of errors; live-check skip text; commits 06b5a0a..1218287).
Task 2: minor (deferred): `Hosts::check` is still `pub` — `pub(crate)` would stop a future caller skipping the bearer guard.
Task 2: complete (commits c159297..1218287, review clean)
Task 3: implementer dispatched (sonnet).
Task 3: implementer DONE_WITH_CONCERNS (936250b; manifest 18, just check green; red = compile). Factored public droidless_core::parse_yaml from UserConfig::parse. Reviewer dispatched (sonnet).
Task 3: review — spec ✅, approved, 0 C / 0 I / 6 M, ⚠️ empty or comment-only droidless.yml/app.yml untested → carried into Task 4's dispatch (a test each, fix if red).
Task 3: minor (deferred): serde type errors echo the offending value (inherited from the user config); `build: [1]` gives the untagged-enum message; `Default` only on ProjectFile; no quoted `build: "42"` case.
Task 3: minor (deferred → Task 16 docs): architecture.md says droidless-manifest is "not yet"; AGENTS.md has no row for it.
Task 3: complete (commits bfd9b8e..936250b, review clean)
Task 4: implementer dispatched (sonnet), with the empty-file tests.
Task 4: implementer DONE_WITH_CONCERNS (505b1e7; manifest 49, just check green; red 29 on todo! stubs; carried empty-file tests green on first run). Reviewer dispatched (sonnet).
Task 4: review — spec ✅, approved, 0 C / 0 I / 8 M (task-4-review.md); image_info never panics or loops (all get/checked arithmetic).
Task 4: minor (deferred): `load` reads every screenshot file whole — a stray huge file is read and hashed in full (stream the hash, keep a header prefix).
Task 4: minor (deferred): image_info tests miss DHT/C8/CC before SOF, a marker length below 2, tRNS after IDAT; lock files fail on a BOM; an empty directory where media.lock/data-safety.csv/a release-notes file is expected goes unnoticed.
Task 4: Ruling: Task 5's validator also errors on two files for one single image (`icon.png` and `icon.jpg`), and says "is not a PNG or JPEG image this tool can read" without blaming the extension for a zero-dimension image — load keeps both, so validate is the only place to catch it — cost: one more rule and test in Task 5.
Task 4: complete (commits 0bc3a81..505b1e7, review clean)
Task 5: implementer dispatched (sonnet), with the duplicate-single-image rule.
Task 5: implementer DONE (b959343; manifest 78, just check 1323; red on stubs). Reviewer dispatched (sonnet).
Task 5: review — spec ✅, approved, 0 C / 0 I / 7 M (task-5-review.md).
Task 5: minor (deferred): `shown()` falls back to an absolute path when `strip_prefix` fails (looks unreachable); CSV "row n" counts records, not lines, and findings are uncapped; the CSV reader is lenient on `a, "b,c"` and `"a"b`.
Task 5: minor (deferred): "holds two" is wrong for three files; `image_findings`' `_` arm applies screenshot rules to any new `ImageKind`; `https://youtube.com:443/` and `HTTPS://` draw a false video warning.
Task 5: minor (deferred): no tests for a BOM CSV, YouTube lookalike hosts, locale shapes, the feature graphic, TV banner, JPEG icon and size warnings.
Task 5: complete (commits c2b8bbc..b959343, review clean)
Task 6: implementer dispatched (sonnet).
Task 6: implementer DONE_WITH_CONCERNS (2882b2e; store 18, just check green; red on an empty render). Reviewer dispatched (sonnet).
Task 6: Ruling: `Step` takes a plain `#[expect(dead_code)]` instead of the brief's `cfg_attr(not(test), …)` — its fields are unread in the test build too, so the brief's form fails clippy `--all-targets` — cost: Task 9 removes the attribute when it reads `Step`, as it would have anyway.
Task 6: Ruling: droidless-store does not yet depend on droidless-core, and the "unused workspace dependency droidless-store" warning stands until Task 9 — `cargo machete` refuses unused dependencies — cost: none.
Task 6: review — spec ✅, approved, 0 C / 0 I / 5 M (task-6-review.md); both rulings held on the merits.
Task 6: minor (deferred): render tells a hash from text only by the `sha256:` prefix (a text starting so would be shortened); the guard at render.rs:444 is a no-op; no test renders a shrinking position (`3: sha256 cc -> (none)`); `in_edit()` tests `!= DataSafety` instead of matching the three edit parts.
Task 6: minor (→ Task 8 dispatch): `deletions()` counts a Delete change carrying media positions as 1 — Task 8 settles what a deleted media group's `fields` hold and makes the count one per dropped position (D9, F6).
Task 6: complete (commits 7fc2d2f..2882b2e, review clean)
Task 7: implementer dispatched (sonnet).
Task 7: implementer DONE_WITH_CONCERNS (f171e5b; store 31, just check green; red = compile). Reviewer dispatched (sonnet).
Task 7: Ruling: a new locale whose files are all empty plans no listing — the brief plans differences only, and an empty listing on Play adds nothing — cost: a user who wants an empty locale created gets none; validate's required-title rule should already stop it.
Task 7: review — spec ✅, approved, 0 C / 0 I / 6 M (task-7-review.md). ⚠️ checked: tree.rs:66 normalises local text on load; validate.rs:223 errors on an empty title.txt, but a new locale with no title.txt at all (only other text files) passes validate — empty ones plan nothing, non-empty ones plan a Create Google will refuse for a missing title.
Task 7: minor (deferred → final review): validate does not require title.txt for a locale Play does not have yet.
Task 7: minor (deferred): details slots matched by field-name string with `_` falling to contactPhone; the `image_locales: Some(..)` filter untested; the web-part test covers only `settings`; equal fields re-set in a put body (D21, as specified).
Task 7: complete (commits d991d10..f171e5b, review clean)
Task 8: implementer dispatched (sonnet), with the deletions() count from Task 6's review.
Task 8: implementer DONE_WITH_CONCERNS (29e992a; store 44, just check green; red on deletions 2≠4). deletions() now counts each media field with `to: None`. Reviewer dispatched (sonnet).
Task 8: → Task 9 dispatch: a locale missing from `remote.images` plans as "Play has none", so push must read images for every local locale.
Task 8: review — spec ✅, approved, 0 C / 0 I / 5 M (task-8-review.md); deletions() settled (one per dropped position); the three readings accepted.
Task 8: minor (deferred): enum Media doc says `None` for `Same`; build.rs module doc still says "text, details and the web parts"; the two "sends nothing" tests assert only package_name; no tests pin a hash-less remote-only prune or a locale absent from remote.images; a hand-built Media Delete with empty fields counts 0.
Task 8: ⚠️ → Task 9 dispatch: read images for every local locale and every locale Play has (remote-only media); Play's sha256 is compared to local lowercase hex by exact equality — lowercase it on read (acceptance B3/B4 confirms the format).
Task 8: complete (commits c6aca19..29e992a, review clean)
Task 9: implementer dispatched (sonnet).
Task 9: implementer DONE (b28e617; store 64, just check green). Reviewer dispatched (opus — the write path to Play).
Task 9: review (opus) — spec ✅, approved, 0 C / 0 I / 7 M (task-9-review.md); both Task 8 carries hold (read with None, sha256 lowercased on read and on upload); retry never repeats a POST, so no duplicate upload.
Task 9: Ruling: images of a locale only Play has stay unplanned — Task 8's brief says they "are covered by that locale" (the Text part reports it and, under --prune, deletes the listing); under `--only media` they are left alone, as nothing unasked is deleted — cost: `--only media --prune` leaves a Play-only locale's images; the final review can widen it.
Task 9: minor (deferred): push reads images of Play-only locales it never plans (8 reads each) — read only local locales Play has.
Task 9: minor (deferred → final review): the decline test has no data-safety.csv, so dropping `!outcome.declined` (push.rs:344) fails nothing; the no-lock-on-failed-upload test is vacuous (use two files); no `workers: 2` push test; loose step-order and image-read filter assertions.
Task 9: minor (deferred → final review): an error after the commit (media.lock write, push.rs:336) does not say the listing was committed and skips data safety silently; the data-safety wrapper says "fix play/data-safety.csv" for a lock-write failure and a non-UTF-8 CSV (should be [config], exit 10).
Task 9: minor (deferred): push's doc comment says data safety before the locks (code writes media.lock first — better); the lock is written only when media is asked.
Task 9: complete (commits 23234db..b28e617, review clean)
Task 10: implementer dispatched (sonnet).
Task 10: implementer DONE_WITH_CONCERNS (b89af56; pull 10, just check green). No red run recorded — implementer resumed to show the tests fail against a stub and to strengthen any that pass. `Target` holds more than the brief (unasked-part files, each image's dir/kind/position) for Task 11; an empty detail from Play counts as absent.
Task 10: red after the fact — all 10 pull_plan tests fail against an empty-plan stub; none strengthened. Reviewer dispatched (sonnet).
Task 10: review — spec ❌, needs fixes, 0 C / 2 I / 7 M (task-10-review.md): package written into an old app.yml without one; Target and Task 11 both copy unasked-part files (create_file twice fails).
Task 10: Ruling: `Target` stays complete (it carries unasked-part files, needed for the restricted-locale case); Task 11 copies only old files with `owner == None` — one writer per path — cost: Task 11's brief text changes in one line.
Task 10: → Task 11 dispatch: a skipped image leaves a gap in positions, so files are named by `position`, not by index.
Task 10: fix round 1 dispatched (resume): package only without an old app.yml; an all-skipped group with no local files is an Update (brief), not a Create.
Task 10: minor (deferred): no tests for Delete items (text, group, old-only locale), equal group carried without a lock, equal app.yml carried, unasked text/app carried, the restricted-locale carry, an empty detail dropping its key; lock retention scans all old images (O(n²) — record the hash in ImageSource::Carry); `file_name` returns "" for a path without one; `Part::Media.as_str().to_string()` repeated.
Task 10: fix round 1/5 (2 addressed, 0 open — package only without an old app.yml; an all-skipped group (no fetchable address) with no local files is an Update; commits b89af56..2b0be46).
Task 10: complete (commits a4fd060..2b0be46, review clean)
Task 11: implementer dispatched (sonnet), with the owner == None copy ruling and position naming.
Task 11: implementer DONE_WITH_CONCERNS (af7850a; store 94, just check green; red = compile). Made droidless-manifest's `sha256_hex` public instead of adding sha2 to the store; the unchanged-image test asks text+media (eight image lists, no image host) instead of the brief's "two GETs". Reviewer dispatched (opus — it replaces the user's play/ tree).
Task 11: review (opus) — spec ✅, approved, 0 C / 0 I / 6 M (task-11-review.md); both rulings pinned; data-loss paths checked against owner/classify/load, fs::walk, rename/remove_tree/create_file.
Task 11: ⚠️ → Task 16 docs: docs/listing.md says empty directories and file modes are not carried by a pull (pre-flight S7).
Task 11: minor (deferred → final review): removing the old tree after a successful swap fails the pull without saying play/ already holds the new tree and naming the `.old` left; two pulls at once in one project can delete each other's `.partial` (D18 assumes one pull; a lock file would close it).
Task 11: minor (deferred): the unchanged-image test stops at the early return (title unchanged too) and asserts only `sent.len() >= 3`; the warning names `listings/<l>/<type>` (not a real path, per the brief's wording) and `locale_of` splits a string; stale `Ok(None)` doc in swap.rs; no test for a `.partial` while play/ is absent.
Task 11: complete (commits 50b1251..af7850a, review clean)
Task 12: implementer dispatched (sonnet).
Task 12: implementer DONE (2a846d3; cli 366, just check green; red 9/9 on a stub handler). `listing_app` carries expect(dead_code) until Task 13. Reviewer dispatched (sonnet).
Task 12: Ruling: warnings alone still print "play/ is valid." after them — valid means no errors, as exit 20 is only for errors — cost: one line of wording in Task 16's docs.
Task 12: review — spec ✅, approved, 0 C / 0 I / 6 M (task-12-review.md); `global.config` is the overlay option, so require_no_overlay refuses the right thing.
Task 12: minor (deferred): the `--only nothing` test checks an error prefix and not empty stdout; `project_global` duplicates Home::project's writer; a bad `--only` reports a missing play/ first (brief's order); no test for a malformed app.yml when droidless.yml names the package.
Task 12: complete (commits fa9dce0..2a846d3, review clean)
Task 13: implementer dispatched (sonnet).
Task 13: implementer DONE (a8a930d; store_ 65, just check green; red 10/10 on an unknown subcommand). Reviewer dispatched (opus — the approval of deletions on the real account).
Task 13: review (opus) — spec ✅, approved, 0 C / 0 I / 6 M (task-13-review.md); no deletion without approval, no write under dry run (checked against push.rs).
Task 13: ⚠️ checked: a dry run opens an edit, reads and deletes it — intended, the plan is made inside an edit (D-plan in Task 9's brief); nothing is written.
Task 13: minor (deferred → final review): with nothing to change, the human output prints only "Nothing to send." and hides remoteOnly and notChecked (render the plan instead); validation warnings are messages only, not in the JSON `warnings`.
Task 13: minor (deferred): no tests for the data-safety-only result (`--only data-safety`), a "n" answer's "Sent nothing.", a warning letting the push go on, or the dry run's human text; long lines and rebuilt PNG files in store_test.rs:560.
Task 13: complete (commits c763559..a8a930d, review clean)
Task 14: implementer dispatched (sonnet).
Task 14: implementer DONE (aa86cf3; 5 store_pull tests, just check green; red 4/5 on an unknown subcommand, the no-app test green first — it guards the app lookup only). Reviewer dispatched (sonnet).
Task 14: review — spec ✅, approved, 0 C / 0 I / 6 M (task-14-review.md); no local file replaced without approval (pull.rs:511-520), a dry run returns before any write.
Task 14: minor (deferred → final review): `--yes` replacing a differing title.txt and an "n" answer ("Changed nothing.") are tested nowhere, in pull or push; `declined` is not in pull's JSON.
Task 14: minor (deferred): the no-app test checks no message (any usage error passes); the dry-run test checks only title.txt and runs without --no-input; the round trip's negative check misses PATCH and DELETE; the dry-run text does not say lost files would be asked about.
Task 14: complete (commits ae7fa10..aa86cf3, review clean)
Task 15: implementer dispatched (sonnet).
Task 15: implementer DONE_WITH_CONCERNS (8da88b6; 9 data-safety tests incl. a 1 MiB one beyond the brief, just check green; red 8/8 on an unknown subcommand). push.rs left alone; a non-UTF-8 CSV is `[listing]` exit 20 here (validate catches it first); a lock-write failure after Google accepted the form shows the plain fs error. Reviewer dispatched (sonnet).
Task 15: review — spec ✅, approved, 0 C / 0 I / 5 M (task-15-review.md). ⚠️ registry exhaustiveness: registry_test runs in `just check` (green).
Task 15: minor (deferred → final review): send_data_safety's lock write after Google accepted the form fails as a bare fs error (exit 10, no JSON) — wrap it "Google accepted the form, but the lock could not be written" (with Task 9's two wrapper minors).
Task 15: minor (deferred): no tests for a non-UTF-8 CSV through pull, an invalid CSV through push, `changed: false` on equal bytes, pull under --dry-run, the 1 MiB boundary; a second unreachable `let Some(dir)` in store.rs:246.
Task 15: complete (commits 8a061e0..8da88b6, review clean)
Task 16: implementer dispatched (sonnet), with the docs items routed to it.
Task 16: implementer DONE_WITH_CONCERNS (db0172c; just check green, 1456 tests; gen-api-check confirmed by the controller). listing.md's `.old` advice (rename it back to play) is inferred from swap.rs's rename order; doc examples not run against a real command. Reviewer dispatched (sonnet).
Task 16: review — spec ❌, needs fixes, 0 C / 2 I / 6 M (task-16-review.md): listing.md's leftover advice covers one of three cases; program.md's M4 row unchanged.
Task 16: Ruling: program.md's M4 row stays "in progress" until the merge, when the controller sets it like M3's ("merged …; its acceptance run waits on the owner") — the row must say what is true on main — cost: none.
Task 16: Ruling: the review's factual minors (users.md "sent", pull and data-safety.lock, the 1 MiB exit code, two missing exit rows, the dry-run texts) go into fix round 1 — a docs task's minors are wrong statements to the reader — cost: one more doc commit.
Task 16: fix round 1 dispatched (resume).
Task 16: fix round 1/5 (6 addressed, 0 open — the three leftover cases; users.md "deleted"; pull keeps data-safety.lock; 1 MiB is [usage] 64; exit rows for data-safety push; pull dry-run texts; commits db0172c..285e1c9).
Task 16: minor (deferred): send_data_safety's non-UTF-8 [config] branch (push.rs:280) cannot be reached from the CLI — validate catches it first; listing.md:205-207 has one overlong line.
Task 16: complete (commits a9a686b..285e1c9, review clean)
Final review: dispatched (opus), whole branch 639d0e0..HEAD, writing ledgers/m4-listing-final-review.md.
Final review (opus): ready with fixes — 0 C / 0 I / 11 M ([review](m4-listing-final-review.md)); M1–M9 and M11 in one fix wave, M10 (sequential image reads, 8 per locale) deferred to M5; deferred minors: 8 fix now, 5 later milestone, 21 fine.
Final review: Ruling: M10 waits for M5 — reads are correct, only slow, and M5's release commands are the next to read images — cost: a push on an app with many languages waits on hundreds of sequential reads until then.
Fix wave: dispatched (sonnet), all ten findings in one dispatch.
Fix wave: DONE_WITH_CONCERNS (562f112..a3f3831, 5 commits; just check 1467). M1–M9, M11 fixed; M3's double failure tested through its error builder only; M2 matches "answered 400" in the cause text; chmod tests are cfg(unix). Scoped re-review dispatched (sonnet).
Fix wave re-review: 10/10 addressed; 2 Important residuals — docs/listing.md push JSON misses `findings` and misstates `warnings`; four chmod tests (and context_test.rs:612) fail as root, breaking the local Docker gate.
Fix wave: Ruling: both residuals are fixed by resuming the fix-wave implementer (docs plus a root guard per rescue_test.rs:190), not left to the owner — each is load-bearing (wrong docs; a red local gate) and the change is the smallest that clears it — cost: one more commit with no separate re-review beyond `just check` and a root run in Docker.
Fix wave: minor (deferred → M5): M2 tells a 400 by matching "answered 400" in the cause text — give Error a structured status; a panic in a chmod test leaves a 0o500 tempdir.
Fix wave: residuals fixed (5de46aa docs, b6f03fe root guard; just check green; the guarded tests pass as root in Docker rust:1.100-slim). Re-review kept as [the final re-review](m4-listing-final-rereview.md).
Finish: PR #5 marked ready; squash-merge once `ci` and `title` pass.
Finish: CI's Windows clippy failed — `Home::is_root` (context_test.rs:90) is unused off unix. Ruling: the controller added `#[cfg(unix)]` itself — a one-attribute CI fix, its only caller is cfg(unix) — cost: none.
Finish: Windows test failed — store_validate_is_a_config_error_when_there_is_no_play_dir expected `project/play` with a slash; the controller builds it with `join("play")` — a test-only path separator fix — cost: none; fail-fast hid any later Windows failure until the next run.
Finish: a second Windows test (tree_test.rs:187) displayed a `/`-joined path; fixed the same way. Display strings are the only Windows-sensitive comparisons found (Path equality compares components).
