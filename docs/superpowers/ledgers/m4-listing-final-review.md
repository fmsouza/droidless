# M4 (listing as files) — final whole-branch review

Range: `639d0e0..794bd04` (70 commits). Branch `m4/listing`, draft PR #5. I did not read the
package (`review-639d0e0..794bd04.diff`) line by line. For new files I read the source at HEAD,
and for changed files I read `git diff 639d0e0..794bd04 -- <paths>`. I read in five passes by
area: (1) `droidless-store` whole (`swap`, `pull`, `push`, `build`, `plan`, `remote`, `pool`,
`render`) and the test names of `pull_test`, `push_test` and `swap_test`, with two decline and
failure tests read in full; (2) `droidless-manifest` (`layout`, `tree`, `validate` up to the image
rules, `text`) and the parts of `project`, `app` and `lock` the store uses; (3) the token path to
the image host (`droidless-play/src/image.rs`, the diffs of `hosts.rs`, `ureq_transport.rs`,
`google-auth/client.rs`, `external_account.rs`, `play/client.rs`); (4) `droidless-cli`
(`commands/store.rs` whole, the diffs of `context/api.rs`, `context.rs`, `cli.rs`, `registry.rs`,
`commands/mod.rs`, `testers.rs`, the test names of `store_test.rs`), and `droidless-core`'s diffs
(`fs.rs`, `output.rs`, `error.rs`, `config.rs`), `api-drift.yml`; (5) `docs/listing.md` whole,
checked claim by claim against the code, and spot checks of `security.md`, `credentials.md`,
`architecture.md`, `AGENTS.md` and `users.rs` for the items routed to Task 16. Then I triaged the
ledger. No subagent was used, and nothing was run except `git` and `grep`.

## Verdict

**Ready with fixes.** 0 Critical, 0 Important, 11 Minor. Ten Minors are small and should go in one
fix wave before the merge. One can wait for M5.

Pull does not lose local work. Every path under `play/` falls into one of three cases. A file no
part owns is copied byte for byte. An owned file in a part that was not asked for is carried. An
owned file in an asked part is either equal and carried, or listed as `~` or `-` and asked about.
I found no owned file that a pull drops without listing it. A failure while writing removes the
partial tree. A failed second rename puts `play/` back. Leftovers stop the next pull or are
cleared as D18 says. Push writes nothing under `--dry-run`. It deletes nothing remote-only without
`--prune` and a confirmed question. A shrinking group asks, and the default language is guarded
against the language the edit will hold. No Google token can reach an image host: three
independent guards stop it. The Minors are in three groups. Errors after a commit or a swap do not
say what already happened. The human output of a push with nothing to send hides `On Play only`.
And there are gaps in the docs and tests on the paths that matter most.

## What was checked, and what was not

| Check | Result |
|---|---|
| `just check` at `794bd04` | **not run** by me; reported green (1456 tests) by the controller, and the Task 16 ledger line agrees |
| Every `minor (deferred` line of the ledger (34) and the three `⚠️ →` routings | triaged below; the routings to Task 9 and Task 16 landed (`remote.rs:52-70`, `security.md:221`, `credentials.md:300`, `listing.md:244-245`, `architecture.md:47-80`, `AGENTS.md:40-41`, `users.rs:395`) |
| The M3 final review's items sent to M4 (bidi marks, the drift comment, `accepts` subtypes, the expiry compare, Google's spelling in `users remove`) | all landed: `output.rs:48-68`, `api-drift.yml:58-70`, `play/client.rs:207-220`, D25/D26 in `users.rs` |
| Anything against Google, the acceptance run (B1–B10) | **not run**; the owner's |
| Working tree after the review | unchanged; only this file is new |

## Strengths

- **The swap is sound** (`swap.rs:61-74`, `pull.rs:493-544`). `write_partial` copies every file
  whose `owner` is `None` (dotfiles, notes, `data-safety.*`, `release-notes/`, files the reader
  does not know), then writes the target with `create_file` (create-new, so two writers to one
  path fail instead of overwriting). `fs::rename` refuses an existing target. `remove_tree` does
  not follow links, and `walk` refuses a linked root or a link inside the tree. A failed write
  removes the partial, and `play/` is not touched until both renames are reached. The undo puts
  `play/` back. Dry run returns before `approve` and before any write, and it leaves a `.partial`
  where it is (`pull.rs:472-474`).
- **One writer per path** (Task 10's ruling) holds by construction. `classify` splits paths into
  owned slots and kept ones (`layout.rs:60-106`), and `pull_plan` handles each owned slot on
  exactly one branch (`pull.rs:370-404`).
- **The plan never deletes without a question.** `deletions()` counts each dropped media position
  and each deleted subject (`plan.rs:82-99`). The CLI asks whenever it is above zero
  (`store.rs:109-115`), and the question runs inside the edit's closure, so a refusal under
  `--no-input` deletes the edit. Remote-only subjects stay without `--prune`, as
  `remote_only` (`build.rs:321-327`, `:359-365`). The D22 guard compares with the default
  language after the `PATCH` (`build.rs:294-307`, `:328-330`).
- **Writes follow D21.** A listing is `PUT` from what was read, with `unknown_fields` kept
  (`build.rs:46-49`). Details are a `PATCH` of the changed managed fields only (`build.rs:116-134`).
- **The token cannot reach the image host.** `fetch_image` uses the bare transport and builds its
  own request (`play/image.rs:41-72`). `ApiClient::exchange` refuses image hosts before it makes a
  token. `Hosts::check_request` refuses any request that carries a bearer to them. The GitHub
  request token is now kept to GitHub's host in `external_account.rs`. Errors name the host, not
  the opaque path (`ureq_transport.rs:187-195`). Each fetch is capped at 15 MiB, with a flag that
  tells the cap apart from a transport failure.
- **Order is kept under four workers.** A group's uploads stay in order on one worker. The pool
  returns results in group order, starts nothing after a failure, and turns a panic into a `[run]`
  error (`pool.rs:25-83`). Hashes are lower-cased on read and on upload, so the lock compares like
  with like.
- **Normalisation is applied the same way on both sides** (`text.rs:8-28`, `build.rs:59-61`,
  `pull.rs:192-200`). So a pull followed by a push sends nothing, and
  `store_pull_then_push_sends_nothing_when_play_is_unchanged` pins that at the CLI.
- **The wrong-app guard runs before any token.** `listing_app` refuses an `--app` that differs from
  `app.yml`'s `package`. `app_from_files` refuses a `droidless.yml` and an `app.yml` that disagree.
  Every store command refuses `--config` first.
- **`docs/listing.md` describes the code faithfully** on nearly every point I checked: the leftover
  cases, the exit codes, the dry-run texts, the lock semantics, the `[web]` parts, `--only` and the
  products refusal. The exceptions are in M7.

## Findings

### Critical

None.

### Important

None.

### Minor

| # | Where | What | When |
|---|---|---|---|
| M1 | `droidless-store/src/push.rs:335-337` | After a commit, a failed write of `play/media.lock` returns the bare `fs` error (`[config]`, exit 10). It does not say the listing was committed and sent to review. It skips the data safety form without a word, and no JSON is printed, so a script sees exit 10 and no `committed: true`. Rerunning re-uploads the re-encoded images and commits a second time. Fix: wrap it like the data safety error: `[config] the listing was committed, but play/media.lock could not be written: … — make play/ writable, then run droidless store push again`. Send data safety first or say it was not sent. The doc comment of `push` (`:299-306`, ledger Task 9) can say the order in the same change. (Ledger Task 9 → final review.) | **now** |
| M2 | `push.rs:292-296`, `:345-354`; `droidless-cli/src/commands/store.rs:378` | The data safety error after a commit always says `fix play/data-safety.csv`. That is wrong when the cause is a network failure or a 5xx, and doubly wrong when Google *accepted* the form and only `data-safety.lock` could not be written: the user is told the form failed. `data-safety push` shows that lock failure as a bare `fs` error, so the user cannot tell that Google took the form. Fix: split `send_data_safety` into the send and the lock write. Wrap the lock failure as `Google accepted the form, but play/data-safety.lock could not be written …`. Word the post-commit fix by cause: fix the CSV only on a 400, otherwise `run droidless store data-safety push`. (Ledger Tasks 9 and 15 → final review.) | **now** |
| M3 | `droidless-store/src/swap.rs:66-73`; `pull.rs:533-536` | (a) After both renames succeed, a failed `remove_tree(old)` fails the pull with a bare `fs` error. But `play/` already holds the pulled listing, and the next pull refuses on the `.old` it left. `listing.md:238-239` tells the user what to do only if they connect the two. (b) If the second rename fails *and* the undo fails, the user gets the rename's error while `play/` is missing and their listing sits in `play.<hex>.old`. Fix: wrap (a) as `play/ now holds Play's listing, but the old copy play.<hex>.old could not be removed: … — delete it`, and (b) as `… your listing is in play.<hex>.old — rename it back to play`. Both are a few lines in `swap_in`. (Ledger Task 11 → final review.) | **now** |
| M4 | `store.rs:151-176`, `:79-81` | A real push with no change prints only `Nothing to send.`, even when the plan has `remote_only` or `not_checked`. `approve` is not called for an empty plan, so `render` never runs. A user is not told that Play holds `listings/ja-JP`, or that a screenshot group could not be checked because Play gave no hash. `pull` and `push --dry-run` show both. Also, validation warnings reach stderr only, and the JSON's `warnings` holds only the upload warnings. Fix: when the plan has no change, use `render(&plan, …)` as the human text. Put the findings in the JSON (`findings`, as `validate` does). (Ledger Task 13 → final review.) | **now** |
| M5 | `push_test.rs:347-378`, `:498-521` | Two tests on the write path guard nothing. The decline test pushes `--only text` with no `data-safety.csv`, so removing `!outcome.declined` at `push.rs:344` fails no test: a form would be sent after the user said no. The no-lock-on-failed-upload test fails on the first upload, before any entry could exist. Fix: add a changed `data-safety.csv` to the decline test (with `data-safety` in `--only`) and assert no `dataSafety` call. Make the upload test fail on the second of two files after a first answer whose hash differs. (Ledger Task 9 → final review.) | **now** |
| M6 | `swap.rs:126-132` | The warning for a downloaded image droidless cannot read names `listings/en-US/phoneScreenshots position 2`. That is not a path: it lacks `play/` and `screenshots/`, against D32. Fix: name it with the item's path (`play/` plus `group_item_path`), as the address warning does with its subject. (Ledger Task 11.) | **now** |
| M7 | `docs/listing.md:67-69`, `:211-215`, `:291-292`, `:387-391` | (a) A file that is not an image inside `screenshots/<type>/` (say `notes.txt`) is read as a screenshot (`layout.rs:81-85`). It is a validate error, and a pull that changes the group removes it, after the question. The docs say files droidless does not read are kept and never removed by pull. Say what happens to this case. (b) "A pull followed by a push sends nothing" does not hold when the pull skipped an image (a format other than PNG or JPEG, or an address it does not fetch). The next push then sees a shorter group and asks to delete Play's image, and `--yes` deletes it. Say so next to the skip warning. (c) "a push … removes the lines of files you no longer have": push rewrites `media.lock` only when it commits with `media` asked. | **now** (docs) |
| M8 | `pull.rs:366-376`, `:191`, `swap.rs:123` | Pull joins Play's `language` into file paths with no check. Validate refuses a directory name outside D27's shape, but pull would write it. Under `--only text`, no `images.list` call (whose `segment` refuses `..`) runs first, so a language containing `/` or `..` would be created outside `listings/`, or outside the partial tree. Google is trusted, but this is the one place a remote string becomes a path. Fix: refuse a listing whose language fails `is_locale_code` in `read_remote` (`[account] Play listed a language droidless cannot name a directory after — …`). Make the check `pub` in `droidless-manifest`. | **now** (one check) |
| M9 | `droidless-manifest/src/validate.rs:180-186` | A locale directory with a bad name is filed under part `text`, so `push --only media` filters the finding out and uploads to that locale anyway. The name is not a text problem. Fix: `part: None`, so every `--only` sees it. | **now** (one word) |
| M10 | `droidless-store/src/remote.rs:59-70` | Every push, dry run and pull with `media` makes one `images.list` per type for every language Play has, one after another. An app with 60 languages makes 480 reads before the diff appears, and a push holds its edit open that long. That includes Play-only languages that push never plans (ledger Task 9). Fix: run the reads through `each_group`, and on push read only the languages `play/` has (plus remote-only ones under `--prune`). | M5 (where `push` runs in every release) |
| M11 | `store.rs:367-369` | The second `let Some(dir)` cannot be reached, and its error has no fix, against golden rule 8 (ledger Task 15). Fix: bind `dir` once, before `file`. | **now** (with M4's file) |

## Decisions asked for

None. M2's wording by cause needs only the status the error already carries.

## Triage of the ledger's deferred minors

34 lines: **8 fix now**, **5 later milestone**, **21 fine**.

**Must be fixed before merge** (the fix wave below)

| Ledger line | Reason | Finding |
|---|---|---|
| Task 9: an error after the commit (media.lock write) does not say committed; the data safety wrapper's fix text | misleading after a commit | M1, M2 |
| Task 9: the decline test has no `data-safety.csv`; the vacuous no-lock test (the `workers: 2` and loose-assertion parts are fine: D11 forbids parallel scripted uploads) | the only guard of a send after "no" is untested | M5 |
| Task 9: push's doc comment says data safety before the locks | the same function as M1 | M1 |
| Task 11: removing the old tree fails without saying `play/` holds the new tree (the concurrent-pull part is fine: a second pull removes the first one's `.partial`, the first then fails with `play/` intact, and nothing is lost) | misleading after a swap | M3 |
| Task 11: the warning names `listings/<l>/<type>`, not a path (its test, stale doc and `.partial`-without-`play/` test parts are fine) | D32 | M6 |
| Task 13: "Nothing to send." hides `remoteOnly` and `notChecked`; warnings not in the JSON | the user is not told what was left | M4 |
| Task 15: the lock write after Google accepted the form is a bare `fs` error | misleading after Google's answer | M2 |
| Task 15: the unreachable second `let Some(dir)` (its test gaps are fine) | an error with no fix | M11 |

**Deferred to a named milestone**

| Ledger line | Milestone |
|---|---|
| Task 1: `rename` checks, then renames (a target appearing in between is replaced) | M10 (a no-clobber rename in `droidless-sys`, with Windows) |
| Task 1: Windows junctions and rename onto a directory, reasoned not run | M10 (the Windows legs) |
| Task 2: `Hosts::check` is still `pub` (only `hosts.rs` calls it) | M6 (the web milestone adds hosts) |
| Task 3: serde type errors echo the value; `build: [1]`'s untagged message; no quoted `build: "42"` case | M5 (first reader of `build`) |
| Task 9: push reads the images of Play-only languages it never plans | M5, with M10 above |

**Fine, no change needed**

- Task 0: the `users remove` doc comment and `users.md` (fixed: `users.rs:395`, Task 16 round 1);
  the no-access test gaps; a hand-written drift comment causing one duplicate (by design).
- Task 1: two test names left as `write_new_with_*`.
- Task 2: a live-check test that repeats another's assertions.
- Task 3: `architecture.md` and `AGENTS.md` (fixed by Task 16).
- Task 4: `load` reads each image whole (bounded by what the user put in `play/`); the
  `image_info` marker cases, a BOM in a lock, and an empty directory where a file is expected.
- Task 5: `shown()`'s absolute fallback, CSV row counting and leniency (Google checks the form);
  "holds two" for three files, the `_` arm, a false video warning for `:443` or `HTTPS://` (a
  warning only); the test gaps.
- Task 6: the `sha256:` prefix in render, the no-op guard, the shrink render test, `in_edit()`'s
  form.
- Task 7: validate does not require `title.txt` for a language Play does not have yet. Google's
  400 inside the edit is the backstop, the edit is deleted, and nothing is sent, as D5 accepts for
  limits. Validate cannot know Play's languages offline. Also the details slot match and its test
  gaps.
- Task 8: doc comments and test gaps.
- Task 10: test gaps, the quadratic lock retention (eight images per group), `file_name`'s empty
  fallback, the repeated `as_str`.
- Task 12: test gaps and the order of the `--only` and missing-`play/` errors.
- Task 13: the test gaps (data-safety-only result, an "n" answer, a warning that lets push go on).
- Task 14: `--yes` and "n" untested at the CLI. `pull_asks_and_writes_nothing_when_declined`
  covers the decline in the store, and `confirm` is M3's tested path. `declined` is not in pull's
  JSON: `changed: false` with items and `dryRun: false` already says it. Also the
  no-app message, the dry-run test, the round trip's negative check, and the dry-run wording.
- Task 16: the unreachable non-UTF-8 branch of `send_data_safety` (validate catches it first);
  one long line.

## Fix now (one wave)

1. **Errors after Google's answer.** `push.rs:335-337`: a lock failure after the commit says the
   listing was committed (M1). `push.rs:292-296`, `:345-354` and `store.rs:378`: the lock write is
   split from the send, and the fix is worded by cause (M2). Fix `push`'s doc comment while there.
2. **Errors after the swap.** `swap.rs:66-73`: a failed removal of `.old`, and a failed undo, say
   where the listing is (M3).
3. **Push's output.** `store.rs:151-176`: render a plan that has no change but has `On Play only`
   or `Not checked` entries; findings in the JSON (M4). `store.rs:367-369`: one `dir` binding
   (M11).
4. **Tests that guard the write path.** `push_test.rs:347`: data safety under a declined plan;
   `push_test.rs:498`: the second upload fails (M5).
5. **Paths.** `swap.rs:126-132`: the warning names a real path (M6). `remote.rs:38-46`: refuse a
   language that is not a locale code (M8). `validate.rs:180-186`: the locale-name finding
   belongs to no part (M9).
6. **Docs.** `listing.md:67-69`, `:211-215`, `:291-292`, `:387-391` (M7).

Items 1, 2, 4, 5 (M6, M8) are in `droidless-store`. Item 3 is `droidless-cli`. Item 5's M9 and
M8's helper are in `droidless-manifest`. Item 6 is docs.

## Declined to judge

- **Push replaces a whole group, or a text, without a question.** Only deletions ask (D9, Global
  Constraints). A group that keeps its length but changes is a replacement the user's files asked
  for.
- **`--prune` deletes a remote-only group whose images Play lists without `sha256`**
  (`build.rs:354-376`). D3 says such a group is left alone "on push". But a group with no local
  file is not compared, the deletion is what `--prune` asks for, and it is confirmed. The owner
  can narrow D3's wording or the code.
- **A dry-run push opens and deletes an edit.** This is documented, and it is M3's pattern.
- **`Retrying` repeats an image upload answered 429 or 503.** If Google had stored it, the group
  gets a duplicate and its order shifts. The next push sees the difference and replaces the group.
  This is M2b's ruling on POST retries.
- **What `=s0` serves** (original or re-encoded bytes, or WebP to some clients), and whether it
  redirects, which droidless refuses. These are acceptance B3 and B4.
- **Two pulls at once in one project.** D18 assumes one. The worst case is a failed pull with
  `play/` intact.
- **An emptied text file** (an empty `video_url.txt` or `short_description.txt`) sends an empty
  value to Play. That is an edit the user made, not a deleted subject, and Google decides whether
  to take it.
- **`data-safety pull --from` writes the lock,** so the next push does not send an unchanged
  Console export. That is D1's meaning of "last sent or imported".
- **On a case-insensitive file system,** `Title.txt` kept beside a pulled `title.txt` makes pull
  fail at `create_file` with `play/` intact. That is safe, and too rare to design for.
- **M3's commands take the app from `droidless.yml` or `play/app.yml` without `--app`** now
  (D15, the spec). A malformed `play/app.yml` therefore fails them when `--app` is not given.
