# M5 final fix wave re-review (3d4fca9..fab4afb)

I read the fix report, the controller's two rulings for this wave, and the review package
(7 commits, 19 files). I also read the code around the diff: `release.rs` `notes` and `rollout`,
`submit.rs`'s list read and `has_state`, `PageSize::passes`/`problems`, `notes.rs`'s
`release_notes`, and `upload.rs`'s `local_notes` and warning text. I grepped every track write.
I ran `cargo nextest run -p droidless-store -p droidless-cli -p droidless-manifest` at `d981a07`:
866 passed, 0 failed. I did not rerun `just check`.

## Finding verdicts

- **I1, rollout and notes send an unreviewed production release to review** — ADDRESSED.
  `refuse_unreviewed_release` (`crates/droidless-store/src/submit.rs:312-346`) returns early
  unless `is_production(track)`. Otherwise it reads `releases.list` with the same parent
  `submit` uses (`:109`) and refuses with `[usage] <codes> on <track> has not been through
  Google's review — send it with droidless release submit --track <track> --version-code <n>`
  (exit 64) when any code of the release is `NOT_SENT_FOR_REVIEW` or `NOT_APPROVED` (reusing
  `has_state`).
  - In `rollout` (`crates/droidless-cli/src/commands/release.rs:632`) the call comes after
    `rolled_out`'s "already so" `Discard` and before `--dry-run`, the question and
    `write_release`. In `notes` (`:200`) it comes after `same_notes` and before `--dry-run` and
    `send`. The error goes through `Play::change`'s failure path, so the edit is deleted. All
    four rollout subcommands, with and without `--version-code`, go through this one closure.
  - Placing it after the no-change checks is safe. Those paths return `Change::Discard`: nothing
    is written, nothing is committed, the edit is deleted, and so nothing is sent to review. The
    cost is that the run prints "already so" (exit 0) for an unreviewed release, not a warning.
    That is Minor and acceptable.
  - Every write path on production: `tracks::update` is called only by `write_release`
    (`droidless-store/src/release.rs:419`). Its callers are `upload` (`refuse_production`,
    `upload.rs:73`), `create` (`release.rs:45`), `promote` (`:108`), `notes` (guarded), `rollout`
    (guarded) and `submit` (pre-flight). No other command writes a production release.
  - Reviewed releases are unaffected:
    `release_notes_replaces_the_notes_when_the_production_release_was_reviewed`, and the
    production rollout tests now script a `PUBLISHED` list and still pass.
  - Non-production tracks do not read the list:
    `rollout_set_does_not_read_the_release_list_when_the_track_is_not_production` asserts no
    `/releases` call.
  - Tests: four refusals (rollout complete and notes, each state). Each asserts the text, exit 64,
    no `PUT` and `DELETE …/e1`.
- **Four fixless internal errors** — ADDRESSED.
  - `crates/droidless-cli/src/commands/provision.rs:126`,
    `crates/droidless-store/src/provision/apply.rs:176` and `:245`, and
    `crates/droidless-cli/src/commands/testing.rs:72` each add `.with_fix("report this as a
    bug")`. Their causes hold no " — ", so each has exactly one.
  - The two `apply.rs` errors are pinned whole by
    `apply_fails_the_step_with_a_fix_when_its_area_is_unknown` and
    `work_is_an_error_with_a_fix_when_a_testing_step_names_no_group_and_track`.
  - The other two cannot be reached. They were read and not tested.
- **Spaces-only release notes are empty** — ADDRESSED. `validate.rs:258` is
  `text.trim().is_empty()`. `release_notes` (`droidless-store/src/notes.rs:18-34`) judges the
  files by `validate`, so `upload`, `create`, `notes`, `submit` and the pre-flight's
  `manifest-valid` all refuse such a file. Test:
  `validate_finds_an_error_when_a_release_notes_file_holds_only_spaces` (spaces, tab, newlines).
- **form_factor's fix names all four prefixes** — ADDRESSED. `release.rs:190` fix: `use the prefix
  wear:, automotive:, tv: or android_xr:, or no prefix`. `tracks.rs:95-99` still refuses tv and
  xr for `tracks create`, with its own fix. The store and CLI message tests were updated.
  `cli.rs:415` still says "a wear: or automotive: prefix", which is right for `tracks create`.
- **M1, next-build ignores --config** — ADDRESSED. `next_build.rs:20` calls
  `require_no_overlay()` first. `next_build_is_exit_64_when_a_config_overlay_is_given` asserts
  exit 64, the message and no request.
- **M2, bundle-16kb fix names only AGP** — ADDRESSED. `fix_16kb` (`preflight.rs:501`) uses the
  same tests as `PageSize::problems`: a library `!ok` gives the NDK r28 /
  `-Wl,-z,max-page-size=16384` / prebuilt fix, and `Aligned4K | Unspecified` gives the AGP 8.5.1
  / `useLegacyPackaging` fix. The branch runs only when `!passes()`, so at least one part is
  present and the fix is never empty. `upload`'s warning (`upload.rs:147`) still has one " — ".
  Both halves are tested, each asserting the other half is absent.
- **M4, doc lines** — ADDRESSED.
  - `release.md:199` reads `both alpha` and `:576` reads `waits on production`.
  - `"verify": null` is gone from `release.md` and `provision.md`.
  - `provision.md:159-161` excepts the data-safety step.
  - `release.md:279-282` names which commands keep fields and which write a new release.
  - Triage items 12 (`checked` for `upload-key`) and 15 (the null list, the reasons `upload-key`
    is left out) are reworded to match the code.
  - I1 is documented at `release.md:41-43`, in `release notes` (`:215-219`) and in
    `release rollout` (`:316-317`, `:359-364`), and each matches the code.
    `--dry-run refuses it too` is true: the refusal comes before the dry-run branch.

## New breakage in the fix diff

None Critical or Important. Minor:

- `submit.rs:343-345`: for `NOT_SENT_FOR_REVIEW` the fix routes the user to `release submit`. Once
  the pre-flight passes, that command exits 24 with the Console checklist (`submit.rs:247-248`),
  so the user takes two steps to reach the Console. The controller's ruling chose this, and the
  pre-flight does run on the way.
- `submit.rs:341`: "has not been through Google's review" is inaccurate for `NOT_APPROVED`,
  which Google did review and rejected. This is wording only.

## Out-of-scope observations

None.

## Verdict

**Fix round:** All findings addressed, no new Critical/Important breakage.
