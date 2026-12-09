# Signing (`sign`, `signing`)

Play takes a bundle signed with your **upload key**, and signs what users install with its own app
signing key. droidless keeps the upload key in [the secret store](secrets.md), signs with the JDK's
`jarsigner`, and never puts a key or a password where another program could read it.

```bash
droidless signing upload-key create
droidless signing upload-key import release.jks
droidless signing upload-key show
droidless signing upload-key export --out upload-cert.pem
droidless sign
droidless signing enroll --kms-key projects/p/locations/l/keyRings/r/cryptoKeys/k/cryptoKeyVersions/1
```

All of them need a JDK for `keytool` and `jarsigner`, except `show`: see [setup](setup.md#which-jdk).
`--jdk <path>` chooses one for a run. They work on Windows, Linux arm64 and macOS alike. `sign
--docker` needs no JDK on this machine: it signs in a container ([below](#signing-in-docker)).

## Where the upload key lives

The key is one entry of the secret store, `DROIDLESS_UPLOAD_KEYSTORE`: a PKCS #12 keystore, of
kind `upload-key`, with the fields `alias`, `certificateSha256`, `keyAlgorithm` and `notAfter`. Its
password is the entry `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD`, of kind `password`. When a developer
account is chosen, both are `@<developer>` entries (see [secrets](secrets.md)).

A project can name another entry, and another alias, in `droidless.yml`:

```yaml
signing:
  uploadKey: MY_APP_UPLOAD
  alias: upload
```

`--entry <name>` on a `signing upload-key` command wins over `signing.uploadKey`. The alias is
`signing.alias`, else the entry's own `alias` field, else `upload`.

### In CI

Where there is no store, the key comes from the environment, in the order droidless finds every
secret: the name, then the name with `_FILE`, then the store.

| Variable | Holds |
|---|---|
| `DROIDLESS_UPLOAD_KEYSTORE` | The keystore, in base64 (standard alphabet, padding optional, whitespace ignored). |
| `DROIDLESS_UPLOAD_KEYSTORE_FILE` | The path of the raw keystore file. |
| `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD`, `…_PASSWORD_FILE` | Its password. |
| `DROIDLESS_UPLOAD_KEY_PASSWORD`, `…_PASSWORD_FILE` | The key's own password, only when it differs from the store's (a JKS made by an older tool). Ignored for a key that `signing upload-key create` or `import` stored, which has one password; read for any other keystore, including a JKS put in the store with `secrets import`. |

With `signing.uploadKey: MY_APP_UPLOAD` the names are `MY_APP_UPLOAD`, `MY_APP_UPLOAD_FILE`,
`MY_APP_UPLOAD_PASSWORD` and so on. The key's own password has one name only,
`DROIDLESS_UPLOAD_KEY_PASSWORD`.
Prefer the `_FILE` forms where the runner can write a file: a variable shows in more places than a
file. The keystore may be a JKS or a PKCS #12 file; the JDK tells them apart.

```text
[sign] no upload key: droidless found no DROIDLESS_UPLOAD_KEYSTORE in the environment or the store — run droidless signing upload-key create or import, or set DROIDLESS_UPLOAD_KEYSTORE
```

(exit 14).

Before any tool runs, droidless checks that the keystore's first bytes are a PKCS #12's or a JKS's.
A secret store that keeps values as text replaces the bytes it cannot read, and the keystore comes
back damaged; keep it in base64 there and decode it to a file, or set `DROIDLESS_UPLOAD_KEYSTORE`:

```text
[sign] DROIDLESS_UPLOAD_KEYSTORE_FILE holds no keystore: its bytes are neither PKCS #12 nor JKS — a keystore kept as text loses its bytes; set it again from the keystore file, in base64 in DROIDLESS_UPLOAD_KEYSTORE or as the path in DROIDLESS_UPLOAD_KEYSTORE_FILE
```

A keystore damaged further in passes that check, and `keytool` or `jarsigner` then cannot read it.
The error quotes the tool, and its fix names the damaged keystore, not the alias or the passwords.

## How a key and its password reach the tools

- **No password is ever on a command line.** `keytool` and `jarsigner` take each password as
  `-storepass:env NAME`, and droidless sets that variable (`DROIDLESS_KEYTOOL_STOREPASS`,
  `DROIDLESS_KEYTOOL_SRCSTOREPASS`, `DROIDLESS_KEYTOOL_SRCKEYPASS`, `DROIDLESS_JARSIGNER_STOREPASS`
  or `DROIDLESS_JARSIGNER_KEYPASS`) in that one child's environment only. Windows is the same: the
  variable is in the child's environment block, not its command line.
- **The keystore is a file the tool reads by path**, because both tools need one. droidless writes
  it with mode 0600 into a private directory: the runtime directory when there is one and it is
  private, else `<state>/sign/` (mode 0700). The name is `droidless-sign-<pid>-<16 hex>.p12`. The
  file holds the PKCS #12 bytes, and no other user can read it.
- **Gradle never sees the key.** The build runs [with signing switched off](build.md#the-init-script)
  and the key's names scrubbed from its environment.
- **No tool sees the key's own variables.** `keytool`, `jarsigner`, `sdkmanager` and macOS's
  `java_home` get droidless's environment without the names of the key and its password: those
  of `signing.uploadKey` and, when given, of `--entry`, each with its `_PASSWORD`, and all of them
  with their `_FILE` twins. A tool reads the key only from the file and the variables droidless
  gives it.
- **The file is removed on every way out.** See [below](#when-droidless-is-killed).

## `signing upload-key`

### `create`

Makes a new key with `keytool` and keeps it in the store.

```bash
droidless signing upload-key create
droidless signing upload-key create --alias upload --dname "CN=Example Ltd, C=US" --entry MY_APP_UPLOAD
```

| Option | What it does |
|---|---|
| `--entry <name>` | The entry to keep it under. Default `signing.uploadKey`, else `DROIDLESS_UPLOAD_KEYSTORE`. |
| `--alias <alias>` | The key's alias. Default `signing.alias`, else `upload`. |
| `--dname <dn>` | The certificate's distinguished name. Default `CN=<package>`, else `CN=droidless upload key`. |
| `--dry-run` | Say what would be made. |

It runs `keytool -genkeypair` for an RSA key of 4096 bits, valid for 10 000 days, in a PKCS #12
keystore, with a random 32-byte password (base64url) that the store keeps. This is the key and
certificate that Google's own tools make. droidless does not make the key itself, so `create`
needs a JDK.

```text
Made upload key upload in DROIDLESS_UPLOAD_KEYSTORE (certificate SHA-256 9F:86:…). Register it in Play Console: a new app takes it from the first bundle you upload; for an app that has an upload key, request an upload key reset with the certificate that droidless signing upload-key export writes.
```

It refuses to make a key where one is already there: when the entry or its password exists in the
store (`[sign] the store already holds DROIDLESS_UPLOAD_KEYSTORE — remove it with droidless secrets
rm DROIDLESS_UPLOAD_KEYSTORE, or pass --entry <other>`), or where a variable of that name is set and
would hide it.

### `import`

Keeps a keystore you already have: the JKS or PKCS #12 file Android Studio made.

```bash
droidless signing upload-key import release.jks
droidless signing upload-key import release.jks --alias upload
```

droidless reads the store password and the key password, converts the keystore with `keytool
-importkeystore` into a new PKCS #12 file with one alias and a new random password, and keeps that. The
original file is untouched, and not needed afterwards; delete it when the key is safe elsewhere.

| Option | What it does |
|---|---|
| `<file>` | The keystore. |
| `--entry <name>`, `--dry-run` | As for `create`. |
| `--alias <alias>` | The key to import. Required when the file holds more than one; else `signing.alias`. |

The passwords come from the environment, or droidless asks:

| Variable | Holds |
|---|---|
| `DROIDLESS_IMPORT_STORE_PASSWORD`, `DROIDLESS_IMPORT_STORE_PASSWORD_FILE` | The keystore's password. Else droidless asks: `Keystore password`, no echo. |
| `DROIDLESS_IMPORT_KEY_PASSWORD`, `DROIDLESS_IMPORT_KEY_PASSWORD_FILE` | The key's password, when it differs. Else droidless asks `Key password (press Enter if it is the store's):`; where it cannot ask, it takes the store's. |

These are not the `DROIDLESS_UPLOAD_KEYSTORE_PASSWORD` variables: those would be read for the new
entry, and `import` refuses to run while one of them is set, as `create` does.

```text
Imported upload key upload in DROIDLESS_UPLOAD_KEYSTORE (certificate SHA-256 9F:86:…). Register it in Play Console: …
```

### `show`

Says where the key is and what its certificate is, **without opening it**. It reads the store's
list and the names of the variables, never a secret.

```text
Upload key DROIDLESS_UPLOAD_KEYSTORE is in the store entry DROIDLESS_UPLOAD_KEYSTORE.
Alias: upload
Certificate SHA-256: 9F:86:…
Key: rsa
Valid until: 2054-04-18T09:12:44Z
Password: in the store entry DROIDLESS_UPLOAD_KEYSTORE_PASSWORD.
```

```json
{
  "entry": "DROIDLESS_UPLOAD_KEYSTORE",
  "source": "store",
  "alias": "upload",
  "certificateSha256": "9F:86:…",
  "keyAlgorithm": "rsa",
  "notAfter": "2054-04-18T09:12:44Z",
  "passwordHeld": true,
  "dryRun": false
}
```

`source` is `store`, `environment` or `file`. A key held in the environment has no certificate
fields: they are kept with a stored entry only. Compare the SHA-256 with the upload key certificate
on the Console's app signing page.

### `export`

Writes the key's certificate as PEM, to register it in the Console, as a new app's first upload or
as an upload key reset. It runs `keytool`.

```bash
droidless signing upload-key export --out upload-cert.pem
droidless signing upload-key export > upload-cert.pem
```

`--out <path>` must be a file that does not exist. Without it, the PEM goes to the standard output
(and into the JSON `certificate` field under `--json`).

```text
Wrote the certificate of upload (SHA-256 9F:86:…) to upload-cert.pem.
```

Only the certificate is written; the private key never leaves the store. Exporting the *app
signing* key to Play is Google's own Java tool, which you download from the Console.

## `sign`

`sign` signs the [checked bundle](build.md#check) with the upload key and keeps it in
`.droidless/build/sign/app.aab`.

```bash
droidless sign
droidless sign --dry-run
droidless sign --docker
```

1. It sweeps the stale keystore files of a killed run (see [below](#when-droidless-is-killed)).
2. It refuses to start unless the check stage finished and its bundle is unchanged.
3. It finds the key and its password, in the environment or the store. Without a key it stops
   with [the error above](#in-ci) (exit 14).
4. It writes the keystore to its private file, and reads the certificate with `keytool -exportcert`.
5. It runs `jarsigner -digestalg SHA-256 -sigalg SHA256withRSA -signedjar …`
   (`SHA256withECDSA` for an EC key). SHA-256 is what Android Studio writes, and `jarsigner`'s own
   default is SHA-384. Any other kind of key is `[sign] the upload key is a <alg> key — Play needs an
   RSA or EC upload key; make one with droidless signing upload-key create`.
6. It runs `jarsigner -verify` on the result, then reads the bundle back and compares its signer's
   certificate SHA-256 with the key's. A signed bundle that does not carry the upload key's
   certificate is not kept.
7. It removes the keystore file, and finishes the stage.

droidless never uses `apksigner`: Android's documentation says an app bundle is signed with
`jarsigner`. `jarsigner -verify` runs without `-strict`, because a self-signed upload certificate
is a warning in that mode.

```text
Signed the checked bundle with the upload key upload (certificate SHA-256 9F:86:…).
```

```json
{
  "alias": "upload",
  "certificateSha256": "9F:86:…",
  "keyOrigin": "the store entry DROIDLESS_UPLOAD_KEYSTORE",
  "bundle": ".droidless/build/sign/app.aab",
  "docker": null,
  "dryRun": false
}
```

`docker` is `null` for a native `sign`, and `{ "image": "droidless:…" }` for `sign --docker`;
`sign.json` has it too.

A bundle that is signed already is refused by `check` before it gets here. Under `--dry-run`, `sign`
finds the key and the JDK, says so (`passwordHeld` says whether the password is found, and neither
value is read), and signs nothing: `bundle` is `null`.

### Signing in Docker

`sign --docker` (and `run --docker`) signs in a container of droidless's own image instead of with
this machine's JDK. The container has no network, a read-only file system and none of the Linux
capabilities; it gets the upload key on its standard input only, never in an argument, in `-e`, in the
container's configuration or on this machine's disk. Inside the container, as on this machine,
the script hands the passwords to `jarsigner` and `keytool` in environment variables
(`-storepass:env`) that exist only there. It signs a copy of exactly the bundle the check stage vouched for. Everything else is as above, and the signed
bundle is compared with the key's certificate the same way.

- The image is droidless's own, whatever `image:` in `droidless.yml` says: a repository's file never
  chooses the image that receives your key.
- The Docker daemon must be on this machine (a `unix://` socket, `DOCKER_HOST` and the current
  context counted); a `tcp://` or `ssh://` daemon is `[sign] the docker daemon at <host> is not on
  this machine; droidless sends the upload key only to a local daemon — use a local docker context,
  or sign without --docker` (exit 14). droidless checks only that the endpoint is `unix://`: a
  socket that forwards to another machine sends the key there, and is your own choice and risk.
- A password with a line break cannot be sent and is refused before a container starts
  (exit 14); store the key again with `signing upload-key import`, which gives it a new password.
- The container has 300 seconds. A key that is neither RSA nor EC is refused as it is natively.
- With `--dry-run` it finds Docker and the key, names the image and builds nothing: `docker` is
  `{ "image": "droidless:…", "present": true }`, and `present` says whether the image is built.

`sign` signs what `.droidless/build/check/` holds; never commit `.droidless/`; in CI, hand `check/`
from the job that built it as an artifact, never from the checkout.

The details, and what the build container does and does not isolate, are in [docker](docker.md).

### When droidless is killed

The keystore file is removed by the guard that holds it, whatever way the command ends, and on
`SIGINT`, `SIGTERM` and `SIGHUP` (Ctrl-C, a closed terminal; on Windows, the console's control events).
After `SIGKILL` or a power loss nothing can run, so the next command that writes a keystore file
(`sign`, `run` when it signs, `signing upload-key create`, `import` or `export`, `signing enroll`
when it sends the key's certificate) removes, before it writes one, every `droidless-sign-*.p12`
in that directory whose process is no longer alive; so does `clean`, after it removes the build
directory.
Other files are left alone. `clean` reports the number: `Removed 1 stale keystore file(s).`

## `signing enroll` and `signing rotate`

These two call Google's `appSigning` API for an app whose signing key you host in **Google Cloud
KMS**. Standard Play App Signing has no API: it is done in the Console. Neither can be undone, so
both ask first, and neither has been run against Google yet: if Google refuses, its error is shown
as it came.

```bash
droidless signing enroll --kms-key projects/p/locations/l/keyRings/r/cryptoKeys/k/cryptoKeyVersions/1
droidless signing rotate --kms-key <version> --certificate new.pem --lineage lineage.bin --reason routine
```

| Option | What it does |
|---|---|
| `--kms-key <resource>` | The Cloud KMS key version: `projects/P/locations/L/keyRings/R/cryptoKeys/K/cryptoKeyVersions/V`. Required. |
| `enroll --certificate <pem>` | The key's certificate. With it, the request enrolls a new app (one with nothing in open testing or production); without it, an existing one. |
| `enroll --upload-certificate <pem>` | The upload key's certificate. Default: the stored upload key's, when there is one. |
| `rotate --certificate <pem>`, `--lineage <file>` | The new key's certificate, and the signing certificate lineage file that proves the rotation. Both required. |
| `rotate --reason` | `compromised`, `stronger`, `multiple-apps`, `routine` or `other`. |
| `--dry-run` | Print the request and send nothing. It asks no question of its own. The one thing it may ask is the vault's passphrase, once, when `enroll` reads the stored upload key's certificate (no `--upload-certificate`) and the key is in droidless's [locked vault](secrets.md#staying-unlocked); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead. Reading that certificate runs `keytool`, so it needs a JDK. |

The answer shows the fingerprints Google reports. Without `--yes`, and without a terminal or under
`--no-input`, the question is `[input]` (exit 23) before anything is sent. A file over 1 MiB is
refused.

## Exit codes

| Code | When |
|---|---|
| 0 | Done. |
| 10 | `config`: a keystore to import does not exist, an `--out` that exists. |
| 2 | `run`: with `--docker`, Docker is not running, or the image cannot be built. See [docker](docker.md#exit-codes). |
| 11 | `sdk`: no JDK, or one without `keytool` and `jarsigner`. |
| 14 | `sign`: no upload key or password, an entry that already exists, `keytool` or `jarsigner` failed, the bundle's signer is not the key, the keystore directory is not private, the check stage did not finish; with `--docker`, the daemon is not on this machine, a password has a line break, or the sign container failed. |
| 20 | `account`: Google refused `enroll` or `rotate`. |
| 23 | `input`: a question, a password or a confirmation, that cannot be asked. |
| 64 | `usage`: no `--app` for `enroll` or `rotate`, a `--kms-key` that is not a key version. |
