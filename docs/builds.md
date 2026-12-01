# Builds (`droidless builds`)

`builds` shows the bundles and APKs Play has, waits for Play to process one, downloads the APK
Play made from a bundle, and uploads a mapping file for a build. A build is named by its version
code.

```bash
droidless builds list --app com.example.app
droidless builds show 12 --app com.example.app
```

All of them take `--app <package>`. `--developer` picks the stored account when there are
several. `droidless builds` does not upload bundles: use [`droidless upload`](release.md#upload) to
send one and release it, and [`droidless release`](release.md) to move it between tracks.

## `builds list`

Every bundle and APK on Play, the highest version code first, with the start of its SHA-256.

```text
bundle 12  sha256 9f86d081884c
bundle 11  sha256 2c26b46b68ff
apk 3  sha256 -
```

```json
{
  "packageName": "com.example.app",
  "bundles": [{ "sha256": "9f86d081884c…", "versionCode": 12 }],
  "apks": []
}
```

`-` is what Google left out. It reads the builds in an [edit](edits.md) that droidless deletes
afterwards.

## `builds show`

One build: its bundle, its APK and the APKs Play generated from the bundle.

```bash
droidless builds show 12 --app com.example.app
```

```text
version code 12
bundle 12  sha256 9f86d081884c
generated apks  1 signing key(s)
```

```json
{
  "packageName": "com.example.app",
  "versionCode": 12,
  "bundle": { "versionCode": 12, "sha256": "9f86d081884c…" },
  "apk": null,
  "generatedApks": [
    { "generatedUniversalApk": { "downloadId": "…" } }
  ]
}
```

A version code Play does not have is `[account] version code 99 is not on Play for
com.example.app — list them with droidless builds list` (exit 20).

Play makes the generated APKs after it processes a bundle. While it does, and for a build that
is an APK, Google answers the list of generated APKs with 404. `show` reads that as "no generated
APKs yet": `generatedApks` is empty and the exit code is 0. It is not an error.

## `builds wait`

Waits until Play has generated the APKs of a bundle, then prints what `show` prints.

```bash
droidless builds wait 12 --app com.example.app
droidless builds wait 12 --timeout 1h --every 1m --app com.example.app
```

| Option | What it does |
|---|---|
| `--timeout` | How long to wait before giving up. Default `30m`. |
| `--every` | How long to wait between two checks. Default `30s`. |

Before it waits, droidless reads the builds Play has. A version code that Play holds neither as a
bundle nor as an APK is `[account] version code 99 is not on Play for com.example.app — list them
with droidless builds list` (exit 20) at once, not after the timeout, so a mistyped code does not
wait for half an hour.

A duration is seconds, minutes, hours or days: `30s`, `30m`, `8h`, `2d`. droidless says
`Waiting for Play to process version code 12…` on stderr, then asks Google for the generated APKs
at the start and again each `--every`. A 404 counts as "not ready yet", as in `show`. When the
time is up it is `[account] Play has not finished processing version code 12 after 30m — run
droidless builds wait again later` (exit 20). A value that is not a duration, or an `--every`
longer than `--timeout`, is exit 64 and nothing is asked of Google.

## `builds download`

Downloads the universal APK that Play generated from a bundle, to a file that does not exist yet.

```bash
droidless builds download 12 --out app.apk --app com.example.app
```

```text
Downloaded 48211234 bytes to app.apk.
```

```json
{
  "packageName": "com.example.app",
  "versionCode": 12,
  "downloadId": "…",
  "out": "app.apk",
  "bytes": 48211234
}
```

- `--out` must not exist: `[usage] app.apk exists — choose another path` (exit 64). droidless
  refuses a path that exists when it starts. The APK is written to a temporary file and moved into
  place when the download ends, so a failure leaves no half file. droidless never replaces a file:
  one that another program creates at that path during the download is refused and left as it is.
- droidless looks up the universal APK in the list of generated APKs. When Play has none yet it is
  `[account] version code 12 has no universal APK yet — run droidless builds wait 12`.
- When the generated APKs are for several signing keys, pass `--download-id` to choose one (the
  `downloadId`s are in `builds show`). Without it: `[usage] version code 12 has APKs for 2 signing
  keys — pass --download-id (see droidless builds show 12)`.
- The download goes to Google's download service, at `/download/androidpublisher/v3/…` on
  `androidpublisher.googleapis.com`, as Google's own clients send it. That the answer is the APK's
  bytes, and not a JSON document, is a point of the acceptance run.
- It changes nothing on Play.

## `builds symbols upload`

Uploads a ProGuard or R8 mapping file, or native code symbols, for a build, so Play can
deobfuscate its crash reports.

```bash
droidless builds symbols upload 12 --file mapping.txt --app com.example.app
droidless builds symbols upload 12 --file symbols.zip --type native-code --app com.example.app
```

`--type` is `proguard` (the default) or `native-code`. The upload and its commit are one
[edit](edits.md), so the command takes `--hold-review` and `--if-in-review error|cancel`.
`--dry-run` reads the file and opens no edit.

```json
{
  "packageName": "com.example.app",
  "versionCode": 12,
  "type": "proguard",
  "file": "mapping.txt",
  "bytes": 18211,
  "dryRun": false,
  "committed": true
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done. |
| 10 | `config`: the credential found is not a service account key or a workload identity file, `--out` cannot be written, or the `--file` cannot be read. |
| 20 | `account`: no credential, Google refused, no such build, Play has no universal APK yet, the wait ran out, or the edit was [closed by another change](edits.md#when-another-change-closes-your-edit). |
| 64 | `usage`: no `--app`, a version code that is not a positive number, a bad duration, `--out` exists, or several signing keys and no `--download-id`. |
