# The secret store (`droidless secrets`)

droidless keeps your secrets (a service account key, an upload key, the Google session) in your
system's own secret store, or, where there is none, in an encrypted file. It never keeps them in
the repository or in a plain file of its own.

A job that sets `DROIDLESS_NO_SECRET_STORE=1` never opens the store: a command that would open it
fails instead. CI does not need the store: the commands that use Google's service account, `api`
and `auth status` among them, find it in an environment variable first ([how a secret is found](#how-a-secret-is-found),
[credentials.md](credentials.md)). The `secrets` commands below act on the store alone.

```sh
droidless secrets status                          # which store holds the secrets, and why
droidless secrets import DROIDLESS_UPLOAD_KEYSTORE --file upload.jks
droidless secrets list [--store ADAPTER]          # names, kinds and dates; never a value
droidless unlock                                  # asks the vault's passphrase once, per terminal
```

## Where the secrets are kept

| System | System store (`auto` uses it) | Page that says who can read it |
|---|---|---|
| macOS | `keychain`: the default keychain | [security.md](security.md#keychain) |
| Windows | `credential-manager`: the Credential Manager | [security.md](security.md#credential-manager) |
| Linux | `secret-service`: GNOME Keyring, KWallet or another Secret Service | [security.md](security.md#secret-service) |
| any | `vault`: an encrypted file of droidless's | [security.md](security.md#vault) |
| any | `helper`: a program you install, `droidless-credential-<name>` | [security.md](security.md#helper) |

`secrets.backend` in [`config.yml`](config.md) is `auto` unless you set it. With `auto`, the first
of these four rules that applies decides:

1. **A store is named.** If `secrets.backend` names one, that one. A system store of another
   system is an error.
2. **A store is remembered.** droidless writes `secrets-backend.json` in its state directory when
   the first entry goes into a store (and `secrets init` writes it for a new vault). From then on that
   store is used. If it is a system store that does not answer, droidless fails and says so. It does
   not switch.
3. **The vault has entries.** If the vault file holds entries, the vault.
4. **The system's store answers?** Then it. If it does not, the vault.

droidless never moves your secrets by itself, and it never switches to another store because the
first one stopped answering. `droidless secrets status` shows the choice and the rule behind it.
To change stores, run [`secrets migrate`](#commands).

## Commands

Every command accepts `--json`, `--yes` and `--no-input`. On the `secrets` commands that change
something, `--dry-run` shows what would change and changes nothing.

| Command | What it does | Example |
|---|---|---|
| `secrets status` | Which store holds the secrets and why; where it is; how many entries; whether the vault is locked; what the screen lock does; each unlock held. Asks nothing. | `droidless secrets status` |
| `secrets list [--store ADAPTER]` | Every entry's name, kind, creation date and fields, in the store in use or in the adapter `--store` names. Never a value, and no passphrase. | `droidless secrets list --json` |
| `secrets init` | Creates the vault and asks its passphrase twice (8 characters at least; it cannot be recovered). For a system store or a helper it only checks that the store answers. | `droidless secrets init` |
| `secrets passwd` | Changes the vault's passphrase. See [what it does and does not do](security.md#the-vault-file). | `droidless secrets passwd` |
| `secrets import NAME --file PATH` | Stores the file's content. `--kind`, `--expires YYYY-MM-DD` and `--field KEY=VALUE` (repeatable) record what it is. Asks before replacing an entry. Offers to delete the file; `--delete-file` does it. | `droidless secrets import DROIDLESS_UPLOAD_KEYSTORE --file upload.jks --delete-file` |
| `secrets export NAME --out PATH` | Writes the secret, in clear, to a new file (mode 0600). It never overwrites a file. Delete the copy when you are done. | `droidless secrets export DROIDLESS_SERVICE_ACCOUNT --out /tmp/key.json` |
| `secrets rm NAME [--store ADAPTER]` | Removes an entry, after asking (`--yes` skips the question). It cannot be recovered. `--store` removes it from that adapter instead of the store in use. | `droidless secrets rm OLD_PASSWORD` |
| `secrets migrate --to ADAPTER` | Copies every entry to another store, reads each copy back, then asks whether to remove the originals (`--yes` removes them without asking; under `--no-input` without `--yes` it exits 23). Records the new store as the one in use. Stops, before copying anything and in a dry run too, if the target already has an entry of the same name or holds less than an entry (the Credential Manager holds 64 KiB). | `droidless secrets migrate --to vault` |
| `unlock [--for 8h] [--idle 2h]` | Asks the vault's passphrase once and keeps the key for this terminal. See [Staying unlocked](#staying-unlocked). | `droidless unlock --for 2h` |
| `lock` | Ends every unlock held. | `droidless lock` |
| `session -- COMMAND` | Runs a command with the vault unlocked for it alone. | `droidless session -- ./release.sh` |

`import`, `export`, `rm` and `migrate` act on the store in use; `list --store` and `rm --store` act
on the adapter they name. `--developer ID` adds `@ID` to a name that has none (see [names](#kinds-and-names)).

`secrets migrate` can leave entries in a store that is not the one in use: the originals you chose
to keep, the ones whose removal failed, or the copies made before a copy failed. It names each of
them and the command that removes it from the store that holds it, such as
`droidless secrets rm NAME --store keychain`. A plain `droidless secrets rm NAME` would act on the
store in use instead.

### What `--json` prints

One document on stdout, keys sorted. A time inside `held` is seconds since the Unix epoch, and `granted` says whether this terminal may read that unlock; every
other time is RFC 3339.

| Command | Document |
|---|---|
| `secrets status` | `{"adapter", "available", "detail", "entries", "held": [{"storeId", "place", "until", "idleUntil", "lease", "granted"}], "location", "locked", "reason", "remembered", "screenLock"}` |
| `secrets list` | `{"entries": [{"created", "developer", "expires", "fields", "kind", "name"}]}` |
| `secrets init` | `{"adapter", "created", "dryRun", "location"}` |
| `secrets passwd` | `{"changed", "dryRun"}` |
| `secrets import` | `{"deletedFile", "dryRun", "kind", "name", "replaced"}` |
| `secrets export` | `{"dryRun", "name", "out"}` |
| `secrets rm` | `{"dryRun", "name", "removed"}` |
| `secrets migrate` | `{"copied", "dryRun", "from", "kept", "removed", "to"}` |
| `unlock` | `{"held": {"storeId", "place", "until", "idleUntil", "lease", "granted"}}`, or `{"held": null}` for a store the system unlocks |
| `lock` | `{"forgotten": <how many unlocks ended>}` |
| `session` | None: the command's own output is the output. |

`place` is `agent` or `kernel-keyring`.

### Exit codes

| Code | When |
|---|---|
| 0 | Done. |
| 10 | `config`: the store does not answer or refuses, `DROIDLESS_NO_SECRET_STORE=1` closes it, the passphrase is wrong, there is no vault, a file cannot be read or written, a helper fails, `config.yml` is not valid. |
| 23 | `input`: a question or a passphrase would be needed under `--no-input`, `DROIDLESS_NO_INPUT=1` or without a terminal. Pass `--yes` for a yes-or-no question; a passphrase cannot be assumed. |
| 64 | `usage`: a bad name, kind, date, duration or adapter, or an option droidless does not know. |
| 2 | `run`: `session` could not start its command, or the program could not be found. |

`session` exits with its command's own exit code (2 when the command ended without one, as when a
signal ended it). The [account commands](credentials.md#exit-codes) (`auth`, `cloud` and `api`)
answer a store failure with 20 (`account`), as every other failure of theirs.

## Kinds and names

An entry is a name, a kind and some notes kept beside the secret.

A name is `NAME`, or `NAME@<developer id>` for one developer account. `NAME` is upper-case letters,
digits and `.`, `_`, `-`, starts with an upper-case letter or a digit, and is 128 characters at
most. The developer ID is 1 to 32 digits. A secret is 1 byte to 1 MiB, and 64 KiB at most in the
Windows Credential Manager ([security.md](security.md#credential-manager)).

| Kind | What it holds | By name |
|---|---|---|
| `service-account` | A Google service account key (JSON), or a workload identity file. `import` checks that the file is one. | `DROIDLESS_SERVICE_ACCOUNT`, and `DROIDLESS_SERVICE_ACCOUNT@<developerId>` for one developer account |
| `upload-key` | An upload keystore. | `DROIDLESS_UPLOAD_KEYSTORE` |
| `google-session` | Not used: the Play Console session is droidless's own browser profile, made by [`droidless auth login`](credentials.md#the-play-console-session). `import` refuses it. | |
| `password` | A password. | any name with `PASSWORD` in it |
| `generic` | Anything else. | the rest |

`--kind` overrides the name. The `--developer` option, not the `developer` key of `config.yml`,
adds the account to a name in the `secrets` commands.

The entry `DROIDLESS_SERVICE_ACCOUNT@<developerId>` is the one [`auth service-account import`](credentials.md#importing-a-key-you-made-by-hand),
`create` and `cloud bootstrap` make for you, with the account's address, key ID and project kept
beside it as fields (`secrets list` shows them). `secrets import` of a `service-account` file
reads the same fields from the file and records them (`type` alone for a workload identity file),
over any `--field` of the same name; `revoke` needs them. Prefer `auth service-account import`
all the same: it also checks the key with Google.

## How a secret is found

A command that needs the secret `NAME` takes the first of these that exists:

1. The environment variable `NAME`, when it is not empty.
2. The file the variable `NAME_FILE` names.
3. The store in use. This step is skipped when `DROIDLESS_NO_SECRET_STORE=1`. Tools that droidless
   starts get that variable, so a build tool never reaches the store.

In the store, `NAME@<developer>` is tried first when a developer is given, then the bare `NAME`.
With no developer, the bare `NAME` wins, and the only other entry of that base name is used if
there is exactly one; if there are several, droidless asks you to pass `--developer` (a `usage`
error, exit 64).

CI sets `NAME` or `NAME_FILE` and never opens the store. The Google service account is the secret
looked up this way, as `DROIDLESS_SERVICE_ACCOUNT` (see [the order a credential is found in](credentials.md#the-order-a-credential-is-found-in));
the `secrets` commands do not look in the environment.

## Staying unlocked

The vault asks its passphrase when it opens an entry. Do not type it for every command:

```sh
droidless unlock            # asks once; the key is held for this terminal
droidless release …         # no passphrase
droidless lock              # forget it now
```

The system stores need no unlock from droidless: `unlock` tells you the system unlocks them, and
`lock` says the system locks them, not droidless; it still ends any unlock droidless holds and says how many.

| Setting | Default | Meaning |
|---|---|---|
| `unlock.duration` (`--for`) | 8h | How long the unlock lasts, counted from when you typed the passphrase. |
| `unlock.idle` (`--idle`) | 2h | How long it may go unused before it ends. Each use renews it. |
| `unlock.maximum` | 7d | No unlock lasts longer than this, whatever you ask. `--for` above it is an error. |
| `unlock.lockOnSleep` | true | The machine sleeping ends an unlock. |
| `unlock.lockOnScreenLock` | true | Locking the screen ends an unlock. macOS only, see [security.md](security.md#screen-lock). |

Times are written `90s`, `30m`, `8h` or `2d`. `--for` and `--idle` may not be more than `unlock.maximum`. The keys are in [config.md](config.md).

An unlock is held by a small background program, the agent, that `droidless unlock` starts. It
keeps the vault's key in memory, answers only you, and only the terminal you unlocked
([how it decides](security.md#holding-an-unlock)). It ends when nothing is held. Where the agent
cannot run, Linux holds the unlock in the kernel keyring instead, for an hour at most, with no idle time
([the limits](security.md#the-kernel-keyring)). `droidless unlock` says so when it does.

### One unlock for a script

```sh
droidless session -- ./release.sh
```

`session` asks the passphrase once, starts an agent for this command alone, and runs the command
with your own environment and streams. Every droidless command inside finds the unlock through
`DROIDLESS_SESSION`. The lease holds for `unlock.maximum` with no idle limit, and ends when the
command returns, so `unlock.duration` does not cut a long release short. A command that hangs keeps
the key until `unlock.maximum`, unless `droidless lock` ends it first. The lease also ends when the machine sleeps (`unlock.lockOnSleep`) and, on macOS, when the screen locks
(`unlock.lockOnScreenLock`): a release left running behind a locked screen fails at its next
droidless command. On Unix the command cannot write a core dump: it inherits droidless's limit of 0.
`session` does nothing special when the system's store or a helper is in use, when the vault does not exist yet, or when it runs
inside another `session` (`DROIDLESS_SESSION` is set): it just runs the command.

## Keeping the secrets in a credential helper

A helper is a program, `droidless-credential-<name>`, that keeps the secrets in a keyring, in `pass`
or anywhere else. It speaks the protocol of Docker's credential helpers. Set it up in
[`config.yml`](config.md):

```yaml
secrets:
  backend: helper
  helper: pass        # runs droidless-credential-pass
```

droidless finds the program in an absolute directory of `PATH` (on Windows, `droidless-credential-<name>.exe`). On Unix it refuses a
helper that anyone but you or root could change: the file, the link to it, and their directories
must be owned by you or root and not writable by the group or others. It runs the one it
resolved, so a link swapped later redirects nothing. A helper gets a small environment (`HOME`, `PATH`, `LANG`, `LC_*`, `XDG_*`, the session bus,
the display, `GNUPGHOME`, `GPG_TTY`, `PASSWORD_STORE_*`, `TMPDIR`, `TERM`, `TZ`, `USER` and
`LOGNAME`), never droidless's secrets, and has 120 seconds to answer. The helper sees every secret ([security.md](security.md#helper)).

### Writing a credential helper

The program is run once per operation with the verb as its only argument, the request on stdin
and the answer on stdout. Exit 0 for success. A credential is named by its `ServerURL`,
`droidless:<NAME>`; other `ServerURL`s are not droidless's and are ignored.

| Verb | stdin | stdout |
|---|---|---|
| `store` | `{"ServerURL": "droidless:NAME", "Username": "<description>", "Secret": "b64:<base64>"}` | nothing |
| `get` | `droidless:NAME` | `{"Username": "<description>", "Secret": "b64:<base64>"}` |
| `erase` | `droidless:NAME` | nothing |
| `list` | nothing | `{"droidless:NAME": "<description>", …}` |

- `Username` is a text droidless writes (compact JSON). Keep it as it is and return it as you got it.
- The value is `b64:` and the standard base64 of the secret. It is never an argument or a variable.
- When `get` finds nothing, print `credentials not found in native keychain` and exit 1.
  Any other failure exits with another non-zero status. droidless never quotes what a helper prints.
- `droidless` serialises the writers with a lock; a helper does not need to.

## The vault file

The vault is `<data>/vault/secrets.vault` (with a `lock` file beside it): on Linux
`~/.local/share/droidless/vault/`, and `%LOCALAPPDATA%\droidless\vault\` on Windows; macOS uses the
same XDG places as Linux. `XDG_DATA_HOME` moves it. It is one JSON file, readable as text: the
header and each entry's name, kind, dates and fields are in clear, and each secret is sealed with
AES-256-GCM under a random key that your passphrase wraps with scrypt. `droidless secrets list` needs no passphrase for that reason.

The directory, the file and the lock must be yours alone (mode 0700 and 0600) and not a symlink,
or droidless refuses to open them.

**An older droidless** (one that writes an earlier format) reads what it understands and keeps
what it does not:

- A file whose `minimumReaderVersion` is above the one it writes is not written to. It says
  `the secret store is format version N; this droidless writes version 1`, with the fix `upgrade droidless`. Reading still works.
- An entry written in a newer entry format is listed, but not opened: `the entry NAME was written by a newer droidless`.
- Keys it does not know, in the file, in the key derivation and in an entry, are written back
  unchanged.

A vault that was altered is refused entry by entry: `the entry NAME was altered and is not used`;
remove such an entry with `secrets rm NAME`. A wrong passphrase and an altered header are
the same error.

## The rescue file

When a command makes a secret that Google shows once, and the store then refuses it, the secret
is not lost. `cloud bootstrap` and `auth service-account create` write the new key to a new private
file, `droidless-rescued-<NAME>-<8 hex digits>`, in the runtime directory when the system has one,
otherwise in `<data>/rescued/`, and the error names the file and the command that stores it:

```text
[account] the Keychain refused …; the secret was saved to /run/user/1000/droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@5166846112789481355-1a2b3c4d — run droidless secrets import DROIDLESS_SERVICE_ACCOUNT@5166846112789481355 --file /run/user/1000/droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@5166846112789481355-1a2b3c4d --kind service-account before you log out or restart: that directory is emptied then
```

The last sentence is there when the file is in the runtime directory (not on Windows), which the
system empties when you log out or restart. Under `<data>/rescued/` it stays. The file holds the
key in clear. Store it with `droidless auth service-account import --file <the file> --developer
<id>` (which also checks it with Google), or with the `secrets import` command the error gives;
both keep the account's details, which `revoke` needs. Then delete the file. If even saving fails, the error says
the secret is lost, and you make a new one. The `secrets` commands do not use the rescue file.
