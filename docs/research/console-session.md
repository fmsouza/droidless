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

## Forms

The Console's forms that droidless fills: the controls it finds, and how each save is confirmed.

## Settled

What the research and the live runs settled, and what stays open.

### Item 1: sign-in with the DevTools pipe (2026-12-03)

Google refused the sign-in in Brave started with `--remote-debugging-pipe` (visible, droidless's
own profile). The same profile, started without the pipe, signed in normally. So `auth login`
starts the browser without the pipe and waits for the user to quit it; droidless attaches with the
pipe only after that.

### Item 2: a headless start keeps the session

- At once: yes. Brave, headless with the pipe on the same profile, reached the developer's app list
  (`auth status --check` answered "works").
- After 1 hour, 24 hours, 7 days: not yet tried.
