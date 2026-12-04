# The Play Console steps (`[web]`)

Google's API does not cover every step of an app's life. Creating the app, the App content
declarations, the category and tags, email lists of testers, a testing track's countries and the
Publishing overview exist only on Play Console's web pages. With a Play Console session, droidless
does some of these through those pages. Without one, it prints each step as a checklist for you to
do in the Console, as it always has.

```bash
droidless auth login
droidless store pull --only declarations,settings
droidless store push --dry-run
droidless release review status --app com.example.app
```

## What `[web]` means

`[web]` marks a command, or a part of one, that needs the session. Each such command's `--help`
says that it uses Play Console's undocumented web interface.

- **Reads** are calls droidless makes itself. It opens the Console in the signed-in browser and
  injects a script of its own into the page. The script reads your sign-in's `SAPISID` cookie
  inside the page, computes the `SAPISIDHASH` Authorization header from it, adds the API key and
  session ID from the page's startup data, and calls the Console's own private endpoints from the
  page. These are requests of the kind the Console page sends, under your account, but droidless
  sends them, not the page. The cookie and the header never leave the browser: droidless's program
  never receives them, and they are never written, logged or sent anywhere but in those requests.
- **Writes** fill the Console's own forms and press the Console's own Save, Create or Invite, so
  the page sends the same requests it sends for a click, under your account, at the same limits
  Google sets for it. droidless never makes, reads or replays the token Google's anti-abuse check
  adds to a save; only the page does.
- **Every write is read back.** droidless reports a change only when the Console shows the new
  value. A write that does not read back as sent is exit 26.
- Controls are found by the attributes the page's code sets, never by visible text, so a Console
  in any language works.
- One write at a time, each waiting for the Console to finish its save. Nothing loops over apps.
- `live-check --web` checks that the Console still looks the way droidless knows it
  ([below](#live-check---web)).

## The risk, in plain words

This is unofficial use of a private interface, under your own Google account. Google does not
document or support it, may change it at any time, and may treat it as automation. Whether it
breaks Google's terms is not settled: the terms clearly forbid bypassing Google's protective
measures, which droidless does not do, and say nothing clear about the rest
([what the terms say](research/console-session.md#terms)). **Google can close a developer account,
and a closed account is closed for good, with its apps.** Use the session only if you accept that.
The risk comes with every command that opens the session, the reads included: `auth status
--check` and `live-check --web` too.

- It is opt-in. Only `droidless auth login` makes a session. Without one, nothing here touches the
  Console, and every step is a checklist.
- droidless never signs in for you. It never sees your password, 2FA code or passkey, and never
  answers a challenge or a bot check: those are yours, in a browser window.
- It never accepts terms you have not named. Each terms checkbox needs its own `--accept <name>`,
  and `--yes` is not one.
- A reviewer's password comes from the secret store or an environment variable, never from a command
  line.
- It is not for CI. The session is a browser profile on your machine; it cannot be exported and has
  no `_FILE` form.

[Security](security.md#the-play-console-session) says where the session lives and how to end it.

## The session

```bash
droidless auth login
droidless auth status --check
droidless auth logout
```

`auth login` opens your browser (Chrome, Chromium, Edge or Brave; `DROIDLESS_BROWSER` names
another) on a profile of droidless's own, at Play Console. You sign in by hand and quit the
browser. droidless then keeps the developer accounts the sign-in reaches; one Google sign-in can
reach several. [Credentials](credentials.md#the-play-console-session) has the details, `auth
status` and `auth logout`.

A `[web]` command starts the same browser, headless, on that profile, opens the page its step
needs, and closes the browser when done. Which developer account it acts on is chosen as for every
command: `--developer`, then `droidless.yml`, then `developer use`. An account the session does not
reach is exit 24, naming the ones it does. When Google asks you to sign in again, the browser opens
visibly for you; under `--no-input` that is exit 24 instead.

**Windows:** the session is not available on Windows yet (milestone 6b). droidless cannot start the
headless browser there, so `auth login` refuses before it opens a browser, and every `[web]`
command ends in exit 24 (`the Console session is not available on Windows yet — Console
automation on Windows comes in milestone 6b; until then, run the Console steps on Linux or
macOS`). Without a session the steps stay checklists, as on every system.

## The commands

| Command | Through the Console |
|---|---|
| `apps list --web` | The apps the Console lists, with the Console's own app IDs. |
| `apps create --name <n> --package <p> --language <l> [--game] [--paid] --accept <names>` | Creates the app record ([below](#apps-create)). |
| `store pull`, `store push` | The `declarations` and `settings` parts of `play/app.yml` ([the listing](listing.md#the-web-parts)). |
| `store data-safety pull` | Without `--from`, presses the Data safety page's export and copies the CSV ([the listing](listing.md#store-data-safety-pull)). |
| `testers lists list` | Every email list of testers of the developer, and its addresses. |
| `testers lists create <name> <address>…` | Creates an email list, in the create-list dialog of a closed track's Testers tab (`--track`, default `alpha`), and reads it back. |
| `testers lists update` | Prints the addresses to add and remove, to do by hand. |
| `testers add \| remove --track <t> --list <name>` | Puts an email list on a testing track, or takes it off. Google Groups keep going through the API. |
| `tracks countries show --track <t>` | The track's countries, and whether they follow production. |
| `tracks countries set --track <t> <codes>…` | Prints the countries to add and remove, to do by hand ([below](#what-is-never-automated)). |
| `release review status` | Whether managed publishing is on, when the app was last published, and whether changes wait in the Publishing overview. |
| `release review send` | With nothing waiting, says so (exit 0). With changes waiting, presses nothing: exit 24 with the checklist. |
| `users invite --service-account` | Invites the API account to the app ([below](#users-invite---service-account)). |
| `cloud bootstrap`, `provision apply`, `release submit` | Use the commands above for their `[web]` steps when a session is held. |
| `live-check --web --app <package>` | A hidden command: checks every read and form, changing nothing. |

Every command that changes something takes `--dry-run`, which reads and changes nothing.

### `apps create`

```bash
droidless apps create --name "Example" --package com.example.app --language en-US \
  --accept developer-policies,export-laws
```

It checks that the package is free among your apps (a package another developer holds is not
seen), opens the Create app form, and asks `Create app Example (com.example.app) on developer …?
Play Console apps cannot be deleted.` `--yes` answers the question; under `--no-input` without
`--yes` it is refused (exit 64). Once the Console lists the app, droidless sets its default
language through the Play Developer API.

`--accept` names the declarations of the form you accept: `developer-policies` (the Developer
Program Policies), `export-laws` (US export laws) and `play-app-signing` (Play App Signing, ticked
only if the form shows one). The links to each are printed first. A declaration the form shows that
`--accept` does not name stops the command before anything is pressed (exit 64, naming it). A name
the form does not show is reported as `not asked by the Console`, and ticks nothing.

### `users invite --service-account`

The address is read from the API credential, never typed. droidless reads the developer's users
first. An account already listed for the app is left as it is. An account listed with
account-wide permissions is taken as covered for the app, and nothing is sent. An account listed
without the app is exit 24 with the checklist: the invite form only invites new users. Otherwise it
fills the invite form with the app and ten app permissions, presses Invite, and reads the users
again. The permissions are listed in [the Cloud bootstrap](cloud.md#inviting-it-through-play-console).

### `provision apply` with a session

With a session, `provision apply` does the Console's steps too, in this order:

1. **Access and app.** When the developer lacks the app and you give `--name`, `--language` and
   `--accept`, it creates the app; then it invites the API account to it. The one question of
   `apply` covers both. An account listed without the app stays a step by hand, with its
   checklist; when the app was just created, `apply` stops there with exit 24, and running it
   again once that is done finishes the rest.
2. **The API's steps**, as without a session: the listing, the data safety form, the testing tracks
   and groups, the products.
3. **The declarations**, as `store push --only declarations` does them.
4. **The internal testers** of `droidless.yml`, on the internal track, through an email list named
   `<package> internal testers`. A list that already holds exactly those addresses is used
   instead; a list of that name holding other addresses is a step by hand. When the app has no
   internal track yet, this step stays a checklist, with a note, and the rest goes on.

`--dry-run` reads the Console as `store push --dry-run` does, and counts the steps the session
would do. [Provision](provision.md) has the areas and the plan.

## What is never automated

In this version these steps stay by hand. droidless says so, prints the checklist, and changes
nothing:

- **The content-rating questionnaire.** The rating is read only. `store push` lists the step "Fill
  the content-rating questionnaire", from `play/app.yml` and `play/content-rating.yml`, when the
  Console holds no submitted rating, or when you pass `--resend-rating`.
- **Category and tags.** Read only. `store pull` writes them, and a change in `play/app.yml` is a
  step by hand that names the English names to pick.
- **Countries.** `tracks countries set` checks the codes, then shows the countries to add and to
  remove by name, as a checklist, and exits 0. `--sync-production` is a step by hand too. The
  internal track has no countries: naming it is refused (exit 64).
- **Re-entering a reviewer's password**, and changing or removing a login the Console holds.
  `--resend-logins` lists each held login as a step by hand.
- **A "yes" answer to a declaration, and named features.** droidless writes only the "no" and
  "none" answers (`ads`, `advertisingId` and `governmentApp` false; `financialFeatures` and
  `healthFeatures` `[]`) and the audience `ages: [18+]` with `appealsToChildren: false`. A yes, a
  named feature such as `banking`, other ages, and `news` are steps by hand. A choice the Console
  holds that droidless cannot name is never overwritten: it is a step by hand too.
- **Sending for review while changes wait.** `release review send` and `release submit` stop with
  exit 24 and the checklist: open the Publishing overview and press Send for review.
- **Email list addresses.** `testers lists update` prints the change, to do by hand.
- **Play App Signing and the first bundle upload**, and the other `[web]` commands of milestone 6b:
  `apps unpublish | delete | transfer`, custom store listings, experiments, pre-registration,
  `testing production-access`, `release publish` (managed publishing), `signing show`,
  `signing upload-key reset`, `promo-codes`, `integrity` and `inbox`.

## When droidless stops

| Exit | `[web] …` | What to do |
|---|---|---|
| 24 | No session, a challenge under `--no-input`, a developer the session does not reach, Windows, or a step left to you (changes waiting for review, an account listed without the app) | Run `droidless auth login`, or do the checklist the error prints. |
| 25 | The Console answered, or showed a form, in a shape droidless does not know: a control is gone, a read changed, an unexpected dialog showed | Do the step by hand from the checklist; run `live-check --web` and report it. |
| 26 | A write was pressed but did not read back as sent | Look in the Console: a change that was saved may have landed, and `store push` names it. The fix is the step's checklist. |

droidless never retries a failed or challenged write by itself. When a command has done part of its
work before it stops (groups added, then an email list that failed), the error names what landed.

## `live-check --web`

```bash
droidless live-check --web --app com.example.app
```

A hidden command for the maintainer. It runs every Console read and looks for every form's
controls, for the app and once for the developer. **It never presses, fills or saves anything.**
Each row is `ok` or `FAIL`:

- a read whose answer droidless does not know fails;
- a control that is gone fails, and so does one found only by a fallback selector, so a change shows
  before the first selector breaks;
- controls that appear only after a press (the invite form's app picker, a new list's dialog) are
  named "not probed";
- a track's countries are probed on `alpha`, else the first closed track; with none, the row says
  there is nothing to probe.

Any `FAIL` ends with exit 20, after the rows. `--web` needs `--app`, and sends no API call.
