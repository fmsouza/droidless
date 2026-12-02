# Reviews (`droidless reviews`)

`reviews` reads what people wrote about your app on Google Play, and replies to them.

```bash
droidless reviews list --app com.example.app
droidless reviews show <review id> --app com.example.app
droidless reviews reply <review id> --text "Thanks, this is fixed in 1.3." --app com.example.app
```

All of them take `--app <package>`. `--developer` picks the stored account when there are several.

**Only the last week's reviews come back.** That is all the API gives: an older review is not in
`list`. Replies are at most 350 characters.

## `reviews list`

Every review Google returns, over all pages. A line has the review's ID, its stars and the start
of the text.

```text
gp:AOqpTOE…  5★  Works well, thank you
gp:AOqpTOF…  2★  Crashes when I open the camera
```

An app with no review from the last week prints `Google returned no reviews from the last week.`

```json
{
  "packageName": "com.example.app",
  "reviews": [
    {
      "reviewId": "gp:AOqpTOE…",
      "authorName": "A person",
      "comments": [
        { "userComment": { "starRating": 5, "text": "Works well, thank you" } }
      ]
    }
  ]
}
```

`--translate <language>` (such as `en_US`) has Google translate the reviews.

## `reviews show`

One review, as Google sends it. A line like the list's, then `your reply of <time>` when you have
replied. It takes `--translate` too.

## `reviews reply`

Replies to a review. The reply is `--text`, or the content of `--file` (not both). The ends are
trimmed. An empty reply, or one over 350 characters, is refused before anything is sent
(`[usage] the reply has 400 characters and Google takes 350 — shorten the reply to 350
characters`, exit 64); so is no `--text` and no `--file`, and a file that is not UTF-8 text
(`[usage] reply.txt is not UTF-8 text — save it as UTF-8`), since the public would read each
byte droidless could not decode as a replacement character (U+FFFD).

When you already replied, a new reply **replaces** yours. droidless reads the review first and
asks: `Replace your reply of 2026-12-01T09:00:00Z? [y/N]`. `--yes` answers it. Without a
terminal, or under `--no-input`, it is exit 23 and nothing is sent. Say no and nothing is
sent, and the exit code is 0. `--dry-run` reads the review and sends nothing. It asks no question of its own. The one thing it may ask is the vault's passphrase, once, when the API credential is in a [locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`, `DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.

Under `--json` every outcome has the same keys. `changed` is `true` only when the reply was sent,
`dryRun` says whether it was a dry run, and `result` is Google's answer (`null` when nothing was
sent). It is the inner `result` of Google's reply, so a top-level key Google adds to its answer
is not shown:

```json
{
  "reviewId": "gp:AOqpTOE…",
  "replyText": "Thanks.",
  "replaces": true,
  "changed": true,
  "dryRun": false,
  "result": { "replyText": "Thanks.", "lastEdited": { "seconds": "1764579600" } }
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done, or you declined the question. |
| 10 | `config`: the credential found is not a service account key or a workload identity file, or the `--file` cannot be read. |
| 20 | `account`: no credential, or Google refused (an unknown review, an older one, a reply it does not take). |
| 23 | `input`: `reply` would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 64 | `usage`: no `--app`, a review ID that holds `/` or `..`, no reply, one that is empty or too long, or a `--file` that is not UTF-8. |
