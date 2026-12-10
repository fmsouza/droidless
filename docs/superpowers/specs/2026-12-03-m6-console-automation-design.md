# Milestone 6: the Play Console steps from the command line

Amends `2026-11-30-droidless-design.md` (the spec): its sections "Console session transport", "The
Console web session" and the `[web]` rows of "Commands". Where they differ, this document wins for
milestone 6.

## Intent

A new app should go from nothing to a closed testing track without anyone clicking through Play
Console. droidless does it today for everything Google's official API covers. The rest is still
done by hand.

The Portavia run (fmsouza/droidless#13, 2026-12-03) showed exactly which steps are still manual.
The owner gave the go-ahead and chose how droidless reaches them (the Hybrid approach below).

These were done by hand in the Console during that run:

| Step | Console page | Official API |
|---|---|---|
| Create the app (name, package, default language, app or game, free or paid, three declarations) | Create app | none |
| Invite the service account to the developer account | Users and permissions | `users.create`, but only with a person's credential, never the service account inviting itself |
| Privacy policy URL | App content | none |
| Ads | App content | none |
| App access: restricted, and the reviewer's sign-in | App content | none |
| Target audience | App content | none |
| Policy declarations: advertising ID, government apps, financial features, health | App content | none |
| Content rating: the IARC questionnaire, its terms and applying the rating | App content | none |
| Data safety: get the CSV the first time | App content | push only (`store data-safety push`) |
| Category and tags | Store settings | none (`details` holds only the contact details and the default language) |
| Email list of testers, and the list on the track | Testing → Testers | Google Groups only |
| Countries of a testing track | Testing → Countries | read only (`countryavailability`) |
| Send the changes for review | Publishing overview | none |

## Goals

- Every step in the table runs as a droidless command, or as a part of `store push`. Each one has
  `--dry-run`.
- App content becomes data in `play/app.yml`. `store pull` writes it and `store push` sends it.
  As with the rest of `play/`, a pull followed by a push sends nothing.
- Every change is read back. droidless reports the change only when the Console shows the new
  value.
- `live-check --web` reports which Console screens and calls changed shape, before a user hits the
  change.
- When no session is held, the command shows the step's checklist, as it does today (exit 24).

## Non-goals

- The `[web]` items the Portavia run did not need wait for a later milestone (M6b):
  - `apps unpublish | delete | transfer`
  - custom store listings, experiments, pre-registration
  - `testing production-access`
  - `release publish` (managed publishing)
  - `signing show` and `signing upload-key reset`
  - `promo-codes`, `integrity`, `inbox`

  Their checklists stay as they are. **(My call: no captures exist for them, and none of them is on
  the path from a new app to a testing track.)**
- No `[web]` command in CI. The session is a browser profile on the user's machine; it cannot be
  exported and has no `_FILE` form.
- No Console automation for accounts other than the one the user signed in to.

## Anti-goals (a failure even if it works)

- **droidless makes or replays the Console's anti-abuse token.** Each save is preceded by a
  BotGuard call (`leafblower`). droidless never creates that token, reads it or sends it again;
  only the Console's own page does. Doing otherwise is "bypassing our systems or protective
  measures", the one clause of Google's terms that clearly forbids something (see
  `docs/research/console-session.md`).
- **droidless solves a challenge or signs in for the user.** It never types a password, a 2FA code
  or a passkey, and never answers a CAPTCHA.
- **droidless accepts terms the user has not named.** Each terms checkbox needs its own
  `--accept <name>`, and `--yes` does not count as one.
- **A secret goes through argv.** The reviewer's password comes from the secret store or a
  `_FILE` variable, never from a command-line option.
- **droidless reports success without checking.** A write that does not read back as sent is a
  failure (exit 26, new).
- **droidless runs unattended in bulk.** Writes go one at a time, each waiting for the Console to
  confirm its save; nothing loops over apps.

## Constraints

- Every rule in `AGENTS.md` and the spec still holds:
  - no `unsafe` outside `droidless-sys`;
  - processes only through `ProcessRunner`;
  - files only through `droidless_core::fs`;
  - secrets are `Secret`;
  - errors are `[stage] cause — fix`.
- The DevTools client is hand-written and small, with no browser-automation crate (the spec's
  builder's call). It runs over a pipe (`--remote-debugging-pipe`), never a TCP port.
- Only `droidless-console` and `droidless-browser` may name a Console host, a DevTools method or a
  Console selector. A new lanekeep rule, `console-confined`, enforces this.
- Nothing captured from a real account is committed: no captures, cookies, tokens or IDs. Test
  fixtures carry placeholder values only (`{dev}` = `1111111111111111111`, `{app}` =
  `2222222222222222222`).
- The Console is shown in the user's language (Portavia's account was in Portuguese). Nothing may
  depend on visible text.

## Approaches

| Approach | What it is | Trade-off |
|---|---|---|
| Direct calls | Cookies taken out of the browser; droidless sends the Console's calls itself. | Fast, and needs no browser while working. But every save needs a BotGuard token, so writes would mean making one: an anti-goal. |
| Calls inside the page | droidless's script runs `fetch` in the Console page for both reads and writes. | Looks like the Console. But a write still needs the token first, so droidless would have to drive the page's BotGuard: the same anti-goal, one step removed. |
| Drive the page | Click through every screen, both to read and to write. | Writes are exactly the Console's own. But reads depend on page layout and language, and they are slow. |
| **Hybrid (the owner's choice, 2026-12-03)** | Reads are calls inside the page. Writes fill the Console's own forms and press its own Save, so the Console makes its token itself. After each write, a call inside the page reads the value back. `live-check --web` watches for drift. | Reads are fast and exact. Writes are as legitimate as clicking by hand. Form driving does break on redesigns, but the read-back catches a write that went wrong, and live-check catches a redesign before a user does. |

## Decided

### The session

- `auth login` finds Chrome, Chromium, Edge or Brave and starts it, **visible**, on droidless's
  own profile directory (`<data dir>/console-profile`, mode 0700), at the Console.
  - The user signs in by hand. droidless waits until the page is a developer page, then reads
    every developer account the sign-in reaches (one Google sign-in can reach several), and
    closes the browser.
  - Which developer account a `[web]` command acts on is decided as for every other command:
    `--developer`, then `droidless.yml`, then `developer use`. An account the session does not
    reach is exit 24, naming the accounts it does reach.
  - A Console call names an app by the Console's own app ID, not by its package. droidless finds
    that ID by reading the developer's app summaries, matched on the package.
- The session is that profile. It replaces the `google-session` entry of the spec's
  "Three credentials" table. The profile's cookies stay in the browser's own encrypted store.
  `auth status` reports whether a profile exists and when it last worked.
- `[web]` commands start the same browser on that profile, headless, with a DevTools pipe. They
  open the Console page their step needs and close the browser when done.
- A challenge (sign in again, a bot check, "verify it's you") reopens the browser visibly for the
  user. Under `--no-input` it is exit 24. droidless never retries a challenged call by itself.
- `auth logout` deletes the profile directory. Signing out on Google's side is left to the user,
  and the message says how.

### Reads: calls inside the page

- A read is a `fetch` evaluated in the Console page, with `credentials: "include"`, against the
  Console's private hosts (`playconsoleapps-pa` and `playconsoleplatform-pa` on
  `clients6.google.com`).
  - The headers the Console sends (the content type `application/json+protobuf`, the `SAPISIDHASH`
    authorization, the API key, the auth user, the session id) are built inside the page from what
    the page already holds. The injected script uses the `SAPISID` cookie inside the page to build
    the header; droidless's program never receives the cookie or the hash.
- Bodies are protobuf-JSON with numbered fields. Each operation has its own typed parser and fails
  closed:
  - a field it needs that is missing, or of the wrong kind, is exit 25, naming the operation and
    the Console page;
  - numbered fields droidless does not know are ignored on reads, and `live-check --web` lists them.
- Reads never touch `leafblower`. **(To verify first; see "Left to settle".)**

### Writes: the Console's own forms

- A write opens the Console page for the step and puts the desired values into the form.
  - It finds controls by the attributes the page's code sets (`formcontrolname`, `debug-id`,
    `data-test-id`, element names and roles), never by visible text.
  - Each control has an ordered list of selectors in its operation's module, and the first one
    that matches is used. When none matches, the result is exit 25 with the page and the
    checklist. `live-check --web` reports which selector matched, so a fallback in use shows up
    before the first one breaks. **(My call: the Console has no version that droidless can read
    reliably, so selectors are not keyed by one.)**
- It presses the page's Save (or Apply, Create, Send) and waits for the page to confirm the save.
  Then it reads the value back through the step's read. A mismatch is exit 26.
- Material controls get the pointer and mouse events a person's click makes (a bare `.click()`
  does not toggle a Material checkbox; the Portavia run found this).
- A confirm dialog is answered only when it is the one the step expects. Any other dialog, tour
  or notice stops the write: dismissable tours are closed; anything else is exit 25.

### Commands

| Command | What it does | Read | Write |
|---|---|---|---|
| `auth login \| logout \| status` | The session | developer, apps | none |
| `apps create --name <n> --package <p> --language <l> [--game] [--paid] --accept developer-policies,play-app-signing,export-laws` | Creates the app record. Checks that the package is free first. | app summaries | Create app form |
| `store pull \| push --only declarations` | App content, from `app.yml: declarations` | each declaration | each App content form |
| `store pull \| push --only settings` | Category, tags, contact details | store settings | Store settings form, tags dialog |
| `store data-safety pull` | The data safety form as Google's CSV | Console export, through a download into a droidless temp directory | none |
| `testers lists list \| create \| update` | Email lists of testers (developer-wide) | email lists | list dialog |
| `testers add \| remove --track <t> --list <name>` | Puts an email list on a testing track (Google Groups keep using the official API) | track | track Testers tab |
| `tracks countries show \| set --track <t> <codes…> \| --sync-production` | Countries of a testing track | track | track Countries tab |

- Email lists, a track's lists and its countries are command-only in M6, not files in `play/`.
  **(My call: they configure testing, not the listing, and no user has asked to keep them as
  files.)**
| `release review status \| send` | What is waiting for review, and sending it | Publishing overview | Send for review |
| `users invite --service-account` | The invitation `cloud bootstrap` needs | users | Invite user form |
| `live-check --web` (hidden) | Runs every read, and finds every form's controls without saving | all | none |

- **Content rating** belongs to `declarations` (`contentRating`). The read-back compares the
  answers when the Console returns the filled questionnaire, and only the resulting rating when
  it does not (item 6 in "Left to settle"). In that case `store pull` leaves
  `content-rating.yml` as it is, as it does the password, and `push` sends the questionnaire
  only when the file changed, or with `--resend-rating`.
  - The IARC terms need `--accept iarc-terms` the first time.
  - When droidless finds a questionnaire version it has no answers for, it stops with exit 25.
- **Send for review** lists every pending change first, in the same terms as the Console's own
  list. It asks before sending; with `--no-input` it needs `--yes`.
- `provision apply` and `release submit` call these modules for their `[web]` steps instead of
  printing checklists, when a session is held.

### `store push` and `store pull` with and without a session

- With no `--only`, the `declarations` and `settings` parts are included when a session is held.
- With no session, they are left out. The command still does the official API's parts and ends
  with a note naming the parts it left out and `auth login`; the exit code stays 0. So a user
  without a session, and every CI job, works exactly as today.
- With `--only declarations` or `--only settings` and no session, the result is exit 24 with the
  checklist.
- `pull` then `push` sends nothing for the parts a session covers, apart from the two exceptions
  below: the reviewer's password and, possibly, the content rating's answers.
- `WebParts` is therefore optional in the plan: `None` when no session is held.

### `app.yml: settings`

The spec already names `category` and `tags` at the top of `app.yml`, beside `contact`. M6 keeps
them there.

```yaml
category: TRAVEL_AND_LOCAL   # the Console's category ID
tags: [travel-guide, maps-and-navigation, weather, local-guide, agenda]
```

- The official API has no category (its `details` holds only the contact details and the default
  language). So `category` and `tags` are the `settings` part, and `contact` stays in `details`.
- A tag is written as droidless's slug of its English name (the Console has about 170 tags).
  `store validate` checks a tag against the list that the last `pull` read. An unknown tag fails
  validation and names the three nearest tags. **(My call: the Console's tag IDs mean nothing to
  a reader, and its names follow the user's language.)**

### `app.yml: declarations`

The names below are droidless's own. Their mapping to the Console's numbered fields and policy
IDs lives in the parsers, never in user files.

```yaml
declarations:
  privacyPolicy: https://example.com/privacy
  ads: false
  appAccess:
    restricted: true
    logins:
      - name: Reviewer
        username: review@example.com
        passwordSecret: DROIDLESS_DEMO_PASSWORD   # a store entry or variable; never the value
        instructions: Sign in with these details.
  targetAudience:
    ages: [18+]            # 5-, 6-8, 9-12, 13-15, 16-17, 18+
    appealsToChildren: false
  advertisingId: false
  governmentApp: false
  financialFeatures: []    # [] is "none"
  healthFeatures: []
  news: false
  contentRating:
    email: rating@example.com
    category: utility      # the IARC category
    answers: content-rating.yml
```

- The Console never shows the reviewer's password again, so droidless cannot read it back.
  - `store pull` leaves `passwordSecret` as it is in the file.
  - `push` sends the password only when the login is new or changed, or when `--resend-logins` is
    given.
  - The read-back checks every login field except the password.
- `content-rating.yml` holds the questionnaire's answers by IARC question ID. `store pull` writes
  each question's English text as a comment.

### Errors and exit codes

| Code | Meaning |
|---|---|
| 24 | a `[web]` step is needed and no session is held, or a challenge came up under `--no-input` (amended) |
| 25 | the Console answered, or showed a form, in a shape droidless does not know (amended) |
| 26 | a `[web]` write did not read back as sent (new) |

### Crates

- **`droidless-browser`**: finding the browser; starting it through `ProcessRunner` with the
  profile and the pipe; the DevTools client. The client covers:
  - `Target.*`, `Page.navigate`/`loadEventFired`;
  - `Runtime.evaluate` with `awaitPromise`;
  - `Input.dispatchMouseEvent`;
  - `Browser.setDownloadBehavior`.

  The pipe's file descriptors 3 and 4 are an OS call: `droidless-sys`.
- **`droidless-console`**:
  - `Session` (one open Console page);
  - `Read` (a call inside the page, then its parser);
  - `Form` (find, fill, save, wait);
  - one module per operation: its read, its write, its checklist (moved from `droidless-store`'s
    `WebStep`) and its live-check probe.
- **`droidless-store`**: the `declarations` and `settings` parts of the plan, through a trait
  `WebParts` that `droidless-console` implements. The plan code never names a host.
- **`droidless-testkit`**:
  - `ScriptedPage`: scripted answers to evaluate, navigate and click;
  - a fixture Console: small HTML pages with the same control attributes, served by the loopback
    server, for an opt-in browser test (`DROIDLESS_TEST_BROWSER=1`).

### Testing

- Unit tests:
  - each parser, against placeholder protobuf-JSON;
  - each form driver, against `ScriptedPage`;
  - the plan, against a fake `WebParts`.

  Nothing reaches Google.
- The opt-in browser test runs the real DevTools client against the fixture Console in a local
  Chrome. It runs on the maintainer's machine and in one CI job that installs Chrome. It never
  reaches Google.
- Acceptance, on the test app only:
  - read every declaration;
  - change the privacy policy and change it back;
  - toggle one tag and toggle it back;
  - put a list on the internal track and take it off;
  - read the review state.

  `apps create` runs only if the owner asks for a new app; otherwise it is checked against the
  form, without saving. `release review send` runs only on the owner's yes.

## Left to settle (the plan's first task, with the owner signed in)

These were not tested in the Portavia run, which used the in-app browser:

1. Can a person sign in to Google in a browser that droidless started with a DevTools pipe? Google
   may refuse sign-ins from automated browsers. If it does, `auth login` starts the browser without
   the pipe for the sign-in, and droidless attaches only once the browser is restarted.
2. Does a headless start on the same profile keep the session? For how long (1 hour, 24 hours,
   7 days)? What does an expired session answer?
3. Do the reads work with no `leafblower` call before them? (The captured reads had none.)
4. The form selectors of each write, in a non-English Console.
5. The create-app call itself, which the run did not capture.
6. Whether the Console returns a filled content-rating questionnaire, or only the rating.
7. Chrome's DevTools pipe on Windows. Puppeteer runs it over inherited handles there. If the pipe
   cannot be made to work through `droidless-sys`, `[web]` on Windows moves to M6b, and the
   Windows build keeps the checklists.

### How the plan is ordered **(my call)**

- First, the parts that need no account, all test-driven:
  - the DevTools client and the browser finder;
  - `ScriptedPage` and the fixture Console;
  - the `declarations` and `settings` schemas and the validator;
  - the optional `WebParts` in the plan;
  - the exit codes.
- Then one task with the owner signed in. It settles items 1 to 7, and writes the section "On the
  wire" of `docs/research/console-session.md`:
  - for each operation, the host, path, method and request and response shapes;
  - field numbers kept; every ID, address and value replaced by a placeholder.

  The Portavia run's notes are the starting point. They stay off the repository, as do any new
  captures. The research document comes from the `spike/console` branch, which is merged in with
  this milestone; the spike's harness is not merged.
- Then one task per operation, test-driven against placeholder fixtures taken from that section.
- Then `live-check --web` and the acceptance run.

Recording the wire shapes with placeholders commits no account data: field numbers and paths
describe the Console, not the account.

If item 1 or 2 fails, every `[web]` command needs a visible browser. The design still holds, only
less quietly. If item 3 fails, reads also go through the forms, and the plan is redone.

## Left to the builder

- The exact selectors, and the order of the fields in each form.
- How many pages one command opens (one browser per command is the default).
- The wording of each checklist: it moves as it is.
- Whether `live-check --web` takes an app or creates nothing and reads the first app.
