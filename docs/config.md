# The user config (`config.yml`)

`config.yml` holds what is yours alone: which store keeps your secrets, how long an unlock lasts and
your developer account. It is not part of a project, and nothing in it is a secret.

It is at `<config>/config.yml`:

| System | `<config>` |
|---|---|
| Linux and macOS | `$XDG_CONFIG_HOME/droidless` when that is an absolute path, else `~/.config/droidless` |
| Windows | `%APPDATA%\droidless` |

There need not be a file: without one, every key has its default. A key that is not listed here, a
value of the wrong type or a file that is not valid UTF-8 is refused with a `[config]` error that
names the file (exit 10).

```yaml
developer: "5166846112789481355"
secrets:
  backend: auto
sdk:
  path: /opt/android-sdk
jdk:
  path: /usr/lib/jvm/java-17
unlock:
  duration: 8h
  idle: 2h
  maximum: 7d
  lockOnSleep: true
  lockOnScreenLock: true
```

## Keys

| Key | Default | Meaning |
|---|---|---|
| `developer` | none | Your developer account ID, 1 to 32 digits, from the Play Console. The `--developer` option wins over it, and then the `developer` key of the project's `droidless.yml` (see [below](#what-droidlessyml-gives-the-commands)). `auth`, `cloud` and `api` use it when the option is absent; the `secrets` commands use the option only. Set it with [`developer use`](credentials.md#one-service-account-per-developer-account). |
| `secrets.backend` | `auto` | Where the secrets are kept: `auto`, `keychain`, `credential-manager`, `secret-service`, `vault` or `helper`. A system store that is not this system's is refused. See [how `auto` chooses](secrets.md#where-the-secrets-are-kept). |
| `secrets.helper` | none | The name of the credential helper: the program `droidless-credential-<name>`. Lower-case letters, digits, `.`, `_` and `-`. Required when `secrets.backend` is `helper`. |
| `sdk.path` | none | The Android SDK to build with, instead of the one droidless keeps in its cache. An absolute path; a relative one is a `[config]` error (exit 10). `--sdk` wins over it. Set it with `droidless setup --sdk <path>`. |
| `jdk.path` | none | The JDK to build and sign with, instead of the one on the path. An absolute path, as `sdk.path`. `--jdk` wins over it. Set it with `droidless setup --jdk <path>`. |
| `unlock.duration` | `8h` | How long an unlock lasts from when you typed the passphrase. Not more than `unlock.maximum`. |
| `unlock.idle` | `2h` | How long an unlock may go unused before it ends. |
| `unlock.maximum` | `7d` | The longest any unlock lasts, whatever `--for` says. At most `7d`. |
| `unlock.lockOnSleep` | `true` | Whether the machine sleeping ends an unlock. |
| `unlock.lockOnScreenLock` | `true` | Whether locking the screen ends an unlock. It has an effect on macOS only; see [Screen lock](security.md#screen-lock). |

A duration is a whole number and a unit, `s`, `m`, `h` or `d` (`90s`, `30m`, `8h`, `2d`); a number
without a unit is seconds. It is more than zero. `droidless unlock --for` and `--idle` take the same
form and replace `unlock.duration` and `unlock.idle` for that unlock.

The choice of store is remembered, once something is stored, in `secrets-backend.json` in the
state directory (`$XDG_STATE_HOME/droidless`, else `~/.local/state/droidless`, and
`%LOCALAPPDATA%\droidless` on Windows). `secrets.backend` overrides it.

## What `droidless.yml` gives the commands

`droidless.yml` is the project's file, next to `play/`. These keys are read by the commands of
[releases](release.md) and [provision](provision.md); a key that is not listed in its own section
is refused.

| Key | Read by | Meaning |
|---|---|---|
| `package` | every command with `--app` | The app's package name. `--app` wins. |
| `developer` | every command that picks a credential | The developer account ID. Order: `--developer`, then this key, then `developer` of `config.yml`. The project's file is nearer than your default, and it chooses the credential. A `droidless.yml` that cannot be read is a `[config]` error (exit 10) for these commands; `auth status` shows it on its `developer` line and goes on. |
| `build` | [`next-build`](release.md#version-codes) | `next`, `dated` or an integer from 1 to 2100000000. Default `next`. |
| `release.track` | `upload`, `release create` | The track when `--track` is absent. Default `internal`. |
| `release.status` | `upload`, `release create`, `promote`, `submit` | `draft`, `inProgress`, `halted` or `completed`. `--status` wins. |
| `release.userFraction` | the same | The rollout fraction, above 0 and below 1. Not read when `--status` is given. |
| `testing.internal.testers`, `testing.internal.groups` | `provision` | The internal track's email lists (a manual step) and Google Groups. |
| `testing.closed[].track`, `testing.closed[].groups` | `provision` | A closed track and its Google Groups. |
| `signing.uploadKey` | `provision` | The name of the secret-store entry that holds the upload key. Default `DROIDLESS_UPLOAD_KEYSTORE`. |

## Environment variables

| Variable | Effect |
|---|---|
| `DROIDLESS_NO_INPUT` | `1` or `true`: never ask; the same as `--no-input`. `0`, `false` or empty: ask. Anything else is an error. |
| `DROIDLESS_NO_SECRET_STORE` | `1`: never open a secret store; a secret comes from the environment or a `_FILE` variable. droidless sets it for the tools it starts. |
| `DROIDLESS_SERVICE_ACCOUNT` | The JSON of a service account key, or of a workload identity file. The first credential the API calls use. It is a secret: prefer the `_FILE` form. See [credentials.md](credentials.md#the-order-a-credential-is-found-in). |
| `DROIDLESS_SERVICE_ACCOUNT_FILE` | The path of a file that holds it. Second in the order. |
| `DROIDLESS_WIF_PROVIDER` | GitHub Actions workload identity: the provider's full name, `projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<id>`. Used when neither variable above is set. Not a secret. |
| `DROIDLESS_WIF_SERVICE_ACCOUNT` | The email of the service account the GitHub job acts as. Required with `DROIDLESS_WIF_PROVIDER`. Not a secret. |
| `DROIDLESS_GCLOUD_ACCESS_TOKEN` | An access token of your own Google Cloud login, for `cloud bootstrap` and the Cloud side of `auth service-account create` and `revoke`. It wins over any login file. See [your Cloud login](cloud.md#your-cloud-login). |
| `GOOGLE_APPLICATION_CREDENTIALS` | The Google credential file to use for your Cloud login. droidless reads it for your Cloud login only (`cloud bootstrap`, `auth service-account create` and `revoke`), never for `api`. |
| `CLOUDSDK_CONFIG` | Where `gcloud` keeps its files; `cloud bootstrap`, `auth service-account create` and `revoke` look there for `application_default_credentials.json` when `GOOGLE_APPLICATION_CREDENTIALS` is not set (or names no file). |
| `DROIDLESS_SESSION` | The lease of a [`droidless session`](secrets.md#one-unlock-for-a-script). Set by `session`; do not set it yourself. |
| `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `XDG_RUNTIME_DIR` | Move the directories, when absolute. On macOS the runtime directory is `$TMPDIR` without `XDG_RUNTIME_DIR`. |
| `HOME` (Linux, macOS), `APPDATA` and `LOCALAPPDATA` (Windows) | Where the defaults start. They must be set, and absolute. |
