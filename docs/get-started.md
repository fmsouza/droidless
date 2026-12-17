# Get started

This page takes you from nothing to a first command against your Play developer account. It takes
about fifteen minutes, most of them in Google's consoles.

You need a Google Play developer account, and the rights to invite users to it.

## 1. Install droidless

```bash
curl -fsSL https://github.com/fmsouza/droidless/releases/latest/download/install.sh | sh   # Linux, macOS
irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex       # Windows
droidless --version
```

[Install](install.md) also has the options, how to check a download, and what to do when
`droidless` is not found.

## 2. Choose your developer account

Your developer ID is the number in your Play Console URL, after `/developers/`. Make it the
default, so you need not pass `--developer` to every command:

```bash
droidless developer use 5166846112789481355
```

```text
The developer is now 5166846112789481355.
```

## 3. Give droidless a service account

droidless calls Google Play's API as a service account: an identity of a Google Cloud project,
which you invite to your Play Console. [The account](account.md) explains how the pieces fit.

Choose the way that matches what you have.

### With a Google Cloud login

If `gcloud` is installed and logged in (`gcloud auth application-default login`), droidless makes
the project, the APIs, the service account and its key for you. See the plan first:

```bash
droidless cloud bootstrap --project-id my-project --dry-run
droidless cloud bootstrap --project-id my-project
```

It asks once before it changes anything, then keeps the key in your system's secret store. Run it
again after a failure: it does only what is missing. `droidless auth service-account create
--project-id my-project` does the same, but always makes a new key. See
[the Cloud bootstrap](cloud.md) for the other logins droidless accepts.

### Without a Google Cloud login

Do the Cloud steps by hand in the Cloud console: make a project, switch on five APIs, make a
service account and download its JSON key. [By hand, in the Cloud console](cloud.md#by-hand-in-the-cloud-console)
lists each page. Then store the key:

```bash
droidless auth service-account import --file key.json --delete-file
```

droidless checks the key with Google before it stores it, and `--delete-file` removes the
downloaded file once the key is safe.

### Then invite it to the Play Console

Both ways end here. Google has no API for this step: do it by hand, or with a
[Play Console session](#signing-in-to-the-play-console). In the Play Console,
open Users and permissions, invite the service account's address
(`droidless@my-project.iam.gserviceaccount.com`), and give it the apps and permissions your
commands need. [The Play invitation](cloud.md#the-play-invitation) has the checklist and which
permission each command needs.

A new grant can take a while to reach the API.

### Signing in to the Play Console

`droidless auth login` signs you in to the Play Console in a browser of yours, for the steps only
the Console's web pages offer: creating the app, the App content declarations, email lists of
testers, the Publishing overview. It is opt-in, and it carries a risk to your developer account
that you should read first: [the Play Console steps](console.md). With a session and `--app`,
`cloud bootstrap` and `users invite --service-account` send the invitation above for you. Every
other command needs the service account as well.

## 4. A first command

```bash
droidless auth status
droidless apps list
```

`auth status` says which credential droidless will use, without sending anything. `apps list`
asks Google for the apps the service account can see:

```text
com.example.app  Example
```

If it prints `No apps found.`, the invitation has not reached the API yet, or it gave no app. If
it fails, see [troubleshooting](troubleshooting.md).

## Where next

- [The listing as files](listing.md): pull your store listing into `play/`, edit it, push it.
- [Build, check and run](build.md): build, sign and upload a bundle with one command.
- [Releases](release.md): tracks, rollouts and submitting to production.
- [Automate](automate.md): `--json`, `--no-input`, exit codes and scripts.
- [CI](ci.md): droidless in GitHub Actions, with no key at all.
- [Security](security.md): where your secrets are kept, and what protects them.
- [All the pages](README.md).
