# The listing as files (`droidless store`)

`store` keeps your app's Play listing as files in a `play/` directory of your project: the texts,
the images, the contact details and the data safety form. You edit them like code, review them in
git, and send them to Play.

New to droidless? [Get started](get-started.md) first: it sets up the service account these
commands use.

```bash
droidless store validate
droidless store pull --app com.example.app
droidless store push --dry-run
droidless store push
droidless store data-safety pull --from export.csv
droidless store data-safety push
```

Every command also takes `--json`, which prints one JSON document on stdout. Texts that come from
Google are shown there as Google sent them; only the human output is cleaned of control and
direction characters.

`--config <overlay>` is read instead of `--project`: the app is the overlay's, and `play/` is the
`play/` beside the overlay file, never one in the app's source ([overlays](overlays.md#play-beside-the-overlay)).
It conflicts with `--project` (`[usage]`, exit 64).

## The `play/` directory

```text
play/
  app.yml
  media.lock
  data-safety.csv
  data-safety.lock
  release-notes/
    en-US.txt
  listings/
    en-US/
      title.txt
      short_description.txt
      full_description.txt
      video_url.txt
      icon.png
      feature_graphic.png
      tv_banner.png
      screenshots/
        phoneScreenshots/
          01-home.png
          02-settings.png
        tenInchScreenshots/
          01-home.png
    fr-FR/
      title.txt
```

- **`listings/<language>/`** is one language of the store listing. The name is a Play language
  code: two or three lower-case letters, then an optional region of two capitals or three digits
  (`en-US`, `es-419`, `fil`). Any other name is a validate error.
- **The texts** are `title.txt`, `short_description.txt`, `full_description.txt` and
  `video_url.txt`. A file you leave out is not managed: push does not change that field on Play.
- **The images** are `icon`, `feature_graphic` and `tv_banner` (one file each, with the extension
  `png`, `jpg` or `jpeg`), and the screenshots in `screenshots/<type>/`. The types are
  `phoneScreenshots`, `sevenInchScreenshots`, `tenInchScreenshots`, `tvScreenshots` and
  `wearScreenshots`. A directory under `screenshots/` with another name is a validate error.
  Every file inside a `screenshots/<type>/` directory is read as a screenshot, so `notes.txt`
  there is a validate error, not a kept file; and a pull that changes that group removes it,
  after the question.
- **`release-notes/<language>.txt`** holds the notes of a release. `store` checks their length,
  and does not send them: [`upload`, `release create`, `release promote`, `release notes` and
  `release submit`](release.md) do. `promote` copies the notes of the release it copies.
- **`app.yml`** is the app's own settings ([below](#appyml)).
- **`data-safety.csv`** is the data safety form, as Play Console exports it.
- **`media.lock`** and **`data-safety.lock`** are bookkeeping ([below](#the-two-lock-files)).
- Anything else is kept as it is. A file inside `listings/<language>/` that droidless does not
  read is a validate warning, and pull never removes it (a file inside `screenshots/<type>/` is
  the exception above). A name that starts with a dot is
  ignored. A symlink anywhere in `play/` is refused.

`products/` and `subscriptions/` hold the app's one-time products and subscriptions, one `.yml`
file per item: [products and subscriptions](monetization.md). They are read only when `--only`
names them, or when their directory exists, so the first pull that brings them in is
`droidless store pull --only products,subscriptions`.

### Which app

`--app` wins. Without it, the package comes from `droidless.yml` in the project, then from
`package` in `play/app.yml`. When the two files name different packages, that is an error
(`droidless.yml is for … but play/app.yml is for …`). `store push` and `store pull` also refuse an
`--app` that differs from `play/app.yml`'s `package`: a listing sent to the wrong app is the worst
mistake here. If you keep one listing for two packages, leave `package` out of `app.yml`.

### Order is display order

Screenshots are shown on Play in the order they were uploaded, and droidless uploads them in file
order. Name them `NN-name.png` (`01-home.png`, `02-settings.png`). Files sort by their bytes, not
by number: `9-a.png` sorts after `10-b.png`, so keep two digits.

### Text rules

Before droidless compares or counts a text, it normalises it: a UTF-8 byte order mark is dropped,
Windows line breaks (`\r\n`) become `\n`, and line breaks at the end are dropped. The same is done
to Play's value. So an editor's final newline, or a Windows checkout, never makes a difference.
Pull writes the value plus one `\n`.

The limits count characters (Unicode scalar values), after that:

| File | Limit | Over it |
|---|---|---|
| `title.txt` | 30 | error; an empty title is an error too |
| `short_description.txt` | 80 | error |
| `full_description.txt` | 4000 | error |
| `release-notes/<language>.txt` | 500 | error |

A file that is not UTF-8 is an error. A `video_url.txt` that is not an `https` YouTube address
(`youtube.com`, `www.youtube.com`, `m.youtube.com` or `youtu.be`) is a warning.

### Image rules

Only PNG and JPEG files are sent. droidless reads the format and the size from the file's first
bytes, not from its name.

- **Errors:** the file is not a PNG or JPEG image; it is over 15 728 640 bytes; there are two
  `icon` files (or two of another single image) in one language.
- **Warnings** (from Google's help pages; Google's answer to a push is the final word):
  - icon: not 512×512, not a PNG, over 1 MiB;
  - feature graphic: not 1024×500, or with transparency;
  - TV banner: not 1280×720;
  - screenshots: with transparency; a side outside 320 to 3840 pixels; a long side more than twice
    the short side; over 8 MiB; more than 8 in one type; for `wearScreenshots`, not square.

## `app.yml`

```yaml
package: com.example.app
defaultLanguage: en-US
contact:
  email: support@example.com
  website: https://example.com
  phone: "+15555550100"
```

`defaultLanguage` and `contact` are the app's details. Push sends the ones you wrote that differ
from Play's. A key you leave out is not managed. A `defaultLanguage` with no `listings/<language>/`
directory is a warning.

`type`, `category`, `tags`, `managedPublishing`, `pricing`, `availability` and `declarations` are
the keys the Play Console holds alone ([the `[web]` parts](#the-web-parts)). With a
[Play Console session](console.md), `category`, `tags` and `declarations` are read, and the
declarations written; droidless does not manage the others yet.

```yaml
category: TRAVEL_AND_LOCAL   # the Console's category ID
tags: [travel-guide, maps-and-navigation, weather]
```

`category` is the Console's ID of the category: its English name with `&` spelled `AND`, in capitals,
words joined by `_` ("Travel & Local" is `TRAVEL_AND_LOCAL`). A tag is droidless's slug of its
English name: `&` spelled `and`, in lower case, words joined by `-` ("Maps & Navigation" is
`maps-and-navigation`). With a Play Console session, pull writes both from the Console, and keeps
the Console's tag list in `console/tags.json` under droidless's cache directory. `store validate`
checks `tags` against that list: a tag not on it is an error that names the three nearest; before
any session has read the list, it warns `tags not checked: no tag list read yet`. droidless does
not set the category or the tags: push lists a change as a step by hand that names the English
names to pick.

### `declarations`

The App content declarations, in droidless's own names. A key you leave out is not managed.

```yaml
declarations:
  privacyPolicy: https://example.com/privacy
  ads: false
  appAccess:
    restricted: true
    logins:
      - name: Reviewer
        username: review@example.com
        passwordSecret: DROIDLESS_DEMO_PASSWORD   # a store entry or variable; never the value
        instructions: Sign in with these details.
  targetAudience:
    ages: [18+]            # 5-, 6-8, 9-12, 13-15, 16-17, 18+
    appealsToChildren: false
  advertisingId: false
  governmentApp: false
  financialFeatures: []    # [] is none
  healthFeatures: []
  news: false
  contentRating:
    email: rating@example.com
    category: utility      # the IARC category
    answers: content-rating.yml
```

| Key | What push does with a session |
|---|---|
| `privacyPolicy` | Writes it. |
| `ads`, `advertisingId`, `governmentApp` | Writes `false`. `true` is a step by hand. |
| `financialFeatures`, `healthFeatures` | Writes `[]` (none). A named feature is a step by hand. The names are the Console's choices in lower case, such as `banking`, `money_transfer`, `activity_tracking` or `other`; `store validate` names them all. |
| `targetAudience` | Writes `ages: [18+]` with `appealsToChildren: false`. Other ages are a step by hand. |
| `appAccess` | Writes whether access is restricted, and adds a new login, with its password from the store entry or variable `passwordSecret` names (default `DROIDLESS_DEMO_PASSWORD`, or its `_FILE` form), looked up before anything is sent: a missing one stops the push (exit 10). Changing or removing a login the Console holds is a step by hand. |
| `news` | A step by hand. |
| `contentRating` | Read only: the rating is compared, and the questionnaire is a step by hand when the Console holds no submitted rating. `answers` is always `content-rating.yml`, a file beside `app.yml` with the answers. |

Every value written is read back. The Console never shows a reviewer's password again, so
`store pull` leaves `passwordSecret` as it is in the file, and the read-back checks every field of
a login but the password. `--resend-logins` lists each login the Console holds as a step by hand,
to enter its password again; `--resend-rating` lists the questionnaire although a rating is
submitted. A choice the Console holds that droidless cannot name is never overwritten: push lists
it as a step by hand, and pull leaves the key as written, with a note. [What is never
automated](console.md#what-is-never-automated) has the whole list.

Pull writes `package` on its first pull, and `defaultLanguage` and `contact` from Play. It
rewrites `app.yml` only when one of those values changed; otherwise the file's bytes stay. A
rewrite **loses the comments** in the file.

## `store validate`

```bash
droidless store validate
droidless store validate --only text,media
```

Checks `play/` against the rules above. It reads files only: it sends no request and needs no
credential. `--only` limits the check to some [parts](#--only).

```text
warning  play/listings/en-US/screenshots/phoneScreenshots/02-settings.png  is 1080×3000; Play asks for a long side of at most twice the short side
error  play/listings/en-US/title.txt  title is 34 characters; Play allows 30
```

```json
{
  "ok": false,
  "findings": [
    {
      "severity": "error",
      "part": "text",
      "path": "play/listings/en-US/title.txt",
      "message": "title is 34 characters; Play allows 30"
    }
  ]
}
```

`part` is `null` for a finding that belongs to no part. A finding is an `error` or a `warning`.

**Valid means no errors.** With warnings only, validate lists them, still ends with
`play/ is valid.`, and exits 0. Exit 20 is for errors: the findings are printed, and the command
ends with `[listing] play/ has 1 problem(s) — fix them, then run droidless store validate again`.
`store push` runs the same check first and prints the warnings.

## `store pull`

```bash
droidless store pull --app com.example.app
droidless store pull --dry-run
```

Writes Play's listing into `play/`: every language's texts, every image, and `app.yml`, and,
when those parts are read ([`--only`](#--only)), the products and subscriptions
([monetization](monetization.md#store-pull)). Use it to start from what Play has, and to take back
a change someone made in Play Console.

```text
~ play/listings/en-US/full_description.txt
+ play/listings/fr-FR/title.txt
- play/listings/de-DE/icon
Pulled 3 change(s) into play/.
```

Each line is a change to a local file or group of files: `+` made, `~` replaced, `-` removed.
`play/ already matches Play.` means nothing differs.

- **It asks before it loses local work.** When pull would replace or remove a file that differs
  from Play, it lists them and asks `Replace or remove 2 local file(s) that differ from Play?
  [y/N]`. `--yes` answers it. Without a terminal, or under `--no-input`, it is exit 23 and nothing
  is written. Say no and nothing is written, the exit code is 0 and the answer is `Changed
  nothing.`. A file pull would make new needs no question.
- **It keeps what it does not own.** Files that are not texts, images, `app.yml` or `media.lock`
  (your notes, `data-safety.csv`, `data-safety.lock`, a `release-notes/` directory) stay. A language that is not on
  Play is removed, after the question.
- **`--dry-run`** reads Play and writes nothing. It lists the changes and ends with `Would pull 3
  change(s) into play/.` It does not remove a leftover `.partial` of an earlier pull either; that
  waits for a real pull.
- **Images** come from the address Play gives, which is on `*.googleusercontent.com`, with `=s0`
  added to ask for the original size. droidless sends no token there and takes at most 15 MiB per
  image ([security](security.md#network)). The file is named `NN-<8 hex of its hash>.png` (or `.jpg`)
  for a screenshot, `icon.png` and so on for a single image. A file you already have that is the
  same image keeps its name after the number. An image in another format than PNG or JPEG is not pulled, with a warning.
  Play lists an image's address as a preview, so a copy may be re-encoded: see
  [`media.lock`](#the-two-lock-files).
  **A skipped image is not in `play/`**, so the next push sees a shorter group than Play's and
  asks to delete Play's image; `--yes` deletes it. Keep the image by hand, or answer no.
  A language Play lists that is not a valid language code (it could not name a directory) makes
  push and pull stop with an `[account]` error.
- **Images without a hash.** When Play lists an image of a group with no SHA-256, droidless leaves
  that group alone, on pull and on push, and says so under `notChecked`.
- **Data safety.** Pull cannot read the form: the Play API has no read for it. It lists
  `data-safety` under `notChecked` (unless `--only` leaves it out). See [`data-safety pull`](#store-data-safety-pull).

The new tree is written beside `play/` as `play.<8 hex>.partial`. Then `play/` is renamed to
`play.<8 hex>.old`, the partial tree is renamed to `play/`, and the old tree is removed. A failure
while writing removes the partial tree and leaves `play/` as it was. If the old tree cannot be
removed, the error says `play/` already holds Play's listing and names the `.old` to delete; if
the second rename and its undo both fail, the error says your listing is in the `.old` and to
rename it back to `play`.

If a pull is stopped, it leaves something behind:

- **`play.<hex>.partial` while `play/` exists:** the tree was never put in place. The next pull
  removes it itself and says `Removed the unfinished pull play.<hex>.partial.`
- **A `.old`, or a `.partial` with no `play/`:** the next pull refuses, with `[config] a pull that
  stopped half-way left play.<hex>.old — check what it holds, move it away, then run droidless
  store pull again` (exit 10). The error names the first leftover in sorted order, which may be
  the `.partial`. What to do depends on what is there:
  - `play/` is missing and a `.old` exists: the pull stopped between its two renames, and the
    `.old` directory is your listing. Rename it back to `play`. Delete a `.partial` that is also
    there.
  - A `.old` sits next to an existing `play/`: the new tree is in place, and the `.old` is a stale
    copy that was not removed. Delete it.
  - A `.partial` with no `play/` and no `.old`: it may be incomplete. Delete it.

  Then run pull again.

Pull copies files one by one. It does **not carry empty directories or file modes** into the new
`play/`: a directory with no files in it, and an executable bit, are lost on the first pull.

```json
{
  "packageName": "com.example.app",
  "items": [
    { "path": "play/listings/en-US/full_description.txt", "action": "update", "part": "text" }
  ],
  "notChecked": [
    {
      "part": "data-safety",
      "reason": "the Play API cannot read the data safety form",
      "console": "Play Console › Policy and programs › App content › Data safety"
    }
  ],
  "warnings": [],
  "removed": [],
  "dryRun": false,
  "changed": true
}
```

`action` is `create`, `update` or `delete`. A group of images is its directory
(`play/listings/en-US/screenshots/phoneScreenshots`), a single image its name without the
extension (`play/listings/en-US/icon`), as the extension is known only after the download.
`removed` names the unfinished pulls this run deleted. `changed` is `true` when `play/` was
replaced.

## `store push`

```bash
droidless store push --dry-run
droidless store push
```

Sends what differs between `play/` and Play. In this order, it:

1. validates `play/` (errors stop it before anything is read from Google);
2. opens an [edit](edits.md) and reads Play's side;
3. works out the plan and shows it as a diff;
4. with `--dry-run`, deletes the edit and stops. `--dry-run` only reads;
5. asks, only when the plan deletes something, or deactivates a base plan, offer or purchase
   option;
6. sends the changes, **in one edit and one commit** ([edits](edits.md)), in this order: the
   listings' texts, the details, the images, the deletions;
7. then sends `data-safety.csv` when it changed;
8. then sends the products and subscriptions, which are not part of an edit
   ([how](monetization.md#what-is-sent)).

Play's products and subscriptions are read in step 2 too, before the edit opens, when those parts
are read ([`--only`](#--only)).

droidless sends only what differs, so a pull followed by a push sends nothing:
`Nothing to send.` The exception is a pull that skipped an image (see [`store pull`](#store-pull)): the next
push sees the group as shorter. When nothing differs but Play holds something `play/` lacks, or
something could not be checked, the output lists it under `On Play only` or `Not checked`
instead of `Nothing to send.`

### The diff

```text
Changes to com.example.app:
~ details app.yml
    contactEmail: "old@example.com" -> "support@example.com"
~ text listings/en-US
    fullDescription:
        …
      - Track your habits with a friend.
      + Track your habits, alone or with a friend.
        …
+ text listings/fr-FR
    title: (none) -> "Mon app"
~ media listings/en-US/screenshots/phoneScreenshots
    2: sha256 3f2a9c81d0e4 -> 02-settings.png
~ data-safety data-safety.csv (compared with play/data-safety.lock; the API cannot read the form)
    sha256: sha256 3f2a9c81d0e4 -> sha256 77b1e0a4c9d2
On Play only (kept; --prune deletes them):
  text listings/ja-JP
Not checked:
  settings: needs a Play Console session (droidless auth login) (Play Console › Grow users › Store presence › Store settings, and Publishing overview)
Note: left out without a Play Console session: settings — droidless auth login
Dry run: nothing was sent.
```

- `+` is new on Play, `~` is a change, `-` is a deletion.
- A text that has several lines, or more than 80 characters, is shown as a line diff: the lines
  that differ, with `-` and `+`, and each run of equal lines as `…`.
- An image group lists each position that differs: `2: <what Play has> -> <your file>`.
- The last line says `Dry run: nothing was sent.`, or that the commit sends the changes to review
  (or, with `--hold-review`, that it keeps them out of review).

### Changes that go to review

The commit sends the changes to review, as in Play Console. `--hold-review` commits them without
sending them to review. `--if-in-review error|cancel` says what to do when changes are already
in review. Both are explained in [edits](edits.md).

### What it deletes, and `--prune`

Without `--prune`, nothing that exists only on Play is deleted: a language Play has and `play/`
lacks, or a group of images you have no file for, is listed under `On Play only` and kept.
`--prune` deletes them, and asks first.

A group of images that you shrink (Play has an image at a position your files lack) asks too,
without `--prune`: the directory owns the group.

The question is `Delete 3 item(s) that exist only on Play? [y/N]`. `--yes` answers it. Without a
terminal, or under `--no-input`, it is exit 23 and nothing is sent. Say no and nothing is sent,
the exit code is 0 and the answer is `Sent nothing.`

`--prune` never deletes the listing of the app's default language. It is a
`[listing]` error that says so (exit 20), because Google refuses it. To drop that language,
change `defaultLanguage` in `app.yml` first: push sends the details before it deletes anything, so
one push does both.

The edit is open while droidless asks. Google throws away an edit that sits idle, so a question
left unanswered for hours can end in an error about the edit, with nothing sent. Run the push
again.

### Images

A group of images (one language, one type) is replaced whole when any position differs: droidless
deletes Play's images of the group, then uploads yours in file order. One group uploads its images
one by one, because Play shows them in upload order; **four groups upload at a time**. So a group
of eight screenshots is eight uploads in a row, and the unchanged images of a changed group are
sent again. (A flag such as `aiGeneratedState` that you set on an image in Play Console is not
sent again with it.)

droidless compares each file's SHA-256 with the one Play reports. There is no rate limiter: if
Google answers `429`, the transport retries the request and obeys `Retry-After`; that is the
only protection, and four groups at a time is the most it sends at once.

### `--only`

`--only text,media` works on some parts. A part is:

| Part | What | Where it lives |
|---|---|---|
| `text` | the listings' texts | the Play API |
| `media` | the images | the Play API |
| `details` | `app.yml`'s language and contact | the Play API |
| `data-safety` | `data-safety.csv` | the Play API |
| `products` | `products/<id>.yml`, the one-time products | the Play API ([monetization](monetization.md)) |
| `subscriptions` | `subscriptions/<id>.yml`, the subscriptions, base plans and offers | the Play API ([monetization](monetization.md)) |
| `settings`, `availability`, `pricing`, `declarations`, `custom-listings` | | the Play Console only: [`[web]`](#the-web-parts) |

Without `--only`, every part is worked on, but `products` and `subscriptions` only when `play/`
holds their directory. Name them (`--only products,subscriptions`) to read them without one: that
is how the first pull brings them in. Another name is `[usage] prices is not a part — use text,
media, details, data-safety, products, subscriptions, settings, availability, pricing,
declarations or custom-listings` (exit 64).

### The two lock files

`play/media.lock` and `play/data-safety.lock` are written by droidless. **Commit both.**

- **`media.lock`** lines are `<your file's SHA-256> <Play's SHA-256>`. Play may store an image
  differently from the file you sent (it re-encodes it). Then its hash is not your file's, and
  droidless would send the image on every push. The lock remembers which hash Play gave for
  which file, so the next push sends nothing. The file exists only when such a pair exists; a
  push that commits with `media` asked removes the lines of files you no longer have, and a pull
  that asks for `media` writes the lines it needs; each removes the file when it is empty.
- **`data-safety.lock`** holds the SHA-256 of the CSV last sent or imported. Push compares
  `data-safety.csv` with it, **not with Play**: the API cannot read the form. **A change made to
  the form in Play Console is not seen.** Push sends the CSV when it differs from the lock.

### After the commit

The data safety form is not part of an edit. It is sent after the commit. If Google refuses it,
the listing is already committed, and the error says so: `[account] the listing was committed,
but … — fix play/data-safety.csv, then run droidless store data-safety push`. That is a push
half applied; run the fix. The fix names the CSV only when Google answered 400 or the file is
unusable; after any other failure (a network error, a 5xx) it says to run `droidless store
data-safety push` again. When Google accepted the form and only `play/data-safety.lock` could
not be written, the error says Google accepted it. When `play/media.lock` cannot be written after
the commit, the error says the listing was committed and that the data safety form was not sent;
make `play/` writable and run `droidless store push` again.

```json
{
  "packageName": "com.example.app",
  "changes": [
    {
      "action": "update",
      "part": "text",
      "subject": "listings/en-US",
      "fields": [{ "name": "title", "from": "Old", "to": "New" }]
    }
  ],
  "remoteOnly": [{ "part": "text", "subject": "listings/ja-JP" }],
  "notChecked": [
    {
      "part": "settings",
      "reason": "needs a Play Console session (droidless auth login)",
      "console": "Play Console › Grow users › Store presence › Store settings, and Publishing overview"
    }
  ],
  "warnings": [],
  "findings": [],
  "uploaded": 0,
  "dryRun": false,
  "committed": true,
  "sentForReview": true,
  "dataSafetySent": false,
  "catalogSent": 0,
  "webChanges": [],
  "webSent": 0,
  "byHand": [],
  "notes": ["left out without a Play Console session: settings — droidless auth login"]
}
```

`subject` is a name under `play/`, without `play/` itself. `from` and `to` are `null` for "not
there"; an image position's `from` is `sha256:<hash>` and its `to` is your file's path.
`uploaded` counts the images sent. `committed` is `false` for `--dry-run`, for a plan with
nothing in an edit, and when you said no. `sentForReview` is `true` when it committed without
`--hold-review`. `findings` lists what the validation of `play/` found, as `store validate --json`
does (a push with an error finding stops before it prints, so here they are warnings). `warnings`
holds the validation warnings first, as `warning  <path>  <message>` lines, then what the uploads
noticed. `catalogSent` counts the product and subscription requests sent. With a Play Console
session, `webChanges` lists the Console's changes (`part`, `subject`, `fields`), `webSent` counts
those written and read back, and `byHand` lists the values droidless does not write, each with the
checklist `step` to follow in the Console. `notes` holds the plan's notes ([monetization](monetization.md#the-json)). `--dry-run` prints the same document,
with `dryRun` true and nothing sent.

## The `[web]` parts

The Play Console holds some of a listing that the Play API does not offer: the store settings
(type, category, tags, managed publishing), the countries, the price, the declarations of App
content, and custom store listings. droidless knows them as `settings`, `availability`, `pricing`,
`declarations` and `custom-listings`, and the keys of `app.yml` that belong to them.

With a [Play Console session](console.md) (`droidless auth login`), two of them are worked on
through the Console's own pages:

- **`declarations`**: pull reads every declaration into `app.yml`, and push writes what differs, one
  form at a time, each read back ([`declarations`](#declarations)). A value droidless does not write
  goes into the plan as a step by hand, with its checklist, under `By hand in the Play Console
  (droidless does not write these):` (`byHand` in `--json`); push neither sends it nor fails on it.
- **`settings`**: pull reads `category` and `tags`; push lists a change of either as a step by hand.
  `type` and `managedPublishing` are `Not checked` (`droidless does not manage type yet (M6b)`).

Without `--only`, both are included when a session is held. With none, or one that Google signed
out, or one that meets a challenge under `--no-input`, they are left out: the API's parts go on, the command ends with the note
`left out without a Play Console session: declarations, settings — droidless auth login`, and the
exit code stays 0. With `--only declarations` or `--only settings` and no session, it is exit 24
with the checklist. A pull followed by a push sends nothing for them; the reviewer's password is
the one value pull cannot read.

`availability`, `pricing` and `custom-listings` are not managed yet. When `app.yml` holds one of
their keys, or you name the part with `--only`, push and pull list it under `Not checked`, with
the Console page that has it.

## `store data-safety pull`

```bash
droidless store data-safety pull
droidless store data-safety pull --from export.csv
```

Play Console exports the data safety form as a CSV (Policy and programs › App content › Data
safety). The API cannot read it, so pull cannot ask Play. The command copies that export into
`play/data-safety.csv`, records its hash in `play/data-safety.lock`, and **replaces an existing
`data-safety.csv` without a question**: you asked for the export. When it replaces one, it says
`Replaced play/data-safety.csv.`

With a Play Console session (`droidless auth login`), the session opens the Data safety page,
presses its export control and waits for the download, in a private folder under
`<cache>/console/download` that is removed again whether the pull works or not. `--from <file>`
copies an export you made yourself instead, and needs no session.

Without a session and without `--from`, the command sends nothing and exits 24:
`[web] exporting the data safety form needs a Play Console session; sign in with droidless auth
login, or do it by hand — Export the data safety form: …`, followed by where to export it.

The file must be UTF-8 text, at most 1 MiB, not empty, with every quote closed and every row the
same number of fields as the first. A file over 1 MiB is `[usage]` (exit 64). Any other fault is a
`[listing]` error (exit 20). `--dry-run` copies nothing and says `Would copy 2210 byte(s) into
play/data-safety.csv.` (and `Would replace play/data-safety.csv.` when it would replace one).

```json
{
  "file": "play/data-safety.csv",
  "sha256": "3f2a9c81d0e4…",
  "bytes": 2210,
  "dryRun": false,
  "changed": true
}
```

## `store data-safety push`

```bash
droidless store data-safety push --dry-run
droidless store data-safety push
```

Sends `play/data-safety.csv` to Play as it is (a byte order mark included), always, and records
its hash in `play/data-safety.lock`. It uses no edit, so it commits nothing and asks no question of its own. The one thing it may
ask is the vault's passphrase, once, when the API credential is in a
[locked vault](credentials.md#the-order-a-credential-is-found-in); with `--no-input`,
`DROIDLESS_NO_INPUT=1` or no terminal it exits 23 instead.
`--dry-run` sends nothing and says `Would send play/data-safety.csv to com.example.app.`

```json
{
  "packageName": "com.example.app",
  "file": "play/data-safety.csv",
  "sha256": "3f2a9c81d0e4…",
  "sent": true,
  "dryRun": false
}
```

## Exit codes

| Code | When |
|---|---|
| 0 | Done, nothing to do, valid (with or without warnings), or you declined the question. |
| 10 | `config`: `play/` does not exist (`validate`, `push`), `play/data-safety.csv` does not exist (`data-safety push`), a file of it cannot be read or parsed, a lock is not a hash, or a pull left a directory that needs a person. |
| 20 | `listing`: validate found errors, `--prune` would delete the default language, a catalog file sets a `state` Play cannot take, `data-safety.csv` has an error, such as text that is not UTF-8 (`data-safety pull` and `data-safety push`). `account`: no credential, or Google refused (the edit is then deleted, so nothing is half sent, except the data safety form). |
| 23 | `input`: push or pull would ask under `--no-input` or without a terminal. Pass `--yes`. |
| 24 | `web`: `data-safety pull` without `--from`, or `--only declarations` or `--only settings`, without a Play Console session (or with a challenge under `--no-input`). |
| 25 | `web`: the Console answered, or showed a form, in a shape droidless does not know. |
| 26 | `web`: a declaration was saved but did not read back as sent; the error names what already landed. |
| 64 | `usage`: `--config` with `--project`; a part that does not exist; an `--app` that differs from `play/app.yml`'s package (`push`, `pull`, `data-safety push`); no app; a data safety export over 1 MiB. |
