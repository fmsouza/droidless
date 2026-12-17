# Security

What droidless protects, from whom, and where it stops. For how to use the store, see
[secrets.md](secrets.md).

## Who droidless defends against

droidless defends your secrets against:

- **Another user of the machine.** Its files and its agent's socket are yours alone.
- **A program outside your terminal, while an unlock is held.** The running agent answers only your
  user, and gives the key only to the terminal that unlocked.
- **Build tools droidless starts, by accident.** They get no secret in their environment, and a
  droidless they run finds the store closed. That is a guard, not a boundary: a tool runs as you
  (see below).
- **A stolen copy of a file** (the vault, a backup, a rescue file you forgot) when it is the vault:
  it is sealed under your passphrase.
- **The usual leaks:** a secret on a command line, in the environment of a child, in a log, in a
  `--json` document, in an error message, in a core dump or in swap.

droidless does **not** defend against:

- **root**, or the administrator, who can read any process and any file.
- **A program that runs as you**, malware or a tool you do not trust. It can do what you can do, now
  and later: it can change what droidless reads next (its config, your `PATH`, or the agent's
  socket before an agent starts, so that your next `droidless unlock` gives the key to it). A tool
  you do not trust must not run as you. The adapters below say what each store gives such a
  program.
- **A weak passphrase** on the vault. An attacker with a copy of the file guesses offline.
- **Someone who can write the vault file.** See [the vault file](#the-vault-file).
- **A secret you export, or leave in a file you import from.** Both are in clear. Delete them.

## The stores

### `keychain`

macOS. One generic password per entry, in the default keychain, under the service `droidless`;
other programs' items are never touched. The secrets are open to the programs that macOS lets in
while you are logged in. droidless is not signed with a Developer ID yet, so macOS asks again
after each upgrade, until releases carry one.

### `credential-manager`

Windows. One generic credential per entry, named `droidless:<entry>`, in your logon's Credential
Manager. Every program of your logon session can read it. A credential holds 2560 bytes at most, so a value over 1 KiB is split into
pieces named `droidless:<entry>#<generation>.<n>`, written before the credential that points to
them, so a reader sees the old value or the new one. A write that is interrupted can leave pieces
that hold clear bytes of the new value. They stay until the next `import` or `rm` of that name;
`droidless secrets status` counts them.

A value is 64 KiB at most here. Every credential of your logon, every program's, shares a room that
Windows does not document; once it is full, Windows refuses each new credential and droidless says
the Credential Manager is full. Keep a larger secret in the vault.

### `secret-service`

Linux. The default collection of GNOME Keyring, KWallet or another Secret Service, one item per
entry. Every program on your session bus can ask for it while the keyring is unlocked. The
secrets cross the bus in a `plain` session, that is, not encrypted on the bus, which is only a
local socket. droidless uses only a bus that is a Unix socket (`unix:path=` or `unix:abstract=`), never
a TCP address. An item's label carries the entry's name and its description.

### `vault`

Any system. [The vault file](#the-vault-file) is closed until its passphrase is given. After that
the key is in the agent, the memory of one droidless command, or the kernel keyring, as
[below](#holding-an-unlock). On Windows the vault's directory and the runtime directory rely on
the access list the user profile gives them. droidless sets no ACL of its own and only refuses a
reparse point (a symlink or a junction).

### `helper`

Any system. A program you install, `droidless-credential-<name>`, keeps the secrets. The helper
sees every secret, and so does whatever it talks to; droidless only checks that others cannot
change the program, and gives it a small environment ([secrets.md](secrets.md#keeping-the-secrets-in-a-credential-helper)).
The helper's own store has its own rules.

## The vault file

The vault is one JSON file. Everything about an entry except its value is in clear: the name, the kind,
the dates, the fields and the size. Each value is sealed with AES-256-GCM under a random 32-byte
data key. The data key is wrapped under the passphrase: scrypt (`N` = 2^17, `r` = 8, `p` = 1,
about 128 MiB of memory) and AES-256-GCM, with the header as associated data. droidless refuses
parameters outside a fixed range, so a file cannot ask it for gigabytes. A passphrase has 8
characters at least; a longer one is a better defence.

What the seal authenticates: an entry's value is bound to the vault's ID, the entry's format, its
name and its description, so an entry cannot be moved to another name or have its kind or dates
changed. A wrong passphrase and an altered header are one error, so the file does not tell which.

What it does **not** authenticate, for someone who can write the file:

- **Rollback.** They can put back an older copy of one entry, or of the whole file, and droidless
  cannot tell. They can also delete an entry, or add back one they copied. Nothing orders the
  entries or counts the writes.
- **`passwd` does not rotate the data key.** It wraps the same key under the new passphrase, with a
  new salt. A copy of the file made before `passwd` still opens with the old passphrase. If the
  passphrase leaked, changing it protects nothing already copied: create a new vault with
  `secrets init` in another place, import the secrets again and rotate the secrets themselves.
- **The format version.** `version` and `minimumReaderVersion` are not under the seal. Someone who can write the
  file can raise the second to stop an older droidless from writing, or lower it.

The directory, the file and the lock must be owned by you and closed to others (0700 and 0600), and not
be symlinks, or droidless refuses to open them. Writes are atomic and under a lock.

## Holding an unlock

`droidless unlock` asks the passphrase and gives the vault's data key to the agent, a background
program that holds it in memory. The agent starts with an empty environment, writes no log, and
serves the one user it belongs to.

### Who may ask the agent

Two checks, on every request, on the connection itself:

1. **The user.** The kernel says who is at the other end of the socket. Another user is refused,
   and nothing is looked at.
2. **The terminal.** The key is granted to the terminal that unlocked: the leader of the caller's
   session and the time that leader started. A process of another terminal, or of no terminal, is
   not granted. Only a command that knows the vault's key can join an unlock from another terminal.

The caller is pinned: on Linux by a pidfd (the kernel must be 6.5 or later; where it is not, no
agent runs), on macOS by the audit token, checked again on each use. A process that exits and whose
number is reused is not the caller. On Windows the agent is a named pipe,
`\\.\pipe\droidless-agent-<SID>`, whose security descriptor admits your user alone, and a grant
covers the whole logon session.

Where the socket is, it is in a directory only you can enter (0700): `$XDG_RUNTIME_DIR/droidless-agent`
on Linux, else `/run/user/<uid>/droidless-agent` when that directory exists, else `/tmp/droidless-agent-<uid>`. On macOS the
agent's runtime directory sits under `$TMPDIR`, which is per user, in a private 0700
subdirectory (without `$TMPDIR`, it is `/tmp/droidless-agent-<uid>`). A runtime directory that is
not yours, or that others can enter (`/tmp` itself, say), is shared, not private: the agent's directory
is then `<runtime>/droidless-agent-<uid>`, so two users of one machine do not meet at one name. A lease (a `session`) has a socket of its own beside it. The variable that names it,
`DROIDLESS_SESSION`, is no credential: the agent checks who connects.

What this does not stop: **another program of yours, in the same terminal, can ask the agent.**
Your shell's other jobs, an editor's terminal, a script you run there are all in the terminal. Run
untrusted code in another terminal, or use `droidless session` for a script.

Nor do the checks reach a program of yours, in any terminal, that runs while no agent does: the
socket's directory is yours, so it can bind the socket itself, and your next `droidless unlock`
gives the key to it. The checks hold while the real agent runs; they are not a defence against a
program that runs as you (see [who droidless defends against](#who-droidless-defends-against)).

### Build tools

A tool droidless starts (a build, a signer) is run, on Unix, in a new session of its own, with no controlling
terminal, so it is not the terminal that was granted. Its environment has no `DROIDLESS_*` variable
and no Google or CI credential, and has `DROIDLESS_NO_SECRET_STORE=1`, so that a droidless it
starts finds no store and holds nothing ("build tools hold nothing"). A timeout ends it and everything it
started.

`DROIDLESS_NO_SECRET_STORE` is a guard against accident, such as a tool that simply calls
`droidless`, not a boundary: the tool runs as you, and can unset the variable.

On Linux the tool also gets a new, empty session keyring, so it cannot read an unlock held in the
kernel keyring. droidless ignores `ENOSYS` and `EPERM` from the call that makes that keyring. That
matters in containers: inside a container whose seccomp profile blocks `keyctl`, as Docker's
default one does, the call fails, the tool starts anyway, and a child may share the session keyring
of its parent. Where that matters, do not use the kernel keyring in the container (use `session`,
or the secrets from the environment).

### How long it lasts

- **The clock.** An unlock ends at the earliest of `unlock.duration` after you typed the
  passphrase, `unlock.maximum` after it, and `unlock.idle` without use. Using the key renews the idle time.
- **Sleep.** The agent compares the wall clock with the time the machine has been awake. If the
  wall clock ran 30 seconds ahead, the machine slept, and `unlock.lockOnSleep` drops every key.
- **A wall clock set back lengthens a hold.** An unlock ends at a wall-clock time, so setting the
  clock back by an hour keeps it for an hour more. Setting it forward ends it early.
- **A `session` lease** holds for `unlock.maximum` with no idle limit, and ends when the command
  returns. `unlock.duration` is for a person at a terminal; a script is not cut by it mid-run.
  It also ends on sleep and, on macOS, on screen lock, as any unlock does: a release left running
  while the machine sleeps or behind a locked screen fails at its next droidless command.
- **`droidless lock`** ends every unlock at once, and the agent exits when it holds nothing.
  `droidless secrets passwd` also drops the unlocks, though they would still open the vault,
  since the data key stays the same.

### Screen lock

droidless detects the screen lock on **macOS only**, and `unlock.lockOnScreenLock` does nothing
elsewhere (`droidless secrets status` says `no effect on this system`). On Linux, call
`droidless lock` from your screen locker, before it runs:

```sh
# X11, with xss-lock: lock the unlocks, then the screen
xss-lock -- sh -c 'droidless lock; exec i3lock'
```

Any locker that can run a command first works the same way, such as a `loginctl lock-session`
handler or a systemd user unit that `logind` triggers on lock. On Windows there is no hook; use a short `unlock.duration`.

### The kernel keyring

Where the agent cannot run on Linux (the kernel is older than 6.5, or its directory cannot be made),
`droidless unlock` holds the key in the kernel's session keyring and says so. It is weaker:

- every process of your login session can read it, not only your terminal;
- it ends after an hour at most, whatever you asked;
- it has no idle time.

droidless goes through `linux-keyutils` to reach it, and probes it before trusting it.
On macOS and Windows there is no such fallback: without an agent, `unlock` fails and each command asks the passphrase.

## What is read from a bundle

[`upload`](release.md#upload) and [`release submit`](release.md#release-submit) read the `.aab` you
give them, and a bundle is a file from your build, not something droidless trusts. droidless
reads it as data and **executes nothing from it**: no Java, no `bundletool`, no code from the
file.

- It reads the ZIP's central directory itself, and inflates entries through `flate2`. Reading is
  bounded: the central directory at most 64 MiB and 100 000 entries, an entry at most 16 MiB, a
  library's headers at most 64 KiB. Inflating stops at the size the entry declares, and an entry
  whose size or checksum differs is refused.
- It decodes the manifest (a protocol buffer) by hand: the package, version code, SDK levels,
  `debuggable` and the permissions.
- It reads `BundleConfig.pb` for the native library alignment, and the program headers of the
  `.so` files under `lib/arm64-v8a/` and `lib/x86_64/` for the 16 KB rule.
- It reads the first certificate of the signature block under `META-INF/` (a walk of the DER, no
  cryptography) to show its SHA-256. It does not verify the signature.

A file that is truncated, crafted or just wrong is a `[check]` error (exit 13) that names the path
and what was wrong. It is never a crash and never more memory than the bounds above. The text of a
bundle reaches the terminal only through the output layer, which cleans control characters.

## What droidless runs, and the upload key

[`prepare`](build.md#prepare), [`build`](build.md#build), [`sign`](signing.md#sign) and
[`signing`](signing.md) start these programs: the project's own `gradlew`, `jarsigner`, `keytool` and,
for [`setup --download`](setup.md#--download), Google's `sdkmanager`; and, by the project's type,
`git`, `npm` (or `corepack`), `expo`, Tauri's command line, `cargo` and `cargo ndk`, and the
project's own `prepare.run` commands, run with `sh -c`; with [`--docker`](docker.md), `docker`, which
starts them in containers ([below](#docker)). Each is started by path, through
`ProcessRunner`, in the environment [described above](#build-tools). droidless trusts none of
them with a secret it can avoid giving.

- **The keystore is a file for a moment.** `jarsigner` and `keytool` read a keystore by path, so
  `sign`, `export`, `create`, `import` and `enroll` write it to a file of mode 0600 in a private directory:
  the runtime directory when it is private, else `<state>/sign/` (0700), which droidless refuses
  when it is a symlink, another user's or open to others. The file is named
  `droidless-sign-<pid>-<random>.p12`. It is removed when the command ends in any way, when droidless
  gets `SIGINT`, `SIGTERM` or `SIGHUP` (or a Windows console control event), and, after `SIGKILL` or
  a power loss, by a sweep that removes such files whose process is no longer alive. The commands
  that write a keystore file sweep before they write it: `sign` (and `run` when it signs),
  `signing upload-key create`, `import` and `export`, and `signing enroll` when it sends the
  stored key's certificate; `sign`, `create` and `import` sweep under `--dry-run` too. `clean`
  sweeps last, after it removes the build directory, and not under `--dry-run`. `signing
  upload-key show` and `signing rotate` write no keystore and do not sweep. A program that runs as
  you can read the file while it exists, as it can read anything of yours (see [who droidless does
  not defend against](#who-droidless-defends-against)); the window is the length of one
  `jarsigner` run.
- **Passwords go by the environment, never by argument.** Each password is handed to the one child
  that needs it as `-storepass:env NAME`, with `NAME` set in that child's environment alone, and
  never in droidless's own. A process list shows the name of a variable, not its value; on
  Windows too, because the value is in the environment block that `CreateProcessW` takes, which
  other users cannot read.
- **A failed tool's output is withheld when it could show a password.** When `keytool` or
  `jarsigner` fails, the error quotes its last lines, unless a password it was given appears in
  them, or is shorter than 16 characters and so could be a word of them (`password`, a directory
  name). Then the error names only the tool and its exit status. A password replaced by a
  placeholder would still be stated by the words around it, and CI logs can be public.
- **Gradle never gets the key.** The build runs with the project's signing switched off, and with
  the upload key's names (and their `_FILE` twins) scrubbed from its environment, beside every
  `DROIDLESS_*` variable. So does every other tool a prepare or a build runs, and every question
  `prepare`, `build` and `setup` ask besides: `git`, and each tool asked for its version
  (`cargo ndk --version` may run a cargo alias of the project). `apksigner` is not used.
- **The upload key is yours, in the store.** The keystore and its password are two entries
  ([where](signing.md#where-the-upload-key-lives)). `signing upload-key show` never opens them.
  `export` writes the certificate only.
- **Licences are accepted only by you.** droidless never records an acceptance itself (`sdkmanager`
  does, after your answer) and never answers a licence for you. `--yes` does not, and `--accept-licenses`
  is your word on the command line. See [the licence](setup.md#the-licence-is-yours-to-accept).
  droidless's own CI accepts none: its build of the sample runs only when the owner of the
  repository sets a variable to say they accept the licences of the runner's SDK.
- **Downloads are checked.** The command-line tools come from `dl.google.com`, a host that never
  gets a token, and are compared with a pinned SHA-256 before anything is unpacked; the unpacking
  refuses an entry that would leave its directory or is a symlink.
- **A prepare or a build tool gets no secret from droidless.** [`env:` and
  `prepare.run`](overlays.md#env-and-preparerun) are the project's, run with no upload key, no
  `DROIDLESS_*` variable and no Google credential, and `env:` refuses a name that looks like a secret
  (`TOKEN`, `KEY`, `PASSWORD`, `AUTH` and the rest of its list) and the names droidless sets itself.
  Values are never printed. Natively, a tool still inherits the rest of **your** shell's environment,
  as Gradle always has, so an `EXPO_TOKEN` or a `SENTRY_AUTH_TOKEN` you exported reaches it; build in
  a shell that holds none, or with `--docker`, where a container gets only what droidless names.
- **An overlay's source is never written.** droidless builds an
  [overlay's](overlays.md#the-work-copy) app in a copy of the files git tracks, under its cache, and
  every tool runs there. The work copy's own bookkeeping (`.droidless/synced`) can be written by those
  tools, so each path in it is checked before droidless removes anything, and one that leaves the
  work copy is refused.
- **The build does what the project says.** `gradlew` is the project's code, and so are its
  `package.json` scripts, its Cargo build scripts and its `prepare.run`; a malicious project runs as
  you when you build it. droidless does not sandbox it, and `--docker` does not
  change that for the build ([why](#docker)). Build projects you trust, or build in a place that
  holds no upload key.

## Docker

[`--docker`](docker.md) moves the build and the signing into containers. What each gets:

| | Build container | Sign container |
|---|---|---|
| The project | Read-write, at `/work`; the checkout's `.git` in it read-only | Only the stage's directory, `.droidless/build/sign.partial` |
| Network | Yes | None |
| Root file system | Writable | Read-only; a 16 MB `/tmp` that cannot run programs |
| The upload key | Never (its names are scrubbed) and no other secret | On standard input only, never in an argument, `-e`, the container's configuration or on disk |
| Privileges | Docker's defaults, the user's own id on Linux | No capability, no new privileges, 256 processes, no log driver, 300 seconds |
| The SDK | The pack, read-only | None |
| Caches | Volumes shared with every project (below) | None |

- **Docker mode is not a sandbox for a repository you do not trust.** The build container mounts the
  project read-write, has a network, and runs the project's own `gradlew`, `npm` scripts and Cargo
  build scripts; that code can change the project and send what it can read anywhere. That holds for
  a prepare step in a [kit](docker.md#the-kits) too.
- **The checkout's `.git` is read-only.** When a container's `/work` holds the checkout's `.git`, as
  it does in place for `tauri` and `cargo` or for a project at the checkout's root, `.git` is bound
  read-only over itself, so no container can plant hooks or git config that your git would run.
  The rest of the checkout stays writable, so Docker mode is still not a sandbox.
- **The caches are shared between projects.** Docker builds share the volumes `droidless-gradle`,
  `droidless-npm` and `droidless-cargo` (and, per kit, the rustup volume and, per JavaScript root, a
  `node_modules` volume; [the list](docker.md#caches-shared-between-projects)). One project's build
  can change what another project's build later reads from them: Gradle and cargo trust their cache
  when they reuse it, npm checks each package's integrity, and the rustup volume is read-only to the
  tools that run a project's code. A container never holds the upload key, so such a change cannot
  reach it; it can reach the next bundle. `clean --all` removes them. Only the sign container is isolated, and it never
  sees the project. Build projects you trust, or build where no upload key is held.
- **The key goes only to a local daemon.** `sign --docker` is refused (exit 14) when the current
  Docker context's endpoint is not a `unix://` socket, because a `tcp://` daemon would see the key
  cross a network and an `ssh://` one would land it on another machine. droidless checks only
  that the endpoint is `unix://`: it sees only the socket, and a socket that forwards to another
  machine (an `ssh -L` tunnel, a `socat` relay) sends the key there. Such a socket is your own
  choice and risk. A local daemon is a program that runs as you or as root, as in [who droidless
  does not defend against](#who-droidless-defends-against).
- **The sign container always runs droidless's own image.** `image:` in `droidless.yml` serves the
  build container only, so a repository's file never chooses the image that receives the key. That
  image is never pulled (`--pull never`): it is the one droidless just checked by its recipe label,
  or built.
- **Nothing of Google's SDK is in droidless's image.** That promise (checked by a test and by CI)
  is for droidless's own image, not for a project's `image:`.
- **The SDK pack's licences are yours.** You accept them at `setup --docker --download`, in
  Google's own prompt through Docker's terminal or with `--accept-licenses`; `--yes` never answers
  them, and droidless's CI accepts none. `clean --all --yes` removes the pack whose licences you
  accepted, because `--yes` answers droidless's own second question; filling it again asks you again.
- **`sign` signs what `.droidless/build/check/` holds; never commit `.droidless/`; in CI, hand
  `check/` from the job that built it as an artifact, never from the checkout.** droidless
  cannot tell a committed `check/` from one it made, so a repository that tracked it would choose
  the bytes that get your key. This holds natively too.

## What droidless ships

### Verifying a release

A release's assets are the five archives, `SHA256SUMS` (the sum of every archive and of the two
installers) and the installers `install.sh` and `install.ps1`. The installers check each archive
against `SHA256SUMS` before they use it. Two things vouch for the assets:

- **`SHA256SUMS`** says which bytes belong to the release. It comes from the same place as the
  archives, so it guards against a bad download, not against a bad release.
- **Their attestation** says where the bytes were built. The release workflow attests every asset
  (SLSA build provenance, signed through Sigstore) and verifies each one before it publishes.
  Check one yourself with the [GitHub CLI](https://cli.github.com/):

  ```bash
  gh attestation verify droidless-0.2.0-linux-x86_64.tar.gz --repo fmsouza/droidless --signer-workflow fmsouza/droidless/.github/workflows/nightly.yml
  ```

  (`0.2.0` is an example.) It passes only for a file built by `nightly.yml` in this repository. To
  check the installer before you run it, download it and verify it the same way.

How to check the sum by hand is in [install](install.md#install-by-hand-from-an-archive).

### Unsigned binaries

droidless has no signing identity yet, so a release is not signed the way an app store's program is.

- **macOS.** Apple silicon runs only signed code, so every macOS program carries an ad hoc
  signature, made after the build and checked by it. That is not a Developer ID, so the
  Keychain asks again after each upgrade
  ([`keychain`](#keychain)) until a Developer ID exists. `curl` and the installers leave no
  quarantine mark. A browser does: see
  [a download made by a browser](install.md#a-download-made-by-a-browser).
- **Windows.** The program is not signed. SmartScreen may warn about a zip downloaded by a browser,
  which carries the Mark of the Web. The installer downloads without it.

Until there is a signing identity, what vouches for a release is the sum and the attestation.

The definitions the manifest and `BundleConfig.pb` decoders follow are copied, not compiled, into
`crates/droidless-artifact/proto/`: `Resources.proto` and `Configuration.proto` from Android's
`aapt2`, and `config.proto` from `bundletool`. All three are Apache-2.0, kept with their headers,
the upstream notice and a `SOURCES.txt` that names the address, the revision and the licence. The
third-party notices of a release include them, in `share/droidless/licenses/`.

## Network

droidless talks to Google over HTTPS, and to nothing else. The programs it starts reach their own
hosts, which droidless does not filter: `gradlew` its repositories, `npm` and Expo's prebuild the npm
registry, `cargo` crates.io, a kit's build `nodejs.org` and `static.rust-lang.org`, and `docker` its
daemon. They get no token of droidless's.

- **TLS is rustls alone.** No system library is linked. The certificate authorities are Mozilla's
  list, compiled into the program (`webpki-roots`), so a certificate authority that something
  added to your system is not trusted here.
- **Only these hosts.** Every request is checked against a fixed list before it is sent, and a
  host that is not on it is refused:
  - the API hosts of [`droidless api`](api.md#the-hosts): `androidpublisher.googleapis.com`,
    `www.googleapis.com`, `playdeveloperreporting.googleapis.com`, `storage.googleapis.com`;
  - sign-in, bootstrap and [`notifications setup`](notifications.md): `oauth2.googleapis.com`,
    `sts.googleapis.com`, `iamcredentials.googleapis.com`, `iam.googleapis.com`,
    `cloudresourcemanager.googleapis.com`, `serviceusage.googleapis.com`,
    `pubsub.googleapis.com`. These are for droidless's own Cloud calls: `droidless api` refuses
    them (exit 64);
  - GitHub's identity token host, `*.actions.githubusercontent.com`, in a GitHub Actions job. A
    Google token is never sent there;
  - the image hosts, `*.googleusercontent.com`: `store pull` fetches a listing's images from
    there, from an address Play gave, over `https`, **with no token**, and at most 15 MiB per
    image ([the listing](listing.md#store-pull)).
- **No redirect is followed.** A 3xx answer is an error that names the host it pointed to. A
  redirect cannot carry your token to another host.
- **No proxy.** `HTTPS_PROXY` and its kind are ignored.
- **A request carries its token as a bearer header only.** It is never in a URL.
- **An upload session's address is checked.** To upload a big file, Google answers the first
  request with an address to send it to, and that address carries the right to write into your
  edit. droidless sends the file there only when the address is on the same host as the request
  and under `/upload/`, and it hides the address's `upload_id` in `--verbose` and in errors.
  Any other address is refused and nothing more is sent
  ([how uploads work](api.md#uploading-a-file)).

### What `--verbose` shows

`--verbose` prints each request and answer on stderr: the method and URL, the status, the size and
the time, the headers, and the JSON bodies. It hides:

- the **value of every header** except a short list: `content-type`, `content-length`,
  `content-encoding`, `retry-after`, `date`, `x-goog-upload-status`, `user-agent` and `accept`. The bearer
  token is never printed at all;
- the **JSON fields** whose names end in a word like secret, password, passphrase, token, cookie,
  API key, private key, signing key, keystore, credential, assertion or key data, and a field
  named `value`. Google's paging tokens (`pageToken`, `nextPageToken`, `previousPageToken`) are
  not secret and show;
- the **query parameters** of such names, and `key` and `upload_id` (the secret part of an upload
  session's address);
- the **purchase token** in a path, the segment after `tokens`, as in `…/tokens/{token}` and
  `…/tokens/{token}:verb`, in the URL, in an error, and wherever Google's message echoes it;
- a form body's values (the names show), a body that is not JSON (its size shows), and a JSON body
  over 16 KiB (its length shows).

A command that opens the [Play Console session](console.md) also prints each DevTools command it
sends the browser, `> Method {params}`, and then `< Method 12 ms` once the browser answers, or
`< failed: …`. The answers' contents are not printed. A param whose name looks like a secret, as
above, shows `<redacted>`, and a secret written into the page shows only where it goes
(`> Runtime.callFunctionOn secret at /arguments/0/value`), never its value.

A test fails the build when the list of secret words differs from the one the `secret-fields`
rule uses.

Errors follow a narrower rule of their own. They name a host, or a method and a path with the
purchase token hidden; never a query, a header or a body (a URL you gave that is refused is
quoted without its user part, query and fragment). Of Google's answer they quote only the
`error` and `error_description` of a token endpoint (up to 200 characters) and the `message` of an
API error or a failed operation (up to 300), with any purchase token in an API error's message
hidden.

### Secrets in Google's API types

The Play API has fields that hold a secret, such as a purchase token. The generated types
(see [the generated API](generated-api.md)) make each field named like a secret a `Secret`, so
`Debug` prints a placeholder, never the value. A request must still send the real value, so those
fields serialize it (`droidless_play::wire::reveal`). That makes `Serialize` of such a type print
the secret. So a command that prints a generated type that holds one must print a redacted form
of it, never the type as it is. No command prints one today.

### The `test-endpoint` feature

The crate `droidless-http` has a feature, `test-endpoint`, that exists for tests and is not part of
a release. In a build that has it, `DROIDLESS_TEST_ENDPOINT=http://127.0.0.1:<port>` sends every
request to a loopback server, in plain HTTP, so that a test of the built program never reaches
Google. It accepts a loopback address only. A release is built without it, and three checks hold
that, in every build:

1. The build refuses to start when the feature appears in the dependency tree a release build
   resolves (`cargo tree -p droidless-cli -e normal,build,features -i droidless-http`). It builds
   with no `--features` and no `--all-features`.
2. The built program's bytes must not hold the name `DROIDLESS_TEST_ENDPOINT`, and must hold
   `DROIDLESS_NO_SECRET_STORE`, a name every build has. The second condition means a search that
   cannot see the program's strings never passes. The same check runs on the installed program on
   every system the release is installed on.
3. The check has a test of its own: it must fail on a file that holds both names, and on one that
   holds neither.

## Tokens

- **In memory only.** An access token is made when a command needs one, held in memory while that
  command runs, and forgotten when it ends. droidless writes it nowhere: not to a file, not to the
  store, not to a log. Google's tokens last an hour. droidless asks for a new one a minute before,
  and once more when Google answers 401.
- **Wiping is best-effort.** The token droidless keeps, and the request that carries it, are wiped
  from memory when they are dropped. The copies on the way in are not: the buffer the answer is
  read into, the TLS library's own buffers, and the JSON parse that reads the token from the
  answer. So an access token can stay in freed memory, for its hour at most, readable by whatever
  can already read droidless's memory, which the [process hardening](#process-hardening) makes
  harder. The long-lived secrets (a key, a refresh token, a client secret) are deserialized
  straight into wiped memory, never into a parsed JSON value.
- **Your Cloud login is read, not kept.** `cloud bootstrap` reads the file `gcloud` wrote, or the
  token you gave it, and uses it for that command. droidless stores no copy and has no sign-in of
  its own.
- **A service account key** can do whatever the account may do in Google, as long as the key
  lives: call the Play API as the account, for every app you gave it. It is a long-lived secret.
  Keep it in the store, rotate it, and delete it at Google when you stop using it
  (`droidless auth service-account revoke`). It is as exposed as the store that holds it.
- **Workload identity leaves no key to steal.** A GitHub job trades GitHub's token, valid for
  minutes and good for one repository, for an access token of the account. Nothing long-lived is
  stored, so a leaked log or a copied repository gives nothing to reuse. What it trusts is
  [the repository's name and its numeric ID](cloud.md#what-the-github-trust-follows).

## The Play Console session

The [Play Console steps](console.md) are unofficial use of a private interface, under your own
Google account. Google does not document or support it, may change it at any time, and may treat
it as automation. **The risk is your developer account.** Whether it breaks Google's terms is not
settled ([what the terms say](research/console-session.md#terms)), and Google can close an account
for good, with its apps. The risk comes with every command that opens the session, `auth status
--check` and `live-check --web` included.

- **Reads** are droidless's own calls. It injects a script into the signed-in Console page; the
  script reads the `SAPISID` cookie inside the page, computes the `SAPISIDHASH` Authorization
  header from it, with the API key and session ID from the page's startup data, and calls the
  Console's own private endpoints from the page. Those calls are of the kind the page makes, under
  your account, but droidless decides when they are sent.
- **Writes** fill the Console's own forms and press its own buttons, so the page sends the same
  requests it sends for a click, under your account, at the same limits Google sets for it.
  droidless never makes, reads or replays Google's anti-abuse token, never answers a challenge,
  never signs in for you, writes one change at a time and reads each back, and never loops over
  apps.

Only `droidless auth login` makes a session; without one, nothing touches the Console and every
step is a checklist.

- **What the session is.** A browser profile of droidless's own, `console-profile` in droidless's
  data directory (`~/.local/share/droidless/console-profile` unless `XDG_DATA_HOME` moves it),
  made private to you (0700 on Linux and macOS). The sign-in lives in it as the browser's own
  cookies, stored encrypted the way the browser stores them (on macOS with its "Safe Storage" key
  in the Keychain). Beside it, `console-session.json` holds only the developer accounts the sign-in
  reaches and two times.
- **The cookie and the header stay in the browser.** The read script uses the `SAPISID` cookie and
  the header made from it inside the page, in the requests to the Console's endpoints only. They
  never leave the browser: droidless's program never receives them, no answer or error carries
  them, and they are never written to a file or a log.
- **Who can use it.** Whoever can run a program as you can start a browser on that profile, as they
  could with your everyday browser. It is as safe as your user account.
- **What droidless never sees.** Your password, 2FA code or passkey: you type them in a browser
  window droidless does not drive.
- **A reviewer's password.** The password droidless enters for a reviewer login comes from the
  store. The Console keeps it in plain text, and every read of the app's declarations fetches the
  app-access page data, which holds it: so it reaches droidless's process inside that answer, as
  part of the encoded page data. droidless never decodes it as a field, never compares it, never
  stores it and never prints it; the memory of that answer is not wiped when it is freed.
- **Ending it.** `droidless auth logout` deletes the profile and the file. Google still counts the
  sign-in until it ends; to end it now, sign the browser out in your Google account's
  [device activity](https://myaccount.google.com/device-activity).
- **Not in CI.** The session cannot be exported and has no `_FILE` form.

## Process hardening

Every droidless process starts by making itself hard to read from outside, as far as the system
lets it, and the agent does more:

- no core dumps; on Linux, not dumpable, which also refuses `ptrace` and `/proc/<pid>/mem` to
  other processes of the same user; on Windows, no error dialog that would hold a crashed process open.
  On Unix the core-dump limit of 0 is inherited, and cannot be raised again, by every program
  droidless starts: the command `session` runs, a credential helper and a tool. To get a core dump
  from one of them, run it outside droidless;
- the agent refuses debuggers (macOS `PT_DENY_ATTACH`), and keeps the pages that hold a key out
  of swap where a limit on locked memory permits;
- a secret is a `Secret`: it prints as `<redacted>`, cannot be serialised, and wipes its bytes when
  dropped.

## Where no secret ever appears

- **On a command line.** No option is named like a secret, and a test fails the build if one is.
  A secret comes from a file, an environment variable or the store.
- **In the environment of a child.** A tool gets no `DROIDLESS_*` variable, no Google or CI
  credential and none that you name as secret, nor its `_FILE` twin. The one exception is the
  password variable that `keytool` or `jarsigner` is told to read, in that child alone.
- **In output.** `list` and `status` show names, never values; `--json` documents never hold a value.
  An error names a path or an entry, and never quotes a value or what a helper printed.
  `--verbose` hides secrets too, a purchase token among them ([what it shows](#what---verbose-shows)).
- **In a file droidless did not mean to write.** `export` and a rescue file are the exceptions: both
  are private (0600), and both are in clear.
