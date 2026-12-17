# Troubleshooting

Find the symptom, then the fix. Every droidless error is one line, `[stage] cause — fix`: read the
fix first, it is usually the answer.

## `droidless: command not found`

The installer put droidless in a directory that is not on your `PATH`.

- **Linux and macOS.** The default is `~/.local/bin`. The installer printed the line to add and the
  profile to put it in, such as:

  ```bash
  export PATH="$HOME/.local/bin:$PATH"
  ```

  Add it to that profile, then open a new terminal. See [the PATH line](install.md#the-path-line).
- **Windows.** The installer added `%LOCALAPPDATA%\Programs\droidless\bin` to your user `Path`.
  Terminals opened before it do not see the change: open a new one.

## Another copy of droidless runs

`droidless --version` prints another version than you installed: an older copy comes first on your
`PATH`, from `cargo install` or another installer. List every copy:

```bash
which -a droidless                 # Linux, macOS
```

```powershell
Get-Command droidless -All         # Windows
```

The installer warned about it. Remove the other copy, or put the installer's directory first on
your `PATH`. On Windows the machine `Path` comes before your user `Path`. See
[another copy of droidless](install.md#another-copy-of-droidless).

## The Keychain asks again after an upgrade

On macOS, the Keychain ties each secret to the program that stored it. droidless is not yet signed
with a Developer ID, so each new version looks like another program, and macOS asks whether
droidless may use its secrets. Type your login password and choose Always Allow; it asks once per
secret, and again after the next upgrade. See [`keychain`](security.md#keychain) and
[unsigned binaries](security.md#unsigned-binaries).

## macOS or Windows warns about the program

**Gatekeeper** (macOS) or **SmartScreen** (Windows) warns when the program was downloaded by a
browser. The installers download with `curl` and PowerShell, which leave no mark, so this comes
only from an archive you downloaded by hand. Remove the mark (`xattr -d com.apple.quarantine` on
macOS, `Unblock-File` on Windows), after you have checked the download: see
[a download made by a browser](install.md#a-download-made-by-a-browser) and
[verifying a release](security.md#verifying-a-release).

## Exit code 10: `config`

Something droidless reads is not valid: `config.yml`, `droidless.yml`, a key file, a credential in
the environment, or the secret store's answer. The error names the file or variable. Common ones:

- `[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1)`: see
  [below](#the-secret-store-is-closed).
- A wrong vault passphrase, or no vault yet: `droidless secrets status` says which store is in use
  and why ([the secret store](secrets.md)).

A command that calls Play (`apps list`, `tracks list`, `release` and the like) reads its credential
through the store as an account step, so the same store failures are exit 20 there, not 10: see
[below](#exit-code-20-account).
- `this job cannot ask GitHub for an identity token`: add `permissions: id-token: write` to the
  job ([CI](ci.md#reach-play-with-workload-identity)).

## Exit code 20: `account`

Google refused, or droidless found no credential.

- `there is no API credential`: run `droidless auth service-account import`, or set
  `DROIDLESS_SERVICE_ACCOUNT_FILE` ([get started](get-started.md#3-give-droidless-a-service-account)).
  `droidless auth status` says which credential droidless would use and from where.
- A store failure, under a command that calls Play: a wrong vault passphrase or a store that
  does not answer is `[account] …`, exit 20, with the store's own fix. A closed store
  (`DROIDLESS_NO_SECRET_STORE=1`) reads as `there is no API credential`: give the credential in
  `DROIDLESS_SERVICE_ACCOUNT_FILE`, or [open the store](#the-secret-store-is-closed).
- A `403` that names a permission: the service account was not invited, or lacks that permission.
  Fix it in the Play Console's Users and permissions page
  ([checking the invitation](cloud.md#checking-the-invitation)). A new grant can take a while to
  reach the API.
- A `404` for an app: the package name is wrong, or the service account was not given that app.
- `no Google Cloud login was found`, from `cloud bootstrap`: log in with
  `gcloud auth application-default login`, or do the steps by hand
  ([your Cloud login](cloud.md#your-cloud-login)).
- `store validate` found errors in `play/` also exits 20; its output lists them
  ([the listing](listing.md#store-validate)).

## Exit code 23: `input`

droidless had to ask something and could not: under `--no-input`, with `DROIDLESS_NO_INPUT=1`, or
with no terminal (a script, CI, a pipe).

- `this would ask: … — pass --yes`: read what the command would do with `--dry-run`, then run it
  with `--yes`.
- A vault passphrase: run `droidless unlock` first, run the script under `droidless session`, or
  give the secret in its environment variable ([automate](automate.md#session-one-unlock-for-a-script)).
- Google's SDK licences: `setup --download` takes `--accept-licenses` when you accept them; `--yes`
  never accepts a licence.

## Exit code 24: a `[web]` step

The step needs the Play Console's web pages. The error ends with the checklist and the page to
start at. Either do those steps by hand in the Play Console and run the command again, or sign in
with `droidless auth login` ([the Play Console steps](console.md)) and run it again.

- **No session, or Google asks to sign in again** under `--no-input`: run `droidless auth login` at
  a terminal. `droidless auth status --check` says whether the session works.
- **`the Google account signed in does not reach developer …`**: pass `--developer` with one of
  the accounts it names, or sign in with the Google account that reaches it.
- **A step droidless leaves to you** (changes waiting for review, an account listed without the
  app): do the checklist; a session does not help there yet.
- **Windows**: the session is not available there yet (milestone 6b); `auth login` refuses before
  it opens a browser. Do the checklist.

## Exit code 25 or 26: the Play Console changed

25 means the Console answered, or showed a form, in a shape droidless does not know: Google
changed a page, or a dialog droidless does not expect showed. 26 means a write was saved but did
not read back as sent. Either way, look at the step in the Console (the error names it, and its
fix is the checklist), finish it by hand if needed, and report it with the output of
`droidless live-check --web --app <package>` ([what it checks](console.md#live-check---web)).

- **The session's browser is signed in to several Google accounts.** droidless opens the Console
  as the first account of the browser (`/u/0/` in its addresses). When the Play account was signed
  in second, pages and reads find nothing they know, and end in 25 after their waits. Run
  `droidless auth logout`, then `droidless auth login` and sign in with the Play account alone.

## The secret store is closed

`DROIDLESS_NO_SECRET_STORE=1` tells droidless never to open a secret store. CI sets it on purpose
([CI](ci.md#no-secret-store-in-ci)), and droidless sets it for every tool it starts, so a Gradle
plugin that runs droidless cannot reach your secrets.

If you see it at your own terminal, the variable is set in your shell or by the program that
started droidless:

```bash
echo "$DROIDLESS_NO_SECRET_STORE"
unset DROIDLESS_NO_SECRET_STORE
```

Otherwise give the secret in its variable or its `_FILE` variable, as the error says
([how a secret is found](secrets.md#how-a-secret-is-found)).

## Behind a proxy

droidless uses no proxy: it ignores `HTTPS_PROXY` and the like, and talks to Google's hosts
directly ([network](security.md#network)). On a network that reaches the internet only through a
proxy, every call to Google fails to connect. Run droidless where it can reach Google's hosts
directly, such as a CI runner.

The tools droidless starts (Gradle, npm, cargo, Docker) read their own proxy settings, as they would
without droidless.

## Where the logs go

droidless writes no log file. Standard output holds the result (the JSON document under `--json`);
standard error holds everything else: progress, warnings, errors, and the output of the tools it
runs, such as Gradle.

`--verbose` adds each request and answer to standard error: the method, the URL, the status, the
headers and the JSON bodies, with tokens and other secrets hidden
([what `--verbose` shows](security.md#what---verbose-shows)). With a Play Console session it also
adds each command droidless sends the browser and how long the answer took, which shows where a
`the browser did not answer … in 60 s` error got stuck. To keep them, send standard error to
a file:

```bash
droidless store push --dry-run --verbose 2> droidless.log
```

Read the file before you share it. Secrets are hidden, but the app's names, your account's
addresses and Google's answers are not.

## Still stuck

[Open an issue](https://github.com/fmsouza/droidless/issues) with the command, the error line, the
exit code and `droidless --version`. Leave out keys, passphrases and tokens.
