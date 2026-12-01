# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m5-release.md

Branch `m5/release` from 42f3258 (main after M4 #5). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.

Plan written by an opus subagent: 16 tasks (0–15), Decisions settle the roadmap's "Settle first" from public docs (sources in the plan); open questions go to acceptance C1–C11.
Ruling: `flate = "flate"` added to typos.toml (the flate2 crate's name) — typos reads it as "flat" — cost: a real "flate" typo goes unflagged.
Pre-flight: dispatched (opus), writing [the pre-flight scan](m5-release-preflight.md).
Pre-flight: [scan](m5-release-preflight.md) — 15 F, 7 D, 8 C, 14 N, 5 E; nothing blocks once the rulings are applied.
Ruling: adopt every ruling the pre-flight proposes (F1–F15, D1–D7, C1–C8, N1–N14) and apply them to the plan text with an opus subagent before Task 0 — each is checked against the code and the spec, and the scan's renamed tests and subjects were run through lanekeep and committed — cost: a plan revision pass.
Ruling: F3 — `release rollout resume` never completes a halted release that has no fraction; it gives a `[usage]` error pointing to `rollout complete`, which asks — completing a rollout is a send to every user and must ask — cost: one more command for that case.
Ruling: F6 — `provision apply` never deletes: a listing plan with deletions is reported as drift and the step stops — the spec says apply never deletes — cost: a shorter local screenshot group needs `store push`.
Ruling: F14 — D22 narrows the spec's "sends only what is missing" for `release submit`; recorded as a narrowing — cost: submit leaves the listing and data safety to `store push`.
Ruling: E1 — the vendored .proto files are fetched by Task 2's implementer over HTTPS from android.googlesource.com and github.com/google/bundletool (public, Apache-2.0); kept with their headers and SOURCES.txt — cost: none.
Plan revision: dispatched (opus).
Draft [pull request #6](https://github.com/fmsouza/droidless/pull/6) opened.
Plan revision: the 44 adopted rulings applied (40 edits; N1, N5, N8, N14 change nothing); adjustments: developer() returns Result<Option<&str>>, form_factor returns Result, parse_status added, error texts written for N2/N4/N11, seven tests added for behaviour changes; 171 test names, 24 subjects, 25 errors and typos checked.
Task 0: implementer dispatched (sonnet), parts 0.1–0.8, one commit each; BASE 667ae35.
Task 0: implementer DONE_WITH_CONCERNS (e91ce5c..d150a96, 8 commits; just check 1497). Reds for 0.1, 0.2, 0.8 were compile errors after the code (stashed); two 0.8 tests fail against the old code by reading only; write_new_with's hard-link fallback untested; ModeGuard::moved_to added. Reviewer dispatched (opus — upload paths and the no-clobber write).
Task 0: → Task 15 docs: docs/config.md says `developer` comes from the config only; droidless.yml now gives it too.
Task 0: review (opus) — spec ❌ (0.1's edit_test.rs untouched), needs fixes, 0 C / 1 I / 12 M (task-0-review.md): a stray #[cfg(unix)] in swap_test.rs:3 hides an import from Windows.
Task 0: Ruling: fix round 1 also takes the redirect refusal losing its status (0.1 — the task's own rule is that no case is lost) and the no-clobber fallback running on any link error (0.6 — the guarantee the part exists for) — both are this task's regressions, not deferrable minors — cost: one more test each.
Task 0: fix round 1 dispatched (resume).
Task 0: minor (deferred): upload.rs's hand-built 404/410/308 errors carry no status; the bearer test does not send the whole-file status query; `--out` named in a generic fs error (brief's wording); `expecting` writes 2100000000 literally; the quote search in without_quoted_value is not anchored and `unknown variant` still echoes the value; Play-only images read under --prune but never compared; auth status names droidless.yml twice; a leaky test in the run output.
Task 0: fix round 1/5 (4 addressed, 0 open — stray cfg(unix) removed; edit_test pins no-status None; redirect refusal carries its status; no-clobber fallback only on Unsupported/PermissionDenied; commits d150a96..20d110f).
Task 0: complete (commits fb3575d..20d110f, review clean)
Task 1: implementer dispatched (sonnet).
Task 1: implementer DONE (47ca1e7; artifact 15, just check 1517; red 14/15 on a stub). Archive methods pub(crate) (unreachable_pub). Reviewer dispatched (opus — a parser of untrusted input).
Task 1: Ruling: the ZIP64 extra field is read in APPNOTE 4.5.3's order (uncompressed size, compressed size, offset), not the brief's "compressed size, size, offset" — the brief's order is a plan error; the standard is the authority for real bundles — cost: none.
CI: macOS failed mode_guard_restores_the_new_path_when_the_directory_was_moved — macOS refuses to rename a 0o500 directory (the rename rewrites its `..`). Ruling: the controller changed the test to move the parent, as pull's swap does — a test-only CI fix — cost: none.
Task 1: review (opus) — spec ✅, approved, 0 C / 0 I / 8 M (task-1-review.md); ZIP64 order standard in reader and writer; bounded memory, zip-bomb, CRC and 32-bit overflow checked; flate2 builds pure Rust.
Task 1: minor (deferred → final review): the EOCD search takes a fake record inside the real comment (as Go and libziparchive do; prefer an exact fit); entry names with a leading `\`, a drive prefix, an empty name or NUL are accepted (unused as paths today); the file path enters errors unquoted (a ` — ` in it breaks the one-separator rule).
Task 1: minor (deferred): untested — partly saturated ZIP64, a short ZIP64 field, multi-disk, an unknown method, a stored entry with unequal sizes, an over-declared size, a record in a comment, flipped bytes; `end - record != 56` never true (ZIP64 record's size/disk unchecked); dead_code reason says "the next task"; Ranged's Debug could derive; droidless-artifact listed in [workspace.dependencies] before first use.
Task 1: complete (commits 6da8b84..47ca1e7, review clean)
Task 2: implementer dispatched (sonnet), fetching the vendored .proto files itself (E1).
Task 2: implementer DONE_WITH_CONCERNS (6fc4d77 vendor, 0c4ee4c decoder; artifact 40, just check green; red 22/40). aapt2 protos at frameworks/base 1cdfff5 (main's head, history pages need a sign-in); bundletool config.proto at 1.18.3 (no header of its own; repository licence). Manifest types pub(crate) until Task 3 exports them. Reviewer dispatched (opus — untrusted input).
Task 2: review (opus) — spec ✅, needs fixes, 0 C / 2 I / 7 M (task-2-review.md): the field-number test searches whole files, so five renumberings pass; the decoder stores every subtree (≈1 GB from a crafted 16 MiB manifest).
Task 2: Ruling: fix round 1 also takes SOURCES.txt naming Google LLC for config.proto and any upstream NOTICE (Apache-2.0 §4(d)), and quoting the root element's name in its error — licence compliance and the error rule are not deferrable — cost: none.
Task 2: fix round 1 dispatched (resume).
Task 2: minor (deferred): a reference `debuggable` reads false and a non-text permission name is dropped silently (plan-level: debuggable is a bool); the `@`-adding branch is never run by a test; the wrong-root test only checks "manifest" appears; the unknown-field test covers a wrong wire type; test protobuf bytes hand-encoded beside the testkit's private writer.
Task 2: → Task 3 dispatch: check the 16 MiB entry cap is enforced before read_manifest; Task 3 owns decoding BundleConfig.pb.
Task 2: fix round 1/5 (4 addressed, 0 open — field pins checked per message; decoder keeps only what it reads, permissions capped at 10,000, skipped subtrees still validated; SOURCES.txt names Google LLC and proto/NOTICE copied; root name quoted; commits 0c4ee4c..8384974). Re-review (sonnet) clean (task-2-rereview-1.md).
Task 2: minor (deferred → final review): no red test pins the bounded memory — the 5,000-element test passes on the old decoder; a structural test on node(…, Level::Root) would catch a regression.
Task 2: complete (commits 09bdcc2..8384974, review clean)
Task 3: implementer dispatched (sonnet).
Task 3: BASE 2ecfd3c. Implementer DONE_WITH_CONCERNS (c0f6bb6; artifact 86, just check green; red 35/86 on a stub, one signer test green on the stub). 16 MiB cap pinned before read_manifest. ZipAlignment serializes aligned16K (the brief's camelCase). CMS blocks with certificates outside [0] refused. Reviewer dispatched (opus — ELF and DER parsers of untrusted input).
Task 3: review (opus) — spec ✅, approved, 0 C / 0 I / 5 M (task-3-review.md); the four concerns ruled acceptable.
Task 3: minor (deferred → final review): the 4096 program-header cap is unreachable behind the 64 KiB prefix (its test passes without it); the "runs past" ELF and DER tests match loose text; an unknown alignment value in BundleConfig.pb fails all of read_bundle; entries sharing data can inflate ≈6.4 GB from a small file (memory bounded); any signer parse failure fails all of read_bundle (the brief's rule; upload needs the signer for two checks only).
Task 3: → Task 15 docs: name ZipAlignment's JSON strings exactly (compressed, aligned16K, aligned64K, aligned4K, unspecified).
Task 3: complete (commits 2ecfd3c..c0f6bb6, review clean)
Task 4: BASE 96931e8. Implementer dispatched (sonnet).
Task 4: implementer DONE_WITH_CONCERNS (88dbe03; store+manifest 237, just check green; red 47 on stubs). Resume's rollout error cannot name the track (the brief's signature has none); choose_release ignores can under --version-code (the brief); write_release with no codes is [usage]; a spaces-only notes file is not empty. Reviewer dispatched (opus — the production refusal is a safety gate).
Task 4: review (opus) — spec ❌, needs fixes, 0 C / 2 I / 5 M (task-4-review.md): a --version-code rollout takes a release of any status, so `rollout complete` publishes a draft production release without submit's pre-flight; the resume error lacks D13's `on <track>` and runnable fix.
Task 4: Ruling: rolled_out refuses a status D12 does not list for that change, with --version-code too — D11 lets rollouts act on production only because they change a release already serving; a draft there (made in the Console) must still go through submit — cost: a user must use the Console or submit for a draft they meant to complete.
Task 4: fix round 1 dispatched (resume).
Task 4: minor (deferred → final review): spaces-only release notes pass as non-empty and go to Google blank (trim().is_empty() closes it); release_notes picks its separator by sniffing "is " in validate's message; form_factor's fix names only wear:/automotive:, wrong for release commands (tv:, android_xr:); choose_release falls back to "the track" when Track.track is absent; the report does not say clearly which store test was green on its stub.
Task 4: fix round 1/5 (2 addressed, 0 open — rolled_out refuses a status D12 does not list, with or without --version-code, statusless too; the same state still sends nothing; the resume error is D13's text, rolled_out takes the track; commits 88dbe03..ccf092c). Re-review (sonnet) clean (task-4-rereview-1.md).
Task 4: → Task 10 dispatch: rolled_out(release, change, track) — pass the track; its status refusal is the D11 safety gate for rollouts on production.
Task 4: complete (commits 96931e8..ccf092c, review clean)
Task 5: BASE a3d1e29. Implementer dispatched (sonnet).
Task 5: implementer DONE_WITH_CONCERNS (c0b90b9; just check 1708; 63 new tests; red was a compile failure in both crates, versions.rs written before its red then stubbed to record it). Open-brief calls: data-safety ok:null without play/; listing-complete fails with no default language; bundle-16kb null on an absent or reference target; console_url falls back for a developer outside [A-Za-z0-9_-]+. Reviewer dispatched (opus — the gate before production review).
Task 5: review (opus) — spec ❌, needs fixes, 0 C / 1 I / 5 M (task-5-review.md): the certificate fingerprint passes through quoted(_, 80) and loses 15 of its 95 characters in bundle-signed and upload-key (D23 shows it whole).
Task 5: minor (deferred → final review): release-notes returns null before release_notes(local) when the default language is unknown, so an over-limit or empty file goes unreported; bundle-16kb keeps severity error when it passes or is null before 2027-02-01 (D6 per outcome); untested — listing-complete with no default language, a Preview or Absent target in bundle-16kb; Act work in Arrange in two tests; versions.rs written before its red (process).
Task 5: fix round 1 dispatched (resume).
Task 5: fix round 1/5 (1 addressed, 0 open — bundle-signed and upload-key print the whole 95-character fingerprint, built only by signer.rs's hex join; commits c0b90b9..9d6e64b). Re-review (sonnet) clean (task-5-rereview-1.md).
Task 5: complete (commits a3d1e29..9d6e64b, review clean)
Task 6: BASE ca0039f. Implementer dispatched (sonnet).
Task 6: implementer DONE (c23bbd8 store, 9f8a4dc cli; just check 1741; 31 new tests red on stubs). Exports helpers beyond send_bundle (check_bundle, would_send, OnPlay, …) for the dry run and later commands; 16 KB is a warning in upload even after 2027-02-01 (the brief); dry run lists bundles twice; D19 restaging covers every Google error in the edit. next-build arrives in Task 7. Reviewer dispatched (opus — the first command that writes a release to Play).
Task 6: review (opus) — spec ✅, needs fixes, 0 C / 1 I (plan-mandated) / 9 M (task-6-review.md): check_bundle makes a 16 KB failure a warning in upload even from 2027-02-01, when D6 makes it an error.
Task 6: Ruling: upload keeps a 16 KB failure a warning on every date, as the brief says — D8's reason (the requirement does not name tracks, so droidless does not stop a test build; Google's answer is the backstop) holds for D6 as well; release submit's pre-flight still makes it an error from 2027-02-01 — cost: from that date a non-compliant upload that Google refuses fails as [upload] 15 after the transfer instead of [check] 13 before any token. → final review and the owner's ruling list.
Task 6: minor (deferred → final review): D19's restage also turns a service-account token refusal or a 403 opening the edit into [upload] 15 instead of account 20 (owner ruling); the dry run refuses a code held only by an APK or release while the real run uploads and lets Google refuse; the dry run lists bundles twice; bundle_on_play could be pub(crate); a skipped (null) target-API or 16 KB check says nothing in upload; a preview target becomes only a warning in upload though Play refuses it outright; the unsigned test does not assert the message; no test pins an upload answer without sha256 being accepted.
Task 6: → Task 7 dispatch: D17's fix text names `droidless next-build`; Task 7 must add that command under that name.
Task 6: complete (commits ca0039f..9f8a4dc, 1 plan-mandated finding ruled)
Task 7: BASE fa716b1. Implementer dispatched (sonnet).
Task 7: implementer DONE_WITH_CONCERNS (8676d62; 6 tests, just check green). Process: tests and code written before any run; red recreated by stubbing the handler (6/6 failed). Reviewer dispatched (sonnet).
Task 7: review (sonnet) — spec ✅, approved, 0 C / 0 I / 4 M (task-7-review.md).
Task 7: minor (deferred → final review): `today` falls back silently to (0,0,0) on an unparsable stamp (unreachable; should be an error); no unit test of `today` or a UTC midnight edge; JSON scheme asserted only for "next"; red recreated by a stub (process).
Task 7: complete (commits fa716b1..8676d62, review clean)
Task 8: BASE 913e73b. Implementer dispatched (sonnet).
Task 8: implementer DONE (25b6b58; 8 new tests red first; just check green). The sha256 mismatch's fix is "share it again" (no edit to discard). Reviewer dispatched (sonnet).
Task 8: review (sonnet) — spec ✅, approved, 0 C / 0 I / 4 M (task-8-review.md); "share it again" agreed (no edit to discard).
Task 8: minor (deferred → final review): the mismatch test does not assert the fix text; a missing downloadUrl prints an empty line and exits 0; no test of the APK sha256 mismatch or the APK dry run; the doc comment's `config` stage for an unreadable APK is unverified.
Task 8: complete (commits 913e73b..25b6b58, review clean)
Task 9: BASE f66ed2d. Implementer dispatched (sonnet).
Task 9: implementer DONE_WITH_CONCERNS (080f07c; 16 new tests, 14 red; just check green). release notes allowed on production (D11 names only upload/create/promote); upload's track default and notes loading moved to shared helpers; promote --name overrides the source's name. Reviewer dispatched (opus — writes releases to tracks).
Task 9: review (opus) — spec ✅ (⚠️ D8's warning absent from create/promote), needs fixes, 0 C / 2 I / 7 M (task-9-review.md): promote --from T --to T rewrites the source and can complete a staged rollout without D13's question; release notes skips require_no_overlay and writes the current directory's play/ under --config.
Task 9: Ruling: create and promote give no D8 target-API warning — they name codes already on Play and read no bundle (Play's bundle list carries no targetSdk); upload warned when the bundle was sent, and submit's pre-flight is the gate — cost: a release built from an old upload says nothing about the floor until submit.
Task 9: minor (deferred → final review): the purpose text composes oddly ("internal holds 2 …"); `send` is a one-line wrapper; shared helpers split across upload.rs and release.rs; new_release(&[], …) then overwriting version_codes; promote/notes --version-code lack create's 1..=MAX range; repeated --version-code values are sent twice; untested — promote --name override, promote from a source with no notes and others.
Task 9: fix round 1 dispatched (resume).
Task 9: fix round 1/5 (2 addressed, 0 open — promote refuses --from equal to --to before any token; release notes calls require_no_overlay first; commits 080f07c..b1f4a05). Re-review (sonnet) clean (task-9-rereview-1.md).
Task 9: complete (commits f66ed2d..b1f4a05, review clean)
