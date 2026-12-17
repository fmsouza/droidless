# Play Console web session: spike findings

Milestone 0 tests whether droidless can perform the Play Console steps that have no official API
(creating an app, App content declarations, review state, ...) by replaying the Play Console's own
undocumented web endpoints through the owner's signed-in browser session. The developer account is
the owner's main one and cannot be replaced, so before any program touches it, this document records
what Google's terms say about that approach, then the owner's decision to continue or stop, then
(in later tasks) what the spike found.

## Terms

All documents were read on 2026-11-30 through a web fetch of Google's own pages. Quotes are at most
one sentence; "..." marks words left out. Readings are about the approach above: the owner's own
account, the owner's own browser session, sending requests the Console's own page would send for
actions the owner could do by hand.

Note on versions: some pages were served by default in a non-US country version or another
language. The readings below use the US English version (URLs as given). For the Google Terms of
Service, the clauses quoted here also appear in the country version served by default.

### Google Play Developer Distribution Agreement (DDA)

- URL: https://play.google/intl/en_us/developer-distribution-agreement.html
  (play.google.com/about/developer-distribution-agreement.html redirects to play.google)
- Read: 2026-11-30. Version: "Effective as of September 15, 2025."

| Clause | Quote | Reading |
| --- | --- | --- |
| 1, definition of Play Console | "The Google Play Console and other online tools or services provided by Google to developers at https://play.google.com/apps/publish, as may be updated from time to time." | Scope: the Console is governed by the DDA. There is no separate Play Console terms document (see below). |
| 4.1 | "You and Your Product(s) must adhere to the Developer Program Policies." | Brings the Program Policies in; see that section. |
| 4.9 | "You will not engage in any activity with Google Play ... that interferes with, disrupts, damages, or accesses in an unauthorized manner the devices, servers, networks, or other properties or services of any third party including, but not limited to, Google or any Authorized Provider." | **Does not say** anything about automation or undocumented interfaces. It forbids disruption and *unauthorized* access; it does not define "unauthorized". Signed-in requests to one's own account are plausibly authorized, but Google decides. |
| 4.10 | "You are solely responsible for, and Google has no responsibility to You for, Your Products, ..." | Does not say. The sentence goes on to the developer's use of Google Play APIs and the consequences of the developer's actions: the risk is the developer's. |
| 10.3 | "You or Your Product pose a potential risk for economic, reputational, or security-related harm to Google, users, or other third-party partners." | Consequence, with broad discretion: 10.3 also lets Google terminate for any breach of the DDA and, where the law allows, for any reason on 30 days' notice; after termination the developer loses access to the Play Console. |

No clause in the DDA mentions automated means, scripts, bots, scraping, reverse engineering, or
using the Console only through the interface Google provides. Overall reading: **does not say**.

### Google Play Console terms

- Searched for a separate Play Console terms of service on 2026-11-30; none found. The DDA defines
  the Play Console and governs it (above); program-specific terms (for example external payments)
  sit on top of the DDA and are not about Console access.
- Play Console Requirements, https://support.google.com/googleplay/android-developer/answer/10788890?hl=en
  (read 2026-11-30): its only rule on "unofficial means" is "Transferring account ownership through
  unofficial means is prohibited." Reading: **does not say** (about account transfer, not about
  how the Console is used).

### Google Terms of Service

- URL: https://policies.google.com/terms?hl=en&gl=US
- Read: 2026-11-30. Version: effective July 30, 2026 (United States version).

| Clause | Quote | Reading |
| --- | --- | --- |
| Don't abuse our services (lead-in) | "You must not abuse, harm, interfere with, or disrupt our services or systems — for example, by:" | Forbids abuse and disruption. A handful of requests the owner sends by hand is not plausibly disruption; volume and pattern are what would matter. |
| Don't abuse: automated means | "using automated means to access content from any of our services in violation of the machine-readable instructions on our web pages (for example, robots.txt files that disallow crawling, training, or other activities)" | Forbids automated access **only** where machine-readable instructions disallow it. https://play.google.com/robots.txt (read 2026-11-30) has `Allow: /apps/publish` and no rule for `/console`. Reading for droidless: **does not forbid** as written; robots.txt of any other host the Console's page calls was not checked. |
| Don't abuse: bypassing | "spamming, hacking, or bypassing our systems or protective measures" | **Forbids** bypassing protective measures. The spike's constraints already stop at any challenge and never solve one. |
| Don't abuse: reverse engineering | "reverse engineering our services or underlying technology, such as our machine learning models, to extract trade secrets or other proprietary information, except as allowed by applicable law" | **Forbids** reverse engineering *to extract trade secrets or proprietary information*. Reading the request shapes one's own browser sends is a kind of reverse engineering of the interface; whether that is "to extract trade secrets" is uncertain. |
| Service-specific terms | "If these terms conflict with the service-specific additional terms, the additional terms will govern for that service." | The DDA governs Play where it conflicts. |
| Suspension | "Google may suspend or terminate your access to the services or delete your Google Account if any of these things happen:" (the list starts with material or repeated breach) | Consequence, reaching the whole Google Account, not only Play. |

No sentence in the current version limits use to the interfaces Google provides. An older version
did: the archived terms of 25 October 2017
(https://policies.google.com/terms/archive/20171025?hl=en, read 2026-11-30) said "don't ... try to
access them using a method other than the interface and the instructions that we provide." That
sentence is not in the current text. Overall reading: **does not say** about using one's own
session outside Google's interface; **forbids** bypassing protections and disruption.

### Developer Program Policies

- URLs: https://play.google/developer-content-policy/ (play.google.com/about/developer-content-policy/
  redirects there) and the full text at
  https://support.google.com/googleplay/android-developer/answer/17190352?hl=en
- Read: 2026-11-30 (full text read in three parts).

| Clause | Quote | Reading |
| --- | --- | --- |
| Device and Network Abuse (https://support.google.com/googleplay/android-developer/answer/9888379?hl=en) | "Apps that access or use a service or API in a manner that violates its terms of service." | **Does not say** for droidless: the policy is about what *apps* (and their SDKs) do on devices and networks, not about the developer's own tools for the Console. |
| Deceptive Behavior | "Attempts to manipulate Play review processes, including misleading reviewers as to the purpose and functionality ..." | Does not say. Not relevant unless declarations sent by droidless were untrue, which is a content issue, not a transport one. |
| Enforcement | "Any new account that you try to open will be terminated as well ..." | Consequence: a terminated owner cannot start over. |

No policy addresses the developer's own use of the Play Console: no rule on automated access,
scripts, bots, unofficial tools or undocumented endpoints. Overall reading: **does not say**.

Enforcement Process, https://support.google.com/googleplay/android-developer/answer/9899234?hl=en
(read 2026-11-30): "This also means that any related Google Play developer accounts will also be
permanently suspended." Consequence only.

### Google APIs Terms of Service

- URL: https://developers.google.com/terms
- Read: 2026-11-30. Version: "Last modified: November 9, 2021."
- These apply to "Google's APIs, other developer services, and associated software". The owner
  accepts them anyway for droidless's official Play Developer API client.

| Clause | Quote | Reading |
| --- | --- | --- |
| 2(c) Permitted Access | "You will only access (or attempt to access) an API by the means described in the documentation of that API." | **Forbids**, *if* the Console's internal endpoints count as "APIs" under these terms. They are not offered to developers as APIs and have no documentation, so whether this clause reaches them is the main open question. |
| 2(d) API Limitations | "You agree to, and will not attempt to circumvent, such limitations documented with each API." | Forbids circumventing documented limits; the Console endpoints have none documented. |
| 4(a) Prohibitions | "Interfere with or disrupt the APIs or the servers or networks providing the APIs." | Forbids disruption; same as the Google ToS. |
| 4(a) Prohibitions | "Reverse engineer or attempt to extract the source code from any API or any related software, except to the extent that this restriction is expressly prohibited by applicable law." | Forbids reverse engineering an API, if the endpoints are one. |

### Google Play Developer API Terms and usage instructions

- Terms: https://developers.google.com/android-publisher/terms, "Last modified: March 15, 2022",
  read 2026-11-30.
  - "You will only use the Publishing API for your own activities related to your distribution of
    products ..." Reading: **does not say** anything about the Console web interface; it limits the
    official API to the developer's own distribution, which fits droidless used on the owner's
    own account.
- API Usage Instructions: https://developers.google.com/android-publisher/api_usage?hl=en, read
  2026-11-30 (no date shown).
  - "Do not use the APIs to offer a developer service or tool which creates, uploads, publishes,
    distributes or updates apps ..." It sits in a passage about third parties publishing to an
    account on the developer's behalf. Reading: **does not say** about the Console session; flagged
    because it bears on droidless as a published tool built on the official API, which each user
    runs with their own credentials. Out of the spike's scope.

### Google Play Terms of Service (store)

- URL: https://play.google/intl/en_us/play-terms/, dated November 17, 2026, read 2026-11-30.
- Governs users of the Play store, not the Console. Closest clause: "... attempt to, or assist,
  authorize or encourage others to circumvent, disable or defeat any of the security features ..."
  Reading: **does not say** about Console automation.

### Google statements on automated access

- Sign in with a supported browser,
  https://support.google.com/accounts/answer/7675428?hl=en (read 2026-11-30): Google might stop
  sign-ins from browsers that "Are being controlled through software automation rather than a
  human". Reading: a practical block at sign-in, not a term; it **does not say** anything about
  requests made after a human has signed in. It means the sign-in itself must be done by the owner
  in a normal browser.
- No Google statement was found on calling undocumented or internal web endpoints of a Google
  service with one's own session, beyond the clauses above.
- Google's own tools: the DDA's Play Console definition says "The Play Console is also available
  through an app to developers." No source read says how Android Studio or the Play Console app
  reach the Console's back end, so nothing more is claimed here.

### Documents not read

None failed. Every document above was fetched and read. Two pages were long (the Program
Policies, about 280,000 characters) and were read in parts; the Enforcement Process page was cut
short by the fetch, and its quoted sentence comes from the part that was read.

### Summary for the owner

- Strongest relevant clause: Google APIs Terms of Service 2(c), "You will only access (or attempt to access) an API by the means described in the documentation of that API." If the Console's internal endpoints count as "APIs" under those terms, replaying them breaks it; they are not offered or documented as APIs, so that is unclear.
- The terms that clearly govern the Console (DDA, Program Policies, Google ToS) do not forbid automating one's own account: they forbid disruption, "unauthorized" access, bypassing protections, reverse engineering to extract trade secrets, and robots.txt-violating automation. The current Google ToS no longer has the old "only through the interface we provide" sentence.
- For droidless's approach (the owner's own account and session, a few requests the owner could make by hand, no challenge solving), the most plausible reading is: not expressly forbidden, but not permitted either, and DDA 10.3 lets Google terminate for perceived risk with little recourse; termination is permanent and reaches related and new accounts.
- Uncertain: whether the APIs ToS reaches internal endpoints; what Google counts as "unauthorized" access; how Google's automated abuse detection treats replayed requests, which no term describes.
- I am not a lawyer; this is a plain reading, not legal advice.

## Owner's decision 1

The owner continued, and on 2026-12-03 chose the Hybrid approach (D1 of the M6 design): reads are calls inside the page, writes fill the Console's own forms.

## On the wire

What the Console's calls look like: paths, request and response shapes, written with placeholders
in place of any value from a real account.

### The page's headers (captured 2026-12-03)

The Console sends its headers in a `$httpHeaders` query parameter (CRLF-joined `Name:value`
lines), not as HTTP headers. A read built in the page from these sources alone answered 200, over
both XHR and `fetch`, with credentials included:

| Header | Source in the page |
|---|---|
| `Content-Type` | the constant `application/json+protobuf` |
| `X-Goog-AuthUser` | the `/u/{n}/` segment of the page's path |
| `Authorization` | `SAPISIDHASH {ts}_{sha1("{ts} {SAPISID} {origin}")}`: `ts` in Unix seconds, `SAPISID` the page's cookie, `origin` the page's origin (`https://play.google.com`) |
| `X-Goog-Api-Key` | `startupData["1"]["8"]` (see below) |
| `X-Play-Console-Session-Id` | `startupData["1"]["27"]` (8 hex digits) |

`startupData` is the page's page data, a JSON string. Since 2026-12-17 (seen on Portavia's
account) the Console serves it as the content of `<meta class="initialChunks" itemprop="startupData">`,
at the very end of a page of about 1.3 MB, so a page's address shows well before its page data;
before that it was `window.serializedInitialChunks.startupData`, which is gone. Its shape did not
change. droidless reads the meta tag and falls back to the global.

Besides, a real `Accept-Language: en` header. The Console's own calls add the query parameters of
each read (for example `pageSize=500`).

### The developer's apps

`GET https://playconsoleapps-pa.clients6.google.com/v1/developers/{dev}/appSummaries?pageSize=500`
answers `{"1": [app…]}`; each app has `"1": {"1": {"1": "{dev}"}, "2": {"1": "{app}"}}` (the
Console's app id), `"2"` the title, `"5"` the package name, `"16"` the default language.
`GET …/appSummaries/{app}` answers one app in the same shape.

### The developer list

No call: the developer picker (`/console/u/{n}/developers/`) carries it in its own page data,
`startupData["4"]`, one entry per developer account the
signed-in user reaches: `"1": {"1": "{dev}"}`, `"3"` the account's name, `"5"` its currency,
`"9"` its country. A developer page's `startupData["1"]["1"]` is `/console/u/{n}/developers/{dev}`.

### Page data reads (`:startupData`)

Each app page loads with a `POST` to `playconsoleapps-pa`, body
`{"2": {"1": {"1": "{dev}"}, "2": {"1": "{app}"}}}`:

| Page (`/console/u/{n}/developers/{dev}/app/{app}/…`) | Path (`/v1/developers/apps/…`) | Answer type |
|---|---|---|
| `app-content/privacy-policy` | `appContent/privacyPolicy:startupData` | `play.console.apps.api.appcontent.PrivacyPolicyPageStartupData` |
| `app-content/ads-declaration` | `appContent/adsDeclaration:startupData` | `…appcontent.AdsDeclarationPageStartupData` |
| `app-content/testing-credentials` | `appContent/testingCredentials:startupData` | `…appcontent.TestingCredentialsPageStartupData` |
| `app-content/target-audience-content` | `appContent/targetAudienceContent:startupData` | `…appcontent.TargetAudienceContentPageStartupData` |
| `app-content/content-rating-overview` | `appContent/contentRatingOverview:startupData` | `…appcontent.ContentRatingOverviewPageStartupData` |
| `app-content/data-privacy-security` | `appContent/policyDeclarations:startupData`, body `{"13": {"1": {…ids…}, "2": 3}}` | `…appcontent.PolicyDeclarationPagesStartupData` |
| `tracks/…`, `closed-testing` | `tracks:startupData` | `play.console.apps.api.releases.TrackPageStartupDataResponse` |
| `publishing` | `publishing:startupData` | `play.console.apps.api.publishing.PublishingPageStartupDataResponse` |

The answer is a `google.protobuf.Any`: `{"1": {"1": "type.googleapis.com/{type}", "2": "{base64}"}}`,
and the base64 is **binary** protobuf, not protobuf-JSON. Without the schema a length-delimited
field cannot be told apart: a string such as `All ages` also parses as a message. So a read names
the type it expects at each field. Decoded this way:

- `PrivacyPolicyPageStartupData`: `1.1` (string) the privacy-policy URL.
- `AdsDeclarationPageStartupData`: `1` (varint) the answer, an enum; `1` when the page's second
  radio is checked. Its meaning, and its value when unset, are pinned in Task 11.
- `TargetAudienceContentPageStartupData`: `1.1` (bytes, packed varints) the age groups chosen;
  `2` (string) the privacy-policy URL; further varints `10.1`, `11`, `14` not yet named.
- `ContentRatingOverviewPageStartupData`: `2` (message) the submitted questionnaire's overview,
  as in the JSON read below.
- `PublishingPageStartupDataResponse`: `1.1`, `12.1` varints; `21` a timestamp; `18` an opaque
  token string, which droidless neither reads nor logs.
  Read again 2026-12-04 with nothing waiting for review: exactly `1.1` = 1 (the page shows
  "Managed publishing off"), `12.1` = 1, `18`, `21` (the page shows "Last published on" that
  date). The shape of pending changes, of "in review" and of a rejection is not recorded.
- `TestingCredentialsPageStartupData` (decoded 2026-12-04 with every string redacted before it was
  printed; nothing kept): `1.1` (varint) 1 when access is restricted; `1.2` (repeated) a login:
  `2` username, `3` **the password, in plain text**, `4` instructions, `5` name, `6` (varint) 1 for
  full access; `1.3` (varint) 1, not named (likely the Android testing-consent switch). A reader
  must skip `1.2.3` or hold it only as a `Secret`, never in a value it compares, prints or logs.
- `TargetAudienceContentPageStartupData`, on the Portavia app (18+ only): `1.1` = `[6]`, `11` = 1,
  `14` = 1, `10.1` = 1; the write's `"11": true` matches `11`.

### JSON reads

`GET` on `playconsoleapps-pa`, answered in protobuf-JSON:

| Path (`/v1/developers/{dev}/…`) | Answer |
|---|---|
| `apps/{app}/storesettings` | about 100 KB. `"2"."2"` every tag (about 330, games included): `"1"."1"` its id (16 hex digits), `"2"` its English name, `"3"` a description, `"4"` `[{"1": "{category name}", "2": {"1": "{tag id}"}}]` its categories, `"6"` or `"7"` 1 (not named); `"2"."3"` the app's tags `[{"1": "{tag id}"}]`; `"2"."5"` the same ids again; `"3"."1"` the category as a number (`33` shows as "Travel & Local"); `"4"` the contact details (`"1"` email, `"3"` website); `"5"` 1 |
| `apps/{app}/tracks` | `{"1": [track…]}`; a track: `"1": {"1": {dev}, "2": {app}, "3": {"1": "{track}"}}` (numeric track id), `"3"` its name (`production`, `beta`, `alpha`, …), `"4"` its kind, `"5"."3"."1"` its email lists (`[{"1": {dev}, "3": {"1": "{list}"}}]`), `"8"."1"."2"` its countries (`[{"1": "AE"}, {"1": "US", "3": ["PR", "GU"]}, …]`) |
| `apps/{app}/tracks/{track}` | the track id must be numeric: a name answers 400 `Invalid value at 'track_reference.track_id.value' (TYPE_INT64)` |
| `apps/{app}/tracks/{track}/releases:listSummaries?view=RELEASE_SUMMARY_VIEW_BASIC` | the track's releases |
| `emaillists` | `{"1": [list…]}`; a list: `"1": {"1": {dev}, "3": {"1": "{list}"}}`, `"2"` its name, `"3"` how many addresses, `"4"` `[{"1": "{email}"}]`, `"5"` 1 when Google made it (licence testers) |
| `apps/{app}/contentRating/filledQuestionnaireOverviews?filter=submitted` | `{"1": [{"1": {"1": "{id}"}, "2": "{email}", "6": {ts}, "7": {ts}, "10": [{"1": {authority}, "3": {rating id}, "4": "{rating}", "6": "{region}", "7": ["{descriptor}"]}]}], "3": 1}` |

On `playconsoleplatform-pa`:

| Path (`/v1/developers/{dev}/…`) | Answer |
|---|---|
| `users` | `{"1": [user…]}`; a user: `"1"` the address, `"3"` its state, `"5"` account permissions (enum numbers), `"6"` app permissions `[{"1": {"1": "{app}"}, "2": [enum…]}]`, `"10"` the name, `"11"` 1 for the owner |
| `users/accessproposals`, `users/groups`, `emailonlycontacts` | `{}` when empty |

A `GET` on a path the Console does not serve fails as a CORS error ("Failed to fetch"), not as a
404 droidless can read.

### Known from the Portavia run (writes, as the Console sent them)

From the earlier run's notes (2026-12-03, before M6 Task 8), with placeholders. droidless sends
none of these itself (writes go through the forms); they say what each form saves and so what its
read-back must show.

| Form | Call | Body |
|---|---|---|
| Privacy policy | `PATCH /v1/developers/{dev}/apps/{app}/privacyPolicy` | `{"1": "{url}"}` |
| Ads | `PATCH …/apps/{app}/adsDeclaration` | `{"1": 1}` — **1 = no ads** |
| App access | `PATCH …/apps/{app}/testingCredentials` | `{"1": true (restricted), "2": [{"2": "{username}", "3": "{password, plain}", "4": "{instructions ≤ 500}", "5": "{name ≤ 60}", "6": true (full access)}]}` |
| Target audience | `PATCH …/apps/{app}/targetAudienceContent` | `{"1": [6] (18+), "11": true, "12": 0}` |
| A policy declaration | `PATCH …/apps/{app}/declarations/POLICY_DECLARATION_ID_{NAME}` | `{"1": {"1": {ids}, "2": {type}}, "2": [{"1": {question}, "9": {"1": bool}` or `"6": {"1": [{option}…]}}], "5": false}`; a multi-step one first `POST …/declarations/{NAME}:validateQuestions {"1": {…, "2": {type}}}` |
| Content rating | `PATCH …/apps/{app}/contentRating/1/filledIarcQuestionnaire`, then `POST …/contentRating/1:calculate`, `POST …/contentRating/1:applyRating {"1": {…}, "2": "3", "3": false}` | `{"1": {ids, "3": {"1": "1"}}, "2": "10.0" (questionnaire version), "3": "{email}", "4": {"1": [{"1": {question}, "2": [{answer}]}…]}}`; the IARC terms are a checkbox on step 1 |
| Email list | `POST /v1/developers/{dev}/emaillists` | `{"1": {"1": {"1": "{dev}"}}, "2": "{name}", "4": [{"1": "{email}"}…]}` → the list id at `["1"]["3"]["1"]`; a confirm dialog first |
| Track testers | `PATCH …/apps/{app}/tracks/{track}` | the track as read, with `"5"."3"."1"` holding the lists and `"5"."10": true` |
| Track countries | `PATCH …/apps/{app}/tracks/{track}` | `"8": {"1": {"1": false, "2": [{"1": "{code}"}…]}}`; `"8"."1"."1": true` means "synced with production"; the dialog warns that adding countries unsyncs it |
| Invite a user | `POST /v1/developers/{dev}/users` | `{"1": "{email}", "3": 1, "6": [{"1": {"1": "{app}"}, "2": [6, 7, 8, 9, 11, 12, 13]}], "11": false}` |

Every save the Console made was preceded by a `leafblower` call of its own. The pages: the track's
tabs are `tracks/{track}?tab=testers` and `?tab=countryAvailability`; the email-list dialog and the
"send for review" confirm dialog are on `tracks/{track}?tab=testers` and `publishing`. Saved
App-content changes wait in the publishing overview until sent for review. The publishing page shows
a first-visit tour carousel over its button (seen in the Portavia run; its controls,
`desktop-navigation-next-button`, `next-button`, `pagination-circle`, are in "Forms").

### Policy declarations (read)

`POST /v1/developers/apps/appContent/policyDeclarations:startupData`, body
`{"13": {"1": {"1": {"1": "{dev}"}, "2": {"1": "{app}"}}, "2": {type}}}` → an `Any` of
`play.console.apps.api.appcontent.PolicyDeclarationPagesStartupData` (binary). Checked live for
types 3, 6, 10, 20 and 26. Decoded:

- `1`: this type's own answer: `1` the question id, `2` a timestamp, then the answer by kind:
  `9` a bool (`{}` = false, `{"1": 1}` = true), `6.1` packed option ids, `4` a string.
- `3` (repeated): every answer the app has given, in the same shape.
- `6`: the questionnaire: `1` the type, `2` (repeated) its questions, each `1` the question id and
  its options (`… 5: {1: question, 2: option id}`), with the conditions that show it. Option
  **labels are not in the payload** (only ids).

| Declaration | Type | Question | Answer |
|---|---|---|---|
| Advertising ID | 6 | 66 | bool |
| Government apps | 10 | 78 | bool |
| Financial features | 20 | 87 | option ids; `130` = none |
| Health | 26 | 185 | option ids; `330` = none |
| Data safety | 3 | many | the data-safety form |
| News | — | — | not seen: the Portavia app was not asked; its type is unknown |

## Forms

The Console's forms that droidless fills: the controls it finds, and how each save is confirmed.

Captured 2026-12-03 on `/console/u/{n}/developers/{dev}/…`, read only, in English (`?hl=en`) and
again in the account's Portuguese. The `debug-id` attributes are the same in both languages; only a
generated radio-group `name` differs, so droidless never selects by `name` or by text. The Console
is AngularDart: its controls are `material-*` elements.

| Page | Controls (`debug-id`) | Save |
|---|---|---|
| `app/{app}/app-content/privacy-policy` | `privacy-policy-url-input` (a `material-input`; its `input` inside) | `main-button`; `discard-button` |
| `app/{app}/app-content/ads-declaration` | `contains-ads-radio-group` (`role=radiogroup`), two `material-radio` (no `debug-id`, so by position; which is Yes is not settled: on the app read, the second was checked while the read answered `1 = 1`) | `main-button` |
| `app/{app}/app-content/testing-credentials` | sections `login-required-expandable-section` and `login-not-required-expandable-section` (radios inside, by position); `add-credential-button` opens an overlay with `name-input`, `username-input`, `password-input`, `additional-details-input`, `no-additional-details-required-checkbox`, `apply-button`; `android-testing-consent-switch` (`role=switch`, `aria-checked`) | `main-button` |
| `app/{app}/app-content/target-audience-content` | a stepper (`stepper`, `target-age-step`): six `material-checkbox`es, each itself carrying `debug-id="age-band-checkboxes"` and each wrapped in its own `div` (so `:nth-of-type` matches only the first; the Nth band is `:nth-child(N of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]`, checked 2026-12-04); the ticked band's inner `input` is `checked`; `adults-only-checkbox` | `next-button`, `back-button`; the last step saves |
| `app/{app}/store-settings` | `edit-app-category-section-button` opens `edit-app-category-overlay` with `type-dropdown`, `category-dropdown`; `manage-tags-button` opens the tags dialog; `edit-store-listing-section-button` opens `edit-store-listing-overlay` with `email-input`, `phone-input`, `website-input`; read-outs `category-value`, `associated-tags`, `email-value`, `phone-value`, `website-value` | `main-button` in `app-category-publishing-bottom-bar` / `store-listing-publishing-bottom-bar` |
| `app/{app}/tracks/{track}?tab=testers` | a closed track: `email-list-radio`, `closed-configuration-email-list-picker` with `email-list-table` (one `mat-checkbox` per list, `aria-checked`), `create-list-button`, `google-group-radio`, `feedback-mechanism-input` | `main-button` |
| `app/{app}/tracks/internal-testing?tab=testers` (the internal track) | `internal-configuration-email-list-picker` with `email-list-table`, `create-list-button`, `web-link-share-button`; no radios, no feedback input; the internal track has no `countryAvailability` tab (no `edit-countries-button`); a testing track with no countries yet (an open-testing track never set up) shows `empty-state-include-button` and `empty-state-manage-prod-button` in place of `edit-countries-button` | `save-button`, present before any change (checked 2026-12-04) |
| `app/{app}/tracks/{track}` | `countries-field` (read-out), `manage-release-button`, `stop-track-button`; the countries tab is `?tab=countryAvailability` (its controls not recorded) | — |
| `app/{app}/publishing` | `managed-publishing-dropdown`, `latest-published-time`, `submission-activity-link` | — |
| `users-and-permissions` | `users-button`, `groups-button`, `email-recipients-button`, `users-table`, `export-users-button`; the invite page itself not opened | — |
| `app/{app}/app-content/data-privacy-security` | `button-export-csv`, `button-import-csv`, `button-next` (seen 2026-12-03; export not pressed: it downloads a file, which needs the owner's yes, so whether it downloads at once or opens a dialog is not recorded) | — |
| `create-new-app` | `app-name-input`, `app-package-name-input`, `check-package-name-availability-button`, `language-dropdown`, `app-type-radio` (`app-radio`, `game-radio`), `paid-type-radio` (`free-radio`, `paid-radio`), `guidelines-checkbox`, `export-laws-checkbox` | `create-app-button`; `cancel-button` |
| `app/{app}/app-content/ad-id-declaration` | `no-radio`, `yes-radio` (`material-radio`, `input` inside), `ack-checkbox` (unticked when the saved answer is No) | `main-button`; `discard-button` |
| `app/{app}/app-content/government-apps` | `no-radio`, `yes-radio`; Yes opens `entity-question-expandable-container` (`national-checkbox`, `state-checkbox`, `city-checkbox`, `other-checkbox`, website and Wikipedia inputs, `app-goal-inputs`, `app-relationship-inputs`) | `main-button`; `discard-button` |
| `app/{app}/app-content/finance` (`financial-features` redirects here) | a stepper: question `POLICY_QUESTION_ID_FINANCIAL_PRODUCT_TYPES`, one `material-checkbox` per choice named `POLICY_RESPONSE_CHOICE_ID_FINANCE_*` (21 products, `…_OTHER` with `other-specify`), and `POLICY_RESPONSE_CHOICE_ID_FINANCE_NONE` | `next-button`, `back-button`, `save-draft-button`; `discard-button` |
| `app/{app}/app-content/health` | a stepper: question `POLICY_QUESTION_ID_HEALTH_CATEGORY`, one `material-checkbox` per choice named `POLICY_RESPONSE_CHOICE_ID_*` (18 categories, `…_HEALTH_OTHER` with an input), and `POLICY_RESPONSE_CHOICE_ID_NOT_HEALTH_APP` | `next-button`, `back-button`; `discard-button` |

**Policy choices and their ids.** The policy read answers option ids (see "Policy declarations
(read)"); the form names its choices. Matched on the Portavia app by the ticked box against the
read: `130` is `POLICY_RESPONSE_CHOICE_ID_FINANCE_NONE`, `330` is
`POLICY_RESPONSE_CHOICE_ID_NOT_HEALTH_APP`, and a `false` advertising-ID or government answer is
`no-radio`. No other choice's id is matched: the questionnaire lists `130` first and the form shows
None last, so order does not give the mapping. Not seen: the news page (no candidate URL opened it).

**Policy choices, in the form's order** (each `debug-id` is `POLICY_RESPONSE_CHOICE_ID_` and the
name below; captured 2026-12-03 in English):

- Finance (`FINANCE_` and): `PERSONAL_LOAN_DIRECT_LENDER`, `LOAN_FACILITATOR`, `PAYDAY_LOANS`, `BANKING`, `LINE_OF_CREDIT`, `EARNED_WAGED_ADVANCES`, `MICROFINANCE_BANKS`, `MOBILE_PAYMENTS`, `MONEY_TRANSFER`, `REWARDS`, `BUY_NOW_PAY_LATER`, `CRYPTO_WALLET`, `CRYPTO_EXCHANGE`, `NFT_TRADING`, `STOCK_TRADING`, `CROWDFUNDING`, `PREDICTION_MARKETS`, `CREDIT_REPORT`, `ADVICE`, `INSURANCE`, `OTHER`; then `FINANCE_NONE`.
- Health: `HEALTH_ACTIVITY_TRACKING`, `HEALTH_NUTRITION_WEIGHT_MANAGEMENT`, `HEALTH_CYCLE_TRACKING`, `HEALTH_SLEEP_TRACKING`, `HEALTH_STRESS_MANAGEMENT`, `DISEASES_CONDITIONS_MANAGEMENT`, `HEALTH_CLINICAL_DECISION_SUPPORT`, `DISEASE_PREVENTION_PUBLIC_HEALTH`, `HEALTH_FIRST_AID_EMERGENCY`, `HEALTHCARE_SERVICES_MANAGEMENT`, `MEDICAL_DEVICE`, `HEALTH_MENTAL_HEALTH`, `HEALTH_MEDICAL_REFERENCE_EDUCATION`, `HEALTH_MEDICATION_MANAGEMENT`, `HEALTH_PHYSICAL_THERAPY_REHABILITATION`, `HEALTH_REPRODUCTIVE_HEALTH`, `HEALTH_RESEARCH`, `HEALTH_OTHER`; then `NOT_HEALTH_APP`.

**Store settings: what has no id** (checked 2026-12-04, read only, nothing saved). The category
overlay opens (`edit-app-category-overlay`: `type-dropdown`, `category-dropdown`, a
`material-dropdown-select` whose `dropdown-button` opens a list), but its options did not render
in the headless runs, so no option id is known. The tags dialog (`mega-overlay-header-text`
"Manage tags", a search box in `wrapper-div`, an "All tags" filter, Cancel and Apply) is a grid of
`ess-cell` rows with no `debug-id` per row: a row is known only by its text. The read-outs
`category-value` and `associated-tags` show the English names.

**Testers and countries** (checked 2026-12-04 on a closed track, read only, nothing saved).
- `tracks/{track}?tab=testers`: `email-list-radio`, `email-list-table` (a grid of `role=row`; each
  list's `mat-checkbox` has `role=checkbox`, `aria-checked`, and `aria-label` = **the list's own
  name**, the first row being "select all"), `create-list-button`, `google-group-radio`,
  `google-group-picker`, `feedback-mechanism-input`; save `main-button`, `discard-button`.
- `create-list-button` opens a dialog (`role=dialog`, `aria-modal`) holding
  `create-email-list-component`: `list-name`, `email-input`, `open-upload-csv-dialog`, `create-button`.
  How `email-input` takes several addresses, and the confirm dialog the Portavia run met after
  Create, are not recorded (nothing was created).
- `tracks/{track}?tab=countryAvailability`: `countries-regions-section`, `edit-countries-button`.
  Edit shows, on the same page, a grid of about 178 countries: each `mat-checkbox` has
  `aria-label` = the country's **English name** ("Albania", "Antigua & Barbuda"), no code; then
  `publishing-bottom-bar` with `main-button`. No "unsync from production" warning showed on this
  track (it is not synced).

**Publishing overview** (2026-12-04, read only, nothing pending): `managed-publishing-dropdown`,
`latest-published-time`, `submission-activity-link`, and the first-visit tour's controls. With
nothing pending there is no changes section and no Send control, so neither is recorded. With
`leafblower` blocked this page shows "An unexpected error has occurred" (other pages read fine);
droidless never blocks it, and with it allowed the page shows no error.

**The invite form** (2026-12-04, read only, nothing sent): `users-and-permissions/invite` (a page,
opened by URL). `email-input`; `enable-access-expiration-switch`; `make-admin-switch`;
`app-permissions-card` with `add-app-button`, which opens a picker (`popup-picker-search`, a
"Search apps" input; each app a `role=option` with `aria-selected` and `aria-label` =
"{app name}, {package}", the user's own data); `app-permissions-dialog` holding one checkbox per
app permission, named `app-permission-can-manage-permissions`, `-view-non-financial-data`,
`-view-app-quality`, `-manage-draft-apps`, `-view-financial-data`, `-manage-orders`,
`-manage-public-apks`, `-manage-track-apks`, `-manage-track-users`, `-manage-public-listing`,
`-reply-to-reviews`, `-manage-app-content`, `-manage-deeplinks`; `developer-permissions-card` and
`developer-permissions-dialog` with the account-wide `developer-permission-can-*` set;
`bottom-bar-primary-action-button` (Invite), `bottom-bar-cancel-button`. How the picker's choice
is confirmed and how the app-permissions dialog is applied are not recorded. Which numbers in the
`users` read (`"6"."2"`) match which name is not recorded either.

Every app page has `fallback-error-panel` (shown when a save fails) and `publishing-bottom-bar`.

**The saved signal (inferred, not observed).** Each page hosts a `material-snackbar-host` with a
`material-snackbar-panel`; a save shows its notice there. No save was made (the owner allowed no
change), so droidless waits for a new panel to show after the press, and the read-back after the
save decides whether the write took (exit 26 if not).

**The tour.** None showed in these headless runs; the Portavia run met a first-visit carousel on `publishing`, whose controls are `desktop-navigation-next-button` and `next-button` (with `pagination-circle`): pressing next until it closes dismisses it.

## Settled

What the research and the live runs settled, and what stays open.

### Item 1: sign-in with the DevTools pipe (2026-12-03)

Google refused the sign-in in Brave started with `--remote-debugging-pipe` (visible, droidless's
own profile). The same profile, started without the pipe, signed in normally. So `auth login`
starts the browser without the pipe and waits for the user to quit it; droidless attaches with the
pipe only after that.

Confirmed with droidless itself (2026-12-03 23:56): `auth login` opened the window without the pipe,
the browser was quit once the Console showed, and the headless start with the pipe landed on the
developer picker (`/console/developers/`, no `/u/{n}/`, for an account that reaches two developers)
and read both developers from its page data. With one developer the Console is expected to go
straight to the developer's page; droidless takes that developer then (not seen live).

### Item 2: a headless start keeps the session

- At once: yes. Brave, headless with the pipe on the same profile, reached the developer's app list
  (`auth status --check` answered "works").
- After 1 hour: yes (23:52, Google sign-in at 22:51 the same day; `auth status --check` "works").
- After 24 hours, 7 days: not yet read (counted from the 22:51 sign-in).

### Item 3: reads with no `leafblower` call

They work. With every `leafblower` URL blocked in the browser (`Network.setBlockedURLs`), the
Console's own reads and a read droidless's recipe built all answered 200 with data. The page calls
`leafblower` on load by itself; droidless neither calls it nor needs it for reads.

### Item 4: the form selectors in a non-English Console

Settled: the `debug-id`s in "Forms" are the same in Portuguese and in English.

### Item 5: the create-app call

Not captured: it needs an app created, and the owner allowed no change. The form's controls are
in "Forms"; the call is recorded when `apps create` first runs with the owner's yes (Task 10 reads
the result back from `appSummaries`).

### Item 6: the filled content-rating questionnaire

Only the ratings: `contentRating/filledQuestionnaireOverviews?filter=submitted` answers each
authority's rating and descriptors, and no read of the filled answers was found
(`contentRating/1/filledIarcQuestionnaire` and its variants answer nothing droidless can read).

The overview page (`app-content/content-rating-overview`) has `start-new-questionnaire-button`,
`view-details-button`, `email-address-value`, `iarc-id`, `submitted-date`, `applied-rating`. View
details opens a read-only summary (`details-view`: `app-category`, `section-summary`,
`rating-section`, `calculated-rating`, `age-rating`, `descriptors`, `interactive-elements`): the
category, the yes-answers as short text, and each authority's rating; not the answers by question.
The questionnaire form itself opens only through `start-new-questionnaire-button` and was not
opened (the owner allowed no change), so its controls are not recorded.

### `hl=en` (D7)

Works: with `?hl=en` the page's `lang` is `en` and its text is English; without it, `pt-BR`.

### Developer list and email lists pages

- The developer list is read from the picker page (see "On the wire"); there is no list call.
- No developer-level email lists page was found (`user-lists` and `email-lists` lead home); the
  lists are read with `GET …/emaillists` and chosen on a track's testers tab.

### Item 7: the DevTools pipe on Windows

Not tried: no Windows machine was at hand. `[web]` on Windows stays refused (D9); the Windows build
keeps the checklists.
