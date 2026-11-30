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
| `developer` | none | Your developer account ID, 1 to 32 digits, from the Play Console. The `--developer` option wins over it. The `secrets` commands use the option only. |
| `secrets.backend` | `auto` | Where the secrets are kept: `auto`, `keychain`, `credential-manager`, `secret-service`, `vault` or `helper`. A system store that is not this system's is refused. See [how `auto` chooses](secrets.md#where-the-secrets-are-kept). |
| `secrets.helper` | none | The name of the credential helper: the program `droidless-credential-<name>`. Lower-case letters, digits, `.`, `_` and `-`. Required when `secrets.backend` is `helper`. |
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

## Environment variables

| Variable | Effect |
|---|---|
| `DROIDLESS_NO_INPUT` | `1` or `true`: never ask; the same as `--no-input`. `0`, `false` or empty: ask. Anything else is an error. |
| `DROIDLESS_NO_SECRET_STORE` | `1`: never open a secret store; a secret comes from the environment or a `_FILE` variable. droidless sets it for the tools it starts. |
| `DROIDLESS_SESSION` | The lease of a [`droidless session`](secrets.md#one-unlock-for-a-script). Set by `session`; do not set it yourself. |
| `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_RUNTIME_DIR` | Move the directories, when absolute. On macOS the runtime directory is `$TMPDIR` without `XDG_RUNTIME_DIR`. |
| `HOME` (Linux, macOS), `APPDATA` and `LOCALAPPDATA` (Windows) | Where the defaults start. They must be set, and absolute. |
