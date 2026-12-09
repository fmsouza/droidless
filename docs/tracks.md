# Tracks and testers (`droidless tracks`, `droidless testers`)

A track is a channel an app's releases go through: `internal`, `alpha`, `beta`, `production`, and
closed testing tracks you make yourself. `tracks` reads them and makes new closed ones.
`testers` reads and changes the Google Groups that test a track, and, with a
[Play Console session](console.md), the email lists of testers. `tracks countries` reads a testing
track's countries through the session.

Both take `--app <package>`. `--developer` picks the stored account when there are several.

Releases are written to a track by [`upload` and the `release` commands](release.md). `tracks`
only reads them and creates closed tracks.

## `tracks list` and `tracks show`

```bash
droidless tracks list --app com.example.app
droidless tracks show internal --app com.example.app
```

One line for each release: the track, the status, the version codes and, for a staged rollout,
the fraction of users. A track with no release is `<track>  (empty)`.

```text
internal  completed  12
production  inProgress  10,11  0.1
alpha  (empty)
```

`list` prints `{"packageName": …, "tracks": [Track, …]}` under `--json`, and `show` prints the
one `Track` as Google sends it:

```json
{
  "track": "internal",
  "releases": [
    { "name": "1.2", "status": "completed", "versionCodes": ["12"] }
  ]
}
```

Both read in an [edit](edits.md) that droidless then deletes. They change nothing. A name
Google does not have is `[account]` exit 20 for `show`. A form factor track is named with its
prefix: `wear:beta`.

## `tracks create`

Makes a closed testing track.

```bash
droidless tracks create beta-2 --app com.example.app --dry-run
droidless tracks create beta-2 --app com.example.app
```

The name picks the form factor by its prefix:

| Name | Form factor |
|---|---|
| `beta-2` | `DEFAULT` |
| `wear:beta-2` | `WEAR` |
| `automotive:beta-2` | `AUTOMOTIVE` |

The API cannot create a `tv:` or `android_xr:` track, so droidless refuses them
(`[usage] the API creates closed tracks only for the default, wear and automotive form factors — create tv and android_xr tracks in Play Console`, exit 64). Any other prefix is refused too.
The design said `tracks create` would make those; it is narrowed to what the API can do.
`tracks list` and `tracks show` show every form factor.

A track cannot be deleted through the API. So `create` is safe to run twice: when the app has
the track, nothing is sent and the answer is `created: false`.

```json
{
  "packageName": "com.example.app",
  "track": "beta-2",
  "formFactor": "DEFAULT",
  "created": true,
  "dryRun": false,
  "committed": true
}
```

`--dry-run` reads the tracks and sends nothing (`dryRun: true`, `created: false`,
`committed: false`). `create` is one edit and one commit, so it takes `--hold-review` and
`--if-in-review error|cancel` ([edits](edits.md)).

## `testers list`

```bash
droidless testers list --track internal --app com.example.app
```

```text
testers@example.com
Email lists are not in the API; droidless testers lists list reads them with a Play Console session.
```

```json
{
  "packageName": "com.example.app",
  "track": "internal",
  "googleGroups": ["testers@example.com"],
  "notChecked": ["emailLists"]
}
```

**Email lists are not in the API.** The API's testers resource holds Google Groups and nothing
else, so `list` always says `notChecked: ["emailLists"]`. With a Play Console session,
[`testers lists`](#email-lists-of-testers-web) reads them, and `testers add` and `remove` take
`--list`.

**Tracks on Play Console's closed testing.** Google refuses the API's testers calls on a track the
Console has upgraded to open or closed testing: `403 PERMISSION_DENIED: The alpha track has been
upgraded to use open or closed testing; switch back to communities-based testing before using the
API for this track.` The answer is about the track, not the account's permissions. `testers list`,
`add`, `remove` and `provision` recognize it by that message and fail with

```text
[testers] alpha uses Play Console's closed testing, whose testers the API cannot change — add the group in Play Console under Test and release → Closed testing → alpha → Testers
```

(exit 20, the account's code). Manage that track's groups in Play Console. When the read itself
is not refused, `list` cannot tell such a track from one without testers: an empty answer adds
that a track using closed testing may have testers the API cannot see. Whether `internal` is
affected, and whether every track made in a current Console is upgraded this way, is not settled.

## `testers add` and `testers remove`

```bash
droidless testers add --track internal testers@example.com --app com.example.app
droidless testers remove --track internal testers@example.com --app com.example.app
```

You name Google Groups by their email address. An argument that is not one address is
`[usage] … is not a Google Group's address` (exit 64). A group repeated, in any case, counts once.

droidless reads the track's groups and writes back the whole list: `add` sends the groups that are
there plus the new ones, `remove` sends the ones that are left. The write is
`edits.testers.update`, and it replaces the track's testers. Every other field Google returned
with them is sent back as it was, so nothing droidless does not know about is lost.

- `add` skips a group the track already has. When there is nothing to add it sends nothing and
  prints `Every group given already tests internal.`
- `remove` skips a group the track does not have, with the message
  `"x@example.com" does not test internal; skipped.` on stderr. When nothing is left to remove it
  prints `No group given tests internal.`

`remove` asks first: `Remove 1 Google Group from the testers of internal? [y/N]`. `--yes` answers
it. Without a terminal, or under `--no-input`, it is exit 23 and nothing is sent. Say no and
nothing is sent, the exit code is 0 and the answer is `Kept the testers of internal.`
`--dry-run` shows the plan and asks no question of its own. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

```json
{
  "packageName": "com.example.app",
  "track": "internal",
  "added": ["testers@example.com"],
  "googleGroups": ["testers@example.com"],
  "dryRun": false,
  "committed": true
}
```

`remove` has `removed` where `add` has `added`. In both, `googleGroups` is the list the track has
after the change. When the change did not happen, because you declined or used `--dry-run`, it is
the list the track would have, and `committed` is `false`. (These commands have no `changed`
key; `committed` says whether Google took the change.)

Both are one edit and one commit, so they take `--hold-review` and `--if-in-review error|cancel`
([edits](edits.md)).

What Google answers for an address that is a person, not a Google Group, is recorded in the
acceptance run, not here.

## Email lists of testers `[web]`

These go through the [Play Console session](console.md) (`droidless auth login`). Without one,
each is exit 24 with the steps to take in the Console.

```bash
droidless testers lists list
droidless testers lists create "QA" qa1@example.com qa2@example.com --app com.example.app
droidless testers add --track internal --list "QA" --app com.example.app
droidless testers remove --track internal --list "QA" --app com.example.app
```

- **`testers lists list`** prints every email list of the developer, with its addresses. A list
  Google made is marked `(made by Google)`.
- **`testers lists create <name> <address>…`** creates a list. The Console's create-list dialog
  lives on a closed track's Testers tab, so it needs `--app` and opens the track `--track` (default
  `alpha`). The list is read back once created. Lists belong to the developer, not to the app.
- **`testers lists update <name> --add <address> --remove <address>`** prints the change to make,
  as a checklist: droidless does not change a list's addresses yet.
- **`testers add` and `remove` with `--list <name>`** put an email list on a testing track, or take
  it off, on the track's Testers tab, and read the track back. A list is named as the Console shows
  it. Groups and lists may be given together: every list is checked before the groups are
  committed, and when a list then fails after the groups landed, the error names the groups that
  did. `remove` asks first, as it does for groups.

## A track's countries `[web]`

```bash
droidless tracks countries show --track alpha --app com.example.app
droidless tracks countries set --track alpha BR US PT --app com.example.app
```

- **`show`** prints the track's countries, one code a line, and `Synced with production.` when the
  track takes its countries from production.
- **`set`** checks each code against the ISO 3166-1 list (a code Play does not offer passes, and
  Play's own page decides), reads the track, and prints the countries to add and to remove by code
  and English name, as a checklist: **droidless does not set a track's countries yet**. It writes
  nothing and exits 0, with or without `--dry-run`. `--sync-production` prints the step that makes
  the track follow production. The internal track has no countries:
  `[usage] the internal track has no countries: Play does not give it country availability — name a closed track with --track, such as alpha or beta`
  (exit 64).

```json
{
  "packageName": "com.example.app",
  "track": "alpha",
  "countries": ["BR"],
  "syncedWithProduction": false,
  "syncProduction": false,
  "add": [{"code": "US", "name": "United States"}],
  "remove": [],
  "byHand": true,
  "dryRun": false,
  "checklist": {"title": "…", "steps": ["…"], "console": "…"}
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done, nothing to do, or you declined the question. |
| 10 | `config`: the credential found is not a service account key or a workload identity file. |
| 20 | `account`: no credential, Google refused (`testers`: the track uses Play Console's closed testing), the edit was [closed by another change](edits.md#when-another-change-closes-your-edit), or a commit's outcome is unknown. |
| 23 | `input`: `testers remove` would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 24 | `web`: an email list or a track's countries without a Play Console session. |
| 25 | `web`: the Console answered, or showed a form, in a shape droidless does not know. |
| 26 | `web`: an email list was saved but did not read back as sent. |
| 64 | `usage`: no `--app`, a group that is not an address, a track name the API cannot create, a track that is empty, `.` or `..` (refused before anything is sent). |
