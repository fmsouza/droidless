# Users and grants (`droidless users`)

`users` manages who has access to your developer account, and what each person may do. A user
has permissions for the whole account. A grant gives a user permissions for one app.

```bash
droidless users list --developer 5166846112789481355
droidless users show someone@example.com
droidless users grants set someone@example.com --app com.example.app --permission CAN_VIEW_FINANCIAL_DATA
```

Every `users` command works on a developer account, not an app: give `--developer <id>` (the number in your Play
Console URL, after `/developers/`) or run `droidless developer use <id>` once. The `grants`
commands also need `--app`. A user is named by an email address.

## Permissions

`--permission` takes the names Google uses, in any case, and may be repeated:

- `droidless users --help` lists the permissions of the whole account.
- `droidless users grants --help` lists the permissions for one app.

A name that is not on the list is `[usage] "…" is not a permission Google knows — see droidless
users --help` (exit 64), or `droidless users grants --help` for a grant.

## `users list` and `users show`

```bash
droidless users list
droidless users show someone@example.com
```

```text
someone@example.com  ACCESS_GRANTED
other@example.com  INVITED
```

`list` follows every page. Under `--json` it is `{"developer": "…", "users": [User, …]}`.
`show`, `update` and `grants` find the address you type in that list without case, and
`update` and `grants` then send their change to the address as Google spells it.
`show` prints one `User` as Google sends it:

```text
someone@example.com
  access       ACCESS_GRANTED
  expires      2027-01-31T00:00:00Z
  permission   CAN_VIEW_FINANCIAL_DATA_GLOBAL
```

```json
{
  "name": "developers/5166846112789481355/users/someone@example.com",
  "email": "someone@example.com",
  "accessState": "ACCESS_GRANTED",
  "developerAccountPermissions": ["CAN_VIEW_FINANCIAL_DATA_GLOBAL"],
  "expirationTime": "2027-01-31T00:00:00Z"
}
```

A user the account does not have is `[account] "x@example.com" has no access to developer … —
invite them with droidless users invite` (exit 20).

## `users invite`

Gives an address access to the developer account. **Google emails that person.**

```bash
droidless users invite new@example.com --permission CAN_VIEW_FINANCIAL_DATA_GLOBAL --expires 2027-01-31
```

`--expires` is a day, `YYYY-MM-DD`, and the access ends then. `--dry-run` prints what would be
sent and sends nothing. `invite` asks no question of its own. The one thing it may ask is the vault's passphrase, once,
when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in);
with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

```json
{
  "developer": "5166846112789481355",
  "email": "new@example.com",
  "changed": true,
  "dryRun": false,
  "user": { "…": "the user Google made" }
}
```

`users invite --service-account` invites the API account itself, which the API cannot do, through
Play Console: it needs a [session](credentials.md#the-play-console-session) and `--app`, takes no address, `--permission` or
`--expires`, and gives the app permissions [docs/cloud.md lists](cloud.md#inviting-it-through-play-console).

Under `--dry-run`, `changed` is `false` and `user` is what would be sent, such as
`{"email": "new@example.com", "developerAccountPermissions": ["CAN_VIEW_FINANCIAL_DATA_GLOBAL"], "expirationTime": "2027-01-31T00:00:00Z"}`.

## `users update`

Sets a user's permissions, their expiry, or both. The permissions you give are the ones the user
has afterwards, so the ones you leave out are taken away.

```bash
droidless users update someone@example.com --permission CAN_VIEW_FINANCIAL_DATA_GLOBAL
droidless users update someone@example.com --expires 2027-06-30
```

droidless reads the user and sends only what differs. When nothing does it sends nothing:
`someone@example.com already has what you asked for.` One of `--permission` and `--expires` is
required (`[usage] there is nothing to change — pass --permission, --expires, or both`).

The expiry is compared as text with the `expirationTime` Google holds, so a user whose
`expirationTime` Google writes in another form than `2027-06-30T00:00:00Z` gets the update
sent again; the sending does no harm.

**It asks before it takes a permission away**: `Remove CAN_MANAGE_PERMISSIONS_GLOBAL from
"someone@example.com"? [y/N]`. `--yes` answers it. Without a terminal, or under `--no-input`,
it is exit 23 and nothing is sent. Say no and nothing is sent, the exit code is 0 and
`changed` is `false`. `--dry-run` shows what would change, asks no question of its own and sends nothing. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

```json
{
  "developer": "5166846112789481355",
  "email": "someone@example.com",
  "changed": true,
  "dryRun": false,
  "user": { "…": "the user Google answered" }
}
```

When `changed` is `false`, `user` is the user as it is now; under `--dry-run` it holds only the
fields that would be sent.

## `users remove`

Takes away a user's access to the developer account, and so to every app.

```bash
droidless users remove someone@example.com
```

It asks: `Remove "someone@example.com" from developer 5166846112789481355? They lose access to
every app. [y/N]`. Say no (or use `--dry-run`) and nothing is deleted, and the exit code is 0.

`remove` reads the user list first, which is the only request `--dry-run` or a "no" sends. It
looks the address up there (without regard to case) and deletes the address as Google holds it. A
failed read of the list is `[account]`, exit 20, and nothing is deleted. An address with no access is not an error: nothing is asked or deleted,
the message is `someone@example.com has no access to developer 5166846112789481355; nothing to
remove.`, and `changed` is `false`.

```json
{ "developer": "5166846112789481355", "email": "someone@example.com", "changed": true, "dryRun": false }
```

## `users grants set` and `users grants remove`

```bash
droidless users grants set someone@example.com --app com.example.app --permission CAN_VIEW_FINANCIAL_DATA
droidless users grants remove someone@example.com --app com.example.app
```

`grants set` makes the permissions for the app the ones you give: it makes the grant when the
user has none for the app, and changes it otherwise. It sends nothing when it already matches. It
asks before it takes a permission away, as `update` does (`Remove X from "someone@example.com"
for "com.example.app"? [y/N]`).

`grants remove` takes away the user's access to the app, after a question
(`Remove "someone@example.com"'s access to "com.example.app"? [y/N]`). A user with no grant for
the app is not an error: `someone@example.com has no access to com.example.app.`

Both take `--dry-run`, which asks no question of its own and sends nothing. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

```json
{
  "developer": "5166846112789481355",
  "email": "someone@example.com",
  "packageName": "com.example.app",
  "appLevelPermissions": ["CAN_VIEW_FINANCIAL_DATA"],
  "changed": true,
  "dryRun": false
}
```

(`grants remove` has no `appLevelPermissions`.) `changed` is `false` when nothing was sent. A
question you decline is exit 0.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, nothing to do, or you declined the question. |
| 10 | `config`: the credential found is not a service account key or a workload identity file. |
| 20 | `account`: no credential, Google refused, or the user has no access to the developer account. |
| 23 | `input`: `update`, `remove`, `grants set` or `grants remove` would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 64 | `usage`: no `--developer` or one that is not a number, no `--app` for `grants`, something that is not an address, a permission Google does not know, a date that is not `YYYY-MM-DD`, or `update` with nothing to change. |
