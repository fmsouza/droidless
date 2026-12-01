# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m7a-build-sign.md

Branch `m7/build-sign` from 3557e80 (M5 merged). Plan written by opus (cd3a66d); M7 split into M7a (this plan, Tasks 0–19) and M7b (docs/superpowers/plans/2026-12-01-m7b-docker.md, Docker), plan D1. Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
Pre-flight dispatched (opus).
Pre-flight complete: [table and findings](m7a-build-sign-preflight.md) — 2 blocking, 20 should-fix, 16 notes.
Ruling: findings 1–20 and 22 adopt the pre-flight's proposed rulings as written in the pre-flight file — each was checked against the spec and the code it names — cost: the plan revision, one subagent pass.
Ruling: finding 1 — the CI `sample` job runs only when `vars.DROIDLESS_CI_ANDROID_SDK == 'accepted'`, stays out of `ci`'s needs, and the SDK-licence question joins "Waiting on the owner"; keytool reads passwords with `-storepass:env` — droidless never accepts a licence for the owner — cost: the sample build is unproven in CI until the owner answers.
Ruling: finding 21 — the spec wins: `setup --download` without `--sdk` installs into droidless's own directory (`~/.local/share/droidless/sdk`), never into an `ANDROID_HOME` the user did not name; licence gate (a) names that directory — spec L599 is explicit — cost: a second SDK on disk for users who already have one.
Plan revision dispatched (opus): apply the rulings to the M7a and M7b plans.
Plan revision complete (opus, uncommitted → committed with this line): all 22 rulings in the owning tasks, 27 test names renamed; `just docs` and typos clean.
Ruling: M7b Task 4, a key from `DROIDLESS_UPLOAD_KEYSTORE` has no `keyAlgorithm` — the sign container's script reads the key algorithm itself (`keytool -list -v` on `/tmp/k.p12`, inside the image's JDK) when the host passes none, and picks the sigalg from it — the image already carries a JDK (M7b D1) while the host has none — cost: one script branch and one test; settled in M7b's pre-flight.
Ruling: D39 records `sdk.path` whenever discovery would not otherwise pick `<data>/sdk` — otherwise an `ANDROID_HOME` hides the SDK `setup --download` just installed — cost: one config write.
Ruling: finding 7 takes `Archive::open_as` with a `Refusal`; finding 14 amends golden rule 5 in AGENTS.md — the revision's picks, both within the pre-flight's options — cost: wording.
Ruling: finding 20's fix names `--docker` before M7b adds it — both land in one PR (M7a and M7b share `m7/build-sign`) — cost: none if M7b lands; a doc line if not.
Task 0: dispatched (sonnet), BASE a2e09a2. Draft PR #7 open.
Task 0: implementer DONE (92f1b5c); review dispatched (sonnet).
Task 0: review ✅ approved, 3 Minor (review in the SDD workspace, task-0-review.md). Deferred to the final wave: M0-1 `fix_16kb`'s `Unknown` arm gives AGP/useLegacyPackaging advice that contradicts `problems()` ("update droidless, or build with PAGE_ALIGNMENT_16K") and is untested; M0-2 the Unknown sentence bypasses `stated` (style); M0-3 the 4 GiB test cannot prove no over-read (inherent, no action).
Task 0: complete (commits a2e09a2..92f1b5c, review clean)
Task 1: dispatched (sonnet), BASE 92f1b5c.
Task 1: implementer DONE (8ca1bff); review dispatched (sonnet).
Task 1: review ✅ approved, 6 Minor. ⚠️ checked by controller: `check_run_streams` refuses only `Null` (accepts `Stderr`); `lanekeep check` no violations; the hard-coded re-exec path fails loudly if wrong. Deferred to the final wave: M1-2 `ended` hook untested on the timeout/error path; M1-3 a scrubbed-name `secret_env` not run through the real runner; M1-4 `secret_env` alters non-UTF-8 bytes via `from_utf8_lossy` — the wave should refuse (`[secret] … is not text — …`) rather than alter; M1-1/5/6 style.
Ruling: `started`/`ended` fire for `run` only, not `spawn` — a spawned child is the detached unlock agent, which must outlive droidless and is not in its signal cleanup — cost: Task 3 revisits if a spawned child ever needs killing.
Task 1: complete (commits 92f1b5c..8ca1bff, review clean)
Task 2: dispatched (sonnet), BASE a5c6268.
Task 2: implementer DONE_WITH_CONCERNS (2dfafee): no red run shown (tests written with code); NDK pinned 30.0.16248370; dead-code expects on ToolFlags and Context::accept_licence until later tasks use them. Review dispatched (sonnet).
Task 2: review ✅ spec, 1 Important (config path absoluteness uses host `is_absolute`, breaks on Windows CI), 6 Minor. ⚠️ checked: CI runs windows-2025 (real); NDK r30 = 30.0.16248370 read from the downloads page by the implementer.
Task 2: minor (deferred): M2-1 `accept_licence` duplicates `confirm`'s ask block; M2-2 no context test for a typed `n` → "you did not accept the licence" (23); M2-3 replacing `path:` drops a trailing comment, `yaml_quoted` leaves control chars; M2-4 test helper placement, a test name promising a line number it does not assert; M2-5 errors name `setup --sdk` before Task 9 (lands in this PR); M2-6 no red run (process).
Task 2: fix round 1 dispatched (resumed implementer), FIX_BASE 2dfafee.
Task 2: fix round 1/5 (1 addressed, 0 open — config path absoluteness per OS; commits 2dfafee..82917b8)
Task 2: minor (deferred): M2-7 a `C:\…` `sdk.path` passes on Unix hosts (D7's "is not an Android SDK" check in Task 6 catches it with the source named); M2-8 docs/config.md could say either OS's absolute form is accepted.
Task 2: complete (commits a5c6268..82917b8, review clean)
Task 3: dispatched (opus — signal safety, unsafe), BASE eaff1de.
Task 3: implementer DONE_WITH_CONCERNS (1fab870): signal during (un)registration skips that file (Task 10 registers before writing; D18 sweep); interactive sdkmanager has no own group. Review dispatched (opus).
Task 3: review ✅ approved, 6 Minor; ⚠️ the windows-2025 build of droidless-cli is confirmed by CI on push (below).
Task 3: minor (deferred, M3-2 and M3-3 must be fixed in the final wave): M3-1 two overlapping handler instances — the faster ends the process under the slower; M3-2 as PID 1 in a container the re-raise is dropped and droidless runs on half torn down — unblock with `pthread_sigmask` after `raise`, then `_exit(128 + sig)`; M3-3 `FileGuard` lacks `#[must_use]`; M3-4 the SIGINT test leaks `sleep 30`; M3-5 SIGHUP untested; M3-6 second Act inside some Asserts.
Task 3: complete (commits eaff1de..1fab870, review clean)
Task 4: dispatched (sonnet), BASE 9f54901. CI watch on 9f54901 (Tasks 0–3) running.
Task 4: implementer DONE (ee51b15). Review dispatched (sonnet).
Task 4: review ✅ approved, 8 Minor; ⚠️ M5 `read_bundle` tests: the implementer's full workspace run (1928 pass) covers them.
Task 4: minor (deferred): M4-1 dead `..`/`/` branch in `plan` (open_as refuses first); M4-2 the beyond-D31 refusals (strip-outside file, drive in any segment, entry count) untested; M4-3 `dest` existence checked only at the final rename, after writing — check up front; M4-4 write-side errors are `Stage::Config` (10), not `Sdk` (11); M4-5 swallowed `.partial` cleanup failure; M4-6 M5's "climbs out of the bundle" reworded; M4-7 `copy` existing-target test asserts only is_err, no symlink test; M4-8 AAA lives in a helper.
Task 4: complete (commits 9f54901..ee51b15, review clean)
Task 5: dispatched (opus — untrusted binary parsing), BASE ee51b15.
CI on 9f54901 (Tasks 0–3): every test job green on all four OSes (windows-2025 confirms Task 3's ⚠️); `lint` failed — `cargo doc` with `-D warnings`: crates/droidless-sys/src/cleanup.rs:7 and :86 link to the private `SLOTS` (rustdoc::private_intra_doc_links). Queued: a one-line doc fix after Task 5 lands (no two writers in the tree).
Ruling: from Task 5 on, every implementer also runs `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` before committing — CI's lint runs it and the local checks did not — cost: about 20 s per task.
Task 5: implementer DONE_WITH_CONCERNS (fcee3c0): signer order v3>v2>v1; misaligned_libraries 64-bit only (same set as the bundle rule); Certificate errors Stage::Sign (14). Review dispatched (opus); CI doc fix dispatched (haiku) in parallel (reviewer writes no code).
CI doc fix: 3dcb1a9 (cargo doc -D warnings passes locally).
Task 5: review ✅ spec, 1 Important (string pool decodes aliased offsets unbounded → OOM from a 1 MiB manifest), 7 Minor. ⚠️ checked: M5 tests green in the implementer's workspace run (1974); AGENTS.md's artifact row not updated for APKs → folded into fix round 1.
Ruling: signer order v3 > v2 > v1, 16 KB alignment for 64-bit libraries only, a ZIP with `base/manifest/AndroidManifest.xml` read as a bundle, `Certificate` errors in `[sign]` (14) — v3 > v2 > v1 is the platform's own order and the 64-bit set is the bundle rule's (D30 is silent); Task 12 maps the stage for `enroll --certificate` if it needs another — cost: one mapping.
Ruling: `read_artifact` tells a bundle from an APK by its entries, while D28 says `inspect` decides "by the file's first bytes and name" — the entries are the stronger test and `inspect` (Task 17) may still refuse by name first; D28 holds at the command — cost: none.
Task 5: minor (deferred): M5-1 unchecked sum `ext + start + index * size` (axml.rs:355); M5-2 a too-small signing block's error says the opposite; M5-3 `Certificate` error text not `quoted`; M5-4 `rfc3339` accepts impossible dates; M5-5 several failure paths untested; M5-6 a test compares the function with itself; M5-7 an unaligned APK's 16 KB problem described in bundle terms (no caller yet — Task 17's `inspect` must not print it).
Task 5: fix round 1 dispatched (resumed implementer), FIX_BASE fcee3c0.
Task 5: fix round 1/5 (2 addressed, 0 open — string-pool decode budget counted in source bytes; AGENTS.md row; commits b61c045..93e8d7f)
Task 5: complete (commits ee51b15..93e8d7f, review clean)
Task 6: dispatched (sonnet), BASE 93e8d7f.
CI on b61c045 (Tasks 0–5 before the Task 5 fix, with the doc fix): all green.
Task 6: implementer DONE_WITH_CONCERNS (5bc1984): added '[sdk] <path> (from <source>) is not a JDK — fix <source>, or pass --jdk <path>' (D10 silent); cargo warns unused workspace dep until the cli uses the crate. Review dispatched (sonnet).
Task 6: review ✅ spec, 1 Important (symlink test not gated `cfg(unix)` → panics on windows-2025), 5 Minor. Fix round 1 also takes Minor 1 (multi-part `join("a/b")` in tests — the repo rule exists because it broke Windows CI).
Task 6: minor (deferred): M6-2 `World`/`world()`/`set()` duplicated across sdk_test and jdk_test; M6-3 `java_on_path` reads the OS from both `env.os()` and `platform.os`; M6-4 `resolved` swallows every canonicalize error (a permission error reads as "names another SDK"); M6-5 cargo's unused-workspace-dependency warning until the cli depends on droidless-sdk (transient).
Ruling: the added `[sdk] <path> (from <source>) is not a JDK — fix <source>, or pass --jdk <path>` (11) for a home with no `release` or `bin/java` — D10 names no text for it and this follows D7's form — cost: wording.
Task 6: fix round 1 dispatched (resumed implementer), FIX_BASE 5bc1984.
Task 6: fix round 1 committed (8586476); re-review dispatched; pushed for the Windows leg.
Task 6: fix round 1/5 (2 addressed, 0 open — cfg(unix) on the symlink test; one-part joins; commits 5bc1984..8586476). Windows leg confirmed by the CI run on 9a2f567 (pending at this line).
Task 6: complete (commits 93e8d7f..8586476, review clean)
Task 7: dispatched (sonnet), BASE 9a2f567.
Task 7: implementer DONE_WITH_CONCERNS (9f7d3c3). Review dispatched (sonnet).
Ruling: an absent `buildToolsVersion` or `ndkVersion` takes the pin without D5's message; an absent `compileSdk` or any value the scan cannot read (a variable, a catalog) gets it — most projects omit both keys and AGP itself chooses a default, so a message would be noise; D5's message is for "a value the scan cannot read" — cost: none.
Task 7: review ✅ approved, 7 Minor; ⚠️ the `fs` calls `installed` uses — exercised by `installed_reads_versions_from_directories_when_listing`, green.
Task 7: minor (deferred): M7-1 some D5/D9 behaviours untested; M7-2 the D5 message shows `feature:x/build.gradle.kts` for a nested module (real path `feature/x/…`); M7-3 `compileSdk = 33 + 1` read as the literal; M7-4 dotted keys (`android.compileSdkVersion 34`) not matched (falls back with the message); M7-5 single-quoted Groovy string with `$` treated as unreadable (safe); M7-6 redundant `Path::new`; M7-7 the unused-workspace-dependency warning (transient, until Task 9).
Task 7: complete (commits 9a2f567..9f7d3c3, review clean)
Task 8: dispatched (sonnet), BASE 9f7d3c3.
Task 8: implementer DONE_WITH_CONCERNS (3b9c28d). Controller checked Google's page: macOS zips are commandlinetools-mac_x86_64-15859902_latest.zip and …mac_arm64…, hashes match the pins; the code used 'mac' → correction sent to the implementer before review.
Task 8: correction committed (1758256: mac_x86_64 / mac_arm64 names, exact-URL tests). Review dispatched (sonnet) over 9f7d3c3..1758256.
Task 8: review ✅ approved, 3 Minor. ⚠️ checked: `fs::remove` returns Ok(false) on NotFound; the caller skipping `install_tools` when `latest` exists is Task 9's (carried in its dispatch); the redirect question is acceptance E3.
Task 8: minor (deferred): M8-1 a failed delete of `.partial` on hash mismatch hides the exit-11 error; M8-2 status checked after a non-2xx body is streamed to disk; M8-3 `map_err` closure could be `Error::from`.
Task 8: complete (commits 9f7d3c3..1758256, review clean)
Task 9: dispatched (opus — the licence consent gate), BASE 1758256.
CI on 9a2f567: windows-2025 test fails — droidless-sdk jdk::tests::require_jdk_asks_java_home_when_path_java_is_apples_stub (jdk_test.rs:315 unwrap on 'no JDK found'; a macOS-simulated test on a Windows host). Everything else green. Queued: Task 6 fix round 2 (resume its implementer) once Task 9 lands.
Task 9: implementer DONE_WITH_CONCERNS (0684e02): added `Seams.platform` (Home: Linux x86-64); project = `droidless.yml` or `app/build.gradle(.kts)`; `--jdk` not recorded under `--download`; `CMDLINE_TOOLS_MB=182` a constant. Review dispatched (opus).
Task 6: fix round 2 dispatched (resumed implementer) for the windows-2025 failure, FIX_BASE 0684e02 (runs beside Task 9's review, which writes nothing).
Task 6: fix round 2 committed (1ca2c8e: PATH separator, slash and .exe suffix from places.platform.os; red test with Env reporting Windows). Pushed for CI; re-review dispatched.
Task 6: fix round 2/5 (1 addressed, 0 open — PATH lookup by the given platform; commits 0684e02..1ca2c8e); CI on fd58c7c confirms Windows (pending).
Task 9: review ❌ spec (Important: plain `setup` exits 10 on an unreadable droidless.yml / module build file / SDK listing — D40 allows only D8's 11), 8 Minor; D3 gates, `<data>/sdk` target, D39 `sdk.path`, `--dry-run` confirmed; `Seams.platform` justified.
Ruling: the JSON gains `sdkProblem`, `jdkProblem`, `projectProblem` and `next` — D40 promises "why none" and "the next command" and a `--json` consumer must see them — cost: four fields.
Ruling: `jdk.path` is recorded whenever `--jdk` is given and passes D10, with or without `--download` — D39 says it is "written by setup --jdk" — cost: one write.
Ruling: the 182 MB moves to `versions.env` as `SDK_CMDLINE_TOOLS_MB` on `SdkPins` — the size must move with the pinned build — cost: one key.
Task 9: minor (deferred): M9-4 setup repeats `Context::accept_licence`'s JSON refusal; M9-5 on macOS `require_jdk` may run `/usr/libexec/java_home` before D3's exit 23 (a read-only process, not a download or install); M9-6 outside a project the report says "Ready to build" misleadingly; M9-7 three test gaps; M9-8 `download()` is ~155 lines with repeated exits.
Task 9: fix round 1 dispatched (resumed implementer) with the Important and the three rulings, FIX_BASE 1ca2c8e.
Task 9: fix round 1 committed (3babf7b); 'SDK listing unreadable' under sdkProblem (accepted: it is about the SDK). Re-review dispatched over fd58c7c..3babf7b (FIX_BASE corrected: fd58c7c, Task 6's round 2 sat between).
Task 9: fix round 1/5 (4 addressed, 0 open — D40 exit 0 with problems; JSON why-none/next; jdk.path recorded; SDK_CMDLINE_TOOLS_MB; commits fd58c7c..3babf7b)
Task 9: minor (deferred): M9-9 an unreadable `local.properties` (not a mismatch) still propagates from `report` with a non-11 exit; M9-10 the dry-run test does not assert "Would set jdk.path".
Task 9: complete (commits 1758256..3babf7b, review clean)
CI on fd58c7c (Tasks 0–9 before Task 9's fix round, with Task 6 round 2): all green on four OSes.
Task 10: dispatched (opus — secrets and signing), BASE 3babf7b.
Task 10: implementer DONE_WITH_CONCERNS (2e97dc2): failure output quotes stdout+stderr (keytool/jarsigner print errors on stdout), passwords redacted first; added Resolver::resolve_outside_store; own error texts where D17–D22 give none; real-JDK tests passed on Temurin 21. Review dispatched (opus).
Task 10: review ✅ spec, 1 Important (`keystore_dir` accepts an existing `<state>/sign` that is shared, foreign-owned or a symlink — the only shield for keytool's 0644 files), 7 Minor. Beyond-brief choices accepted by the reviewer and the controller: stdout+stderr quoted with passwords redacted; `Resolver::resolve_outside_store`; own `[sign]` error texts.
Ruling: D21's "Failures are [sign] (14)" covers the unreadable input bundle (was 13) and the temp-keystore write (was 10) inside signing — folded into fix round 1 — cost: two mappings.
Task 10: ⚠️ carried: the `real-jdk` CI job is Task 18's (the real-JDK tests ran once on macOS/Temurin 21); the stale-keystore sweep at the start of `sign`, `signing …`, `clean` is Task 11's and later callers'.
Task 10: minor (deferred): M10-2 the alias lookup counts trusted-certificate entries as keys; M10-3 redacting every occurrence of a short password reveals it (redact only whole-token matches, or skip quoting for passwords under 8 chars); M10-4 long stderr can push the stdout cause out of the 20 lines; M10-5 paths in errors not `quoted`; M10-6 untested error paths; M10-7 the unused-workspace-dependency warning (clears in Task 11).
Task 10: fix round 1 dispatched (resumed implementer), FIX_BASE 2e97dc2.
Task 10: fix round 1 committed (6c0c8cd: keystore_dir via fs::check_private, 0700; Windows refuses a reparse point only; signing failures mapped to 14). Re-review dispatched.
Task 10: fix round 1/5 (2 addressed, 0 open — private keystore dir via fs::check_private; signing failures exit 14; commits 2e97dc2..6c0c8cd)
Task 10: complete (commits 20e50a0..6c0c8cd, review clean)
Task 11: dispatched (sonnet), BASE 6c0c8cd.
Task 11: BASE corrected to 4c34a1f (the ledger commit landed before dispatch).
Task 11: implementer DONE_WITH_CONCERNS (d747c3b): create/import also refuse an existing stored <entry>_PASSWORD; --dry-run finds no JDK; added Context::ask_secret; setup::places/jdk_minimum pub(super). Review dispatched (opus).
Task 11: review ❌ spec, 2 Important, 8 Minor. I1: an environment `<entry>_PASSWORD` (D22's import input) shadows the new password stored per D20 → every later sign/export fails. I2: `refuse_existing` uses `locate`'s developer fallback → `create --developer 123` refused over the bare key, and its fix tells the user to delete the shared key (brief-induced).
Ruling: D20/D22 conflict — `import` reads the source file's passwords from `DROIDLESS_IMPORT_STORE_PASSWORD(_FILE)` and `DROIDLESS_IMPORT_KEY_PASSWORD(_FILE)` (else the terminal), never the names the resolver reads for the stored result; `create` and `import` refuse while `<entry>`, `<entry>_FILE`, `<entry>_PASSWORD` or `<entry>_PASSWORD_FILE` is set — a CI user following D22 would otherwise store a key nothing can open — cost: two new variable names; Task 19's docs must use them (carried).
Ruling: the "is this name taken" check reads the exact `EntryName` in the store's list; `locate` stays for reading — the fallback is right for resolution and wrong for collision — cost: none.
Task 11: minor (folded into round 1): M11-1 "Register it in Play Console" text reworded to Play's real flow (first bundle sets the key; existing app: upload-key reset with the exported certificate).
Task 11: minor (deferred): M11-2 `import --dry-run` reports `alias: "upload"` when unknown; M11-3 default dname swallows errors; M11-4 untested paths; M11-5 export-exists test asserts only code != 0; M11-6 `show` omits alias when neither config nor field has it; M11-7 dry runs still run `keystore_dir`/`sweep_stale` (may create the dir); M11-8 `signing.rs` reaches into `setup::{jdk_minimum, places}`.
Task 11: fix round 1 dispatched (resumed implementer), FIX_BASE d747c3b.
Task 11: fix round 1 committed (a504511). Re-review dispatched.
Task 11: fix round 1/5 (3 addressed, 0 open — import's own password names and the shadowing refusal; exact-name collision check; Play Console text; commits d747c3b..a504511)
Task 11: minor (deferred, fix in the final wave): M11-9 `DROIDLESS_UPLOAD_KEY_PASSWORD(_FILE)` is not in create/import's refusal list — a stale value pairs with the new single-password key at sign time; add it.
Task 11: complete (commits 4c34a1f..a504511, review clean)
Task 12: dispatched (sonnet), BASE 50f3c9f.
Task 12: implementer DONE_WITH_CONCERNS (a6e3aed): appSigning already generated; enroll omits pemUploadCertificate when no key is stored and none is given; --kms-key shape checked (usage). Review dispatched (sonnet).
Task 12: review ✅ spec, 1 Important (the irreversible-call question cuts the KMS key at 80 chars, hiding the version), 6 Minor. Omitting `pemUploadCertificate` with no stored key: valid (discovery doc does not require it; D23 defaults it only when stored).
Task 12: minor (deferred): M12-1 the `--kms-key` shape check is an unrequested extra (keep: a usage error before an irreversible call is cheap); M12-2 doc says `config` stage for a >1 MiB file, code says `usage`; M12-3 edge-case tests missing; M12-4 the upload entry resolved twice; M12-5 size checked then read (a growing file truncates silently); M12-6 the unknown-reason test was never red for the right reason.
Task 12: fix round 1 dispatched (resumed implementer), FIX_BASE a6e3aed.
Task 12: fix round 1/5 (1 addressed, 0 open — the whole KMS key in both questions; commits a6e3aed..70d1c61)
Task 12: minor (deferred): M12-7 `kms_key` checks only the `/` shape; inner whitespace is folded by `quoted`, so the question could show a key slightly unlike the one sent — refuse whitespace in `--kms-key`.
Task 12: complete (commits 50f3c9f..70d1c61, review clean)
Task 13: dispatched (sonnet), BASE 057e2fa.
Task 13: implementer DONE_WITH_CONCERNS (89f7fe3): verify_built's fix text cannot name <module> (takes none); added gradle_failed(status). Review dispatched (opus — the init script runs inside the user's Gradle).
Task 13: review ❌ spec, 1 Important (relative `--project` → wrong wrapper and a non-absolute `--init-script`, against D14), 7 Minor.
Ruling: `verify_built` takes `module: &str` so D13's fix names the module — the plan's signature left it out; D13's text needs it — cost: one parameter.
Task 13: minor (folded into round 1): M13-1 two errors with no fix (golden rule 8); M13-2 `input` joins `stage.json`'s `output.file` unvalidated.
Task 13: minor (deferred): M13-4 `find_output` joins `variant` unvalidated; M13-5 a `version_code` above i32::MAX renders as a Groovy Long (Play's ceiling 2100000000 is below it — check the ceiling is enforced before the init script); M13-6 test gaps on `input`; M13-7 the unused-workspace-dependency warning until Task 14.
Task 13: fix round 1 dispatched (resumed implementer), FIX_BASE 89f7fe3.
Task 13: fix round 1 committed (e56e1ee). Re-review dispatched.
Task 13: fix round 1/5 (4 addressed, 0 open — absolute project and init-script paths; module in D13's fix; rule-8 fixes; plain-name `output.file`; commits 89f7fe3..e56e1ee)
Task 13: minor (deferred): M13-8 the relative-project test's temp dir sits in crates/droidless-build (a SIGKILL could leave it untracked; tempfile names `.tmp*` are not ignored); M13-9 `canonicalize` gives `\\?\` paths on Windows, which cmd.exe refuses as a working directory — moot while D11 refuses native Windows builds (M7b runs Gradle inside a Linux container).
Task 13: complete (commits 057e2fa..e56e1ee, review clean)
Task 14: dispatched (opus — integration across sdk, build, store, play), BASE 818f2a6.
Task 14: implementer DONE_WITH_CONCERNS (05f9dfb): check.json holds the whole BundleInfo; kept copy hash-checked (own error text); check refuses --config like upload; check --bundle inside .droidless/build/check/ is deleted by begin (unhandled); build --dry-run skips the wrapper check. Review dispatched (opus).
Task 14: review ✅ approved, 7 Minor; the reviewer accepted every beyond-brief choice (name dropped when not literal; whole BundleInfo in check.json; kept-copy hash check; check refuses --config). ⚠️ carried to Task 16: `run` refuses `--config` up front, as `check` now does.
Task 14: minor (deferred): M14-1 `build --dry-run` does not check for the wrapper; M14-2 `check --bundle` inside `.droidless/build/check/` is deleted by `begin` before the copy; M14-3 `keep_bundle`'s mismatch branch untested; M14-4 "no request" asserted with `home.calls()`, which hides the token POST; M14-5 check.rs leans on build.rs helpers; M14-6 check's stage.json `input.file` is a path, not a name; M14-7 coverage gaps.
Task 14: complete (commits 818f2a6..05f9dfb, review clean)
Task 15: dispatched (sonnet), BASE 5e67b8b.
Task 15: implementer DONE_WITH_CONCERNS (8afa662): renamed the dry-run upload test (name collision); sign --dry-run's alias from droidless.yml else 'upload'. Review dispatched (opus).
Task 15: review ✅ spec, 1 Important (the keystore-byte leak check cannot fail: every 8-byte window holds non-UTF-8 bytes; the base64 leak is untested), 11 Minor. The report's "name collision" reason was false (the rename stands).
Task 15: minor (deferred): M15-1 dry run can name the wrong alias; M15-2 a dry run with no password exits 0 (should report the key not ready); M15-3 `origin()` duplicates the origin mapping; M15-4 a failed `finish` leaves the partial (as Task 13); M15-5 upload.json records a full machine path; M15-7 failure test checks `sign/` but not `sign.partial`; M15-8 keystore removal not shown to have existed; M15-9 success tests never check output for the password; M15-10 doc line too long; M15-11 test style.
Task 15: fix round 1 dispatched (resumed implementer), FIX_BASE 8afa662.
Task 15: fix round 1/5 (1 addressed, 0 open — the leak check can fail, proven red with a deliberate base64 leak; commits 8afa662..d2e8f18)
Task 15: complete (commits 5e67b8b..d2e8f18, review clean)
Task 16: dispatched (opus implementer), BASE f7d905a.
Task 16: implementer DONE_WITH_CONCERNS (2aca041): dry run fails on a missing SDK/JDK/key; Windows refused only when the range holds prepare/build (D11 says run); out-of-range flags ignored; upload in stages and top level; app.rs, build_tools and located_key touched. Review dispatched (opus).
Ruling: the controller fixed the Windows failure in gradle_test.rs (a joined 'app/build/…' path in the expected message) itself — a one-line test-only change, cheaper than a dispatch — cost: none beyond an unreviewed test edit, to be seen by the final review.
Task 16: review ❌ spec, 2 Important (Windows-unsafe run tests: gradlew-only fixture, bare keytool/jarsigner names; run not refused on Windows per D11), 5 Minor.
Ruling: `run` on Windows is refused up front whatever the range (D11 literal) — D11 names `run` and D26's `run --from sign` CI step runs on Linux; Windows users run check/sign/upload directly — cost: a Windows user types three commands instead of one.
Ruling: `run --dry-run` fails with the stage's own error when the SDK, JDK or key is missing, as build/sign --dry-run do — consistency with Tasks 14–15 — cost: a dry run reports one missing piece at a time.
Task 16: fix round 1 dispatched (resumed implementer), FIX_BASE 4d2a214; also audits Tasks 14–15 tests for Windows-unsafe patterns hidden by nextest fail-fast.
CI 4d2a214: windows test fails in build_test.rs (Task 14: build_is_exit_12_when_gradle_fails, …_code_gradle_wrote_differs, …_no_credential_or_upload_key…); routed into Task 16 fix round 1's audit.
Task 16: fix round 1 returned (8aaca80): run refused on Windows up front; 8 build_test + 3 run_test Gradle tests Unix-only; upload_test path by components.
Task 16: minor (deferred): M16-1 the dry run checks less than the stages do; M16-2 run.rs `BUILT` restates the build directory and BUNDLE; M16-3 flags of stages outside the range are ignored silently; M16-4 multi-segment joins in run_test.rs; M16-5 registry test green on first run unlabelled. Out of scope (re-review): `with_tools()` fixtures unchecked for `.exe` on Windows — CI decides.
Task 16: fix round 1/5 (2 addressed, 0 open; commits 4d2a214..8aaca80)
Task 16: complete (commits f7d905a..8aaca80, review clean; Windows CI on 8aaca80 pending)
Task 17: dispatched (sonnet implementer), BASE 8aaca80.
CI 8aaca80: green on all four OSes (Tasks 0–16).
Task 17: implementer DONE (401b1b8): BuildDir::root(), type_name/DEFAULT_MODULE/DEFAULT_VARIANT pub(super), private human_size; sweep on every non-dry clean. Review dispatched (sonnet).
Task 17: review ✅ spec, approved, 0 Critical, 0 Important, 5 Minor.
Task 17: minor (deferred): M17-1 three duplicated json! bodies in clean.rs; M17-2 a "no" to clean --all also skips the build directory and the sweep; M17-3 inspect's project() too long; M17-4 --sdk/--jdk ignored silently with a file; M17-5 inspect.rs:559 serialization error has no fix (rule 8 — final wave must fix).
Task 17: complete (commits 613bfb4..401b1b8, review clean)
Ruling: Task 18's implementer may download the official Gradle distribution into scratch (SHA-256 checked against gradle.org) to generate the wrapper, since no Gradle is installed here — the brief requires `gradle wrapper` with a checked sum — cost: one verified download, nothing committed but the wrapper.
Task 18: dispatched (opus implementer), BASE 401b1b8.
Task 18: implementer DONE_WITH_CONCERNS (634d6ad): AGP 9.5.3 / Gradle 9.6.0; distribution and wrapper jar sums match gradle.org; runner image 20261122.23.1 lists android-36 and build-tools 36.0.0; sample never built (D33); added .gitattributes/.gitignore. Review dispatched (sonnet); pushed to run real-jdk.
Task 18: review ✅ spec, approved, 0 Critical, 0 Important, 2 Minor.
Task 18: minor (deferred): M18-1 no pipefail on `setup --json | tee`; M18-2 add-mask note.
Task 18: complete (commits 401b1b8..634d6ad, review clean; real-jdk on CI pending)
Task 19: dispatched (sonnet implementer), BASE d16306d.
Task 19: implementer DONE_WITH_CONCERNS (601059a): examples illustrative; extra plan/code differences listed in its report. Review dispatched (sonnet).
Task 19: review ✅ spec, approved, 0 Critical, 0 Important, 5 Minor (32 claims sampled).
Task 19: minor (deferred): M19-1 setup.md says the tools archive limit is 2 GiB, code is 1 GiB (install.rs:21-24) while D31 says 2 GiB — final wave settles code vs doc; M19-2 enroll's --entry/--sdk/--jdk missing from the table; M19-3 no Windows data directory; M19-4 run JSON example and dry-run claim; M19-5 security.md says clean sweeps first (it sweeps last), and upload-key show does not sweep.
Task 19: complete (commits d16306d..601059a, review clean)
Final review: dispatched (opus), MERGE_BASE 3557e80.
CI d16306d: real-jdk green on ubuntu and windows; macos cancelled with no steps (superseded by the fbbdb79 push, cancel-in-progress); the fbbdb79 run decides.
Final review: With fixes — 0 Critical, 3 Important (I1 locked vault: sign/run/build registered Never end in a bug error; I2 a symlinked .droidless lets clean and the stages delete outside the project; I3 password redaction can reveal the password, M10-3 escalated), 5 new Minor; must-fix minors M3-2, M3-3, M11-9 (wider), M17-5 (inspect.rs:48), M19-1, M19-5.
Ruling: `build`, `sign` and `run` become `MayAsk` so a locked vault asks for its passphrase as `export` does (pre-flight ruling 18) — a locked store is ordinary, not a bug — cost: under --no-input a locked store is exit 23, not a run.
Ruling: the tools archive limit stays the code's 1 GiB and D31's 2 GiB is amended in the docs — stricter is safer and the archive is ~180 MB — cost: a future archive over 1 GiB is refused until the constant is raised.
Final fix wave: dispatched (opus), FIX_BASE fbbdb79.
CI fbbdb79: all non-macOS jobs green (real-jdk ubuntu+windows); every macos-15 job cancelled unacquired ('not acquired by Runner of type hosted', GitHub macOS capacity) — not a code failure; the fix-wave push reruns them.
Final fix wave: returned DONE_WITH_CONCERNS (fbbdb79..5b7fe12, 13 commits): I1–I3, M3-2, M3-3, M11-9 (resolve_upload_key), M17-5, M19-1, M19-5, new Minors 1, 2, 4, 5 fixed; open: new Minor 3 (custom uploadKey name scrubbing), upload still Never with a locked vault. Re-review dispatched (opus).
Ruling: run on Linux arm64 is refused only when its range holds prepare or build (fix-wave new Minor 2) — D11 says native builds are refused there while check, sign and upload work — cost: none known; it matches the D11 sentence for aarch64.
Ruling: `upload` stays `Never` in M7a and moves to M7b's pre-flight as a carried item (make it MayAsk) — it is M5's command, unchanged here, and `run` (now MayAsk) covers the pipeline — cost: a standalone `upload` with a locked vault still ends in the "report this as a bug" error until M7b.
Ruling: fix-wave new Minor 3 (a custom signing.uploadKey name not scrubbed from keytool/jarsigner/sdkmanager/java_home environments) is carried to M7b's pre-flight — it needs a scrub list threaded through four public functions — cost: a user who names the key's entry unusually could pass it to those children's environment until M7b.
Final re-review: every reported fix addressed; 1 new Important N1 (M11-9's change ignores DROIDLESS_UPLOAD_KEY_PASSWORD for a raw JKS stored with `secrets import`, which docs/secrets.md and provision.md recommend — unsignable if its key password differs); 2 docs Minors.
Ruling: N1 is fixed in a narrow second round although the wave allows one — it is a regression the wave itself made, on a documented path — cost: one small extra round; the variable is ignored only for entries carrying droidless's certificateSha256.
Ruling: the re-review's out-of-scope note (a repository can commit a "checked" bundle under .droidless/build/check/ that `sign` then signs) is carried to M7b's pre-flight with the other two carried items — low likelihood, and M7b touches CI's path — cost: until then, signing a hostile clone's committed check/ output is possible without `run`.
Final fix round 2: dispatched (resumed fixer), FIX_BASE 5b7fe12.
CI 5b7fe12: green everywhere, including real-jdk on ubuntu, macos and windows (E1's CI half); sample skipped (D33).
Final fix round 2: returned (5b7fe12..489d9dd): N1 fixed (certificateSha256 gate, red tests), jarsigner fix names upload-key import, N2/N3 docs. Scoped re-review dispatched (sonnet).
Final re-review round 2: all addressed, no new Critical/Important. M7a's final review is clean (commits fbbdb79..489d9dd). The plan's D31 now says 1 GiB.
M7a: complete. Next: M7b on the same branch and PR #7 (ledger m7b-docker.md, pre-flight first). Carried to M7b's pre-flight: `upload` MayAsk with a locked vault; custom signing.uploadKey name scrubbing; a committed .droidless/build/check/ bundle signed by `sign`.
