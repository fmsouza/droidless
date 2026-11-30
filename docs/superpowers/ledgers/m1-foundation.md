# SDD ledger — plan: docs/superpowers/plans/2026-11-30-m1-foundation.md

Spec: docs/superpowers/specs/2026-11-30-droidless-design.md (reachable).
Workspace: main checkout, branch build/foundation (fresh repo; no separate worktree needed).

## Pre-flight scan
| Rows | Produces / consumes | Found |
|---|---|---|
| T2 → T3..T8 | crates, workspace deps, lints | ok; members add their own deps as used |
| T3 → T5,T6,T7,T8 | Stage, Error, Result | ok; T7 asserts "[input] … — pass --yes" matches T3 label "input" |
| T4 → T10 rule 6 | Secret | ok |
| T5 core ↔ testkit | testkit depends on core; core has no dev-dep on testkit | ok (plan text says so) |
| T5 → T9 | restricted calls in time.rs/env.rs/process.rs/main.rs | ok |
| T6 → T8 | Ui, OutputMode | ok |
| T8 tests/cli.rs ↔ T9 lanekeep no-unwrap | tests/ use unwrap; bucketkeep's allow is only `**/*_test.rs` | CONFLICT → ruling 1 |
| T8 assert_cmd `Command::cargo_bin` | may be deprecated in current assert_cmd → -D warnings | ruling 2 |
| T9 machete ↔ T2 workspace deps | machete checks member deps only | ok |
| T9 docs recipe ↔ T10 | docs recipe lists AGENTS.md etc. that exist only after T10 | ruling 3 |
| T11 → T12 | ci job names title, ci | ok |
| each task self-consistency | T3..T8 tests vs interfaces | ok |

Ruling 1: lanekeep no-unwrap allow list adds `crates/*/tests/**` — integration tests are tests — cost if wrong: none.
Ruling 2: use whatever non-deprecated binary lookup current assert_cmd offers (e.g. `cargo_bin!`) — the plan's intent is "run the built binary" — cost: none.
Ruling 3: in T9 the docs recipe lists only files that exist then; T10 adds AGENTS.md, CONTRIBUTING.md, SECURITY.md to it — cost: none.

## Tasks
Task 1: complete (controller setup, commit d2c5a69)
Task 2: complete (commits d2c5a69..530be88, review clean)
Task 3: complete (commits 530be88..7b373fa, review clean; 2 minor noted: Error::new/Result docs, Error::exit_code delegation untested)
Ruling 4: cargo 1.100 warns `unused_workspace_dependencies` and a redundant `homepage`; the unused ones resolve as Tasks 5-8 use them. Task 9 removes `homepage` if still warned and the gate must build with no cargo warning — output must be pristine — cost: none.
Task 4: complete (commits 7b373fa..5095130, review clean; zeroize must be on the approved list in Task 9)
Task 5: complete (commits 5095130..09aed07, review clean). Parked minors for M2 hardening: child_env DROIDLESS_ prefix match is case-sensitive (Windows env names are not); no test proves SystemProcessRunner clears env; start_error public (consider doc(hidden)).
Task 6: complete (commits 09aed07..67be636, review clean; minors: duplicated json map_err, render_json failure path untested)
Task 7: complete (commits 67be636..d78d048, review clean)
Task 8: complete (commits d78d048..fa0de31, review clean). Parked for M2 (first subcommand): `droidless --json` with no command exits 0 silently — make a command required; route --help writes through the same BrokenPipe helper.
Task 9: review Approved with 1 Important (plan-mandated): restricted calls bypassed via `use` imports.
Task 9: Ruling: add `lanekeep/no-restricted-imports` entries mirroring the restricted calls (std::process::Command, std::process::exit, std::thread::sleep, std::env::var*, std::env::args*, SystemTime/Instant) with the same allowances, plus a bad fixture — the spec says these seams are enforced; a bypass by the usual import form voids it — cost if wrong: a few config lines.
Task 9: minor (deferred): `*process::Command::*` also matches droidless's own process::Command seam (bites inside droidless-core only).
Task 9: minor (deferred): test-aaa fixtures use #[tokio::test]; droidless has no async runtime.
Task 9: minor (deferred → M2): deny.toml dropped ISC, BSD-3-Clause, CDLA-Permissive-2.0; M2 must add them back when rustls/webpki-roots arrive.
Task 9: minor (deferred): docs/architecture.md states "core depends on no other droidless crate, not even for tests" — a rule the spec doesn't state.
Task 9: fix round 1/5 (1 addressed, 0 open; commits 8b3690e..faaf0dc). New project rule droidless/restricted-imports; selftest .expect lookup fixed.
Task 9: complete (commits fa0de31..faaf0dc, review clean after 1 round)
Task 9: minor (deferred): `use std as s;` rename not covered.
Task 10: complete (commits faaf0dc..631ee4d, review clean)
Task 11: complete (commits 631ee4d..f9ebe4a, review clean). Check on first GitHub run: cargo-nextest@0.9.140 / cargo-machete@0.9.2 install; lanekeep + security advisories jobs may need `rustup toolchain install`.
Task 12: Ruling: only Step 1 (scripts/github-settings.sh) now; Steps 2-7 (create public repo, push, PR, settings, merge, acceptance) deferred to the owner at the end — outward-facing.
Task 12 Step 1: complete (commit f9ebe4a..d90e8e8). Ruling: its review is folded into the whole-branch review (one 1-file script) — cost if wrong: none beyond a later fix.
Task 12: note for M10: github-settings.sh's tag-ruleset comment promises nightly.yml's plan job refuses to release when the latest v* tag has no GitHub release — M10 must implement that.
Final review (fable, d2c5a69..d90e8e8): Ready with fixes. 0 Critical, 10 Important, minors. Fix wave A1-A7 (brief: final-fix-brief.md) FIX_BASE d90e8e8: clippy per OS, stdio restriction, env::* readers, redacting Debug, vuln reporting + settings hardening, .gitattributes, yaml/docs globs.
Ruling: Important 5 (Windows env case), 6 (ProcessRunner extension), 7 (wire --no-input/--json), 8 (secret-fields vocabulary), the std::fs restriction and the remaining gate holes go to M2's opening hardening task, not M1's fix wave — they need M2 design decisions (session, Credential Manager, config) — cost if wrong: M1 merges with known gaps that no M1 code exercises.
Ruling: ledger triage per final review: close T3 exit_code-untested (covered), T9 architecture.md (plan states it), T9 `use std as s` (call rule catches it); keep start_error public (testkit needs it) — cost: none.
Fix wave: commits d90e8e8..dc81341 (8), DONE_WITH_CONCERNS: new restricted-macro-calls rule (list duplicated), clippy moved to test matrix, SystemProcessRunner keeps derive, globstar docs glob. Scoped re-review dispatched.
Final re-review: A1-A6 ADDRESSED, A7 PARTIAL. N1 Important (globstar breaks `just check` on stock macOS bash 3.2), N2 Important (macro-call list duplicates no-restricted-calls, unguarded), N3/N4 minor.
Ruling: N1 and N2 get one small mechanical follow-up commit pair (portable docs file list; a drift check between the two lists), outside the "one fix wave" rule — N1 breaks the gate for every contributor on stock macOS, N2 is a silent hole the moment one list is edited; both are config-sized — cost if wrong: two unreviewed-by-a-second-pass commits (verified by `just check` under /bin/bash).
Ruling: N3 (regex misses value-position paths, parenthesised callees, raw idents) parked to M2's gate-holes item; N4 accepted (ubuntu test leg runs the identical clippy line) — cost: an exotic spelling can bypass until M2.
M1: complete locally at 19cb6e3. Workspace kept until the owner merges (final-review says delete after merge).
