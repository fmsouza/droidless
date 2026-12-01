# M3 (Play API) — final whole-branch review

Range: `08a56b0..85cc6bc` (115 commits). Branch `m3/play-api`, PR #4. The package
(`review-final-08a56b0..85cc6bc.diff`, generated code and `api/` excluded) was read in six passes
by area. For new files I read the source at HEAD; for changed files I read the diff: (1)
`droidless-play-gen` (`methods.rs` path and head building, `drift.rs`, `emit`), a sample of the
generated output (`grants.rs`, `generatedapks.rs`, the `edits` upload functions, `Testers`,
`shapes.rs`, the 11 `Secret` fields) and `just gen-api-check`; (2) `droidless-play` (`call`,
`wire`, `client`, `edit`, `reporting`, `shape`); (3) `droidless-http` (`upload`, `retry`, `hosts`,
`message`, `paging`, `trace`, `google`, `ureq_transport`); (4) `droidless-cli` (`context/api.rs`,
`commands/{apps,tracks,testers,builds,users,reviews,api,live_check,mod}.rs`, `registry.rs`, the
argument structs in `cli.rs`); (5) `droidless-core` (`output.rs`, `error.rs` `quoted`, `fs.rs`),
`google-auth` (`client`, `user`, `select`), lanekeep, `typos.toml`, `nextest.toml`, the workflows;
(6) the docs (`edits.md`, `builds.md`, `tracks.md`, `users.md`, `api.md`, `security.md`,
`architecture.md`, `AGENTS.md`). Then the ledger triage. No subagent was used.

## Verdict

**Ready with fixes.** 0 Critical, 0 Important, 11 Minor. Seven Minors are small and should go in
one fix wave before the merge; four can wait for a named milestone.

The edit lifecycle has the shape the plan asks for. One closure owns the edit. Every failure path
deletes it, a dry run or a no-op discards it, and a commit with no readable answer says its
outcome is unknown instead of inviting a rerun. No command sends a write inside its closure under
`--dry-run`. Every path value is percent-encoded per segment, and `.`, `..` and the empty value are
refused. Every user-typed value that reaches a path (package, developer ID, address, review ID,
download ID, version code) is checked or encoded before it is sent. The resumable session is pinned
to the request's https host and `/upload/`, and `upload_id` is hidden. Every loop is bounded and
every wait is the `Sleeper`. The generated surface regenerates byte-for-byte. The gate is green
here and on PR #4's CI. The Minors are a write that drops what the pin does not list (`testers`),
the read-back that can replace a clearer message after a commit Google answered, two JSON shapes
that differ from the rest, and some text.

## What was checked, and what was not

| Check | Result |
|---|---|
| `cargo nextest run --workspace --all-features --locked` on macOS (a `git worktree` under `/private/tmp`, build output in `/private/tmp`) | 1200 passed, 1 skipped |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | clean |
| `cargo fmt --check`, `typos`, the doc-link check | clean; 153 links in 43 files |
| `lanekeep check --format agent`; `./lanekeep/selftest.sh` | no violations; no `FAIL` line |
| `./scripts/gen-api-check.sh` (`just gen-api-check`) | exit 0, no diff |
| `cargo machete crates`; `cargo deny check` | no unused dependency; advisories, bans, licences, sources `ok` |
| CI of PR #4 at `85cc6bc` (read with `gh pr checks`) | every leg green: four `test` legs (Windows included), four `system-store`, lint, hygiene (which runs `gen-api-check`), lanekeep, actions, CodeQL, title |
| `api-drift.yml` against Google, any request to Google, Linux in Docker | **not run** by me; A1 runs the workflow on `main` after the merge, and A2–A11 are the owner's acceptance run |
| Working tree after the review | unchanged; only this file is new; the worktree was removed |

## Strengths

- **Building and sending stay apart, and paths cannot move.** The generator puts every `{name}`
  through `segment` and every `{+name}` through `reserved`. It refuses a path parameter missing
  from the template, a stray brace, an upload that is not a POST, and a download-service method
  that is not a GET (`droidless-play-gen/src/methods.rs:475-597`). `segment` encodes every byte
  outside the unreserved set and refuses `""`, `.` and `..` without quoting the value
  (`droidless-play/src/call.rs:129-151`). The only hand-built Google URLs are `apps.search` and the
  `api` targets, as the Global Constraint says (checked with a grep of `Request::new` and
  `Url::parse` outside `generated/`).
- **The edit closes on every path** (`droidless-play/src/edit.rs:137-168`): `Discard` deletes,
  `work`'s error and a commit Google refused go through `fail`, which reads back and then deletes,
  and `Commit::Unknown` deletes without reading back. The read-back narrows "closed" to 400, 404 and
  410, and any other answer leaves Google's error (`:237-257`). `answered` reads the status from
  `api_error`'s own prefix for that exact request, so a shape error ("answered in a shape …") parses
  to no status and becomes "outcome unknown" (`:310-322`). `Retrying` never repeats a POST or PATCH
  on a network failure (`droidless-http/src/retry.rs:116-119`), so a commit is never sent twice
  by droidless.
- **The resumable session is held tight** (`droidless-http/src/upload.rs:237-270`). A `Location`
  must parse as a droidless `Url` (https, port 443, no user, no fragment), sit on the target's host,
  and start with `/upload/`, or nothing more is sent. The refusal names only the host. The 308
  passthrough is narrowed to "308 without `Location`" (`ureq_transport.rs:77-79`). Progress is
  measured against the furthest offset, so a server that moves the offset back and forth stops
  after three stalls. Queries after a failure are capped at three. The chunk error is the one
  returned when the query fails (`:274-378`). A file that shrinks during the upload is
  `[upload]`, exit 15 (`:120-133`).
- **A download leaves nothing behind.** `fs::write_atomic_with` removes the temporary when `fill`
  or the sync fails (`droidless-core/src/fs.rs:240-268`). `ApiClient::stream` retries a 401 with
  nothing written, and `Retrying::stream` stops retrying once bytes reached the sink
  (`retry.rs:64-81`).
- **The JSON and dry-run semantics of the edit commands are one pattern.** `apps update`,
  `tracks create`, `testers add|remove` and `builds symbols upload` each print `dryRun` and
  `committed` on every path. Each returns `Change::Discard` for "nothing to do", for `--dry-run` and
  for a declined question. Symbols upload under `--dry-run` opens no edit at all.
- **Typed values are refused before a token is made** for the package (`context/api.rs:114-126`),
  developer ID (`users.rs:36-46`), addresses (`commands/mod.rs:36-43`), permissions, dates,
  durations, review IDs, and `--out` that exists. The one exception is track names (M4).
- **Generated types are lossless and safe to print through `Debug`.** Every field is `Option` with
  `skip_serializing_if`, `unknown_fields` is flattened, and enums keep an `Unlisted(String)`. The
  11 secret-named fields are `Option<Secret>` with `reveal` (`types.rs`, e.g. `:4380`), and
  `security.md` names the `Serialize` consequence.
- **Terminal safety is one place.** `Messages::line`, `Messages::prompt` and `Ui::result`'s human
  text replace C0/C1 controls, except newline, tab and CR before LF (`output.rs:46-55`). That covers
  errors, questions and every Google-sourced name. `quoted` keeps Google's text to one line and
  one dash (`error.rs:146-161`).
- **Every M2b item routed to M3 landed.** These include M4's `quoted`, M6's query-free refusals
  (`message.rs:134-145`), Task 19's whole-token hiding (`trace.rs:269-286`), M9's
  `GITHUB_SUFFIX`, M10's stage, the `context.rs` split, the 5xx refresh and empty fields, and
  `--developer` in the missing-credential fix.

## Findings

### Critical

None.

### Important

None.

### Minor

| # | Where | What | When |
|---|---|---|---|
| M1 | `commands/testers.rs:133-137`, `:212-216` | `testers add`/`remove` write with `testers.update` (PUT, which replaces the whole resource), and build the body from `Testers::default()`. So a field Google holds that the pin does not list is dropped on every write. The plan's Decisions give `unknown_fields` exactly this job ("a read-modify-write must not drop what the pinned document does not know"). It is the only write in M3 that starts from a default instead of from what was read; the others are PATCHes with a mask or only the changed fields. Fix: keep `found` (clone its `unknown_fields`) and replace only `google_groups`, with one test that an unknown field read is sent back. (Ledger Task 14's deferred PUT line.) | **now** (a few lines) |
| M2 | `droidless-play/src/edit.rs:156-161`, `:205-210`, `:229-257` | After a commit that Google *answered*, the read-back can replace a clearer message. (a) A 500/502/504 on `:commit` is `Commit::Refused`. If Google committed despite the 5xx, the edit is gone, so the read-back says *closed by another change … — run the command again*. That hides the doubt `edits.md` promises droidless does not hide. (b) A refusal `commit_fix` recognised (in review, `--hold-review`) is also read back. If Google drops an edit after a refused commit, the user gets "run the command again" instead of the `--if-in-review` fix, and loops. Fix: in `commit`, map a 5xx answer to `Commit::Unknown`, and skip the read-back when `commit_fix` chose a fix. Add two tests. (b) depends on Google's behaviour, which the acceptance run also records (ledger Task 11 carry-over). | **now** (edit lifecycle; a few lines) |
| M3 | `commands/reviews.rs:178-198`; `commands/users.rs:245-255` | `reviews reply` prints three JSON shapes: dry run `{…, dryRun: true}` with no `changed`; decline `{…, changed: false}` with no `dryRun`; success Google's `ReviewsReplyResponse` alone. `users invite` prints `{dryRun: true, user}` or Google's `User` alone. Every other non-edit command (`users update`/`remove`, `grants set`/`remove`) prints `changed` and `dryRun` on every path. A script cannot ask one key. Fix: always print `{reviewId, replyText, replaces, changed, dryRun, result: <Google's>}` and `{developer, email, changed, dryRun, user: <Google's or the body>}`. Add one docs row each. | **now** (a JSON contract, cheaper before anyone reads it) |
| M4 | `commands/tracks.rs:50-54`; `commands/testers.rs:52-57`, `:118`, `:186` | A track name is checked only when the generated call is built *inside* the edit closure. So `tracks show ..` or `testers list --track ..` makes a token, opens an edit, deletes it, then exits 64. No request moves; that part holds. But Review Focus 1 names "a track `.`" as refused before any token is made, and no test covers a track. Fix: `droidless_play::call::segment("track", &track)?` at the top of the four handlers, with one test (no calls recorded). | **now** (one line each) |
| M5 | `commands/api.rs:44-51` | `api POST /upload/… --upload f --paginate` hits the GET-only check first, and its fix says *use GET*, which `--upload` refuses. The upload-specific refusal in `send_upload` is dead code. Fix: test `--upload` before the paginate check, or word the fix by `--upload`. (Ledger Task 20.) | **now** (wrong fix text) |
| M6 | `commands/reviews.rs:73` | `reviews reply --file` with a file that is not UTF-8 sends U+FFFD in place of each bad byte, in a reply the public sees. Refuse it: `[usage] <file> is not UTF-8 text — save it as UTF-8`. (Ledger Task 19, its review's Minor 2.) | **now** (public text) |
| M7 | `docs/builds.md:113`; `docs/cloud.md` §"Your Cloud login" | `builds.md` shows `[usage] "app.apk" exists`, but `quoted` adds no quote marks (the test expects `app.apk exists`). It also says "droidless never overwrites a file", while a file created between the check and the rename is replaced (ledger Task 16): say "refuses a path that exists when it starts". The two Cloud login errors of Task 0.4 (*Google failed to refresh your Cloud login (5xx) — run it again later*, *… has an empty client_secret*) were deferred to Task 22's docs and are not in `cloud.md` (ledger Task 0). | **now** (docs) |
| M8 | `commands/users.rs:138-156`, `:349`, `:475`, `:523`, `:551` | `find` matches the typed address to Google's list without case, but `update` and `grants set`/`remove` then build the PATCH/DELETE path from the *typed* spelling. If Google's names compare case-sensitively, `users update Someone@…` finds the user and then gets a 404. Use the `email` Google returned for the path. | **now** (two lines; otherwise an acceptance item) |
| M9 | `droidless-core/src/output.rs:46-55` | Unicode format characters (bidi overrides U+202A–202E, isolates U+2066–2069, marks U+200E/200F/061C) are `Cf`, not `is_control`, and reach the terminal. In M3 every Google-sourced string sits last on its line (review text, display names), so an override reorders only the tail of its own line. M4 prints listing text field by field. Fix: replace those code points in `without_controls`. (Ledger Task 19, sent to this review.) | M4 (first task that prints listing text) |
| M10 | `commands/builds.rs:89-128` | A mistyped version code makes `builds wait` poll for the whole `--timeout` (30 min by default) and then say Play has not finished. Read the bundles once before polling and refuse an unknown code as `show` does. (Ledger Task 15.) | M5 (where `upload` and `wait` meet in CI) |
| M11 | `.github/workflows/api-drift.yml:59-61` | While an `api-drift` issue is open, every night adds the same summary as a comment. Comment only when the summary differs from the last one. (Ledger Task 9.) | M4, or as soon as A1 shows the first drift |

## Decisions asked for

None. M2(b) depends on Google's behaviour after a refused commit. The proposed fix is safe either
way, and the acceptance run records the real answer.

## Triage of the ledger's deferred minors

**Must be fixed before merge** (the fix wave below)

| Ledger line | Reason | Finding |
|---|---|---|
| Task 14: PUT replaces the whole `Testers` resource; a field Play adds later is dropped | contradicts the `unknown_fields` decision on a write path | M1 |
| Task 20: `--upload --paginate` on POST gets "use GET" | wrong fix text | M5 |
| Task 19 (review Minor 2): a non-UTF-8 reply file is sent lossily | public text | M6 |
| Task 16: `--out` checked, then the rename replaces a file that appeared meanwhile | the docs claim "never overwrites" | M7 (docs wording; the race itself is left, see below) |
| Task 0: the docs of the 5xx refresh and empty-field errors (Task 22) | Task 22 did not write them | M7 |
| Task 11 carry-over: the wording the commit fixes match, a closed edit's status | the read-back can override them | M2 |

**Deferred to a named milestone**

| Ledger line | Milestone |
|---|---|
| Task 19 (final review): `without_controls` keeps bidi/format characters | M4 (M9 above) |
| Task 15: a mistyped version code makes `wait` poll to the timeout | M5 (M10) |
| Task 9: a nightly comment on an unchanged open issue; no detail for drift outside methods and schemas | M4 (M11); the detail with the first real drift |
| Task 10: `accepts` admits malformed subtypes under `image/*` | M4 (image uploads) |
| Task 4: the quadratic boundary search on a crafted file; untested 410, full-file status, bearer on chunks, first-request headers | M5 (`upload` of a bundle is the first user of these paths) |
| Task 16: the `--out` race between the check and the rename | M5 (a no-clobber rename in `fs` with `upload`'s other file work); the docs are corrected now (M7) |
| Task 17: `update` compares the expiry as text (a no-op PATCH if Google formats it differently) | acceptance run (records the format Google returns), then M4 |
| Task 18: a draft app's grant (empty `packageName`) is never matched | acceptance run, then M6 (draft apps come with `apps create`) |
| Task 1: a password holding `?`/`#` leaks its head into `refused_text` | opportunistic (next touch of `message.rs`) |
| Task 11 (review Minor 3): the parser of `api_error`'s cause lives in `edit.rs`; Google's message capped before a keyword | with M2's fix, if it touches `answered`; otherwise opportunistic |

**Checked and closed, no change needed**

- Task 16: `fs::open(..).len()` reads metadata only (`fs.rs:280-299` opens and stats; no content
  is read). "Would upload" without `committed` cannot happen: `Change::Commit` always gives
  `committed: Some` on success, and a failure returns before the text. The symbols type falls
  through to `Proguard` only for a value clap already limits.
- Task 3 (review Minor 4): `read_at` returning short data after a truncation is caught by
  `upload`'s `read` (`upload.rs:120-133`, `[upload]` exit 15).
- Task 21 (Minor 2): a failed edit *delete* cannot fail the checks, since `close` ignores it
  (`edit.rs:260-264`); only a failed *open* marks the five edit checks failed, and then none ran.
- Task 14 (dropped): the closure is never retried.
- Task 14: `googleGroups` on decline or dry run is documented (`tracks.md:143-146`).

**Stay parked** (none changes the verdict)

- Tests and coverage: Task 0 (duplicated revoke dry-run test; `quoted` cases in one test), Task 1
  (redundant `starts_with`; short-token red not observed; JSON `uploadId`), Task 2 (no sink-failure
  test; `std::fs::write` in a test), Task 3 (FIFO negative test; the symlink test is unix-only),
  Task 5 (`Call<R>`'s `Debug` bound; duplicate `wire_enum!` literals only warn), Task 6
  (`shapes_rs` skips the secret checks; collisions left to the compiler; the secret-refusal test
  covers only `$ref`), Task 7 (the sorted-query test; `has_metadata: true`), Task 11 (the
  cause-path rule's package; a `validate` failure in `work`; duplicated fixtures), Task 12
  (two-field PATCH; a bad `--if-in-review`), Task 14 (`add --dry-run`, `remove` with nothing to
  remove, an invalid `--track`; M4 adds the last), Task 15 (an unparsable `--timeout`), Task 16
  (the leftover-file test looks only for "apk"), Task 17 (`update` with `--yes`, declined,
  `--dry-run`, expiry-only, both fields; one test for three usage errors), Task 18 (declined
  paths, add-only `set`), Task 19 (decline document, id-test shape), Task 20 (`U1` in stderr only;
  `--resumable` without `--upload`, which clap refuses), Task 21 (no tests for a non-deserializing
  answer, wrong JSON types, missing `--app`/`--developer`).
- Style and text: Task 0 (`a — — b` → `a;; b`; the `nextest.toml` comment), Task 2 (the quota
  header compared case-sensitively; a long comment), Task 3 (the FIFO fix says "not a directory";
  a repeated create-then-remove; the `fill` error names `path`; no `BufWriter` note), Task 5
  (`on_root`'s slash docs), Task 6 (secret-named enum strings become plain `Secret`; out-of-brief
  docs rows), Task 7 (a non-UTF-8 secret revealed lossily), Task 8 (the `rootUrl` refusal's fix
  text), Task 10 (a page decode error locates the re-serialized page; duplicated fixtures), Task 11
  (doc lines on `CommitOptions`/`Changed`; `Play::read` does not read back), Task 12 (per-site
  `MAX_SHOWN`), Task 15 (the APK sha line twice; arguments after `mod tests`; `read` rebinds),
  Task 17 (the permission list on `users --help` only; `--permission` help should say it replaces
  the set), Task 18 (`set`/`remove` JSON shapes; unquoted human messages, which `Ui` makes safe;
  the delete call built before the check), Task 19 (`..` refused more widely than needed; the
  unrequested `show` line and decline exit), Task 20 (the dry-run protocol label re-derived; a
  badly wrapped doc comment), Task 21 ("no bundle" reported ok when the bundles read failed, while
  the run still fails), Task 22 (`AGENTS.md` rows overlap; the empty-state lines are not
  documented).

## Fix now (one wave)

1. **`testers` keeps what it read.** The PUT body starts from the `Testers` that was read. (M1)
2. **The commit's read-back.** A 5xx on `:commit` is "outcome unknown"; a recognised refusal is
   not read back. (M2)
3. **One JSON shape each** for `reviews reply` and `users invite`, with `changed` and `dryRun` on
   every path; one docs row each. (M3)
4. **Track names checked before the edit.** Add one test. (M4)
5. **Texts:** `--upload --paginate` (M5); a reply file that is not UTF-8 (M6); the
   `builds.md` example and "never overwrites", and the two Cloud login errors in `cloud.md` (M7).
6. **The address Google returned** in the `users update` and `grants` paths. (M8)

Items 1, 3, 4, 5 (M5, M6) and 6 are in `droidless-cli`. Item 2 is `droidless-play/src/edit.rs`.
Item 5's M7 is docs.

## Declined to judge

- **`Retrying` repeats a POST answered 429/503** (the commit, `edits.insert`, `users.create`,
  `grants.create`, the reply). Google documents 503 as not processed. M2b's ruling stands. A
  processed `users.create` repeated would show a 409 for an invitation that worked.
- **Percent-encoded `@` and `:` in paths.** `reserved` encodes `@` in `developers/…/users/a%40b`,
  and `segment` encodes `:` in `wear%3Abeta`. RFC 6570's `{+name}` would leave them. Google's
  front end normally decodes both. Whether it does for these methods is for the acceptance run
  (users, testers and tracks items).
- **Whether `/download/androidpublisher/…` answers directly or redirects** to another host, which
  droidless refuses. This is the Task 7 ruling's acceptance item.
- **`--expires YYYY-MM-DD` means 00:00 UTC that day.** It is documented and the output shows the
  time. Whether people expect the end of the day is the owner's call.
- **`builds wait` timing out is exit 20.** The spec's table has no closer row.
- **`users update --expires` that shortens access asks nothing.** The plan's confirmation rule
  names removing, revoking and lowering permissions, and is silent on the expiry.
- **`testers remove` asks its question while the edit is open.** An answer given after Google
  expired the edit reports "closed by another change". That is rare, and the fix (run it again) is
  right.
- **`apps update --website ""` to clear a detail.** A PATCH with an empty string may be ignored by
  Google (proto3). The acceptance run can try it if the owner wants clearing.
- **Google's own error text with bidi characters inside an error line.** Google is the trusted
  party in this design. M9's later fix covers it anyway.
