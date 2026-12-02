# The developer account and the service account

droidless works on one Google Play developer account at a time, as a service account you invite to
it. This page says how the pieces fit, and links to the page for each command.

| Piece | What it is | Commands |
|---|---|---|
| The developer account | Your Play Console account. Its ID is the number in the Play Console URL, after `/developers/`. | `developer use` |
| The Cloud project | A Google Cloud project that the service account lives in. Play does not care which one. | `cloud bootstrap` |
| The service account | The identity droidless acts as. Its key is kept in your secret store, or replaced by workload identity in CI. | `auth service-account create`, `import`, `list`, `revoke`; `auth status` |
| The invitation | The service account, invited to the developer account with permissions. Only you can send it, in the Play Console. | none |
| Users and grants | The people who have access to the developer account, and to which apps. | `users` |

```bash
droidless developer use 5166846112789481355
droidless cloud bootstrap --project-id my-project
droidless auth status
droidless users list
```

## The developer account

Every command that reads Play needs a developer account: `--developer <ID>`, else the `developer`
key of [`config.yml`](config.md). Set it once:

```bash
droidless developer use 5166846112789481355
```

```json
{
  "developer": "5166846112789481355",
  "dryRun": false
}
```

droidless keeps one service account per developer account, so the ID also picks the key. See
[one service account per developer account](credentials.md#one-service-account-per-developer-account).

## The service account and its project

`cloud bootstrap` makes the Cloud project, switches on the APIs, makes the service account and
stores its key, using your own Google Cloud login. It shows its plan first, asks once, and does
only what is missing. Without a Cloud login it prints every step for you to do by hand.

```bash
droidless cloud bootstrap --project-id my-project --dry-run
```

- [The Cloud bootstrap](cloud.md): the plan, your Cloud login, the steps by hand, and an
  organisation that forbids keys.
- [Google credentials](credentials.md): `auth service-account import`, `list`, `create`,
  `revoke`, `auth status`, and the order a credential is found in.

For GitHub Actions, `cloud bootstrap --github <OWNER/REPO> --github-repository-id <ID>` sets up
workload identity instead of a key. See [CI](ci.md).

## The invitation

Google offers no API to invite a service account to a developer account, so this step is yours.
`cloud bootstrap` prints it as its last step. Invite the service account's address in the Play
Console's Users and permissions page, and give it the apps and permissions your commands need.

[The Play invitation](cloud.md#the-play-invitation) has the checklist, the permission each command
needs, and how to check that the invitation reached the API.

## Users and grants

`users` reads and changes who has access to the developer account. A user has permissions for the
whole account; a grant gives a user permissions for one app.

```bash
droidless users list
droidless users grants set someone@example.com --app com.example.app --permission CAN_VIEW_FINANCIAL_DATA
```

The service account needs the account permission to manage users for these. See
[users and grants](users.md).

## Exit codes

Each command's page has its own table. In short:

| Code | When |
|---|---|
| 0 | Done, or you declined a question. |
| 10 | `config`: a key file, a credential in the environment or `config.yml` is not valid. |
| 20 | `account`: Google refused, no credential or Cloud login was found, or the secret store failed. |
| 23 | `input`: a question would be needed under `--no-input`. |
| 64 | `usage`: a developer ID that is not a number, a missing option. |

The whole table is in [automate](automate.md#exit-codes).
