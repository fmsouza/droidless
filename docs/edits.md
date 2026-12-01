# Edits: how droidless changes an app

Google Play changes an app through an **edit**. An edit is a draft of changes to one app. You
open it, make changes in it, then commit it. Until it is committed, nothing is visible on Play.
Google throws away an edit that is left open (an `edits` answer has an `expiryTimeSeconds`).

droidless opens and closes edits for you. You never see one, unless you use
[`droidless api`](api.md).

## What each command does

- A command that only reads an app (`apps show`, `tracks list`, `tracks show`, `testers list`,
  `builds list`, `builds show`) opens an edit, reads in it, and **deletes** it. Nothing changes.
- A command that changes an app (`apps update`, `tracks create`, `testers add`, `testers remove`,
  `builds symbols upload`) opens an edit, makes all its changes in it, and **commits** it. One
  command is one edit and one commit, so Play sees all of it or none of it.
- When something fails before the commit, droidless deletes the edit. Nothing is half done.
- When the command finds nothing to change, or you pass `--dry-run`, it deletes the edit and
  sends no change. **`--dry-run` only reads.** It does not even ask Google to check the edit.

Commands that work on the developer account (`users`) or on one review (`reviews`) have no edit.

## The commit sends changes to review

When Google commits an edit, it sends the app's changes to review, as it does when you press
"Send for review" in Play Console, so the change goes live only when Play's review lets it.

`--hold-review` commits the edit without sending the changes to review. They wait in Play
Console until you send them from there. It sends `changesNotSentForReview=true`. Some apps
cannot hold changes, and Google refuses; the fix of the error says so:
`this app sends changes for review on its own; run it again without --hold-review`.

## When changes are already in review

A commit can meet changes of the app that are in review. `--if-in-review` says what to do:

| Value | What happens |
|---|---|
| `error` (the default) | The commit is refused. droidless deletes the edit. |
| `cancel` | Google cancels the running review, and sends everything for review again. |

`error` is the default because Google's own default is `cancel`, and cancelling a review is not
something to do by accident: the app loses its place and its wait. You choose it on purpose.

The refusal is `[account]`, exit 20, with the fix
`changes are in review; run it again with --if-in-review cancel to cancel that review, or wait for it to end`.

## When another change closes your edit

An edit is closed when someone commits another edit of the app in the meantime: you in Play
Console, another tool, or another droidless run. Your edit is then useless. When a command
fails, droidless asks Google about its edit (`edits.get`). When Google answers 400, 404 or 410,
the edit is gone, and the error says:

```text
[account] the edit of com.example.app was closed by another change (Play Console, another tool or another droidless run) before it was committed — run the command again
```

Run the command again. It starts from what the app is now. Any other answer to that question, an
outage or a quota, leaves Google's own error as it was. A commit refused for one of the reasons
above (changes in review, `--hold-review`) keeps its fix: droidless does not ask about the edit
then.

If a commit was sent and no answer droidless could read came back, or Google answered with a
failure on its own side (a 5xx status), Google may have committed it. droidless does not read it
back, since that would hide the doubt:

```text
[account] POST /androidpublisher/v3/applications/com.example.app/edits/1:commit got no answer droidless could read, so the commit's outcome is unknown — check the app in Play Console before running the command again
[account] POST /androidpublisher/v3/applications/com.example.app/edits/1:commit answered 500, so the commit's outcome is unknown — check the app in Play Console before running the command again
```

## Exit codes

A failure of any of this is `account`, exit 20. The commands' own pages list the others.
