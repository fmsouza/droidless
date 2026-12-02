# Apps (`droidless apps`)

`apps` shows the apps your service account can see, and an app's contact details and default
language. These are the details Play shows on the store listing.

```bash
droidless apps list
droidless apps show --app com.example.app
droidless apps update --app com.example.app --email support@example.com
```

`--app` is the package name. `list` does not need it. Without `--app`, droidless takes the package
from `droidless.yml` in the project, then from `package` in `play/app.yml`; two files that name
different packages are an error. The same holds for every command that takes `--app`. `--developer` picks the stored account
when there are several ([the order](credentials.md#the-order-a-credential-is-found-in)). Every
command also takes `--json`, which prints one JSON document on stdout, with Google's field names.

## `apps list`

Lists every app the account can see, by package name, with its name when Google has one.

```text
com.example.app  Example
com.example.other
```

```json
{
  "apps": [
    { "packageName": "com.example.app", "displayName": "Example" },
    { "packageName": "com.example.other" }
  ]
}
```

Play's publishing API has no "list my apps". droidless asks the Play Developer Reporting API
(`apps.search`), so the list is the apps that API shows for the account. An account with none
prints `No apps found.`

## `apps show`

Prints the app's contact email, website, phone and default language. It opens an
[edit](edits.md) to read them, then deletes the edit. It changes nothing.

```text
com.example.app
  email             support@example.com
  website           (not set)
  phone             (not set)
  default language  en-US
```

```json
{
  "packageName": "com.example.app",
  "details": {
    "contactEmail": "support@example.com",
    "defaultLanguage": "en-US"
  }
}
```

A detail the app does not have is left out of `details`.

## `apps update`

Changes the details you name. Give at least one of `--email`, `--website`, `--phone` and
`--default-language` (a locale such as `en-US`).

```bash
droidless apps update --app com.example.app --email support@example.com --dry-run
droidless apps update --app com.example.app --email support@example.com
```

```text
Changed com.example.app:
  email: old@example.com -> support@example.com
```

droidless reads the details first and sends only the ones that differ. When none does, it sends
nothing and prints `Nothing to change.`

Every change is one edit and one commit, and the commit sends the changes to review
([the edits page](edits.md)). So `update` takes `--hold-review` and `--if-in-review error|cancel`.

`--dry-run` reads the details and shows what would change. It sends no change and asks no question of its own. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

```json
{
  "packageName": "com.example.app",
  "changes": [
    { "field": "contactEmail", "from": "old@example.com", "to": "support@example.com" }
  ],
  "dryRun": false,
  "committed": true
}
```

`from` is `null` for a detail the app did not have. `changes` is empty only when
nothing differs. Under `--dry-run` it lists the planned changes and `dryRun` is `true`. In both
cases `committed` is `false`.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or there was nothing to change. |
| 10 | `config`: the credential found is not a service account key or a workload identity file. |
| 20 | `account`: no credential, Google refused (the error says which request and why), the edit was [closed by another change](edits.md#when-another-change-closes-your-edit), or a commit's outcome is unknown. |
| 64 | `usage`: no `--app` or one that is not a package name, or `update` without a detail to change. |
