# The generated Play APIs (for maintainers)

droidless does not write the Google Play API calls by hand. A generator reads Google's description
of each API and writes them. This page is for people who work on droidless.

## The pins

Two of Google's discovery documents are pinned in `api/`, each in a fixed form: keys sorted, two
spaces of indent, a newline at the end. They are the one source of the generated code. Each one's
`revision` field says which version of Google's document it is.

| Pin | The API | Generated into |
|---|---|---|
| `api/androidpublisher-v3.json` | The Play Developer API (Android Publisher), v3 | `crates/droidless-play/src/generated/` |
| `api/playdeveloperreporting-v1beta1.json` | The Play Developer Reporting API, v1beta1: vitals, anomalies and errors | `crates/droidless-play/src/generated/reporting/` |

The generator picks a **profile** by the document's `name`. A profile says where the document is
pinned, the host its calls go to (which must equal the document's `rootUrl`), the module it is
written into, and the prefixes its schema names lose. The publisher profile strips nothing; the
reporting one strips `GooglePlayDeveloperReportingV1beta1` and `GoogleType`, so
`GooglePlayDeveloperReportingV1beta1ErrorIssue` is `ErrorIssue`. A document with another name is
refused.

| Command | What it does |
|---|---|
| `just pin-api` | Fetches Google's current documents, both of them (public, no credential), writes them to `api/` in that form, then runs `just gen-api`. |
| `just gen-api` | Writes the generated code from both pins, the reporting code into `generated/reporting/`, and formats it with `rustfmt`. |
| `just gen-api-check` | Generates both into a temporary directory and compares them with what is committed. It fails when they differ. |

`just gen-api-check` is part of `just check`, and runs in CI's `hygiene` job.

## What is generated and what is written by hand

Generated, in `crates/droidless-play/src/generated/` and, for the Reporting API,
`generated/reporting/`:

- a Rust type for each schema (`types.rs`), and for each resource a module with one function per
  method (`generated::edits::tracks::create`, `generated::reporting::vitals::crashrate::get`);
- the shape of each answer, which `live-check` compares with what Google sends (`shapes.rs`).

Every generated file's header names the pin it came from.

By hand, in `crates/droidless-play/src/`:

- `call.rs`: what a call is, the API hosts it goes to, and how path segments are encoded;
- `client.rs`: `Play`, which sends a call, follows pages, uploads and downloads;
- `edit.rs`: the [edit lifecycle](edits.md);
- `wire.rs`: the enum macro and the secret printing helpers;
- `shape.rs`: finds the fields Google sent that the pin lacks;
- `money.rs`: prices as text (`4.99 USD`), and a catalog file's values checked against the pinned
  schemas;
- `reporting.rs`: the Reporting API's `apps.search` through its generated call, every page;
- `bucket.rs`: the two Cloud Storage reads of the [report bucket](reports.md). Google publishes no
  Play document for them, so they are written by hand.

**Generated code is never edited by hand.** A change goes to the generator
(`crates/droidless-play-gen/src/`) or to the pin. Every generated file starts with a header that
says so, and lanekeep's `droidless/generated-header` rule refuses a file without it.

## What a generated function is

A function builds a `Call` and does no I/O. `Play` sends it. Its arguments are the path parameters,
then the required query parameters, then the body, then a `Params` struct for the optional query
parameters. A method that takes media is marked, and `Play::upload` sends it. A method that
downloads media is sent as a download.

## The naming rules

- Fields and functions are snake case: `batchGet` is `batch_get`; `APIKey` is `api_key`. A word
  that is a Rust keyword becomes a raw identifier: `type` is `r#type`. A name that starts with a
  digit gets a `v`.
- Types and enum variants are Pascal case: `inProgress` is `InProgress`;
  `CANCEL_IN_REVIEW_AND_SUBMIT` is `CancelInReviewAndSubmit`; a value that starts with a digit gets `V`.
- Every field is an `Option`, so a field Google leaves out is not an error.
- A number Google sends as a string (`int64`, a time, a duration) stays a `String`.
- Every enum has a variant `Unlisted(String)`, so a value Google adds later round-trips.
- Every struct keeps the fields the pin does not list in `unknown_fields`, so reading and writing
  back does not drop them.
- A field named like a secret (a token, a key) is a `Secret`. See
  [Security](security.md#network).

## The drift issues

Every night `.github/workflows/api-drift.yml` fetches Google's live documents and compares each
with its pin. It needs no credential. A difference is not a failure: it opens one issue for that
document, or adds a comment to the one that is open. Each document has its own label, so the two
never share an issue:

| Pin | Label | Title of a new issue |
|---|---|---|
| `api/androidpublisher-v3.json` | `api-drift` | `The Play API changed (revision <live revision>)` |
| `api/playdeveloperreporting-v1beta1.json` | `api-drift-reporting` | `Reporting API drift (revision <live revision>)` |

The issue lists the methods and schemas that were added and removed, and the two revisions. A
comment is added only when the summary changed since the last one. You can run the workflow
yourself from the Actions tab (`workflow_dispatch`); when nothing changed it opens no issue.

To answer an issue:

1. Run `just pin-api`. It fetches both documents and regenerates.
2. Read the diff of `api/` and of the generated code. A removed method or a changed field is
   something a command may use: `just check` says so when it stops compiling.
3. Open a pull request. Close the issue with it.

## `live-check`

`droidless live-check --app <package> --developer <id>` is a hidden command (it is not in
`--help`). It reads from a real account and names what Google answers that the pin does not
know. It never changes anything. With `--web` it checks the Play Console's pages instead of the
API ([the Play Console steps](console.md#live-check---web)).

```bash
droidless live-check --app com.example.app --developer 5166846112789481355
```

It runs these checks, each one `ok` or `FAIL` with a message, in this order:

1. `apps.search`, of the Reporting API: the account sees the app;
2. in one edit that it then deletes: `edits.details.get`, `edits.listings.list`,
   `edits.images.list` (the icon of the default language; skipped without one),
   `edits.tracks.list`, `edits.testers.get` (the `internal` track), `edits.bundles.list` and
   `edits.apks.list`;
3. after the edit is deleted: `generatedapks.list` for the highest bundle (skipped when the app has
   no bundle), `users.list`, `reviews.list`, and `releases.list` of the `internal` track;
4. `catalog`: `monetization.subscriptions.list` and `monetization.onetimeproducts.list`, one check;
5. `vitals`: the Reporting API's crash rate metric set (`vitals.crashrate.get`).

```json
{
  "checks": [
    { "id": "edits.tracks.list", "ok": true, "changed": [], "message": "the answer has the shape droidless knows" }
  ],
  "ok": true
}
```

A check fails when the answer does not fit droidless's type, or Google sent a field the pin does
not list. Those are in `changed`, as paths from the answer: `.` joins a field to its parent, `[]`
follows an array and `{}` follows a map, so `tracks[].releases[].newThing` and `listings{}.badge`.
When any check fails, the exit code is 20 (`[account] live-check found 1 problem(s) — see the
checks above`) after the document is printed. A `FAIL` with a field in `changed` is the sign that
Google changed the API before the nightly check saw it: run `just pin-api`.
