# Automate droidless

Every droidless command can run in a script: it prints one JSON document when asked, never waits
for an answer when told not to, and ends with an exit code that says what failed.

```bash
droidless apps list --json
droidless store push --no-input --yes
droidless session -- ./release.sh
```

## `--json`

`--json` prints the result as one JSON document on standard output: keys sorted, two-space indent,
one newline at the end. Everything else (progress, warnings, questions, errors) goes to standard
error, so standard output holds the document alone. Resources from Google's API keep Google's field
names.

```bash
droidless apps list --json | jq -r '.apps[].packageName'
```

```json
{
  "apps": [
    {
      "displayName": "Example",
      "packageName": "com.example.app"
    }
  ]
}
```

Each command's page shows its document. When a command fails, the error is one line on standard
error and the exit code is not 0: check the code before you read the document.

Some commands print a value a script can use without `--json`. `next-build` prints the version
code alone:

```bash
code=$(droidless next-build --app com.example.app)
```

## `--no-input` and `--yes`

A command that changes something may ask first. In a script nobody answers.

| Option | What it does |
|---|---|
| `--yes` | Answers yes to every confirmation. |
| `--no-input`, or `DROIDLESS_NO_INPUT=1` | Never asks. A command that would have to ask fails instead. |
| `--dry-run` | On every command that changes something: shows what it would do, changes nothing and asks nothing. |

With no terminal, droidless behaves as under `--no-input`. A question it cannot ask is exit 23:

```text
[input] this would ask: Make these changes in the Google Cloud project my-project? — pass --yes
```

Run the command with `--dry-run` first, read what it would do, then run it with `--yes`.

`--yes` answers confirmations only. It never accepts a licence for you: `setup --download` needs
`--accept-licenses` without a terminal ([the licence](setup.md#the-licence-is-yours-to-accept)).
Nor does it type a passphrase: give a secret in the environment, or hold an unlock (below).

## Errors

Every error is one line, `[stage] cause — fix`:

```text
[account] there is no API credential for developer 5166846112789481355 — run droidless auth service-account import --developer 5166846112789481355, or set DROIDLESS_SERVICE_ACCOUNT_FILE
```

The stage says which part failed, and decides the exit code. `--verbose` adds each request and
answer to standard error, with secrets hidden ([what `--verbose` shows](security.md#what---verbose-shows)).

## Exit codes

The same number always means the same thing, in every command.

| Code | Meaning |
|---|---|
| 0 | ok |
| 2 | `run` usage error, or a missing or stale SDK pack |
| 10 | config |
| 11 | sdk |
| 12 | build |
| 13 | check |
| 14 | sign |
| 15 | upload |
| 19 | prepare |
| 20 | account error, or `store validate` found something |
| 21 | `release submit`: pre-flight failed |
| 22 | `release submit`: already in review |
| 23 | input would be needed under `--no-input` |
| 24 | a `[web]` step is needed and no session is held, or a challenge came up under `--no-input` |
| 25 | the Console answered, or showed a form, in a shape droidless does not know |
| 26 | a `[web]` write did not read back as sent |
| 64 | usage |

24, 25 and 26 are the `[web]` stage ([the Console steps](console.md#when-droidless-stops)). 24 also
ends a command at a step droidless leaves to you, such as sending changes for review while they
wait, with that step's checklist as the fix. A `[web]` session never runs in CI: there, those steps
are left out of `store push` with a note, or are exit 24 when a command names them.

A command that runs another program, such as `session`, ends with that program's code when
droidless itself did not fail. [Troubleshooting](troubleshooting.md) says what to do about 10, 20,
23, 24, 25 and 26.

## `session`: one unlock for a script

When your secrets are in droidless's own vault, every command that opens one asks the passphrase.
`session` asks it once and runs a script with the vault unlocked:

```bash
droidless session -- ./release.sh
```

Every droidless command inside the script uses that unlock. It ends when the script returns, and
`session` exits with the script's code. With the system's secret store (the macOS Keychain, the
Windows Credential Manager, the Secret Service), the system does the unlocking and `session` simply
runs the script. See [one unlock for a script](secrets.md#one-unlock-for-a-script).

## A script

```bash
#!/bin/sh
# Build, check, sign and upload to internal, then promote to alpha at 20 %.
set -eu
app=com.example.app

code=$(droidless next-build --app "$app")
droidless run --app "$app" --version-code "$code" --no-input
droidless release promote --app "$app" --from internal --to alpha --status inProgress --fraction 0.2 --no-input --yes
echo "released $code to alpha"
```

Run it at a terminal as `droidless session -- ./release.sh`, or in CI, where the secrets come from
the environment ([CI](ci.md)).

- `set -e` stops the script at the first command that fails; its exit code says why.
- `--no-input` makes sure no command waits for an answer that will not come.
- `--yes` is given only to the commands whose question you have already answered by reading a
  `--dry-run`.
