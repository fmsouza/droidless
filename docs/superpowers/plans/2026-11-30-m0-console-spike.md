# droidless Milestone 0 (Console Spike) Plan

> **For agentic workers:** this is a spike, not product code. It is throwaway: no TDD, no review
> gate, no lanekeep. Follow the steps in order and stop where a step says stop. Steps use checkbox
> (`- [ ]`) syntax for tracking. Steps marked **Owner** are done by the owner at his keyboard;
> the builder never signs in, never types a credential and never clicks in the Console.

**Goal:** Find out whether droidless can do the Play Console steps that have no official API
through the owner's own signed-in session, and write the answer down so the owner can say go or
no-go.

**Architecture:** A standalone Rust program under `spikes/console/`, outside the workspace. It
starts the owner's installed Chrome with a profile of its own, talks to it over the DevTools
protocol, records what the Console sends while the owner clicks, and replays a few calls two
ways: from inside the page, and directly with the captured cookies.

**Tech Stack:** Rust; any crates that make the spike quick (`tungstenite`, `ureq`, `serde_json`,
`sha1`): the reviewed-dependency rule does not apply to `spikes/`. Chrome, Chromium or Edge as
installed.

**Spec:** `docs/superpowers/specs/2026-11-30-droidless-design.md`, sections "Risk to the
developer account", "The Console web session" and milestone 0 of "Order of work".

**Can run alongside milestone 1.** They share no file.

## Global Constraints

- The account is the owner's main developer account. Treat it as irreplaceable.
- Order is fixed: terms first, then reading, then one change. Never skip ahead.
- **Stop at once** and write down what happened if Google shows anything beyond a normal sign-in:
  an "unusual activity" notice, a CAPTCHA, a forced re-verification, an email about the account,
  an HTTP 429 or 403 on a replayed call. Do not retry. That transport is a no-go.
- No loops and no polling. Every replayed call is sent once, by a command the owner runs. The
  whole spike sends fewer than 30 replayed requests.
- The only change the spike makes by replay is one reversible field on the test app. It never
  replays app creation, an upload, a submission, a deletion or anything about another app.
- Captures hold account data and session cookies. They stay in `spikes/console/captures/` and the
  browser profile in `spikes/console/profile/`, both git-ignored (milestone 1 Task 1 writes the
  ignore lines; if milestone 1 has not started, add them before Task 2). Never commit, paste or
  upload a capture. The research document quotes shapes with every value replaced by a
  placeholder.
- The harness never solves or answers a challenge, and never reads the password field.
- Nothing from `spikes/` is ever imported by a crate under `crates/`.

## File structure

| Path | Responsibility |
|---|---|
| `spikes/console/Cargo.toml` | A package of its own, `publish = false`, with an empty `[workspace]` table so the root workspace does not claim it |
| `spikes/console/src/main.rs` | Subcommands: `login`, `capture`, `replay-page`, `replay-direct`, `status` |
| `spikes/console/README.md` | How the owner runs each step |
| `spikes/console/captures/`, `spikes/console/profile/` | Git-ignored |
| `docs/research/console-session.md` | The findings, and the verdict |

---

### Task 1: Read the terms

No program runs in this task.

- [ ] **Step 1:** Read, at their current URLs: the Google Play Developer Distribution Agreement,
  the Google Play Console Terms of Service, the Google Terms of Service, and the Developer
  Program Policies. For each, find what it says about automated access, scraping, undocumented
  interfaces, and reverse engineering.
- [ ] **Step 2:** Write `docs/research/console-session.md` with a first section, "Terms": per
  document its URL, the date read, each relevant clause quoted in at most one sentence, and a
  plain reading of it: "forbids", "allows", or "does not say". Add what Google's own tools do
  (Android Studio and the Play Console app use sessions of their own) only if a source says so.
- [ ] **Step 3:** **Owner:** read the "Terms" section and answer in writing, in the document,
  under "Owner's decision 1": continue, or stop. If stop, go to Task 7 with a no-go.

### Task 2: The harness

**Files:**
- Create: `spikes/console/Cargo.toml`, `spikes/console/src/main.rs`, `spikes/console/README.md`

- [ ] **Step 1:** `login`: find Chrome, Chromium or Edge (the standard install paths on macOS,
  then `PATH`); start it with `--user-data-dir=spikes/console/profile`,
  `--remote-debugging-port=0`, `--no-first-run`, and the URL `https://play.google.com/console`.
  Read the port from the profile's `DevToolsActivePort` file. Wait until a page's URL contains
  `/console/` and `/developers/`, then print the developer ID taken from the URL and exit,
  leaving the browser open.
- [ ] **Step 2:** `capture <name>`: attach to the open browser, enable the `Network` domain on
  the Console page, and until Ctrl-C write every XHR and fetch request with its response to
  `captures/<name>.jsonl`: URL, method, request headers, request body, status, response headers,
  response body.
- [ ] **Step 3:** `status`: print the page URL and the names (not the values) of the cookies for
  `google.com` and `play.google.com`.
- [ ] **Step 4:** Check without signing in: `cargo run --manifest-path spikes/console/Cargo.toml -- login`
  opens the browser at Google's sign-in page. Close the browser.
- [ ] **Step 5:** Commit `spikes/console/` (not `captures/`, not `profile/`):
  `chore(spike): add the console session harness`.

### Task 3: Sign in and record, reading only

- [ ] **Step 1:** **Owner:** run `login` and sign in by hand, with whatever the account asks for.
- [ ] **Step 2:** **Owner:** run `capture app-list`, reload the app list, open one app's
  dashboard, then open Publishing overview, Policy status, App content, Store settings, App
  integrity, and Users and permissions, changing nothing. Stop the capture.
- [ ] **Step 3:** From `captures/app-list.jsonl`, write the section "On the wire" of the research
  document: the hosts called; the framing of a call (path, method, content type, how the method
  and its arguments are encoded); every header that looks like authentication or anti-forgery,
  and where its value comes from (a cookie, the page's HTML, an earlier response, a computation
  such as a hash of a cookie with the time and origin); anything that looks like a client
  version or build label; how errors are shaped. One example call per page visited, values
  replaced by placeholders.

### Task 4: Replay a read, both ways

- [ ] **Step 1:** Add `replay-page <call.json>`: issue the call from inside the Console page
  (`Runtime.evaluate` running `fetch` with `credentials: "include"` and the headers the page
  itself builds) and print the status and the response.
- [ ] **Step 2:** Add `replay-direct <call.json>`: read the cookies through `Network.getCookies`,
  build the headers found in Task 3 outside the browser, send the call with `ureq`, and print
  the status and the response.
- [ ] **Step 3:** **Owner:** run each once against the "list the apps" call. Record in the
  research document, section "Replay": for each transport, the status, whether the body matched
  the capture, and anything Google did in response.
- [ ] **Step 4:** **Owner:** close the browser and run `replay-direct` once more, then again
  after 1 hour and after 24 hours. For `replay-page`, start the browser with `--headless=new` on
  the same profile and run it once at the same three times. Record how long each kind of
  session lasts and what an expired one answers.

### Task 5: The test app, by hand, recorded

The owner makes the test app himself; the harness only records. Its package name is reserved on
Play for good. Suggested: `io.github.fmsouza.droidless.sample`; the owner may choose another.

- [ ] **Step 1:** **Owner:** build a release bundle for that package from Android Studio's "Empty
  Activity" template, signed with a new upload key made with `keytool` (RSA, 4096 bits, PKCS#12).
  Keep the keystore and its password; milestone 7 imports them.
- [ ] **Step 2:** **Owner:** run `capture create-app`, create the app in the Console ("droidless
  sample", app, free), and stop the capture.
- [ ] **Step 3:** **Owner:** run `capture first-upload`, create an internal testing release with
  the bundle, save it as a draft or roll it out to internal testing, and stop the capture.
- [ ] **Step 4:** **Owner:** run `capture declaration`, set the privacy policy URL of the test
  app to `https://example.com/privacy`, save, and stop the capture.
- [ ] **Step 5:** Add to "On the wire": the calls of app creation (does it take a package name;
  which declarations it sends), of the upload (how the bundle travels: one request or a
  resumable session, to which host), and of saving a declaration.

### Task 6: Replay one change

- [ ] **Step 1:** Build the privacy-policy call with the value `https://example.com/privacy-2`
  for the test app only. The harness refuses any call whose body does not contain the test
  app's identifier.
- [ ] **Step 2:** **Owner:** send it once with the transport that did best in Task 4, then read
  the declaration back with a replayed read. If the first transport fails, try the other once.
- [ ] **Step 3:** Record in "Replay": which transport made the change, what the answer was, and
  whether the Console page showed the new value after a reload.

### Task 7: Verdict

- [ ] **Step 1:** Finish `docs/research/console-session.md` with:
  - "Answers", a table with one row per question and the evidence: Can a session be captured?
    Reused without the browser? For how long? Which transport reads? Which writes? Is app
    creation callable? Is the first upload callable? Did Google challenge anything?
  - "What changes in the design": the default transport; what `google-session` holds; whether
    `apps create` takes a package name; anything in the spec's `[web]` list that looks out of
    reach.
  - "Risks that remain": at least that app creation and the upload were recorded, not replayed.
  - "Recommendation": go, go with limits, or no-go.
- [ ] **Step 2:** **Owner:** write "Owner's decision 2" in the document: go or no-go.
- [ ] **Step 3:** Update the spec: add the decision to "Decisions of the owner"; if go, fix the
  default `ConsoleTransport` and the `declarations` names the captures showed; if no-go, mark
  milestone 6 as "checklists only" in "Order of work".
- [ ] **Step 4:** Delete `spikes/console/captures/` and `spikes/console/profile/` from the disk.
  Commit the research document and the spec change:
  `docs: record what the console spike found and the decision`.
