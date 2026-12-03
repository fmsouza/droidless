# SDD ledger — plan: docs/superpowers/plans/2026-12-03-m6-console.md

Branch m6/console from 20c94a4 (first release, #12). Spec: docs/superpowers/specs/2026-12-03-m6-console-automation-design.md (wins for M6), then docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-03-m6-console/. Contracts: docs/superpowers/agents/.

Design and plan written by the controller (opus) from the Portavia run (#13); design approved by the owner 2026-12-03, plan approved 2026-12-03. Owner chose the Hybrid approach (plan D1).
Owner questions (for Task 8, one message): which app the checks may use; whether one reversible change (privacy policy URL) is allowed; the sign-in; status readings at 1 h, 24 h, 7 days.
Pre-flight: docs/superpowers/ledgers/m6-console-preflight.md — 0 plan-breaking, 22 must-amend, 18 minor (opus).
Ruling: every proposed ruling in the pre-flight is accepted as written except 24, and the plan text is amended to match (marked "(pre-flight N)"). Why: each settles a conflict against the design or the code without reopening a design question. Cost if wrong: an amended step the task review rejects.
Ruling (pre-flight 24, amended): the fixture pages move to `crates/droidless-console/fixtures/` and are opened as file:// URLs; the loopback server answers only the `read` fetch (with the CORS headers a file origin needs). Why: the loopback server is a FIFO queue with no routes, and Chrome's own extra requests (favicon) would take answers meant for the pages. Cost if wrong: read's fetch from a file origin behaves unlike the Console's same-site fetch; live-check covers the real one.
Ruling (pre-flight 23): fakes stay in their crates behind a `testing` feature (cfg(any(test, feature = "testing"))), following droidless-http; the design said testkit. Why: the crates dev-depend on testkit. Cost if wrong: a reader looks in testkit first; AGENTS.md rows point at them.
Task 1: implementer dispatched (sonnet), BASE 8949b9a.
Task 1: DONE (c472962, 3596ab3); implementer also linked the research doc from docs/README.md (doc-link check). Review dispatched (sonnet).
Task 1: review ✅ spec, approved: 0 Critical, 0 Important, 2 Minor (deferred; task-1-review in the workspace).
Task 1: complete (commits 8949b9a..3596ab3, review clean)
Task 2: implementer dispatched (opus), BASE 6759e29.
Task 2: DONE_WITH_CONCERNS (9f4d64b). Ruling: the piped child carries the runner's hooks; `started` at spawn, `ended` once when reaped — Browser cannot reach the hooks (pre-flight 3) — cost: none. Sent back to the implementer before review.
Ruling: Task 2's fd-collision test lives in droidless-sys's unix_test.rs, not process_test.rs — it needs unsafe (golden rule 4) — cost: none.
Note: a local cargo registry copy of droidless-sys 0.0.0 went stale and broke package-check; cleared by moving ~/.cargo/registry/src/*/droidless-sys-0.0.0 aside and `cargo clean -p droidless-sys`. Later tasks changing droidless-sys's API may need the same locally.
Task 2: d0d830f adds the hooks ruling (piped_child_calls_ended_once_when_reaped, piped_child_calls_ended_when_killed). Review dispatched (opus).
Task 2: review ✅ spec, approved: 0 Critical, 0 Important, 6 Minor (deferred; task-2-review in the workspace). ⚠️ resolved: Windows refusal — verified by the draft PR's Windows CI job; Chrome's helper processes after kill — carried to Task 5 (launch in its own process group/session and kill the group, as `own_session`/`kill_group` do for builds).
Task 2: complete (commits 6759e29..d0d830f, review clean)
Draft PR #20 opened (CI runs on pull requests only).
Task 3: implementer dispatched (sonnet), BASE 41b8320.
Task 3: DONE_WITH_CONCERNS (5e4418c): no behavioural red (tests and code in one pass); unused workspace dep warning until Task 5's consumer. Review dispatched (sonnet).
Task 3: review ✅ spec, approved: 0 Critical, 0 Important, 5 Minor (deferred: no behavioural red, PATH-order test does not test order, dep comment ahead of code, unused-dep warning, split_paths uses the host separator). ⚠️ Env/fs signatures: resolved — the crate compiles and `just check` is green.
Task 3: complete (commits 41b8320..5e4418c, review clean)
Task 4: implementer dispatched (opus), BASE fd4fa48.
Task 4: DONE_WITH_CONCERNS (025bfc9): call has no deadline; events drop sessionId; wait_event timeout staged WebSession. Review dispatched (opus).
Task 4: review ❌ spec, needs fixes: 0 Critical, 1 Important (I1: call has no deadline), 8 Minor. Ruling: ANSWER_WAIT 60 s, timeout is ConsoleShape "the browser did not answer {method} in {secs} s"; Minor 1 (wait_event timeout → ConsoleShape) and Minor 6 (AdvancingSleeper → testkit) fixed in the same round. Fix round 1/5 dispatched (resume implementer).
Task 4: minor (deferred): events keep only params, sessionId dropped (document the one-session limit).
Task 4: minor (deferred): `kept` events grow without bound.
Task 4: minor (deferred): reader rescans pending from byte 0 after each chunk (O(n²) on huge frames).
Task 4: minor (deferred): a non-JSON frame is dropped silently (now a timeout).
Task 4: minor (deferred): untested reader branches (split frame, several frames per read), wait_event on close, failed send.
Carried to Task 5: navigate drains stale Page.loadEventFired before Page.navigate; close needs a send-only Browser.close (or a short bound) so "5 s then kill" holds.
Task 4: fix round 1/5 (I1, Minor 1, Minor 6 addressed, 0 open; commits 025bfc9..034816b). Re-review: clean.
Task 4: complete (commits fd4fa48..034816b, review clean)
Task 5: implementer dispatched (opus), BASE 7ad8c1b, with the carried items (drain stale load events; send-only Browser.close; kill Chrome's whole process group).
Task 5: DONE_WITH_CONCERNS (2ff5c33): CdpPage borrows Browser, so Task 8's Session cannot own both (needs an owning page); a stale in-flight load event can still end navigate early (documented); group kill verified by a real test. Review dispatched (opus).
Task 5: review ✅ spec, needs fixes: 0 Critical, 1 Important (plan-mandated: CdpPage<'_> borrows Browser; Task 8's Session needs an owning page), 7 Minor. Ruling: `Browser::into_page(self) -> BrowserPage` (owns the browser, 'static + Send, close/Drop as Browser) replaces `Browser::page` — the plan's borrowing signature cannot serve Task 8 — cost: none. Minor 1 (secret could reach an error via the exception description) raised to must-fix; Minors 2 (same-document navigate) and 3 (wait_until survives a destroyed context) fixed in the same round. Fix round 1/5 dispatched (resume implementer).
Task 5: minor (deferred): lossy non-UTF-8 program/profile paths in launch.
Task 5: minor (deferred): a network failure in navigate is exit 25 (ConsoleShape); no network stage exists.
Task 5: minor (deferred): untested close path where try_wait errors.
Task 5: minor (deferred): remote object not released after callFunctionOn.
Task 5: ⚠️ whether Chrome's real helpers (Linux zygote, sandboxed renderers) stay in the leader's group — resolved by deferring to Task 7's opt-in real-browser test (it checks no Chrome process survives close) and Task 8's live run.
Task 5: fix round 1/5 (4 addressed, 0 open; commits 2ff5c33..f407ecf). Re-review: clean. New interface for later tasks: `Browser::into_page(self) -> BrowserPage` ('static + Send); `Page::close(self: Box<Self>)`; `Cdp::call_or_refusal`.
Task 5: minor (deferred): wait_until swallows every refusal, not only a destroyed context (bounded by the timeout).
Task 5: minor (deferred): a refused Runtime.callFunctionOn quotes Chrome's message (names parameters, not values).
Task 5: complete (commits 7ad8c1b..f407ecf, review clean)
Task 6: implementer dispatched (sonnet), BASE 949ccd0.
Task 6: DONE (dd7366b). Review dispatched (sonnet).
Task 6: review ✅ spec, approved: 0 Critical, 0 Important, 3 Minor (deferred: concatenation/concat!/escape bypasses; no fixture for clients6 in web.rs or a same-named web.rs elsewhere; no leafblower case inside droidless-console).
Task 6: complete (commits 949ccd0..dd7366b, review clean)
Task 7: implementer dispatched (opus), BASE 0fbb4c1. Ruling: read's headers come from one JS constant that sets only the content type until Task 8 records the Console's header recipe — the recipe needs the owner signed in — cost: none, Task 8 fills it. Carried: the opt-in browser test checks no process of the browser's group survives close (Task 5 ⚠️).
Task 7: DONE_WITH_CONCERNS (dacae1f): CI browser job not yet run; macOS Keychain stalls a credentialed fetch in a fresh profile (test uses --use-mock-keychain; Task 8 must handle it); tour close selector is a placeholder until Task 8; wait_saved may see an old saved notice; Task 8 needs impl Page for Box<P>. Chrome for Testing came from Playwright's existing cache, nothing downloaded. Review dispatched (opus).
Task 7: review ✅ spec, needs fixes: 0 Critical, 1 Important (I1: wait_saved returns on a stale saved notice → false exit 26 in write_verified), 7 Minor. ⚠️ Chrome sandbox on ubuntu-24.04: resolved — the CI `browser` job passed on 5b8cae4. Ruling: mark the notices showing before the press and wait for an unmarked one; Minor 1 (a sign-in redirect during a wait is exit 24, not a timeout) and Minor 3 (hl=en before #fragment) in the same round. Fix round 1/5 dispatched (resume implementer).
Task 7: minor (deferred): a 2xx with an empty body is refused as not JSON (test uses 204 with a body).
Task 7: minor (deferred): set_checked does not clear dialogs before clicking.
Task 7: minor (deferred): no unit test of wait_saved closing a tour, nor of its deadline.
Task 7: minor (deferred): unused workspace dependency droidless-console until Task 8.
Task 7: minor (deferred): uneven doc comments on ConsoleAction variants.
Task 7: fix round 1/5 (I1, Minor 1, Minor 3 addressed, 0 open; commits dacae1f..9e1d73e). Re-review: clean.
Task 7: minor (deferred): the stale-notice unit test checks script text; behaviour is covered only by the opt-in browser test.
Task 7: complete (commits 0fbb4c1..9e1d73e, review clean)
Ruling (Task 8, macOS Keychain): droidless never passes --use-mock-keychain outside tests. `auth login` is visible, so macOS asks once for "<browser> Safe Storage" and the user allows it; headless runs then reuse that grant. A headless read that stalls on the Keychain shows as a read timeout, and `auth status --check` says to run `auth login` again. Why: a mock keychain stores the session's cookies under a fixed key on disk. Cost if wrong: a user who denies the prompt gets timeouts until they run login and allow it.
Task 8: Step 1 implementer dispatched (opus), BASE ed69856. Steps 2–8 run by the controller with the owner.
Task 8: Step 1 DONE_WITH_CONCERNS (a658ee0): developer-reach check waits for Step 5b; saved signal placeholder; challenge also refused without a terminal; corrupt session file → exit 24 in status. Review dispatched (opus).
Task 8: Step 1 review ✅ spec, approved: 0 Critical, 0 Important, 8 Minor. Folded into Step 5b: `auth status --check` keeps each error's own fix (not always "run auth login again"); Session::open closes rather than kills on its 60 s timeout. Carried to Task 13: remove the `cfg_attr(not(test), expect(dead_code))` on Context::console when the first [web] command uses it. ⚠️ real-browser paths of auth login and Session::open: resolved by Step 3's owner run.
Task 8 Step 2 (owner, 2026-12-03): the checks use Portavia's app (app.portavia.mobile on Derfsoft), read only; no reversible change; the session's browser is Brave, as found.
Task 8 Step 3 (owner, 2026-12-03): item 1 fails — Google refused the sign-in in Brave started with --remote-debugging-pipe. Signed in again in Brave on the same profile without the pipe; then `auth status --check` (headless, with the pipe) answered "works". Item 2 at once: holds.
Ruling (Task 8, item 1): as the plan's fallback says — `auth login`, and `Session::open`'s visible sign-in, start the browser without the pipe and wait for the user to quit it; then a headless start with the pipe reads where the Console lands (the developer id for login; a sign-in page is "sign-in not finished"). Why: the pipe start is refused by Google, the plain start is not, and the session carries across. Cost if wrong: the user quits the browser by hand instead of it closing by itself.
Task 8: Step 3 rework DONE_WITH_CONCERNS (d2fa985): visible sign-in browser spawned without cleanup hooks (Ctrl-C leaves it open; timeout kills main process only); a browser already open on the profile exits at once; three test names renamed for _when_; timeout wording chosen. Review dispatched (opus).
Task 8: Step 3 rework review ✅ spec, approved: 0 Critical, 0 Important, 7 Minor. ⚠️ the real-browser run of the new login: resolved at the owner's next run (Step 6).
Task 8: minor (folded into Step 5b): the sign-in window is spawned without the cleanup hooks (Ctrl-C leaves it open; the timeout kills the main process only); a browser already open on the profile makes the window exit at once with an unclear error; on Windows the window inherits droidless's std handles; no test pins that `launcher` starts headless; `open_with`'s retry-still-on-sign-in and window-failure paths are untested.
Task 8: Step 3 rework complete (commits 0836d30..d2fa985, review clean)
Task 8 Step 4 (agent, read only, Portavia, headless with the pipe, leafblower blocked): "On the wire" written — header recipe (page data `startupData["1"]["8"]`/`["27"]`, SAPISIDHASH, `/u/{n}/`), developer list (picker page data `["4"]`), JSON reads (storesettings, tracks, tracks/{numeric id}, emaillists, users, filledQuestionnaireOverviews), `:startupData` page reads. Item 3: reads work with every leafblower URL blocked — the gate passes. One capture held the demo password (testing-credentials page data); deleted at once, and the logger kept no further answers from that page.
Ruling (Task 8, Any payloads): the declaration and publishing pages read through `POST /v1/developers/apps/{page}:startupData`, whose answer is a `google.protobuf.Any` with BINARY protobuf, not protobuf-JSON. droidless-console gets a schema-less wire reader: length-delimited fields stay raw bytes and are read as a string or a message only when the operation asks for that type at that field; a malformed payload, a wrong type URL or a wrong type at a field is exit 25. Built in Step 5b. Why: decoding without a schema is ambiguous ("All ages" parses as a message), and these pages have no JSON read. Cost if wrong: one more module; field drift shows as exit 25, which live-check reports.
Task 8 Step 5 (agent, read only): "Forms" written — debug-ids per page, identical in pt-BR and en (item 4 settled); hl=en works (D7); item 6: only ratings are readable; item 5 not captured (needs an app created; no change allowed). Countries tab address left to Task 16.
Ruling (Task 8, saved signal): wait for a new `material-snackbar-panel` after the press (the host is on every page); not observed because the owner allowed no change; the read-back decides the write (exit 26). Why: the Console's snackbar host is the only notice host on the pages; the read-back already guards every write. Cost if wrong: writes wait out the saved-notice deadline before the read-back; the first real write (Task 10+ acceptance) shows it.
Ruling (Task 8, tour): none seen in any run; the tour close stays a no-op selector until one shows. Cost if wrong: a tour blocks a click; the click's error names it.
Task 8: Step 5b implementer dispatched (opus), BASE 85b2c7c: headers recipe, developer list, saved signal, wire reader, folded minors. Step 6 readings: at once = works (2026-12-03, about 22:57 local); 1 h, 24 h, 7 d pending.
Task 8: Step 5b DONE_WITH_CONCERNS (7209cab, d8f3c0a, 3bd7c9f): picker page unproven for a one-developer account; header recipe only on fixtures; varint of a wrong wire type is None, not 25; fixtures moved under fixtures/console/u/0/; missing SAPISID = exit 24. Review dispatched (opus).
Task 8: Step 5b concern 2 resolved live (agent, read only): droidless's CONSOLE_HEADERS_JS and Rpc::script shape, run in the real Console page with leafblower blocked, answered 200 to a POST appContent/privacyPolicy:startupData (text body, Any type as recorded) and a GET apps/{app}/tracks. Concern 1: this account reaches two developers and the picker's ["4"] lists both; a one-developer account's picker stays unverified (noted for live-check).
Task 8: Step 5b review ✅ spec, approved: 0 Critical, 0 Important, 9 Minor. Re-graded by effect: the one-developer picker risk (session.rs:525 — a picker with no ["4"] makes every login and open exit 25) is Important: one-developer accounts are the common case and the failure blocks every [web] command. Fix round 1/5 dispatched (resume implementer): fall back to the developer the headless start landed on when the picker carries no list. ⚠️ live header recipe: resolved (concern 2 line above); this also covers Minor 6 (hash order) in practice.
Task 8: minor (deferred): window.rs:56 any exit within 2 s is named "a browser is already open", a crash at start included (limit to status 0).
Task 8: minor (deferred): auth.rs:734 a stalled DEVELOPER_LIST_JS evaluate in status --check says "run the command again", not "run auth login" (the Keychain ruling's path is the 60 s open timeout, unchanged).
Task 8: minor (deferred): session_test.rs:94-115 and auth_test.rs use developer id 5166846112789481355 (already in base docs/account.md) instead of a placeholder; auth_test.rs:1263 scripted error names another id than the scenario's.
Task 8: minor (deferred): wire_test.rs:171 no assertion that delimited(2, b"All ages").message(2) is exit 25.
Task 8: minor (deferred): browser_test.rs:333 SAPISIDHASH checked by shape only (live run shows the order is right).
Task 8: minor (deferred): session.rs:62 PICKER repeats the host literal instead of CONSOLE_HOST; session.rs:565 a nameless developer renders as "{id} ()"; rpc_test.rs:223 asserts app_ref's shape under another test's name.
Task 8: fix round 1/5 (1 addressed, 0 open — one-developer picker fallback; commits 3bd7c9f..54d9caf). Re-review: clean.
Task 8: Step 5b complete (commits 85b2c7c..54d9caf, review clean)
Task 8: owner's live run of the new auth login (2026-12-03 23:40): the pipe-less window opened and was quit (the controller sent SIGTERM to the profile's Brave, the owner's Cmd-Q having reached another Brave); the headless start at the Console root then timed out ("did not open in 60 s"). Live check: with two developers the root redirects to the picker `/console/developers/` (no /u/{n}/), which `landed` did not know. Re-graded Important (login impossible for multi-developer accounts). Fix round 2/5 dispatched (resume implementer).
Task 8: fix round 2/5 (1 addressed, 0 open — picker landing; commits 54d9caf..fde3319). Re-review: clean.
Task 8: minor (deferred): `landed` returns on the first picker URL; a one-developer root that passes through the picker before redirecting would read an empty list (exit 25). Unproven; live-check on a one-developer account would show it.
Task 8: minor (deferred): `open` goes on when the picker's list holds the requested developer (implementer's choice).
Task 8 Step 6: 1 h reading (23:52, sign-in 22:51): works. 24 h (after 2026-12-04 22:51) and 7 d (after 2026-12-10 22:51) pending.
Task 8: owner's live re-run of auth login with fix round 2 (23:56): window without the pipe → quit (by the controller, on the owner's word) → headless landed on the picker → both developers read and written. Item 1 settled with droidless's own flow.
Task 8 Step 7: item 7 not tried (no Windows machine); D9 holds.
Task 8 Step 8: every capture deleted from the scratchpad (capture/, its runs and probes).
Task 8 Step 8: also deleted the Portavia run's notes (console-captures.md), its network capture (exp/) and the data-safety export (ds/) from the scratchpad.
Task 8: complete (commits ed69856..086ee88; Step 6's 24 h and 7 d readings pending, later tasks do not wait)
