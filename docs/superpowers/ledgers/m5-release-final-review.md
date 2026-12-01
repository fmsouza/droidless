# M5 (release) — final whole-branch review

Range: `42f3258..45da9f7` (69 commits, 132 files). Branch `m5/release`, draft PR #6. As in M4's
final review, I did not read the package (`review-42f3258..45da9f7.diff`) line by line. For new
files I read the source at HEAD, and for changed files `git diff 42f3258..45da9f7 -- <paths>`. I
read in five passes by area: (1) `droidless-artifact` whole except the body of `manifest.rs`'s
walker (read to line 240, plus its bounds: `MAX_DEPTH`, `MAX_PERMISSIONS`, the `Level` pruning),
with `zip.rs`, `bundle.rs`, `elf.rs`, `signer.rs`, `wire.rs` read in full; (2) `droidless-store`'s
release side whole: `release.rs`, `upload.rs`, `codes.rs`, `notes.rs`, `preflight.rs`,
`submit.rs`, `web.rs`, `provision/{mod,plan (to line 140),observe (calls),apply}.rs`, and the
`push.rs` approve path apply relies on; (3) `droidless-cli`: `commands/{upload,next_build,testing,
release,provision}.rs` whole, the diffs of `cli.rs`, `registry.rs`, `commands/mod.rs`,
`tracks.rs`, and `context.rs`'s `developer`/`project_file`; the test names of `release_test.rs`;
(4) the diffs of `droidless-play` (`edit.rs`, `client.rs`), `droidless-core` (`error.rs`,
`versions.rs`, `versions.env`) and `droidless-manifest` (`project.rs`, `validate.rs`, `text.rs`'s
`normalise`); (5) `docs/release.md` and `docs/provision.md` whole, checked claim by claim against
the code, and the diffs of `architecture.md`, `config.md`, `security.md`, `AGENTS.md`. Then I
triaged the ledger's deferred Minors. No subagent was used.

## Verdict

**Fix first.** 0 Critical, 1 Important, 5 Minor (new), and 3 deferred Minors that should go in the
same fix wave. Everything else deferred can wait.

The safety properties hold where the plan placed them. `upload`, `release create` and `promote`
refuse `production` and `<prefix>:production` before any token; `submit` is the only command that
writes a new release there, after a pre-flight that runs every check and an approval. Every path
that does not commit deletes its edit: that is structural in `Play::change` (an `Err` from the
work goes through `fail`, which reads back and closes; `Discard` closes), and every M5 command
goes through `change` or `read`. `provision apply` cannot delete: the listing step's `approve`
refuses any plan with `deletions() > 0`, `prune` is false, and the testing step only appends
groups. A bundle of another app is refused before any token in `upload`, `submit` and
`testing share`. Reading an `.aab` is bounded in memory exactly as the Global Constraints say, and
in time by the file's size and the 100 000-entry cap. The one gap I found is at the edge of D11:
a rollout or notes change to a production release that has *not* been through review sends it
to review without the pre-flight, a state `submit` itself refuses (exit 24).

## What was checked, and what was not

| Check | Result |
|---|---|
| `cargo nextest run -p droidless-artifact -p droidless-store -p droidless-core` at `45da9f7` | 519 passed |
| `cargo nextest run -p droidless-cli` at `45da9f7` | 507 passed |
| `lanekeep check --format agent` | No violations |
| CI on PR #6 at `45da9f7` (`gh pr checks 6`) | `test` and `system-store` pass on ubuntu-24.04, ubuntu-24.04-arm and **windows-2025**; lint, lanekeep, hygiene, actions, CodeQL pass; macOS jobs were still queued when I looked |
| `just check` | **not run** by me (the controller reports it green at Task 15) |
| `unwrap`/`expect`/`panic!`/`println!`/`std::fs`/`std::env`/`Instant`/`SystemTime::now`/`Command::new`/`.elapsed()`/`unsafe` in every non-test file the branch touches | none outside `droidless-core/src/fs.rs` (the seam itself) |
| Every `Error::new` in non-test M5 code has a fix | four do not: `provision.rs:124`, `provision/apply.rs:172`, `provision/apply.rs:237` (all three deferred by Task 14), and `testing.rs:72` (new) |
| Windows portability of tests | read for `cfg(unix)`, path literals and permission bits in the new tests; nothing new depends on Unix; CI's Windows run is green |
| Bundle reading bounded | memory: directory ≤ 64 MiB, ≤ 100 000 entries, entry ≤ 16 MiB (+1 to detect overrun), library prefix 64 KiB, signature block 1 MiB, manifest depth 64 and ≤ 10 000 permissions, only read subtrees kept. Time: linear in the file, except the deferred worst case of 100 000 library entries sharing one deflate stream (≈6.4 GB of inflate, tens of seconds of CPU, no memory growth) |
| Did not read | the bodies of `manifest_test.rs`, `zip_test.rs`, `preflight_test.rs`, `apply_test.rs`, the testkit's `BundleFixture`; `provision/plan.rs` past line 140; Task 0's carried items beyond the diffs listed above (reviewed in Task 0) |

## Strengths

- **One rule, one place.** `refuse_production`, `form_factor`, `release_track`, `local_notes`,
  `Wanted::new` (D14) and `rolled_out` are each written once and called from every command that
  needs them; `check_bundle` reuses the pre-flight's own checks, so `upload` and `submit` cannot
  disagree about what "debuggable" or "unsigned" means (`upload.rs:100-143`).
- **The rollout safety gate is in the right layer.** `rolled_out`'s status refusal
  (`droidless-store/src/release.rs:317-363`) runs on every writing path, with and without
  `--version-code`, so the Task 4 ruling cannot be bypassed by a flag.
- **The pre-flight cannot say yes without looking.** `ok: Option<bool>`, `failed()` counts only
  `Some(false)` with `Severity::Error`, every `[web]` check is built by `Check::web` with `ok: None`,
  and `checks()` is a flat `vec![…]` of fourteen calls, so one failing check cannot hide another
  (`preflight.rs:115-140`).
- **The ZIP and DER readers are careful.** Every offset goes through `Bytes`'s checked `take`,
  stored entries with two sizes are refused, CRC and size are checked after inflate, ZIP64 fields
  are read in APPNOTE order, `..` and a leading `/` are refused, duplicates are refused, and an
  entry is refused before inflating when it declares more than the cap.
- **`submit` resumes properly** across a reused bundle, a release already on the track, a Console
  draft and a rejection, and the Task 11 fix (`bundle-version-code` running under
  `--version-code`) closes the empty-commit hole.
- **The docs are close to the code.** `release.md` and `provision.md` describe behaviour I could
  confirm line by line almost everywhere; the mismatches below are wording, not behaviour, except
  the 16 KB fix text, which is in code.

## Issues

### Critical

None.

### Important

**I1. A rollout or `release notes` change sends a production release that was never reviewed to
review, without the pre-flight; `submit` refuses the same state.**

- Files: `crates/droidless-cli/src/commands/release.rs:613-649` (`rollout`), `:180-208`
  (`notes`); `crates/droidless-store/src/release.rs:317-363` (`refuse_unlisted` keys on the
  track status only); compare `crates/droidless-store/src/submit.rs:241-249` and `:286-301`.
- What: D11 lets rollout commands act on production "because they change a release already
  there", and the Task 4 ruling sharpened that to "only because they change a release already
  serving; a draft there (made in the Console) must still go through submit". The refusal looks at
  `TrackRelease.status` (`draft`, `inProgress`, `halted`, `completed`), not at the lifecycle state
  `releases.list` gives. A production release the Console started (status `inProgress` or
  `completed`) but never sent for review is `NOT_SENT_FOR_REVIEW`; one Google rejected is
  `NOT_APPROVED`. `droidless release rollout set 0.2 --track production` on either writes the
  release and commits without `changesNotSentForReview`, which sends it to review. No pre-flight
  ran on it. `release notes --track production` does the same. Meanwhile `submit` on the very same
  release with nothing to write exits 24 saying only the Console can send it, and treats
  `NOT_APPROVED` as something to resubmit *through* the pre-flight.
- Why it matters: "production only through submit's pre-flight" is the safety property D11 exists
  for, and Task 4's ruling states its reason. The state is common: since the Console moved every
  change to Publishing overview, a Console-made production release sits as `NOT_SENT_FOR_REVIEW`
  until someone presses "Send for review". Two commands give opposite answers about whether
  droidless can send it.
- Fix: when `is_production(track)`, read `releases.list` for the track (`status` and `submit`
  already do) and refuse the chosen release when its lifecycle is `DRAFT`, `NOT_SENT_FOR_REVIEW` or
  `NOT_APPROVED`, before any write: for `NOT_SENT_FOR_REVIEW` the same exit 24 and checklist as
  `submit`'s `waits()`; otherwise `[usage] <codes> on <track> has not been through review — run
  droidless release submit --version-code <n>`. Move `has_state` out of `submit.rs` so both use one
  rule. Tests: `rollout set` and `release notes` on an `inProgress` production release whose summary
  is `NOT_SENT_FOR_REVIEW` send nothing (one positive assertion each, per the Global Constraints).
  `release.md` lines 41-42 and 349-351 then say "a release that has been through review".
- This is a gap in the plan (D11/D12 never mention the lifecycle), not a departure by the
  implementer. If the owner rules that a Console-made release is the Console's business, downgrade
  to Minor and say so in `release.md`.

### Minor (new)

**M1. `next-build` reads `droidless.yml` under `--config` instead of refusing it.**
`crates/droidless-cli/src/commands/next_build.rs:19-24` never calls `require_no_overlay`, while
every other M5 command does, and `release.md:15-17` says "All of them … `--config` is refused".
Under an overlay it reads the current directory's `build:` and prints a code for the wrong scheme.
This is Task 9's I2 in a read-only command. Fix: one line and a test like
`release_status_is_exit_64_when_a_config_overlay_is_given`. **Fix in the wave.**

**M2. The `bundle-16kb` fix names only the Gradle half of the rule.**
`crates/droidless-store/src/preflight.rs:495-496`: "build with Android Gradle Plugin 8.5.1 or later,
with native libraries aligned to 16 KB". For a segment failure (a `.so` with `p_align` 4096),
which `problems()` reports first, AGP does not help. That was Task 15's Important for the docs; the
docs were fixed, the code was not. The text reaches users as `upload`'s warning and `submit`'s
check. Fix: choose the fix by the half that failed (segments: "NDK r28 or later, or link with
-Wl,-z,max-page-size=16384, and update prebuilt libraries"; zip: the current AGP /
`useLegacyPackaging` text, which `bundle.rs:109-111` already has). **Fix in the wave.**

**M3. A fourth error without a fix.** `crates/droidless-cli/src/commands/testing.rs:72`:
`Error::new(Stage::Run, error.to_string())` when Google's answer cannot be turned back into JSON.
Unreachable in practice, but golden rule 8 has no exception. Add `.with_fix("report this as a bug")`
with the three Task 14 errors (triage below). **Fix in the wave.**

**M4. Doc claims that do not match the code.**
- `release.md:198`: `--from and --to are both "alpha"`; the code prints `alpha` (`quoted` adds no
  marks; `release_test.rs:547` pins `both alpha`).
- `release.md:563`: `waits on "production"`; the code prints `waits on production`
  (`release_test.rs:1517`).
- `release.md:513` and `provision.md:116` show `"verify": null`; `WebStep.verify` is
  `skip_serializing_if = "Option::is_none"` (`web.rs:14`), so the key is absent, as
  `release.md:518` itself says.
- `provision.md:159-160`: "Each step reads Play again in its own edit before it changes anything":
  the data-safety step does not (D25, write-only).
- `release.md:279-282`: "droidless reads the release from Play, replaces only the fields it
  changes" is true of rollouts and notes; `upload`, `create`, `promote` and `submit` write a new
  release.
**Fix in the wave** (the docs are Task 15's deliverable; each is one line).

**M5. `submit` stops on a version code Play holds with other contents instead of listing it.**
`crates/droidless-store/src/submit.rs:198-201`: `bundle_on_play` returns `Err([check] … other
contents)` before `checks()` runs, so the user sees that one error and none of the other failing
checks, against the spec's "lists every problem at once". The error itself is clear and exit 13.
Fix: turn it into a failing `bundle-version-code`. **Can wait** (M7 reworks the bundle side).

## Deferred Minors: triage

Only the lines marked "minor (deferred → final review)". The other "minor (deferred)" lines
(Task 0, Task 1's second line, Task 2's first) were not routed here.

**Fix before merge (3):**

| Task | Item | Why now |
|---|---|---|
| 14 | Three internal errors have no fix (`provision.rs:124`, `apply.rs:172`, `apply.rs:237`) | Golden rule 8, no exception; `.with_fix("report this as a bug")` each. Do M3 with them. |
| 4 | Spaces-only release notes pass as non-empty and go to Google blank | `normalise` strips only line breaks (`text.rs:8-13`), so a file of spaces passes `validate.rs:258`, `release_notes` and the pre-flight's `release-notes` check, and is sent as the production release's notes. One change (`text.trim().is_empty()`) and a test. |
| 4 | `form_factor`'s fix says "use the prefix wear: or automotive:, or no prefix" | `release.rs:190`. Since Task 4 every release command uses it, and it accepts `tv:` and `android_xr:`; the fix tells a user who typed `tvv:` that `tv:` is not allowed. `tracks create` refuses tv and xr separately, so listing all four is right for every caller. |

**Can wait:**

| Task | Item | Reason |
|---|---|---|
| 1 | EOCD search takes a fake record in the real comment | Same as Go and libziparchive; the fake directory is still bounds-checked, and reading a different directory than Google would needs a crafted file in the user's own build. |
| 1 | Names with `\`, a drive prefix, empty or NUL accepted | No name is used as a path in M5; M7, which extracts, must refuse them. |
| 1 | The file path enters errors unquoted | Only a path containing ` — ` breaks the one-separator rule; `quoted` would also mangle the path shown. |
| 2 | No red test pins the decoder's bounded memory | The bound is in place and reviewed; add the structural test when M7 touches the decoder. |
| 3 | The 4096 program-header cap is unreachable | Dead defence behind the 64 KiB prefix; harmless. |
| 3 | Loose "runs past" ELF and DER test texts | Test precision only. |
| 3 | An unknown `PageAlignment` value fails all of `read_bundle` | A forward-compat risk only if bundletool adds a value; map it to a failing 16 KB reading when M7 revisits. |
| 3 | Shared-data entries inflate ≈6.4 GB from a small file | Memory stays bounded; time is bounded by the entry cap (tens of seconds); the input is the user's own build. |
| 3 | Any signer parse failure fails `read_bundle` | The plan's rule; acceptance C4 with the owner's real bundle will show whether a real signer trips it. |
| 4 | `release_notes` picks its separator by sniffing "is " | Wording only. |
| 4 | `choose_release` says "the track" when `Track.track` is absent | Google always names the track. |
| 4 | The report did not say which store test was green on its stub | Process; nothing to change in code. |
| 5 | `release-notes` is null before reading notes when the default language is unknown | `manifest-valid` runs `validate` over every part, so an over-limit or empty notes file still fails the pre-flight. |
| 5 | `bundle-16kb` keeps severity `error` when it passes or is null | No effect: `failed()` reads severity only when `ok` is `false`. |
| 5 | Untested: no default language in `listing-complete`; Preview/Absent target in `bundle-16kb` | Code read and correct; add with the next change. |
| 5 | Act work in Arrange in two tests; `versions.rs` written before its red | Style and process. |
| 6 | D19 restages a token refusal or a 403 opening the edit to `[upload]` 15 | Matches D19's text ("Google's refusals during `droidless upload`"); for the owner's ruling list. |
| 6 | The dry run refuses a code held only by an APK or a release; the real run lets Google refuse | Google's answer is the backstop; the dry run is the stricter one. |
| 6 | The dry run lists bundles twice; `send_bundle` lists them again in `submit` | One extra read. |
| 6 | `bundle_on_play` could be `pub(crate)` | Visibility only. |
| 6 | A null target-API or 16 KB check says nothing in `upload` | Upload warns, it does not gate; `submit` shows `?`. |
| 6 | A preview target is only a warning in `upload` | Google refuses it outright; D8's backstop. |
| 6 | The unsigned test does not assert the message; no test of an answer without `sha256` | Test gaps on code read and correct. |
| 7 | `today` falls back to (0, 0, 0) | Unreachable (the stamp is `rfc3339` of the `Clock`); and (0,0,0) still fails "not above Play's highest". |
| 7 | No unit test of `today` or UTC midnight; JSON `scheme` asserted only for `next` | Test gaps. |
| 8 | The mismatch test does not assert the fix text; no APK mismatch or APK dry-run test; the `config` stage for an unreadable APK unverified | Test gaps. |
| 8 | A missing `downloadUrl` prints an empty line and exits 0 | Google returns it in every answer seen so far; make it an `[account]` error ("answered without a download link — run droidless live-check") when the file is next touched. |
| 9 / 10 | "holds 2 releases that is completed or in progress" / "is not completed" | Grammar in two purposes (`release.rs:132`, `:753`); harmless, fix when next touched. |
| 9 | `send` is a one-line wrapper; helpers split across `upload.rs` and `release.rs`; `new_release(&[], …)` then overwriting the codes | Style. |
| 9 | `promote`, `notes` and rollout `--version-code` lack create's `1..=MAX` range | An out-of-range code finds no release: the same `[usage]` error. |
| 9 | Repeated `--version-code` values are sent twice | Google refuses or de-duplicates; dedupe when next touched. |
| 9 | Untested: `promote --name`, a source with no notes, and others | Test gaps. |
| 10 | `live_check_reads_the_internal_releases…` adds no assertion | Test precision. |
| 10 | Two halted (or completed) releases with none in flight say "has no release…" | The fix already says `--version-code`, which then works. |
| 10 | Halting a completed release beside a halted one sends only that release | D10's rule; acceptance C6 records what Google keeps. |
| 11 | The decline, exit-23 and exit-24 tests do not assert the edit's `DELETE` | Structural in `Play::change` (M3-tested); worth one assertion later. |
| 11 | `--dry-run` predicts a send that exit 24 then refuses | Documented (`release.md:576`). |
| 11 | Nothing compares a `--version-code` with production's highest | **Closed** by Task 11 fix round 2 (`above_production`). |
| 11 | `counted` is a one-caller splitter; `above_production` duplicates `bundle_version_code`'s comparison | Style. |
| 11 | `send_bundle` lists bundles a second time | One extra read. |
| 11 | `alreadyInReview` human output starts with a blank line | Cosmetic (`release.rs:339` joins an empty check list). |
| 11 | The fix says "build the bundle…" under `--version-code`; one test name no longer matches; a theoretical live-and-waiting code | Wording and a corner Google does not produce. |
| 12 | The internal-testers checklist uses `console_url(None, …)` | Still a valid address. |
| 12 | `app_opens: None` reads as a false blocker | Unreachable from the CLI: `None` only comes with a `cloud` blocker, which ends the plan first. |
| 12 | A blocked plan drops `products` and its note | Nothing can be done in a blocked plan anyway. |
| 12 | `upload-key` is `checked: true` from the local store | Contradicts `provision.md:133`'s "from Google"; reword with M4's doc pass if convenient. |
| 12 / 14 | `let _ = project;` dead parameter | Cleanup. |
| 12 | "1 changes"; duplicate wanted groups give duplicate add steps; the tv/xr reason copied three times | Wording; apply de-duplicates; drift risk only. |
| 12 | Untested branches (Delete listing, the testing none step, internal groups, a developer URL, …) | Test gaps. |
| 13 | A refused stored key is matched by its "Google refused" prefix; "has no access token" exits 20 | `provision plan` then exits 20 instead of showing a blocker, against `provision.md:16`; a typed signal belongs with M6's auth work. |
| 13 | A transient token answer becomes the bootstrap blocker | Misleading fix on an outage; rare. |
| 13 | Untested: upload-key with a developer, a missing `play/`; the credential's own fix replaced by the bootstrap text | Test gap; the brief's choice. |
| 14 | `committed` stays false when the listing committed but `play/media.lock` failed | The failure's `error` (M4's `media_lock_failed`) already says the commit happened, and a re-run is idempotent; fixing it needs push to report a commit beside its error, an M4 API change. |
| 14 | A failed commit is blamed on the last testing step | Attribution only; the error names the request. |
| 14 | No test checks the `tracks.create` body | Worth one assertion; Google refuses a wrong body. |
| 15 | The null list overstates when `bundle-16kb` is null | Wording; fix with M4 if convenient. |
| 15 | `provision.md` names only one reason `upload-key` is left out | Wording; fix with M4 if convenient. |

## Recommendations

- One fix wave: I1, M1–M4, and the three deferred items above. All are small; I1 is the only one
  that needs a design line (which lifecycle states a production rollout may touch) and two tests.
- `docs/release.md` should say, near "The path to production", that **any** committed edit sends
  the app's pending changes to review unless `--hold-review` is given, so `upload`, `store push` or
  `testers add` after a Console change sends that change too. That is Google's behaviour, not
  droidless's, but it is the thing a user of the "only through submit" promise most needs to know.
- For M7: the bundle reader will gain APKs and extraction; that is the time to refuse odd entry
  names, map unknown `PageAlignment` values, decide whether a bad signer block should fail the
  whole read, and add the structural memory test Task 2 deferred.

## Declined to judge

- **16 KB a warning in `upload` on every date** (Task 6 ruling): routed to the owner's ruling list;
  I agree it follows D8's reasoning and did not grade it.
- **D19 restaging an edit-open 403 or token refusal to `[upload]`**: D19's text covers it; the
  owner's call.
- **Whether Google keeps the releases a track write leaves out** (D10): Google's behaviour, recorded
  by acceptance C3 and C6.
- **Whether a commit also sends changes the Console left unsent**: Google's behaviour; I1 stands
  without it (the rollout writes the release itself).
- **`submit` applying `droidless.yml`'s `release.status`/`userFraction` to production**: ruled in
  Task 11 (I3).
- **`release notes` on a production release that has been reviewed**: D11 names only `upload`,
  `create` and `promote`; notes change no build. Only the unreviewed case is in I1.
- **`versions.env` read by `include_str!` from outside the crate** (`versions.rs:10`):
  `cargo package` of `droidless-core` would not include it. The spec names no crates.io
  distribution, so it is outside the plan; it matters only if the crates are ever published.
- **APKs not read** (D4) and **the RELRO half of the 16 KB page** (D5): narrowings the plan states.

## Assessment

**Ready to merge?** With fixes.

**Reasoning:** The release path is well built: one rule per concern, a pre-flight that cannot pass
by omission, edits that are always deleted when not committed, and a bundle reader bounded as
promised. One gap lets a rollout or notes change send a never-reviewed production release to
review without the pre-flight, which `submit` itself refuses; that and a handful of small fixes
should land before the merge.
