# Uninstall droidless

Removing the program and removing what it kept are two steps. The installers own only the program
and its licences. Your secrets, the vault, a downloaded SDK, the config and the cache stay until you
remove them.

Do the second step first if you want it: it needs the program.

## What droidless keeps

| What | Where | How to remove it |
|---|---|---|
| Secrets in the system store | Keychain, Credential Manager or Secret Service | `droidless secrets list`, then `droidless secrets rm <name>` for each |
| The vault | `~/.local/share/droidless/vault/`; `%LOCALAPPDATA%\droidless\vault\` on Windows | `droidless secrets list --store vault`, then `secrets rm <name> --store vault`; or delete the directory. See [the vault file](secrets.md#the-vault-file). |
| The Play Console session | `~/.local/share/droidless/console-profile/` and `console-session.json` beside it | `droidless auth logout`. See [the Play Console session](security.md#the-play-console-session). |
| A downloaded SDK | `~/.local/share/droidless/sdk` unless you gave `--sdk` | Delete it |
| The config | `~/.config/droidless`; `%APPDATA%\droidless` on Windows | Delete it |
| The state | `~/.local/state/droidless`; `%LOCALAPPDATA%\droidless` on Windows | Delete it. On Windows that directory also holds the vault, a downloaded SDK and the cache: deleting it deletes them too. |
| The cache, and Docker's images, volumes and SDK pack | `~/.cache/droidless`; `%LOCALAPPDATA%\droidless\cache` on Windows | `droidless clean --all`, with Docker running: without it, the images and volumes are left. See [clean](build.md#clean). |
| A project's build directory | `.droidless/build/` in each project | `droidless clean` in the project |

`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` move the Linux and macOS
places ([config](config.md)). End any unlock first with `droidless lock`.

A secret removed from the store is gone: `secrets rm` asks first, and it cannot be undone. A
service account key stays valid at Google until you delete it there
([revoking the key](credentials.md#revoking-the-key)).

## Linux and macOS

`install.sh` has no uninstall mode. Remove the three paths it owns. For the default prefix:

```bash
rm ~/.local/bin/droidless
rm ~/.local/share/droidless/VERSION
rm -r ~/.local/share/droidless/licenses
```

Do not remove `~/.local/share/droidless/` itself while you want the vault or the SDK in it. With
another prefix, replace `~/.local` with it. Then take `<prefix>/bin` out of your profile's `PATH`
line if you added it.

## Windows

```powershell
$env:DROIDLESS_UNINSTALL = 1; irm https://github.com/fmsouza/droidless/releases/latest/download/install.ps1 | iex
Remove-Item Env:DROIDLESS_UNINSTALL
```

The second line clears the variable, even when the first failed, so a later install in the same
terminal installs. On Windows
PowerShell 5.1, run the TLS 1.2 line from [the install page](install.md#windows) first.

A copy of the script you kept works too. Windows's default execution policy stops a script file
that is run directly, and a downloaded copy carries the Mark of the Web, so run it as:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall
```

For a custom prefix, set `DROIDLESS_PREFIX` or pass `-Prefix`. It refuses an elevated terminal, as
the install does.

`-Uninstall` removes only what it owns:

- `<prefix>\bin\droidless.exe`, `<prefix>\share\droidless\VERSION` and
  `<prefix>\share\droidless\licenses\`;
- then each of `share\droidless`, `share`, `bin` and the prefix, only if it is left empty, so a
  custom prefix that holds your other files keeps them;
- the entry for `<prefix>\bin` in your user `Path`, and in the current session.

It then tells you that droidless's own data, in `%LOCALAPPDATA%\droidless` and
`%APPDATA%\droidless`, was kept. If `droidless.exe` is running, it stops and asks you to end it
first, and removes nothing.

## Built from source

`cargo uninstall droidless-cli` removes a copy made with `cargo install`.
