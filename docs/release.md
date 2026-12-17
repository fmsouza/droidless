# Releases (`upload`, `release`, `next-build`, `testing share`)

These commands put a build on Play and move it from track to track. They work on bundles
(`.aab`) that you built and signed yourself, or on the one droidless made: [`droidless
run`](build.md#run) builds, checks, signs and calls `upload` for you.

New to droidless? [Get started](get-started.md) first: it sets up the service account these
commands use.

```bash
droidless next-build --app com.example.app
droidless upload app-release.aab --track internal --app com.example.app
droidless release promote --from internal --to alpha --status inProgress --fraction 0.2
droidless release rollout set 0.5 --track alpha
droidless release submit --bundle app-release.aab --dry-run
droidless testing share app-release.aab
```

All of them take `--app <package>`, `--developer` and `--json`. Without `--app` the package comes
from `droidless.yml` or `play/app.yml`, as in [the listing](listing.md#which-app). `--config <overlay>`
describes the app from outside, with `play/` beside the overlay, as for `store`
([overlays](overlays.md)). Every command that changes Play also takes `--dry-run` (it sends nothing,
and under `--dry-run` no question is asked), and the ones that commit an
[edit](edits.md) take `--hold-review` and `--if-in-review error|cancel`.

Every `--json` document of a command that changes Play has `dryRun`, and `committed` when the command may commit. `next-build` and `release status` change nothing and have neither.

## The path to production

A release goes through a testing track first, then to production through one command:

| To | Command |
|---|---|
| A testing track, with a new bundle | `upload` |
| A testing track, with a bundle Play already has | `release create` |
| Another testing track, from a release already on a track | `release promote` |
| Production | `release submit`, and nothing else |

`upload`, `release create` and `release promote` refuse a track named `production` or
`<prefix>:production`:

```text
[usage] a production release goes through the pre-flight — run droidless release submit --track production, not droidless upload
```

That keeps the [pre-flight](#release-submit) from being skipped. The rollout commands and `release
notes` may act on production, because they change a release that is already there, and only one
that has been through Google's review (see [`release rollout`](#release-rollout)).

## Version codes

`droidless.yml` can say how the version code is chosen:

```yaml
build: next      # or dated, or a number such as 120
```

| `build` | The code |
|---|---|
| `next` (the default) | The highest code on Play plus one; 1 when Play has none. |
| `dated` | `YYMMDDNN`: today's UTC date, then `NN` from `01`, the next after the highest of today's codes on Play. |
| an integer | That number, which must be above Play's highest code. |

A code is at most 2 100 000 000, the most Play allows. Play's highest code is read over every
bundle, every APK and every release of every track.

### `next-build`

Prints the code to build the next bundle with. It reads Play in an edit that droidless deletes, and
changes nothing.

```bash
droidless next-build --app com.example.app
```

```text
13
```

The human output is the number alone on one line, so a script can use it.

```json
{
  "packageName": "com.example.app",
  "versionCode": 13,
  "highestOnPlay": 12,
  "scheme": "next"
}
```

`scheme` is `next`, `dated` or `fixed` (an integer). `highestOnPlay` is `null` when Play holds no
code. A `dated` code that is not above Play's highest, the 100th dated build of a day, and an
integer that is not above Play's highest are `[check] … — use build: next` (exit 13).

## `upload`

Sends a signed bundle to Play and releases it on a testing track, in one edit.

```bash
droidless upload app-release.aab --app com.example.app
droidless upload app-release.aab --track alpha --status inProgress --fraction 0.2
droidless upload app-release.aab --dry-run
```

| Option | What it does |
|---|---|
| `FILE` | The signed `.aab`. Without it, `upload` takes the one [`sign`](signing.md#sign) made, `.droidless/build/sign/app.aab`. |
| `--track` | The track. Else `release.track` of `droidless.yml`, else `internal`. |
| `--status`, `--fraction`, `--name` | The release's status, rollout fraction and name. See [the status of a release](#the-status-of-a-release). |
| `--strict` | Make the checks that only warn into errors. See [strict checks](#strict-checks). |

What happens, in order:

1. droidless reads the bundle. It needs no Java. A file it cannot read, or one without a
   `versionCode`, is `[check]` (exit 13).
2. The bundle's package must be the command's app. A bundle of another app is refused before any
   token is used: `[usage] app.aab is a bundle of com.other, not com.example.app — pass --app
   com.other, or build the bundle of com.example.app` (exit 64).
3. A debuggable bundle and an unsigned one are `[check]` errors (exit 13). A bundle that targets an
   API below [Play's floor](#the-floors), fails the [16 KB rule](#the-16-kb-rule), or has native
   code with none for `arm64-v8a` ([see below](#native-code-for-arm64-v8a)), only gets a warning on
   stderr, unless the run is [strict](#strict-checks). See [what is an error
   where](#what-is-an-error-where).
4. In one edit, droidless lists the bundles Play has. A bundle with the file's SHA-256 is **not
   sent again**: the release is written with the code Play already has, and the answer says
   `reused: true`. That is how a run that stopped half way is resumed by running it again. A code
   that Play holds with other contents is `[check] version code 13 is on Play with other contents —
   build it with droidless next-build's code`.
5. Otherwise the bundle is sent. A file over 5 MiB goes through a resumable session in 8 MiB
   chunks. droidless then compares the SHA-256 that Google reports with the file's, and fails if
   they differ.
6. With no file, the R8 mapping and the native debug symbols the build wrote go to Play in the same
   edit, for the bundle's version code ([below](#the-mapping-and-the-native-debug-symbols)).
7. The release is written to the track and the edit is committed. The release carries the notes of
   [`play/release-notes/`](listing.md#the-play-directory), one text per language, when the
   directory has any.

```text
Uploaded version 13 to com.example.app and released it on internal (completed).
```

```json
{
  "packageName": "com.example.app",
  "versionCode": 13,
  "sha256": "9f86d081884c…",
  "track": "internal",
  "status": "completed",
  "userFraction": null,
  "reused": false,
  "committed": true,
  "dryRun": false,
  "debugFiles": []
}
```

Under `--dry-run` droidless reads the bundle and Play, sends nothing, and says `Would upload …`.

### The mapping and the native debug symbols

Play reads a crash or an ANR in an obfuscated or native build with two files the Gradle build
writes beside the bundle: R8's `mapping.txt` and, with `ndk.debugSymbolLevel`,
`native-debug-symbols.zip`. [`build`](build.md#what-is-checked-before-it-is-kept) keeps them next to
`app.aab` in `.droidless/build/build/`, and `upload` with no file sends them in the same edit as the
bundle, as `proguard` and `nativeCode` deobfuscation files of its version code. Without the
mapping, Play Console warns that the release has native code and no debug symbols, and Android
vitals stays unsymbolicated.

- A build that wrote neither (R8 off, no symbol level) sends neither, and that is not an error.
- Only what this build's Gradle run wrote is kept: `build` removes both files from Gradle's output
  directories first, as it does the bundle, so a mapping of an earlier build never goes with this
  bundle.
- Each file is checked against the SHA-256 `build.json` recorded, so a file changed since `build`
  is `[upload] .droidless/build/build/mapping.txt changed after droidless build wrote it — run
  droidless run --from build` (exit 15), before any token is used.
- A bundle Play already holds is not sent again, but its files are.
- `upload` with a file sends the bundle alone; send its mapping with
  [`builds symbols upload`](builds.md#builds-symbols-upload).

The answer lists what went, under `debugFiles` (an empty list when nothing did), and the sentence
ends with it:

```text
Uploaded version 13 to com.example.app and released it on internal (completed), with the R8 mapping and the native debug symbols.
```

```json
"debugFiles": [
  {"type": "mapping", "file": "mapping.txt", "bytes": 48213},
  {"type": "native-code", "file": "native-debug-symbols.zip", "bytes": 912004}
]
```

Under `--dry-run` it names them and sends nothing.

### The record of `upload` without a file

`droidless upload` with no file takes the bundle of the sign stage: `[upload] no signed bundle in
.droidless/build/sign — run droidless sign, or pass the .aab file` when it has not finished, and a
bundle changed since `sign` wrote it is refused (see [the stages](build.md#the-stages)). When the
edit is committed, it also writes `.droidless/build/upload/upload.json`:

```json
{
  "packageName": "com.example.app",
  "versionCode": 13,
  "sha256": "9f86d081884c…",
  "track": "internal",
  "status": "completed",
  "userFraction": null,
  "reused": false,
  "committed": true,
  "file": "/work/app/.droidless/build/sign/app.aab",
  "uploadedAt": "2026-12-01T09:20:11Z"
}
```

It is the answer above, `debugFiles` included, without `dryRun`, and the bundle's path and the time of the upload; `upload/` holds that and
`stage.json` only. With a file, `upload` works as before and writes no record, and under `--dry-run`
nothing is written.

Every refusal by Google during `upload` is `[upload]` (exit 15), not `[account]` (exit 20): an
upload that fails is an upload that failed, even when Google answers 403.

## `release create`

Releases a bundle that Play already holds, for example one uploaded from the Console or by
`upload` to another track.

```bash
droidless release create --version-code 13 --track alpha --app com.example.app
droidless release create --version-code 13 --version-code 14 --track beta
```

`--version-code` is required, and may be repeated. A code that Play does not hold is `[account]
version code 99 is not on Play for com.example.app — upload it first with droidless upload <file>`
(exit 20). The notes of `play/release-notes/` go with the release when the directory has any.
`create` reads no file, so it gives no warning about the target API.

```json
{
  "packageName": "com.example.app",
  "track": "alpha",
  "release": {
    "name": "13",
    "status": "completed",
    "versionCodes": ["13"]
  },
  "changed": true,
  "committed": true,
  "dryRun": false
}
```

`release` is the release as sent, in Google's own field names.

## `release promote`

Copies the release of one track to another testing track: its version codes, its name and its
notes. The source is not changed.

```bash
droidless release promote --from internal --to alpha --app com.example.app
droidless release promote --from internal --to alpha --status inProgress --fraction 0.2
```

| Option | What it does |
|---|---|
| `--from`, `--to` | The tracks. `--to` is a testing track. |
| `--version-code` | The release of `--from` that holds this code. Else its only `completed` or `inProgress` release. |
| `--status`, `--fraction`, `--name` | As for `upload`. `--name` replaces the source's name. |

`--from` and `--to` may not be the same track: `[usage] --from and --to are both alpha — promote
to another track, or run droidless release rollout to change this one` (exit 64). `promote` gives no
target API warning, for the same reason as `create`. The JSON is `create`'s, with `from` added.

## `release notes`

Replaces the notes of a release with the files of `play/release-notes/`.

```bash
droidless release notes --track alpha --app com.example.app
droidless release notes --track alpha --version-code 13 --dry-run
```

Without `--version-code` it takes the track's only release that is not `completed`, else its only
`completed` release. When the release already has exactly these notes (in any order) nothing is
sent and `changed` is `false`. A directory with no notes is `[listing] play/release-notes/ has no
notes — write play/release-notes/<language>.txt` (exit 20). `notes` also works on a production
release that has been through review. On production it reads the track's release list first, and a
release whose lifecycle state is `NOT_SENT_FOR_REVIEW` or `NOT_APPROVED` is refused with nothing
written: `[usage] 13 on production has not been through Google's review — send it with droidless
release submit --track production --version-code 13` (exit 64).

The JSON is `create`'s, and `release` is the release with its new notes. A note is at most 500
characters, counted as characters, not bytes: `store validate` and the release commands read the
files the same way. Google's answer to a note with a character outside the BMP is a point of the
acceptance run.

## `release status`

The releases of every track, or of one, with where they are in review.

```bash
droidless release status --app com.example.app
droidless release status --track production
```

```text
internal
  13  completed  13  -  published
production
  1.2  inProgress  12  0.1  in review
alpha  (empty)
```

Each line is the name, the status, the version codes, the fraction and the lifecycle state. A word
Google leaves out is `-`.

```json
{
  "packageName": "com.example.app",
  "tracks": [
    {
      "track": "production",
      "releases": [
        {
          "name": "1.2",
          "status": "inProgress",
          "versionCodes": ["12"],
          "userFraction": 0.1,
          "releaseLifecycleState": "RELEASE_LIFECYCLE_STATE_IN_REVIEW"
        }
      ]
    }
  ]
}
```

`releaseLifecycleState` keeps Google's whole word. The ones that matter:

| State | Meaning |
|---|---|
| `DRAFT` | Saved, not sent for review. |
| `NOT_SENT_FOR_REVIEW` | On the track, waiting for "Send changes for review" in the Console. |
| `IN_REVIEW` | Google is reviewing it. |
| `APPROVED_NOT_PUBLISHED` | Approved, not yet live. |
| `NOT_APPROVED` | Google rejected it. |
| `PUBLISHED` | Live: rolled out fully, partly, or halted and resumable. |

It is `null` when `releases.list` has no summary for the release. Google's list is not paged, and
droidless shows what it answers (at most 20 releases a track). `status` reads in an edit that
droidless deletes.

## A track write sends one release

Every command that changes a track sends the release it changes, and only that one. Google does
not say whether the other releases of the track are kept when a request leaves them out, so
the commands that change a release already there (`notes` and the rollout commands) read it from
Play, replace only the fields they change, and keep the ones they do not know; `upload`, `create`,
`promote` and `submit` write a new release. The [acceptance run](superpowers/program.md#waiting-on-the-owner) records the track
after each write, on a closed track.

## The status of a release

`--status` and `--fraction` take the words of Google's API:

| `--status` | Meaning |
|---|---|
| `draft` | Saved, not sent for review. |
| `inProgress` | A staged rollout; needs `--fraction`. |
| `halted` | A staged rollout stopped; may have `--fraction`. |
| `completed` | Rolled out to everyone. The default. |

The value comes from the flag, else from `droidless.yml`:

```yaml
release:
  track: internal
  status: inProgress
  userFraction: 0.1
```

and else it is `completed` with no fraction. When `--status` is given, the `userFraction` of the
file is not read. A fraction is above 0 and below 1. A fraction with `completed` or `draft`, and
`inProgress` without a fraction, are `[usage]` errors before any token (exit 64).

## `release rollout`

Changes the rollout of a release that is already on a track. It works on production too, for a
release that has been through review.

```bash
droidless release rollout set 0.5 --track alpha
droidless release rollout halt --track alpha
droidless release rollout resume --track alpha
droidless release rollout complete --track alpha
```

| Command | What it writes | Asks? |
|---|---|---|
| `set <fraction>` | `inProgress` with that fraction (above 0, below 1). | No |
| `halt` | `halted`; the fraction is kept. | Yes: halting stops updates reaching users. |
| `resume` | `inProgress` with the kept fraction. It never completes. | No |
| `complete` | `completed`; the fraction is removed. | Yes: it cannot be undone. |

`halt` and `complete` ask `Halt 13 on alpha?` and `Complete the rollout of 13 on alpha to every
user?`. In CI use `--yes`; with `--no-input` and no `--yes` they exit 23. `--dry-run` asks none of these questions. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.
`resume` of a halted release that has no fraction is `[usage] 13 on alpha has no fraction to resume
to — run droidless release rollout complete --track alpha`, before anything is sent.

Every command takes `--track` (required), `--version-code`, `--dry-run` and the commit options.

### Which release

With `--version-code <n>`, the release that holds `n`. Without it, droidless takes the track's
only release that the change fits:

| Command | The release |
|---|---|
| `set`, `resume`, `complete` | `inProgress` or `halted` |
| `halt` | The only `inProgress` release, else the only `completed` one |

No such release is `[usage] alpha has no release that can be halted — pass --version-code, or run
droidless release status --track alpha`; several is `… holds 2 releases that can be halted — pass
--version-code` (exit 64). A halt meant for a completed release that sits beside an in-progress
one needs `--version-code`.

A rollout refuses a release whose status the change does not list, **with or without
`--version-code`**. A `draft` release on production, made in the Console, cannot be completed from
here: it goes through `release submit`, which runs the pre-flight.

On a production track a rollout also reads the track's release list before it writes anything. A
release whose lifecycle state is `NOT_SENT_FOR_REVIEW` (made in the Console and never sent) or
`NOT_APPROVED` (rejected) is refused, even when its status is `inProgress` or `completed`, because
the write would send it to review without the pre-flight: `[usage] 13 on production has not been
through Google's review — send it with droidless release submit --track production --version-code
13` (exit 64). Nothing is written and the edit is deleted. `--dry-run` refuses it too.

Google's own rules stay Google's: it does not let you halt the release that is the serving
fallback, and halting a completed release needs an earlier one.

### Running one again

A change that leaves the release as it is sends nothing. A halt of a halted release, or a complete
of a completed one, prints `13 on alpha is already so; nothing sent.` and exits 0, so a CI job may
repeat it. Without `--version-code`, when no release can take the change but exactly one is
already in its target state, that is the one it reports.

```json
{
  "packageName": "com.example.app",
  "track": "alpha",
  "release": { "status": "halted", "userFraction": 0.2, "versionCodes": ["13"] },
  "changed": true,
  "committed": true,
  "declined": false,
  "dryRun": false
}
```

A rollout result has seven keys. `changed` is `true` when something was sent, or would be under
`--dry-run`. When you answer no to the question, nothing is sent: `release` is the release as it
was read, `changed` is `false` and `declined` is `true`. `declined` is always there.

## `testing share`

Sends a bundle or an APK through internal app sharing and prints the link testers install from.
It does not touch a track.

```bash
droidless testing share app-release.aab --app com.example.app
droidless testing share app-debug.apk --dry-run
```

```text
https://play.google.com/apps/test/…
Anyone you added as an internal app sharing tester can install it from that link.
```

A bundle is read first, and a bundle of another app is refused. An APK is not read: droidless
does not read APKs yet, so it cannot refuse an APK of another app (Google does, because the upload
path names the package). A file that is neither `.aab` nor `.apk` is `[usage]` (exit 64).
`--dry-run` reads the file and sends nothing, and no token is made. After the upload droidless
compares Google's `sha256` with the file's.

The JSON is Google's answer, with `packageName`, `file` and `dryRun` added:

```json
{
  "downloadUrl": "https://play.google.com/apps/test/…",
  "certificateFingerprint": "…",
  "sha256": "9f86d081884c…",
  "packageName": "com.example.app",
  "file": "app-release.aab",
  "dryRun": false
}
```

Whether internal app sharing has to be switched on in the Console first is a point of the
acceptance run.

## `release submit`

The only way to the production track. It checks the release, tells you everything that is wrong at
once, asks, and then sends the release to review.

```bash
droidless release submit --bundle app-release.aab --dry-run
droidless release submit --bundle app-release.aab
droidless release submit --version-code 13 --status inProgress --fraction 0.1 --yes
```

| Option | What it does |
|---|---|
| `--bundle FILE` | The signed bundle to send, unless Play holds it already. |
| `--version-code N` | The code of a bundle that Play holds. Exactly one of the two is required. |
| `--track` | A production track. Default `production`; `wear:production` for Wear OS. |
| `--status`, `--fraction`, `--name` | As for `upload`. |
| `--if-in-review error\|cancel` | What to do when a release is in review. Default `error`. |

`--hold-review` is refused: `submit` exists to send to review. A status of `draft` or `halted`,
from the flag or from `release.status` of `droidless.yml`, is refused too, before any token:
`[usage] release submit sends a release to review, and a draft release is not reviewed — pass
--status completed, or --status inProgress with --fraction` (exit 64). The message names
`droidless.yml` when that is where the status came from.

### The pre-flight

droidless gathers what it needs, runs **every** check whatever the others say, and prints them all.
The checks, in order:

| Id | What it checks | Where |
|---|---|---|
| `manifest-valid` | `play/` has no `store validate` error. | `play/` |
| `listing-pushed` | A push of the text, media and details would change nothing on Play. | Play and `play/` |
| `listing-complete` | Play's listing in its default language has a title, both descriptions, an icon, a feature graphic and at least two screenshots. | Play |
| `data-safety` | `play/data-safety.csv` exists and `play/data-safety.lock` matches it. | `play/` |
| `declarations` | The app's declarations are done. | Console |
| `bundle-package` | The bundle is of this app. | Bundle |
| `bundle-debuggable` | The bundle is not debuggable. | Bundle |
| `bundle-version-code` | The bundle's code equals the code given and is above the highest code on Play; when the bundle is already on Play, or with `--version-code`, above every code in production. | Bundle, Play |
| `bundle-target-api` | The target API reaches [Play's floor](#the-floors) for the track's form factor. | Bundle |
| `bundle-16kb` | The [16 KB rule](#the-16-kb-rule). | Bundle |
| `bundle-arm64` | A bundle with native code has some for `arm64-v8a` ([why](#native-code-for-arm64-v8a)). | Bundle |
| `bundle-signed` | The bundle carries a signature. | Bundle |
| `upload-key` | It is signed with the key registered on Play. | Console |
| `release-notes` | `play/release-notes/` has a file for Play's default language. | `play/` |
| `production-access` | The account may release to production. | Console |

Each check is `{id, ok, severity, message, fix, web, checklist?}`:

```json
{
  "id": "bundle-target-api",
  "ok": false,
  "severity": "error",
  "message": "the bundle targets API 35; Play requires 36 for this track",
  "fix": "set targetSdkVersion to 36 or higher, and build again",
  "web": false
}
```

`ok` is `true`, `false` or `null`. **`null` means "not checked"**. It never counts as passing and it
never fails the pre-flight. A check is `null` when:

- it is a step only the Console can see (`declarations`, `upload-key`, `production-access`: `web` is
  `true` and `checklist` says what to do, see below);
- it has no input: no `play/` directory (`manifest-valid`, `listing-pushed`, `data-safety`,
  `release-notes`), no bundle file, Play's default language unknown (`release-notes`), Play's
  listing not read (`listing-complete`), or a manifest field that is absent or a resource reference
  droidless does not resolve (`bundle-16kb` when `targetSdkVersion` is one or is absent, and only
when the native code would otherwise fail the rule; `bundle-version-code` and
  `bundle-target-api` when theirs is a reference).

With `--version-code` there is no file, so the six checks that read the file are `null`:
`bundle-package`, `bundle-debuggable`, `bundle-target-api`, `bundle-16kb`, `bundle-arm64` and
`bundle-signed`.
`bundle-version-code` still runs: it compares the code with production's, so a code that is
published, approved or in review fails (exit 21) and nothing is committed.

`bundle-signed` passes on a signature file in `META-INF` and says `the signature is not verified`:
Google verifies it on upload. droidless shows the certificate's SHA-256, the whole 95 characters of
it, so you can compare it with the upload key on the Console's app signing page. That page is the
`upload-key` check.

`data-safety` passes when the project sent the file: Play's form cannot be read, and the lock file
is all droidless knows. Its message says so.

The pre-flight fails, with `[release] N checks failed — fix them and run it again` (**exit 21**), if
a check is `ok: false` with severity `error`. A warning, such as a 16 KB failure before 1 February
2027, is shown and does not fail it, unless the run is [strict](#strict-checks).

### The checklists

A check that only the Console can answer carries a checklist:

```json
{
  "title": "Declarations",
  "steps": ["Open …", "Complete every declaration listed there, until each shows as done"],
  "console": "https://play.google.com/console/u/0/developers/5166846112789481355/app-list"
}
```

`console` is the Console address with the developer account; without a developer ID it is
`https://play.google.com/console`. `verify` says how droidless sees the step done afterwards, and
is absent when it cannot. In the human output a line `?` is a check that was not checked.

### What it sends

`submit` sends **only the release**. The listing and the data safety are yours to push first, with
`droidless store push` and `droidless store data-safety push`: they have their own commands, which
show a diff and ask before they delete something. The pre-flight tells you to run them when they
are not up to date. This narrows the design's "sends only what is missing", on purpose.

When no check fails and you agree to `Send version 13 of com.example.app to review on production?`
(`--yes` in CI), `submit` in one edit:

1. sends the bundle, unless Play holds it (reused, as for `upload`);
2. writes the production release with the notes of `play/release-notes/`;
3. commits the edit, which sends it to review.

`sent` in the answer lists `bundle` and `release`, whichever it sent.

### Outcomes and exit codes

```json
{
  "outcome": "submitted",
  "packageName": "com.example.app",
  "track": "production",
  "versionCode": 13,
  "checks": [],
  "sent": ["bundle", "release"],
  "committed": true,
  "sentForReview": true,
  "dryRun": false,
  "declined": false
}
```

| `outcome` | Exit | When |
|---|---|---|
| `submitted` | 0 | Sent to review. |
| `dryRun` | 0 | `--dry-run`, or you answered no (`declined: true`). Nothing was sent. |
| `preflightFailed` | 21 | A check failed. Nothing was sent. |
| `alreadyInReview` | 22 | A release of the track is in review. The JSON is printed first, with no checks. |

Other exits: 23 when it must ask and cannot (`--no-input` without `--yes`), 24 when the release is
already on the track but waits for you to send it for review in the Console
(`[web] version 13 of … waits on production to be sent for review — …` with the Console steps),
20 when Google refuses a request, and 64 for a bad option. With a
[Play Console session](console.md), that last case runs [`release review send`](#release-review-status-and-send-web)
first; droidless does not press Send for review in this version, so it still ends in 24, with the
Publishing overview's checklist when changes wait there.

A release in review stops `submit` unless you pass `--if-in-review cancel`. A commit Google refuses
because changes are in review is exit 22 as well.

### Running it again

`submit` can be run again after a stop. A bundle already on Play is reused. A release already on
the track with the same codes is not written again. A `draft` release and one that Google rejected
(`NOT_APPROVED`) are written again with the status you ask for, so the same code can be sent again
after a rejection; whether Play accepts it is recorded in the acceptance run. A release that is
`NOT_SENT_FOR_REVIEW` and has nothing to write is exit 24. `--dry-run` does not predict that exit.

## `release review status` and `send` `[web]`

```bash
droidless release review status --app com.example.app
droidless release review send --app com.example.app
```

These read Play Console's Publishing overview through the [Play Console session](console.md).
Without one they are exit 24, with the steps to take in the Console.

```text
Managed publishing: off
Last published: 2026-12-01T10:00:00Z
Nothing waits to be sent for review.
```

`status` says whether managed publishing is on, when the app was last published, and whether
changes wait to be sent for review. When the overview shows changes droidless cannot list yet, the
last line is `Changes are waiting in the Publishing overview; droidless cannot list them yet.`

```json
{
  "packageName": "com.example.app",
  "managedPublishing": false,
  "lastPublished": "2026-12-01T10:00:00Z",
  "pending": [],
  "inReview": null,
  "lastRejection": null
}
```

`pending` is `[]` when nothing waits and `null` when changes wait that droidless cannot list.
`inReview` and `lastRejection` are always `null` in this version.

`send` with nothing waiting says `Nothing waits to be sent for review.` and exits 0. With changes
waiting it presses nothing: it stops with exit 24 and the checklist (open the Publishing overview,
press Send for review), with or without `--dry-run`. Sending for review is by hand in this version.

## Play's floors

### `versions.env`

What Google requires lives in one file of the repository, `crates/droidless-core/versions.env`,
which droidless reads when it is built. A floor or a date that Google moves is a one-line change and a new release.

```text
PLAY_TARGET_API=36
PLAY_TARGET_API_WEAR=35
PLAY_TARGET_API_AUTOMOTIVE=35
PLAY_TARGET_API_TV=34
PLAY_TARGET_API_XR=34
PLAY_16KB_TARGET_API=35
PLAY_16KB_FROM=2027-02-01
```

### The floors

Since 31 August 2026 new apps and updates must target API 36. Wear OS and Android Automotive OS
need 35; Android TV and Android XR need 34
([Play's page](https://developer.android.com/google/play/requirements/target-sdk)). The floor is
chosen by the form factor prefix of the track: `wear:`, `automotive:`, `tv:`, `android_xr:`, and
none for a phone. Any other prefix is `[usage]`.

### The 16 KB rule

Apps that target Android 15 (API 35) or higher must support 16 KB memory pages, and from 1 February
2027 an update that does not cannot be released
([Android's page](https://developer.android.com/guide/practices/page-sizes)). droidless checks
what it can see in a bundle, for the two 64-bit ABIs (`arm64-v8a` and `x86_64`) of every module:

- every loadable segment of every `.so` is aligned to at least 16 384 bytes;
- uncompressed native libraries are zip-aligned to 16 KB. In the bundle's `BundleConfig.pb` that
  is `uncompress_native_libraries`: with alignment 16K or 64K it passes; enabled with 4K or
  unspecified it fails; absent or not enabled (the libraries are stored compressed) it passes.

A bundle with no library in those two directories passes: `the bundle has no 64-bit native code`.
The same page's rule for the dynamic section is not checked, because it concerns devices running
the app, not Play's gate. The rule binds only when the target API is at least 35.

The rule has two halves, and the check's message names the one that failed. Fix the half that
failed, or both:

- **Segments** (the `.so` files themselves): build native code with NDK r28 or later, or link it
  with `-Wl,-z,max-page-size=16384`, and update prebuilt libraries to versions built that way.
  Neither Gradle setting below changes a library's segments.
- **Zip alignment** (how the libraries are stored): build with Android Gradle Plugin 8.5.1 or
  later, which aligns uncompressed native libraries to 16 KB, or set `useLegacyPackaging = true` in
  `packaging { jniLibs { … } }`, which stores them compressed, at the cost of a larger install.

Then rebuild.

The reading of an alignment names one of these strings: `compressed`, `aligned16K`, `aligned64K`,
`aligned4K` or `unspecified`.

### Native code for arm64-v8a

Nearly every current phone runs 64-bit ARM code. A bundle whose native libraries sit in
`lib/<abi>/` for other ABIs only (typically `x86_64`, when a prepare step builds for the build
machine's own CPU) is accepted by Play, and then no phone is compatible with it: the Console's
bundle explorer lists "Native platforms: x86_64" and the store says "Your device isn't compatible".
`bundle-arm64` fails when the bundle has native code and none of it is under `lib/arm64-v8a/`:

```
[check] the bundle's native code is built only for x86_64, which no phone runs; it needs arm64-v8a — build the native code for arm64-v8a too (cargo ndk -t arm64-v8a, or dx bundle --target aarch64-linux-android)
```

An `armeabi-v7a` library without an `arm64-v8a` one fails too, because Play requires 64-bit code
beside 32-bit code. A bundle with no native code passes. The ABIs of a bundle are the ones
`droidless builds inspect` lists. A project of `type: cargo` builds `arm64-v8a` by default, so
this mostly catches `type: gradle` projects whose prepare step builds the native code. An app that
really is for x86 only (a Chromebook app, say) cannot pass `release submit`.

### What is an error where

| Where | A target below the floor | A 16 KB failure | No `arm64-v8a` | Strict |
|---|---|---|---|---|
| `upload`, `check` | warning | warning, on every date | warning | error, `[check]` (exit 13) |
| `release create`, `promote` | nothing (no file is read) | nothing | nothing | nothing |
| `release submit` | error | warning before 2027-02-01, error from that day | error | error, `[release]` (exit 21) |

`upload` does not stop a test build for a requirement that Google words for apps and updates
without naming tracks; Google's own answer is the backstop. The date is compared with the UTC date
of the clock.

### Strict checks

A warning in a job log is easy to miss, and a pipeline that ships from CI should not go on past
one. Strict mode turns every bundle check that would only warn into an error, with the same
message and fix:

```yaml
checks:
  strict: true
```

or `--strict` for one run of `check`, `upload`, `release submit` and `run`. The flag and the key
are alike: either one makes the run strict, and the flag cannot turn off a key that is set.

- On `upload` and `check` a target API below the floor, a 16 KB failure and no `arm64-v8a` are
  `[check] <cause> (strict checks) — <fix>` (exit 13), before any token is used and before the
  bundle is sent or kept.
- On `release submit` the 16 KB failure is an error from the first day, so the pre-flight fails
  (exit 21), as it does for a target below the floor already.

Strict is off by default, so a test build is not stopped by a rule Google words for releases. Any
check added later that only warns is covered by it too.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or nothing to send. |
| 10 | `config`: `droidless.yml` or `play/` cannot be read. |
| 13 | `check`: a bundle cannot be read, is debuggable or unsigned, or its version code is wrong or taken; `build:` gives no code. |
| 15 | `upload`: Google refused a request of `upload`. |
| 20 | `account`: no credential, Google refused, a version code Play does not hold, or `play/release-notes/` missing for `release notes`. |
| 21 | `release`: the pre-flight of `submit` failed. |
| 22 | `release`: a release is in review. |
| 23 | `input`: a question that cannot be asked (`--no-input` without `--yes`). |
| 24 | `web`: the release waits for the Console's "send for review". |
| 64 | `usage`: no `--app`, a production track for `upload`, `create` or `promote`, a bundle of another app, a bad status or fraction, a release that cannot be chosen, `--from` equal to `--to`. |
