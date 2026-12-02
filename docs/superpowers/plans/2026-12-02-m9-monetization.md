# droidless Milestone 9 (Monetization and operations) Implementation Plan

Amended by the pre-flight ([docs/superpowers/ledgers/m9-monetization-preflight.md](../ledgers/m9-monetization-preflight.md), rulings 1–30).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One-time products and subscriptions (with their base plans and offers) live as files under
`play/` and go to Play through `store push`; single items are read and acted on by `products`,
`subscriptions`, `offers` and `pricing convert`; `orders`, `purchases` and `voided` work on what
users bought; `vitals` and `errors` read the Reporting API; `reports` lists and downloads the
developer's report bucket; `recovery`, `device-tiers` and `notifications setup` cover the rest of
the official surface; `promo-codes`, `integrity` and `inbox` ship as their Console checklists.

**Architecture:** No new crate. `droidless-play-gen` learns a second discovery document, the
Reporting API's, through a per-document profile, so every Play and Reporting call is a generated
function; `Call` carries the API it belongs to, and `Play` asks for that API's scope. The two Cloud
Storage reads of the report bucket are hand-written `Call`s in `droidless-play` (D12); Pub/Sub joins
`droidless-cloud`'s hand-written bootstrap calls (D19). `droidless-manifest` reads
`play/products/*.yml` and `play/subscriptions/*.yml` as YAML values; `droidless-play` converts them
to and from Google's wire JSON with the generated `SHAPES` (prices as text, unknown keys refused);
`droidless-store` reads Play's catalog, plans it beside the listing and sends it after the edit's
commit. The CLI gains one module per command.

**Tech Stack:** Rust 2024, **no new external crate** (`serde_json`, `serde-saphyr` and `sha2` are
already in the workspace). Google APIs reached: Play Developer API v3 (pinned), Play Developer
Reporting API v1beta1 (pinned by this milestone), Cloud Storage JSON API v1 (two calls), Pub/Sub v1
and Service Usage v1 (`notifications setup`).

**Spec:** [`docs/superpowers/specs/2026-11-30-droidless-design.md`](../specs/2026-11-30-droidless-design.md)
("What Google's API does not cover", "Commands" › Monetization and operations, Testing and release
for `recovery` and `device-tiers`, "Output, errors, exit codes", "Project files" for `play/`, "The
declarative model" for `store push`/`pull`/`provision`, "Credentials and secrets", "Tests and
acceptance"). Roadmap: [`2026-11-30-roadmap.md`](2026-11-30-roadmap.md) ("Rules for every
milestone", "Milestone 9"). Earlier plans are cited as "M4 Dn", "M5 Dn", "M8 Dn"; their Global
Constraints hold. M9 runs on `m9/monetization`, cut from `main` at `0784ad8`. Where this plan and
the code disagree about a name or a signature, the code is right unless a step here says to change it.

## Carried from M8

| Item | Where |
|---|---|
| Resume hints repeat the global `--project`/`--app` and quote the `--config` path (`crates/droidless-cli/src/commands/mod.rs` ~L184, `resumed_alike`) | Task 0, part 0.1 |
| The jniLibs symlink check covers the folders between the git checkout root and a cargo project (`commands/build.rs` ~L772, `remove_tree_below`) | Task 0, part 0.2 |
| `setup_test`'s two "never prepared overlay" tests assert `ready` | Task 0, part 0.3 |
| `docs/docker.md`: a line on a buildx `docker-container` builder | Task 0, part 0.3 |
| Refuse a work copy that lies inside the overlay's source (a user-set `XDG_CACHE_HOME`) | Task 0, part 0.4 |
| Windows tests for the cargo path refusals (another drive, a share) | Task 0, part 0.4 |
| Flaky `session_refuses_before_the_script_runs_when_there_is_no_terminal` (a macOS exec stall before dyld, M8 ledger L21) | Task 0, part 0.5 (D27) |
| Git repositories nested inside a Docker mount stay writable | **Kept**: `docs/docker.md` already says Docker mode is not a sandbox and that a `.git` symlink stays writable (M8 ruling, ledger L122) |

## Decisions

Each line is a ruling: what — why — cost if wrong. Sources were read on 2026-12-02.

| # | Ruling |
|---|---|
| D1 | **One-time products go through `monetization.onetimeproducts` only; `inappproducts` is not used.** Google moved one-time products to a three-level model (product › purchase options › offers); products created or converted through the new service "can no longer be accessed through the inappproducts service", and products made through `inappproducts` stay on it until converted (https://support.google.com/googleplay/android-developer/answer/16430488, https://android-developers.googleblog.com/2025/07/new-tools-to-help-drive-success-for-one-time-products.html; the pin lists `inappproducts` without deprecation). `store push` reads with `onetimeproducts.list` and writes with `onetimeproducts.patch`, so the first push that sends a product converts it for good; the plan's `notes` say so whenever it updates an existing product: `one-time products are sent through Google's new one-time products API; a product it changes can no longer be managed through the older inappproducts API` — cost: a user whose backend still writes through `inappproducts` loses that path for the products droidless changes; the docs say so before the first push. Whether `onetimeproducts.list` lists a product never converted is acceptance H5. |
| D2 | **The subscription file** (settles roadmap question 2). `play/subscriptions/<productId>.yml` is Google's `Subscription` resource as YAML, with three changes: `packageName`, `productId` and `archived` are left out (the file name is the ID); a top-level `regionsVersion` (D4); and each base plan holds its offers as `offers:`, each Google's `SubscriptionOffer` without `packageName`, `productId` and `basePlanId`. Prices are text (D5). Example: `regionsVersion: "2022/02"`, `listings: [{languageCode: en-US, title: Pro, benefits: [No ads]}]`, `basePlans: [{basePlanId: monthly, state: ACTIVE, autoRenewingBasePlanType: {billingPeriodDuration: P1M}, regionalConfigs: [{regionCode: US, newSubscriberAvailability: true, price: 4.99 USD}], offers: [{offerId: trial, state: ACTIVE, phases: [{duration: P7D, recurrenceCount: 1, regionalConfigs: [{regionCode: US, free: {}}]}], regionalConfigs: [{regionCode: US, newSubscriberAvailability: true}], targeting: {acquisitionRule: {scope: {thisSubscription: {}}}}}]}]`. Google's own field names keep the file one-to-one with the reference (https://developers.google.com/android-publisher/api-ref/rest/v3/monetization.subscriptions) and let `SHAPES` check every key — cost: the file is more verbose than a hand-made format. |
| D3 | **The product file.** `play/products/<productId>.yml` is Google's `OneTimeProduct` as YAML without `packageName`, `productId` and the output `regionsVersion`, plus the top-level `regionsVersion` key (D4). Purchase options are Google's (`purchaseOptionId`, `buyOption{legacyCompatible, multiQuantityEnabled}` or `rentOption{rentalPeriod, expirationPeriod}`, `regionalPricingAndAvailabilityConfigs[{regionCode, price, availability}]`, `newRegionsConfig{usdPrice, eurPrice, availability}`, `state`). One-time product offers (discounts, pre-orders) are not managed in M9: pull writes none, push never sends one, the docs say so (D25) — none. |
| D4 | **`regionsVersion` is a key of every catalog file, and push never guesses it.** Google requires `regionsVersion.version` on every create and update and documents it only as "the version of available regions" (pin, `RegionsVersion`); `convertRegionPrices` answers the current one as `regionVersion.version` (https://developers.google.com/android-publisher/api-ref/rest/v3/monetization/convertRegionPrices). A file without it is the finding `has no regionsVersion — add regionsVersion: "<version>"; droidless pricing convert 1 USD prints the current one` (error). Pull writes the old file's value, else Play's `regionsVersion.version` of the product, else the one a single `convertRegionPrices` of `1 USD` answers (one call per pull, only when a file needs it). The value is text: a YAML string, quoted or plain (`2022/02` is one), is kept as written, and a YAML number is the finding `regionsVersion is a number — quote it: regionsVersion: "<version>"` (error), since a number cannot give back its source text (`1.10` reads as `1.1`) (pre-flight 15) — cost: a user copies an old version and Google refuses a new region's price; Google's message names it. |
| D5 | **Prices are text: `<amount> <CURRENCY>`.** `^(0|[1-9][0-9]{0,17})(\.[0-9]{1,9})? [A-Z]{3}$`; `4.99 USD` is `{currencyCode: USD, units: "4", nanos: 990000000}`; written back as the shortest decimal with at least two decimals when it has a fraction (`4.90 EUR`, `5 JPY`, `0.000000001 USD`). Wherever `SHAPES` says a field is `Money` (`price`, `usdPrice`, `eurPrice`, `absoluteDiscount`, and any other), the file holds text, and a Money object written out in full is accepted too (`{currencyCode, units, nanos}`). A catalog file is read with `droidless_core::parse_yaml_value` (YAML 1.2 booleans only), so an untyped `NO`, `yes` or `on` stays text and `to_wire` gives `"NO"` back; a `yes` written for a boolean field then fails Task 5's typed check instead of being sent changed (pre-flight 1). A number (`price: 4.99`), a comma (`4,99 EUR`), a sign or a lower-case code is the finding `<key> is not a price droidless reads — write it as 4.99 USD` — cost: none. |
| D6 | **How the catalog compares** (roadmap: "pull, then push sends nothing"). Only what the file holds is compared and sent ("An absent key is not managed", spec): a key absent from the file keeps Play's value, so Google's defaults (`resubscribeState`, `prorationMode`, `newSubscriberAvailability: false`) never show as changes. Arrays of objects are matched by their ID key, whatever their order: `listings` by `languageCode`, `regionalConfigs` and `regionalPricingAndAvailabilityConfigs` by `regionCode`, `basePlans` by `basePlanId`, `offers` by `offerId`, `purchaseOptions` by `purchaseOptionId`, `phases` by position; other arrays compare whole. Money compares by value (`5 USD` = `{units: "5"}`). A change's fields are leaf paths: `listings[en-US].title`, `basePlans[monthly].regionalConfigs[US].price`; `from`/`to` are the leaf as text (a price as D5 text, a string bare, anything else as compact JSON). `state` is managed: `ACTIVE` and `INACTIVE` are sent through the activate/deactivate endpoints (the resources' `state` "cannot be changed by updating the resource"); `DRAFT` and `INACTIVE_PUBLISHED` (a purchase option state) only match what Play holds, otherwise it is a plan error (20) `state DRAFT cannot be set: Play holds <state> — write ACTIVE or INACTIVE`, not a finding, since `store validate` reads nothing from Play; `state` is left out of every patch body and of the `updateMask` computation, and is sent only through the activate and deactivate endpoints (pre-flight 18). A catalog part is read, planned and pulled when `--only` names it, or when `play/` already holds its directory (`play/products/`, `play/subscriptions/`); otherwise it is neither read nor reported, so M4's commands keep working on apps with no monetization, and a Play-only product is not listed as remote-only until the directory exists or the part is named (pre-flight 4) — none. |
| D7 | **How the catalog is sent.** Every create and update is a `patch` with `allowMissing=true` (subscriptions, offers, one-time products: each "will be created" when missing, and then `updateMask` "is ignored"), `regionsVersion.version` from the file, `updateMask` the differing top-level fields joined by commas (subscription: of `listings, basePlans, taxAndComplianceSettings, restrictedPaymentCountries`; offer: of `phases, targeting, regionalConfigs, otherRegionsConfig, offerTags`; product: of `listings, purchaseOptions, offerTags, taxAndComplianceSettings, restrictedPaymentCountries`), and the body Play's resource with the file's keys written over it, merged per D6: a mapping key by key, an array with an ID key element by element on that key (the file's element merged over Play's element with the same ID, Play's elements without a file counterpart kept as Play holds them), other arrays (and `phases`, by position) replaced whole; a Play-only element leaves only through `--prune`'s delete endpoints, never by omission from a patch (so an unmanaged key or element keeps Play's value) (pre-flight 2); `state` is in neither body nor mask (D6). `latencyTolerance` is left to Google's default (latency-sensitive). The catalog is outside the edit: push sends it after the edit's commit and the data safety form, in this order: products (patch, then purchase option states through `purchaseOptions.batchUpdateStates`), subscriptions (patch), offers (patch), base plan activations, offer activations, offer deactivations, base plan deactivations, then `--prune` deletions (offers, base plans, subscriptions, products). A failure after the commit is `[account] the listing was committed, but <cause> — <the cause's fix>, then run droidless store push --only products,subscriptions` (20), so Google's own fix (a 403's permission) is kept; the data safety form's after-commit error gains `; products and subscriptions were not sent` when catalog steps were due; a catalog failure after n > 0 catalog requests adds `after <n> catalog change(s) were sent` to the cause (pre-flight 21); one before any commit keeps the existing form. Editing a base plan's price changes it for new subscribers only; Google's price migration (`migratePrices`) is not in M9, and the docs say so — cost: a large catalog makes one request per changed item. |
| D8 | **What push asks first.** Deletions (as M4) and deactivations: a base plan, offer or purchase option going to `INACTIVE` stops new buyers, which is the anti-goal's "halts". `StorePlan::deactivations()` counts them; the question is `Delete <d> item(s) that exist only on Play?` (no deactivation, M4's text), `Deactivate <a> base plan(s), offer(s) or purchase option(s), which new buyers then cannot buy?` (no deletion), or `Delete <d> item(s) that exist only on Play, and deactivate <a> base plan(s), offer(s) or purchase option(s)?`. Google deletes only draft base plans and offers and subscriptions that never had a published base plan ("This action is irreversible"); push does not pre-check that, and Google's refusal is the error — cost: a pruned subscription that was ever published fails with Google's message after the question. |
| D9 | **The Reporting API is generated from a pinned document** (settles roadmap question 4, with D10). `api/playdeveloperreporting-v1beta1.json` is pinned (`https://playdeveloperreporting.googleapis.com/$discovery/rest?version=v1beta1`, revision `20261130`; v1alpha1 has the same resources) and generated into `crates/droidless-play/src/generated/reporting/` by a profile in `droidless-play-gen` (Task 1): its calls are `Call::at(Api::Reporting, …)`, its schema names lose `GooglePlayDeveloperReportingV1beta1` and `GoogleType` (`ErrorIssue`, `DateTime`). Scope `https://www.googleapis.com/auth/playdeveloperreporting` (the document's only scope); the service account needs Play Console's "View app information" (M3 D-apps). Quota: "a default limit of 10 queries per second" (https://developers.google.com/play/developer/reporting/limits); droidless sends one request at a time and M2's retry handles a 429. `apps.search` (M3's hand-written call) moves to the generated one — cost: the generator learns one more document's quirks once. |
| D10 | **`vitals`.** Metric sets and their default metrics (`--metric` replaces them): `crash` (`crashRate`, `userPerceivedCrashRate`, `distinctUsers`), `anr` (`anrRate`, `userPerceivedAnrRate`, `distinctUsers`), `excessive-wakeups` (`excessiveWakeupRate`, `distinctUsers`), `stuck-wakelocks` (`stuckBgWakelockRate`, `distinctUsers`), `slow-start` (`slowStartRate`, `distinctUsers`), `slow-rendering` (`slowRenderingRate20Fps`, `slowRenderingRate30Fps`, `distinctUsers`), `lmk` (`userPerceivedLmkRate`, `distinctUsers`), `errors` (`errorReportCount`, `distinctUsers`) (metric names from the pinned document; https://developers.google.com/play/developer/reporting/metricset-intro). The memory sets of v1beta1 are left out. `vitals freshness <set>` is the set's `get` (its `freshnessInfo`); `vitals query <set>` reads the freshness first, then queries `DAILY` (time zone `America/Los_Angeles`, the only one Google supports) or `--hourly` (`UTC`) from `--from <YYYY-MM-DD>` (default 28 days before the end) to `--to` (default the freshness's `latestEndTime`), `--by <dimension>` repeated (Google's names: `versionCode`, `apiLevel`, `countryCode`, `deviceModel`, …, passed through), `pageSize` 10000 (Google's maximum), and follows `nextPageToken` by sending it in the body, at most `PAGE_LIMIT` pages. The loop is `fn query_pages(play, set, body) -> Result<Vec<Value>>` in `vitals.rs`, since the generator marks paging only for a query `pageToken` and `Paging` has no body variant: it sends the generated call through `call_value` with `pageToken` set from each answer's `nextPageToken`, and refuses a token that comes back with `pages_by`'s error text (pre-flight 16). `vitals anomalies` is `anomalies.list`. A guide calls `errors` alpha-only, the pinned v1beta1 document has it; Google's answer decides — cost: the table is reviewed when the pin changes. |
| D11 | **`errors`.** `errors issues [--days <n>]` is `vitals.errors.issues.search` over the last `n` days (default 28, `interval` in `America/Los_Angeles`); `errors reports [--issue <id>] [--days <n>]` is `vitals.errors.reports.search` with `filter=errorIssueId = <id>` when given. The issue ID is checked `^[0-9A-Za-z_-]{1,200}$` before any token: `[usage] <id> is not an error issue ID — pass the ID droidless errors issues prints` (64) — none. |
| D12 | **The report bucket** (settles roadmap question 3). No API names it: Play Console's "Download reports" page has "Copy Cloud Storage URI", and the bucket starts `pubsite_prod_` (`pubsite_prod_rev_01234567890987654321`; the same page also shows `pubsite_prod_0123456789`) (https://support.google.com/googleplay/android-developer/answer/6135870). `reports` takes `--bucket <id>`, else `reports.bucket` of the user config (new key, `docs/config.md`); `gs://` and a trailing `/` are stripped; the rest must match `^pubsite_prod_[a-z0-9_]{1,200}$`, else `[usage] <x> is not a Play report bucket — copy the Cloud Storage URI from Play Console › Download reports` (64); none is `[usage] droidless does not know your report bucket — pass --bucket, or set reports.bucket in config.yml` (64). Folders (`--kind`): `installs` `stats/installs/`, `crashes` `stats/crashes/`, `ratings` `stats/ratings/`, `store-performance` `stats/store_performance/`, `reviews` `reviews/`, `subscriptions` `financial-stats/subscriptions/`, `sales` `sales/`, `earnings` `earnings/`, `invoices` `invoice_billing_reports/`; the per-app kinds (all but `sales`, `earnings`, `invoices`) keep names holding `_<package>_` when an app is known. Files are downloaded as they are (UTF-16 CSV or ZIP). The calls are the Cloud Storage JSON API's `objects.list` (`GET storage/v1/b/<bucket>/o?prefix=`, `pageToken` paging) and `objects.get` with `alt=media`, scope `https://www.googleapis.com/auth/devstorage.read_only`, built by hand in `crates/droidless-play/src/bucket.rs` as `Call::at(Api::Storage, …)` and sent by `Play`: pinning Storage's whole document for two methods is out of proportion. Bulk reports need "View app information" set to Global, financial ones "View financial data" Global (same page); a 403's fix says so — cost: two hand-written calls to keep. |
| D13 | **`orders`.** `orders show <orderId>…` is `orders.get` for one ID and `orders.batchget` for 2 to 1000 (Google's bound); `orders refund <orderId> [--revoke]` asks `Refund order <id>{ and revoke the purchased item}? This cannot be undone.` (refused under `--no-input` without `--yes`), with `--dry-run` reading the order and showing its `total` and `state`; Google refuses orders older than 3 years (pin). An order ID is checked `^[A-Za-z0-9._-]{1,100}$` before any token: `[usage] <id> is not an order ID — pass an ID such as GPA.1234-5678-9012-34567` (64) — none. |
| D14 | **`purchases`: the token comes from standard input, never argv** (golden rule 6; the generator types `token` as `Secret`). `purchases show product|subscription`, `purchases acknowledge product --product <id> | subscription --subscription <id>`, `purchases consume --product <id>`, `purchases revoke --refund prorated|full`, `purchases defer --by <ISO 8601 duration>` read one token from standard input (trimmed, at most 4096 bytes; at most 4097 bytes are read, and more is `[usage] the purchase token on standard input is longer than 4096 bytes — pipe the token alone` (64), pre-flight 22). A terminal on standard input is `[usage] droidless reads the purchase token from standard input, which is a terminal — pipe it in: droidless purchases show product < token.txt` (64); an empty input `[usage] there is no purchase token on standard input — pipe the token into droidless` (64). Calls: `productsv2.getproductpurchasev2`, `subscriptionsv2.get`, `products.acknowledge`, `subscriptions.acknowledge`, `products.consume`, `subscriptionsv2.revoke` (`revocationContext.{proratedRefund|fullRefund}`), `subscriptionsv2.defer` (`deferralContext{etag from subscriptionsv2.get, deferDuration, validateOnly}`; `--dry-run` sends `validateOnly: true`, Google's own dry run). `consume` and `revoke` ask first (they end an entitlement) (stdin holds the token, so the question is always refused without `--yes`: `[input] this would ask: <question> — pass --yes` (23); a vault must be unlocked with `droidless unlock`, or a system store used, since the token occupies stdin) (pre-flight 3) — none. |
| D15 | **No purchase token is printed.** `droidless_play::redacted(value)` replaces every string under a secret-named key (`droidless_http::is_secret_field`: `purchaseToken`, `linkedPurchaseToken`, …) with `<redacted>`, through `droidless_http::redact_where(&mut Value, fn(&str) -> bool)`, the trace's own walk with the predicate as a parameter (the trace passes `is_secret_name`, which also hides `value`; `redacted` passes `is_secret_field`: one walk, two predicates) (pre-flight 19); every command that prints an order, a purchase or a voided purchase prints it through `redacted`, in human and JSON output. M3's note binds: the generated types' `Serialize` reveals secrets — cost: a user cannot copy a token from droidless's output; the order ID identifies the purchase. |
| D16 | **`voided list`.** `purchases.voidedpurchases.list`, `--since <YYYY-MM-DD>` (default and floor: 30 days back, "The API can only show voided purchases that have occurred during the past 30 days"), `--subscriptions` (`type=1`), `--partial` (`includeQuantityBasedPartialRefund=true`), `maxResults=1000`, token paging (https://developers.google.com/android-publisher/voided-purchases; quota 6000 a day and 30 in any 30 seconds per app, which `PAGE_LIMIT` pages of 1000 never reach in practice) — none. |
| D17 | **`recovery`** (`apprecovery`). `recovery list --version-code <n>` (Google requires it); `recovery create (--versions <c,…> | --range <start>-<end>) [--regions <CC,…>] [--sdks <n,…>] [--all-users]` makes a draft with `remoteInAppUpdate.isRemoteInAppUpdateRequested = true` (the only action the API has); `recovery create`, `deploy` and `cancel` take `--dry-run` (read, print, send nothing) (pre-flight 28); `recovery deploy <id>` and `recovery cancel <id>` ask (`Deploy recovery action <id> to the users it targets? It cannot be undone.`, `Cancel recovery action <id>?`). `addTargeting` is not exposed (the spec lists four verbs). Statuses print as Google sends them (`RECOVERY_STATUS_DRAFT`, `…_ACTIVE`, `…_CANCELED`, `…_GENERATION_IN_PROGRESS`, `…_GENERATION_FAILED`) — none. |
| D18 | **`device-tiers`.** `list`, `show <id>`, `create --file <config.json|.yml> [--allow-unknown-devices]`. The file is Google's `DeviceTierConfig` without `deviceTierConfigId` (a top-level `deviceTierConfigId` is the problem `deviceTierConfigId is set by Google — remove it`, not a silent drop; pre-flight 29), a YAML file read with `parse_yaml_value` (pre-flight 1), checked by `SHAPES` (unknown keys refused) and by one rule Google states: no tier at `level: 0` ("tier 0 is implicitly defined as a global fallback") (https://developers.google.com/android-publisher/api-ref/rest/v3/applications.deviceTierConfigs). The API has no update or delete, so `create` says `Device tier configs cannot be changed or deleted afterwards.` and supports `--dry-run` (prints the body, sends nothing); it asks first, `Create device tier config for <package>? It can never be deleted.`, which `--yes` answers (Task 11 ruling, amended from "does not ask") — cost: one question per create. |
| D19 | **`notifications setup`** (Real-time developer notifications). `notifications setup --cloud-project <id> [--topic <name>]` (default `play-notifications`) with the person's Cloud login, as `cloud bootstrap` gets it (`Context::cloud_login`): enables `pubsub.googleapis.com` (Service Usage, as bootstrap enables APIs), creates `projects/<p>/topics/<t>` (`PUT https://pubsub.googleapis.com/v1/projects/<p>/topics/<t>`; 409 means it exists, which is fine), reads the topic's IAM policy (`GET …:getIamPolicy`, policy version 3; a policy without an `etag` is refused) and, if `serviceAccount:google-play-developer-notifications@system.gserviceaccount.com` lacks `roles/pubsub.publisher`, adds it with the policy's `etag` (`:setIamPolicy`); then prints the `[web]` step: Play Console › Monetize › Monetization setup › Real-time developer notifications: enable, enter the topic name, Send Test Message, choose the notification types (https://developer.android.com/google/play/billing/getting-ready). Without a Cloud login it prints the same steps by hand (`gcloud pubsub topics create`, `gcloud pubsub topics add-iam-policy-binding`). `--dry-run` reads and sends nothing. Exit 0 with the Console step listed as `left` (like bootstrap's invitation): the Cloud half is the command's job, and the Console half has no API. Topic names: `^[A-Za-z][A-Za-z0-9._~+%-]{2,254}$`, not starting `goog` (Pub/Sub's resource name rules, https://cloud.google.com/pubsub/docs/pubsub-basics). `pubsub.googleapis.com` joins `droidless-http`'s other hosts — cost: the spec's credentials table names the Cloud login for bootstrap only (see the contradictions); Task 13 amends the spec's credentials table and workspace row (pre-flight 8). |
| D20 | **`promo-codes`, `integrity show|link`, `inbox list|show` are checklists** (M6 has not run; roadmap). Each prints nothing on stdout and fails `[web] <what> needs a Play Console session, which droidless does not have yet — <checklist title>: <steps joined by "; ">; start at <console URL>` (24), with `<what>` a singular noun phrase (`the promo codes page`, `Play Integrity`, `the Console inbox`), one template with no grammar branch (pre-flight 13), and with the title and steps of its `WebStep` (a step's own ` — ` written as `: `, so the text holds exactly one ` — `; pre-flight 23): promo codes at Play Console › Monetize with Play › Promo codes; integrity at Release › App integrity (link a Cloud project, view settings); inbox at the Console's Inbox. Registered `Never` (they ask nothing) — none. |
| D21 | **Single-item commands act on Play directly.** `products|subscriptions activate|deactivate|delete` and `offers activate|deactivate|delete` call the endpoints at once, deactivate and delete ask, and when `play/` holds a file for the item whose `state` now disagrees the command adds the line `play/<file> still says <state>; the next store push sets it back`; the line is added only when `context.play_dir()` resolves and `load` finds the file, and any failure to find `play/` is silent, since it is a hint (pre-flight 27) — cost: none. |
| D22 | **Provision's `products` area becomes real.** For each catalog file: `create` (missing on Play), `send` (differs), `none` (same), each `checked: true`; apply sends them with the push's catalog code after the other areas; the M5 note "managed from milestone 9" goes away. Without catalog files the area keeps one `none` step `no products or subscriptions in play/` (never `--prune`). `observe_play` reads the catalog (D6's rule for which parts) outside the edit and plans it with `prune: false`; Play-only items are `drift` with the fix `droidless store push --only products,subscriptions --prune`. Apply refuses a catalog plan whose `deactivations() > 0`, as it refuses drops for `listing`: `[listing] the products area now deactivates <n> item(s) — run droidless store push --only products,subscriptions, which asks first` (20), so provision keeps "never deletes" and D8's question, and a deactivation in a file is applied only by `store push` (pre-flight 5) — none. |
| D23 | **`pricing convert <amount> <CURRENCY> [--tax-category <code>]`.** One `convertRegionPrices`; prints one line per region (`US  4.99 USD  (tax 0.00 USD)`), the other-regions prices, and `regions version 2022/02`; `--json` is `{packageName, conversion: Google's answer}` (pre-flight 24) — none. |
| D24 | **Catalog file errors.** YAML that does not parse, a top level that is not a mapping, or a file over 1 MiB: `[config] play/<kind>/<file> …` (10), as `play/app.yml` is refused (M4). Everything else is a `store validate` finding (`[listing]`, 20, through "play/ has N problem(s)"): a file name that is not an ID (subscriptions `^[a-z0-9][a-z0-9._]{0,39}$`, products `^[a-z0-9][a-z0-9._]*$`, base plan, offer and purchase option IDs `^[a-z0-9][a-z0-9-]{0,62}$`, from the reference), a key `SHAPES` does not list (`<path> is not a field of <Schema>`), a price (D5), a state (D6), a missing `regionsVersion` (D4), the same ID twice in one array — none. |
| D25 | **Not in M9:** one-time product offers, base plan price migration, `externaltransactions`, `orders.reviewrefund`, `apprecovery.addTargeting`, the Reporting API's memory metric sets. Each is reachable through `droidless api` — none. |
| D26 | **`live-check` gains two read-only checks:** `catalog` (`monetization.subscriptions.list` and `onetimeproducts.list`, `unknown_fields`) and `vitals` (`vitals.crashrate.get`, `unknown_reporting_fields`) — none. |
| D27 | **The flaky session test retries a stall, not a failure.** M8 measured the binary stalling before dyld (an empty C program stalled the same way; once started the command takes 24 ms), so no wait exists in droidless to remove. The test runs the command up to three times, each bounded at 60 s, and retries only an attempt that was killed by the bound (no exit status) with the marker file absent; any attempt that exits is asserted at once. A comment cites M8's ledger line 21 — cost: a real hang shows as three timeouts (3 minutes) instead of one. |
| D28 | **Resume hints carry the global options.** `droidless run --from <stage>` hints become `droidless run [--project <dir>] [--app <package>] [--config <file>] [--docker] --from <stage>`, each value a POSIX shell word: unchanged when every character is in `A-Za-z0-9_@%+=:,./-`, else in single quotes with `'` written `'\''` — cost: on Windows the quoting is POSIX's, which `cmd` reads differently; droidless builds on Linux and macOS only. |

## The roadmap's "settle first" questions

1. **Whether `inappproducts` is still needed beside `monetization.onetimeproducts`:** no (D1). Google
   keeps `inappproducts` for products made through it until they are converted; droidless writes
   through the new service only and says, in the plan, that this converts a product for good.
2. **The layout of a subscription file with its base plans and offers:** D2 (Google's
   `Subscription` as YAML, offers nested under their base plan, `regionsVersion` on top, prices as
   text), compared by D6 and sent by D7.
3. **How the report bucket's name is found:** it is not, through any API (D12). The user copies it
   once from Play Console › Download reports into `--bucket` or `reports.bucket`.
4. **The scope and quotas of the Reporting API:** scope `playdeveloperreporting`, "View app
   information" in Play Console, 10 queries per second by default (D9).

## Global Constraints

- The Global Constraints of M1–M8 hold, with "How every task runs": tests first and failing;
  implement; the named tests pass with clippy clean; commit.
- **No new external crate.** No new internal edge but `droidless-cloud` → nothing new (it already
  has `droidless-http`); `droidless-manifest` stays free of `droidless-play` (the catalog's schema
  checks live in `droidless-store`). If a task seems to need more, stop and report.
- **Every Play and Reporting call is a generated function sent by `Play`**, never a hand-built URL;
  the only hand-built calls are the two Cloud Storage reads of D12 (`droidless-play/src/bucket.rs`)
  and the Pub/Sub and Service Usage calls of D19 (`droidless-cloud`). Nothing under
  `crates/droidless-play/src/generated/` is edited by hand.
- **No test reaches the network.** Every test scripts the transport (`ScriptedTransport`;
  `Home::with_play`, `edit`, `answer`, `empty`, `calls`, and Task 9's `Home::token`, pre-flight 14) and asserts the
  method, path, query and body sent. A command that uses two scopes needs one token answer per scope.
- **Secrets:** a purchase token is never in argv, a log, `--verbose`, `--json`, a human line or an
  error (D14, D15); no new option is named like a secret (`cli_test.rs`). The Cloud login is used only
  by `cloud bootstrap` and `notifications setup`.
- **What asks first** (through `context.confirm`; refused under `--no-input` without `--yes`, exit 23):
  every delete, deactivate, refund, consume, revoke, recovery deploy and cancel, and a push with
  deletions or deactivations (D8). `purchases consume` and `purchases revoke` read the token from stdin, so their question is always refused without `--yes` (D14, pre-flight 3). `--dry-run` on every command that changes something, sending
  nothing (D14's `defer` sends Google's own `validateOnly`).
- **Errors** are `[stage] cause — fix` with exactly one ` — `: usage 64, config 10, account and listing
  20, input 23, web 24 (`Stage::WebSession`). Google's refusals keep M3's `api_error` form; a 403 of
  the Reporting API, the bucket or a purchase names the Play Console permission (D9, D12, and "View
  financial data" for orders and purchases).
- **JSON:** one document; Google's field names for Google's values; `dryRun` on every command that
  changes something; `packageName` on every per-app command, a Google answer wrapped as `{packageName, …Google's fields}` (freshness under `freshness`, anomalies under `anomalies`, errors under `issues`/`reports`, a conversion under `conversion`) (pre-flight 24).
- **IDs a user types** are checked before any token (D11, D13, D24's patterns, recovery IDs
  `^[0-9]{1,20}$`, device tier config IDs `^[0-9]{1,20}$`) and quoted with `quoted` in refusals.
- Test names `outcome_when_condition`, at most 90 characters; `// Arrange`, `// Act`, `// Assert`;
  sibling `*_test.rs`. A test that asserts nothing was sent also asserts one positive result.
- **Every new command:** a variant and its `clap::Args` in `cli.rs`, a `REGISTRY` row and a `path_of`
  arm in `registry.rs`, a dispatch arm in `commands/mod.rs`, a row in `registry_test.rs` when it has
  required arguments. API commands are `MayAsk` (the store may ask for a passphrase), `notifications setup` among them, as `cloud bootstrap` is (pre-flight 28); D20's are `Never`.
- The docs clause binds at the end: Task 13 writes the pages; the reviews of Tasks 0–12 do not ask
  for them. A test found green on its first run is reported as "green on first run" with its reason.
- **Nothing dead at a commit**: an item built in one task and read in a later one carries
  `#[cfg_attr(not(test), expect(dead_code, reason = "<who reads it>"))]`, removed by the reader.

**What M1–M8 give every task** (use without a "Consumes" line): everything M5's Global Constraints
list, plus `Play::{call, call_value, all, download, change, read}`, `call::{Call, segment, reserved,
Paging, Empty, Download}`, `droidless_play::{unknown_fields, PAGE_LIMIT}`,
`droidless_http::is_secret_field`, `droidless_manifest::{PlayDir, load, validate, Finding, Severity,
Part, Parts}`, `droidless_core::parse_yaml` (public; Task 2 adds `parse_yaml_value` beside it; pre-flight 15),
`droidless_store::{StorePlan, StoreChange, FieldChange, Action, plan, push, pull, render, WebStep,
console_url}`, `Context::{play, require_app, listing_app, play_dir, confirm, read_input,
cloud_login, project_file}`, `droidless_cloud::{Cloud, Step}`, `Home::{new, with_play, edit,
answer, empty, bytes, calls, project, file, config, run, run_typing}`.

## Review Focus

1. **A catalog value read as another type.** A region `NO` or `ON`, a price written as a number
   (`price: 4.99`), `regionsVersion: 2022/02` unquoted, a duration `P1M` beside a boolean-looking
   `yes`: read as the text the user meant or refused as a finding naming the file and key, never
   sent changed. Tasks 2, 3, 4 (`to_wire_keeps_region_no_as_text_when_read_from_yaml`,
   `catalog_file_reads_an_unquoted_regions_version_as_text_when_loaded`,
   `catalog_file_keeps_region_no_as_text_when_loaded`; catalog files are read with `parse_yaml_value`, pre-flight 1).
2. **A push that silently stops sales.** `state: INACTIVE` in a file, a base plan or offer removed
   under `--prune`, a single-item `deactivate`: asked first, refused under `--no-input` without
   `--yes`, nothing sent by `--dry-run`. Tasks 5, 7
   (`push_is_exit_23_when_a_deactivation_needs_an_answer_under_no_input`); a patch body that drops a base plan or a region Play holds is the same harm
   (`plan_keeps_a_play_only_base_plan_in_the_body_when_prune_is_off`, pre-flight 2).
3. **A purchase token leaking.** From argv, into `--verbose`, into `--json` of an order, a
   subscription purchase (`linkedPurchaseToken`) or a voided purchase, into an error. Tasks 2, 8
   (`purchases_show_prints_no_linked_token_when_google_sends_one`).
4. **Money at its edges.** `0.99`, `1000000`, nine decimals, a tenth decimal, `5 JPY`, `-1 USD`,
   `4,99 EUR`, a lower-case code, nanos written back (`4.9` ↔ `4.90`). Task 2.
5. **Pull, then push, sends something.** Google's defaults absent from the file, Money as
   `{units: "5"}` against `5 USD`, arrays in another order, an offer Play lists under `-` but the file
   nests. Tasks 4, 6 (`pull_then_plan_sends_nothing_when_play_holds_defaults_the_file_omits`).

## File structure

| Path | Responsibility |
|---|---|
| `crates/droidless-cli/src/commands/{mod,build}.rs`, `commands/mod_test.rs` (new), `commands/{run,setup}_test.rs`, `crates/droidless-build/src/{workcopy,cargo}{,_test}.rs`, `crates/droidless-cli/tests/cli.rs`, `docs/docker.md` | carried items (Task 0) |
| `crates/droidless-play-gen/src/{profile,model,emit,methods,types,names}.rs`, `api/playdeveloperreporting-v1beta1.json`, `justfile`, `scripts/gen-api-check.sh`, `.github/workflows/api-drift.yml`, `lanekeep/rules/generated-header.rule.ts`, `crates/droidless-play/src/{call,client,reporting,lib}.rs`, `generated/reporting/` | the second document (Task 1) |
| `crates/droidless-play/src/{money,shape}.rs`, `crates/droidless-core/src/config.rs`, `crates/droidless-http/src/trace.rs` | prices, YAML ↔ wire, redaction, `parse_yaml_value`, `redact_where` (Task 2; pre-flight 1, 19) |
| `crates/droidless-manifest/src/{parts,layout,tree,catalog,validate}.rs` | catalog files and parts (Task 3) |
| `crates/droidless-store/src/catalog/{mod,read,plan,send}.rs`, `{plan,build,remote,render,push}.rs`, `crates/droidless-store/Cargo.toml`, `crates/droidless-core/src/config.rs` | the catalog's remote, plan and steps (Task 4; pre-flight 9, 30) |
| `crates/droidless-store/src/push.rs`, `provision/{observe,mod,plan,apply}.rs`, `crates/droidless-cli/src/commands/store.rs` | push and provision (Task 5; pre-flight 5) |
| `crates/droidless-store/src/pull.rs` | pull (Task 6) |
| `crates/droidless-cli/src/commands/{products,subscriptions,offers,pricing,live_check}.rs` | Task 7 |
| `crates/droidless-cli/src/commands/{orders,purchases,voided}.rs` | Task 8 |
| `crates/droidless-cli/src/commands/{vitals,errors,live_check}.rs`, `crates/droidless-cli/src/home_test.rs` | Task 9 (pre-flight 14) |
| `crates/droidless-play/src/bucket.rs`, `crates/droidless-core/src/config.rs`, `crates/droidless-cli/src/commands/reports.rs` | Task 10 |
| `crates/droidless-cli/src/commands/{recovery,device_tiers}.rs` | Task 11 |
| `crates/droidless-cloud/src/pubsub.rs`, `crates/droidless-http/src/hosts.rs`, `crates/droidless-store/src/web.rs`, `crates/droidless-cli/src/commands/{notifications,promo_codes,integrity,inbox}.rs` | Task 12 |
| `docs/{monetization,orders,vitals,reports,recovery,notifications,config,listing,generated-api,architecture,README}.md`, `docs/acceptance-m9.md`, `docs/superpowers/program.md`, `docs/superpowers/specs/2026-11-30-droidless-design.md`, `AGENTS.md` | Task 13 (pre-flight 8, 20) |

Every task touching the CLI also edits `crates/droidless-cli/src/{cli,registry,registry_test}.rs`
and `commands/mod.rs`.

---

### Task 0: Carried from M8

#### Part 0.1: resume hints repeat `--project`, `--app` and quote paths (D28)

**Files:** Modify `crates/droidless-cli/src/commands/mod.rs` (`run`, `resumed_alike`); create
`crates/droidless-cli/src/commands/mod_test.rs` (`#[cfg(test)] #[path = "mod_test.rs"] mod tests;`);
test `crates/droidless-cli/src/commands/run_test.rs`.

**Interfaces:**
- Produces: `pub(crate) fn shell_word(text: &str) -> Cow<'_, str>`;
  `struct Resume<'a> { project: Option<&'a Path>, app: Option<&'a str>, config: Option<&'a Path>, docker: bool }`;
  `fn resumed_alike(error: Error, resume: &Resume<'_>) -> Error` (option order `--project`, `--app`,
  `--config`, `--docker`; stage and status kept).

| Test | Assert |
|---|---|
| `shell_word_leaves_a_plain_path_when_it_needs_no_quotes` | `/w/app-1/x.yml` unchanged |
| `shell_word_quotes_a_path_when_it_holds_a_space` | `/tmp/my apps/a.yml` → `'/tmp/my apps/a.yml'` |
| `shell_word_escapes_a_single_quote_when_one_is_inside` | `it's` → `'it'\''s'` |
| `resumed_alike_repeats_project_and_app_when_both_were_given` | fix `… then run droidless run --from sign` → `… then run droidless run --project /w/app --app com.x --from sign` |
| `resumed_alike_quotes_the_config_path_when_it_holds_a_space` | `--config '/tmp/my apps/a.yml' --docker --from build` |
| `resumed_alike_keeps_the_error_when_no_option_was_given` | fix, stage and exit code unchanged |
| `run_hint_names_project_and_app_when_a_stage_fails_after_both_were_given` (run_test) | a scripted Gradle failure with `--project <dir> --app com.example.app`: messages hold `droidless run --project <dir> --app com.example.app --from build` |

- [ ] **Step 1:** Write the tests above. **Step 2:** `cargo nextest run -p droidless-cli shell_word resumed_alike run_hint_names` → FAIL (`shell_word` not defined).
- [ ] **Step 3:** Implement; `run` builds `Resume` from `context.global.{project, app, config}` and `docker_of(command)`.
- [ ] **Step 4:** Same command → PASS; the existing `--config`/`--docker` hint tests still pass.
- [ ] **Step 5:** Commit `fix(cli): repeat --project and --app in resume hints and quote paths`.

#### Part 0.2: the jniLibs check from the checkout root

**Files:** Modify `crates/droidless-cli/src/commands/build.rs` (~L772, `empty_jni_libs`),
`crates/droidless-build/src/workcopy.rs` (`remove_tree_below`'s fix); tests
`crates/droidless-build/src/workcopy_test.rs`, `crates/droidless-cli/src/commands/build_test.rs`.

**Rules:** When the project is in a git checkout (`checkout_root(runner, project)`, as Docker's
in-place mount finds it, M8 final ruling), `empty_jni_libs` calls `remove_tree_below(root, relative)`
with the checkout root and the jniLibs path relative to it, so a symlink in any folder between the
root and the project is refused too; outside a checkout it keeps the project as the root. The
refusal becomes `[build] <link> is a symlink, which droidless does not follow to remove <relative> — replace the symlink <link> with a directory, or remove .droidless/build, then run droidless run --from prepare` (12); the existing test's expected fix is updated. `empty_jni_libs` now runs `git rev-parse` through the build's runner, so the existing scripted cargo build tests in `build_test.rs` script that call too, answering 128 (no checkout) where the test is not about it, since the scripted runner answers in order (pre-flight 26).

| Test | Assert |
|---|---|
| `remove_tree_below_refuses_when_a_folder_above_the_project_is_a_symlink` (`#[cfg(unix)]`) | root `r`, `r/apps` a symlink to elsewhere, relative `apps/game/.droidless/build/prepare/shell/app/src/main/jniLibs`: exit 12, cause names `r/apps`; the link's target is untouched |
| `build_refuses_jni_libs_when_a_checkout_folder_above_the_cargo_project_is_a_link` (`#[cfg(unix)]`, build_test) | a cargo project at `<checkout>/apps/game` whose `apps` is replaced by a link after prepare: exit 12, no `cargo ndk` ran |

- [ ] **Steps 1–5** as in 0.1; commit `fix(build): refuse a symlink between the checkout root and jniLibs`.

#### Part 0.3: setup tests assert `ready`; the buildx line

**Files:** `crates/droidless-cli/src/commands/setup_test.rs` (L2145, L2178); `docs/docker.md`.

- [ ] **Step 1:** In `setup_asks_the_source_and_no_missing_directory_when_a_tauri_overlay_was_never_prepared` and `setup_asks_no_missing_directory_when_a_cargo_overlay_was_never_prepared` add `assert_eq!(ran.json()["ready"], true);` (M8 final I1: an unprepared overlay whose tools are all found is ready). If the fixture lacks what `ready` counts, the test's home gains it (`with_tools`), not a weaker assertion.
- [ ] **Step 2:** `cargo nextest run -p droidless-cli never_prepared` → PASS (report "green on first run" if so, with the reason).
- [ ] **Step 3:** `docs/docker.md`, in the kits section: "If your default `docker buildx` builder uses the `docker-container` driver, it cannot see images in Docker's own image store, so a kit's `FROM droidless:…` looks for the base on Docker Hub and fails. Run `docker buildx use default` before `droidless setup --docker`."
- [ ] **Step 4:** Commit `test(setup): assert ready for never-prepared overlays`.

#### Part 0.4: a work copy inside the source; Windows cargo path tests

**Files:** Modify `crates/droidless-build/src/workcopy.rs` (`sync`); tests
`crates/droidless-build/src/{workcopy,cargo}_test.rs`, `crates/droidless-cli/src/commands/prepare_test.rs`.

**Rules:** Before git runs, `sync` compares the canonical source with the work copy's path (its
nearest existing ancestor canonicalised, then the rest joined): a work copy at or under the source is
`[prepare] the work copy <work> is inside the overlay's source <source> — point droidless's cache (XDG_CACHE_HOME) at a directory outside <source>` (19), with nothing written.

| Test | Assert |
|---|---|
| `sync_refuses_when_the_work_copy_is_inside_the_source` | exit 19; no git call; `work` not created |
| `prepare_is_exit_19_when_xdg_cache_home_is_inside_the_overlay_source` (prepare_test) | `XDG_CACHE_HOME=<source>/.cache`: exit 19; the source tree unchanged |
| `cargo_app_is_exit_19_when_the_manifest_is_on_another_drive` (`#[cfg(windows)]`) | manifest `D:\w\Cargo.toml`, project `C:\w`: exit 19 naming the package |
| `cargo_app_is_exit_19_when_the_manifest_is_on_a_share` (`#[cfg(windows)]`) | `\\server\share\w\Cargo.toml` vs `C:\w`: exit 19 |
| `cargo_app_accepts_a_verbatim_drive_when_its_letter_case_differs` (`#[cfg(windows)]`) | project `\\?\c:\w`, manifest `C:\w\app\Cargo.toml`: `Ok`, relative `app\Cargo.toml` |

- [ ] **Steps 1–5**; the Windows tests run on GitHub's Windows runner (locally they are compiled by `cargo clippy --target x86_64-pc-windows-msvc --tests`); commit `fix(prepare): refuse a work copy inside the overlay's source`.

#### Part 0.5: the session test retries a stall (D27)

**Files:** `crates/droidless-cli/tests/cli.rs` (`session` module, L272).

- [ ] **Step 1:** Add `fn output_retrying_stalls(build: impl Fn() -> Command, attempts: u32) -> Output` in the `session` module: each attempt `.timeout(Duration::from_secs(60))`; an output with `status.code() == None` and the marker absent is retried; any other is returned; after `attempts` stalls it panics with `the binary stalled before running <attempts> times (M8 ledger L21: an exec stall before dyld)`. The test calls it with 3 and keeps its three assertions.
- [ ] **Step 2:** `cargo nextest run -p droidless-cli --test cli session_refuses` → PASS.
- [ ] **Step 3:** Commit `test(cli): retry the session test only when the binary stalls before running`.

---

### Task 1: The Reporting API, generated

**Files:**
- Create: `crates/droidless-play-gen/src/profile.rs`, `profile_test.rs`; `api/playdeveloperreporting-v1beta1.json` (through `just pin-api`, canonical form); `crates/droidless-play/src/generated/reporting/` (through `just gen-api`).
- Modify: `crates/droidless-play-gen/src/{main,model,emit,methods,types,names}.rs` and their tests; `justfile` (`gen-api`, `pin-api`); `scripts/gen-api-check.sh`; `.github/workflows/api-drift.yml` (the reporting compare is a second job or matrix entry, the same summary form, its own issue title `Reporting API drift`, its own label `api-drift-reporting` and its own concurrency group; every `gh label create`, `gh issue list --label` and `gh issue create --label` in it uses that label, and the summary file names the document, since the label is the issue's identity in this workflow; pre-flight 7); `lanekeep/rules/generated-header.rule.ts` (accepts either header) and its fixture; `crates/droidless-play/src/{call,client,reporting,lib}.rs`. `Home::token` is Task 9's, its first user (pre-flight 14).

**Interfaces:**
- Produces (droidless-play):
  ```rust
  pub enum Api { Publisher, Reporting, Storage }   // Debug, Clone, Copy, PartialEq, Eq
  impl Api { pub const fn root(self) -> &'static str; pub const fn scope(self) -> &'static str; }
  // roots: https://androidpublisher.googleapis.com/, https://playdeveloperreporting.googleapis.com/,
  //        https://storage.googleapis.com/; scopes: androidpublisher, playdeveloperreporting,
  //        devstorage.read_only (the URLs droidless-http's API_HOSTS holds)
  pub struct Call<R> { …, pub api: Api }
  impl<R> Call<R> { pub fn at(api: Api, method: Method, path: &str, answer: Option<&'static str>) -> Result<Self>; }
  // Call::new is Call::at(Api::Publisher, …); upload and download_service stay Publisher
  pub mod generated::reporting { pub mod types; pub mod shapes; pub mod apps; pub mod anomalies; pub mod vitals; }
  pub fn unknown_reporting_fields(schema: &str, value: &Value) -> Vec<String>;
  ```
  `Play::{call, call_value, all, download}` ask for `call.api.scope()`; `Play::search_apps` sends the
  generated `reporting::apps::search` (`pageSize=1000`) and keeps its signature and its own `SearchPage`/`ReportingApp` page types, so M3's `search_apps_is_a_shape_error_when_an_app_has_no_package_name` still decides (pre-flight 17).
- Produces (gen): `pub(crate) struct Profile { document: &'static str, pin: &'static str, root_url: &'static str, api: Option<&'static str>, module: &'static str, strip: &'static [&'static str], own_modules: &'static [&'static str] }`; `pub(crate) fn profile_of(doc: &Document) -> Result<&'static Profile>`. Publisher: document `androidpublisher`, pin `api/androidpublisher-v3.json`, `api: None` (emits `Call::new`, byte-identical to today), module `crate::generated`, own modules `reporting, shapes, types`. Reporting: `playdeveloperreporting`, `api/playdeveloperreporting-v1beta1.json`, `api: Some("Reporting")` (emits `Call::at(Api::Reporting, Method::X, …)` and imports `crate::call::Api`), module `crate::generated::reporting`, strip `GooglePlayDeveloperReportingV1beta1` then `GoogleType`, own modules `shapes, types`. `Document` gains `name` (the document's `name`).

**Rules:**
- An unknown document is `[run] droidless-play-gen knows no profile for the document <name> — generate api/androidpublisher-v3.json or api/playdeveloperreporting-v1beta1.json` (2). Two schemas stripping to one name is `[run] the schemas <a> and <b> both become <Name> — report this` (2).
- `just gen-api` runs the generator twice (the second into `crates/droidless-play/src/generated/reporting`) and rustfmt on both directories; `write`'s removal of stale files never enters a subdirectory (it already skips directories), which a test pins. `gen-api-check.sh` regenerates both into one temporary tree and `diff -r`s it.
- `just pin-api` also fetches `https://playdeveloperreporting.googleapis.com/$discovery/rest?version=v1beta1` (public, no credential) and writes it canonical.
- A construct the reporting document uses that the generator does not know is a generator change in this task (with its test), never a hand edit of the output.

| Test | Assert |
|---|---|
| `profile_of_picks_reporting_when_the_document_is_named_playdeveloperreporting` | `pin == "api/playdeveloperreporting-v1beta1.json"` |
| `profile_of_is_exit_2_when_the_document_is_another_api` | cause names the document |
| `types_strips_the_reporting_prefix_when_the_profile_says_so` | `GooglePlayDeveloperReportingV1beta1ErrorIssue` → `pub struct ErrorIssue`; `GoogleTypeDateTime` → `DateTime`; `$ref`s follow |
| `types_is_exit_2_naming_both_when_two_schemas_strip_to_one_name` | |
| `methods_builds_call_at_reporting_when_the_profile_is_reporting` | output holds `Call::at(Api::Reporting, Method::Post, ` and `reserved("name", name)?` for `{+name}:query` |
| `methods_keeps_call_new_when_the_profile_is_publisher` | publisher output unchanged against a fixture method |
| `emit_writes_the_reporting_header_when_the_profile_is_reporting` | first line `// @generated by droidless-play-gen from api/playdeveloperreporting-v1beta1.json; do not edit, run just gen-api` |
| `mod_rs_declares_reporting_when_the_profile_is_publisher` | `pub mod reporting;` among the sorted modules |
| `write_keeps_a_subdirectory_when_publisher_files_are_written` | `out/reporting/x.rs` with the header survives |
| `call_at_builds_on_the_reporting_root_when_the_api_is_reporting` (call_test) | URL `https://playdeveloperreporting.googleapis.com/v1beta1/apps/p/crashRateMetricSet` |
| `call_sends_with_the_storage_scope_when_the_call_is_for_storage` (client_test) | the token request's `scope` claim is `https://www.googleapis.com/auth/devstorage.read_only` |
| `search_apps_sends_the_generated_search_when_listing` (reporting_test) | `GET /v1beta1/apps:search?pageSize=1000`, scope `playdeveloperreporting`; M3's tests stay green |
| `unknown_reporting_fields_names_a_new_field_when_google_adds_one` | `CrashRateMetricSet` with `newThing` → `["newThing"]` |

- [ ] **Step 1:** Write the generator and `droidless-play` tests above. **Step 2:** `cargo nextest run -p droidless-play-gen -p droidless-play` → FAIL (`profile_of`, `Call::at` not defined).
- [ ] **Step 3:** Implement the profile, then `just pin-api` and `just gen-api`; `Play` uses `call.api.scope()`.
- [ ] **Step 4:** `cargo nextest run -p droidless-play-gen -p droidless-play -p droidless-cli` → PASS; `just gen-api-check` → no diff; `lanekeep check --format agent` → clean.
- [ ] **Step 5:** Commit `feat(play): generate the reporting api from its pinned document`.

### Task 2: Prices, files and wire JSON, redaction

**Files:** Create `crates/droidless-play/src/money.rs`, `money_test.rs`; modify
`crates/droidless-play/src/{shape,shape_test,lib}.rs`, `crates/droidless-core/src/{config,config_test}.rs` (`parse_yaml_value`; pre-flight 1), `crates/droidless-http/src/{trace,trace_test}.rs` (`redact_where`; pre-flight 19). droidless-play gains no YAML crate: its test reads YAML through the core helper (pre-flight 9).

**Interfaces:**
- Consumes: `generated::shapes::SHAPES`, `FieldShape` (M3), `droidless_http::{is_secret_field, redact_where}`.
- Produces:
  ```rust
  /// `4.99 USD` → {"currencyCode":"USD","units":"4","nanos":990000000}; Err is the reason, unworded.
  pub fn parse_money(text: &str) -> std::result::Result<serde_json::Value, String>;
  /// Google's Money (units as a string or a number, nanos absent = 0) as D5 text; None when it is not one.
  pub fn money_text(value: &serde_json::Value) -> Option<String>;
  pub struct ShapeProblem { pub path: String, pub reason: String }   // Debug, Clone, PartialEq, Eq
  /// A file's value as Google's wire JSON for `schema`: D5 text → Money where SHAPES says Money; every
  /// key SHAPES lacks, and a value of the wrong kind for an object or array shape, is a problem.
  /// `extra` names the keys droidless adds at the top (`regionsVersion`), which are left out.
  pub fn to_wire(schema: &str, value: &Value, extra: &[&str]) -> (Value, Vec<ShapeProblem>);
  /// Google's JSON as a file holds it: Money → D5 text; nothing else changes.
  pub fn from_wire(schema: &str, value: &Value) -> Value;
  /// `value` with every string under a secret-named key (any depth) replaced by "<redacted>":
  /// `redact_where(&mut value, is_secret_field)` (pre-flight 19).
  pub fn redacted(value: Value) -> Value;
  // droidless-core, config.rs, beside `parse_yaml`: serde-saphyr with `strict_booleans: true` (YAML 1.2
  // core booleans only), so an untyped `NO`, `yes` or `on` stays text; `parse_yaml` stays as it is (pre-flight 1)
  pub fn parse_yaml_value(text: &str, shown: &str) -> Result<serde_json::Value>;
  // droidless-http, trace.rs: the trace's walk with the predicate a parameter; the trace passes
  // `is_secret_name` (pre-flight 19)
  pub fn redact_where(value: &mut Value, secret: fn(&str) -> bool);
  ```
  Paths use M3's form (`basePlans[].regionalConfigs[].price`); reasons: `is not a field of <Schema>`,
  `is not a price droidless reads — write it as 4.99 USD`, `should be a list`, `should be a mapping`.

| Test | Assert |
|---|---|
| `parse_money_reads_units_and_nanos_when_given_a_decimal` | `4.99 USD` → units `"4"`, nanos `990000000` |
| `parse_money_reads_nine_decimals_when_given_the_smallest_amount` | `0.000000001 USD` → nanos 1 |
| `parse_money_refuses_a_tenth_decimal_when_given_one` | `0.0000000001 USD` → Err |
| `parse_money_refuses_a_comma_a_sign_or_a_lower_case_code_when_given_one` | `4,99 EUR`, `-1 USD`, `4.99 usd`, `4.99` each Err |
| `money_text_writes_two_decimals_when_the_amount_has_a_fraction` | units `"4"`, nanos `900000000`, `EUR` → `4.90 EUR` |
| `money_text_writes_no_decimals_when_the_amount_is_whole` | units `"5"`, no nanos, `JPY` → `5 JPY` |
| `money_text_reads_units_as_a_number_when_google_sends_one` | units `5` (a JSON number) → `5 USD` |
| `to_wire_turns_price_text_into_money_when_the_shape_says_money` | a `BasePlan` with `regionalConfigs[0].price: "4.99 USD"` → Money object |
| `to_wire_accepts_a_money_object_when_written_in_full` | |
| `to_wire_names_the_path_when_a_key_is_not_a_field` | `basePlans[].regionalConfig` → reason `is not a field of BasePlan` |
| `to_wire_names_the_path_when_a_price_is_a_number` | `price: 4.99` (a YAML number) → the price reason |
| `to_wire_keeps_region_no_as_text_when_read_from_yaml` | YAML `regionCode: NO` parsed by `parse_yaml_value` into a `Value` (pre-flight 1), then `to_wire` → `"NO"` |
| `to_wire_leaves_out_the_extra_keys_when_named` | `regionsVersion` absent from the result, no problem |
| `from_wire_then_to_wire_gives_googles_json_back_when_round_tripped` | a full `Subscription` fixture with three prices |
| `redacted_hides_purchase_tokens_at_any_depth_when_an_order_holds_two` | `purchaseToken`, `lineItems[0].linkedPurchaseToken` → `<redacted>`; `orderId`, `nextPageToken` unchanged (pre-flight 6) |
| `parse_yaml_value_keeps_no_as_text_when_the_value_is_untyped` (core config_test) | `NO`, `yes`, `on` → strings; `true` → a boolean (pre-flight 1) |
| `redact_where_keeps_a_value_key_when_only_secret_fields_are_named` (http trace_test) | `{"value": "5", "purchaseToken": "T"}` with `is_secret_field` → only the token replaced (pre-flight 19) |

- [ ] **Steps 1–5** (red with `cargo nextest run -p droidless-play money to_wire from_wire redacted`; green; commit `feat(play): read prices as text and check catalog files against the schema`).

### Task 3: Catalog files and parts in `droidless-manifest`

**Files:** Create `crates/droidless-manifest/src/catalog.rs`, `catalog_test.rs`; modify
`crates/droidless-manifest/src/{parts,layout,tree,validate,lib}.rs` and their tests.

**Interfaces:**
- Produces:
  ```rust
  pub enum Part { Text, Media, Details, DataSafety, Products, Subscriptions }  // ALL: [Self; 6]
  impl Part { pub const fn is_catalog(self) -> bool; }       // as_str: "products", "subscriptions"
  pub const PRODUCTS_DIR: &str = "products";
  pub const SUBSCRIPTIONS_DIR: &str = "subscriptions";
  pub struct CatalogFile {                                    // Debug, Clone, PartialEq
      pub id: String,               // the file stem
      pub path: PathBuf,
      pub regions_version: Option<String>,
      pub body: serde_json::Value,  // the mapping without regionsVersion and without each basePlans[].offers
      pub offers: BTreeMap<String, Vec<serde_json::Value>>,  // base plan ID → its offers (subscriptions only)
  }
  impl CatalogFile { pub fn to_yaml(&self) -> Result<String>; }  // regionsVersion first, offers nested back
  // PlayDir gains: pub products: BTreeMap<String, CatalogFile>, pub subscriptions: BTreeMap<String, CatalogFile>
  ```
  `owner(play/products/x.yml) == Some(Part::Products)`, `owner(play/subscriptions/x.yml) == Some(Part::Subscriptions)`; another file in those directories is `Kept`. `Parts::only` accepts both names (the "is not managed yet" branch goes); `Parts::edit()` is unchanged; `NAMES` lists them. `Parts::reads(&self, part: Part, local: &PlayDir) -> bool`: the part is asked by name, or `play/` already holds its directory; a catalog part is read, planned and pulled only when it is true (D6, pre-flight 4).

**Rules:** D24. Only `*.yml` directly in each directory is read; a `.yaml` file is the finding
`play/<dir>/<file> is not read: droidless reads .yml files — rename it` (warning). A value read
from YAML stays a `serde_json::Value`; files are read with `droidless_core::parse_yaml_value` (strict booleans, so `NO`, `yes` and `on` stay text; pre-flight 1); `regionsVersion` is text when it is a YAML string, quoted or plain (`2022/02` is one), and a YAML number is the finding `regionsVersion is a number — quote it: regionsVersion: "<version>"`, with no lossy guess (pre-flight 15). A base plan without
`offers` has an empty list. The findings (`validate`, only when the part is asked): the ID patterns,
a duplicated `languageCode`/`regionCode`/`basePlanId`/`offerId`/`purchaseOptionId` in one array
(`<path> holds <id> twice`), and the missing `regionsVersion` (D4). The schema checks are Task 4's.

| Test | Assert |
|---|---|
| `parts_only_accepts_products_and_subscriptions_when_named` | `Parts::only(["products"])`: `has(Products)`, not `edit()` |
| `owner_gives_products_when_the_file_is_a_product` | and `subscriptions`; `play/products/notes.txt` → `None` |
| `load_reads_offers_by_base_plan_when_a_subscription_nests_them` | `offers["monthly"].len() == 1`; `body.basePlans[0]` has no `offers` |
| `catalog_file_reads_an_unquoted_regions_version_as_text_when_loaded` | `regionsVersion: 2022/02` → `Some("2022/02")` |
| `catalog_file_keeps_region_no_as_text_when_loaded` | `regionalConfigs: [{regionCode: NO}]` → the body holds the string `"NO"` (pre-flight 1) |
| `validate_finds_a_numeric_regions_version_when_it_is_not_quoted` | `regionsVersion: 2022.02` → error `regionsVersion is a number — quote it: …` (pre-flight 15) |
| `parts_reads_a_catalog_part_when_its_directory_exists` | named by `--only`, or `play/products/` exists → true; neither → false (pre-flight 4) |
| `load_is_exit_10_naming_the_file_when_the_yaml_does_not_parse` | cause starts `play/subscriptions/pro.yml` |
| `load_is_exit_10_when_a_catalog_file_is_larger_than_one_mebibyte` | |
| `validate_finds_a_bad_id_when_the_file_name_has_a_capital` | `play/subscriptions/Pro.yml` → error |
| `validate_finds_a_missing_regions_version_when_a_file_has_none` | message `has no regionsVersion — …` (D4) |
| `validate_finds_a_duplicate_when_a_base_plan_id_appears_twice` | |
| `to_yaml_then_load_gives_the_same_file_when_round_tripped` | regionsVersion, body and offers equal |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-manifest`; commit `feat(manifest): read products and subscriptions from play/`). Fix every exhaustive `match` on `Part` the compiler names (store's `in_edit` excludes catalog parts).

### Task 4: The catalog's remote and plan in `droidless-store`

**Files:** Create `crates/droidless-store/src/catalog/{mod,read,plan}.rs` and `{read,plan}_test.rs`;
modify `crates/droidless-store/src/{plan,build,remote,render,push,lib}.rs`, `crates/droidless-store/Cargo.toml` (`serde_json` moves from `[dev-dependencies]` to `[dependencies]`), `crates/droidless-core/src/config.rs` and its test (`unquoted_reason`). `push.rs` gains an arm that skips `Step::Catalog` inside the edit, with the dead-code note until Task 5, so the crate compiles at this commit (pre-flight 9, 30).

**Interfaces:**
- Consumes: Task 2's `to_wire`, `money_text`; Task 3's `CatalogFile`, `PlayDir.{products, subscriptions}`.
- Produces:
  ```rust
  pub struct Catalog {                                   // Debug, Clone, Default
      pub products: BTreeMap<String, Value>,             // Google's OneTimeProduct JSON by productId
      pub subscriptions: BTreeMap<String, Value>,        // Google's Subscription JSON by productId
      pub offers: BTreeMap<(String, String), Vec<Value>>,// (productId, basePlanId) → SubscriptionOffer JSON
  }
  /// onetimeproducts.list (when `parts.reads(Products, local)`) and subscriptions.list (when it reads
  /// Subscriptions), both with pageSize=1000 (pre-flight 25), then offers.list(product, "-") per
  /// subscription; every page, PAGE_LIMIT. Takes `Parts::reads` (pre-flight 4).
  pub fn read_catalog(play: &Play, package: &str, parts: &Parts, local: &PlayDir) -> Result<Catalog>;
  // to_wire problems, D5, D6 states, and each file's wire JSON deserialized into its generated type,
  // a misfit being a finding whose reason goes through `droidless_core::unquoted_reason` (pre-flight 30)
  pub fn catalog_findings(local: &PlayDir, parts: &Parts) -> Vec<Finding>;
  // Remote gains `pub catalog: Catalog`; StorePlan gains `pub notes: Vec<String>` (serialized) and
  impl StorePlan { pub fn deactivations(&self) -> usize; }
  pub(crate) enum CatalogStep {
      PatchProduct { id: String, body: Value, mask: Option<String>, regions_version: String },
      ProductStates { id: String, activate: Vec<String>, deactivate: Vec<String> },
      PatchSubscription { id: String, body: Value, mask: Option<String>, regions_version: String },
      PatchOffer { subscription: String, base_plan: String, offer: String, body: Value, mask: Option<String>, regions_version: String },
      BasePlanState { subscription: String, base_plan: String, activate: bool },
      OfferState { subscription: String, base_plan: String, offer: String, activate: bool },
      DeleteOffer { subscription: String, base_plan: String, offer: String },
      DeleteBasePlan { subscription: String, base_plan: String },
      DeleteSubscription { id: String },
      DeleteProduct { id: String },
  }
  // Step gains Catalog(CatalogStep); in_edit() counts only Text, Media and Details
  ```
- Produces (core): `pub fn unquoted_reason(reason: &str) -> String`, `parse_yaml`'s `without_quoted_value` made public: a serde reason without the quoted value (pre-flight 30).
- Subjects: `products/<id>`, `subscriptions/<id>`, `subscriptions/<id>/<basePlanId>`,
  `subscriptions/<id>/<basePlanId>/<offerId>`; `mask: None` means a create.

**Rules:** D6 (comparison, field paths, `state`), D7 (bodies: Play's JSON with the file's values merged in by D6's rule, arrays with an ID key element by
element and Play's other elements kept, `state` in no body or mask, ordered steps; pre-flight 2, 18), D8 (`deactivations` counts `state` fields whose `to` is
`INACTIVE`, one per item), D1 (the note). What Play holds and the file lacks is `RemoteOnly` without
`--prune` and a `Delete` with it, as M4 does for listings. `render` shows catalog changes after the
data safety form, under the heading of their part, with `from → to` per field as M4 renders text. `read_catalog` takes `Parts::reads` (pre-flight 4).

| Test | Assert |
|---|---|
| `read_catalog_reads_offers_of_every_base_plan_when_subscriptions_are_asked` | calls `GET …/subscriptions?pageSize=1000` (pre-flight 25), `GET …/subscriptions/pro/basePlans/-/offers`; offers keyed `("pro","monthly")` |
| `read_catalog_reads_nothing_when_no_catalog_part_is_asked` | neither named nor a directory under `play/` (pre-flight 4): no call; one positive: an empty `Catalog` |
| `plan_creates_a_subscription_with_its_offer_when_play_has_neither` | changes `Create subscriptions/pro`, `Create subscriptions/pro/monthly/trial`; steps PatchSubscription (`mask: None`), PatchOffer, BasePlanState activate, OfferState activate in that order |
| `plan_sends_only_the_changed_top_level_field_when_a_listing_title_changes` | one `Update`, field `listings[en-US].title`, mask `listings` |
| `plan_keeps_plays_value_when_the_file_omits_a_key` | body's `autoRenewingBasePlanType.resubscribeState` is Play's |
| `plan_keeps_a_play_only_base_plan_in_the_body_when_prune_is_off` | Play holds `monthly` and `yearly`, the file only `monthly` with a new price: the PatchSubscription body holds both, mask `basePlans`, no delete step (pre-flight 2) |
| `plan_keeps_a_region_the_file_omits_in_the_body_when_a_price_changes` | Play's `monthly` holds regions US and BR, the file only US with a new price: the body's `monthly` still holds BR (pre-flight 2) |
| `pull_then_plan_sends_nothing_when_play_holds_defaults_the_file_omits` | file from `from_wire` of Play's JSON minus defaults, arrays reversed: empty plan |
| `plan_compares_money_by_value_when_play_sends_units_only` | `5 USD` vs `{units:"5"}`: no change |
| `plan_counts_a_deactivation_when_a_base_plan_goes_inactive` | `deactivations() == 1`; field `state`, `ACTIVE → INACTIVE`; steps: one BasePlanState deactivate and no PatchSubscription, `state` being in no mask (pre-flight 18) |
| `plan_lists_a_play_only_offer_as_remote_only_when_prune_is_off` | and a `Delete` + `DeleteOffer` step with prune |
| `plan_notes_the_one_time_products_api_when_it_updates_a_product` | `notes` holds D1's sentence |
| `catalog_findings_names_file_and_path_when_a_key_is_unknown` | path `play/subscriptions/pro.yml`, message `basePlans[].regionalConfig is not a field of BasePlan` |
| `catalog_findings_names_the_misfit_without_the_value_when_a_boolean_field_holds_text` | `newSubscriberAvailability: "yes"` → a finding naming the path and the type, not the text `yes` (pre-flight 30) |
| `plan_is_exit_20_when_a_file_says_draft_and_play_holds_active` | `plan` (which alone knows Play's state) fails `[listing] play/subscriptions/pro.yml: basePlans[monthly].state DRAFT cannot be set: Play holds ACTIVE — write ACTIVE or INACTIVE` (20); `INACTIVE_PUBLISHED` on a purchase option likewise (pre-flight 18) |
| `render_shows_a_price_change_when_a_regional_price_differs` | `basePlans[monthly].regionalConfigs[US].price: 4.99 USD → 5.99 USD` |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-store catalog plan render`; commit `feat(store): plan products and subscriptions against play`).

### Task 5: Push sends the catalog; provision's products area

**Files:** Create `crates/droidless-store/src/catalog/send.rs`, `send_test.rs`; modify
`crates/droidless-store/src/{push,lib}.rs`, `provision/{observe,mod,plan,apply}.rs` and tests (pre-flight 5);
`crates/droidless-cli/src/commands/store.rs` (`check` adds `catalog_findings`; the question of D8)
and `store_test.rs`, `provision_test.rs`.

**Interfaces:**
- Consumes: Task 4's `Catalog`, `read_catalog`, `CatalogStep`, `deactivations`.
- Produces: `pub(crate) fn send_catalog(play: &Play, package: &str, steps: &[CatalogStep]) -> Result<usize>`
  (the count sent); `Pushed` gains `pub catalog_sent: usize`; push JSON gains `catalogSent` and
  `notes`; provision's `products` area per D22.

**Rules:** D7's calls and order; each body is deserialized into the generated type
(`OneTimeProduct`, `Subscription`, `SubscriptionOffer`) before sending, a misfit being
`[listing] play/<file> does not fit Google's <Schema>: <serde's reason, through `droidless_core::unquoted_reason`> — fix the file` (20), raised
before the edit opens; `store validate` reports the same misfit through `catalog_findings`, so it finds what push refuses (pre-flight 30). Push reads the catalog before the edit (the parts `Parts::reads` allows, pre-flight 4), so the one question covers everything
(D8); with only catalog parts no edit is opened. `latencyTolerance` is not sent. The D7 failure texts
after a commit (the cause's own fix kept, the form's error saying products and subscriptions were not sent, `after <n> catalog change(s) were sent`; pre-flight 21); before any commit a failure stops at the first refused request with M3's error. Provision (D22, pre-flight 5): `observe_play` reads the catalog outside the edit under the same rule and plans it with `prune: false`; apply refuses a plan whose `deactivations() > 0`.

| Test | Assert |
|---|---|
| `push_creates_a_subscription_and_activates_it_when_play_has_none` (store_test) | with `--only subscriptions`, calls in order: token, `GET …/subscriptions?pageSize=1000` (pre-flight 25), then `PATCH …/subscriptions/pro?allowMissing=true&regionsVersion.version=2022%2F02`, `PATCH …/offers/trial?allowMissing=true&…`, `POST …/basePlans/monthly:activate`, `POST …/offers/trial:activate`; JSON `catalogSent: 4` |
| `push_sends_only_the_listing_mask_when_a_title_changed` | `updateMask=listings`; the body's base plans are Play's |
| `push_asks_before_deactivating_when_a_base_plan_goes_inactive` | `--yes` absent at a terminal answering `y`: `POST …:deactivate` sent; the question is D8's text |
| `push_is_exit_23_when_a_deactivation_needs_an_answer_under_no_input` | nothing after the reads; one positive: the plan printed |
| `push_dry_run_sends_nothing_when_the_catalog_differs` | only GETs; JSON `dryRun: true`, the changes listed |
| `push_names_the_commit_when_the_catalog_fails_after_it` | text and media changed, the subscription PATCH answers 400: exit 20, cause starts `the listing was committed, but`, fix D7's (the cause's own fix kept; pre-flight 21) |
| `push_says_the_catalog_was_not_sent_when_the_form_fails_after_the_commit` | the data safety form fails after the commit with catalog steps due: the cause ends `; products and subscriptions were not sent` (pre-flight 21) |
| `push_counts_the_sent_changes_when_the_catalog_fails_after_some_requests` | the second PATCH answers 400 after one 200: the cause holds `after 1 catalog change(s) were sent` (pre-flight 21) |
| `push_reads_no_catalog_when_play_has_no_catalog_directory` | no `--only`, `play/` without `products/` and `subscriptions/`: no catalog call, a text change still pushed (pre-flight 4) |
| `push_opens_no_edit_when_only_catalog_parts_are_asked` | no `POST …/edits` |
| `push_refuses_a_file_before_any_edit_when_it_does_not_fit_the_schema` | exit 20; no edit, no PATCH |
| `push_sends_purchase_option_states_when_a_product_option_is_activated` | `POST …/oneTimeProducts/premium/purchaseOptions:batchUpdateStates` with one `activatePurchaseOptionRequest` |
| `store_validate_reports_catalog_findings_when_a_file_has_an_unknown_key` | exit 20, the finding line |
| `provision_plan_lists_a_create_step_when_a_subscription_file_is_missing_on_play` (provision_test) | area `products`, action `create`, subject `subscriptions/pro`, `checked: true` |
| `provision_plan_keeps_one_none_step_when_play_holds_no_catalog_file` | details `no products or subscriptions in play/` |
| `provision_apply_sends_the_catalog_when_the_products_area_has_steps` | the PATCH sent after the other areas |
| `provision_plan_marks_a_play_only_subscription_as_drift_when_no_file_has_it` | `play/subscriptions/` exists; action `drift`, fix `droidless store push --only products,subscriptions --prune` (pre-flight 5) |
| `provision_apply_refuses_a_deactivation_when_a_file_says_inactive` | exit 20 `[listing] the products area now deactivates 1 item(s) — run droidless store push --only products,subscriptions, which asks first`; no PATCH (pre-flight 5) |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-store -p droidless-cli push provision store_validate`; commit `feat(store): push products and subscriptions`).

### Task 6: Pull writes the catalog

**Files:** Modify `crates/droidless-store/src/pull.rs`, `pull_test.rs`;
`crates/droidless-cli/src/commands/store_test.rs`.

**Interfaces:**
- Consumes: `read_catalog`, `from_wire`, `CatalogFile::to_yaml`, `generated::monetization::convert_region_prices`.
- Produces: pull items with `part: products|subscriptions` and paths `play/products/<id>.yml`, `play/subscriptions/<id>.yml`.

**Rules:** When a catalog part is asked (`Parts::reads`: named by `--only`, or its directory exists under `play/`; pre-flight 4), pull writes one file per item Play holds: `from_wire` of
Play's JSON without `packageName`, `productId`, `archived`, the offers' `packageName`, `productId`,
`basePlanId`, the product's output `regionsVersion`; offers nested by base plan; `regionsVersion` per
D4 (old file, Play's product value, else one `convertRegionPrices` of `1 USD` per pull). An old file
whose content would be the same is carried byte for byte (no item); a file for an ID Play lacks is a
`Delete` item, asked as M4 asks for lost files. Item IDs are checked against D24's patterns before
they name a file: an ID that is not one is skipped with the warning `Play holds the <kind> <id>, which droidless cannot name a file after; it was not pulled` (Play's word is not trusted as a file name, as M4's languages).

| Test | Assert |
|---|---|
| `pull_writes_a_subscription_file_with_nested_offers_when_play_has_one` | the YAML holds `offers:` under `monthly`, `price: 4.99 USD`, no `packageName` |
| `pull_asks_one_conversion_when_a_subscription_file_needs_a_regions_version` | one `POST …/pricing:convertRegionPrices`, `regionsVersion: "2022/02"` in the file |
| `pull_keeps_the_old_regions_version_when_the_file_has_one` | no conversion call |
| `pull_carries_the_old_file_when_play_matches_it` | no item; bytes unchanged |
| `pull_deletes_a_product_file_when_play_no_longer_has_it` | a `Delete` item asked under the existing question |
| `pull_skips_an_id_that_cannot_name_a_file_when_play_sends_one` | `../x` → warning, nothing written outside `play/products/` |
| `pull_reads_no_catalog_when_neither_named_nor_present` | no `--only`, no `play/products/` or `play/subscriptions/`: no catalog call (pre-flight 4) |
| `pull_then_push_sends_nothing_when_the_catalog_was_just_pulled` (store_test) | the second command's JSON `changes: []`, no PATCH |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-store pull`; commit `feat(store): pull products and subscriptions into play/`).

### Task 7: `products`, `subscriptions`, `offers`, `pricing convert`

**Files:** Create `crates/droidless-cli/src/commands/{products,subscriptions,offers,pricing}.rs`
and their `_test.rs`; modify `cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`,
`commands/live_check.rs` (D26's `catalog` check).

**Interfaces:**
- Commands (arguments): `products list`; `products show <id>`; `products activate|deactivate <id> --option <purchaseOptionId>`; `products delete <id>`; `subscriptions list`; `subscriptions show <id>`; `subscriptions activate|deactivate <id> --base-plan <id>`; `subscriptions delete <id>`; `offers list --subscription <id> [--base-plan <id>]` (default `-`); `offers show|activate|deactivate|delete <offerId> --subscription <id> --base-plan <id>`; `pricing convert <amount> <CURRENCY> [--tax-category <code>]`. Every changing one has `--dry-run`.
- JSON: lists `{packageName, products|subscriptions|offers: [Google's JSON]}`; show: Google's JSON under `product|subscription|offer`; changes `{packageName, subject, action, dryRun}`; `pricing convert` `{packageName, conversion: Google's answer}` (pre-flight 24).

**Rules:** D21 (the line when `play/` disagrees, added only when `context.play_dir()` resolves and `load` finds the file, any failure to find `play/` being silent; pre-flight 27), D23, D24's ID checks before any token
(`[usage] <x> is not a subscription ID — use lower-case letters, digits, . and _, at most 40` (64), and
the like for products, base plans, offers and purchase options). Questions: `Deactivate base plan <bp> of <id>? New subscribers then cannot buy it.`, `Delete subscription <id>? Google allows it only if no base plan was ever published, and it cannot be undone.`, `Deactivate offer <o> …?`, `Delete offer <o> …? It cannot be undone.`, `Deactivate purchase option <po> of <id>?`, `Delete one-time product <id>? It cannot be undone.`. `pricing convert` parses its price with `parse_money` (`[usage] <x> is not a price — write it as 4.99 USD` (64)).

| Test | Assert |
|---|---|
| `products_list_prints_ids_and_option_states_when_play_has_two` | human lines `premium  Premium  buy: ACTIVE`; JSON Google's |
| `subscriptions_show_is_exit_64_when_the_id_has_a_capital` | no token requested |
| `subscriptions_deactivate_asks_then_posts_when_answered_yes` | `POST …/subscriptions/pro/basePlans/monthly:deactivate` |
| `subscriptions_deactivate_is_exit_23_when_no_input_and_no_yes` | nothing sent |
| `subscriptions_deactivate_says_the_file_disagrees_when_play_dir_has_it` | message D21's line naming `play/subscriptions/pro.yml` and `ACTIVE` |
| `subscriptions_deactivate_adds_no_line_when_there_is_no_play_dir` | no project: the command succeeds, no D21 line, no error (pre-flight 27) |
| `offers_list_reads_every_base_plan_when_none_is_given` | `GET …/basePlans/-/offers` |
| `offers_delete_dry_run_sends_nothing_when_asked` | JSON `dryRun: true`; no DELETE |
| `products_activate_sends_a_batch_state_update_when_an_option_is_named` | `activatePurchaseOptionRequest.purchaseOptionId == "buy"` |
| `pricing_convert_prints_the_regions_version_when_google_answers` | line `regions version 2022/02`; body `{"price":{"currencyCode":"USD","units":"4","nanos":990000000}}`; `--json` holds `packageName` and `conversion` (pre-flight 24) |
| `pricing_convert_is_exit_64_when_the_price_has_a_comma` | |
| `live_check_reads_the_catalog_when_the_account_has_one_subscription` (live_check_test) | the `catalog` check is `ok` with no unknown field |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cli products subscriptions offers pricing live_check registry`; commit `feat(cli): read and act on products, subscriptions and offers`).

### Task 8: `orders`, `purchases`, `voided`

**Files:** Create `crates/droidless-cli/src/commands/{orders,purchases,voided}.rs` and tests; modify
`cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`.

**Interfaces:**
- Commands: `orders show <orderId>…`; `orders refund <orderId> [--revoke] [--dry-run]`; `purchases show product|subscription`; `purchases acknowledge product --product <id> | subscription --subscription <id> [--dry-run]`; `purchases consume --product <id> [--dry-run]`; `purchases revoke --refund prorated|full [--dry-run]`; `purchases defer --by <duration> [--dry-run]`; `voided list [--since <YYYY-MM-DD>] [--subscriptions] [--partial]`.
- Produces: `fn purchase_token(context: &mut Context<'_>) -> Result<Secret>` in `purchases.rs` (D14's checks; reads at most 4097 bytes of standard input with `take`, since `Context::read_input` reads to the end first, and refuses more as `[usage] the purchase token on standard input is longer than 4096 bytes — pipe the token alone` (64), pre-flight 22; uses the input-is-a-terminal flag the context already holds).

**Rules:** D13–D16. Every printed order, purchase and voided purchase goes through
`droidless_play::redacted`. Durations for `--by`: `^P([0-9]+D|[0-9]+W|[0-9]+M|[0-9]+Y)$`, else
`[usage] <x> is not a duration droidless sends — write it as P30D, P2W, P1M or P1Y` (64). A 403 adds
to M3's fix: `the service account needs View financial data in Play Console › Users and permissions`.
`--since` older than 30 days: `[usage] Google keeps voided purchases for 30 days — pass a date after <today − 30>` (64), today from `Clock`. `purchases consume` and `purchases revoke` keep their question, which a piped stdin always refuses with `[input] this would ask: <question> — pass --yes` (23); their positive tests pass `--yes` and assert the body (pre-flight 3).

| Test | Assert |
|---|---|
| `orders_show_batches_when_given_two_ids` | `GET …/orders:batchGet?orderIds=GPA.1&orderIds=GPA.2` (the generated path; pre-flight 11) |
| `orders_show_prints_no_purchase_token_when_google_sends_one` | `<redacted>` in human and JSON; the token text absent from stdout and messages |
| `orders_refund_asks_then_sends_revoke_when_answered_yes` | `POST …/orders/GPA.1:refund?revoke=true`; question D13's |
| `orders_refund_reads_the_order_and_sends_no_refund_when_dry_run` | only `GET …/orders/GPA.1`; the total shown |
| `purchases_show_reads_the_token_from_standard_input_when_piped` | `GET …/purchases/productsv2/tokens/T0K` with stdin `T0K\n`; messages never hold `T0K` under `--verbose` |
| `purchases_show_is_exit_64_when_standard_input_is_a_terminal` | no token request |
| `purchases_show_is_exit_64_when_the_token_is_longer_than_4096_bytes` | stdin of 5000 bytes: exit 64 with the text above; no token request (pre-flight 22) |
| `purchases_show_prints_no_linked_token_when_google_sends_one` | `subscription`: `linkedPurchaseToken` → `<redacted>` |
| `purchases_revoke_sends_a_prorated_refund_when_yes_is_given` | `--yes`: body `{"revocationContext":{"proratedRefund":{}}}` (pre-flight 3) |
| `purchases_defer_sends_validate_only_when_dry_run` | `GET …/subscriptionsv2/tokens/T0K` then `POST …:defer` with `etag` from the get, `deferDuration: "P30D"`, `validateOnly: true` |
| `purchases_consume_is_exit_23_when_no_input_and_no_yes` | nothing sent after the token is read |
| `voided_list_follows_token_pages_when_google_sends_two` | second request `token=<page token>`; `type=1` with `--subscriptions` |
| `voided_list_is_exit_64_when_since_is_older_than_thirty_days` | |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cli orders purchases voided registry`; commit `feat(cli): show and act on orders, purchases and voided purchases`).

### Task 9: `vitals` and `errors`

**Files:** Create `crates/droidless-cli/src/commands/{vitals,errors}.rs` and tests; modify
`cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`, `commands/live_check.rs` (D26 `vitals`), `home_test.rs` (`Home::token`, moved from Task 1; pre-flight 14).

**Interfaces:**
- Consumes: Task 1's `generated::reporting::{vitals, anomalies, types}`.
- Produces: `Home::token(&self)` in `home_test.rs`, scripting one more token answer (a publisher and a reporting token for the live-check test, its first user; pre-flight 14); `fn query_pages(play, set, body) -> Result<Vec<Value>>` in `vitals.rs` (D10; pre-flight 16).
- Commands: `vitals query <set> [--from <date>] [--to <date>] [--hourly] [--by <dimension>]… [--metric <name>]…`; `vitals freshness <set>`; `vitals anomalies`; `errors issues [--days <n>]`; `errors reports [--issue <id>] [--days <n>]`. `<set>` is a `clap::ValueEnum` of D10's eight names.
- Produces: `enum MetricSet` with `fn metric_set_name(self, package: &str) -> String` (`apps/<package>/crashRateMetricSet`, …) and `fn default_metrics(self) -> &'static [&'static str]`.
- JSON: `{packageName, metricSet, period, from, to, rows: [Google's MetricsRow]}`; `vitals freshness` `{packageName, freshness: Google's answer}`, `vitals anomalies` `{packageName, anomalies: […]}`, `errors issues` `{packageName, issues: […]}`, `errors reports` `{packageName, reports: […]}` (pre-flight 24).

**Rules:** D10, D11. Dates `YYYY-MM-DD` through `parse_date`, else `[usage] <x> is not a date — write it as 2026-11-30` (64); `--from` after `--to`: `[usage] --from is after --to — swap them` (64); `--days` 1 to 365. A 403: M3's fix plus `the service account needs View app information in Play Console, and the Play Developer Reporting API enabled in its Cloud project`. Human output: one line per row, the date or hour first, then the dimension values, then each metric's value (`decimalValue.value` as Google sends it). Live-check's `read` picks `unknown_reporting_fields` when `call.api == Api::Reporting` and the publisher `unknown_fields` otherwise, so each check uses its own document's shapes (pre-flight 17).

| Test | Assert |
|---|---|
| `vitals_query_reads_freshness_then_queries_28_days_when_no_dates_are_given` | `GET /v1beta1/apps/p/crashRateMetricSet`, then `POST …:query` with `timelineSpec.aggregationPeriod: DAILY`, `startTime` 28 days before `latestEndTime`, `timeZone.id: America/Los_Angeles`, `metrics` D10's three, `pageSize: 10000` |
| `vitals_query_sends_utc_when_hourly` | `HOURLY`, `timeZone.id: UTC` |
| `vitals_query_follows_the_next_page_token_in_the_body_when_google_sends_one` | through `query_pages`: the second body holds `pageToken`; rows of both pages (pre-flight 16) |
| `vitals_query_refuses_a_repeated_page_token_when_google_sends_it_twice` | `query_pages` stops with `pages_by`'s error text (pre-flight 16) |
| `vitals_query_passes_dimensions_through_when_by_is_given` | `dimensions: ["versionCode","countryCode"]` |
| `vitals_query_is_exit_64_when_from_is_after_to` | no token |
| `vitals_anomalies_lists_every_page_when_google_sends_two` | |
| `errors_reports_filters_by_issue_when_one_is_given` | query `filter=errorIssueId+%3D+abc` (form-urlencoded, as `Home::calls` prints it; pre-flight 12) |
| `errors_issues_is_exit_64_when_days_is_zero` | |
| `vitals_query_names_the_permission_when_google_answers_403` | fix holds `View app information` |
| `live_check_reads_crash_freshness_when_the_reporting_api_answers` | the `vitals` check is `ok` |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cli vitals errors live_check registry`; commit `feat(cli): query android vitals and errors`).

### Task 10: `reports list | download`

**Files:** Create `crates/droidless-play/src/bucket.rs`, `bucket_test.rs`,
`crates/droidless-cli/src/commands/reports.rs`, `reports_test.rs`; modify
`crates/droidless-play/src/lib.rs`, `crates/droidless-core/src/config.rs` and its test, `cli.rs`,
`registry.rs`, `registry_test.rs`, `commands/mod.rs`.

**Interfaces:**
- Produces (droidless-play):
  ```rust
  pub struct ReportObject { pub name: String, pub size: Option<String>, pub updated: Option<String> } // Deserialize, Serialize
  pub fn list_objects(bucket: &str, prefix: &str) -> Result<Call<ObjectsPage>>;   // GET storage/v1/b/<bucket>/o?prefix=…, Paging::PageToken
  pub fn get_object(bucket: &str, name: &str) -> Result<Call<Download>>;          // GET storage/v1/b/<bucket>/o/<segment(name)>?alt=media
  pub struct ObjectsPage { pub items: Vec<ReportObject> }                          // `items` absent = empty
  ```
  Both `Call::at(Api::Storage, …)`; `name` goes through `segment` (`/` becomes `%2F`).
- Produces (core): `UserConfig.reports_bucket: Option<String>` from `reports.bucket` (unknown keys still refused).
- Commands: `reports list [--kind <kind>] [--bucket <id>]`; `reports download <object> [--out <path>] [--bucket <id>]`.

**Rules:** D12. The object name is checked before any token: no empty segment, no `.`/`..` segment,
no backslash, at most 1024 bytes: `[usage] <x> is not a report's name — pass a name droidless reports list prints` (64). `--out` defaults to the name's last segment in the current directory; an existing file is refused by `Play::download` (`[config] … exists`, 10). Human list: `name  size  updated`; JSON `{bucket, prefix, objects}`. Download JSON `{bucket, object, path, bytes}`. A 403's fix adds D12's permissions sentence.

| Test | Assert |
|---|---|
| `list_objects_builds_the_storage_url_when_given_a_prefix` (bucket_test) | `https://storage.googleapis.com/storage/v1/b/pubsite_prod_rev_1/o?prefix=stats%2Finstalls%2F` |
| `get_object_encodes_slashes_when_the_name_has_folders` | `…/o/stats%2Finstalls%2Finstalls_a_202611_country.csv?alt=media` |
| `reports_list_uses_the_config_bucket_when_no_option_is_given` | `config.yml` `reports:\n  bucket: pubsite_prod_rev_1\n` |
| `reports_list_strips_gs_and_a_slash_when_the_bucket_is_a_uri` | `gs://pubsite_prod_rev_1/` accepted |
| `reports_list_is_exit_64_when_the_bucket_is_not_a_play_bucket` | `my-bucket`; no token |
| `reports_list_is_exit_64_naming_config_when_no_bucket_is_known` | D12's text |
| `reports_list_keeps_the_apps_files_when_an_app_is_known_and_the_kind_is_per_app` | `--kind installs --app com.a`: only `installs_com.a_…` names |
| `reports_download_writes_the_bytes_when_the_object_exists` | file bytes equal the scripted body; JSON `bytes` |
| `reports_download_is_exit_64_when_the_name_has_a_dot_dot_segment` | `stats/../x` |
| `reports_download_is_exit_10_when_the_out_file_exists` | the file unchanged |
| `config_reads_reports_bucket_when_set` (core) | |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-play -p droidless-core -p droidless-cli bucket reports config`; commit `feat(cli): list and download play reports from the report bucket`).

### Task 11: `recovery` and `device-tiers`

**Files:** Create `crates/droidless-cli/src/commands/{recovery,device_tiers}.rs` and tests; modify
`cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`.

**Interfaces:**
- Consumes: `generated::apprecovery::{list, create, deploy, cancel}`, `generated::applications::device_tier_configs::{list, get, create}`, Task 2's `to_wire`, `CreateParams.allow_unknown_devices`.
- Commands: D17's and D18's. `recovery create`'s targeting group: exactly one of `--versions` / `--range` (clap `ArgGroup`, required); `recovery create`, `deploy` and `cancel` take `--dry-run` (pre-flight 28).

**Rules:** D17, D18. `--range` is `<start>-<end>` with `start ≤ end`, else `[usage] <x> is not a range of version codes — write it as 10-14` (64); region codes `^[A-Z]{2}$`; SDK levels 1 to 100. The device tier file: JSON when its name ends `.json`, YAML (read with `parse_yaml_value`, pre-flight 1) otherwise, at most 1 MiB; problems print one per line and end in `[usage] <file> is not a device tier config Google takes: <n> problem(s) — fix them` (64); `level: 0` is the problem `deviceTierSet.deviceTiers[].level 0 is Play's fallback tier — start at 1`. `to_wire` is called with no `extra`, and a top-level `deviceTierConfigId` is the problem `deviceTierConfigId is set by Google — remove it`, never a silent drop (pre-flight 29).

| Test | Assert |
|---|---|
| `recovery_list_sends_the_version_code_when_given` | `GET …/appRecoveries?versionCode=12` |
| `recovery_create_sends_a_version_list_and_regions_when_given` | body `{"remoteInAppUpdate":{"isRemoteInAppUpdateRequested":true},"targeting":{"versionList":{"versionCodes":["10","11"]},"regions":{"regionCode":["US","BR"]}}}` (int64 as strings, as the pin types them) |
| `recovery_create_is_exit_64_when_the_range_is_reversed` | |
| `recovery_deploy_asks_then_posts_when_answered_yes` | `POST …/appRecoveries/7:deploy`, D17's question |
| `recovery_cancel_is_exit_23_when_no_input_and_no_yes` | nothing sent |
| `recovery_deploy_dry_run_sends_nothing_when_asked` | `--dry-run`: no POST, the action printed (pre-flight 28) |
| `device_tiers_create_sends_the_file_when_it_fits_the_schema` | `POST …/deviceTierConfigs?allowUnknownDevices=true`; the message D18's sentence |
| `device_tiers_create_is_exit_64_when_a_tier_has_level_zero` | no token |
| `device_tiers_create_is_exit_64_when_the_file_sets_the_config_id` | problem `deviceTierConfigId is set by Google — remove it`; no token (pre-flight 29) |
| `device_tiers_create_is_exit_64_naming_the_path_when_a_key_is_unknown` | `deviceGroups[].deviceSelector` |
| `device_tiers_create_prints_the_body_and_sends_nothing_when_dry_run` | |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cli recovery device_tiers registry`; commit `feat(cli): manage app recovery actions and device tier configs`).

### Task 12: `notifications setup`; the `[web]` checklists

**Files:** Create `crates/droidless-cloud/src/pubsub.rs`, `pubsub_test.rs`,
`crates/droidless-cli/src/commands/{notifications,promo_codes,integrity,inbox}.rs` and tests; modify
`crates/droidless-cloud/src/lib.rs`, `crates/droidless-http/src/hosts.rs` and test,
`crates/droidless-store/src/web.rs` and test, `cli.rs`, `registry.rs`, `registry_test.rs`, `commands/mod.rs`.

**Interfaces:**
- Produces (cloud):
  ```rust
  pub const PLAY_NOTIFIER: &str = "serviceAccount:google-play-developer-notifications@system.gserviceaccount.com";
  pub const PUBLISHER_ROLE: &str = "roles/pubsub.publisher";
  pub struct Notifications { pub project: String, pub topic: String }
  impl Notifications { pub fn topic_name(&self) -> String; }   // projects/<p>/topics/<t>
  impl Cloud {
      pub fn notifications_plan(&self, request: &Notifications) -> Result<Vec<Step>>;   // reads only
      pub fn notifications_apply(&self, request: &Notifications) -> Result<Vec<Step>>;  // the steps done
  }
  pub fn notifications_by_hand(request: &Notifications) -> Vec<Step>;                  // gcloud commands
  ```
  Steps' `area` is `notifications`; actions `enable`, `create`, `grant`, `none`, `manual`.
- Produces (store): `impl WebStep { pub fn refusal(&self, cause: &str) -> Error; }` (D20's form, `Stage::WebSession`; a step's own ` — ` is written as `: `, so the text holds one ` — `, pre-flight 23).
- Commands: `notifications setup --cloud-project <id> [--topic <name>] [--dry-run]`; `promo-codes`; `integrity show`; `integrity link`; `inbox list`; `inbox show <id>`.

**Rules:** D19, D20. `pubsub.googleapis.com` joins `OTHER_HOSTS`. `notifications setup` is registered `MayAsk`, as `cloud bootstrap` is (pre-flight 28). The Cloud project ID is checked as
bootstrap checks `--project-id`. The topic is checked by D19's pattern before any request:
`[usage] <x> is not a Pub/Sub topic name — start with a letter, 3 to 255 characters, not goog…` (64).
The setIamPolicy body is the read policy with the binding added (or the member added to the
existing binding) and its `etag`; a 409 on setIamPolicy (a concurrent change) is
`[account] the topic's policy changed while droidless edited it — run droidless notifications setup again` (20).
JSON: `{project, topic, steps: [Step], left: [WebStep], dryRun}`; `left` holds the Console step with
`verify: "Play Console shows the topic and Send Test Message succeeds"`.

| Test | Assert |
|---|---|
| `notifications_plan_finds_nothing_to_do_when_the_topic_and_grant_exist` (cloud) | `GET …/services/pubsub.googleapis.com`, `GET …/topics/play-notifications`, `GET …:getIamPolicy?options.requestedPolicyVersion=3` (GET per Pub/Sub's REST reference; Task 12 ruling); every step `none` |
| `notifications_apply_creates_the_topic_and_grants_play_when_both_are_missing` | `PUT https://pubsub.googleapis.com/v1/projects/p1/topics/play-notifications`, then `:setIamPolicy` with `{"policy":{"bindings":[{"role":"roles/pubsub.publisher","members":["serviceAccount:google-play-developer-notifications@system.gserviceaccount.com"]}],"etag":"BwX"}}` |
| `notifications_apply_adds_the_member_to_an_existing_publisher_binding_when_one_exists` | the other members kept |
| `notifications_apply_accepts_a_topic_that_exists_when_put_answers_409` | |
| `hosts_accept_pubsub_when_a_cloud_call_goes_there` (http) | |
| `notifications_setup_prints_the_steps_by_hand_when_there_is_no_cloud_login` (cli) | `gcloud pubsub topics create play-notifications --project p1` among the steps; exit 0; `left` holds the Console step |
| `notifications_setup_dry_run_sends_no_change_when_a_login_exists` | only GETs and getIamPolicy |
| `notifications_setup_is_exit_64_when_the_topic_starts_with_goog` | no request |
| `promo_codes_is_exit_24_with_its_checklist_when_there_is_no_console_session` | stdout empty; messages start `[web] the promo codes page needs a Play Console session` (pre-flights 6, 13) and hold `Monetize with Play › Promo codes` |
| `integrity_link_is_exit_24_with_its_checklist_when_there_is_no_console_session` | `Release › App integrity` |
| `inbox_list_is_exit_24_with_its_checklist_when_there_is_no_console_session` | |
| `web_step_refusal_joins_the_steps_when_there_are_two` (store) | one ` — `, steps joined by `; `; a step text holding ` — ` is shown with `: ` (pre-flight 23) |

- [ ] **Steps 1–5** (`cargo nextest run -p droidless-cloud -p droidless-http -p droidless-store -p droidless-cli notifications pubsub promo integrity inbox hosts web_step`; commit `feat(cli): set up real-time developer notifications and list console checklists`).

### Task 13: Docs, the acceptance criteria and the program page

**Files:** Create `docs/monetization.md` (the catalog files with D2/D3's examples, D4–D8, D21,
`products`/`subscriptions`/`offers`/`pricing convert`, the one-time products API warning of D1, what
is not managed, D25), `docs/orders.md` (`orders`, `purchases` with the token from stdin, `consume` and `revoke` needing `--yes` and a vault unlocked with `droidless unlock` or a system store (pre-flight 3),
`voided`), `docs/vitals.md` (`vitals`, `errors`, the permission and quota), `docs/reports.md` (finding
the bucket, `reports.bucket`, the kinds table, UTF-16), `docs/recovery.md` (`recovery`,
`device-tiers`), `docs/notifications.md` (`notifications setup` and the three checklists),
`docs/acceptance-m9.md`. Modify `docs/listing.md` (the two parts in `store push`/`pull`,
`--only`; the first `store pull --only products,subscriptions` brings them in, a part being read only when named or when its `play/` directory exists; pre-flight 4), `docs/config.md` (`reports.bucket` row), `docs/provision.md` (the products area),
`docs/README.md` (index), `docs/generated-api.md` (profiles, both documents, `pin-api`) and `docs/architecture.md` (the droidless-play and droidless-play-gen rows) (pre-flight 20), `docs/superpowers/program.md`, `docs/superpowers/specs/2026-11-30-droidless-design.md` (the credentials table: "`cloud bootstrap` and `notifications setup`"; the workspace row: droidless-cloud gets "Resource Manager, Service Usage, IAM, Pub/Sub: what bootstrap and `notifications setup` need"; committed with the docs and marked as amended by M9's ledger, as it carries out a ruling already made; pre-flight 8), `AGENTS.md` (golden rule 14 and its last "Where" row name both pinned documents, pre-flight 20; "Where does my code go?":
the catalog files `droidless-manifest/src/catalog.rs`; the catalog plan `droidless-store/src/catalog/`;
the report bucket `droidless-play/src/bucket.rs`; Pub/Sub `droidless-cloud/src/pubsub.rs`; "A Reporting
API call: a generated function under `generated/reporting/`").

**Rules:** Every command page: examples, the JSON shape and the exit codes, `[web]` marked. The docs
index check passes. `docs/acceptance-m9.md` has the scope line, a `# | Criterion | Result` table with
H1–H13 and empty results, the steps, and "not checked". `program.md`: M9's row (plan and ledger
links, state), and "Waiting on the owner" gains the M9 acceptance run with H1–H13 and the questions
below.

**The H-criteria** (on the test app only; every write first with `--dry-run`):

- H1. CI green on the four runners; `just gen-api-check` green with both documents; `api-drift.yml`
  run once by hand: no issue for either document; `live-check` ok with `catalog` and `vitals` (D26).
- H2. `pricing convert 4.99 USD`: record the regions version Google answers (D4).
- H3. A subscription from files: `play/subscriptions/droidless_test.yml` with one auto-renewing
  monthly base plan priced in the US and one free-trial offer; `store push --only subscriptions
  --dry-run`, then `store push`; `subscriptions show droidless_test`. Record whether one
  `patch?allowMissing=true` created the subscription with its base plan (D7), and whether a second
  base plan added later through `patch` with `updateMask=basePlans` is accepted.
- H4. `store pull --only subscriptions`, then `git diff play/` is empty and `store push` sends
  nothing (D6).
- H5. Deactivation: `state: INACTIVE` on the base plan; push asks (D8); answer yes;
  `subscriptions show` reads `INACTIVE`. Then `--prune` of the offer: record Google's answer to
  deleting an offer that was active.
- H6. Only if the test app's bundle holds the billing permission: a one-time product from a file,
  pull, push sends nothing; record whether a product made earlier through `inappproducts`
  (if any) appears in `products list` (D1). Otherwise not checked.
- H7. `vitals freshness crash`, `vitals query crash`, `vitals anomalies`, `errors issues`: record the
  answers (likely empty for the test app) and any 403 (D9).
- H8. `reports list --bucket <the owner's bucket>`, then `reports download` of one file if any:
  record the names seen against D12's folders and the file's encoding.
- H9. `orders show` of an order ID if the owner has one (licence tester purchase), else not checked;
  `voided list` (expected empty).
- H10. `recovery list --version-code <the internal build>`; `recovery create --versions <code>
  --dry-run`; a real create and `cancel` only with the owner's yes; record the statuses seen.
- H11. `device-tiers list`; `device-tiers create --dry-run --file <a two-tier sample>`; a real create
  only with the owner's yes (configs cannot be deleted, D18).
- H12. `notifications setup --cloud-project <p> --dry-run`, then for real with the owner's yes; the
  owner does the Console step and Send Test Message; record whether 409 or 200 came back for an
  existing topic and whether the grant was needed.
- H13. `promo-codes`, `integrity show`, `inbox list` exit 24 with their checklists; the M8 carried
  hint fix: a failing `run --project <dir> --app <pkg> --to check` prints a hint with both.
- Not checked: purchases and refunds without a real order; `purchases defer`/`revoke` (no live
  subscription); recovery `deploy` (it reaches users); Windows against the real account (M10).

- [ ] **Step 1:** Write the pages; `just check` (the docs links check) → PASS.
- [ ] **Step 2:** Commit `docs: monetization and operations, and the m9 acceptance criteria`.

## Self-review notes

- **Spec coverage:** products, subscriptions, offers, pricing convert and their `play/` files and
  `store push`/`pull` parts (Tasks 3–7); orders, purchases, voided (8); vitals, errors (1, 9); reports
  (10); recovery, device-tiers (11); notifications setup, promo-codes, integrity, inbox (12);
  provision's products area (5); `reviews` were M3's. External transactions are in the spec's API
  table but have no command in the spec; D25 leaves them to `droidless api`.
- **Types:** `Call::at`/`Api` (Task 1) are used by Tasks 9, 10; `to_wire`/`from_wire`/`money_text`/
  `parse_money`/`redacted` (Task 2) by Tasks 4, 6, 7, 8, 11; `CatalogFile` and `Part::{Products,
  Subscriptions}` (Task 3) by 4–6; `Catalog`, `read_catalog`, `CatalogStep`, `deactivations` (Task 4)
  by 5–7; `WebStep::refusal` (Task 12) only there.
- **Review Focus:** each line has a named test in its owning task.
- **Proportion:** bodies are left to the implementer; the code blocks are signatures and the
  example of D2.
