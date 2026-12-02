# SDD ledger — plan: docs/superpowers/plans/2026-12-02-m9-monetization.md

Branch m9/monetization from 0784ad8 (M8 merged, #8). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-02-m9-monetization/. Contracts: docs/superpowers/agents/.

Plan written by an opus subagent (14 tasks, 0–13; decisions D1–D28; acceptance H1–H13). Contradictions it found in the spec, ruled here:
Ruling: `notifications setup` uses the person's Cloud login, as `cloud bootstrap` does (D19). droidless-cloud gains only the Pub/Sub calls that setup needs, and Task 13 amends the spec's credentials and workspace tables. Why: only that login can create the topic and grant before the service account has rights. Cost if wrong: one more command holds the person's login; the owner can restrict it to bootstrap and make setup print steps instead.
Ruling: `store push` asks before a deactivation as well as before a deletion (D8). Why: the anti-goal forbids halting sales without asking, and a deactivation halts them. Cost if wrong: one extra question per push that deactivates.
Ruling: M9 touches droidless-cloud, droidless-http (the pubsub host), droidless-core (`reports.bucket`), droidless-manifest and droidless-play-gen beyond the roadmap's three crates. Why: the features need them, and AGENTS.md's table already places each. Cost if wrong: none.
Ruling: the report bucket (Cloud Storage) and Pub/Sub calls are written by hand in droidless-cloud, and the Reporting API is generated from a newly pinned discovery document (D9, D12, D19). Why: Google publishes no Play discovery document for Storage or Pub/Sub. Cost if wrong: hand-written calls drift; live-check covers the Reporting API only.
Owner questions (to the acceptance list): Play Billing and a payments profile on the test app (H3, H6); the report bucket ID and the "View financial data" permission (H7, H8); the Cloud project and topic for notifications; whether recovery and device-tiers may run for real (device tier configs cannot be deleted); the current regions version.
Pre-flight: docs/superpowers/ledgers/m9-monetization-preflight.md — 38 pair rows, 14 task rows; 0 plan-breaking, 10 must-amend, 20 minor.
Ruling: every proposed ruling in the pre-flight is accepted as written, and the plan text is amended to match (rulings referenced by number). Why: each one settles a conflict against the spec or the code, and none reopens a spec question. Cost if wrong: an amended step the task review rejects.
Erratum to the ruling above on hand-written calls: the report bucket's Cloud Storage calls live in droidless-play (D12, architecture.md), and only Pub/Sub is in droidless-cloud (D19).
Pre-flight amendments: dispatched (sonnet).
Pre-flight amendments applied: 29 of 30 findings, as 90 edits marked "(pre-flight N)". Finding 10 needed no change to the plan. The amender added the extra tests its rulings implied. The controller renamed two test names that lacked `_when_` (device_tiers_create…, orders_refund…).
Task 0: implementer dispatched (sonnet).
Task 0: review spec ❌, needs fixes: 0 Critical, 2 Important (I1: hint tests expect unquoted Windows paths; I2: the stall retry is really 'killed by a signal' and can hide a crash), 6 Minor. Fix round 1/5 dispatched (resume implementer): I1, I2, M1–M3.
Task 0: fix round 1/5 (2 Important and Minors 1–3 addressed, 0 open; commit d8ad8be). Re-review: clean.
Task 0: complete (commits 7cbd6c0..d8ad8be, review clean)
Draft PR #9 opened (CI runs on pull requests only).
Task 1: implementer dispatched (opus), BASE 9d1b3c4.
CI d8ad8be: test (windows-2025) failed prepare_is_exit_19_when_xdg_cache_home… (Windows reads LOCALAPPDATA, not XDG_CACHE_HOME). Controller fix: Home::with_cache_home sets the variable of the env's OS; test renamed prepare_is_exit_19_when_the_cache_is_inside_the_overlay_source.
Task 1: review ✅ spec, approved: 0 Critical, 0 Important, 4 Minor (deferred; task-1-review in the workspace). Accepted deviations: the drift issue title carries the revision; drift.rs names its document; generated-api.md goes to Task 13.
Task 1: complete (commits f0365eb..a7ee0b4, review clean)
Task 2: implementer dispatched (sonnet), BASE a7ee0b4.
Task 2: review ✅ spec, needs fixes: 0 Critical, 1 Important (I1: wire_money keeps a written Money object as written; units as a number and unknown keys get through), 6 Minor. Note for Task 5: compare Money through money_text, never as raw JSON. Fix round 1/5 dispatched (resume implementer).
Task 2: fix round 1/5 (I1, M1–M3 and M5 addressed; M4, the shared YAML refusal helper in core, deferred; commit 590dba1). Re-review: clean.
Task 2: complete (commits a7ee0b4..590dba1, review clean)
Task 3: implementer dispatched (sonnet), BASE 590dba1.
Task 3: review ✅ spec, needs fixes: 0 Critical, 1 Important (I1: load(root) reads the catalog for every command, so a broken catalog file fails release, upload, pull, --only text), 8 Minor. Notes for Tasks 5 and 6: never call to_wire on a body that still holds regionsVersion; swap.rs carries catalog files until pull writes them. Fix round 1/5 dispatched (resume implementer).
Task 3: fix round 1/5 (I1, M1, M4, M8 addressed; Minors 2, 3, 5, 6, 7 deferred; commit 5cbcf2f). Re-review: clean.
Task 3: complete (commits 590dba1..5cbcf2f, review clean)
Task 4: implementer dispatched (opus), BASE 2171972.
Task 4: review ✅ spec, needs fixes: 0 Critical, 1 Important (I1: state INACTIVE on a new or draft item plans a deactivation, counted as halting sales), 6 Minor. Fix round 1/5 dispatched (resume implementer).
Ruling: catalog price changes print in M4's form (`"4.99 USD" -> "5.99 USD"`), not the brief's arrow. Why: it is consistent with listing text, and no later task depends on the arrow. Cost if wrong: a docs line in Task 13.
Notes for Task 5, binding on its dispatch: push, --dry-run included, validates the catalog files before planning; push reads Play's catalog before it sends any catalog step, never sending with an unread catalog, which would overwrite Play's subscriptions with the file alone; a duplicate ID inside one array is caught by validation first.
Deferred to after M9: delete steps for Play-only purchase options, listings and regions (the safe direction: Play keeps what the file omits).
Task 4: fix round 1/5 (I1, M1, M4, M5 addressed; commits 5a5602e, 55e495a). Ruling: Minor 3 (a base plan with no offers: key makes Play's offers remote-only, so --prune deletes them) is fixed, not documented — D6 'an absent key is not managed' binds — cost: none. Fix round 2/5 dispatched.
Task 4: fix round 2/5 (absent offers: and basePlans: keys keep Play's; commit 955e0a9). Re-review of rounds 1–2: clean. Note for Task 6: pull chooses between writing no offers key and offers: [] — it writes the list Play has, so that a pulled file manages it.
Task 4: complete (commits 2171972..955e0a9, review clean)
Task 5: implementer dispatched (opus), BASE HEAD.
Task 5: review ✅ spec, needs fixes: 0 Critical, 2 Important (I1: a lock-write failure after a send stops the push before the catalog without saying so; I2: provision apply sends unvalidated catalog files), 6 Minor. Fix round 1/5 dispatched (resume implementer).
Task 5: fix round 1/5 (I1, I2, Minors 1, 2, 4, 6 addressed; Minors 3 and 5 deferred; commit 7540e51). Re-review: clean. Minor 3, a 403 on the catalog read failing provision plan, matches store push. It could degrade to an unchecked step later.
Task 5: complete (commits 02e68fc..7540e51, review clean)
Task 6: implementer dispatched (sonnet), BASE 4cd63bb.
CI 4cd63bb: Windows clippy, with_pro unused there (its tests are unix-only). Controller fix: gated #[cfg(unix)].
Task 6: review ✅ spec, needs fixes: 0 Critical, 1 Important (I1: pull copies fields Play sends that the pinned schema lacks, so push then refuses the file — breaks D6 once Google adds a field), 4 Minor. Fix round 1/5 dispatched (resume implementer).
Task 6: fix round 1/5 (I1, M1, M2, M4 and the a.yaml test addressed; commits 1898936, b9e1e7c, 61102ad). Re-review found 3 Minors, all deferred: the warning names kind and ID, not the file; no test that a content change still writes despite the order-insensitive compare; no CLI test for the printed delete line.
Task 6: complete (commits 767b882..61102ad, review clean)
Task 7: implementer dispatched (sonnet), BASE HEAD.
Task 7: review ✅ spec, approved: 0 Critical, 0 Important, 5 Minor (deferred). Ruling: zero tax prints `0 USD`, per D5's rule; D23's example `(tax 0.00 USD)` is corrected in Task 13's docs. Why: D5 gives two decimals only when there is a fraction. Cost if wrong: one display line.
Task 7: complete (commits 8abce46..5f88f3a, review clean)
Task 8: implementer dispatched (sonnet), BASE dae5758.
Task 8: review ✅ spec, approved (security pass: the token reaches no output, error, trace, Debug, temp file or argv): 0 Critical, 0 Important, 7 Minor (deferred).
Ruling: `orders show` with up to 1000 IDs stays one batchGet GET. Task 13 adds to the acceptance list a check that Google accepts a ~34 KB URL. Why: D13 cites Google's 1000 bound. Cost if wrong: a large batch fails, and chunking is a small follow-up.
Task 8: complete (commits dae5758..479d39d, review clean)
Task 9: implementer dispatched (sonnet), BASE ef69b24.
Task 9: review ✅ spec, approved: 0 Critical, 0 Important, 6 Minor (deferred). Task 13 docs: `--to` is exclusive; the DST rules are US-only, which is correct for America/Los_Angeles.
Task 9: complete (commits ef69b24..2d3c416, review clean)
Task 10: implementer dispatched (opus), BASE 8ba3f7b.
Task 10: review ✅ spec, needs fixes: 0 Critical, 3 Important, 3 Minor. The Important findings: I1, an invalid package lists every app's reports; I2, the `_<package>_` match keeps another app's files, plan-mandated by D12; I3, the 403 fix is duplicated with vitals. The security checks passed: the host is storage.googleapis.com, the scope is read_only, the bucket is checked, object names cannot escape, and downloads stream.
Ruling: D12's per-app match is amended. Six ASCII digits (YYYYMM) must follow `_<package>_`, because a package segment may contain `_`. Cost if wrong: a report name shape Google uses that this does not match is left out of the per-app list; the acceptance run checks it.
Task 10: fix round 1/5 dispatched (resume implementer), all 6.
Task 10: fix round 1/5 (I1–I3 and M1–M3 addressed, commit b29abb3; an extra rule drops a name with a `.` before `_<app>_`). Re-review: one new Minor, parked. A `subscriptions_com.a_b_<product>_…` file can still pass the per-app match for `com.a`, because a product ID has no delimiter. Task 13's docs must say so, along with both match rules.
Task 10: complete (commits 8ba3f7b..b29abb3, review clean)
Task 11: implementer dispatched (sonnet), BASE e4fff5d.
Task 11: review ❌ spec, needs fixes: 0 Critical, 2 Important, 5 Minor. I1: recovery create runs with neither --versions nor --range. I2: device-tiers create never asks.
Ruling: device-tiers create asks first, and --yes skips the question. The text is "Create device tier config for <package>? It can never be deleted." Why: the create is irreversible, and the spec's anti-goal ranks above D18's "does not ask". Cost if wrong: one question per create.
Task 11: fix round 1/5 dispatched (resume implementer).
Task 11: fix round 1/5 (I1, I2 and Minors 3, 4, 6, 7 addressed; commit ff40f2f). Re-review: clean. Minor 8 is deferred: --all-users combined with --regions/--sdks only makes a draft, and deploy asks. D18 in the plan is amended to match the ruling.
Task 11: complete (commits e4fff5d..ff40f2f, review clean)
Task 12: implementer dispatched (opus), BASE 3fa9c11
Task 12: implementer agent a1afcacc91464d236
Task 12: implementer DONE_WITH_CONCERNS (commit b4ae5b4; 1554 tests pass). getIamPolicy is sent as GET, per Pub/Sub's REST reference; the plan said POST. Reviewer dispatched (opus), package review-3fa9c11..b4ae5b4.diff.
Task 12: review spec ✅, quality needs fixes (C0 I1 M7). Important 1: the topic is not percent-encoded in the Pub/Sub path.
Ruling: getIamPolicy is sent as GET (Pub/Sub's REST reference documents GET) — the plan's POST was wrong — cost: none; Task 13 corrects the plan text.
Ruling: Minor 3 (no settling after Pub/Sub is enabled) is parked — a re-run is idempotent and the first-run error names the cause — cost: one re-run on a new project.
Task 12: fix round 1/5 dispatched (I1; Minors 1, 2, 4, 5, 7; 6 only if it is one line).
Task 12: fix round 1/5 (commit 75ecbc3). Re-review: clean.
Ruling: Minor 6 (check_project formats the project with {:?}, not quoted) is parked for the final review — it is pre-existing bootstrap code reached through the new command — cost: an ID containing " — " gives an error with two separators.
Task 12: complete (commits b4ae5b4..75ecbc3, review clean)
Task 13: implementer dispatched (opus, agent a5edbc92c3103956d), BASE 75ecbc3. The plan's getIamPolicy text is corrected to GET.
Task 13: implementer DONE_WITH_CONCERNS (commit 0d795d9; just check green, 3162 tests). Code concerns routed to the final review: the catalog ID error has two " — " (commands/catalog.rs:72); the `--only` help text omits products and subscriptions (cli.rs:197). Reviewer dispatched (sonnet).
Task 13: review ✅ spec, approved (C0 I0 M4; 27 claims checked against the code, none wrong). Minor 4 is not real: the IDs are placeholders (0123456789…). Minors 1–3 go to the final review.
Task 13: complete (commits 54c9adb..0d795d9, review clean)
Final review: dispatched (opus) over 0784ad8..HEAD.
Final review: split into two opus reviewers (cli: final-review-cli.md; libraries: final-review-lib.md) because the diff is 1 MB. Agents ac855a6746a697d13 and a28a2c6609f440ae5.
Final review: cli C0 I2 M10 (the known catalog ID " — " and the --only help); libraries C0 I0 M9. Lib Minor 3 (a capital-extension catalog file is deleted on Play under --prune) is promoted into the wave.
Final fix wave: dispatched (opus, agent a28e81b74449c8849), FIX_BASE 60ad55a. Scope: both Importants, all Minors unless large or risky (each skip justified).
Final fix wave: DONE_WITH_CONCERNS (18 commits e98f9ac..992c218; just check green, 3189 tests). 20 of 21 fixed; CLI M5 is partly fixed (the docs/provision.md line is left to the controller). A `.yaml` catalog file is now an error that stops push, like `.YML`.
Final re-review: all 21 findings addressed; ready to merge. Two doc-comment nits fixed by the controller (commit after 4b4f908). The docs/provision.md half of CLI M5 is 4b4f908.
CI on c234074: Windows test build failed (with_pro was #[cfg(unix)] but a new ungated test uses it); the gate is removed, since nothing in it is Unix-specific.
CI on cb1a96a: Windows failed prepare_is_exit_19_when_the_cache_is_inside_the_overlay_source (the test expected XDG_CACHE_HOME; lib Minor 8 made the message name LOCALAPPDATA on Windows). The test now expects the OS's variable.
CI on 8c19687: every job green except system-store (macos-15), which got no runner (0 steps, cancelled at 15 minutes); failed jobs re-run.
Merged: squash-merged into main as c14d362 (#9) with every check green (`sample` skipped by D33). The SDD workspace is deleted; this ledger is the record.
