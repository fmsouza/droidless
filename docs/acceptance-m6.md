# Milestone 6 acceptance: the Play Console steps

Milestone 6: the Play Console session (`auth login`), and the steps Google's API lacks, done
through the Console's own pages: `apps create`, the App content declarations and the store
settings in `store pull` and `push`, the data safety export, email lists of testers, a track's
countries, the Publishing overview, the service account's invitation, `provision apply` and
`release submit` with a session, and `live-check --web`.

The owner runs these on the app Task 8 named, written `<package>` here, and records each result in
a pull request of its own. Record no account value: no developer or app ID, no address, no
package; write `<package>`, `<developer>`, `<list>` and `example.com` addresses. The commands are in
[the Play Console steps](console.md), [the listing](listing.md#the-web-parts),
[tracks and testers](tracks.md#email-lists-of-testers-web) and
[releases](release.md#release-review-status-and-send-web). Nothing here was run by droidless's own
CI: its tests script every Console answer, and the opt-in browser test uses local fixture pages.

**W3, W4 and W5 change the live listing.** Task 8 allowed only reads on this app, so each of them
runs only on the owner's explicit yes, given for that step. Every write runs first with
`--dry-run`. `apps create` and `release review send` run only on the owner's explicit yes too;
without it they are recorded as "probed, not run".

| # | Criterion | Result |
|---|---|---|
| W1 | `auth status`, then `auth status --check`: the session is held and works. | Passed 2026-12-17: `console: works`, exit 0, once the developer list was read from the page's new `startupData` meta tag (the Console moved it out of `window.serializedInitialChunks`). |
| W2 | `store pull --only declarations,settings`, then `store push --dry-run`: the push shows nothing to send for those parts. | Passed 2026-12-17: `webChanges` and `byHand` `[]`, `Dry run: nothing was sent.`, exit 0. One `Not checked` line, `settings`' app type, which M6b manages. The pull rewrote `play/app.yml` and dropped its comments. |
| W3 | On the owner's yes: the privacy policy changed through `store push` and read back, then changed back. | Passed 2026-12-17: the dry run listed the one change; each push sent it (`webSent: 1`, exit 0) and read it back; the last dry run showed nothing. The first runs landed the value but stopped on the Console's new post-save dialog (exit 25); fixed, see the open items. |
| W4 | On the owner's yes: one tag off and on again. Tags are read only in M6, so push lists each change as a step by hand and the owner makes it in the Console; pull reads it back. | Passed 2026-12-17: the push listed `untick "Weather"`, then `tick "Weather"`, sending nothing; after each change by hand the pull read it back and the push showed nothing. |
| W5 | On the owner's yes: an email list put on the internal track and taken off again. | Passed 2026-12-17: `Added 1 email list to the testers of internal.` and `Removed 1 email list from the testers of internal.`, exit 0 each; a dry run after each read the list as on, then off. |
| W6 | `release review status`: managed publishing, the last published time and whether changes wait. | Passed 2026-12-17: `Managed publishing: off`, the last published time, `Nothing waits to be sent for review.`, exit 0; the same after W3–W5. |
| W7 | `live-check --web --app <package>`: every row `ok`, exit 0. | Passed 2026-12-04 (read only, nothing pressed or saved): 19 rows `ok`, exit 0, after the fixes of Task 20's Step 3 (the age-band selectors, `save-button` on the internal track, countries probed on a closed track). Passed again 2026-12-17: 19 rows `ok`, exit 0, three runs. |

## Steps

Run from a project whose `droidless.yml` or `play/app.yml` names `<package>`, or pass
`--app <package>` to each command, on Linux or macOS (the session is not available on Windows in
this milestone). Sign in first with `droidless auth login` if `auth status` shows no session.

1. **W1.** `droidless auth status`. Passing: a `console:` line, `signed in <time> for developer
   <developer>`, with `; last worked <time>` once a command has used it. Then
   `droidless auth status --check --json`: passing is `"works": true` under `session`, and exit 0.
   A `console: does not work: … — …` line is a failure: record its cause.
2. **W2.** `droidless store pull --only declarations,settings --app <package>`. It writes
   `declarations`, `category` and `tags` into `play/app.yml` (and asks before it replaces a local
   value). Then `droidless store push --dry-run --app <package>`. Passing: nothing under `Changes`
   or `By hand in the Play Console` for `declarations` or `settings`, no `Not checked` line for
   them, and `Dry run: nothing was sent.`; exit 0. With `--json`, `webChanges` and `byHand` are
   `[]`. Record any change it lists: a pull followed by a push must send nothing. The one expected
   exception is the content-rating step when the app has no submitted rating.
3. **W3.** Only on the owner's yes. Set `declarations.privacyPolicy` in `play/app.yml` to another
   address (`https://example.com/privacy-test`), then
   `droidless store push --only declarations --dry-run --app <package>`: passing lists one change,
   `privacyPolicy`, from the old address to the new. Then the same without `--dry-run`: passing is
   one Console change sent (`webSent: 1` with `--json`), exit 0, and the Console's App content page
   shows the new address. Put the old address back in `play/app.yml` and push again: passing is the
   same, back to the old address; a last `store push --dry-run` shows nothing. Record whether the
   Console showed a saved notice after Save (the open item below).
4. **W4.** Only on the owner's yes. Remove one tag, `<tag>`, from `tags` in `play/app.yml`, then
   `droidless store push --only settings --dry-run --app <package>`. Passing: no change sent, and a
   step under `By hand in the Play Console` that names the tag's English name to untick; exit 0.
   Untick it by hand in Store settings, then `droidless store pull --only settings`: passing is
   `play/app.yml` without that tag, and `store push --dry-run` shows nothing for `settings`. Add
   the tag back in `play/app.yml` and repeat: the push lists the tag to tick, the owner ticks it,
   the pull reads it back.
5. **W5.** Only on the owner's yes. `droidless testers lists list` names the developer's email
   lists; pick one, `<list>`, that is not on the internal track. Then
   `droidless testers add --track internal --list "<list>" --dry-run --app <package>`, then
   without `--dry-run`. Passing: `Added 1 email list to the testers of internal.`, exit 0, and the
   track's Testers tab shows the list ticked. Then
   `droidless testers remove --track internal --list "<list>" --app <package>` and answer yes.
   Passing: `Removed 1 email list from the testers of internal.`, exit 0, and the tab shows it
   unticked again.
6. **W6.** `droidless release review status --app <package>`. Passing: exit 0 and three lines,
   `Managed publishing: …`, `Last published: …` and `Nothing waits to be sent for review.` (or
   `Changes are waiting in the Publishing overview; droidless cannot list them yet.`, which is
   also a pass: record it). Compare each with the Publishing overview.
7. **W7.** `droidless live-check --web --app <package>`. Passing: every row `ok`, `"ok": true` with
   `--json`, exit 0. A `FAIL` row names the read or the controls that changed. Already run on
   2026-12-04; run it again before the other steps if the Console may have changed since.

## Probed, not run

`apps create` and `release review send` change the account for good or send the app to review, so
they run only on the owner's explicit yes. Until then:

- **`apps create`**: probed, not run. W7's `web:create-app` row opened the Create app form and
  found its controls, and pressed nothing. On the owner's yes, for a new app the owner wants to keep
  (a Play Console app cannot be deleted): `apps create … --dry-run`, then without it; passing is
  the question, then the app in `apps list --web` with its default language set.
- **`release review send`**: probed, not run. W7's `web:publishing` row read the Publishing
  overview, and W6 reads it again. In this milestone `send` presses nothing while changes wait:
  it ends in exit 24 with the overview's checklist, and in `Nothing waits to be sent for review.`
  (exit 0) when nothing waits.

## Open items to check at acceptance

What the tasks could not see without a change on a live app. Each is checked at the first live run
of its step, on the owner's yes, and recorded here.

- Task 8: the saved notice after a real Save. Checked at W3 (2026-12-17): no snackbar; the Console now ends a save in a "Go to Publishing overview?" dialog (`message`, `yes-button`, `no-button`, `close-icon-button`). `wait_saved` takes that dialog as the save done and closes it, and the read-back still decides.
- Task 10, the first live `apps create`: whether it shows a saved notice, and how soon the Console's
  app list shows the new app.
- Task 10: the result of the package check for a package another developer holds.
- Task 10: the `play-app-signing` and `export-laws` links (written from memory) against the create
  form's own links.
- Task 11: the ads "no" radio, chosen by position (`material-radio:nth-of-type(2)`), and which radio
  is Yes.
- Task 12: record the content-rating questionnaire's form on a test app, on the owner's yes, then add
  its write.
- Task 12: target audience's field `11` against the `adults-only-checkbox` (if it is the checkbox,
  tick it with 18+).
- Task 12: the number of Next presses of the target-audience stepper, and how long each takes to
  settle.
- Task 14: record the category options' and the tag rows' controls (or a path through the tags
  dialog's search), then add the writes (W4).
- Task 14: the category read-out turned into an ID, against a few other categories.
- Task 14: the category read-out of an app with no category, and whether it can show empty text
  just after it appears.
- Task 15: the first live `store data-safety pull`, on the owner's yes: the export control and any
  dialog it shows.
- Task 16 (or M6b): a country-code attribute, or a search path, on the countries tab, so countries
  can be set.
- Task 16: the first live `testers lists create`, on the owner's yes: how `email-input` takes
  addresses, and its confirm dialog.
- Task 16: whether `create-email-list-component` leaves the page after Create, and `press_enter`
  against a real browser.
- Task 17: the next time changes wait, record the Publishing overview's changes section, its Send
  for review control and its confirm dialog (read only), then add the press.
- Task 17: on the app's next release, read the overview with changes waiting, in review and
  rejected; field `1.1` with managed publishing on; whether the tour's carousel is a
  `[role=dialog]`.
- Task 18: the first live `users invite --service-account`, on the owner's yes (this app's API
  account is already invited, so it reads as done).
- Task 18: whether filling `email-input` and pressing Enter submits the invite form before an app is
  added (at that first live invite).
- Task 19: the internal track's name in the Console (`internal`). Checked at W5 (2026-12-17): `internal` works.
- Task 8, Step 6: the session's 24-hour and 7-day readings with `auth status --check`.

## Not checked

- Windows: the Console session moves to milestone 6b; Windows keeps the checklists.
- A developer account that reaches a single developer: the sign-in's picker was seen only for an
  account that reaches two.
- The `[web]` commands of milestone 6b.
