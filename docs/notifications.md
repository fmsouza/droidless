# Notifications and the Console checklists

`notifications setup` gets Play's real-time developer notifications ready: the Google Cloud
Pub/Sub topic Play publishes to, and Play's right to publish there. `promo-codes`, `integrity` and
`inbox` belong to pages only the Play Console has; for now they print the steps to take there.

```bash
droidless notifications setup --cloud-project my-project --dry-run
droidless notifications setup --cloud-project my-project
droidless promo-codes
droidless integrity show
droidless inbox list
```

## `notifications setup`

```bash
droidless notifications setup --cloud-project my-project --developer 5166846112789481355
droidless notifications setup --cloud-project my-project --topic billing-events
```

Real-time developer notifications send your backend a message when a purchase or a subscription
changes. Play publishes them to a Pub/Sub topic in a Google Cloud project you own. The command does
the Cloud half, then lists the Console half, which has no API.

It works with **your own Google Cloud login**, as [`cloud bootstrap`](cloud.md#your-cloud-login)
does, not with the service account: only a person's login can make the topic and grant Play the
right before the service account has any rights there. droidless reads it from Application Default
Credentials (`gcloud auth application-default login`) or `DROIDLESS_GCLOUD_ACCESS_TOKEN`, and does
not keep it.

In order, it:

1. **switches on Pub/Sub** (`pubsub.googleapis.com`) in the project, when it is off;
2. **makes the topic** `projects/<project>/topics/<topic>` (`--topic`, by default
   `play-notifications`). A topic that is there already is fine;
3. **reads the topic's access policy** and, when Play's account
   `google-play-developer-notifications@system.gserviceaccount.com` lacks the
   `roles/pubsub.publisher` role on it, adds it. The policy is written back with Google's `etag`,
   so a change someone made meanwhile is not lost: then the command stops with `[account] the
   topic's policy changed while droidless edited it — run droidless notifications setup again`
   (exit 20). A policy Google sends without an `etag` is refused, and nothing is written;
4. **lists the Console step** that is left.

It reads Google first and does only what is missing, so it can run again. Right after Pub/Sub is
switched on for the first time, Google may not be ready to make the topic yet, and Google's error
names the cause: droidless does not wait for the switch to settle. Run the command again.

```text
The topic projects/my-project/topics/play-notifications:
  = API pubsub.googleapis.com in my-project (enabled already)
  + create topic projects/my-project/topics/play-notifications
  + grant roles/pubsub.publisher on the topic for serviceAccount:google-play-developer-notifications@system.gserviceaccount.com
Left to do in Play Console:
  Turn on real-time developer notifications, starting at https://play.google.com/console/u/0/developers/5166846112789481355/app-list:
    1. Open the app in Play Console, then Monetize › Monetization setup › Real-time developer notifications
    2. Turn on real-time notifications
    3. Enter the topic name projects/my-project/topics/play-notifications
    4. Choose Send Test Message
    5. Choose the notification types to send, then save
  Done when Play Console shows the topic and Send Test Message succeeds.
```

`=` is what was there, `+` what droidless did. Without a developer ID the Console address is
`https://play.google.com/console`.

- **`--dry-run`** reads Google and changes nothing. It begins `The plan for the topic …` and shows
  `+ enable`, `+ create` and `+ grant` for what it would do.
- **Without a Cloud login** it sends nothing and prints the same three steps as `gcloud` commands
  (`gcloud services enable pubsub.googleapis.com --project <p>`, `gcloud pubsub topics create <t>
  --project <p>`, `gcloud pubsub topics add-iam-policy-binding <t> --project <p> --member
  serviceAccount:google-play-developer-notifications@system.gserviceaccount.com --role
  roles/pubsub.publisher`), how to log in, and the Console step.

Either way it **exits 0 with the Console step left**: the Cloud half is the command's work, and
the Console half has no API.

The names are checked before any request. A project ID is lower-case letters, digits and hyphens.
A topic name starts with a letter, has 3 to 255 letters, digits and `. _ ~ + % -`, and does not
start with `goog`: `[usage] google-events is not a Pub/Sub topic name — start with a letter, 3 to
255 characters, not goog at the start, and only letters, digits and . _ ~ + % -` (exit 64).

```json
{
  "project": "my-project",
  "topic": "projects/my-project/topics/play-notifications",
  "steps": [
    {
      "area": "notifications",
      "action": "create",
      "subject": "topic projects/my-project/topics/play-notifications",
      "details": "",
      "web": false,
      "checked": true
    }
  ],
  "left": [
    {
      "title": "Turn on real-time developer notifications",
      "steps": ["Open the app in Play Console, then Monetize › Monetization setup › Real-time developer notifications", "…"],
      "console": "https://play.google.com/console/u/0/developers/5166846112789481355/app-list",
      "verify": "Play Console shows the topic and Send Test Message succeeds"
    }
  ],
  "dryRun": false
}
```

A step's `action` is `none`, `enable`, `create`, `grant`, or `manual` for a `gcloud` command
(`details` then holds it). `checked` says whether droidless read Google and found the step as it
says.

## The Console checklists

```bash
droidless promo-codes
droidless integrity show
droidless integrity link
droidless inbox list
droidless inbox show <id>
```

Promo codes, the Play Integrity settings and the Console inbox have no API, and droidless does not
automate them in the Play Console yet: a session from `droidless auth login` does not change that.
Each command prints nothing on stdout, and fails with the steps to take in the Console by hand, and
where to start (exit 24):

```text
[web] droidless does not automate the promo codes page in the Play Console yet; do it by hand — Create promo codes: Open the app in Play Console, then Monetize with Play › Promo codes; Create a promotion for a one-time product or a subscription; Download the codes once Play has made them; start at https://play.google.com/console/u/0/developers/5166846112789481355/app-list
```

| Command | The steps |
|---|---|
| `promo-codes` | Monetize with Play › Promo codes: create a promotion for a one-time product or a subscription, then download the codes. |
| `integrity show` | Release › App integrity: under Play Integrity API, see the linked Cloud project and choose Settings. |
| `integrity link` | Release › App integrity: under Play Integrity API, choose Link a Cloud project, and the project the app calls the Play Integrity API from. |
| `inbox list`, `inbox show <id>` | The Console's Inbox, and the message. |

They ask nothing and need no credential. The address names your developer account when droidless
knows it (`--developer`, `droidless.yml` or `config.yml`).

## Exit codes

| Code | When |
|---|---|
| 0 | `notifications setup` done, dry run, or printed by hand: the Console step is left. |
| 10 | `config`: the Cloud login or `droidless.yml` cannot be read. |
| 20 | `account`: Google refused a step, the topic's policy changed meanwhile, or its policy cannot be edited. |
| 24 | `web`: `promo-codes`, `integrity` and `inbox`, which need a Play Console session. |
| 64 | `usage`: a project ID or topic name Google would refuse. |
