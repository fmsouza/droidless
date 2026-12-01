# The raw API command (`droidless api`)

`droidless api` sends one request to a Google Play API host, with your service account's
credential, and prints the answer. It is for what no other droidless command does yet, and for
checking that an account works.

```bash
droidless api METHOD PATH [--input FILE] [--paginate] [--dry-run]
droidless api POST PATH --upload FILE [--content-type TYPE] [--resumable] [--input FILE] [--dry-run]
```

`METHOD` is `GET`, `POST`, `PUT`, `PATCH` or `DELETE`, in any case. `PATH` starts with
`/androidpublisher/` or `/upload/androidpublisher/`, or is a whole `https://` URL.

The credential is the first one found ([the order](credentials.md#the-order-a-credential-is-found-in)).
`--developer` picks the stored account when there are several. You need no developer ID when the
credential comes from the environment.

## An example: open an edit, read it, delete it

```bash
droidless api POST /androidpublisher/v3/applications/com.example.app/edits
```

```json
{
  "expiryTimeSeconds": "1796122200",
  "id": "09876543210123456789"
}
```

```bash
droidless api GET /androidpublisher/v3/applications/com.example.app/edits/09876543210123456789
droidless api DELETE /androidpublisher/v3/applications/com.example.app/edits/09876543210123456789
```

A `DELETE` asks first: `Send DELETE /androidpublisher/v3/applications/com.example.app/edits/09876543210123456789? [y/N]`.
`--yes` answers it, and a script without a terminal needs it (without, it is exit 23 and nothing
is sent). Say no and nothing is sent, and the exit code is 0. No other method asks.

An empty answer, such as the one that deletes an edit, prints `{}`.

## The hosts

droidless sends your credential to four hosts, and refuses any other (exit 64, nothing sent):

| Host | The token is made for | Only with |
|---|---|---|
| `androidpublisher.googleapis.com` | the `androidpublisher` scope | any path |
| `www.googleapis.com` | the `androidpublisher` scope | a path under `/androidpublisher/` or `/upload/androidpublisher/` |
| `playdeveloperreporting.googleapis.com` | the `playdeveloperreporting` scope | any path |
| `storage.googleapis.com` | `devstorage.read_only` | any path: Play's bulk report buckets |

A path that starts with `/androidpublisher/` or `/upload/androidpublisher/` means the first host. Anything else needs the whole
URL (`https://playdeveloperreporting.googleapis.com/v1beta1/…`).

The list is short on purpose. A token minted for the Play API opens what the account may do in
your Play Console, so droidless gives it only to Google's hosts for that, whatever the command line
says: a URL that was pasted or generated cannot send it elsewhere. droidless follows no redirect
either. See [Network](security.md#network).

```text
[usage] droidless api accepts only Google Play's API hosts (androidpublisher.googleapis.com, www.googleapis.com, playdeveloperreporting.googleapis.com, storage.googleapis.com) — use a URL under https://androidpublisher.googleapis.com/androidpublisher/
```

## Options

| Option | What it does |
|---|---|
| `--input FILE` | The file is the request body, one JSON document. `-` reads standard input. A file that is not JSON is `[usage] FILE is not JSON — give the request body as one JSON document` (exit 64). |
| `--paginate` | For `GET`. Follows the answer's `nextPageToken` and prints every page, as one JSON array with one document for each page. It stops with an error after 1000 pages, or when a token comes back twice. With another method it is `[usage] --paginate is for GET only — leave out --paginate, or use GET`. |
| `--dry-run` | Prints the request and sends nothing, not even for a token. It asks nothing, `DELETE` included. |
| `--upload FILE` | Uploads the file to an `/upload/` path, with `--input` as its metadata. See [uploading a file](#uploading-a-file). |
| `--content-type TYPE` | The media type of the uploaded file. The default is `application/octet-stream`. |
| `--resumable` | Sends the upload through a resumable session whatever its size. Only with `--upload`. |

```bash
droidless api POST /androidpublisher/v3/applications/com.example.app/edits --input body.json
echo '{"title": "A title"}' | droidless api PATCH /androidpublisher/v3/applications/com.example.app/edits/1/listings/en-US --input -
droidless api GET /androidpublisher/v3/applications/com.example.app/subscriptions --paginate
droidless api DELETE /androidpublisher/v3/applications/com.example.app/edits/1 --dry-run
```

```text
Would send DELETE https://androidpublisher.googleapis.com/androidpublisher/v3/applications/com.example.app/edits/1.
```

Under `--json` a dry run is `{"dryRun": true, "method": "DELETE", "url": "https://…"}`. A `DELETE`
you decline is `{"dryRun": false, "sent": false}`. In `--dry-run`, a purchase token in a path is
shown as `<redacted>`, as [everywhere else](security.md#network).

## Uploading a file

Some Play methods take a file: a bundle, an APK, a mapping file. Their paths start with
`/upload/androidpublisher/`. `--upload` sends the file there.

```bash
droidless api POST /androidpublisher/v3/applications/com.example.app/edits
droidless api POST /upload/androidpublisher/v3/applications/com.example.app/edits/09876543210123456789/bundles --upload app.aab --resumable
droidless api PUT /androidpublisher/v3/applications/com.example.app/edits/09876543210123456789/tracks/internal --input release.json
droidless api POST /androidpublisher/v3/applications/com.example.app/edits/09876543210123456789:commit
```

The four calls open an edit, upload a bundle to it, put the bundle in a draft release on the
internal track, and commit. (`release.json` has `status: draft` and the new version code.)
`--upload` needs `POST` and a path that starts with `/upload/`, and refuses `--paginate`
(`[usage] --paginate does not go with --upload — leave out --paginate`).

- **How the file goes.** A file up to 5 MiB goes in one request: as it is, or, with `--input`,
  as a `multipart/related` body of the metadata and the file. A larger file, or any file with
  `--resumable`, goes in a resumable session: droidless asks Google for a session, then sends the
  file in chunks of 8 MiB, and after a failed chunk it asks where Google stopped.
- **The session's address is checked.** Google answers the first request with an address to send
  the file to. droidless sends the file there only when the address is on the host of the first
  request and under `/upload/`. Anything else is
  `[account] … answered with an upload address droidless does not use (<host>)` (exit 20), and
  nothing more is sent. See [Network](security.md#network).
- **The SHA-256 is checked.** When Google's answer has a `sha256`, droidless compares it with the
  SHA-256 of your file. If they differ it is `[account] Google stored a file whose SHA-256 differs
  from app.aab — discard the edit and upload it again` (exit 20).
- **`--content-type`** must be one line. A line break in it is exit 64 and nothing is sent.

Under `--dry-run` nothing is sent. The file is only opened to measure it, and the document says
which way it would go (`protocol` is `media`, `multipart` or `resumable`):

```json
{"dryRun": true, "method": "POST", "upload": {"bytes": 4194304, "file": "app.aab", "protocol": "media"}, "url": "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/…"}
```

To download a file, use the command made for it, such as
[`builds download`](builds.md#builds-download): `api` holds an answer in memory.

## What it prints

The answer's JSON, with its keys sorted and two spaces of indent, on stdout. Everything else (the
question, `--verbose` and errors) goes to stderr. Google's own field names are kept. So with or
without `--json` you get the same document, and a script can read it with `jq`.

An answer that is not JSON is written as it is, byte for byte. `api` holds the whole answer in
memory and refuses one over 64 MiB, so it is not a way to download large files. With `--json` it is refused, since `--json` promises one JSON document:
`[account] the answer is not JSON — leave out --json` (exit 20).

## When Google refuses

A status that is not 2xx is `[account] <method> <path> answered <status> <Google's status> (<reason>): <Google's message> — <fix>`. The fix depends on the status:

| Status | Fix |
|---|---|
| 401 | the credential was refused; check it with `droidless auth status`. droidless has already asked for a new token and tried once more. |
| 403 | the account lacks a permission, named when Google names it; grant it in Play Console under Users and permissions. When Google says the API is off in the project, it says to run `droidless cloud bootstrap`. |
| 404 | check the name, and that the account was given access to it |
| 409 | it changed meanwhile; run the command again |
| 429 | Google's quota is used up; wait, then run it again |
| 5xx | Google failed; run it again later |
| other | check the request's name, parameters and body |

A purchase token in the path (`…/tokens/{token}`) is never in the error, nor is one Google's
message echoes.

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or you declined the `DELETE`. |
| 10 | `config`: the credential found is not a service account key or a workload identity file, or `DROIDLESS_WIF_PROVIDER` is set without `DROIDLESS_WIF_SERVICE_ACCOUNT`. |
| 20 | `account`: no credential, or Google refused, or a redirect, or a network failure (a timeout, TLS, a host that is not found), or the answer is not JSON under `--json`, or an upload's session address or SHA-256 is not what droidless accepts. |
| 23 | `input`: a `DELETE` would ask under `--no-input`, `DROIDLESS_NO_INPUT=1` or without a terminal. Pass `--yes`. |
| 64 | `usage`: an unknown method, a host that is not Google Play's, a body that is not JSON, `--paginate` without `GET` or with `--upload`, `--upload` without `POST` and an `/upload/` path, a content type with a line break, or several stored credentials fit and no `--developer` says which. |
