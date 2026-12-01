# The generated Play API (for maintainers)

droidless does not write the Play Developer API calls by hand. A generator reads Google's
description of the API and writes them. This page is for people who work on droidless.

## The pin

`api/androidpublisher-v3.json` is Google's discovery document for the Android Publisher API, v3,
in a fixed form: keys sorted, two spaces of indent, a newline at the end. It is the one source
of the generated code. Its `revision` field says which version of Google's document it is.

| Command | What it does |
|---|---|
| `just pin-api` | Fetches Google's current document (public, no credential), writes it to `api/` in that form, then runs `just gen-api`. |
| `just gen-api` | Writes the generated code, `crates/droidless-play/src/generated/`, from the pin, and formats it with `rustfmt`. |
| `just gen-api-check` | Generates into a temporary directory and compares it with what is committed. It fails when they differ. |

`just gen-api-check` is part of `just check`, and runs in CI's `hygiene` job.

## What is generated and what is written by hand

Generated, in `crates/droidless-play/src/generated/`:

- a Rust type for each schema (`types.rs`), and for each resource a module with one function per
  method (`generated::edits::tracks::create`);
- the shape of each answer, which `live-check` compares with what Google sends (`shapes.rs`).

By hand, in `crates/droidless-play/src/`:

- `call.rs`: what a call is, and how path segments are encoded;
- `client.rs`: `Play`, which sends a call, follows pages, uploads and downloads;
- `edit.rs`: the [edit lifecycle](edits.md);
- `wire.rs`: the enum macro and the secret printing helpers;
- `shape.rs`: finds the fields Google sent that the pin lacks;
- `reporting.rs`: the Reporting API's `apps.search`, the one call of a second API.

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

## The drift issue

Every night `.github/workflows/api-drift.yml` fetches Google's live document and compares it with
the pin. It needs no credential. A difference is not a failure: it opens one issue labelled
`api-drift`, or adds a comment to the one that is open. The issue lists the methods and schemas
that were added and removed, and the two revisions. You can run it yourself from the Actions tab
(`workflow_dispatch`); when nothing changed it opens no issue.

To answer an issue:

1. Run `just pin-api`. It fetches the new document and regenerates.
2. Read the diff of `api/` and of the generated code. A removed method or a changed field is
   something a command may use: `just check` says so when it stops compiling.
3. Open a pull request. Close the issue with it.

## `live-check`

`droidless live-check --app <package> --developer <id>` is a hidden command (it is not in
`--help`). It reads from a real account and names what Google answers that the pin does not
know. It never changes anything.

```bash
droidless live-check --app com.example.app --developer 5166846112789481355
```

It runs these checks, each one `ok` or `FAIL` with a message: `apps.search`; in one edit that
it then deletes, `edits.details.get`, `edits.tracks.list`, `edits.testers.get`
(the `internal` track), `edits.bundles.list` and `edits.apks.list`; then, after the edit is
deleted, `generatedapks.list` for the highest bundle (skipped when the app has no bundle),
`users.list` and `reviews.list`.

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
