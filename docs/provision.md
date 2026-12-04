# Provision (`droidless provision`)

`provision` answers one question: what does the Google account lack for this project, and which of
that can droidless supply? It reads your `droidless.yml`, your `play/` directory and the account,
and lists the missing things area by area.

```bash
droidless provision plan --app com.example.app
droidless provision apply --app com.example.app
droidless provision apply --dry-run
```

Both take `--app`, `--developer` and `--json`, and `--config <overlay>` in place of `--project`
([overlays](overlays.md)): the listing it reads is the `play/` beside the overlay.

- **`plan`** only reads. It changes nothing, takes no sign-in and exits 0 whatever it finds in the
  account. A catalog file with an error finding (as `store validate` reports it) stops it with
  `listing` (20) before it reads the account. A missing credential or an app that does not open
  is a blocker in the plan, not a failure. The one question it may ask is the vault's passphrase,
  once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`,
  `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.
- **`apply`** does the steps droidless can do itself, after one question. Everything else stays
  listed for you.

## The eleven areas

The areas are in this order, except that `upload-key` is left out when the secret store cannot be listed, when there is no working credential, or when the plan stops at `cloud` or `access`. Each step has an `action`: `none` (nothing to do), `create`,
`add` or `send` (droidless does it), or `manual` (you do it).

| Area | What it checks | Does `apply` make it? |
|---|---|---|
| `cloud` | The API credential gives a token. | No. Without a token it is a blocker, with the fix `droidless cloud bootstrap --project-id <id>`: the bootstrap needs a person's sign-in and a project ID that `droidless.yml` does not hold. |
| `access` | An edit on the package opens, so the API account has access. | With a [Play Console session](credentials.md#the-play-console-session), yes, first: when the developer lists the app, `apply` invites the API account to it [through Play Console](cloud.md#inviting-it-through-play-console) (the one question covers it), then reads the account again. The users are read before the question: an account listed without permissions for the app leaves the step by hand, with its checklist. When the app is created first and the account is listed without it, the app is still created (nobody can give an account an app that does not exist), then `apply` stops with exit 24 and the checklist; run it again once that is done, and it finishes the rest, the default language included. Without one, a manual step, `[web]`: invite the account in the Console. |
| `upload-key` | The secret store lists an entry named `signing.uploadKey` of `droidless.yml` (default `DROIDLESS_UPLOAD_KEYSTORE`), with or without `@<developer>`. | No. Manual: `droidless secrets import`. Only the list of names is read, never a value. |
| `app` | An edit on the package opens, so the app exists. | With a Play Console session and `--name`, `--language` and `--accept` ([as `apps create`](apps.md#apps-create-web)), yes, first: the one question covers it. Otherwise a manual step, `[web]`: create the app in the Console. Some but not all of those flags is a note naming the missing ones. |
| `signing` | Play lists a bundle, so Play App Signing is on. `[web]`. | No. |
| `first-upload` | Play lists a bundle. `[web]`. | No. A first bundle goes up with [`upload`](release.md#upload) or in the Console. |
| `listing` | A push of the text, media and details would change nothing. | Yes: `send`, as [`store push`](listing.md#store-push) does. |
| `data-safety` | `play/data-safety.lock` matches `play/data-safety.csv`. Play's form cannot be read, so `checked` is `false` for this reason. | Yes: `send`, as `store data-safety push`. |
| `declarations` | Only the Console holds them. `[web]`. | With a Play Console session, yes, after the API's steps: what `play/app.yml` declares is saved as [`store push --only declarations`](listing.md#declarations) does, each read back; a value droidless does not write is a note with its step by hand. Without one, manual, with a checklist. |
| `testing` | The testing tracks and groups of `droidless.yml`. | Yes: `create` a closed track, `add` a group to a track. |
| `products` | Each file of `play/products/` and `play/subscriptions/` against Play's item. | Yes: `create` or `send`, as [`store push --only products,subscriptions`](monetization.md#how-push-compares-and-sends) does, without `--prune`. |

A **blocker** ends the plan where the read stopped, so a blocked plan has fewer than eleven steps:

- a credential that gives no token ends it after `cloud`;
- an edit on the package that does not open ends it after `access` and `app`. Google answers 403 or
  404 alike for an app that does not exist and for one the account cannot see, so droidless cannot
  tell which; both are manual steps and one blocker.

### The listing

Only what is in `play/` and not on Play is `send`. `provision` never deletes anything on Play:

- a language that only Play has is **drift**, with the fix `droidless store push --prune`;
- a screenshot group that is shorter locally than on Play is drift on that group, with the fix
  `droidless store push`, which asks before it deletes. The step is then `none`: "a push would
  delete: apply never deletes";
- without a `play/` directory the step is `manual`: `run droidless store pull to start play/`.

### The testing tracks

`testing` reads the `testing` section of `droidless.yml`:

```yaml
testing:
  internal:
    testers: [qa@example.com]
    groups: [internal-testers@googlegroups.com]
  closed:
    - track: alpha
      groups: [alpha-testers@googlegroups.com]
```

- A closed track that Play lacks is a `create` step. The API creates closed tracks only for the
  default, wear and automotive form factors: a `tv:` or `android_xr:` track is a `manual` step, to
  be made in the Console.
- A group the track lacks is an `add` step (`droidless testers add` does the same by hand).
- Email lists of the internal track have no API: without a Play Console session they are a
  `manual` `[web]` step. With one, the internal testers go on the internal track, after the
  declarations, through an email list named `<package> internal testers`: a list that holds
  exactly those addresses is put on the track (`add`); else that list is created and put on it
  (`create`). A list of that name that holds other addresses is `manual`: droidless does not change
  a list's addresses. When the app has no internal track yet, the step stays its checklist, with a
  note, and the rest goes on.
- A group that is on the track and not in the file is drift, never removed.
- When `droidless.yml` names nothing that Play lacks, the area still shows one `none` step.

### Products and subscriptions

`products` reads the [catalog files](monetization.md) whose directory `play/` holds, and Play's
items of those parts. It is one step per file, with the subject `products/<id>` or
`subscriptions/<id>`, each `checked`:

- `create`: "Play lacks it";
- `send`: "3 changes to send", the changes of the item and of its base plans and offers. When they
  deactivate something, the details add `; it deactivates 1 item(s), which apply refuses: run
  droidless store push --only products,subscriptions, which asks first`;
- `none`: "Play matches play/".

Without a file, the area is one `none` step: "no products or subscriptions in play/". An item only
Play holds is **drift**, with the fix `droidless store push --only products,subscriptions --prune`.

## `provision plan`

```text
cloud  none  API credential (checked)
    gives a token
access  none  Play Console access (checked)
    an edit opens
upload-key  manual  DROIDLESS_UPLOAD_KEYSTORE (checked)
    the store holds no entry …: run droidless secrets import
…
```

The JSON:

```json
{
  "developer": "5166846112789481355",
  "steps": [
    {
      "area": "cloud",
      "action": "none",
      "subject": "API credential",
      "details": "gives a token",
      "web": false,
      "checked": true
    },
    {
      "area": "declarations",
      "action": "manual",
      "subject": "app content declarations",
      "details": "only the Play Console holds them",
      "web": true,
      "checked": false,
      "checklist": {
        "title": "Fill in the declarations",
        "steps": ["Open the app, then Policy and programs, App content", "…"],
        "console": "https://play.google.com/console/u/0/developers/5166846112789481355/app-list"
      }
    }
  ],
  "drift": [
    {
      "area": "testing",
      "subject": "old-group@googlegroups.com",
      "details": "on track alpha but not in droidless.yml",
      "fix": "droidless testers remove --track alpha old-group@googlegroups.com"
    }
  ],
  "blockers": [],
  "notes": []
}
```

- `checked` says whether droidless read the step's state, from Google or, for `upload-key`, from
  the secret store. A `[web]` step it cannot see is
  `false`.
- `checklist` is there only on a `[web]` step: its `title`, the `steps`, the Console address and,
  when droidless can see the step done afterwards, `verify`. Without a developer ID the address is
  `https://play.google.com/console`.
- A blocker is `{area, cause, fix}`.

## `provision apply`

`apply` makes the plan the way `plan` does. A blocker stops it before the question:

```text
[account] provision apply cannot start: <cause> — <fix>
```

(exit 20), after printing the plan. Otherwise it asks once:

```text
Apply 3 step(s) to com.example.app?
```

With `--yes` it does not ask. With `--no-input` and no `--yes` it exits 23. Nothing to do, or
`--dry-run`, asks no question of its own and sends nothing: the result says how many steps would be applied. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.
Answer no and it prints `Nothing was applied.`

Then it carries out the `listing`, `data-safety`, `testing` and `products` steps that `create`, `add` or `send`,
in the plan's order. The testing steps go together in one edit. Each step but the data-safety one
reads Play again in its own edit before it changes anything, so what it sends is what Play holds
now; the data-safety form is only written. The products steps go together last, after the
listing, data-safety and testing steps: one push of the catalog parts `play/` holds a directory of,
without `--prune`. A push that would now deactivate something sends nothing and stops with
`[listing] the products area now deactivates 1 item(s) — run droidless store push --only
products,subscriptions, which asks first` (exit 20): `apply` asks one question, and the question
about stopping new buyers stays `store push`'s. The first failure
stops it, and the steps after it are left. The command takes `--hold-review` and
`--if-in-review error|cancel` for the edits it commits.

```json
{
  "plan": { "developer": null, "steps": [], "drift": [], "blockers": [], "notes": [] },
  "done": [],
  "drift": [],
  "failed": null,
  "left": [],
  "committed": false,
  "dryRun": false
}
```

| Key | What it holds |
|---|---|
| `plan` | The plan that was applied. |
| `done` | The steps that were carried out. |
| `drift` | The plan's drift. |
| `failed` | `null`, or `{step, error}` with the error as you read it, `[stage] cause — fix`. |
| `left` | The steps not done: the manual and `[web]` ones, and those after a failure. |
| `committed` | Whether an edit was committed. |
| `dryRun` | Whether it was `--dry-run`. |

A failure prints this document first, then exits with the code of the failed step's own stage. A
failure in the testing steps discards their edit, so none of them is `done`.

### With a Play Console session

With a [Play Console session](console.md#provision-apply-with-a-session), `apply` does the
Console's steps too, in this order: the `access` and `app` steps first (create the app, invite the
API account), then the API's steps above, then the declarations, then the internal testers. The one
question covers all of them. A Console step that fails after the API's steps prints what was done,
as any failure does. `--dry-run` reads the Console as `store push --dry-run` does, and counts the
steps the session would do. Without a session those steps stay manual, with their checklists.

## Drift

Drift is something Google holds that your files do not name. `provision` shows it with the command
that would fix it, and never runs that command, because each of them removes something:

| Drift | Fix |
|---|---|
| A group on a track that `droidless.yml` lacks | `droidless testers remove --track <track> <group>` |
| A language only on Play | `droidless store push --prune` |
| A screenshot group shorter locally | `droidless store push` |
| A product, subscription, base plan or offer only on Play | `droidless store push --only products,subscriptions --prune` |

A second `plan` after `apply` shows nothing to do for the steps `apply` made.

## Exit codes

| Code | When |
|---|---|
| 0 | `plan` whatever it finds in the account (a blocker is not a failure); `apply` done, declined, dry run or nothing to do. |
| 10 | `config`: `droidless.yml` or `play/` cannot be read. |
| 20 | `account`: Google refused a read, or `apply` found a blocker. `listing`: a catalog file in `play/products/` or `play/subscriptions/` has an error finding (as `store validate`), or the products steps would now deactivate something. |
| 23 | `input`: `plan` or `apply` needs the vault's passphrase, or `apply` must ask, and cannot. |
| 24 | `web`: with a session, the app was created and the API account is listed without it: give it the app in the Console (the checklist), then run `apply` again. |
| 64 | `usage`: no `--app`, `--config` with `--project`, or an `--accept` name that is not a declaration. |
| the failed step's | `apply` stopped on a step; the code is that of its error. |
