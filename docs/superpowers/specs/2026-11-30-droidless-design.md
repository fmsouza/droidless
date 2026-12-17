# droidless — design

Date: 2026-11-30. Status: draft, waiting for the owner's approval.

Calls marked **(builder's call)** were made by the author of this document, not by the owner.
Facts marked **(unverified)** come from research that could not be confirmed against a primary
source and must be checked before code depends on them.

## Intent

[xless](https://github.com/fmsouza/xless) is one command-line tool for the whole life of an Apple
app. droidless is the same idea for Android and Google Play: it sets up the account and the app,
keeps the Play listing as files in the repository, builds and signs, manages testing tracks,
releases to production, and does all of that in scripts and in CI.

The owner's requirement, in his words: every feature needed to manage an app on the Google Play
Store, from creation to submission, must be controllable from the command line.

No existing tool does this. fastlane supply, gradle-play-publisher, EAS Submit and the Go and Rust
Play CLIs stop at the official API, and the official API has no method for a large part of the
lifecycle (see [What Google's API does not cover](#what-googles-api-does-not-cover)).

## Goals

- One static binary, `droidless`, with a command for every step of an app's life on Google Play.
- The whole official surface: Google Play Developer API v3 (every resource), Play Developer
  Reporting API, the report buckets, and the Google Cloud calls that create a service account.
- The steps the official API lacks, through a Play Console web session, marked `[web]` in `--help`
  and in plans, as xless marks its Apple ID commands.
- The Play listing as files under `play/`, with `pull`, `validate` and `push` that diff, are
  idempotent and resume after a failure.
- `provision plan` and `provision apply`: what the account lacks for a project, and making it.
- Build, check, sign and upload for native Gradle, React Native (Expo), Tauri and Cargo apps,
  natively or in Docker.
- Automation: `--json` on every command, `--no-input`, stable exit codes, `droidless session`,
  and a CI path that never opens the secret store.
- Account commands on Linux, macOS and Windows. Builds on Linux and macOS.
- The house style of bucketkeep, lanekeep and portavia (see [Repository](#repository)).

## Non-goals

- Automating what Google requires a person for: developer account sign-up, identity and D-U-N-S
  verification, the payments profile, the device check in the Play Console app, and the 14-day
  closed test with 12 testers. droidless reports the state of these and links to the page.
- Solving or bypassing a CAPTCHA, a bot check, a 2FA prompt or a passkey prompt. A person signs
  in, in a real browser.
- Replacing Gradle, R8, aapt2 or bundletool. droidless runs the project's own Gradle.
- Other stores (Amazon, Huawei, Samsung, F-Droid) and Firebase App Distribution.
- Play Games Services configuration. **(builder's call; whether its publishing API still exists
  is unverified.)**
- A graphical interface.

## Anti-goals (a failure even if it works)

- A secret in argv, in a log, in `--verbose` output, in `--json` output or in an error.
- Accepting a legal agreement or a policy declaration that the user did not state explicitly on
  that command.
- A command that deletes, unpublishes, halts or revokes without asking first.
- A `[web]` command that hides which interface it uses, or that fails with no pointer to the
  Console page where the step can be done by hand.
- Distributing Google's Android SDK inside the binary, a release archive or a published image,
  or accepting its licence for the user.
- A badly signed bundle reaching Play.
- Putting the owner's developer account at risk without saying so. See
  [Risk to the developer account](#risk-to-the-developer-account).

## Constraints

- Rust, edition 2024, resolver 3, toolchain pinned in `rust-toolchain.toml`, `rust-version` equal
  to the pin. The pin is the newest stable release when milestone 1 starts.
- Synchronous code. No async runtime.
- `unsafe_code = "forbid"` in the workspace. One crate, `droidless-sys`, may lift it for the OS
  calls that need it, each block under a `// SAFETY:` comment.
- No panics outside tests. Time through a `Clock`, sleeping through a `Sleeper`, processes through
  a `ProcessRunner`, HTTP through a `Transport`. All four are injected.
- TLS with rustls only. `native-tls` is banned in `deny.toml`.
- Every external crate is declared once in `[workspace.dependencies]`, with a comment saying why,
  and is on the reviewed list in `lanekeep/rules/approved-dependencies.rule.ts`.
- Licence: MIT OR Apache-2.0. Public repository `fmsouza/droidless`.
- CI uses no Google secret.

## What Google's API does not cover

Verified against Google's REST reference on 2026-11-30, except where marked.

| Step | Official API |
|---|---|
| Create the app record; the first bundle upload | none |
| App content declarations: privacy policy, app access, ads, content rating, target audience, news, health, financial, government, advertising ID, permission declarations | none |
| Data safety | yes (`applications.dataSafety`, Google's CSV) |
| Category, tags, external marketing | none (only contact details, through `edits.details`) |
| Countries and regions, paid-app price | read-only (`edits.countryavailability.get`) |
| Custom store listings, listing experiments, pre-registration | none (unverified) |
| Apply for production access | none |
| Managed publishing, send for review, review state, rejection reasons, appeals | none, except `changesNotSentForReview` on a commit and `applications.tracks.releases.list` |
| Play App Signing: fingerprints, upload-key reset, key export | none, except `appsigning` for keys held in Cloud KMS |
| The first invitation of a service account | none (the `users` API needs a caller that already has access) |
| Enabling real-time developer notifications, Play Integrity settings | none |
| Promo codes, tax and compliance, alternative billing programs | none (unverified) |
| Unpublish, delete, transfer; the inbox and policy notices | none |
| Main and localized listing, graphics | yes |
| Tracks, testers, releases, staged rollout, halt and resume | yes |
| Subscriptions, base plans, offers, one-time products, price conversion | yes |
| Orders, refunds, purchases, voided purchases, external transactions | yes |
| Reviews and replies; users and grants | yes |
| Vitals and error reports | yes (Reporting API) |
| Statistics and financial reports | Cloud Storage buckets |
| Internal app sharing, generated APKs, app recovery, device tier configs, system APKs | yes |

## Approaches

### How to reach the steps with no official API

| Approach | What it is | Trade-off |
|---|---|---|
| Web session | The user signs in once in a real browser that droidless opens. droidless keeps the session and calls the Console's own endpoints. | Covers everything. Undocumented, can change without notice, terms unverified. |
| API and checklist | Official API only. The rest is a checklist with deep links, verified by reading back through the API where that is possible. | Stable. Not "everything from the command line". |
| Drive the page | Click through the Console in an automated browser. | Breaks on every redesign. Slow. |

**The owner chose the web session, with a spike first.** The checklist is the fallback: every
`[web]` operation has a checklist form, used when no session is held, when the spike says no, and
when Google changes an endpoint.

### Play API client **(builder's call)**

| Approach | Trade-off |
|---|---|
| `google-androidpublisher3` (generated crate) | Whole surface. Eleven months behind Google's schema, async, heavy dependency tree. |
| Hand-written per endpoint | Small. About 150 methods to write, and it drifts as Google adds more. |
| **Types generated from a pinned discovery document** | Whole surface, current, no runtime dependency. Costs a generator. |

Chosen: the third. `just gen-api` reads `api/androidpublisher-v3.json` (Google's discovery
document, committed) and writes the request and response types and one function per method into
`crates/droidless-play/src/generated/`. The output is committed and reviewed like any code. A
nightly job fetches the live document and opens an issue when it differs from the pinned one. The
transport, paging, retries, uploads and the edit lifecycle are hand-written.

### Console session transport

Settled by the M6 design: `docs/superpowers/specs/2026-12-03-m6-console-automation-design.md`.

### I/O model **(builder's call)**

Synchronous `ureq` with threads, not `tokio` and `reqwest`. lanekeep and bucketkeep are
synchronous; the binary is smaller, fakes are simpler, and the only parallel work is media and
bundle upload, which a small thread pool covers.

### Signing **(builder's call)**

The JDK's `jarsigner`, not a Rust signer. The Rust crates that sign APKs and bundles are weeks
old and have one author each. Gradle needs a JDK anyway, so the build half always has one.

### Language

Rust. Nothing in the Android ecosystem forces another language: the Play API is plain REST, and
the pieces that exist only in Java (bundletool, `jarsigner`, `keytool`, Google's key export tool)
are run as processes on the JDK the build already requires.

## Risk to the developer account

Calling the Console's internal endpoints is not something Google documents or supports. Whether
it breaches the Play Console terms or Google's terms of service is **unverified**: nobody read
them for this design. A Play developer account that Google closes is closed for good, with its
apps. Until the spike has read the terms and the owner has decided:

- no `[web]` code ships;
- the spike reads the terms first, before any call beyond the sign-in; then only reads (the list
  of apps); then makes one change, the creation of the test app;
- `[web]` commands stay opt-in (`droidless auth login` is the only way to get a session), and
  `docs/security.md` states this risk in plain words.

## Decisions of the owner

- The name is `droidless`.
- The steps with no official API go through a Console web session, after a spike.
- The Android SDK is a sidecar: a path droidless is pointed at, with the option to download it
  there.
- Secrets go into the system's own secret store, through adapters; droidless's encrypted file,
  built as xless's vault, is the fallback where the system has none.
- The spike and every acceptance run use the owner's main developer account. The owner was told
  the risk above when he chose.
- Acceptance runs change one app only: a test app made for droidless and never published. Its
  package name stays reserved on Play for good. The spike creates it if it can; otherwise the
  owner creates it by hand, with its first upload, before milestone 3.

## Design

### Workspace

A virtual workspace. Crates are `crates/droidless-<role>/`; the binary crate is `droidless-cli`
with `[[bin]] name = "droidless"`. Dependencies point toward `droidless-core`.

| Crate | Role |
|---|---|
| `droidless-core` | Errors, stages and exit codes; `Clock`, `Sleeper`, `ProcessRunner`; `Secret`; JSON output; prompts and `--no-input`; the only reader of environment and user config |
| `droidless-sys` | The only crate with `unsafe`: non-dumpable process, no core dumps, Windows named pipes, the Linux kernel keyring, and the Keychain and Credential Manager calls if no reviewed crate covers them |
| `droidless-http` | `Transport` trait, the `ureq` transport (never follows a redirect on its own), tracing with redaction, retry and rate limit, paging, resumable and multipart upload |
| `droidless-google-auth` | Service-account JWT to access token, workload identity federation, Application Default Credentials |
| `droidless-play` | Play Developer API: generated types, the edit lifecycle, Reporting API, report buckets |
| `droidless-cloud` | Resource Manager, Service Usage, IAM, Pub/Sub: what bootstrap and `notifications setup` need **(amended by M9.)** |
| `droidless-browser` | Finds the installed Chrome, Chromium or Edge, starts it with a droidless profile, speaks the DevTools protocol over a pipe |
| `droidless-console` | The web session: `ConsoleTransport`, one module per `[web]` operation, the checklist form of each |
| `droidless-secrets` | The `SecretStore` trait, the choice of adapter, and the adapters for the macOS Keychain, Windows Credential Manager, the Linux Secret Service and credential helpers |
| `droidless-vault` | The encrypted file store: the adapter used where the system has no store |
| `droidless-agent` | The unlock agent of the vault, and its client |
| `droidless-manifest` | `droidless.yml`, overlays, `play/`: model, reader, writer, validator |
| `droidless-store` | `store pull`, `push`, the plan and its diff; `provision`; the release pre-flight |
| `droidless-artifact` | Reads `.aab` and `.apk`: manifest, version, SDK levels, permissions, ABIs, 16 KB alignment, signer certificates |
| `droidless-sign` | Upload keys, keystores, `jarsigner`, fingerprints, key export |
| `droidless-sdk` | JDK and Android SDK discovery, `setup`, SDK packs, the Docker image |
| `droidless-build` | The pipeline stages and the project types |
| `droidless-cli` | Commands only: argument parsing, calling the crates above, rendering |
| `droidless-testkit` | Scripted transport, fake clock, sleeper, process runner and browser, a loopback HTTP server for end-to-end tests |

### Commands

Shared options: `--developer <ID>`, `--app <package>`, `--json`, `--yes`, `--no-input`
(`DROIDLESS_NO_INPUT=1`), `--verbose`, `--dry-run` (on every command that changes something),
`--project <dir>`, `--config <overlay>`.

`[web]` marks a command, or a part of one, that needs the Console session. The `[web]` rows below
say what M6 does; those marked M6b keep their checklists until milestone 6b, as does every `[web]`
step on Windows. The user's view is `docs/console.md` **(amended by M6.)**

**Build and pipeline**

| Command | Purpose |
|---|---|
| `run <dir> \| --config <overlay>` | Build, check, sign, upload and put on a track. `--docker` runs it in containers. `--from`, `--to` pick a range. |
| `prepare`, `build`, `check`, `sign`, `upload` | One stage each |
| `inspect <file>` | What an `.aab` or `.apk` contains, or what a project's build would do |
| `next-build` | The next version code, from a read-only query |
| `setup` | Points droidless at an Android SDK (`--sdk <path>`) or downloads one there (`--download`); checks the JDK; `--docker` builds the image and the SDK pack |
| `clean` | Removes images, packs, work copies and caches |

**Session and secrets**

| Command | Purpose |
|---|---|
| `unlock`, `lock`, `session -- <script>` | One unlock of the vault, and with `--sign-in` one Console session, for a terminal or a script |
| `secrets status \| list \| import \| export \| rm \| migrate` | The secret store, whichever adapter holds it |
| `secrets init \| passwd` | The vault: creates it, changes its passphrase |
| `auth login` `[web]` | Opens the browser; the user signs in; the session is kept, with the developer accounts it reaches. No `--keep`: the session lasts as long as Google keeps the sign-in **(amended by M6)** |
| `auth logout \| status [--check]` | Drops it; says what is held; `--check` starts the browser headless to see whether it works |
| `auth service-account create \| import \| list \| revoke` | The API credential. `create` runs the Cloud bootstrap. |
| `developer list \| use` | The developer accounts the credentials reach; the default one |

**Account and app**

| Command | Purpose |
|---|---|
| `cloud bootstrap` | Project, enabled APIs, service account, key or workload identity pool. `--github <OWNER/REPO>` takes the repository's numeric ID too (`--github-repository-id`), and the trust pins both, so a repository recreated under the same name is refused **(amended by M10.)**. Invites it to Play `[web]`. |
| `users list \| show \| invite \| update \| remove`, `users grants set \| remove` | People and their permissions |
| `users invite --service-account` `[web]` | Invites the API account to the app (`--app`), with the app permissions droidless's commands call (M6) |
| `apps list \| show \| update` | App records and contact details; `apps list --web` `[web]` lists the Console's apps with their Console IDs (M6) |
| `apps create --name --package --language [--game] [--paid] --accept <names>` `[web]` | Creates the app record (M6) |
| `apps unpublish \| delete \| transfer` `[web]` | M6b |
| `signing show` `[web]` | Play App Signing state and certificate fingerprints (M6b) |
| `signing upload-key create \| import \| show \| export` | The upload key, kept in the store |
| `signing upload-key reset` `[web]` | Requests a reset with a new certificate (M6b) |
| `signing enroll`, `signing rotate` | For keys held in Cloud KMS (official API) |
| `provision plan \| apply` | What the account lacks for a project; makes it. With a session `apply` also creates the app, invites the API account, saves the declarations and puts the internal testers' email list on the internal track (M6) |

**Listing**

| Command | Purpose |
|---|---|
| `store pull \| validate \| push` | `play/` against Play. `--only <part>` picks parts; `--prune` deletes what is remote only. With a session, the `declarations` and `settings` parts `[web]` too (M6) |
| `store data-safety pull \| push` | The data safety form as Google's CSV; `pull` without `--from` exports it through the session `[web]` (M6) |
| `store declarations pull \| push \| status` `[web]` | Not made: the declarations are the `declarations` part of `store pull \| push` **(amended by M6)** |
| `store listings custom …`, `store experiments …`, `store pre-registration …` `[web]` | M6b |

**Testing and release**

| Command | Purpose |
|---|---|
| `builds list \| show \| wait \| download \| symbols upload` | Bundles on Play, generated APKs, deobfuscation files |
| `tracks list \| show \| create` | Including form-factor tracks (`wear:`, `tv:`, `automotive:`, `android_xr:`) |
| `tracks countries show \| set --track <t>` `[web]` | A testing track's countries; `set` prints the change to make by hand (M6) |
| `testers list \| add \| remove --track <t>` | Google Groups; with `--list <name>` `[web]`, an email list (M6) |
| `testers lists list \| create \| update` `[web]` | The developer's email lists of testers; `update` prints the change to make by hand (M6) |
| `testing share <file>` | Internal app sharing; prints the link |
| `testing production-access status \| apply` `[web]` | The 12-tester, 14-day requirement and the application (M6b) |
| `release create \| promote \| notes \| status` | A release on a track; moving it to another |
| `release rollout set <fraction> \| halt \| resume \| complete` | Staged rollout |
| `release submit` | Pre-flight, then the production release and the review |
| `release publish` `[web]` | Publishes approved changes under managed publishing (M6b) |
| `release review status \| send` `[web]` | Whether changes wait in the Publishing overview; `send` sends them. In M6 `send` presses nothing while changes wait (exit 24, with the checklist), and the review state and rejection reasons are not read yet |
| `recovery list \| create \| deploy \| cancel` | App recovery actions |
| `device-tiers list \| show \| create` | Device tier configs |

**Monetization and operations**

| Command | Purpose |
|---|---|
| `products list \| show \| …`, `subscriptions …`, `offers …`, `pricing convert` | Managed through `play/` by `store push`; these read and act on single items |
| `orders show \| refund`, `purchases show \| acknowledge \| consume \| revoke \| defer`, `voided list` | |
| `promo-codes …` `[web]` | M6b |
| `reviews list \| show \| reply` | |
| `vitals …`, `errors issues \| reports` | Reporting API |
| `reports list \| download` | Installs, crashes, ratings, sales, earnings, from the buckets |
| `notifications setup` | Pub/Sub topic and grant; turns the notifications on `[web]` (a checklist until M6b) |
| `integrity show \| link` `[web]` | Play Integrity settings (M6b) |
| `inbox list \| show` `[web]` | Messages and policy notices (M6b) |

**Escape hatches**

| Command | Purpose |
|---|---|
| `api GET\|POST\|PUT\|PATCH\|DELETE <path>` | Raw official API, `--paginate`, `--input`. Only Google's API hosts are accepted. |
| `live-check` (hidden) | Read-only contract check against a real account, for the maintainer; `--web --app <package>` runs every Console read and finds every form's controls, pressing nothing (M6) |

**Milestone 6b** (amended by M6): `apps unpublish | delete | transfer`; custom store listings,
experiments and pre-registration; `testing production-access`; `release publish`; `signing show`
and `signing upload-key reset`; Play App Signing and the first bundle upload; `promo-codes`,
`integrity`, `inbox` and the Console step of `notifications setup`; the Console session on Windows.
Until then each keeps its checklist.

### Output, errors, exit codes

- `--json`: one document on stdout, keys sorted, two-space indent. Everything else on stderr.
  Resources from the official API keep Google's field names.
- Every error is `[stage] cause — fix`. API errors name the request, Google's status and reason,
  and a fix for that status (401, 403 names the permission needed, 404, 409, 429).
- A destructive command asks first. Without a terminal it is refused unless `--yes` is given.
- A secret never comes from argv. A test fails the build if an option is named like one.
- Every command is registered as prompting or not; a test fails if one is missing.

| Code | Meaning |
|---|---|
| 0 | ok |
| 2 | `run` usage error, or a missing or stale SDK pack |
| 10 | config |
| 11 | sdk |
| 12 | build |
| 13 | check |
| 14 | sign |
| 15 | upload |
| 19 | prepare |
| 20 | account error, or `store validate` found something |
| 21 | `release submit`: pre-flight failed |
| 22 | `release submit`: already in review |
| 23 | input would be needed under `--no-input` |
| 24 | a `[web]` step is needed and no session is held, or a challenge came up under `--no-input` (amended by M6) |
| 25 | the Console answered, or showed a form, in a shape droidless does not know (amended by M6) |
| 26 | a `[web]` write did not read back as sent (M6) |
| 64 | usage |

This table is the authority. Where a number also exists in xless, the meaning is the same or the
nearest Android one.

### Project files

**`droidless.yml`**, in the app's repository. Unknown keys are refused.

```yaml
package: com.example.app
developer: "1234567890123456789"
type: gradle                 # gradle | react-native | tauri | cargo
version: 1.4.0               # versionName; left out, the project's own
build: next                  # versionCode: next | dated | an integer
gradle:
  module: app
  variant: release
jdk: 17
image: droidless:latest
signing:
  uploadKey: DROIDLESS_UPLOAD_KEYSTORE
  alias: upload
release:
  track: internal
  status: completed          # draft | inProgress | halted | completed
  userFraction: 0.1          # only with inProgress
testing:
  internal:
    testers: [a@example.com]
    groups: [testers@example.com]
  closed:
    - track: alpha
      groups: [alpha@example.com]
```

**Overlays** describe an app without writing into its repository, as in xless: a file elsewhere
with `type`, `source`, `package`, `env`, `prepare.run`. The source is synced into a work copy
under `~/.cache/droidless/work/<name>`.

**`play/`**, the listing as files:

```
play/
  app.yml
  data-safety.csv
  listings/<locale>/title.txt
  listings/<locale>/short_description.txt
  listings/<locale>/full_description.txt
  listings/<locale>/video_url.txt
  listings/<locale>/icon.png
  listings/<locale>/feature_graphic.png
  listings/<locale>/screenshots/<type>/NN-name.png
  release-notes/<locale>.txt
  products/<productId>.yml
  subscriptions/<productId>.yml
  review/
```

- `<locale>` is spelled as Play spells it (`en-US`, `pt-BR`). `<type>` is the API's image type
  (`phoneScreenshots`, `sevenInchScreenshots`, `tenInchScreenshots`, `tvScreenshots`,
  `wearScreenshots`; the full list comes from the discovery document).
- File order is display order.
- `app.yml`: `package`, `defaultLanguage`, `contact{email, website, phone}`, and the `[web]`
  parts `type`, `category`, `tags`, `pricing`, `availability{countries, restOfWorld}`,
  `managedPublishing`, `declarations{…}`. The names inside `declarations` follow the Console's
  own names and are fixed in milestone 6, from what the spike finds.
- `data-safety.csv` is Google's export format, sent as it is.
- A secret is never in the manifest. `passwordSecret` names a store entry or an environment
  variable (`DROIDLESS_DEMO_PASSWORD` by default), for the sign-in details reviewers get.
- A subscription file holds its base plans and offers.

### The declarative model

**`store push`**: validate; read the remote state; build a plan of changes
(`create | update | delete`, part, subject, fields with `from` and `to`); print the diff; stop
here with `--dry-run`; send; ask only before a deletion.

- Parts: `text`, `media`, `details`, `data-safety`, `products`, `subscriptions` (official API);
  `settings`, `availability`, `pricing`, `declarations`, `custom-listings` (`[web]`).
- Idempotent: when the remote matches, nothing is sent. `pull` then `push` sends nothing.
- An absent key is not managed. What exists only on Play is reported, and deleted only with
  `--prune`.
- Text, media and details go in one edit and one commit. The commit sends the changes to review;
  the plan says so before asking. `--hold-review` commits with `changesNotSentForReview`.
  `--if-in-review error|cancel` sets `changesInReviewBehavior`; the default is `error`
  **(builder's call: Google's default cancels the running review)**.
- Media is skipped when Play's `sha256` of an image equals the local file's. If milestone 4
  finds Play re-encodes images, a committed `play/media.lock` maps local hashes to Play's, as
  xless does.
- Media uploads run four at a time.
- Without a session, the `[web]` parts are listed as not checked, and the push sends the rest.

**`store pull`** writes the new directory beside the old one and swaps it in. It keeps unknown
files.

**`provision plan`** is read-only and never signs in. Areas, in order: `cloud`, `access`,
`upload-key`, `app` `[web]`, `signing` `[web]`, `first-upload` `[web]`, `listing`,
`data-safety`, `declarations` `[web]`, `testing`, `products`. JSON:
`{developer, steps[{area, action, subject, details, web, checked}], drift[], blockers[], notes}`.

**`provision apply`** plans again, asks once, takes one passphrase and at most one sign-in, then
runs the steps. Each step re-reads what it changes. It stops at the first failure and prints
`{plan, done, drift, failed, left}`. It never deletes or revokes; such differences are drift,
each with the command that fixes it.

**`release submit`** runs a read-only pre-flight that lists every problem at once, then sends
only what is missing, and resumes a half-done submission:

- the manifest is valid, and `store push` would send nothing;
- the listing is complete (title, both descriptions, icon, feature graphic, the screenshots Play
  requires);
- data safety is filled; the declarations are complete `[web]`;
- the bundle is valid: not debuggable, version code above the highest on Play, target API at or
  above Play's current floor, 16 KB alignment, signed by the registered upload key;
- release notes exist and fit Play's limit;
- production access is granted `[web]`.

JSON `outcome`: `submitted | dryRun | preflightFailed | alreadyInReview`.

**Legal text.** `apps create` and anything else that asks the user to accept terms or declare
compliance takes `--accept <name>` once per item, prints the link to each text, and refuses
without it. droidless never fills one in on its own.

### Credentials and secrets

**Three credentials:**

| Credential | Used for | Kept as |
|---|---|---|
| Service account (JSON key, or workload identity federation) | Everything with an official API | `service-account` entry; in CI an environment variable or federation, never a file in the repository |
| Console web session | `[web]` commands | droidless's browser profile under the data directory (M6 D5) |
| Google Cloud credentials of a person | `cloud bootstrap`, and `notifications setup` **(amended by M9.)** | Not kept. Read from Application Default Credentials or `DROIDLESS_GCLOUD_ACCESS_TOKEN`. |

**(builder's call)** droidless ships no OAuth client of its own for Google Cloud, because Google
would have to verify one that asks for the cloud-platform scope. Without `gcloud`, `cloud
bootstrap` prints the steps for the Cloud console and `auth service-account import` takes the
key.

**Where secrets are kept** (the owner's decision): in the system's own secret store, through
adapters, and in droidless's encrypted file where the system has none.

One trait, `SecretStore` (`get`, `put`, `remove`, `list`, `status`), in `droidless-secrets`. The
rest of droidless knows only the trait.

| Adapter | System | Kept in |
|---|---|---|
| `keychain` | macOS | The login Keychain, as generic passwords under the service `droidless` |
| `credential-manager` | Windows | Credential Manager, as generic credentials named `droidless:<entry>` |
| `secret-service` | Linux desktops | The Secret Service (GNOME Keyring, KWallet), over D-Bus |
| `vault` | anywhere | droidless's encrypted file (below) |
| `helper` | anywhere | An external `droidless-credential-<name>` program speaking Docker's helper protocol |

- `secrets.backend` in `~/.config/droidless/config.yml`: `auto` (the default), or one adapter by
  name. `auto` takes the system's store when it is there and answers, and the vault otherwise: a
  Linux machine with no Secret Service, a container, a server over SSH, WSL.
- `secrets status` says which adapter is in use and why. droidless never switches adapter
  silently between two runs: once entries exist in one, `auto` keeps to it, and a system store
  that has gone missing is an error that names `secrets migrate`.
- `secrets migrate --to <adapter>` copies every entry, reads each back, then removes the
  originals, asking first.
- Every adapter passes one shared contract suite. It runs against the real Keychain on the
  macOS runner (in a temporary keychain), the real Credential Manager on the Windows runner, a
  Secret Service started for the job on Linux, and the vault everywhere.
- Windows limits one credential to 2560 bytes, less than a keystore or a session. The adapter
  splits a larger entry over numbered credentials and writes them so that a half-written entry is
  never read as whole. **(builder's call.)**
- The Credential Manager keeps 64 KiB of one value at most, so a larger secret goes in the vault.
- The static Linux binary must stay static: the Secret Service adapter does not link the C
  D-Bus library.
- On macOS the Keychain ties access to the signature of the program. Until releases are signed
  with a Developer ID (see Later), the Keychain asks again after each upgrade of droidless;
  `docs/security.md` says so.
- With a system store, the system does the unlocking: `unlock`, `lock` and the agent apply to the
  vault only, and say so when another adapter is in use. `session -- <script>` still gives a
  script one Console sign-in.
- Entry kinds: `service-account`, `upload-key`, `google-session`, `password`, `generic`.
- Names: `NAME@<developerId>`, for example `DROIDLESS_SERVICE_ACCOUNT@1234…`,
  `DROIDLESS_UPLOAD_KEYSTORE@1234…`.
- Lookup order: the environment variable `NAME`, then `NAME_FILE`, then the store.
- A secret that Google or droidless produces only once goes straight into the store. If storing
  fails, it is rescued to a 0600 file in the runtime directory and the error names it.
- `docs/security.md` says, per adapter, what it protects and from whom: a system store is open to
  the programs the system lets in while the user is logged in; the vault is closed until its
  passphrase is given.

**The vault** follows xless's (`xless/docs/secrets.md`): one file, each entry under AES-256-GCM
with a random data key, the data key wrapped by scrypt of the passphrase, metadata readable
without the passphrase but authenticated, atomic writes under a lock, `version` and
`minimumReaderVersion`. It is the same design, not the same file: droidless and xless do not read
each other's store. **(builder's call.)**

**The agent**, for the vault, is an opt-in process that holds the data key, in memory only, for
one terminal: 8 hours, 2 hours idle, 7 days at most by default, ended on sleep or screen lock.
Where no agent can run, the Linux kernel keyring holds it for at most an hour.

**Hardening:** secrets are stripped from the environment of child processes; core dumps are off
and the process is non-dumpable; build tools run in their own session with
`DROIDLESS_NO_SECRET_STORE=1`; the `Secret` type prints as `<redacted>` and zeroes on drop.

**CI** never opens a store: it uses environment variables, `_FILE` variables or workload
identity federation. The recommended job builds without secrets (`run --to check`) and then
signs and uploads (`run --from sign`).

### The Console web session

- `auth login` finds the installed Chrome, Chromium or Edge, starts it with a profile directory
  that belongs to droidless and a DevTools pipe, and opens the Play Console. The user signs in by
  hand. droidless never sees, types or stores the password, the 2FA code or the passkey.
- The DevTools client is hand-written and small: the handful of methods that start a page, read
  cookies and evaluate a call. No browser-automation crate. **(builder's call.)**
- `ConsoleTransport` has two implementations (see Approaches). Each `[web]` operation is one
  module in `droidless-console`: a request builder, a response parser, and the checklist form.
- A response that does not parse is exit 25, with the Console page for that step and the
  checklist. droidless does not guess.
- A challenge from Google (sign-in again, a bot check) reopens the browser for the user. Under
  `--no-input` it is exit 24.
- `live-check` runs each operation's read-only half against a real account and reports which
  shapes changed. The maintainer runs it; CI does not.
- `--help` of every `[web]` command says it uses an undocumented interface.

### Build, check, sign, upload

Stages: `[prepare →] build → check → sign → upload`. Each reads the previous stage's directory
under `.droidless/build/` and writes `<dir>.partial`, renamed on success, so a run resumes.

| Stage | What it does |
|---|---|
| `prepare` | Overlay sync; `expo prebuild`; `tauri android init`; the Cargo to Gradle shell |
| `build` | Runs the project's Gradle wrapper for the bundle task, with no secret in its environment |
| `check` | Reads the bundle: package, version, SDK levels, debuggable flag, permissions, ABIs, 16 KB alignment, target API against Play's floor |
| `sign` | `jarsigner` with the upload key, then verifies the signature and the certificate |
| `upload` | Uploads to an edit, sets the track release, commits; writes `upload.json` |

- The version code and name are set, and the project's own signing config is switched off, by a
  Gradle init script that droidless passes to the build. The app's sources are not edited.
  **(builder's call; to be proven in milestone 7 against the current Android Gradle Plugin.)**
- `build: next` is the highest version code on Play plus one. `build: dated` is `YYMMDDNN`.
- The keystore is written to a 0600 file in the runtime directory for the length of the `sign`
  stage and removed, also when the run is killed. Passwords reach `jarsigner` through a file or
  the environment, never argv.
- `signing upload-key create` drives `keytool -genkeypair` (RSA 4096, PKCS#12), as the JDK is
  needed to sign anyway, instead of making the key in Rust. **(builder's call.)**
- `signing upload-key export` writes the certificate as PEM, for a reset. Exporting an existing
  app signing key to Play uses Google's own Java tool, which the user downloads from the Console;
  droidless runs it and never reimplements it.

**The Android SDK is a sidecar** (the owner's decision). droidless contains none of it, as xless
contains no Xcode: the SDK lives in a directory beside droidless, which droidless is pointed at
or fills on request.

- Which SDK a build uses, first match wins: `--sdk <path>`; `DROIDLESS_ANDROID_SDK`; `sdk.path`
  in `~/.config/droidless/config.yml`; `ANDROID_HOME`; `ANDROID_SDK_ROOT`; `sdk.dir` in the
  project's `local.properties`; droidless's own directory (`~/.local/share/droidless/sdk`); the
  place Android Studio uses on that system. `setup` and `inspect` say which one was taken and
  why.
- `droidless setup --sdk <path>` checks that the path holds an SDK and records it in the user
  config. Nothing is downloaded.
- `droidless setup --download [--sdk <path>]` fetches Google's command-line tools from Google
  into that path (droidless's own directory when none is given), and with them installs what the
  project needs: platform, build-tools, and the NDK when the project has native code. Each
  licence is shown and the user accepts it; under `--no-input` that takes
  `--accept-licenses`. droidless never accepts for the user.
- `droidless setup` with neither reports what the project needs, what the chosen SDK has, and
  the command that adds what is missing. It changes nothing.
- A build gets the SDK through `ANDROID_HOME` in Gradle's environment. droidless does not write
  `local.properties`. If the project's own `local.properties` names another SDK, which Gradle
  would prefer, `setup` and `build` say so and stop (stage `sdk`, exit 11).
- The JDK is found the same way (`--jdk`, `DROIDLESS_JDK`, `jdk.path` in the user config,
  `JAVA_HOME`, `PATH`) and checked against what the project's Gradle plugin needs. droidless
  does not download a JDK. **(builder's call.)**
- Versions that `setup --download` installs when a project names none are pinned in
  `crates/droidless-core/versions.env`, as in xless; the file is inside the crate that compiles it
  in, so the crate packages **(amended by M10.)**.

**Where a build runs**

- Natively: the JDK and the sidecar SDK above.
- In Docker: a generic image, `droidless:<version>`, with a JDK and nothing of Google's SDK. The
  sidecar is a pack: a volume, mounted read-only into every container of a run.
  `setup --docker --sdk <path>` makes the pack from an SDK on the machine;
  `setup --docker --download` fills it from Google. `run --docker` uses
  three containers, as xless does: `next-build` with the API credential only, the build with no
  secret, sign and upload with the secrets.
- Google ships no Linux arm64 build-tools. On an arm64 host the Docker image runs as amd64;
  `docs/systems.md` says so and recommends the native build on a Mac.

**Project types**

| Type | Build |
|---|---|
| `gradle` | The wrapper's bundle task for the module and variant |
| `react-native` | `expo prebuild` when the project is Expo, then as `gradle` |
| `tauri` | `tauri android build --aab` |
| `cargo` | `cargo ndk` for each ABI into a small Gradle shell that droidless generates |

Flutter, Compose Multiplatform, .NET MAUI, Unity and Godot produce an `.aab` that `droidless run
--from check --bundle <file>` takes over. Building them is later work.

## Repository

Follows bucketkeep, the newest of the owner's repositories, with lanekeep's packaging.

- Root: `README.md`, `AGENTS.md`, `CLAUDE.md` (only `@AGENTS.md`), `CONTRIBUTING.md`,
  `SECURITY.md`, `CHANGELOG.md` (points to the Releases page), `LICENSE-MIT`, `LICENSE-APACHE`,
  `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml`, `typos.toml`,
  `committed.toml`, `cliff.toml`, `lefthook.yml`, `lanekeep.json`, `justfile`, `.editorconfig`.
- `AGENTS.md` is short: purpose, a "Where does my code go?" table, numbered golden rules each
  naming what enforces it, and the commands.
- Lints: the workspace lint table of bucketkeep (`clippy::all = deny`; deny `unwrap_used`,
  `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, `print_stderr`,
  `mem_forget`, `exit`), relaxed for tests in `clippy.toml`. `droidless-cli` alone may print and
  exit, through one output module.
- lanekeep is an external tool at a pinned version (`lanekeep-cli`, installed in CI with
  `taiki-e/install-action`, as bucketkeep does), with `lanekeep/rules`, `lanekeep/fixtures` and
  `lanekeep/selftest.sh` in the repository.
- lanekeep rules, copied from bucketkeep and adapted: test naming, Arrange/Act/Assert, approved
  dependencies, `unsafe` confinement, `Secret` fields, pinned actions, restricted calls
  (`SystemTime::now`, `thread::sleep`, `std::env`, `std::process`, `std::fs` confined to named
  modules). New rules: HTTP only through `droidless-http`; nothing under
  `crates/droidless-play/src/generated/` is edited by hand; `droidless-console` is the only crate
  that names a Console host.
- `just check` is the one gate: fmt, clippy, tests (nextest), lanekeep, typos, deny, machete, doc
  links, generated code up to date. `just setup` installs the hooks.
- CI, in bucketkeep's shape: `ci.yml` (lint; tests on Linux x86_64 and arm64, macOS, Windows;
  package and install per system; hygiene; one aggregator job as the only required check),
  `pr-title.yml`, `security.yml`, `codeql.yml`, `nightly.yml`, `nightly-state.yml`,
  `api-drift.yml`. Actions pinned to a SHA, `permissions: contents: read`,
  `persist-credentials: false`, a timeout on every job.
- Commits: Conventional Commits, validated by `committed`; squash merge only; the pull request
  title is the history and drives the version. Never push to `main`.
- Releases: bucketkeep's nightly. It releases when there is a `feat`, `fix`, `perf` or `revert`
  since the last tag and CI passed on that commit; git-cliff picks the version. Archives per
  system (static musl on Linux x86_64 and arm64, macOS Intel and Apple silicon, a Windows zip),
  `SHA256SUMS`, build provenance attestation, `install.sh` and `install.ps1` that check the sums
  and need no administrator, third-party licence notices in `share/droidless/licenses/`. The nightly is switched on in
  milestone 10; nothing is released before. Versions stay `0.x` until every milestone is
  accepted. **(builder's call.)**
- `scripts/github-settings.sh` sets squash-only merging and the rulesets, as in xless.
- Docs: `docs/README.md` indexes every page and a check fails on an unreachable one. One page per
  task, short plain sentences, "you" form. Every command page has examples, the JSON shape and
  the exit codes. `docs/research/` holds findings, `docs/adr/` decisions,
  `docs/acceptance-m<N>.md` the acceptance record of each milestone.

## Tests and acceptance

- TDD, red then green, for every behaviour.
- Unit tests in sibling `*_test.rs` files included with `#[path]`, named
  `outcome_when_condition`, with `// Arrange`, `// Act`, `// Assert`.
- HTTP is tested with a scripted transport: a queue of responses, recorded requests, an injected
  sleep. Tests assert method, path, query and body. No recorded traffic from a real account is
  committed.
- Processes (`gradle`, `jarsigner`, `keytool`, the browser) are tested through fakes. CI also
  runs the real `jarsigner` and `keytool` on a sample bundle, and builds one sample Gradle
  project.
- End-to-end tests run the binary against the testkit's loopback server.
- Snapshot tests (insta) only for rendered plans, diffs and `--json` documents.
- Tests pass as root and as a user, under any umask and locale, in parallel.
- A real account is touched only by `live-check` and by the acceptance run of a milestone, which
  the maintainer does by hand and records in `docs/acceptance-m<N>.md`, including what was not
  checked.

## Order of work

Each milestone gets its own implementation plan and ends with an acceptance record.

**The checklist is the baseline, the web session an addition.** Milestones 1 to 5 and 7 to 10 do
not depend on milestone 6. Until it lands, and for good if the spike says no, every `[web]` step
is shown as not checked, with its checklist and the link to its Console page. `provision` and
`release submit` work that way from milestone 5.

**Systems.** Every crate of the account half builds and is tested on Linux, macOS and Windows
from the milestone it lands in; the CI matrix has all three from milestone 1. Milestone 10 adds
only the Windows package and installer.

**A first run**, both ways, documented in `docs/get-started.md`: with a session, `auth login`
then `auth service-account create`; without one, the Cloud and Console steps by hand, then
`auth service-account import`. The session path comes with milestone 6; until it lands,
`docs/get-started.md` documents the service-account path only: `cloud bootstrap` or
`auth service-account create` with a Google Cloud login, or the Cloud steps by hand and
`auth service-account import` without one, then the Play Console invitation by hand
**(amended by M10.)**.

**What the acceptance runs need from the owner**, by hand, before milestone 3: a service account
invited to the main developer account, and the test app with one bundle uploaded (unless the
spike made it).

| # | Milestone | Done when |
|---|---|---|
| 0 | **Console spike** (throwaway code under `spikes/`, never shipped) | `docs/research/console-session.md` answers: what the terms say; can a session be captured and reused; which transport works; how the list of apps, app creation, one declaration and the review state look on the wire; go or no-go. The builder writes the harness; the owner signs in and runs it. The owner decides. |
| 1 | Foundation | The repository exists on GitHub with the whole gate green on three systems: workspace, lints, lanekeep rules, hooks, CI, `AGENTS.md`, `droidless --version`, errors, exit codes, JSON output, `--no-input` |
| 2 | Secrets and credentials | `SecretStore` and its contract suite, the Keychain, Credential Manager, Secret Service, vault and helper adapters, `secrets *`, `unlock`, `lock`, `session`, the agent, `auth service-account import`, tokens, federation, `api`; `cloud bootstrap` and `auth service-account create`, with the invitation as a checklist step |
| 3 | Play API client | Generated types, the edit lifecycle, uploads; `apps list \| show \| update`, `tracks`, `testers`, `builds`, `users`, `reviews` |
| 4 | Listing as files | `play/`, `store pull \| validate \| push` for the API parts, data safety; the `[web]` parts as not checked |
| 5 | Release | `release *`, the pre-flight, `next-build`, `upload` of an existing bundle, `testing share`; `provision plan \| apply` over the API areas, the `[web]` areas as checklists |
| 6 | Web session (only if the spike said go) | `auth login`, the DevTools client, `apps create`, first upload, declarations, settings, availability and pricing, production access, review state, managed publishing, signing pages, the service-account invitation; the `[web]` parts of `store push`, `provision` and `release submit` become real |
| 7 | Build and sign | `setup` and the sidecar SDK, the stages, the `gradle` type, upload keys, `run`, Docker |
| 8 | Other project types | `react-native`, `tauri`, `cargo`, overlays |
| 9 | Monetization and operations | Products, subscriptions, offers, orders, purchases, vitals, reports, recovery, device tiers, notifications, integrity, inbox, promo codes (the last three need milestone 6, else checklists) |
| 10 | Distribution | Release archives, installers, attestation, the nightly switched on, the full docs |

## Later

- Signing the macOS release with a Developer ID, so the Keychain stops asking after an upgrade.
- Building Flutter, Compose Multiplatform, .NET MAUI, Unity and Godot projects.
- Signing in Rust, once a signer has been checked against `jarsigner` and `apksigner` at scale.
- An OAuth client of droidless's own for `cloud bootstrap`.
- Play Games Services.
- Homebrew, and other package managers.
- A Linux arm64 SDK pack, when Google ships the tools.
- Ending an unlock when the screen locks on Linux (logind) and Windows (a session notification),
  as on macOS **(amended by M10.)**.

## Left to the builder

- The YAML crate. `serde_yaml` is archived; choose a maintained one when milestone 1 starts and
  put it on the reviewed list.
- The exact dependency list, within the constraints above.
- Whether the system-store adapters use a reviewed crate (`keyring` is the candidate) or direct
  calls in `droidless-sys`.
- How the API generator is written (a `just` recipe running a small workspace binary is
  suggested), and how generated methods are named.
- Module layout inside each crate.
- The wording of messages, within `[stage] cause — fix`.
- The pinned versions of the JDK, the SDK parts and the tools in the Docker image.
- Whether `play/media.lock` is needed (see `store push`).
