# The Google Cloud bootstrap (`droidless cloud bootstrap`)

droidless calls the Play API as a service account, and a service account lives in a Google Cloud
project. `cloud bootstrap` sets that up for you, with your own Google Cloud login, once.

It reads Google first and does only what is missing, so you can run it again after a failure or
a change of mind.

| It makes | Name |
|---|---|
| A Cloud project | `--project-id` (lower-case letters, digits and hyphens), called `droidless`; `--parent organizations/<id>` or `folders/<id>` puts it inside one |
| Five APIs, switched on | `androidpublisher`, `playdeveloperreporting`, `iam`, `iamcredentials` and `sts`, all `.googleapis.com` |
| A service account | `--account-id`, by default `droidless`: 6 to 30 lower-case letters, digits and hyphens. Its address is `<id>@<project>.iam.gserviceaccount.com` |
| A key, stored | Only when [the store](secrets.md) holds no service account for the developer yet. It is kept as `DROIDLESS_SERVICE_ACCOUNT@<developer ID>`. |
| Or, with `--github OWNER/REPO` and `--github-repository-id ID` | A workload identity pool `droidless`, a provider `github`, and the right for that repository to act as the service account. No key is made. |

With a [Play Console session](credentials.md#the-play-console-session) (`droidless auth login`) and an app (`--app`), it ends
by [inviting the service account](#inviting-it-through-play-console) to that app through Play
Console. Otherwise [the invitation is yours to do](#the-play-invitation), and the command ends by
saying so.

```bash
droidless cloud bootstrap --project-id my-project --developer 5166846112789481355
```

It needs a developer account (`--developer`, or `developer use`) for the name of the key and the
link of the invitation. `droidless auth service-account create` is the same command that always
makes a new key.

## See the plan first

`--dry-run` reads Google, changes nothing and exits 0:

```bash
droidless cloud bootstrap --project-id my-project --developer 5166846112789481355 --dry-run
```

```text
The plan for the Google Cloud project my-project:
  = project my-project exists
  = apis enabled
  + create service account droidless@my-project.iam.gserviceaccount.com
  + create key (a JSON key file)
  ! invite droidless@my-project.iam.gserviceaccount.com to Play [web, by hand]
      Open https://play.google.com/console/u/0/developers/5166846112789481355/users-and-permissions, choose "Invite new users", enter droidless@my-project.iam.gserviceaccount.com, and give it the permissions your commands need (docs/cloud.md lists them); or, with a Play Console session (droidless auth login), run droidless users invite --service-account --app <package>. "droidless api POST /androidpublisher/v3/applications/<package>/edits" answers 200 once it works.
A new key will be made and stored as DROIDLESS_SERVICE_ACCOUNT@5166846112789481355.
```

`=` is already there, `+` will be made, `!` is for you. A project that does not exist yet is
`+ create project my-project`, and the APIs line lists the ones to switch on.

With `--json`, one document:

```json
{
  "developer": "5166846112789481355",
  "done": [],
  "dryRun": true,
  "federation": null,
  "left": [
    {
      "action": "create",
      "area": "cloud",
      "checked": true,
      "details": "",
      "subject": "service account droidless@my-project.iam.gserviceaccount.com",
      "web": false
    },
    {
      "action": "create",
      "area": "cloud",
      "checked": false,
      "details": "a JSON key file",
      "subject": "key",
      "web": false
    },
    {
      "action": "manual",
      "area": "cloud",
      "checked": false,
      "details": "Open https://play.google.com/console/…",
      "subject": "invite droidless@my-project.iam.gserviceaccount.com to Play",
      "web": true
    }
  ],
  "plan": {
    "developer": "5166846112789481355",
    "project": "my-project",
    "serviceAccount": "droidless@my-project.iam.gserviceaccount.com",
    "steps": ["…every step, with its action: none, create, enable, grant or manual…"]
  },
  "replaces": null,
  "stored": null
}
```

`checked` says droidless read Google and found the step as it states. `left` is the steps still
to do, yours included. After a real run, `done` is what it made, `left` is what is yours, `stored`
is the entry's name when a key was stored, and `federation` is
`{"provider": …, "serviceAccount": …}` for `--github`. `replaces` is `null` here; under
[`auth service-account create`](credentials.md#making-a-new-key) it names the entry the new key
replaces.

## Making it

Without `--dry-run`, droidless shows the plan, then asks `Make these changes in the Google Cloud project my-project?` (`--yes` answers it; under `--no-input` without `--yes` it is exit 23, and
nothing is made). It asks nothing when there is nothing to change.

When it will make a key, it first proves the store can keep one: it asks the vault's passphrase
(once) or checks that the system store answers. Under `DROIDLESS_NO_SECRET_STORE=1` it stops before
anything, `--dry-run` included, unless `--github` is given (which stores nothing):
`[account] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — run it where droidless may open the store, or use droidless cloud bootstrap --github <OWNER/REPO> --github-repository-id <ID>`
(exit 20). Google makes no key that would then have nowhere to
go. The key goes straight into the store. If the store then refuses it, the key is saved to a
private file and the error names it ([the rescue file](secrets.md#the-rescue-file)).

With a Play Console session and `--app`, the plan says
`With the Play Console session, droidless sends the invitation for <package> through Play Console.`
and the question names the invitation too: `Make these changes in the Google Cloud project
my-project, then invite <account> to <package> through Play Console, granting it app permissions?`,
or, when the Cloud project needs no change, `Invite <account> to <package> through Play Console,
granting it app permissions?` (`--yes` answers it; under `--no-input` without `--yes` it is exit
23). Once the Cloud steps are made, droidless invites the service account
([as `users invite --service-account` does](#inviting-it-through-play-console)): `done` then ends
with `+ invite <account> to <package> (through Play Console)`, and the `!` step is no longer left.
An account already listed with account-wide permissions is left as it is, with a note. An account
listed without permissions for the app keeps the `!` step, with a note naming what to do in the
Console, and the command still succeeds. `--dry-run` opens no Play Console. With a session but no
app known, a note says the invitation stays by hand. If the invitation fails, droidless prints
what it made, then the error.

If Google refuses a step, droidless prints what is `Done` and what is `Left`, then the error. Run
the command again: it picks up from there. IAM may take a few seconds to see what was just made;
droidless waits up to 30 seconds for it.

## Your Cloud login

droidless ships no Google sign-in of its own, so it uses yours. It looks for, in this order:

1. **`DROIDLESS_GCLOUD_ACCESS_TOKEN`**: an access token you give it, such as the output of
   `gcloud auth print-access-token`. It is trusted for five minutes at a time and never renewed.
2. **A credential file**, the first of these that exists: the one `GOOGLE_APPLICATION_CREDENTIALS`
   names; `application_default_credentials.json` in `$CLOUDSDK_CONFIG`; the one `gcloud` writes in
   `~/.config/gcloud` (`%APPDATA%\gcloud` on Windows). It may be a login of yours
   (`authorized_user`), a service account's key or a workload identity file.

The usual way is:

```bash
gcloud auth application-default login
```

droidless reads the login, asks Google for tokens, and keeps nothing: [Tokens](security.md#tokens).
Whoever it is needs the right to create projects and service accounts, and to switch on APIs: an
owner of the project does.

### 403 about a quota project

An Application Default Credentials login made without a quota project makes Google refuse some
calls, and droidless says what to do:

```text
[account] GET /v1/projects/my-project/services:batchGet answered 403 PERMISSION_DENIED (USER_PROJECT_DENIED): … — your Cloud login has no quota project; set DROIDLESS_GCLOUD_ACCESS_TOKEN to the output of gcloud auth print-access-token
```

The fix: give droidless a token instead, for this one command:

```bash
DROIDLESS_GCLOUD_ACCESS_TOKEN=$(gcloud auth print-access-token) droidless cloud bootstrap --project-id my-project
```

When the login file names a quota project, droidless sends it as `x-goog-user-project`.

### 401: the login was refused

When Google refuses the login itself (an expired or revoked login, or a token in
`DROIDLESS_GCLOUD_ACCESS_TOKEN` that is too old), the fix says to renew it:
`your Google Cloud login was refused; run gcloud auth application-default login again, or give a fresh DROIDLESS_GCLOUD_ACCESS_TOKEN`.

### A login droidless cannot use

A login file with an empty `client_id`, `client_secret` or `refresh_token` is refused before
anything is sent (exit 10):

```text
[config] /home/me/.config/gcloud/application_default_credentials.json has an empty client_secret — run gcloud auth application-default login again, or point GOOGLE_APPLICATION_CREDENTIALS at a service account or workload identity file
```

When Google fails while it renews the login (a 5xx status), nothing is wrong with the login.
It is exit 20, and the fix is to wait:

```text
[account] Google failed to refresh your Cloud login (503) — run it again later
```

### With no Cloud login

Without one, droidless cannot make anything. It prints every step as one for you, with the page of
the Cloud console, and says how to log in. With `--github` it prints no pool, provider or grant
and no key step, only the project, the APIs, the service account and the invitation: do the
workload identity after you have a login. `--dry-run` prints the same and exits 0. Otherwise it
ends with `[account] no Google Cloud login was found — do the steps above by hand, or log in and run it again` (exit 20).

## By hand, in the Cloud console

These are the steps that command prints without a login. For the project `my-project`:

1. Make the project: <https://console.cloud.google.com/projectcreate>, with the ID `my-project`.
2. Switch on the five APIs. For each of `androidpublisher.googleapis.com`,
   `playdeveloperreporting.googleapis.com`, `iam.googleapis.com`, `iamcredentials.googleapis.com`
   and `sts.googleapis.com`, open
   `https://console.cloud.google.com/apis/library/<api>?project=my-project` and choose Enable.
3. Make the service account: <https://console.cloud.google.com/iam-admin/serviceaccounts/create?project=my-project>,
   with the ID `droidless`.
4. Make its key: <https://console.cloud.google.com/iam-admin/serviceaccounts?project=my-project>,
   then the account, Keys, Add key, Create new key, JSON. The file downloads once.
5. Store the key:

   ```bash
   droidless auth service-account import --file key.json --developer 5166846112789481355 --delete-file
   ```

6. [Invite the service account to your Play Console](#the-play-invitation).

## The Play invitation

Google offers no API for it: a service account cannot invite itself. With a Play Console session,
droidless [fills the Console's own invite form](#inviting-it-through-play-console); without one,
droidless prints it as the last step of every plan, and it is yours to do:

- [ ] Open Users and permissions:
  `https://play.google.com/console/u/0/developers/<developer ID>/users-and-permissions`.
- [ ] Choose Invite new users, and enter the service account's address,
  `droidless@my-project.iam.gserviceaccount.com`.
- [ ] Choose the apps it may reach, and the permissions it needs (below).
- [ ] Send the invitation.
- [ ] [Check it](#checking-the-invitation).

What to grant depends on what you will run. Play names its permissions as it likes and renames
them now and then, so match them by meaning:

| droidless commands | A permission of the Play Console |
|---|---|
| Reading apps, tracks, builds and the listing (`store pull`) | View app information and download bulk reports (read-only) |
| Writing the listing (`store push`, `apps update`) | Manage store presence |
| Testing tracks, testers, uploading a build to a testing track | Release apps to testing tracks; Manage testing tracks and edit tester lists |
| Releasing to production | Release to production, exclude devices, and use Play App Signing |
| Reviews: `reviews list`, `show`, `reply` | Reply to reviews |
| Reports and statistics | View app quality information (read-only); and, for sales reports, View financial data, orders, and cancellation survey responses |
| `users` | The account permission to manage users and permissions |

Most of these commands come in later milestones. Invite the account once, with what you expect to
need, rather than one permission at a time. Google says a new grant can take a while to reach the
API.

### Inviting it through Play Console

With a [Play Console session](credentials.md#the-play-console-session):

```bash
droidless users invite --service-account --app com.example.app
```

The address is read from the API credential (the key's `client_email`, or the account a workload
identity file impersonates), never typed. droidless reads the developer's users first: an account
already listed for the app is left as it is (`nothing was sent`). An account listed with
account-wide permissions and none for the app is left as it is too, with a note: those permissions
are taken to cover the app, and the [API calls](#checking-the-invitation) prove it. An account
listed with no permissions for the app is exit 24 (`listed without permissions for <package>`),
since the invite form only invites new users; the fix is the checklist that gives it the app in
the Console. Otherwise it opens Users and permissions → Invite new users, enters the address, adds the
app, ticks the app permissions below, presses Invite, and reads the users again: the account must
be listed with permissions for the app, else exit 26. `--dry-run` reads and sends nothing.
`cloud bootstrap` and `provision apply` do the same when a session is held.

The app permissions it ticks, by the Console's own names for their checkboxes
(`app-permission-can-…`):

- `view-non-financial-data`
- `view-app-quality`
- `manage-draft-apps`
- `manage-orders`
- `manage-public-apks`
- `manage-track-apks`
- `manage-track-users`
- `manage-public-listing`
- `reply-to-reviews`
- `manage-app-content`

Not the permission to manage permissions, financial data or deep links. The read-back checks that
the account has the app, not each permission: the users read numbers them, and which number is
which is not known.

```json
{
  "developer": "5166846112789481355",
  "email": "droidless@my-project.iam.gserviceaccount.com",
  "packageName": "com.example.app",
  "permissions": ["view-non-financial-data", "…"],
  "changed": true,
  "dryRun": false
}
```

### Checking the invitation

Open an edit, read it, delete it, with a package of yours the account may reach:

```bash
droidless api POST /androidpublisher/v3/applications/com.example.app/edits
droidless api GET /androidpublisher/v3/applications/com.example.app/edits/12345
droidless api DELETE /androidpublisher/v3/applications/com.example.app/edits/12345
```

Each answers 200. See [the `api` command](api.md). If the invitation is not there yet, the answer
is a 403 that names the permission, such as
`[account] POST /androidpublisher/v3/applications/com.example.app/edits answered 403 …: The caller does not have permission — the account lacks a permission for this; grant it in Play Console under Users and permissions`.
A 404 means the account was not given that app: `check the name, and that the account was given access to it`.

## When your organisation forbids keys

A Google Workspace or Cloud organisation can forbid service account keys with the policy
`iam.disableServiceAccountKeyCreation`. When Google refuses the key and names that policy, droidless
says so:

```text
[account] POST /v1/projects/my-project/serviceAccounts/droidless@my-project.iam.gserviceaccount.com/keys answered 400 FAILED_PRECONDITION: … — your organisation forbids keys; use --github <OWNER/REPO> --github-repository-id <ID> for workload identity instead
```

Workload identity needs no key. Use it for GitHub Actions (below), or ask the owner of the
organisation to lift the policy for this project.

That advice is given only when Google names the policy. A `FAILED_PRECONDITION` that does not,
such as the one a service account answers when it holds its 10 keys, is shown as Google gave it
with the plain fix `check the request's name, parameters and body`. Delete an old key of the
account in the console and run it again.

## Workload identity for GitHub Actions

```bash
droidless cloud bootstrap --project-id my-project --github my-org/my-repo --github-repository-id 123456789 --developer 5166846112789481355
```

`--github` and `--github-repository-id` go together: each is refused without the other, and the ID
is a whole number of 1 or more. The ID is GitHub's number for the repository. Find it with the
[GitHub CLI](https://cli.github.com/):

```bash
gh api repos/my-org/my-repo --jq .id
```

or, inside a workflow, `${{ github.repository_id }}`. droidless does not look it up: it makes no
call to GitHub's API, so the number is yours to paste.

Besides the project, the APIs and the service account, it makes:

```text
  + create identity pool droidless
  + create provider github
  + grant my-org/my-repo
```

The provider trusts GitHub's identity tokens (`https://token.actions.githubusercontent.com`), maps
`assertion.sub` and `assertion.repository`, and accepts only tokens that satisfy this condition:

```text
assertion.repository == "my-org/my-repo" && assertion.repository_id == "123456789"
```

The grant lets that repository act as the service
account (`roles/iam.workloadIdentityUser` on the account). It ends with the two values for the
workflow:

```text
Give these to the GitHub workflow:
DROIDLESS_WIF_PROVIDER=projects/123456789012/locations/global/workloadIdentityPools/droidless/providers/github
DROIDLESS_WIF_SERVICE_ACCOUNT=droidless@my-project.iam.gserviceaccount.com
```

[The whole workflow is in credentials.md](credentials.md#workload-identity-on-github-actions-no-key).
The invitation step is the same: the service account is what Play knows. If the pool or the
provider exists and is not what droidless would make (deleted, disabled, another issuer, another
mapping, another repository), droidless stops and says which, and does not change it.

When the provider is there with a condition that is not the one above, the fix is to update the
provider, not to delete it. The condition may name the repository without its ID, or with another
ID, or in another form:

```text
[account] the provider github trusts my-org/my-repo by name only — run gcloud iam workload-identity-pools providers update-oidc github --workload-identity-pool=droidless --location=global --project=my-project --attribute-condition='assertion.repository == "my-org/my-repo" && assertion.repository_id == "123456789"', then run this again
```

Do not delete the pool or the provider. Google keeps a deleted pool or provider for 30 days and
blocks its ID meanwhile, so `droidless` or `github` could not be made again. One that is deleted
already has its own fix, `gcloud iam workload-identity-pools undelete` or
`gcloud iam workload-identity-pools providers undelete`. Every other fix changes it in place, with
droidless's value:

| droidless finds | The fix it prints |
|---|---|
| The pool is disabled | `run gcloud iam workload-identity-pools update droidless --location=global --project=my-project --no-disabled, then run this again` |
| The provider is disabled | `run gcloud iam workload-identity-pools providers update-oidc github --workload-identity-pool=droidless --location=global --project=my-project --no-disabled, then run this again` |
| The provider trusts another issuer | The same `update-oidc`, with `--issuer-uri=https://token.actions.githubusercontent.com` |
| The provider has another mapping of claims | The same `update-oidc`, with `--attribute-mapping=google.subject=assertion.sub,attribute.repository=assertion.repository` |
| The provider has no repository condition | The same `update-oidc`, with the `--attribute-condition` above |
| The provider already serves another repository | `use that repository, or move the trust to this one (<other> loses it): ` and the same `update-oidc`, with the `--attribute-condition` above |

Moving the trust takes it from the other repository: its workflows can no longer sign in.

### What the GitHub trust follows

The condition pins two things: the repository's name and its numeric ID. The ID is not reused when
a repository is deleted. A repository that is deleted and created again under the same name has a
new ID, so its tokens are refused. That closes the gap of trusting a name alone.

What it does not pin is the pool. The grant is for the principal
`attribute.repository/my-org/my-repo`, which any provider in the pool `droidless` can produce.
Another provider added to that pool would inherit the grant. Keep the pool to droidless's
provider.

## A project you cannot see

droidless plans the project as `create` when Google will not show it to your login (Google
answers 403 or 404 for both a project that is not there and one that is not yours). The
creation can then answer 409, and droidless says
`[account] the project ID my-project is taken, or you cannot see it — choose another with --project-id`.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or you declined the question and nothing was changed. `--dry-run` is also 0. |
| 10 | `config`: the Cloud login file is not one droidless reads, or has an empty field. |
| 20 | `account`: no Cloud login (without `--dry-run`), Google fails to renew the login, Google refuses a step, the store is closed (`DROIDLESS_NO_SECRET_STORE=1`, without `--github`), or the store fails after Google made the key (the key is in the rescue file). |
| 23 | `input`: it would ask (the plan, or the vault's passphrase) under `--no-input`, `DROIDLESS_NO_INPUT=1` or without a terminal. Pass `--yes`. |
| 64 | `usage`: no developer, a project, account or repository name Google would refuse, or `create --github`. |
