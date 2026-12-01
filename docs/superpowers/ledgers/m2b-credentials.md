# SDD ledger — plan: docs/superpowers/plans/2026-11-30-m2b-credentials.md

Spec: docs/superpowers/specs/2026-11-30-droidless-design.md (reachable).
Workspace: main checkout, branch m2/credentials (from m2/secrets 889b6b2; stacked per program ruling).
Local CI substitute: just check; cross clippy windows-msvc + linux-gnu; Docker colima rust:1.100-slim --init (seccomp=unconfined, CI=1 for keyring).

## Pre-flight scan
Table: preflight.md (99 rows: 76 pair rows, 23 self rows; 19 conflicts F1–F19, defects D1–D4, spot-check S1, owner-blocked E1–E15).
Ruling: adopt every proposed ruling in preflight.md "Proposed rulings" (F1–F19, D1–D4, S1, minor rows, rate limit), applied to the plan text before Task 0 so each brief carries them — cost: as listed per ruling in preflight.md.
Ruling (F2): checks that build ring run Linux clippy and tests in Docker (native); the Windows build of droidless-http, -google-auth, -cloud and -cli is deferred to the owner's first push and listed as not checked; no MSVC SDK or clang-cl install (needs Microsoft's licence → owner) — cost: a Windows-only build error surfaces at the first push.
Ruling (E6–E15): owner-only steps (remote, PR, Play Console invite, real Keychain, real Cloud project, Google endpoints, GitHub WIF, xss-lock) go to the end-of-program owner list; code is built against fakes — cost: no real-endpoint evidence until acceptance.
Plan amended with the pre-flight rulings: 3e71f32.
Ruling: Task 11's invalid_grant fix text drops its second " — " like F15 (golden rule 8) — carried in Task 11's dispatch — cost: wording only.
Task 0: dispatched (BASE 3e71f32, sonnet).
Task 0: DONE_WITH_CONCERNS 6847f4a (spike: macOS + linux/arm64 ran; linux/amd64 not checked — gcc segfaults under emulation; Windows not checked).
Ruling: cargo's unused-workspace-dependency and unmatched profile-package warnings for rsa/ureq/url, and deny's license-not-encountered for ISC/CDLA, are accepted until Tasks 5–11 use the crates (M1 Ruling 4 precedent); the gate must be warning-free at M2b's end — cost: noisy gate for a few tasks.
Task 0: carry to Tasks 5/6/11: rsa 0.10 key type is rsa::PrivateKey (RsaPrivateKey deprecated); SysRng is TryCryptoRng → try_sign_with_rng; a crate using SysRng adds getrandom feature sys_rng; ureq 3.5.2 reads HTTPS_PROXY by default, .proxy(None) disables it; API names in task-0-report.md.
Task 0: review spec ✅ quality approved; controller checked spikes/ is gone and the tree clean. Task 0: complete (commits 3e71f32..6847f4a, review clean)
Task 1: dispatched (BASE 6847f4a, sonnet).
Task 1: DONE_WITH_CONCERNS aa7aff6 (variant fixture green before the change; no tree hits). Carry to Task 3: droidless-agent a_connection_is_closed_at_once_when_32_are_already_open failed once under a full parallel run (flaky under load) — make it deterministic.
Task 1: review spec ✅ quality approved, 1 Important: the variant branch has no fixture that fails without it (rule 1). Cannot-verify resolved: just lanekeep is clean on the tree, so no fs-seam caller is flagged by the name bans.
Task 1: Ruling: fix round 1 adds a fixture-config restriction a variant path would hit (red without the branch) plus a bad called-path fixture; fold minors: fixtures for "# in a raw string, '"', a lifetime before a string; Option<scalar|Duration|Path|PathBuf> skipped by secret-fields — cost: none.
Task 1: minor (deferred): nested block comments; \u{..} char escapes; .expect can't count reports; HashMap<(A,B),Secret> false positive; method bans match any receiver.
Task 1: fix round 1/5 (1 Important + 2 folded minors addressed, 0 open; commits aa7aff6..40537eb).
Task 1: minor (deferred): Option<Duration> fixture uses a non-secret name; fixture-config lists differ (test-only entries; nothing checks them).
Task 1: complete (commits 6847f4a..40537eb, review clean after 1 round)
Task 2: dispatched (BASE 40537eb, sonnet).
Task 2: DONE_WITH_CONCERNS 129194c (an existing rescue test's full-text assertion updated; can_be_synced tests unix-only).
Task 2: review spec ✅ quality approved, 0 Critical/Important.
Task 2: carry to Task 20: when a rescue write fails only at the directory sync, the file exists — store_or_rescue should name the path instead of "lost". minor (deferred): no test forces a dir-sync failure inside write_atomic/write_new_private.
Task 2: complete (commits 40537eb..129194c, review clean)
Task 3: dispatched (BASE 129194c, sonnet). Carry: deflake a_connection_is_closed_at_once_when_32_are_already_open.
Task 3: DONE_WITH_CONCERNS 5395586, e9f7f62 (deflake: 800 concurrent runs green). Ruling: accept red-shown-after for the agent state/wire/endpoint tests (bugs reintroduced, 6/7 failed; the 7th's red was the old signature) — the tests demonstrably pin the behaviour — cost: none. Ruling: accept #[expect(clippy::too_many_arguments, reason)] on start_lease (the brief's interface) — cost: one lint exception; a seams struct can replace it later.
Task 3: minor (deferred): client put_is_a_config_error_when_the_agent_holds_another_key_for_the_store flagged LEAK once in 40 runs.
Task 3: review spec ✅, 1 Important: server_test.rs:673-685 the deflaked 32-connection test passes on any error, including the 5 s read timeout — an agent that stops accepting at 32 would pass. Ruling: fix round 1 asserts EOF/reset (or an answer well under the read timeout) — cost: none.
Task 3: minor (deferred): server.rs:385 builds a list to test emptiness; no test of an exited session leader.
Task 3: fix round 1/5 (1 Important addressed, 0 open; commits e9f7f62..9933643).
Task 3: complete (commits 129194c..9933643, review clean after 1 round)
Task 4: dispatched (BASE 9933643, sonnet).
Task 4: DONE_WITH_CONCERNS a116152 (passwd dry-run test green first: the test cache held nothing — check_passphrase unit test covers M9; dropped secrets' unused droidless-sys dep; launch.rs M8 lines left — not in the brief).
Task 4: review spec ✅ quality approved, 0 Critical/Important (launch.rs already takes clock/user_id from its caller).
Task 4: minor (deferred): server.rs:59 droidless_sys::user_id() at a composition root; list --store under DROIDLESS_NO_SECRET_STORE untested; CLI passwd dry-run test can't see M9; check_passphrase doesn't record a wrong passphrase; a "leaky" nextest flag in droidless-cli.
Task 4: complete (commits bad27f0..a116152, review clean)
Task 5: dispatched (BASE 6c8d2ee, sonnet).
Task 5: DONE_WITH_CONCERNS a4ede46 (manual Debug on Body/Request/Url; two usage errors verbatim without fix; Stage::Account for empty-script and json failures; test-endpoint tests macOS only).
Task 5: review spec ✅, 1 Important: no droidless-http error carries a fix (rule 8), including the plan-mandated api_url usage errors.
Task 5: Ruling: rule 8 binds over the plan text — every error gets a fix, the brief's cause strings kept; fold minors: Url::parse errors never echo userinfo; Url/Request Debug shows query names only; empty script = Stage::Run; a failing sink in stream = Refused, with a test; missing // Act sections; Docker run with --all-features — cost: wording.
Task 5: minor (deferred): http://127.0.0.1:80 refused with a misleading cause.
Task 5: fix round 1/5 (1 Important + 5 folded minors addressed, 0 open; commits a4ede46..144c109).
Task 5: complete (commits 6c8d2ee..144c109, review clean after 1 round)
Task 6: dispatched (BASE fbe7129, sonnet). Windows build of ring checked by draft PR #3's CI.
Task 6: DONE_WITH_CONCERNS 5079118 (linux-gnu cross clippy can't build ring → Docker covers Linux; loopback tests written after the server; LoopbackServer::start -> io::Result; Authorization-set refusal Stage::Run).
Task 6: review spec ❌, 1 Important: nothing proves .proxy(None) — dropping it passes every test while ureq would send bearers to HTTPS_PROXY.
Task 6: Ruling: fix round 1: a test re-runs the test binary with HTTP_PROXY/HTTPS_PROXY/ALL_PROXY pointing at a second LoopbackServer and asserts the request reaches the target and the proxy gets nothing; fold minor: loopback write timeout; "nothing listens" uses the drop-a-server endpoint — cost: none.
Task 6: minor (deferred): transport timeouts are constants, not config.
Task 6: fix round 1/5 (1 Important + 1 folded minor addressed, 0 open; commits 5079118..3c6feda).
Task 6: minor (deferred): dropped-server port can be reused under parallel tests; the proxy child test has no explicit Command timeout.
Task 6: complete (commits fbe7129..3c6feda, review clean after 1 round)
Task 7: dispatched (BASE 3c6feda, sonnet).
Task 7: DONE_WITH_CONCERNS c034665 (machete scans fixture manifests → ignored=[ureq] metadata; extra .expect; import fixture green before the rule).
Task 7: review spec ✅, 1 Important: http-confined misses the dotted form `ureq.workspace = true`. Ruling: fix round 1 matches `name.` and `name =`, with a bad fixture; fold minors: machete scoped to `crates` (justfile + ci.yml) instead of fixture metadata; bad fixtures for rustls, a std::net import and the three call entries — cost: none.
Task 7: fix round 1/5 (1 Important + 2 folded minors addressed, 0 open; commits c034665..df24417).
Task 7: minor (deferred): no bad fixture for webpki-roots / rustls-pki-types.
Task 7: complete (commits ae3ecd8..df24417, review clean after 1 round)
Task 8: dispatched (BASE 8e81fdd, sonnet).
Task 8: implementer DONE_WITH_CONCERNS (1226a3c); concerns are scope choices left to review. Reviewer dispatched (sonnet).
Task 8: review round 0: spec ✅ with 2 Important (header values traced by denylist; token answer body traced), 5 Minor.
Ruling: the token endpoint's answer may be traced with its secret fields redacted, as the brief's test requires — "never quoted" binds errors and messages (Task 11), and a redacted trace is not a quote — an unknown secret-bearing key in a token answer would reach --verbose.
Ruling: Minor 1 (a purchase token in the URL path, `…/tokens/{token}`) joins the fix round — Review Focus 2 names purchase tokens and the fix is a few lines — a little extra scope.
Task 8: fix round 1 dispatched (resume implementer, sonnet): header values by allowlist, path segment after `tokens` redacted.
Task 8: minor (deferred): two impl blocks and spelled-out Result; sync test parses the rule by string search; coverage gaps (other secret query names, plural keys in responses, Failure::Refused); traced() 4-tuple.
Task 8: fix round 1 re-review: both fixed, no new findings.
Ruling: the transport's errors name `request.url.path()`, so a purchase token in a path reaches errors and the `< failed:` trace line — carried to Task 10 (errors name the request), whose dispatch must use the tracer's `shown_path` for any path in an error — a purchase token in an error until then.
Task 8: complete (commits 1226a3c..269ce18, review clean after 1 round)
Task 9: dispatched (BASE 6d78b8b, sonnet).
Carry-over to Task 22: put the Credential Manager's 64 KiB value limit into the design spec (program-log ruling).
Rebase: after #2 merged, `m2/credentials` was rebased onto `main` (`git rebase --onto origin/main 889b6b2`), with no conflicts and `just check` green. Hashes above this line are from before the rebase; they live on the local branch `backup/m2-credentials-pre-rebase`. Find the same commit after the rebase by its subject in `git log`. Task 9's commit e92fedb is now 197a1fb.
Task 9: implementer DONE (e92fedb → 197a1fb). Reviewer dispatched (sonnet) on review-5c4d31f..e92fedb.diff.
Task 9: review round 0: spec ✅, quality approved, 0 Critical/Important, 6 Minor.
Task 9: minor (deferred): Attempt shape rebuilt to unpack; two impl blocks; "unchanged" test compares Debug; `use` inside Arrange; untested: Network 5-attempt cap, Retry-After overflow and 0, stream failure after a write; `.unwrap()` in a test helper.
Task 9: complete (commits 197a1fb..197a1fb after rebase, review clean)
Ruling: Task 10's fixes for 409 and 429 hold " — " against rule 8; they become `it changed meanwhile; run the command again` and `Google's quota is used up; wait, then run it again` — the rule and error_test bind over the plan — none.
Ruling: Task 10's paging error has no fix; it gets `run it again, and report it if it happens again` — rule 8 needs one — wording only.
Task 10: dispatched (BASE 45dd30f, sonnet), with the path-token carry-over: `shown_path` used for every path in an error, including ureq_transport.rs.
Task 10: implementer DONE_WITH_CONCERNS (f4dac2e): added a generic fix for other statuses. Reviewer dispatched (sonnet).
Rebase fallout: the Windows-only test from #2 (0dbcbfe) still called `places_pinned`, which Task 3 renamed to `places_with`; renamed in the test (controller, one word; Windows cross clippy cannot build ring, so GitHub CI checks it). PR #3 title shortened to 65 characters for `committed`.
Task 10: review round 0: spec ✅, quality approved, 0 Critical/Important, 6 Minor, 2 ⚠️.
Task 10: ⚠️ resolved: `Response::json` fails as Stage::Account (message.rs:262), and the `url` crate lowercases domain hosts, so both assumptions hold. Whether the token endpoint's answers ever reach `api_error` is carried to Task 11: its dispatch must say token-endpoint failures never use `api_error` and never quote the body.
Task 10: minor (deferred): no test for the fallback fix (400) or for the 403 API-host fix naming a permission; the paging-limit test uses `contains`.
Carry-over to Task 19 (`api`): Google's `error.message` is quoted as it is and could echo a purchase token, and `Url`'s Debug prints the path unredacted; run both through `shown_path` or redaction there.
Task 10: complete (commits 864dcab..f4dac2e, review clean)
Task 11: dispatched (BASE 7b65222, sonnet).
Task 11: implementer DONE (2a81a1f). Reviewer dispatched (opus: crypto and a new crate).
Task 11: review round 0: spec ✅, 1 Important (a huge `expires_in` panics in `now + Duration`), 8 Minor.
Ruling: Minor "the key-size check counts whole bytes, so a 2041–2047-bit key passes" joins fix round 1 — the brief says at least 2048 bits — a few lines.
Task 11: fix round 1 dispatched (resume implementer, sonnet).
Task 11: minor (deferred): 1024-bit test does not show which check refused; Debug test checks a constant part of the key; a muddled test comment; two untested paths; an inaccurate fallback message; testkit key helpers turn a failure into empty strings.
Carry-over to Tasks 12 and 13: the testkit ↔ google-auth dev cycle; do not add a fake TokenSource to testkit without rethinking it (keep fakes in google-auth's own `testing` module).
Task 11: fix round 1 re-review: both fixed, no new findings.
Task 11: complete (commits 2a81a1f..bc5f405, review clean after 1 round)
Task 12: dispatched (BASE bc5f405, sonnet).
Task 12: implementer DONE_WITH_CONCERNS (1501061): audiences confirmed against google-github-actions/auth source and Google's page; three additions beyond the brief. Reviewer dispatched (opus).
Task 12: review round 0: spec ✅, quality approved, 0 Critical/Important, 9 Minor.
Ruling: Minors 1, 3, 5, 6, 7 and 8 join one fix round — each is a few lines on a security boundary or a wrong fix text a user would read — one extra round.
Ruling: Minor 2: `ACTIONS_ID_TOKEN_REQUEST_URL` is trusted without a host check, because GitHub's runner sets it, GHES runners use other hosts, and whoever sets it can read the request token anyway. Write that down in a code comment — a hostile runner environment could send GitHub's request token elsewhere, but it already has the token.
Carry-over to the final review: JSON-carried tokens pass through `serde_json::Value` (an unwiped String copy) in Tasks 11 and 12; decide once for the crate.
Task 12: fix round 1 dispatched (resume implementer, sonnet).
Task 12: fix round 1 re-review: all seven fixed, no new Critical/Important.
Task 12: minor (deferred): Minors 4 and 9 of the review; from the re-review: an empty-token test asserts `sent() <= 1`; the impersonation origin string is untested; `impersonate` names the file origin in GitHub mode; the URL fix wording for the runner variable.
Task 12: complete (commits 1501061..042186b, review clean after 1 round)
Task 13: dispatched (BASE 042186b, sonnet).
Task 13: implementer DONE_WITH_CONCERNS (4b1c2b5). Reviewer dispatched (sonnet).
Task 13: review round 0: spec ✅, quality approved, 0 Critical/Important, 8 Minor.
Task 13: minor (deferred): a 5xx refresh says "log in again"; no test of the service_account/external_account dispatch; empty credential strings accepted.
Carry-over to Task 14: when a credential file's parse fails, the error must name the file's path (Task 13's service_account/external_account files and Task 11/12 parsers do not).
Task 13: complete (commits 3f15999..4b1c2b5, review clean)
Task 14: dispatched (BASE 4b1c2b5, opus: multi-crate integration).
Task 14: implementer DONE_WITH_CONCERNS (3007232): added `Error::fix()` to core; `api`, `cloud_login`, `require_developer` carry `expect(dead_code)` until Tasks 17–21 call them (carry-over: remove it there); context.rs ~780 lines. Reviewer dispatched (opus).
Task 14: review round 0: spec ✅, quality approved, 0 Critical/Important, 8 Minor, 1 ⚠️.
Task 14: ⚠️ resolved: Task 8's `nothing_secret_is_traced_when_a_token_is_requested_and_answered` covers a token request and answer end to end under the tracer.
Task 14: minor (deferred): GITHUB_HOST_SUFFIX declared twice (the trailing-dot case is moot: droidless's `Url::parse` refuses trailing-dot hosts); client_test gaps (token, 401, token, 200; quota header on a retry); two tests merge Arrange/Act; the no-credential error omits `--developer`; one report line inaccurate.
Carry-over to M4/M5 (uploads): `ApiClient::send` clones the request, so a bundle body is copied on every call; send by reference and swap only the bearer on a 401 before uploads use it.
Carry-over to Task 17: context_test's `credential_*`, `api` and `cloud_login_*` tests build a real UreqTransport; give them a ScriptedTransport seam so a stray send fails closed.
Carry-over to the final review: split context.rs (754 lines) into a `context/api.rs` unit.
Task 14: complete (commits ba64717..3007232, review clean)
Ruling: Task 15's organisation-policy fix holds a second " — "; it becomes `your organisation forbids keys; use --github <owner/repo> for workload identity instead` — rule 8 — wording only.
Ruling: Task 15's failed-operation error `[account] <subject>: <error.message>` has no fix; it gets `check it in the Google Cloud console, then run the command again` — rule 8 — wording only.
Task 15: dispatched (BASE b1932a6, sonnet).
Task 15: implementer DONE_WITH_CONCERNS (7cd250c). Reviewer dispatched (opus).
Task 15: review round 0: spec ❌ (delete_key and apply build URLs from unchecked IDs), 3 Important, 7 Minor.
Ruling (I2): the organisation-policy fix applies only when the error body (message or details, searched as text) names `disableServiceAccountKeyCreation`; any other refusal of the key, FAILED_PRECONDITION included (the 10-key limit), is the plain `api_error` — the brief's FAILED_PRECONDITION trigger is wrong for the 10-key limit — an org-policy refusal worded without the constraint name gets the generic fix.
Ruling (I3): a 403 on the project read in `plan` means "not visible to you": plan `create` (and skip the reads after it, as for a new project); a 409 on the project create becomes `[account] the project ID <id> is taken, or you cannot see it — choose another with --project` — Resource Manager answers 403 for a project that does not exist; checked against the live API in the acceptance run (Task 22) — a project you can see but not read is planned as create and fails at the 409 with that message.
Ruling: Minors 2 (the decoded key outside a Secret: a binding constraint), 4 (by_hand URLs from unchecked IDs), 5 (409 on the account create means it exists: treat as done) and 6 (operation names checked to start `operations/` with no `?`, `#` or `..`) join fix round 1 — URL safety and a binding rule — one round.
Task 15: minor (deferred): the 404 retry fires after any change, not only the first use; `apply` reads display text (subjects and details) as instructions; the unused-dependency warning until Task 17.
Task 15: fix round 1 dispatched (resume implementer, sonnet).
Task 15: fix round 1 re-review: all seven fixed, no new Critical/Important; new Minor (deferred): `apply` does not check `plan.project == request.project`.
Carry-over to Task 17: `by_hand` now returns `Result<Plan>`.
Carry-over to Task 22: confirm in the acceptance run that Resource Manager answers 403 for a project that does not exist (Task 15 I3 ruling).
Task 15: complete (commits 7cd250c..3394c15, review clean after 1 round)
Task 16: dispatched (BASE 2bb076c, sonnet).
Task 16: implementer DONE_WITH_CONCERNS (c011911): test renamed under lanekeep's 90-character cap; `followable` widened to `projects/…/operations/…`; project number in the project step's details. Reviewer dispatched (opus).
Task 16: review round 0: spec ✅, 1 Important (an existing provider is trusted on its condition alone: issuer, mapping, state and disabled unchecked; the pool's state too), 8 Minor.
Ruling: Minors 1 (empty "serves" text), 3 (`%2e%2e` in operation names: refuse `%`), 4 (getIamPolicy asks for version 3 and keeps it) and 5 (a non-array `bindings` is an `[account]` error, not a silent no-op) join fix round 1 — each a few lines on the trust path — one round.
Ruling: Minor 6 (the trust follows the repository's name, so a re-registered repository or another provider in the pool inherits it; Google's guidance adds `repository_owner_id`/`repository_id`) is a spec-level change: carried to the final review and documented as a known limit in Task 22's docs/cloud.md — the plan fixes the condition text — a renamed or re-created repository named the same inherits the grant until then.
Task 16: minor (deferred): the project number travels in the step's details; `apply` with a bad repository untested; the unused-dependency warning until Task 17.
Task 16: fix round 1 dispatched (resume implementer, sonnet).
Task 16: fix round 1 re-review: all five fixed, no new Critical/Important; new Minor (deferred): `gone` calls any non-ACTIVE state "deleted".
Task 16: complete (commits c011911..a3a6482, review clean after 1 round)
Ruling: Task 17's stub error `[usage] <path> is not built yet` gets the fix `this build does not have it yet` — rule 8 — wording only; the stubs go in Tasks 18–21.
Task 17: dispatched (BASE cb1aabc, sonnet), with the Task 14 carry-over (context tests on a ScriptedTransport seam).
Task 17: implementer DONE (0b5f523). Reviewer dispatched (sonnet).
Task 17: review round 0: spec ✅, quality approved, 0 Critical/Important, 6 Minor, 1 ⚠️ (the args' fields are checked by Tasks 18–20, which own them).
Task 17: minor (deferred): `developer:` with an empty value or a tab before the comment loses the comment; `\"` escapes ignored; an LF line appended to a CRLF file; the "nested key" test is invalid YAML; the import/create/revoke stubs untested; `--dry-run` previews a change the file may refuse (carried to the final review).
Task 17: complete (commits cb1aabc..0b5f523, review clean)
Task 18: dispatched (BASE f39f35b, sonnet).
Task 18: implementer DONE_WITH_CONCERNS (e3664f9): a local `in_file` helper names --file in parse errors. Reviewer dispatched (sonnet).
Task 18: review round 0: spec ✅, 2 Important, 8 Minor, 2 ⚠️.
Task 18: ⚠️ resolved: registry.rs:30–31 keeps import MayAsk and list Never; what the parsers quote is Task 11's brief (a foreign token endpoint's host on purpose).
Ruling (I1): the carry-over "quotes nothing else of the file" was too strict; Task 11's brief names a foreign token endpoint's host on purpose, and a host is not secret. The rule is "nothing secret of the file, and the file's path" — the test stands — none.
Ruling: the declined-replace Minor (`verified: true` and the new file's `clientEmail` reported though nothing was stored) joins fix round 1 for I2 — a JSON reader would trust a lie — a few lines.
Task 18: minor (deferred): `in_file` duplicates Task 14's private `named`; the transport is built under --no-verify and --dry-run; no test asserts the requested scope.
Carry-over to Task 22: docs note the null clientEmail/keyId/projectId of an imported external_account file.
Task 18: fix round 1 dispatched (resume implementer, sonnet).
Task 18: fix round 1 re-review: all three fixed, no new Critical/Important.
Task 18: complete (commits e3664f9..687faa3, review clean after 1 round)
Task 19: dispatched (BASE 885dff1, sonnet), with the Task 10 carry-over (error.message and Url Debug go through shown_path).
Task 19: implementer DONE_WITH_CONCERNS (943d794): the brief's tests/cli.rs body adapted to lanekeep (assert_cmd::Command, Env::from_process); the trace redacts a token echoed in the response body; shown_path/shown_url made pub. Reviewer dispatched (opus).
Task 19: review round 0: spec ❌ (a binary 2xx answer is written lossily; a `tokens/{token}:verb` path leaves the bare token echoable), 2 Important, 5 Minor.
Task 19: fix round 1 dispatched (resume implementer, sonnet): raw bytes through `Ui`; hide the part before the first `:` of the segment after `tokens`.
Task 19: fix round 1 re-review: both fixed, no new Critical/Important; new Minor (deferred): a percent-encoded `%3A` in the token segment is not split (Google uses a literal `:`).
Task 19: minor (deferred): the 5 Minors of task-19-review.md (the declined-DELETE test asserts no output, among them).
Task 19: complete (commits 943d794..c11c150, review clean after 1 round)
Task 20: dispatched (BASE 5d775a8, opus), with the Task 2 carry-over (rescue names the path at a dir-sync failure) and Task 15's `by_hand -> Result`.
Task 20: implementer DONE_WITH_CONCERNS (516c2d8): rescue names the path at a dir-sync failure (rescue.rs); revoke with no projectId is refused by delete_key's email check. Reviewer dispatched (opus).
Task 20: review round 0: spec ✅ (⚠️ the brief's `-` project cannot pass Task 15's email check), 1 Important, 5 Minor.
Ruling: an entry with no `projectId` takes the project from its email's host (`<id>@<project>.iam.gserviceaccount.com`), not `-`; `delete_key`'s ID-check errors met from a stored entry are restaged to `[account]` — the brief's `-` contradicts Task 15's URL safety, and a stored entry is not the user's argument — an entry whose email is not a service account's email stays unrevocable, with an `[account]` error naming it.
Task 20: fix round 1 dispatched (resume implementer, opus).
Task 20: fix round 1 re-review: fixed, no new Critical/Important; Minors (deferred): the no-login console link uses the unvalidated email project (display only); the removal fix omits `--store`; plus the 5 Minors of task-20-review.md.
Task 20: complete (commits 516c2d8..c15ce18, review clean after 1 round)
Task 21: dispatched (BASE e2300f1, sonnet).
Task 21: implementer DONE_WITH_CONCERNS (30aa927): "several" entries gives credential null with a human line naming them; the last stub helper removed. Reviewer dispatched (sonnet).
Task 21: review round 0: spec ✅, quality approved, 0 Critical/Important, 7 Minor, 1 ⚠️.
Task 21: ⚠️ resolved: `account_store()` wraps the store in `AccountStore`, whose every method restages Config → Account (Task 14's review), so `status`/`list` errors are `[account]`.
Task 21: minor (deferred; "several" carried to the final review): `credential: null` for "several" entries cannot be told from "none", and exits 0 where the Resolver would fail.
Task 21: complete (commits e2300f1..30aa927, review clean)
Ruling: Task 22's "the owner opens and merges the pull request once a remote exists" is superseded by the owner's instruction (each milestone a PR, squash-merged once ci and title pass): the controller makes #3 ready and merges it after the final review — program.md — none.
Ruling: Task 22's step 8 "until the first push, the Windows build of the ring crates is not checked" is now checked by GitHub's Windows runner on #3; the docs say so — CI exists — none.
Task 22: dispatched (BASE 18eec4e, sonnet), with the carry-overs: the 64 KiB limit into the spec; external_account nulls; the federation trust-by-name limit; the 403-for-a-missing-project note for the acceptance run.
Task 22: implementer DONE_WITH_CONCERNS (af5e316): docs from the code as built; found the 409 fix naming `--project` (the global directory option) instead of `--project-id`.
Controller fix: `--project` → `--project-id` in apply.rs's 409 fix, red then green (one word; droidless-cloud 44/44).
Carry-over to the final review: a `revoke` of an entry made with `secrets import` (no keyId) only removes it and leaves the key at Google; the Play permission names in docs/cloud.md are unverified (the acceptance run checks them).
Task 22: reviewer dispatched (sonnet).
Task 22: review round 0: spec ✅, 1 Important (the key workflow snippet uses `runner.temp` in job-level env, which GitHub rejects), 8 Minor (doc inaccuracies against the code).
Ruling: all 8 Minors join fix round 1 — each is a doc sentence that disagrees with the code, and docs are this task's whole deliverable — one round.
Task 22: fix round 1 dispatched (resume implementer, sonnet).
Task 22: fix round 1 re-review: the Important and Minors 1–7 fixed; Minor 8 (the origin prefix) still wrong. Controller fix: the example now shows `<path> (named by DROIDLESS_SERVICE_ACCOUNT_FILE): …` and lists each origin as select.rs:151 and auth.rs:204 build it (docs only).
Task 22: complete (commits af5e316..HEAD, review clean after 1 round and a controller doc fix)
Final review: dispatched (opus) on 27fddf8..c1b56ae; report to ledgers/m2b-credentials-final-review.md.
Final review: Ready with fixes — 0 Critical, 1 Important (I1: a `secrets import` entry is removed, not revoked), 11 Minor, 2 decisions ([report](m2b-credentials-final-review.md)).
Ruling: the fix wave is the review's "Fix now" list (I1; M1, M2, M3, M5, M7, M11), one opus fixer — each is a contract or a text a user acts on, cheaper before release — one wave.
Ruling (I1): `revoke` of an entry without `keyId` that is not `type: external_account` reads the secret (`revoke` is already MayAsk), parses it with `ServiceAccountKey::parse` and revokes as usual — the user asked to revoke, and a passphrase prompt is cheaper than a refusal they must work around by hand — a vault user meets one passphrase prompt on such a revoke.
Ruling (D1): tokens passing through `serde_json::Value` are accepted and `docs/security.md` says wiping is best-effort — the same bytes sit in the response and TLS buffers, and access tokens last an hour — a readable access token in freed heap for an hour, for an attacker who already reads droidless's memory.
Ruling (D2): pinning the GitHub trust to `repository_id` is the owner's decision, added to program.md's "Waiting on the owner" to settle before M10 — it needs a new option or a new allowed host — a recreated repository of the same name inherits the trust until then (documented).
Ruling: the review's routing stands: M4, M6, M8, the Task 19 Minor 3, Task 13/14's texts and the flaky tests go to M3; M8 (manual WIF checklist steps) to M3 or M6; `ApiClient::send` cloning to M4/M5; `apply` display text to M6; `developer use` edge cases to M7 — the reviewer read the code for each — a routed item may be found already moot.
Ruling: "Declined to judge" accepted as the reviewer set it out; the `repository` claim's case joins the M2 acceptance run's federation line — none is a defect the code can settle offline — a CI-time STS refusal for a user who types other capitals.
Final review fix wave: one opus fixer, DONE_WITH_CONCERNS (24d3705..f624426, just check 872 passed; Linux cli/core/google-auth green in Docker). Scoped re-review dispatched (opus).
Final re-review: all 8 findings fixed, no new Critical/Important; 4 new Minors ([report](m2b-credentials-final-rereview.md)).
Ruling: N1 (security.md said errors never quote a query) is fixed by the controller in one clause; N2–N4 are parked and routed to M3 with M6 (the refused-URL query) — docs must not promise what the code does not do; the rest are edge texts — none.
Final review: complete. M2b ready to merge.
