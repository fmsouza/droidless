# M4 fix wave re-review (562f112..a3f3831)

Read the diff and the fix report. Nothing was run. The report's red-then-green claims were checked
against the diff only, and each finding has a named test.

## Finding verdicts

- **M1, media.lock write after commit** — ADDRESSED. `push.rs` wraps the failure in
  `media_lock_failed` (`[config] the listing was committed, but play/media.lock could not be
  written: … ; the data safety form was not sent`, fix `make play/ writable, then run droidless
  store push again`). The tail appears only when `form_due`. The doc comment now states the order
  (media lock, then form). Test: `push_says_the_listing_was_committed_when_the_media_lock_cannot_be_written`
  checks the cause, the single " — ", a commit call and no `dataSafety` call.
- **M2, data safety error after commit** — ADDRESSED. `send_form` and `write_form_lock` are split.
  A lock failure says Google accepted the form, and adds "the listing was committed" after a
  commit. `send_data_safety` (the `data-safety push` path) uses the same wrapper. The fix is
  worded by cause in `form_failed_after_commit`. Tests: 403 gives the "run data-safety push" fix,
  the existing 400 test still gives the CSV fix, and both lock failures are covered. See the
  concern on "answered 400" below.
- **M3, errors after the swap** — ADDRESSED. (a) `old_left_behind` is tested with a real failure
  (`swap_in_says_root_holds_the_listing_when_the_old_tree_cannot_be_removed`). (b) The undo
  failure arm in `swap_in` is correct: `Ok(()) => error`, `Err(_) => listing_in_old`. It is tested
  only through the builder, and that is acceptable (see below).
- **M4, empty push hides On Play only / Not checked** — ADDRESSED. `pushed_text` falls back to
  `render(plan)` when no part was written. `render` still returns `Nothing to send.` for a truly
  empty plan. `declined` returns earlier, so a declined push does not print the plan or "The
  commit sends…". JSON gains `findings`, and validation warnings come first in `warnings`. Both
  new CLI tests cover this. The docs were not updated for it (see New Breakage).
- **M5, tests that guard nothing** — ADDRESSED. The decline test now has a changed
  `data-safety.csv` and `--only text,data-safety`, asserts no `dataSafety` call, no lock and
  `changes.len() == 2`, so the form step is in the plan. `!outcome.declined` is still in
  `form_due`, and the report shows a mutation check. The upload test fails on the second of two
  uploads after a first answer with a different hash. It asserts two uploads, a trailing
  `DELETE`, no commit and no lock.
- **M6, warning path** — ADDRESSED. `not_read` gives `play/listings/<l>/screenshots/<type>
  (position N)` or `play/listings/<l>/<stem>`. `locale_of` is gone and nothing else used it. Both
  forms are tested.
- **M7, docs** — ADDRESSED. (a) A file in `screenshots/<type>/` is a validate error, and a
  changing pull removes it after the question. (b) A skipped image makes the next push ask to
  delete Play's. (c) The `media.lock` rewrite wording is now correct. The new wording after a
  commit or swap is also documented. One layout blemish: the new "A skipped image…" paragraph
  sits between "…not pulled, with a warning." and its continuation "Play lists an image's address
  as a preview…", which now reads as detached. Minor.
- **M8, unsafe language to a path** — ADDRESSED. `read_remote` refuses any language that fails
  `is_locale_code`, in the `account` stage, with a fix, before it reaches the map. `..`, `en/US`,
  `en\US` and the empty string all fail the shape check, and all are tested. The check runs for
  every part, so `--only media` is covered too.
- **M9, locale-name finding filtered by --only** — ADDRESSED. `part: None` is kept by
  `retain(part.is_none_or(..))` at `validate.rs:139`. The new test uses `--only media`.
- **M11, unreachable `let Some(dir)`** — ADDRESSED. One `let (Some(dir), Some(file)) … else`. A
  missing `play/` already gave the CSV-missing error, so behavior is unchanged.

## The implementer's concerns

1. **M3 double failure tested only through `listing_in_old`.** Acceptable. The double failure
   cannot be forced without a file system seam. The second rename and the undo both need write
   access to the same parent, and that cannot change between the two calls. The arm is three
   lines, and the message is tested for the single " — " and the content. The one gap is that a
   mutation swapping the two arms is not caught. I would not block on it. The undo's own error
   is dropped on purpose, and the first rename's cause is kept.
2. **M2 matches "answered 400" in the cause.** Acceptable for now, but brittle. The cause is
   built in one place (`droidless-http/src/google.rs:67`, `{method} {path} answered {status}`),
   and the check handles `4000` and requires `Stage::Account`. Two weaknesses remain. Google's
   own message text is part of the cause, so a message that contains " answered 400" could
   misroute the wording. And the status is not a structured field on `Error`. Both only change
   which fix sentence the user reads, never what is sent. A structured status on the error is the
   proper fix. Ledger it for later. It does not block.
3. **chmod tests as root.** They would fail as root. Do not skip silently. The three new
   permission tests are `swap_in_says_root_holds_the_listing_when_the_old_tree_cannot_be_removed`,
   `push_says_plays_form_was_accepted_when_only_its_lock_cannot_be_written` and
   `push_says_the_listing_was_committed_when_the_media_lock_cannot_be_written`, plus
   `send_data_safety_says_google_took_the_form_when_only_its_lock_cannot_be_written`. All four
   rely on a 0o500 directory refusing writes, and root ignores that. As root the operation
   succeeds. In the push tests `result.unwrap_err()` panics. In the swap test `swap_in` returns
   Ok and `unwrap_err` panics. CI on GitHub's non-root runners is fine. A Docker run as root
   would fail four tests. The repo already has the precedent. `rescue_test.rs:190-193` starts with
   `if fs::owner_and_mode(root.path())…0 == 0 { return; }`. These four should use the same guard
   (a small shared helper in the store tests is better than four copies). An early return makes
   the test pass without testing, which is what the project already accepts for this case, and
   the non-root CI leg still runs them. Fix before merge, since the project's own local check is
   Docker as root.
4. **`is_locale_code` made `pub`.** Fine. It is a pure function with `#[must_use]` and a doc
   comment, exported in `lib.rs` next to its sibling `validate`, and the store needs the same
   rule validate uses. It is the minimal way to share the D27 shape. No new dependency or
   unsafe.

## New breakage in the fix diff

- **Important (docs), `docs/listing.md` push JSON section (~lines 425-455):** the JSON example has
  no `findings` key, and the text still says "`warnings` holds what the uploads noticed". Both are
  now false: `warnings` starts with the validation warnings as `warning  path  message` lines, and
  `findings` is new. Additive for scripts, but `docs/listing.md` is the contract and the commit
  `a3f3831` is the docs commit for this wave. Add `findings` to the example and fix the sentence.
  The same applies to the `--dry-run` JSON, which now also has both keys.
- **Important (tests, environment), the four chmod tests above:** they fail when the suite runs as
  root.
- **Minor, `remote.rs` doc comment:** the `# Errors` line is joined into one long line, then the
  next line carries only "in a pull).". Reflow it. rustfmt does not touch comments.
- **Minor, `push.rs` `form_failed_after_commit`:** it stays at `Stage::Account` (exit 20) for a
  `Config`-stage cause (an unusable CSV) after a commit. This is the old behavior, and it is
  still `[stage] cause — fix` with one " — ".
- **Minor, behavior of M8:** `push --only media` and `--only text` now fail for an app whose Play
  account lists a language outside the code shape. Before, such a language was ignored by push.
  This follows D27, and it is the account's problem, but say it in `listing.md`.
- Checked and clean: no error changed to a shape other than `[stage] cause — fix` (the new tests
  assert exactly one " — "); the guard `!outcome.declined` is intact; the declined output is not
  affected by M4; no existing JSON key changed or was removed.

## Out-of-scope observations

- `context_test.rs:612-626` (`store_put_succeeds_with_a_warning_when_the_state_file_cannot_be_written`)
  also uses a 0o500 directory with no root guard. It would fail as root too.
- `error.cause()` of an `fs` error is dropped into new causes (M1, M2, M3). A path inside a cause
  that itself contained " — " would break the single-separator rule. Not seen in practice.
- Tests restore permissions after the assertion block's `unwrap_err`, but a panic in Act would
  leave a 0o500 tempdir that `TempDir` cannot clean up. A drop guard would be neater.

## Verdict

**Fix round:** all ten findings addressed. No new Critical breakage. Two Important items to fix
before merge: the push JSON docs (`findings`, `warnings`) and the root guard on the four chmod
tests.
