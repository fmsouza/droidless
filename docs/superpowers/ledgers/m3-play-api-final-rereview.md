# M3 final review fix wave: re-review (60f6413..a02fed2)

## Verdicts

- M1 testers PUT dropped unknown fields: ADDRESSED. `testers.rs` `replacement(found, &planned)` builds `Testers { google_groups, ..found }` after `found.google_groups.take()`, in both `add` and `remove`. Test `testers_add_and_remove_send_back_the_fields_the_pin_does_not_list_when_google_has_them` checks the PUT body of both commands holds `newThing`.
- M2 commit read-back replaced clearer messages: ADDRESSED. `edit.rs` `commit` maps any 5xx to `Commit::Unknown` (deleted, not read back), and a refusal that `commit_fix` explains to `Commit::Explained` (fix kept, not read back). Tests: `commit_says_its_outcome_is_unknown_when_google_fails_on_its_own_side` (500, 502, 504, no GET) and `commit_keeps_its_fix_and_reads_nothing_back_when_google_refuses_it_for_a_known_reason`. `Refused` still reads back.
- M3 reply and invite JSON shapes: ADDRESSED. `reviews.rs` `report` and `users.rs` `report` print `changed` and `dryRun` on every path (dry run, decline, success). Five tests assert the full documents.
- M4 track checked before the token: ADDRESSED. `segment("track", ..)?` follows `require_app()` in `tracks show` and `testers list|add|remove`. Tests assert exit 64, the exact message and zero requests sent. `live_check` uses a fixed track, so there is no other site.
- M5 `--upload --paginate` fix text: ADDRESSED. The `--upload` check now comes first in `api.rs` and the dead branch in `send_upload` is gone. The test asserts the exact message.
- M6 non-UTF-8 reply file: ADDRESSED. `reviews.rs` `reply_text` uses `String::from_utf8` and fails with a `[usage]` error before any token. The test asserts exit 64, the message and zero requests.
- M7 docs: ADDRESSED. `builds.md` has the unquoted example and "refuses a path that exists when it starts". `cloud.md` has both Cloud login errors, and the exit table rows 10 and 20 are updated. Both texts match the `user.rs` messages.
- M8 address Google returned: ADDRESSED for `users update` and `grants set|remove`. `found_name` takes the `email` of the matched `User` and falls back to the typed one. Test `users_writes_use_the_address_google_returned_when_the_typed_one_differs_in_case` covers the four write paths.

## New Critical or Important findings

None.

Minor, in the fix diff:
- `testers.rs`: the `# Errors` doc comments of `add` and `remove` have lines over 100 columns. rustfmt does not wrap comments, so `just check` passes. The `reviews.rs` doc was rewrapped in `a02fed2` and these were missed.
- `reviews.rs`: the reply `result` is `Some(Default)` when Google omits `result`, which prints `{}` with `changed: true`. This is sound, since the reply was sent.

## Judgment on the implementer's choices

- (a) Acceptable. `result` is the inner `ReviewReplyResult`, and the shape is steady. It drops any top-level key Google adds to `ReviewsReplyResponse`, so note it in `reviews.md` or take the whole answer later. Not blocking.
- (b) Right. A 5xx on a commit may mean the commit happened, so "unknown" is the honest report. A 503 that survives `Retrying` has failed every retry, and the line names the status and omits Google's text, as the existing unknown-outcome error does. The cost is a possible needless "check Play Console".
- (c) Fine. `users remove` never reads the list, so there is no Google spelling to use. The case question is for the acceptance run. Record it there if it is not already recorded.
- (d) Fine. The gate required the link (the docs check), and the line is minimal and sits next to the M2a and M2b reviews.

## Out-of-scope notes

- `users remove` sends the typed address. If Google compares paths with case, `remove` is the one write left that can 404. Add it to the acceptance items (users).
- M9, M10 and M11 stay routed to M4, M5 and M4 respectively, as the ledger says.

## Verdict

All findings M1-M8 addressed, no new Critical or Important breakage.
