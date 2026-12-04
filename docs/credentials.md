# Google credentials

droidless talks to Google with three kinds of credential. Each has one job. The first is kept in the
secret store, the second in a browser profile of droidless's own, and the last not at all.

| Credential | Used for | Kept as |
|---|---|---|
| A service account: a JSON key, or workload identity | Every call to the Play API, the `api` command included | The entry `DROIDLESS_SERVICE_ACCOUNT@<developer ID>` in [the secret store](secrets.md); in CI, an environment variable or workload identity, never a file in the repository |
| The Play Console session | The steps that only the Play Console web pages offer | droidless's own browser profile, made by `droidless auth login` ([the Play Console session](#the-play-console-session)) |
| Your own Google Cloud login | `cloud bootstrap`, and the Google side of `auth service-account create` and `revoke` | Not kept. droidless reads it and forgets it ([Tokens](security.md#tokens)) |

This page is about the first two. The last is [the Cloud bootstrap](cloud.md).

Workload identity has not yet been run against Google by the maintainers.

## One service account per developer account

A service account is the identity droidless acts as in your Play Console. You invite it to your
developer account, with the permissions your commands need ([the Play invitation](cloud.md#the-play-invitation)).

droidless keeps one service account for each developer account, under the name
`DROIDLESS_SERVICE_ACCOUNT@<developer ID>`. The developer ID is the number in your Play Console
URL, after `/developers/`. Every command below takes it from `--developer`, else from the
`developer` key of [`config.yml`](config.md). Make one your default once:

```bash
droidless developer use 5166846112789481355
```

```text
The developer is now 5166846112789481355.
```

`developer use` writes only that line of `config.yml` and keeps the rest, comments included. Its
`--json` document is `{"developer": "5166846112789481355", "dryRun": false}`. With `--dry-run` it
writes nothing. An ID that is not 1 to 32 digits is `[usage] a developer ID is the number in your Play Console URL — copy it from the URL of the Play Console, after /developers/` (exit 64). A config file it cannot add the line to
(a `{developer: …}` written in flow style, say) is exit 10 and is left as it was.

## Commands

Every command accepts `--json`, `--yes` and `--no-input`. The ones that change something accept
`--dry-run`.

| Command | What it does |
|---|---|
| `auth service-account import --file PATH` | Checks a key file with Google, then stores it as this developer's service account. |
| `auth service-account list` | The stored service accounts, from what is kept beside them. It opens no secret and needs no passphrase. |
| `auth service-account create --project-id ID` | [The bootstrap](cloud.md) with a new key, whatever the store holds. |
| `auth service-account revoke` | Deletes this developer's key at Google, then its entry. |
| `auth login` | Opens a browser for you to sign in to Play Console, and keeps that sign-in as droidless's Play Console session. |
| `auth logout` | Removes the Play Console session. |
| `auth status [--check]` | Which credential the API calls would use, which unlock is held, and the Play Console session. It sends nothing; `--check` also starts the browser, headless, to see whether the session works. |
| `developer use ID` | Makes a developer account the default. |

### Importing a key you made by hand

Make the key in the Google Cloud console ([by hand](cloud.md#by-hand-in-the-cloud-console)), then:

```bash
droidless auth service-account import --file key.json --developer 5166846112789481355
```

```text
Stored droidless@my-project.iam.gserviceaccount.com as DROIDLESS_SERVICE_ACCOUNT@5166846112789481355 (Google accepted it).
```

droidless reads the file, asks Google for one access token with it, and only when Google accepts
the key stores it. That proves Google accepts the key. It does not prove the Play Console knows
the account: [check that separately](cloud.md#checking-the-invitation).

- It asks before it replaces an entry of that name (`--yes` replaces it).
- `--delete-file` deletes the file once the key is stored. Without it, droidless offers to, when
  there is a terminal, and otherwise says the file still holds the key in clear.
- `--no-verify` stores the key without asking Google. `--dry-run` also asks Google nothing, and
  stores nothing.
- A file that is not a service account key or a workload identity file is
  `[config] key.json is not a service account key or a workload identity file — pass the JSON key file made in the Google Cloud console for the service account` (exit 10). So is a key that
  names a token endpoint other than Google's. Nothing of the file is quoted.

```json
{
  "clientEmail": "droidless@my-project.iam.gserviceaccount.com",
  "deletedFile": false,
  "dryRun": false,
  "keyId": "3f2a9c0b1d",
  "name": "DROIDLESS_SERVICE_ACCOUNT@5166846112789481355",
  "projectId": "my-project",
  "replaced": false,
  "verified": true
}
```

`verified` is false under `--no-verify` and `--dry-run`, and when you declined the replacement. In
that last case nothing was stored, so `clientEmail`, `keyId` and `projectId` are `null` too.

A workload identity file (`"type": "external_account"`) is stored the same way. It holds no
account name, key ID or project, so `clientEmail`, `keyId` and `projectId` are `null` in the
document above, in `list` and in `auth status`.

### Listing what is stored

```bash
droidless auth service-account list
```

```text
DROIDLESS_SERVICE_ACCOUNT@5166846112789481355  droidless@my-project.iam.gserviceaccount.com  2026-12-01
```

```json
{
  "serviceAccounts": [
    {
      "clientEmail": "droidless@my-project.iam.gserviceaccount.com",
      "created": "2026-12-01T09:30:00Z",
      "developer": "5166846112789481355",
      "keyId": "3f2a9c0b1d",
      "name": "DROIDLESS_SERVICE_ACCOUNT@5166846112789481355",
      "projectId": "my-project",
      "type": "service_account"
    }
  ]
}
```

`type` is `service_account` or `external_account`. It lists every developer's entry, not only the
one you work on. With none stored it says `No service accounts are stored.` and the array is empty.

### Making a new key

`auth service-account create` and `cloud bootstrap` set up the same things, and `create` always
makes a new key. The new key replaces the entry. The old key stays valid at Google until you
delete it in the console (a service account holds 10 keys at most), and the plan and the result
name it: `A new key will be made and stored as DROIDLESS_SERVICE_ACCOUNT@5166846112789481355, replacing the stored key 3f2a9c0b1d, which stays valid at Google until you delete it.`
Its options and its output are those of [`cloud bootstrap`](cloud.md); in `--json`, `replaces`
names the entry it replaces, as its metadata says: `{"keyId": "3f2a9c0b1d", "type": "service_account"}`,
`{"keyId": null, "type": "external_account"}` for a workload identity file,
`{"keyId": null, "type": null}` for an entry that names neither, and `null` when the store holds no
entry. `create --github` is refused:
`[usage] a workload identity has no key to store — use droidless cloud bootstrap --github <OWNER/REPO> --github-repository-id <ID>` (exit 64).

### Revoking the key

```bash
droidless auth service-account revoke --developer 5166846112789481355
```

```text
Delete the key 3f2a9c0b1d of droidless@my-project.iam.gserviceaccount.com at Google and remove it from the store? It cannot be undone. [y/N]
Deleted the key 3f2a9c0b1d of droidless@my-project.iam.gserviceaccount.com at Google and removed DROIDLESS_SERVICE_ACCOUNT@5166846112789481355 from the store.
```

It deletes the key at Google first, with your Cloud login, and removes the entry only after
Google has answered. If Google no longer has the key, it says so and removes the entry. If Google
refuses, the entry stays. A workload identity entry has no key at Google, so it is only removed.
An entry that does not say which key it holds is opened to read the key's ID from the key
itself, so a vault asks its passphrase; then it is revoked the same way. If what it holds is not
a key droidless can read, it stops and changes nothing:
`[account] the stored entry <name> holds no service account key droidless can read — delete the key in the Google Cloud console and run droidless secrets rm <name>` (exit 20).

Without a Cloud login it stops, and says where to delete the key by hand:
`[account] no Google Cloud login was found — delete the key 3f2a9c0b1d by hand at https://console.cloud.google.com/iam-admin/serviceaccounts?project=my-project, or log in and run it again` (exit 20).

```json
{
  "deletedAtGoogle": true,
  "dryRun": false,
  "keyId": "3f2a9c0b1d",
  "name": "DROIDLESS_SERVICE_ACCOUNT@5166846112789481355",
  "removed": true
}
```

`deletedAtGoogle` is also true when Google no longer had the key. If you decline the question,
nothing is deleted, every flag is false, and the exit code is 0. `--dry-run` says what it would
do and sends nothing; it opens no secret. For an entry that does not say which key it holds, it
says `Would read the entry stored as <name>; if it holds a key, delete that key at Google; remove the entry from the store.`
`keyId` is `null` for a workload identity entry, and in a dry run of an entry that does not say
which key it holds.

### Which credential is in use

```bash
droidless auth status
```

```text
credential: droidless@my-project.iam.gserviceaccount.com (service-account, from the store)
developer: 5166846112789481355
store: keychain
console: signed in 2026-12-03T10:00:00Z for developer 5166846112789481355; last worked 2026-12-03T10:05:00Z
```

It reads names and dates only. It opens no secret, so a locked vault stays locked and it asks no
passphrase. It sends nothing to Google, so it does not say whether the key still works.

```json
{
  "credential": {
    "clientEmail": "droidless@my-project.iam.gserviceaccount.com",
    "keyId": "3f2a9c0b1d",
    "kind": "service-account",
    "origin": "store"
  },
  "developer": "5166846112789481355",
  "held": [],
  "session": {
    "held": true,
    "developers": [{"id": "5166846112789481355", "name": ""}],
    "signedIn": "2026-12-03T10:00:00Z",
    "lastWorked": "2026-12-03T10:05:00Z"
  },
  "several": [],
  "store": {
    "adapter": "keychain",
    "locked": false
  }
}
```

- `kind` is `service-account` or `workload-identity`. For a workload identity file, `clientEmail`
  and `keyId` are `null`. For GitHub's workload identity, `clientEmail` is the account named in
  `DROIDLESS_WIF_SERVICE_ACCOUNT`.
- `origin` is `environment`, `file`, `github` or `store`: [where it was found](#the-order-a-credential-is-found-in).
- `credential` is `null` when there is none (the text says how to get one), and when several
  entries fit and no developer was given. `several` then lists their names, as the text does; it
  is empty otherwise.
- `store` is `null` under `DROIDLESS_NO_SECRET_STORE=1`. `locked` is true for a vault that no
  unlock holds; a system store is never locked by droidless.
- `held` lists the unlocks as [`secrets status`](secrets.md#what---json-prints) does.
- `session` is the [Play Console session](#the-play-console-session), read from droidless's own
  file without starting a browser. `held` is false, `developers` empty and both times `null` when
  there is none. `developers` are the accounts the sign-in reaches; a `name` is empty when the
  Console has not given it. `signedIn` and `lastWorked` are RFC 3339; `lastWorked` is when a command
  last used the session and succeeded, `null` until one has.
- With `--check`, `session` also has `works`: whether a headless browser on the session reaches
  the Console. A session Google asks to sign in again, or a browser that does not answer, is
  `"works": false` and the line `console: does not work: <why> — run droidless auth login again`;
  the exit code stays 0. With no session it is `false` and no browser starts. When it works,
  `lastWorked` is now.

## The Play Console session

A few steps exist only on Play Console's web pages. For those, droidless uses a browser of yours
(Chrome, Chromium, Edge or Brave), started on a profile of droidless's own: `console-profile` in
droidless's data directory. You sign in there once:

```bash
droidless auth login
```

```text
Sign in to Google in the browser droidless opened, then quit the browser once the Play Console shows
Signed in to Play Console. The session reaches developer 5166846112789481355.
```

- The browser opens visibly at Play Console. Sign in as you always do; droidless never sees your
  password, and does not drive this window: Google refuses a sign-in in a browser a program
  drives. Once a page of a developer account shows, quit the browser (not just its window).
- droidless then starts the browser headless on the same profile and keeps the developer account
  it lands on. When it lands on Google's sign-in instead, the sign-in was not finished: exit 24,
  and nothing is kept.
- You have 10 minutes to quit the browser. After that droidless closes it, and it is exit 24.
- On macOS the system may ask whether the browser may use its "Safe Storage" key. Allow it: the
  browser keeps the session's cookies encrypted with it, and the headless runs later need the same
  answer.
- It needs you there: under `--no-input`, `DROIDLESS_NO_INPUT=1` or without a terminal it is exit
  23.
- droidless keeps `console-session.json` beside the profile: the developer accounts the sign-in
  reaches and when. The cookies stay in the browser's own encrypted store.
- Its `--json` document is `{"developers": [{"id": "…", "name": ""}], "signedIn": "…"}`.

The steps that need the session start the same browser on that profile, headless. When Google asks
to sign in again, the browser opens visibly for you, as `auth login` does: sign in, quit it, and the
step goes on headless. Under `--no-input` that is exit 24 instead. `auth status --check` is such a step: it never opens a window.

One Google sign-in can reach several developer accounts; `auth login` keeps them all. A step acts
on the developer account chosen as for every command (`--developer`, then `droidless.yml`, then
`developer use`), and one the sign-in does not reach is exit 24, naming the ones it does. What the
steps are, what they never do and the risk to your account are in [the Play Console
steps](console.md). The browser is found among Chrome, Chromium, Edge and Brave, in that order;
`DROIDLESS_BROWSER` names another ([config](config.md#environment-variables)). On Windows the
session is not available yet (milestone 6b): droidless cannot start the headless browser there, so
`auth login` and every step that needs the session end in exit 24, and the steps stay checklists.

```bash
droidless auth logout
```

removes the profile and the file. Google still counts that sign-in until it ends; to end it now,
sign the browser out in your Google account's
[device activity](https://myaccount.google.com/device-activity). Its `--json` document is
`{"removed": true}`, and `false` when no session was held.

## The order a credential is found in

The API calls (`api`, and every command that comes after it) take the first of these that exists:

1. **`DROIDLESS_SERVICE_ACCOUNT`**, when it is set and not empty: the JSON of a key.
2. **`DROIDLESS_SERVICE_ACCOUNT_FILE`**: the path of a file that holds it.
3. **GitHub's workload identity**, when `DROIDLESS_WIF_PROVIDER` is set (and neither of the two
   above is).
4. **The store**: `DROIDLESS_SERVICE_ACCOUNT@<developer>` first, then the entry with no developer.
   With no developer given, the entry with no developer, then the only entry there is; several
   entries and no developer is an error that asks for `--developer`:
   `[usage] several entries are named DROIDLESS_SERVICE_ACCOUNT (DROIDLESS_SERVICE_ACCOUNT@1, DROIDLESS_SERVICE_ACCOUNT@2) — pass --developer`
   (exit 64). The store is not opened under `DROIDLESS_NO_SECRET_STORE=1`.

The first three never open the store. The JSON's `type` says what the credential is: a
`service_account` key, or an `external_account` (workload identity) file.

When the credential is in droidless's own encrypted vault and no
[`droidless unlock`](secrets.md#staying-unlocked) holds it open, a command that calls Play asks for
the vault's passphrase once. With `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23
(`[input]`) instead: run `droidless unlock` first, or give the credential in the environment.

```text
[account] there is no API credential for developer 5166846112789481355 — run droidless auth service-account import --developer 5166846112789481355, or set DROIDLESS_SERVICE_ACCOUNT_FILE
[config] DROIDLESS_SERVICE_ACCOUNT: it is not a service-account key or a workload identity file — download a JSON key for the service account from Google Cloud and import it with droidless auth service-account import
```

The first is exit 20, the second 10. An error about a credential names where it came from (the
variable, the path, or `the secret store's service account`) and never quotes the file.

## In CI

A job never needs the store. Give it the credential in one of these ways, best first.

### Workload identity on GitHub Actions: no key

GitHub signs a short-lived token that says which repository and workflow run the job. Google
trades it for an access token of your service account. There is no key to steal, to rotate or to
leak into a log.

Set it up once, from your machine ([the steps](cloud.md#workload-identity-for-github-actions)):

```bash
droidless cloud bootstrap --project-id my-project --github my-org/my-repo --github-repository-id 123456789 --developer 5166846112789481355
```

`--github-repository-id` is the repository's number: `gh api repos/my-org/my-repo --jq .id`, or
`${{ github.repository_id }}` in a workflow. The command prints the two values the job needs. They
are not secrets: put them in the workflow, not in the repository's secrets.

```yaml
name: play-access
on: workflow_dispatch

permissions:
  contents: read
  attestations: read # the install step checks droidless's attestations
  id-token: write # lets the job ask GitHub for an identity token

jobs:
  check:
    runs-on: ubuntu-24.04
    env:
      DROIDLESS_WIF_PROVIDER: projects/123456789012/locations/global/workloadIdentityPools/droidless/providers/github
      DROIDLESS_WIF_SERVICE_ACCOUNT: droidless@my-project.iam.gserviceaccount.com
    steps:
      # The "Install droidless" step of ci.md's "Install a pinned version" goes here.
      - name: Open an edit and delete it
        run: |
          set -euo pipefail
          app=com.example.app
          edit=$(droidless api POST "/androidpublisher/v3/applications/$app/edits" | jq -r .id)
          droidless api DELETE "/androidpublisher/v3/applications/$app/edits/$edit" --yes
```

- Install droidless with the step of [a pinned version](ci.md#install-a-pinned-version), where
  the comment is: it pins the release and checks its attestations, which need
  `attestations: read`. The same goes for the key's workflow below.
- `permissions: id-token: write` is what lets the job ask GitHub for the token. Without it:
  `[config] this job cannot ask GitHub for an identity token — add "permissions: id-token: write" to it` (exit 10).
- Setting `DROIDLESS_WIF_PROVIDER` without `DROIDLESS_WIF_SERVICE_ACCOUNT` is exit 10 and says so.
- The job's own `DELETE` needs `--yes`: there is no terminal to ask.
- GitHub Enterprise Server is not supported. droidless asks for the token only at
  `*.actions.githubusercontent.com` and sends no Google token anywhere else. The one other host
  that is not Google's API is `*.googleusercontent.com`, where `store pull` fetches images with
  no token at all, at most 15 MiB each ([security](security.md#network)).
- Read [what the GitHub trust follows](cloud.md#what-the-github-trust-follows) before you rely on
  it: it pins the repository's name and ID, and keep the pool to droidless's provider.

### Another CI system: a token file

A runner that writes its own identity token to a file can use workload identity too, with a file
you make once in Google's format, and give to the job as `DROIDLESS_SERVICE_ACCOUNT_FILE`:

```json
{
  "type": "external_account",
  "audience": "//iam.googleapis.com/projects/123456789012/locations/global/workloadIdentityPools/my-pool/providers/my-provider",
  "subject_token_type": "urn:ietf:params:oauth:token-type:jwt",
  "token_url": "https://sts.googleapis.com/v1/token",
  "service_account_impersonation_url": "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/droidless@my-project.iam.gserviceaccount.com:generateAccessToken",
  "credential_source": {
    "file": "/var/run/secrets/oidc/token"
  }
}
```

You create the pool and the provider yourself; `cloud bootstrap --github` makes only GitHub's.
droidless reads the token from the file each time it needs one. The file holds the token as text,
or as JSON with `"format": {"type": "json", "subject_token_field_name": "id_token"}`. Its path must
be absolute (`[config] … names its token file by a relative path — give credential_source.file as an absolute path`),
and it must be a regular file when droidless reads it, not a directory, a pipe or a device
(`[config] <path> is not a regular file — name a file, not a directory, a pipe or a device`). It accepts
only Google's token endpoint, Google's impersonation endpoint, and a token file or GitHub's token
host. Anything else is refused by name:
`[config] /path/to/wif.json (named by DROIDLESS_SERVICE_ACCOUNT_FILE): this workload identity file reads its token in a way droidless does not support — droidless takes a token file or GitHub Actions` (exit 10). The message starts with where the file came from: its path and the variable that named it, `DROIDLESS_SERVICE_ACCOUNT` when the JSON is in that variable, `the secret store's service account` for a stored one, or the `--file` path for `import`.

### A key, when you must

```yaml
name: play-access
on: workflow_dispatch

permissions:
  contents: read
  attestations: read # the install step checks droidless's attestations

jobs:
  check:
    runs-on: ubuntu-24.04
    steps:
      # The "Install droidless" step of ci.md's "Install a pinned version" goes here.
      - name: Write the key and use it
        env:
          KEY: ${{ secrets.PLAY_SERVICE_ACCOUNT }}
        run: |
          set -euo pipefail
          umask 077
          export DROIDLESS_SERVICE_ACCOUNT_FILE="$RUNNER_TEMP/play-key.json"
          printf '%s' "$KEY" > "$DROIDLESS_SERVICE_ACCOUNT_FILE"
          droidless auth status
          droidless api POST /androidpublisher/v3/applications/com.example.app/edits
          rm -f "$DROIDLESS_SERVICE_ACCOUNT_FILE"
```

Prefer the `_FILE` form. A value in `DROIDLESS_SERVICE_ACCOUNT` is in the environment of every
program of the job. The tools droidless starts never get either variable, but your other steps do.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or you declined a question. |
| 10 | `config`: a file is not a key droidless uses, a credential in the environment is not one, the config file cannot take `developer use`, or the key was stored but the source file could not be deleted (`--delete-file`). |
| 20 | `account`: Google refuses, no credential or no Cloud login is found, or the store fails (a store failure is 20 for these commands, not 10). |
| 23 | `input`: a question would be needed under `--no-input`, `DROIDLESS_NO_INPUT=1` or without a terminal. Pass `--yes`. `auth login` there. |
| 24 | `web`: no browser is found, `auth login` saw no developer page within 10 minutes, or Google asks to sign in again where no one can. |
| 64 | `usage`: no developer is known (`which developer account is this for? — pass --developer <id>, or run droidless developer use <id>`), a bad ID, or `create --github`. |
