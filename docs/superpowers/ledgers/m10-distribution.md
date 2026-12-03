# SDD ledger — plan: docs/superpowers/plans/2026-12-02-m10-distribution.md

Branch m10/distribution from c14d362 (M9 merged, #9). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-02-m10-distribution/. Contracts: docs/superpowers/agents/.

Plan written by an opus subagent (commit 8b98449; 10 tasks, 0–9; decisions D1–D20; acceptance I1…). Hand-written packaging (D1); nightly as in bucketkeep (D2); the first release is the owner's dispatch with publish=false by default (D3).
Ruling: no task pushes a tag, creates a release or changes a repository setting; the first real publish (I5) waits on the owner's explicit yes — publishing is outward-facing and the owner authorised PRs and merges, not releases — cost: the first release waits for the owner.
Pre-flight: dispatched (opus).
Pre-flight: [m10-distribution-preflight.md](m10-distribution-preflight.md) — 33 pair rows, 12 task rows; 1 plan-breaking, 11 must-amend, 15 minor. Safety checks hold: nothing publishes without the owner (the schedule with no tag skips package and publish; a dispatch defaults to the dry run), and the six action SHAs resolve to their tags.
Ruling: every proposed amendment (1–12 and the minors) is accepted as the scan words it, applied to the plan marked "(pre-flight N)" — each is grounded in a reproduced failure or in the spec — cost: the plan text grows.
Ruling (pre-flight 6): `install.ps1 -Uninstall` removes only the files the installer owns (as install.sh owns three paths), never the whole directory — a custom -Prefix can hold user data — cost: an empty directory may stay.
Ruling (pre-flight 12): get-started documents the service-account path only; Task 9 amends the spec's get-started lines to mark `auth login` (the session path) as M6 — the docs describe what exists — cost: one spec line.
Ruling (pre-flight 1): droidless-core and droidless-sys are packaged together (`cargo package -p droidless-sys -p droidless-core --locked`), and architecture.md records the edge — verified by the scan — cost: none.
Pre-flight amendments applied (commit cbbab82). The scan's refusal of an install.ps1 prefix inside droidless's data directory is kept.
Task 0: implementer dispatched (opus, agent a85051cb83b7d99ab), BASE cbbab82.
Task 0: implementer DONE_WITH_CONCERNS (commits 36f570b, 24f7f53, f54eb95). The docs-index failure it saw was the controller's (M10 plan and ledger unlinked), fixed. Reviewer dispatched (opus), asked to check Google's soft-delete of providers against the drift fix text.
Task 0: review ✅ spec, needs fixes (C0 I2 M4). I1: macOS RENAME_EXCL has no fallback on exFAT (ENOTSUP, reproduced). I2: the drift fix "delete the provider github" is a dead end (Google soft-deletes providers for 30 days).
Ruling: the trust drift fix tells the user to update the provider's attribute condition (`gcloud iam workload-identity-pools providers update-oidc …`), not to delete it — this overrides D15's text (pre-flight 14) — Google's docs say a deleted provider's ID is blocked for 30 days — cost: none.
Task 0: fix round 1/5 dispatched (I1, I2, all Minors).
Task 0: fix round 1/5 (commits 632401c..5ef46f4; just check green, 3211 tests). The Windows `\\?\` long-path Minor is skipped (MAX_PATH documented). Plan D15 and D17 amended to match.
Ruling: the older trust fixes that say "remove it in the Cloud console" (another issuer, another claim mapping, a disabled pool or provider) are parked for the final review — they are M2b text with the same 30-day dead end — cost: a misleading fix until then.
Task 0: re-review clean. complete (commits 36f570b..5ef46f4, review clean)
Task 1: implementer dispatched (opus, agent a6978fd3da22e8d1e), BASE c04d88d.
CI on 5456a85: every Linux and Windows job green (including the Windows rename and junction tests); the three macos-15 jobs got no runner (0 steps). Re-checked by the next push.
Task 1: implementer DONE_WITH_CONCERNS (commit b69f5b6; 9/9 script tests on macOS, 10/10 in a Linux container; just check green). CI must show scripts (ubuntu-24.04) and scripts (macos-15) green. Reviewer dispatched (sonnet).
Task 1: review ✅ spec, needs fixes (C0 I1 M7; I1: stamp-version.sh has no rollback). Fix round 1/5 dispatched.
CI on 91f95fc: all green except test (macos-15), no runner (0 steps); re-run.
Task 1: fix round 1/5 (commits 144c9db, 85e8b32; 18/18 macOS, 19/19 Linux script tests). Minor 7 (non-atomic write) left with a reason. Re-review dispatched (sonnet).
Task 1: re-review clean; three non-blocking notes parked for the final review (the trap is set after the backup cp; restore under set -e with a read-only Cargo.toml; a non-ASCII ellipsis in check-image-sdk-free.sh).
Task 1: complete (commits b69f5b6..85e8b32, review clean)
Task 2: implementer dispatched (sonnet), BASE 85e8b32.
Task 2: implementer DONE_WITH_CONCERNS (commit c9d3618; 10/10 script tests). Controller fetched the public licence texts: the three Rust files match tag 1.100.1 byte for byte; musl 1.2.5's COPYRIGHT is vendored (sha256 f9bc4423…); linux-keyutils' vendored Apache text did not match its stated source, so it is replaced by the repository's LICENSE-APACHE (identical to apache.org's, cfc7749b…). All four targets now produce notices.
Task 2: review ✅ spec, approved (C0 I0 M5, deferred to the final review). The musl text was fetched from upstream by the controller, so it is verified.
Task 2: complete (commits c9d3618..732acf0, review clean)
Task 3: implementer dispatched (sonnet), BASE 732acf0.
CI on 5eda509: all green including scripts (ubuntu, macos) except real-jdk (macos-15), where setup-java timed out on Adoptium's API; re-run.
Task 3: implementer DONE_WITH_CONCERNS (commit 59b3080; 17 shell tests). The GNU tar branch first runs in CI. Reviewer dispatched (sonnet).
Task 3: review ❌ spec, needs fixes (C0 I1 M7; I1: a stray non-archive file in dist/ is not refused, Review Focus 3). Fix round 1/5 dispatched.
Task 3: fix round 1/5 (commit 2594872). Re-review: clean. New Minor parked for the final review: release-assets.sh admits a symlink or directory named SHA256SUMS, install.sh or install.ps1 (cp writes through the link).
Task 3: complete (commits 59b3080..2594872, review clean)
Task 4: implementer dispatched (opus), BASE 2594872.
Task 4: implementer DONE_WITH_CONCERNS (commit 5b180f1; 24/24 under dash, macOS sh and bash 3.2).
Ruling: install.sh as root on macOS is refused only for the default prefix ($HOME/.local); sudo with an explicit --prefix (e.g. /usr/local) is allowed — D9 is silent and that is the usual use of sudo — cost: none.
Task 4: reviewer dispatched (opus); asked to check wget's --secure-protocol=TLSv1_2 (floor or pin).
CI on 65b41de: scripts (ubuntu-24.04) failed shellcheck 0.9.0's SC2015 on four 'A && B || C' lines that 0.11.0 accepts; rewritten as ifs by the controller.
Task 4: review ✅ spec, needs fixes (C0 I1 plan-mandated, M7). I1: GNU wget's --https-only applies only to recursive downloads, so a redirect to http is not refused.
Ruling: wget stays; install.sh runs it with --server-response and refuses (deleting the file) if any Location hop is not https, before anything downloaded is used — curl is often missing on minimal Debian, and the sums come from the same base, so a downgrade must be refused, not just warned about — cost: a log parse in the script. D9 is amended in the final docs.
Ruling: wget's --secure-protocol=TLSv1_2 stays — it is a floor on OpenSSL and GnuTLS builds (the reviewer read the source) — cost: an exact pin on LibreSSL builds.
Task 4: fix round 1/5 dispatched.
Task 4: fix round 1/5 (commit 169b824). Re-review (opus): all addressed; the redirect check holds under macOS awk, BusyBox and mawk. Two new Minors (retries and a quiet wgetrc are refused with a misleading message; locale not forced): fix round 2/5 dispatched.
CI: no Actions run was created for e8dd15e (GitHub missed the event); the next push re-triggers.
CI on e8dd15e: scripts (macos-15) failed package-sums' bash-3.2 regex (${ext//./\.} inside quotes is literal under 3.2); fixed by the controller, and test-scripts now also runs every test under /bin/bash 3.2 where present.
Task 4: fix round 2/5 (commit 8c42dbe; 37/37 under dash and bash 3.2). Re-review dispatched (sonnet).
Task 4: re-review of round 2 clean.
Task 4: complete (commits 5b180f1..8c42dbe, review clean)
Task 5: implementer dispatched (opus), BASE d9187ff.
CI: GitHub Actions major outage (githubstatus.com) — no run created for d9187ff. Local work continues; CI is re-triggered after recovery.
Task 5: implementer DONE_WITH_CONCERNS (commit 6c9d924). No PowerShell exists on this machine, so the .ps1 files first run in CI's Windows legs (5.1 and 7); Actions is still in an outage. Reviewer dispatched (opus) meanwhile.
Task 5: review ✅ spec (3 ⚠️), approved on the condition that the two Windows legs pass (C0 I0 M9; the Minors go with the first Windows CI fix round, or to the final review). Routed: Task 6's install legs set DROIDLESS_ALLOW_ELEVATED=1; Task 8's docs say HttpWebRequest (not Invoke-WebRequest) and give the TLS 1.2 prefix for `irm | iex` on Windows PowerShell 5.1.
Task 5: complete pending CI (commit 6c9d924).
Task 6: implementer dispatched (opus), BASE 256e720.
Task 6: implementer DONE_WITH_CONCERNS (commit ae2cb97; actionlint, lanekeep and shellcheck clean; the Alpine step ran in a local container). The first real run waits on Actions. Reviewer dispatched (sonnet).
Task 6: review ✅ spec, approved (C0 I0 M1: matrix output merging, to watch on the first run). The ⚠️ on D6(b) in the non-Alpine install legs is checked by the controller: verify-release.sh and verify-release.ps1 both run the strings check.
Task 6: complete pending CI (commit ae2cb97).
Task 7: implementer dispatched (opus), BASE e6338ee.
Task 7: implementer DONE_WITH_CONCERNS (commit a5cbadb; 22 release-plan tests, under bash 5 and 3.2). Reviewer dispatched (opus).
Task 7: review — spec compliant; quality needs fixes (Critical 0, Important 1, Minor 4). Fix round 1 dispatched: a lower hand-pushed tag lets git-cliff propose a version below the latest tag.
Task 7: minor (deferred): `grep -q` under pipefail gives a SIGPIPE false negative (fails closed); the tag lookup's `|| true` hides `git tag` failures (fail open with first_version).
Task 7: minor (deferred): `gh attestation verify` not bound to the commit (`--source-digest "$SHA"`).
Task 7: minor (deferred): no test for a dry-run dispatch on the tag path, or for `gh release view` answering another tag.
Task 7: minor (deferred): a failure of `git cliff --bumped-version` or `gh api …/runs` exits without a `release-plan:` line.
Task 7: fix round 1/5 (1 addressed, 0 open — version below the latest tag refused; commits a5cbadb..5ba1367)
Task 7: minor (deferred): the nearest-tag release check uses `git describe --match 'v[0-9]*'`, looser than cliff.toml's tag pattern; a pre-release tag nearest HEAD skips it.
Task 7: complete (commits e6338ee..5ba1367, review clean after 1 fix round)
Task 8: implementer dispatched (sonnet), BASE 5ba1367
CI run 46938825425 (e6338ee, partial: Actions outage, macOS legs never started): two first-run failures, to fix after Task 8 (one writer at a time):
- scripts (ubuntu-24.04): install.sh test `prints_the_prefix_as_it_is_when_it_holds_a_backslash` fails under dash (/bin/sh): a prefix holding `\n` is mangled before tar's `-C` (likely `echo` or `printf "$var"` interpreting escapes; macOS sh is bash and passes).
- package / build (windows-x86_64): package check says `share/droidless/VERSION is not "0.0.0-dev" and a newline` (likely CRLF or a missing newline written under Git Bash on Windows).
Task 8: implementer DONE_WITH_CONCERNS (commit d24aa3a; just docs passes). Concerns: DRIFT_FIX still says remove (parked for final review); get-started/README 'not released yet' are Task 9; no Linux kernel floor named; 'attestations may exist for assets never published' is the implementer's reading. Reviewer dispatched (sonnet). CI first-run fix dispatched (sonnet), BASE d24aa3a.
Task 8: review — spec ❌ (1), quality needs fixes (C0 I1 M6). Important: security.md:507 says the trust pins the repository's name; D15 pins name and numeric ID. Fix round 1 waits for the CI fix agent (one writer at a time).
Task 8: minor (deferred): cloud.md quotes DRIFT_FIX's "remove it in the Cloud console" right after saying not to delete the provider (goes with the parked DRIFT_FIX code change).
Task 8: minor (deferred): "first release waits on the maintainer" wording also in README.md, AGENTS.md:4, docs/README.md:3; maintainers.md's removal list names only install.md (Task 9 / program.md).
Task 8: minor (deferred): maintainers.md presents the dry run as always possible; a dispatch is refused when ci.yml has not passed on HEAD.
Task 8: minor (deferred): uninstall.md wording ("Lock an unlock first"; Docker images removed only when Docker runs).
Task 8: minor (deferred): maintainers.md: a release that exists but is wrong — say to delete the release and its tag; the attestation sentence should name the failures that can orphan one (attest, verify, release create).
Task 8: minor (deferred): README.md puts the install commands before the no-release caveat.
CI fix 1: DONE_WITH_CONCERNS (ab73270 GNU tar unescapes -C, now cd+stdin; d7c6cd0 Windows python stdout CRLF in the archive readers, now raw bytes; 210 script tests ok). Scoped review dispatched (sonnet). Task 8 fix round 1 dispatched.
Task 8: fix round 1/5 (1 addressed, 0 open — security.md names the repository ID; commits 5b738cc..105260e)
Task 8: complete (commits f77ae80..105260e, review clean after 1 fix round)
Task 9: implementer dispatched (sonnet), BASE 105260e
CI fix 1: review ✅ spec, quality approved (C0 I0 M3); Windows leg verified only by the next CI run.
CI fix 1: minor (deferred): package-release.sh:185 `tar -czf … -C "$work"` would mangle a TMPDIR holding a backslash under GNU tar.
CI fix 1: minor (deferred): no test of a failed unpack in install.sh (cleanup and exit code in the new subshell; BusyBox ash EXIT trap).
CI fix 1: minor (deferred): ab73270's subject blames dash; the cause was GNU tar (squash merge rewrites it anyway).
Task 9: implementer DONE_WITH_CONCERNS (commit ab19706; just check passes: 3211 tests, docs 680 links). Concerns: developer use before the credential step; ci.md verifies before installing (needs GH_TOKEN; permissions unconfirmed); I3 downloads all package artifacts; developer list not registered. Reviewer dispatched (sonnet).
Task 9: review ✅ spec (1 ⚠️: attestation permissions), quality needs fixes (C0 I1 M3). Fix round 1 dispatched: ci.md's verify jobs need `attestations: read`.
Task 9: minor (deferred): I3/I4 depend on package-* artifacts that package.yml expires after 3 days; acceptance-m10.md does not say so.
Task 9: minor (deferred): maintainers.md edited outside the brief's file list (needed for consistency).
Task 9: minor (deferred): the spec's command table lists `developer list`, which is not registered.
Task 9: fix round 1/5 (1 addressed, 0 open — ci.md grants attestations read; commits ab19706..f1ba372)
Task 9: complete (commits 7263c4d..f1ba372, review clean after 1 fix round)
All tasks complete. Final review next.
Final review dispatched (opus, split): code (final-code.diff) and docs (final-docs.diff), BASE c14d362, HEAD 3122721.
Final review (code, opus): not ready — C0 I2 M15. I1 DRIFT_FIX sends users into the 30-day soft delete (the parked Task 0 ruling: must fix). I2 every package/install leg green on CI (merge gate).
Final review (docs, opus): not ready — C0 I5 M15. I1 install commands before the no-release caveat (README, get-started); I2 install.md cargo install --path with no clone; I3 acceptance I4 runs import before developer use (exit 64); I4 I3/I4 artifacts expire in 3 days; I5 cloud.md quotes DRIFT_FIX (with code I1).
Ruling: the fix wave takes every Important plus the cheap Minors (code M1 M2 M4 M9 M11 M12; docs M1 M3–M9 M11 M12 M14); the rest stay deferred — each is a few lines and several sit on the first-release path — cost if wrong: a larger fix wave to re-review.
Final fix wave dispatched (opus), BASE 3122721.
CI run 46950460206 (3122721): every leg green except package/build macos-x86_64 and macos-arm64 (cancelled, 0 steps: no runner). Windows build (CRLF fix) and scripts on ubuntu now pass. Rerun of the failed jobs requested.
Final fix wave: DONE_WITH_CONCERNS (3122721..ed8ed3f, 7 commits; just check passes: 3212 tests, 312 script tests). Concerns: --no-disabled sourced from Google's guide, not the gcloud reference; the new install.ps1 rollback test first runs on Windows CI; no test for M11 (GNU tar only); docs M12 not possible (v0.2.5 has no LICENSE-APACHE; the vendored file matches main's blob). Scoped re-review dispatched (opus).
CI run 46950460206 rerun (3122721): both macOS builds, package/sums and 5 of 6 install legs green; install (macos-arm64) cancelled (0 steps). First green run of sums and the install legs.
Final re-review (opus): 22 addressed, 1 not addressed (docs M12), new C0 I0 M3.
Final: parked — docs M12, SOURCES.tsv points linux-keyutils' LICENSE-APACHE at main — Ruling: keep; the sha256 guards the bytes, and pinning a commit is a follow-up — cost if wrong: a re-vendor if main changes the file (the check fails loudly).
Final: parked — the install.ps1 M4 test passes against the old code, so the Ctrl+C window stays untested — Ruling: keep the fix (reviewed correct); the window cannot be tested without interrupting PowerShell mid-statement — cost if wrong: a regression there goes unseen until a user hits Ctrl+C during an upgrade.
Final: parked — the printed --attribute-condition and --attribute-mapping fixes do not survive cmd.exe or PowerShell quoting — Ruling: keep; the same quoting was already ruled for the name-only case; watch it in I4 and I10 — cost if wrong: a Windows user retypes the quoting.
Final: parked — troubleshooting.md:65-68 splits the exit-10 list — Ruling: follow-up docs fix — cost if wrong: one misread bullet.
CI run 46956669399 (7723345): 18 jobs green (Windows scripts incl. the new rollback test); every macOS job timed out with no runner (0 steps). Rerun of the failed jobs requested.
CI run 46956669399 attempt 2 (7723345): every package build, sums and all six install legs green; scripts, test and real-jdk on macos-15 timed out with no runner (0 steps). Rerun requested.
CI run 46956669399 attempt 3: the three macos-15 jobs (scripts, test, real-jdk) again cancelled at 15 min with no runner assigned. Rerun requested (attempt 4).
CI run 46956669399 attempt 4 (7723345): every check green (35 pass, `sample` skipped).
Merged: PR #10 squash-merged into `main` as 93b8ba9. CI on `main` (run 46969040457) green on its third attempt (macOS jobs with no runner re-run).
I2 (controller): nightly.yml dispatched with first_version=0.1.0 and no publish, run 46979606829 on 93b8ba9: success; plan's notice "dry run: v0.1.0 from 93b8ba9… is built and installed, not published"; all builds, sums and install legs green; publish skipped; `gh release list` and `git ls-remote --tags origin 'v*'` empty. Recorded in docs/acceptance-m10.md (I1, I2).
M10 complete. SDD workspace deleted; every ruling gathered into docs/superpowers/rulings.md.
I5 (owner's yes, 2026-12-02): nightly.yml dispatched with first_version=0.1.0 and publish=true, run 46992332814: v0.1.0 released from 1b63f13 with eight assets. I7 and I8 checked by the controller: every asset's attestation verifies and a tampered copy is refused; SHA256SUMS checks; strings passes on all five binaries; macOS arm64 prints droidless 0.1.0, signed adhoc,runtime. D19's sentence removed from the five pages.
