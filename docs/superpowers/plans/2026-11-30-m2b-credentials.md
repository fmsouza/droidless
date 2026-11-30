# droidless Milestone 2b (Credentials) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** droidless turns a service-account key, a workload identity or a person's Google Cloud
login into access tokens, sets up the Cloud side of a Play account, and has `auth service-account *`,
`auth status`, `developer use`, `cloud bootstrap` and `api`, with no real Google account in any test.

**Architecture:** `droidless-http` owns every HTTP call behind a `Transport` trait: a `ureq`
transport that never follows a redirect and talks only to listed hosts, wrapped by a redacting
tracer and a retry layer. `droidless-google-auth` has one `TokenSource` trait with three sources
and an `ApiClient` that adds the token. `droidless-cloud` plans and applies the bootstrap. Tests
use a scripted transport and, for the binary, a loopback server.

**Tech Stack:** `ureq` 3.5 with rustls (ring provider, `webpki-roots`), `url` 2, RustCrypto `rsa`
0.10 with `sha2` for RS256, `base64`, `serde_json`.

**Spec:** `docs/superpowers/specs/2026-11-30-droidless-design.md` ("Credentials and secrets",
"Commands", "Output, errors, exit codes"). Roadmap: `docs/superpowers/plans/2026-11-30-roadmap.md`
(Milestone 2). This plan builds on `2026-11-30-m2a-secrets.md` ("plan 2a"), merged first: it uses
its `SecretStore`, `Resolver`, `store_or_rescue`, `Context`, `Seams`, `Settings`, `Io`, `Messages`,
`REGISTRY`, `DryRun`, `droidless_core::fs`, `Clock::monotonic` and `UserConfig`. Branch
`feat/credentials`, cut from `main`.

## Decisions

| Question | Decision | Why |
|---|---|---|
| TLS provider | `ureq = { version = "3.5", default-features = false, features = ["rustls", "gzip"] }`: rustls 0.23 with **ring** and `webpki-roots`. | It is what ureq's own `rustls` feature wires. `aws-lc-rs` needs CMake and NASM on the musl and Windows builds; `rustls-rustcrypto` is `0.1.0-pre.0`. droidless code never imports ring. |
| RS256 | A hand-built JWT signed with RustCrypto `rsa` 0.10 (`pkcs1v15`, `sha2`), through the randomized signer, which blinds the private-key operation. Not `jsonwebtoken`. | Twenty lines against a larger, MIT-only crate. The advisory database lists `rsa >= 0.10.0` as patched for RUSTSEC-2023-0071 (read on 2026-11-30); Task 0 proves it with `cargo deny check`. Milestone 7 needs `rsa` for upload keys anyway. |
| The hosts `api` accepts | Exactly four, each with its scope: `androidpublisher.googleapis.com` (`…/auth/androidpublisher`); `www.googleapis.com` for paths under `/androidpublisher/` and `/upload/androidpublisher/` (same scope); `playdeveloperreporting.googleapis.com` (`…/auth/playdeveloperreporting`); `storage.googleapis.com` (`…/auth/devstorage.read_only`). `https`, port 443, no user part. A path starting `/androidpublisher/` with no host means the first. | `api` signs with the service account, which has no Cloud role; the bootstrap uses a person's token. |
| The hosts droidless talks to at all | Those four, plus `oauth2.googleapis.com`, `sts.googleapis.com`, `iamcredentials.googleapis.com`, `iam.googleapis.com`, `cloudresourcemanager.googleapis.com`, `serviceusage.googleapis.com`, and for GitHub's identity token any host ending in `.actions.githubusercontent.com` (GitHub Enterprise Server is not supported). The transport refuses any other host before it connects, and a Google bearer never goes to the GitHub host. | A key file, a federation file or a redirect must not send a token elsewhere. |
| URL parsing | The `url` crate. | Host checks decide where a token goes. |
| Which stage an HTTP failure has **(builder's call)** | `Stage::Account`, exit 20, for everything between droidless and Google: a refusal by Google, a network failure, a host droidless refuses, a redirect. | The spec gives exit 2 to "`run` usage error, or a missing or stale SDK pack"; a script should see one number for "the account call did not work". |
| Back-off | 1, 2, 4, 8 seconds, no jitter, at most 5 attempts; `Retry-After` wins, capped at 60 s. Only network failures and the listed statuses are retried, never a refusal by droidless itself. | One process, not a fleet; a fixed schedule is testable. |
| Rate limit | None on the client in this milestone: honouring 429 and `Retry-After` is all of it. Milestone 3 adds a limiter in `droidless-http` if uploads or paging need one. | The spec's crate table names it; nothing here sends bursts. |
| `cloud bootstrap` and `auth service-account create` | One function. `cloud bootstrap` makes a key only when the store has no service account for that developer and `--github` is absent; `auth service-account create` always makes a new key. | The spec: "`create` runs the Cloud bootstrap". |
| The Play invitation | A step with `web: true`, `checked: false` and a checklist, in `droidless-cloud` for now; milestone 6 moves the Console URL into `droidless-console`. | No session before milestone 6. |
| `docs/get-started.md` | Not written here; the roadmap puts the full user docs in milestone 10. `docs/cloud.md` has the by-hand path. | |

**Rulings of the owner** (2026-11-30; the numbers are plan 2a's):

3. **Ruling:** `developer use` edits or appends only the top-level `developer:` line of
   `config.yml`; when it cannot (the key sits in a flow mapping, or appears twice) it fails with
   the line to add by hand. **Why:** droidless must not drop a person's comments, and milestone
   7's `setup --sdk` needs the same answer. **Cost if wrong:** a hand edit in a rare file shape.
5. **Ruling:** `DROIDLESS_TEST_ENDPOINT` exists only behind the cargo feature `test-endpoint` of
   `droidless-http` and `droidless-cli`, off by default; tests and CI build with `--all-features`.
   Milestone 10 checks that the released binary does not contain the string. **Why:** the
   variable would send the signed assertion and every token in clear to a local port any user can
   listen on. **Cost if wrong:** a release built with `--all-features` by mistake; the milestone
   10 check exists to catch it.
6. **Ruling:** a store failure is `[account]`, exit 20, from `auth *`, `cloud bootstrap` and
   `api`; `[config]`, exit 10, from `secrets *`, `unlock`, `lock`, `session`; `[input]`, exit 23,
   stays 23 everywhere. **Why:** xless does this. **Cost if wrong:** a script that tells them apart by number.

## Global Constraints

- The Global Constraints of plan 2a hold, with its section "How every task runs" (tests first and
  failing; implement; the tests named pass with clippy clean; commit; a **CI** task ends with a
  push and four green `test` legs).
- HTTP only through `droidless-http`: `ureq`, `rustls` and sockets appear in no other crate (Task 3).
  TLS with rustls only. The transport never follows a redirect.
- A token, a key, an assertion, a refresh token or a client secret is a `Secret`, never in an
  error, a trace, `--json` or `--verbose` output. The body of a token endpoint's answer is never quoted.
- Account failures are `Stage::Account` (exit 20) and name the request, Google's status and
  reason, and a fix for 401, 403, 404, 409 and 429. A bad credential file is `Stage::Config` (exit 10).
- `Transport` and `TokenSource` have `std::fmt::Debug` as a supertrait.
- No test talks to Google or to anything but `127.0.0.1`. No real key, token or recorded traffic
  is committed; test keys are generated when the tests run. CI uses no Google secret.
- Every new command: an entry in `REGISTRY`, `--dry-run` if it changes stored or remote state, a
  confirmation if it destroys something, a docs page with examples, the JSON shape and exit codes.

## Review Focus

1. **Google, or something on the path, answers with a redirect:** not followed, not retried, no
   token sent to the new place; the error names the host it pointed at. Tasks 2 and 5.
2. **A secret in a trace or an error:** `--verbose` on a token request, a purchase token in an
   `api` answer, a token endpoint that echoes the assertion in a 400. Tasks 4 and 7.
3. **`api` is given a URL that only looks like Google's** (`http://`, a user part, a look-alike
   host, a trailing dot, a port, dot segments): exit 64 before any token is made. Tasks 1 and 15.
4. **A key or federation file that names its own token endpoint:** refused on import and on use. Tasks 7 and 8.
5. **A token Google no longer takes:** one new token and one retry, then an `account` error with
   a fix; and a `Retry-After` of an hour does not make droidless sleep an hour. Tasks 5 and 10.

## File structure

| Path | Responsibility |
|---|---|
| `crates/droidless-http/src/{lib,message,hosts,transport,testing}.rs` | `Request`, `Response`, `Url`, `Hosts`, `Transport`, `Failure`, `ScriptedTransport` |
| `crates/droidless-http/src/ureq_transport.rs` | The only user of `ureq` |
| `crates/droidless-http/src/{trace,retry,paging,google}.rs` | Tracer, retry, pages, Google's error body |
| `crates/droidless-google-auth/src/{token,service_account,jwt,external_account,user,select,client}.rs` | `TokenSource` and its three sources; which credential; `ApiClient` |
| `crates/droidless-cloud/src/{plan,apply,operation,federation,checklist}.rs` | The bootstrap |
| `crates/droidless-cli/src/commands/{auth,developer,cloud,api}.rs` | Commands |
| `crates/droidless-testkit/src/{transport,loopback,keys}.rs` | Re-export of `ScriptedTransport`; `LoopbackServer`; generated test keys |
| `lanekeep/rules/http-confined.rule.ts` | HTTP only through `droidless-http` |
| `docs/{credentials,cloud,api}.md`, `docs/acceptance-m2.md` | User docs and the acceptance record |

Crate dependencies: `http → core`; `google-auth → core, http`; `cloud → core, http, google-auth`;
`cli → all`; `testkit → core, secrets, http`.

---

### Task 0: Dependency spike **CI**

**Files:** Modify `Cargo.toml`, `deny.toml`, the approved list; create `spikes/deps/` (deleted in Step 4).

- [ ] **Step 1:** Add, each with its reason comment and on the approved list: `url = "2"`,
  `ureq = { version = "3.5", default-features = false, features = ["rustls", "gzip"] }`,
  `rsa = { version = "0.10", features = ["sha2"] }`; and
  `[profile.dev.package.rsa] opt-level = 3`, the same for `crypto-bigint` and `crypto-primes`
  (a 2048-bit test key is otherwise made in tens of seconds).
- [ ] **Step 2:** `cargo deny check`. Expected: four `ok`. If it cannot read ring's licence, add a
  `[[licenses.clarify]]` for `ring` (`Apache-2.0 AND ISC`, with its `LICENSE` hash), as
  bucketkeep's `deny.toml` does. If it reports an advisory for `rsa`: **stop and ask the owner**;
  the candidate answer is an `ignore` entry with the reason
  `local RS256 signing only, blinded, no decryption oracle`.
- [ ] **Step 3:** In `spikes/deps`, compile on the four runners (a temporary CI job): a `ureq`
  agent with `max_redirects(0)`, `http_status_as_error(false)`, connect and global timeouts, **no
  proxy** (find how ureq 3.5 reads `HTTPS_PROXY` and switch it off explicitly; proxies are not
  supported in this milestone) and a `GET` to `http://127.0.0.1:1` that fails; `url::Url::parse`
  with `host_str`, `port`, `username`; `rsa::RsaPrivateKey::new`, `from_pkcs8_pem`, and a
  `pkcs1v15::SigningKey::<Sha256>` `sign_with_rng` then `verify`. Correct any call name that
  differs in the task that uses it.
- [ ] **Step 4:** Delete `spikes/deps` and the job. Commit: `build: admit the crates the google credentials need`.

### Task 1: Requests, responses, hosts and the `Transport` trait

**Files:** Create `crates/droidless-http/Cargo.toml`, `src/{lib,message,hosts,transport,testing}.rs`, `message_test.rs`, `hosts_test.rs`, `testing_test.rs`; `crates/droidless-testkit/src/transport.rs`. Modify `Cargo.toml`, the testkit's `Cargo.toml`.

**Interfaces:**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Method { Get, Post, Put, Patch, Delete }
impl Method { pub const fn as_str(self) -> &'static str; pub fn parse(text: &str) -> Option<Self>; pub const fn changes(self) -> bool; }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Url(/* url::Url */);
impl Url { pub fn parse(text: &str) -> Result<Self>; pub fn host(&self) -> &str; pub fn path(&self) -> &str; pub fn as_str(&self) -> &str;
           #[must_use] pub fn with_query(&self, name: &str, value: &str) -> Self; }      // replaces a parameter of that name
#[derive(Debug, Clone)] pub enum Body { Empty, Json(serde_json::Value), Bytes { content_type: String, bytes: Vec<u8> }, SecretForm(Vec<(String, Secret)>) }
#[derive(Debug, Clone)] pub struct Request { pub method: Method, pub url: Url, pub headers: Vec<(String, String)>, pub bearer: Option<Secret>, pub body: Body }
impl Request { pub fn new(method: Method, url: Url) -> Self; /* builders: */ bearer(Secret), body(Body), header(&str, &str) }
#[derive(Clone, PartialEq, Eq)] pub struct Response { pub status: u16, pub headers: Vec<(String, String)>, pub body: Vec<u8> }   // Debug: the status and the body's length
impl Response { pub fn header(&self, name: &str) -> Option<&str>; pub fn json(&self) -> Result<serde_json::Value>; pub fn ok(&self) -> bool; }
#[derive(Debug)] pub enum Failure { Refused(Error), Network(Error) }       // Refused: droidless or the answer's shape said no; never retried
impl From<Failure> for Error;
pub trait Transport: Send + Sync + std::fmt::Debug {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure>;
    /// Writes a 2xx body to `sink` as it arrives (the returned body is then empty); any other status comes back whole.
    fn stream(&self, request: &Request, sink: &mut dyn std::io::Write) -> core::result::Result<Response, Failure>;
}
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Hosts { /* private */ }
impl Hosts {
    pub fn google() -> Self;
    pub fn from_env(env: &Env) -> Result<Self>;       // google(); with the feature `test-endpoint`, also DROIDLESS_TEST_ENDPOINT
    pub fn check(&self, url: &Url) -> Result<()>;
    pub fn route(&self, url: &Url) -> String;         // the URL really asked for
}
pub const API_HOSTS: &[(&str, &str)];                 // host, scope
pub fn api_url(target: &str) -> Result<(Url, &'static str)>;
#[cfg(any(test, feature = "testing"))] pub mod testing { pub struct ScriptedTransport; }
```

`ScriptedTransport` (re-exported by the testkit): `::new()`, `.then(Response)`,
`.then_json(status, serde_json::Value)`, `.then_failure(Failure)`, `.sent() -> Vec<Request>`; an
empty queue is `Failure::Refused` with `no scripted response left for <METHOD> <url>`.

**Rules:**
- `Url::parse`: `https` only; a host; no user or password; no fragment; no port but 443; the host
  lower-cased; a trailing dot refused. Each refusal:
  `Error::new(Stage::Usage, "<text> is not an https URL droidless accepts: <why>")`.
- `Hosts::check`: an exact match with the decisions table's list, or the suffix
  `.actions.githubusercontent.com`; else `Error::new(Stage::Account, "droidless does not talk to <host>")`.
- **`test-endpoint`** (ruling 5): only with that feature does `from_env` read
  `DROIDLESS_TEST_ENDPOINT`, which must be `http://127.0.0.1:<port>` or `http://[::1]:<port>`
  (else `[config] DROIDLESS_TEST_ENDPOINT must be a loopback address with a port`); `route` then
  gives `http://<that address>/<host><path>?<query>`, and `check` still runs on the original URL.
  Without the feature the name of the variable is not in the binary.
- `api_url`: a target starting with `/androidpublisher/` is on `androidpublisher.googleapis.com`;
  another target without a scheme: `[usage] give the full https URL for another Google API`; a
  full URL goes through `Url::parse` (which resolves dot segments, encoded or not) and must match
  `API_HOSTS`; on `www.googleapis.com` the resolved path must start with `/androidpublisher/` or
  `/upload/androidpublisher/`; the same prefix check runs on the resolved path of a bare target;
  else `[usage] droidless api accepts only Google Play's API hosts (<the four>)`.
- `Body::Json` is `application/json`; `SecretForm` is `application/x-www-form-urlencoded`.

**Tests:**

| Test | Assert |
|---|---|
| `api_url_is_a_usage_error_when_the_target_only_looks_like_googles` | exit 64 for each of: `http://androidpublisher.googleapis.com/androidpublisher/v3/x`; `https://androidpublisher.googleapis.com@evil.example/androidpublisher/v3/x`; `https://user:pw@androidpublisher.googleapis.com/androidpublisher/v3/x`; `https://androidpublisher.googleapis.com.evil.example/androidpublisher/v3/x`; `https://androidpublisher.googleapis.com./androidpublisher/v3/x`; `https://androidpublisher.googleapis.com:8443/androidpublisher/v3/x`; `https://www.googleapis.com/oauth2/v3/userinfo`; `https://www.googleapis.com/androidpublisher/%2e%2e/oauth2/x`; `/androidpublisher/../oauth2/v3/x`; `https://iam.googleapis.com/v1/projects/p/serviceAccounts`; `https://evil.example/androidpublisher/v3/x`; `//evil.example/androidpublisher/v3/x`; `tcp://androidpublisher.googleapis.com/androidpublisher/v3/x`; `androidpublisher/v3/x` |
| `api_url_gives_the_host_and_its_scope_when_the_target_is_accepted` | `/androidpublisher/v3/applications/a/edits` and `https://ANDROIDPUBLISHER.googleapis.com/androidpublisher/v3/x` → the first host, `…/auth/androidpublisher`; `https://www.googleapis.com/upload/androidpublisher/v3/x`; `https://playdeveloperreporting.googleapis.com/v1beta1/apps:search` → `…/auth/playdeveloperreporting`; `https://storage.googleapis.com/storage/v1/b/pubsite_prod_1/o` → `…/auth/devstorage.read_only` |
| `check_is_an_account_error_when_the_host_is_not_listed` | `https://example.com/` |
| `check_accepts_githubs_token_host_when_it_ends_in_the_actions_suffix` | `https://run-1.actions.githubusercontent.com/x` ok; `https://actions.githubusercontent.com.evil.example/` refused |
| `route_sends_the_request_to_the_loopback_address_given_when_the_test_endpoint_is_set` (feature) | `http://127.0.0.1:4010/oauth2.googleapis.com/token`; and `http://[::1]:4010/…` for that address |
| `from_env_is_a_config_error_when_the_test_endpoint_is_not_loopback` (feature) | `http://10.0.0.1:80`, `https://127.0.0.1:1`, `http://localhost:1`, `http://127.0.0.1` |
| `with_query_replaces_the_parameter_when_it_is_already_there` | |
| `debug_of_a_response_and_a_request_shows_no_body_or_token_when_printed` | |
| `send_returns_the_scripted_responses_and_records_requests_when_called_twice` (`testing_test.rs`) | |

- [ ] Tests, implementation. Features: `testing = []`, `test-endpoint = []`.
- [ ] Commit: `feat(http): add requests, the host list and the transport trait`.

### Task 2: The `ureq` transport and a loopback server

**Files:** Create `crates/droidless-http/src/ureq_transport.rs`, `ureq_transport_test.rs`; `crates/droidless-testkit/src/loopback.rs`.

**Interfaces:**

```rust
#[derive(Debug)] pub struct UreqTransport;      // new(hosts: Hosts, user_agent: &str); impl Transport
// testkit
#[derive(Debug)] pub struct LoopbackServer;     // start() on 127.0.0.1, a free port; endpoint() -> "http://127.0.0.1:<port>"
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Received { pub method: String, pub target: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
impl LoopbackServer { pub fn then(&self, status: u16, headers: &[(&str, &str)], body: &[u8]); pub fn received(&self) -> Vec<Received>; }
```

**Rules:**
- Before connecting: `hosts.check(&request.url)` (`Failure::Refused`); the address is `hosts.route(…)`.
- Redirects are never followed: a 3xx is `Failure::Refused`,
  `[account] <METHOD> <path> answered <status> with a redirect to <host of Location> — droidless follows none`;
  only the host of `Location` is shown.
- A status is never an error of the transport; 4xx and 5xx come back as a `Response`.
- Timeouts: 10 s to connect, 60 s for the whole of `send`; `stream` has no overall limit, 60 s between reads.
- The user agent is `droidless/<version>`. `Authorization: Bearer <bearer>` is added last; a
  caller's own `Authorization` header is `Failure::Refused`. No proxy is used (Task 0, Step 3).
- A failure to connect, a TLS failure and a timeout are `Failure::Network`,
  `[account] <METHOD> <host>: <what>` with the fix `check the network and run it again`; nothing
  of the request's body or headers is in it.
- A body over 64 MiB in `send`: `Failure::Refused`, `[account] <METHOD> <path> answered more than 64 MiB`.
- The `LoopbackServer` reads one HTTP/1.1 request per connection, answers the next queued response
  with `Connection: close`, and 500 `nothing scripted` on an empty queue.

**Tests** (the whole test file is `#![cfg(feature = "test-endpoint")]`; the transport is built with `Hosts::from_env` and the server's endpoint):

| Test | Assert |
|---|---|
| `send_is_refused_and_asks_nothing_more_when_the_answer_is_a_redirect` | 302 to `https://evil.example/steal?x=1`, bearer `t0p`: `Failure::Refused`; the text has `redirect to evil.example`, not `t0p` or `steal`; one request received |
| `send_puts_the_bearer_and_the_json_body_on_the_wire_when_given_them` | `POST /androidpublisher.googleapis.com/androidpublisher/v3/x?a=1`; `authorization: Bearer t0p`; `content-type: application/json`; body `{"k":1}`; `user-agent: droidless/0.0.0` |
| `send_encodes_a_secret_form_when_given_one` | `grant_type=refresh_token&refresh_token=a%2Fb` |
| `send_returns_a_4xx_as_a_response_when_google_refuses` | |
| `send_is_refused_before_connecting_when_the_host_is_not_listed` | nothing received |
| `send_is_refused_when_the_caller_sets_authorization_itself` | |
| `send_is_a_network_failure_naming_the_host_when_nothing_listens` | a closed port; the text has the host, not the bearer |
| `stream_writes_the_body_to_the_sink_when_the_answer_is_2xx`; `stream_returns_the_body_when_the_answer_is_an_error` | 1 MiB; 404 |

- [ ] Tests, implementation. `cargo deny check` still prints four `ok`.
- [ ] Commit: `feat(http): send requests with ureq and follow no redirect`.

### Task 3: lanekeep: HTTP only through `droidless-http`

**Files:** Create `lanekeep/rules/http-confined.rule.ts` and fixtures (`bad/http-confined/crates/droidless-play/Cargo.toml`, `good/http-confined/crates/droidless-http/Cargo.toml`, `bad/restricted-imports.http.rs` with its `.expect`). Modify `lanekeep.json`, `lanekeep/fixtures/lanekeep.json`.

**Rules:**
- `droidless/http-confined` (language `toml`, gate `**/crates/*/Cargo.toml`): a member manifest
  other than `crates/droidless-http/Cargo.toml` that lists `ureq`, `rustls`, `rustls-pki-types` or
  `webpki-roots` in any dependency table is reported:
  `` `<crate>` may be used only by droidless-http; send requests through its Transport ``.
- In **both** call lists of `lanekeep.json`, identically: `ureq::*` (from `!crates/droidless-http/**`);
  `*TcpStream::connect*` (from `!crates/droidless-http/**`, `!crates/droidless-testkit/**`);
  `*TcpListener::bind*` (from `!crates/droidless-testkit/**`); reason
  `HTTP goes through droidless-http's Transport`. In `restricted-imports`: `ureq`, `ureq::*`,
  `rustls`, `rustls::*`, `std::net::TcpStream`, `std::net::TcpListener`, `std::net::UdpSocket`, with the same carve-outs.

- [ ] Write the fixtures (`ureq = { workspace = true }` in a crate named `droidless-play`; `use ureq::Agent;`); the selftest prints `FAIL` for them.
- [ ] Write the rule and the entries; `just lanekeep` reports nothing and the selftest prints only `ok` lines.
- [ ] Commit: `build: confine http to the droidless-http crate`.

### Task 4: The redacting tracer

**Files:** Create `crates/droidless-http/src/trace.rs`, `trace_test.rs`.

**Interfaces:**

```rust
pub trait TraceSink: Send + Sync + std::fmt::Debug { fn line(&self, text: &str); }
impl TraceSink for droidless_core::Messages;                    // --verbose writes through the command's own messages
#[derive(Debug)] pub struct Traced<T> { /* inner, sink: Arc<dyn TraceSink>, clock: Arc<dyn Clock> */ }
impl<T: Transport> Traced<T> { pub fn new(inner: T, sink: Arc<dyn TraceSink>, clock: Arc<dyn Clock>) -> Self; }
impl<T: Transport> Transport for Traced<T>;
#[must_use] pub fn redact_json(body: &[u8]) -> String;          // through droidless_core::render_json
```

**Rules:** per request two lines, `> GET https://host/path?query` and `< 200 1234 bytes 85 ms`
(from `Clock::monotonic`); a failure is `< failed: <the error>`. Under them, a JSON body of at most
16 KiB with every value replaced by `"<redacted>"` whose key, lower-cased and without `_` or `-`,
**ends in** `token`, `secret`, `password`, `passphrase`, `assertion`, `cookie`, `credential`,
`credentials`, `privatekey`, `privatekeydata`, `keydata`, or **is** `value`; except `pagetoken`
and `nextpagetoken`. (The vocabulary of the `secret-fields` rule: `purchaseToken`,
`linkedPurchaseToken`, `externalTransactionToken` are covered.) Never traced: the value of an
`authorization`, `cookie` or `set-cookie` header; a `SecretForm` (shown as
`<form: grant_type, assertion>`); a body that is not JSON (its length); the value of a query
parameter whose name follows the same rule or is `key`.

**Tests:**

| Test | Assert |
|---|---|
| `nothing_secret_is_traced_when_a_token_is_requested_and_answered` | a `POST https://oauth2.googleapis.com/token?key=K3Y`, bearer `B3ARER`, form `assertion=eyJ.ASSERT`, answer `{"access_token":"ya29.SECRET","nested":[{"privateKeyData":"QkFTRTY0"}],"name":"projects/p"}`: the lines contain none of the five secrets; they contain `> POST https://oauth2.googleapis.com/token?key=<redacted>`, `"name": "projects/p"` and `<form: assertion>` |
| `a_purchase_token_is_redacted_but_a_page_token_is_not_when_an_api_answer_is_traced` | `{"purchaseToken":"P","linkedPurchaseToken":"L","nextPageToken":"N"}` → `P` and `L` absent, `N` present |
| `redact_json_gives_the_length_when_the_body_is_not_json` | |
| `a_failed_send_is_traced_without_the_request_body_when_the_transport_errors` | |

- [ ] Tests, implementation.
- [ ] Commit: `feat(http): trace requests without their secrets`.

### Task 5: Retry

**Files:** Create `crates/droidless-http/src/retry.rs`, `retry_test.rs`.

**Interfaces:** `#[derive(Debug)] pub struct Retrying<T>` with `new(inner: T, sleeper: Arc<dyn Sleeper>)`, `impl<T: Transport> Transport`.

**Rules:** at most 5 attempts. Retried: `Failure::Network` and the statuses 500, 502, 503, 504 for
`Get`, `Put`, `Delete`; 429 and 503 for every method. Never: `Failure::Refused`; any other
status; a `Post` or `Patch` that failed in the network (it may have arrived). The wait before the
next attempt is `Retry-After` in whole seconds when present, capped at 60 s; else 1, 2, 4, 8 s.
After the last attempt the last response or failure is returned as it is. `stream` is retried only
while nothing was written to the sink.

**Tests** (`ScriptedTransport`, `RecordingSleeper`):

| Test | Script | Assert |
|---|---|---|
| `send_waits_1_2_4_8_seconds_then_gives_the_last_answer_when_google_keeps_failing` | five 503 | `slept() == [1, 2, 4, 8] s`; status 503; 5 sent |
| `send_returns_at_once_when_the_first_answer_is_fine` | 200 | nothing slept |
| `send_honours_retry_after_but_never_more_than_a_minute` | 429 `Retry-After: 3`, 429 `Retry-After: 3600`, 200 | `[3 s, 60 s]` |
| `send_retries_a_get_when_the_network_failed` | `Network`, 200 | 2 sent |
| `send_does_not_repeat_a_refusal` | `Refused` | 1 sent; the failure is returned |
| `send_does_not_repeat_a_post_when_the_server_failed_with_500`; `send_repeats_a_post_when_it_was_told_to_slow_down`; `send_does_not_retry_when_the_answer_is_a_client_error` | | 1; 2; 1 |
| `send_does_not_repeat_a_redirect_when_wrapped_in_retrying` (feature `test-endpoint`) | `Retrying<UreqTransport>` against a `LoopbackServer` answering 302 | one request received; nothing slept |

- [ ] Tests, implementation.
- [ ] Commit: `feat(http): retry what is safe to repeat`.

### Task 6: Pages and Google's errors

**Files:** Create `crates/droidless-http/src/{paging,google}.rs`, `paging_test.rs`, `google_test.rs`.

**Interfaces:**

```rust
pub fn pages(send: &mut dyn FnMut(&Request) -> Result<Response>, first: &Request, limit: usize) -> Result<Vec<serde_json::Value>>;
pub fn api_error(request: &Request, response: &Response) -> Error;
```

**Rules:**
- `pages`: sends `first`; while the answer's JSON has a non-empty string `nextPageToken`, sends it
  again with the query `pageToken=<token>`; returns each page's document in order. A non-2xx page
  is `api_error`. More than `limit` pages (the command line passes 1000), or a token seen before:
  `[account] <path> did not stop paging after <n> pages`.
- `api_error`: `Stage::Account`. Google's body is
  `{"error":{"code":403,"message":"…","status":"PERMISSION_DENIED","errors":[{"reason":"…"}],"details":[{"reason":"…","metadata":{…}}]}}`.
  Cause: `<METHOD> <path> answered <status> <error.status> (<reason>): <error.message>`; the path
  has no query; the reason is `error.details[].reason`, else `error.errors[0].reason`; absent parts
  are left out; the message is cut at 300 characters. A body of another shape is never quoted: `<METHOD> <path> answered <status>`.
- Fixes, by status and by the request's host:

| Status | Fix |
|---|---|
| 401 | `the credential was refused — check it with droidless auth status` |
| 403, reason `SERVICE_DISABLED` or `accessNotConfigured` | `the API is not enabled in the Cloud project — run droidless cloud bootstrap` |
| 403, message naming a quota project, or reason `USER_PROJECT_DENIED` | `your Cloud login has no quota project — set DROIDLESS_GCLOUD_ACCESS_TOKEN to the output of gcloud auth print-access-token` |
| 403 otherwise, on one of the four `API_HOSTS` | `the account lacks a permission for this (<metadata.permission, when named>) — grant it in Play Console under Users and permissions` |
| 403 otherwise, on a Cloud host | `your Google Cloud login lacks a permission for this (<metadata.permission>) — ask an owner of the project` |
| 404 | `check the name, and that the account was given access to it` |
| 409 | `it changed meanwhile — run the command again` |
| 429 | `Google's quota is used up — wait, then run it again` |
| 500 and above | `Google failed — run it again later` |

**Tests:**

| Test | Assert |
|---|---|
| `api_error_names_the_request_the_status_and_a_fix_when_google_refuses` | `GET …/applications/a/edits/1?x=1`, the body above with `"The caller does not have permission"`, reason `forbidden` → exactly `[account] GET /androidpublisher/v3/applications/a/edits/1 answered 403 PERMISSION_DENIED (forbidden): The caller does not have permission — the account lacks a permission for this — grant it in Play Console under Users and permissions`; exit 20 |
| `api_error_has_a_fix_for_each_documented_status_when_asked` | 401, 404, 409, 429, 503 |
| `api_error_points_at_bootstrap_when_the_api_is_disabled`; `…_names_the_cloud_login_when_a_cloud_host_refuses`; `…_names_the_access_token_variable_when_the_quota_project_is_missing` | |
| `api_error_quotes_nothing_when_the_body_is_not_googles_error` | `<html>secret=abc</html>`, 502 → `[account] GET /… answered 502 — Google failed — run it again later` |
| `pages_follows_the_token_and_keeps_the_order_when_there_are_three_pages`; `pages_is_an_account_error_when_the_token_repeats`; `pages_is_the_api_error_when_a_page_is_refused` | |

- [ ] Tests, implementation.
- [ ] Commit: `feat(http): follow pages and explain google's errors`.

### Task 7: A service-account key to an access token

**Files:** Create `crates/droidless-google-auth/Cargo.toml`, `src/{lib,token,service_account,jwt}.rs` and their `_test.rs`; `crates/droidless-testkit/src/keys.rs`. Modify `Cargo.toml`.

**Interfaces:**

```rust
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
#[derive(Debug, Clone)] pub struct AccessToken { pub token: Secret, pub expires_at: SystemTime }
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "camelCase")]
pub struct Identity { pub kind: &'static str, pub identity: String, pub key_id: Option<String> }   // kind: service-account | workload-identity | user | access-token
pub trait TokenSource: Send + Sync + std::fmt::Debug {
    fn token(&self, scopes: &[&str]) -> Result<AccessToken>;
    fn identity(&self) -> Identity;
    fn quota_project(&self) -> Option<String> { None }
}
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ServiceAccountKey { pub client_email: String, pub private_key_id: String, pub project_id: Option<String>, private_key: Secret, token_uri: String }
impl ServiceAccountKey { pub fn parse(json: &Secret) -> Result<Self>; }
pub fn assertion(key: &ServiceAccountKey, scopes: &[&str], now: SystemTime, random: &dyn Random) -> Result<Secret>;
#[derive(Debug)] pub struct ServiceAccountSource;      // new(key, transport: Arc<dyn Transport>, clock: Arc<dyn Clock>, random: Arc<dyn Random>)
#[derive(Debug)] pub struct Cached;                    // new(inner: Box<dyn TokenSource>, clock); forget(&self); impl TokenSource
// testkit: rsa_key_pem(), rsa_public_key_pem() -> &'static str (one 2048-bit key per test process, PKCS#8);
//          service_account_json(email) -> String (private_key_id "kid1", project_id "p1", Google's token_uri)
```

**Rules:**
- `parse` (`serde_json::from_slice(json.expose())`): `type` must be `service_account`.
  `token_uri` must equal `TOKEN_URL`; the old `https://accounts.google.com/o/oauth2/token` is
  `[config] this key is from before 2018 and names Google's old token endpoint — make a new key`;
  anything else is `[config] this key names <host> as its token endpoint, not Google's — do not use this file`.
  `private_key` must be a PKCS#8 PEM RSA key of at least 2048 bits. Every refusal is
  `Stage::Config` and quotes nothing of the file but `client_email`.
- `assertion`: `base64url(header).base64url(claims).base64url(signature)`, no padding. Header
  `{"alg":"RS256","kid":"<private_key_id>","typ":"JWT"}`. Claims
  `{"aud":"https://oauth2.googleapis.com/token","exp":<iat + 3600>,"iat":<now, seconds>,"iss":"<client_email>","scope":"<scopes joined by one space>"}`.
  Signature: RSASSA-PKCS1-v1_5 with SHA-256 over the first two parts, made with the randomized
  signer (`sign_with_rng`, fed from `Random`).
- `token`: `POST TOKEN_URL`, `SecretForm` `grant_type=urn:ietf:params:oauth:grant-type:jwt-bearer`
  and `assertion`. 200: `access_token`, `expires_at = now + expires_in`. Otherwise
  `[account] Google refused the service account <client_email> (<error>: <error_description>)`,
  from those two JSON keys only, cut at 200 characters; for `invalid_grant` the fix
  `the key was deleted or this machine's clock is wrong — import a new key with droidless auth service-account import`.
- `Cached`: one token per sorted scope set, reused until 60 s before `expires_at`; in memory only.

**Tests:**

| Test | Assert |
|---|---|
| `assertion_verifies_with_the_public_key_and_carries_the_claims_when_signed` | at `1_796_040_000`: three parts; header `{"alg":"RS256","kid":"kid1","typ":"JWT"}`; claims `aud` Google's, `exp 1796043600`, `iat 1796040000`, `iss` the email, `scope` the scope; the signature verifies over `part0.part1` with `rsa_public_key_pem()` |
| `token_is_an_account_error_that_shows_no_assertion_when_google_echoes_the_request` | 400 `{"error":"invalid_grant","error_description":"Invalid JWT Signature.","echo":"eyJhbGciOi.LEAK"}`: exit 20; the text has `invalid_grant: Invalid JWT Signature.` and the fix, not `LEAK` or `eyJ` |
| `parse_is_a_config_error_when_the_key_names_another_token_endpoint` | `https://evil.example/token`: exit 10, has `evil.example`; the old Google endpoint: has `make a new key` |
| `parse_is_a_config_error_when_the_file_is_not_a_service_account_key` | `{}`, `type: "authorized_user"`, a non-PEM key, a 1024-bit key |
| `debug_of_a_key_shows_no_private_key_when_printed` | |
| `token_posts_the_assertion_to_googles_endpoint_when_asked` | `Post`, `TOKEN_URL`, the form's two names; `expires_at == now + 3600 s` |
| `cached_asks_once_when_the_same_scopes_are_wanted_twice`; `cached_asks_again_when_the_token_is_within_a_minute_of_its_end` | `advance(3541 s)` |

- [ ] Tests, implementation.
- [ ] `cargo deny check`: four `ok` (the `rsa` question was settled in Task 0).
- [ ] Commit: `feat(auth): turn a service account key into an access token`.

### Task 8: Workload identity federation

**Files:** Create `crates/droidless-google-auth/src/external_account.rs`, `external_account_test.rs`. Modify `crates/droidless-core/src/text.rs`, `text_test.rs`.

**Interfaces:**

```rust
// droidless-core
#[must_use] pub fn parse_rfc3339(text: &str) -> Option<SystemTime>;      // fractions and a +hh:mm offset accepted
// droidless-google-auth
#[derive(Debug, Clone)] pub struct ExternalAccount { /* sts_audience, subject_audience: Option<String>, subject_token_type, impersonate: Option<String>, source */ }
impl ExternalAccount {
    pub fn parse(json: &Secret) -> Result<Self>;                                           // Google's external_account file
    pub fn github(provider: &str, service_account: &str, env: &Env) -> Result<Self>;       // inside GitHub Actions
}
#[derive(Debug)] pub struct ExternalAccountSource;      // new(config, transport, clock); kind "workload-identity"
```

**Rules:**
- `parse`: `type` `external_account`; `token_url` must be `https://sts.googleapis.com/v1/token`;
  `service_account_impersonation_url`, when present, must be
  `https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/<email>:generateAccessToken`;
  `credential_source` is `{"file": "<path>"}` with an optional
  `"format": {"type": "json", "subject_token_field_name": "<field>"}` (text otherwise), or
  `{"url", "headers", "format"}` whose host ends in `.actions.githubusercontent.com`. Anything else:
  `[config] this workload identity file <what> — droidless takes a token file or GitHub Actions`.
- `github`: `provider` is `projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<id>`
  (else `[config] DROIDLESS_WIF_PROVIDER is not a provider's full name`). **Two audiences:**
  `subject_audience = https://iam.googleapis.com/<provider>` (what GitHub is asked to put in its
  token, and what Google's provider accepts by default) and
  `sts_audience = //iam.googleapis.com/<provider>` (the STS parameter). It needs
  `ACTIONS_ID_TOKEN_REQUEST_URL` and `ACTIONS_ID_TOKEN_REQUEST_TOKEN`, else
  `[config] this job cannot ask GitHub for an identity token — add "permissions: id-token: write" to it`.
  Before writing this, check both values against Google's page "Workload Identity Federation with
  deployment pipelines" and the source of `google-github-actions/auth`; they bind over this text.
- `token(scopes)`, at most three requests:
  1. The subject token: the file's content (trimmed, or the named field), or
     `GET <url>&audience=<subject_audience, percent-encoded>` with GitHub's request token as bearer; answer `{"value": "<jwt>"}`.
  2. `POST https://sts.googleapis.com/v1/token`, `SecretForm`:
     `grant_type=urn:ietf:params:oauth:grant-type:token-exchange`, `audience=<sts_audience>`,
     `requested_token_type=urn:ietf:params:oauth:token-type:access_token`, `subject_token_type`
     (`urn:ietf:params:oauth:token-type:jwt` for GitHub), `subject_token`, and `scope` =
     `https://www.googleapis.com/auth/cloud-platform` when impersonating, else the scopes asked.
  3. When impersonating: `POST …/serviceAccounts/<email>:generateAccessToken`, bearer the token of
     step 2, body `{"lifetime":"3600s","scope":[…]}`; answer `accessToken`, `expireTime` (RFC 3339).
- A refusal at step 2: `[account] Google refused the workload identity (<error>: <error_description>)`;
  at step 3: `api_error`; both with the fix
  `check the pool's attribute condition and that <email> lets this identity act as it`.

**Tests:**

| Test | Assert |
|---|---|
| `token_exchanges_githubs_token_then_impersonates_when_run_in_actions` | request 1: `GET https://run-1.actions.githubusercontent.com/t?x=1&audience=https%3A%2F%2Fiam.googleapis.com%2Fprojects%2F1%2Flocations%2Fglobal%2FworkloadIdentityPools%2Fdroidless%2Fproviders%2Fgithub`, bearer GitHub's; request 2: the form with `audience=//iam.googleapis.com/projects/1/…/providers/github` and the other five names; request 3: `{"lifetime":"3600s","scope":["s1"]}`; the result is `accessToken` with `expireTime` |
| `token_uses_the_sts_token_itself_when_no_account_is_impersonated` | two requests; the STS `scope` is the one asked |
| `github_is_a_config_error_naming_the_permission_when_the_job_has_no_token` | |
| `parse_is_a_config_error_when_the_file_names_another_endpoint` | another `token_url`; an impersonation URL on another host; a `credential_source.url` on another host; `executable` |
| `parse_reads_a_token_file_with_a_json_field_when_the_format_says_so` | |
| `token_is_an_account_error_that_shows_no_token_when_sts_refuses` | |
| `parse_rfc3339_reads_googles_timestamps_when_they_are_valid` | `2026-11-30T12:00:00Z`, `…12:00:00.123456789Z`, `…13:00:00+01:00` → one instant; `2026-13-01T00:00:00Z` → `None` |

- [ ] Tests, implementation.
- [ ] Commit: `feat(auth): get tokens through workload identity federation`.

### Task 9: A person's Google Cloud login

**Files:** Create `crates/droidless-google-auth/src/user.rs`, `user_test.rs`.

**Interfaces:** `pub fn person(env: &Env, transport: Arc<dyn Transport>, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Result<Option<Box<dyn TokenSource>>>;` (`None`: no login was found).

**Rules**, first match wins:
1. `DROIDLESS_GCLOUD_ACCESS_TOKEN`, not empty: that token for any scope,
   `expires_at = now + 300 s`, kind `access-token`, no quota project.
2. The file named by `GOOGLE_APPLICATION_CREDENTIALS`; else
   `$CLOUDSDK_CONFIG/application_default_credentials.json`; else
   `$HOME/.config/gcloud/application_default_credentials.json`
   (`%APPDATA%\gcloud\…` on Windows). `authorized_user` → `POST TOKEN_URL`, `SecretForm`
   `grant_type=refresh_token`, `client_id`, `client_secret`, `refresh_token` (kind `user`; identity
   the file's `account` or `client_id`; `quota_project()` is the file's `quota_project_id`);
   `service_account` → `ServiceAccountSource`; `external_account` → `ExternalAccountSource`.
3. Nothing: `Ok(None)`.

A refused refresh: `[account] Google refused your Cloud login (<error>: <error_description>) — run gcloud auth application-default login again`.
No metadata server. Nothing is written or kept. **Before writing this task**, run with a real
`authorized_user` file once by hand: `GET https://cloudresourcemanager.googleapis.com/v3/projects/<any>`
with and without `x-goog-user-project`, and write what Google answers into the task's commit
message; `ApiClient` (Task 10) sends the header when `quota_project()` is `Some`, and Task 6's
403 row is the fix when it is `None`.

**Tests:** `person_uses_the_access_token_variable_without_a_request_when_it_is_set`;
`person_refreshes_an_authorized_user_file_when_gcloud_wrote_one` (a `TempDir` as `CLOUDSDK_CONFIG`; the form's four names; `quota_project() == Some("qp")`);
`person_prefers_the_named_file_when_google_application_credentials_is_set`;
`person_is_none_when_nothing_is_found`; `person_shows_no_refresh_token_when_google_refuses_it`.

- [ ] Tests, implementation (the file's struct has `client_secret: Secret`, `refresh_token: Secret`).
- [ ] Commit: `feat(auth): use a person's google cloud login for the bootstrap`.

### Task 10: Which credential, and the client that carries it

**Files:** Create `crates/droidless-google-auth/src/{select,client}.rs` and tests. Modify `crates/droidless-cli/src/context.rs`, `context_test.rs`, the crate's `Cargo.toml`; `crates/droidless-core/src/error.rs`, `error_test.rs`.

**Interfaces:**

```rust
// droidless-core
impl Error { #[must_use] pub fn restaged(self, from: Stage, to: Stage) -> Self; }     // only when the error's stage is `from`
// droidless-google-auth
pub const SERVICE_ACCOUNT: &str = "DROIDLESS_SERVICE_ACCOUNT";
pub trait SecretLookup { fn lookup(&self, base: &str, developer: Option<&str>) -> Result<Option<(Secret, String)>>; }   // the value and its origin
#[derive(Debug)] pub struct Chosen { pub source: Box<dyn TokenSource>, pub origin: String }   // environment | file | github | store
pub fn api_credential(env: &Env, developer: Option<&str>, secrets: &dyn SecretLookup, transport: Arc<dyn Transport>, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Result<Chosen>;
#[derive(Debug)] pub struct ApiClient;      // new(transport, source: Box<dyn TokenSource>, clock)
impl ApiClient { pub fn send(&self, request: Request, scopes: &[&str]) -> Result<Response>; pub fn identity(&self) -> Identity; }
// droidless-cli
impl Context<'_> {
    pub(crate) fn transport(&self) -> Result<Arc<dyn Transport>>;       // Seams.transport, else Retrying<Traced<UreqTransport>> (traced only with --verbose)
    pub(crate) fn api(&self) -> Result<ApiClient>;                      // the service account of this developer
    pub(crate) fn cloud_login(&self) -> Result<Option<ApiClient>>;      // person()
    pub(crate) fn account_store(&self) -> Result<(Arc<dyn SecretStore>, &Choice)>;   // store(), with Config restaged to Account
}
// Seams gains: pub(crate) transport: Option<Arc<dyn Transport>>
```

**Rules:**
- `api_credential`, first match wins: `DROIDLESS_SERVICE_ACCOUNT` or `…_FILE` set →
  `secrets.lookup` (origin `environment` or `file`); `DROIDLESS_WIF_PROVIDER` set →
  `ExternalAccount::github(provider, DROIDLESS_WIF_SERVICE_ACCOUNT, env)` (origin `github`; a
  missing `DROIDLESS_WIF_SERVICE_ACCOUNT` is a `config` error naming it); else `secrets.lookup`
  (origin `store`). The JSON's `type` picks the source. Nothing:
  `[account] there is no API credential for developer <id> — run droidless auth service-account import, or set DROIDLESS_SERVICE_ACCOUNT_FILE`.
- The command line's `SecretLookup` is plan 2a's `Resolver`. **Ruling 6:** every store error that
  reaches an account command (`auth *`, `cloud bootstrap`, `api`) goes through
  `restaged(Stage::Config, Stage::Account)`: `[account]`, exit 20. `Stage::Input` is untouched.
- `ApiClient::send`: refuses, before any token is made, a URL whose host ends in
  `.actions.githubusercontent.com` (`[account] droidless sends no Google token to <host>`). Gets a
  token for `scopes`, adds it as the bearer and, when `quota_project()` is `Some`, the header
  `x-goog-user-project`. On a 401, once: `forget`, a new token, the same request again. It returns
  the response whatever its status; callers turn a non-2xx into `api_error`.
- `Context::transport`: `UreqTransport::new(Hosts::from_env(env)?, "droidless/<version>")`; with
  `--verbose` it is traced into `ui.messages()`.

**Tests:**

| Test | Assert |
|---|---|
| `send_gets_one_new_token_and_tries_once_more_when_the_token_is_refused` | script: token, 401, token, 401 → the response is the 401; 4 sent ("one retry, never a loop"); `api_error` of it ends `check it with droidless auth status` |
| `send_reuses_the_token_when_two_requests_follow_each_other` | 3 sent |
| `send_adds_the_quota_project_when_the_source_has_one` | the header on the API request, not on the token request |
| `send_refuses_githubs_host_before_any_token_is_made` | nothing sent |
| `api_credential_takes_the_variable_before_federation_and_the_store_when_all_exist` | origins with each removed in turn: `environment`, `github`, `store` |
| `api_credential_is_an_account_error_naming_both_ways_when_there_is_none` | exit 20 |
| `api_credential_builds_a_federation_source_when_the_stored_json_is_an_external_account` | |
| `restaged_changes_only_the_named_stage_when_asked` (`error_test.rs`) | `Config` → `Account` with the same cause and fix; an `Input` error is unchanged |
| `account_store_answers_exit_20_when_the_store_is_gone` (`context_test.rs`) | the remembered store does not answer: exit 20, the text still names `secrets migrate` |

- [ ] Tests, implementation (`droidless-cli` gains `droidless-http`, `droidless-google-auth`, and the feature `test-endpoint = ["droidless-http/test-endpoint"]`).
- [ ] Commit: `feat(auth): choose the api credential and refresh a refused token once`.

### Task 11: The Cloud bootstrap: project, APIs, account, key

**Files:** Create `crates/droidless-cloud/Cargo.toml`, `src/{lib,plan,apply,operation,checklist}.rs`, `plan_test.rs`, `apply_test.rs`. Modify `Cargo.toml`.

**Interfaces:**

```rust
pub const CLOUD_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
pub const APIS: &[&str] = &["androidpublisher.googleapis.com", "playdeveloperreporting.googleapis.com", "iam.googleapis.com", "iamcredentials.googleapis.com", "sts.googleapis.com"];
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Wanted { Key, Github { repository: String }, Nothing }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootstrap { pub developer: String, pub project: String, pub parent: Option<String>, pub account_id: String, pub wanted: Wanted }
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "camelCase")]
pub struct Step { pub area: &'static str, pub action: &'static str, pub subject: String, pub details: String, pub web: bool, pub checked: bool }
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "camelCase")]
pub struct Plan { pub developer: String, pub project: String, pub service_account: String, pub steps: Vec<Step> }
#[derive(Debug)] pub struct NewKey { pub json: Secret, pub id: String }
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "camelCase")]
pub struct Federation { pub provider: String, pub service_account: String }
#[derive(Debug)] pub struct Applied { pub done: Vec<Step>, pub left: Vec<Step>, pub key: Option<NewKey>, pub federation: Option<Federation> }
#[derive(Debug)] pub struct Cloud;      // new(client: ApiClient, sleeper: Arc<dyn Sleeper>)
impl Cloud {
    pub fn plan(&self, request: &Bootstrap) -> Result<Plan>;                       // reads only
    pub fn apply(&self, request: &Bootstrap, plan: &Plan) -> Result<Applied>;      // stops at the first failure
    pub fn delete_key(&self, project: &str, email: &str, key_id: &str) -> Result<bool>;   // false: Google had none
}
pub fn by_hand(request: &Bootstrap) -> Plan;            // every step manual, with its Cloud console link: for people with no Cloud login
pub fn invitation(developer: &str, email: &str) -> Step;
```

**Rules.** The account is `<account_id>@<project>.iam.gserviceaccount.com`; `account_id` is 6 to
30 lower-case letters, digits and `-` (the command line's default is `droidless`). `action` is
`none`, `create`, `enable`, `grant` or `manual`; `area` is `cloud`. Each step is read first (404:
missing; another refusal: `api_error`):

| Subject | Read | Change |
|---|---|---|
| `project <id>` | `GET https://cloudresourcemanager.googleapis.com/v3/projects/<id>` | `POST …/v3/projects` `{"projectId","displayName":"droidless","parent"?}`, then the operation |
| `apis` (details: the missing ones) | `GET https://serviceusage.googleapis.com/v1/projects/<id>/services:batchGet?names=projects/<id>/services/<api>…` | `POST …/services:batchEnable` `{"serviceIds":[…]}`, then the operation |
| `service account <email>` | `GET https://iam.googleapis.com/v1/projects/<id>/serviceAccounts/<email>` | `POST …/serviceAccounts` `{"accountId","serviceAccount":{"displayName":"droidless"}}` |
| `key` (`Wanted::Key` only) | none: always `create` | `POST …/serviceAccounts/<email>/keys` `{"keyAlgorithm":"KEY_ALG_RSA_2048","privateKeyType":"TYPE_GOOGLE_CREDENTIALS_FILE"}`; the key file is the base64 `privateKeyData`, its ID the last part of `name` |
| `invite <email> to Play` | never | never: `invitation(…)`, `manual`, `web: true`, `checked: false` |

- An operation (`{"name","done","error"?}`) is polled with `GET` on its `name` every 2 s through
  the `Sleeper`, at most 150 times: `[account] Google is still working on <subject> — run the command again`.
  Its `error`: `[account] <subject>: <error.message>`.
- IAM is eventually consistent: a 404 on the first request that uses something this run just
  created is retried every 2 s for up to 30 s.
- A key refused by an organisation policy (`FAILED_PRECONDITION`, or a message naming
  `iam.disableServiceAccountKeyCreation`) gets the fix
  `your organisation forbids keys — use --github <owner/repo> for workload identity instead`.
- `apply` makes only the steps whose `action` is not `none` or `manual`, in order, and returns what it did and what is left.
- `by_hand`: the same subjects, every `action` `manual`, `checked: false`, `details` the Cloud
  console page for it (`https://console.cloud.google.com/projectcreate`,
  `…/apis/library/<api>?project=<id>`, `…/iam-admin/serviceaccounts/create?project=<id>`,
  `…/iam-admin/serviceaccounts?project=<id>` → Keys → Add key → JSON), then the invitation.
- `invitation`: `details`
  `Open https://play.google.com/console/u/0/developers/<developer>/users-and-permissions, choose "Invite new users", enter <email>, and give it the permissions your commands need (docs/cloud.md lists them). droidless cannot check this yet; "droidless api POST /androidpublisher/v3/applications/<package>/edits" answers 200 once it works.`

**Tests** (`ScriptedTransport` behind an `ApiClient` with a fixed token):

| Test | Assert |
|---|---|
| `plan_changes_nothing_and_lists_what_is_missing_when_the_project_is_new` | only `GET`s; actions `create`, `enable`, `create`, `create`, `manual` |
| `plan_is_all_none_but_the_key_and_the_invitation_when_everything_exists` | |
| `apply_creates_in_order_and_waits_for_operations_when_the_plan_says_create` | the table's order; `slept() == [2 s]` for one pending operation; `key.id == "k1"`; `key.json` is the decoded `privateKeyData` |
| `apply_sends_nothing_for_a_step_that_exists_when_run_again` | `Wanted::Nothing`, all `none` |
| `apply_stops_and_reports_what_is_left_when_a_step_is_refused` | 403 on `batchEnable`: exit 20; nothing after it sent |
| `apply_retries_a_404_right_after_a_create_when_iam_has_not_caught_up` | the key request: 404, 404, 200 → `slept` has two 2 s |
| `apply_points_at_federation_when_the_organisation_forbids_keys` | |
| `by_hand_is_all_manual_with_a_console_link_per_step` | no request; every `details` starts `https://console.cloud.google.com/` but the invitation's |
| `invitation_is_a_web_step_that_is_not_checked_when_built` | |

- [ ] Tests, implementation.
- [ ] Commit: `feat(cloud): plan and apply the google cloud bootstrap`.

### Task 12: The Cloud bootstrap: a workload identity for GitHub

**Files:** Create `crates/droidless-cloud/src/federation.rs`, `federation_test.rs`. Modify `plan.rs`, `apply.rs`.

**Rules.** With `Wanted::Github { repository }` (`owner/name`, letters, digits, `.`, `_`, `-`;
checked before anything is asked of Google, `Stage::Usage`), the plan has no `key` step and, after
the service account, three steps:

| Subject | Read | Change |
|---|---|---|
| `identity pool droidless` | `GET https://iam.googleapis.com/v1/projects/<id>/locations/global/workloadIdentityPools/droidless` | `POST …/workloadIdentityPools?workloadIdentityPoolId=droidless` `{"displayName":"droidless"}`, then the operation |
| `provider github` | `GET …/workloadIdentityPools/droidless/providers/github` | `POST …/providers?workloadIdentityPoolProviderId=github` with `oidc.issuerUri` `https://token.actions.githubusercontent.com`, `attributeMapping` `{"google.subject":"assertion.sub","attribute.repository":"assertion.repository"}`, `attributeCondition` `assertion.repository == "<repository>"`, then the operation |
| `grant <repository>` | `POST …/serviceAccounts/<email>:getIamPolicy` | `:setIamPolicy` with the policy read (its `etag` kept) plus `roles/iam.workloadIdentityUser` for `principalSet://iam.googleapis.com/projects/<number>/locations/global/workloadIdentityPools/droidless/attribute.repository/<repository>` |

`<number>` is the project's `name` (`projects/<number>`) from the project read. `Applied.federation`
is `{ provider: "projects/<number>/locations/global/workloadIdentityPools/droidless/providers/github", service_account: <email> }`.
An existing provider whose condition names another repository is drift, not changed:
`[account] the provider github already serves <other> — remove it in the Cloud console, or use that repository`.

**Tests:** `plan_has_the_pool_the_provider_and_the_grant_and_no_key_when_federation_is_wanted`;
`provider_condition_names_exactly_the_repository_when_federation_is_set_up`
(`attributeCondition == "assertion.repository == \"acme/app\""`);
`grant_keeps_the_existing_bindings_and_the_etag_when_the_policy_is_set`;
`grant_is_none_when_the_binding_is_already_there`;
`plan_is_an_account_error_when_the_provider_serves_another_repository`;
`bootstrap_is_a_usage_error_before_any_request_when_the_repository_is_not_owner_slash_name` (`acme`, `acme/app"`, `a/b/c`).

- [ ] Tests, implementation.
- [ ] Commit: `feat(cloud): set up workload identity for a github repository`.

### Task 13: The account commands' tree, and `developer use`

**Files:** Create `crates/droidless-cli/src/commands/{auth,developer,cloud,api}.rs`, `developer_test.rs`. Modify `cli.rs`, `registry.rs`; `crates/droidless-core/src/config.rs`, `config_test.rs`.

**Interfaces:**

```rust
// droidless-core
impl UserConfig { pub fn set_developer(dirs: &Dirs, id: &str, random: &dyn Random) -> Result<()>; }
// droidless-cli: Commands gains Auth(AuthArgs), Developer(DeveloperArgs), Cloud(CloudArgs), Api(ApiArgs)
pub(crate) enum AuthCommand { #[command(name = "service-account", subcommand)] ServiceAccount(ServiceAccountCommand), Status }
pub(crate) enum ServiceAccountCommand { Import(SaImportArgs), List, Create(BootstrapArgs), Revoke(SaRevokeArgs) }
pub(crate) enum CloudCommand { Bootstrap(BootstrapArgs) }
pub(crate) enum DeveloperCommand { Use { id: String, #[command(flatten)] dry: DryRun } }
```

Registry: `auth service-account list`, `auth status`, `developer use`: `Never`;
`auth service-account import`, `auth service-account create`, `auth service-account revoke`,
`cloud bootstrap`, `api`: `MayAsk`. Handlers other than `developer use` are stubs until Tasks 14 to 17.

**Rules** (ruling 3). `set_developer` never serialises the config. It reads `config.yml` as text
and: no file → writes `developer: "<id>"` and a newline; exactly one line at column 0 matching
`developer:` → replaces that line, keeping a trailing comment; none → appends the line (after a
newline if the file does not end with one). Then it parses the result with `UserConfig::parse`
and requires `developer == id`; if that fails, or `developer` appears twice, or only inside a flow
mapping, nothing is written:
`[config] <path>: droidless cannot place the developer line in this file — add developer: "<id>" yourself`.
It writes with `fs::write_atomic`. `developer use <id> [--dry-run]`: 1 to 32 digits, else
`[usage] a developer ID is the number in your Play Console URL`. JSON: `{"developer":"…","dryRun":false}`.

**Tests:**

| Test | Assert |
|---|---|
| `set_developer_keeps_every_other_line_and_comment_when_the_file_has_them` (`config_test.rs`) | `# mine\nsecrets:\n  backend: vault  # here\n` → the same bytes plus `developer: "123"\n` |
| `set_developer_replaces_the_one_line_when_it_exists` | `developer: "1" # old\nunlock: {}\n` → `developer: "123" # old\nunlock: {}\n` |
| `set_developer_creates_the_file_when_there_is_none` | |
| `set_developer_writes_nothing_and_names_the_line_when_the_file_cannot_take_it` | `{developer: "1"}` (flow mapping): `Stage::Config`; the bytes are unchanged; the text has `developer: "123"` |
| `use_writes_the_developer_when_it_is_a_number`; `use_writes_nothing_when_it_is_a_dry_run`; `use_is_a_usage_error_when_the_id_is_not_digits` | (`developer_test.rs`, `run_with`) |

- [ ] Tests, implementation; `registry_test` passes with the new commands.
- [ ] Commit: `feat(cli): add the account commands and choose the developer`.

### Task 14: `auth service-account import | list`

**Files:** Modify `crates/droidless-cli/src/commands/auth.rs`; create `auth_test.rs`.

**Interfaces:** `pub(crate) struct SaImportArgs { #[arg(long, value_name = "PATH")] file: PathBuf, #[arg(long)] no_verify: bool, #[arg(long)] delete_file: bool, #[command(flatten)] dry: DryRun }`

**Rules:**
- `import`: a developer is required:
  `[usage] which developer account is this key for? — pass --developer <id>, or run droidless developer use <id>`.
  The file is read with `fs::read_secret`; `service_account` goes through `ServiceAccountKey::parse`,
  `external_account` through `ExternalAccount::parse`. Unless `--no-verify`, one token is asked for
  `https://www.googleapis.com/auth/androidpublisher`; a refusal stops the import. The entry is
  `DROIDLESS_SERVICE_ACCOUNT@<developer>`, kind `service-account`, fields `clientEmail`, `keyId`,
  `projectId`, `type`, put through `account_store()`. Replacing and deleting the file follow plan
  2a's `secrets import`. JSON:
  `{"clientEmail":"…","deletedFile":false,"dryRun":false,"keyId":"…","name":"…","projectId":"…","replaced":false,"verified":true}`.
- `list`: the entries of kind `service-account`, from metadata alone:
  `{"serviceAccounts":[{"clientEmail":"…","created":"…","developer":"…","keyId":"…","name":"…","projectId":"…","type":"service_account"}]}`.

**Tests** (`run_with`; `MemoryStore`; `ScriptedTransport` as `Seams.transport`; `service_account_json`):

| Test | Assert |
|---|---|
| `import_verifies_then_stores_the_key_under_the_developer_when_google_accepts_it` | the entry `…@123` with `clientEmail`, `keyId: kid1`; one token request; `verified: true` |
| `import_stores_nothing_when_google_refuses_the_key` | exit 20 |
| `import_asks_google_nothing_when_told_not_to_verify` | `verified: false` |
| `import_is_a_usage_error_when_no_developer_is_known` | |
| `import_is_a_config_error_when_the_key_names_another_token_endpoint` | exit 10; nothing sent |
| `import_is_exit_20_when_the_store_refuses_the_key` | `fail_puts(true)`: `[account]` |
| `no_stream_shows_the_private_key_when_a_key_is_imported_verbosely` | |
| `list_shows_the_accounts_without_opening_a_secret_when_the_vault_is_locked` | |

- [ ] Tests, implementation.
- [ ] Commit: `feat(cli): import and list service accounts`.

### Task 15: `api`

**Files:** Modify `crates/droidless-cli/src/commands/api.rs`; create `api_test.rs`, `crates/droidless-cli/tests/api.rs`.

**Interfaces:** `pub(crate) struct ApiArgs { #[arg(value_name = "METHOD")] method: String, #[arg(value_name = "PATH")] target: String, #[arg(long)] paginate: bool, #[arg(long, value_name = "FILE")] input: Option<String>, #[command(flatten)] dry: DryRun }`

**Rules**, in this order:
1. The method is `GET`, `POST`, `PUT`, `PATCH` or `DELETE` in any case, else exit 64. The target
   goes through `api_url`: a refused host is exit 64 **before** a credential is looked for.
2. `--input <file>` is the JSON body; `-` reads the command's input; not JSON: `[usage] <file> is not JSON`.
   `--paginate` is for `GET` only.
3. A method that changes something: `--dry-run` prints `{"dryRun":true,"method":"POST","url":"…"}`
   and sends nothing. `DELETE` asks `Send DELETE <path>?` first.
4. The request goes through `Context::api()` with the scope `api_url` gave.
5. A 2xx: a JSON body is printed through `render_json` in both modes (Google's field names kept);
   with `--paginate`, one array of every page's document; an empty body prints `{}`. A body that
   is not JSON is written as it is, and under `--json` is `[account] the answer is not JSON — leave out --json`.
6. Anything else: `api_error`, exit 20.

**Tests** (`api_test.rs`: `run_with`, `ScriptedTransport`, `DROIDLESS_SERVICE_ACCOUNT` = `service_account_json(…)`):

| Test | Assert |
|---|---|
| `api_refuses_a_foreign_host_before_any_token_is_made` | exit 64; nothing sent |
| `api_prints_the_answer_with_sorted_keys_when_google_answers_json` | `{"b":1,"a":2}` → `{\n  "a": 2,\n  "b": 1\n}\n` |
| `api_sends_the_file_as_the_json_body_when_input_is_given`; `api_prints_every_page_in_one_array_when_paginating` | |
| `api_is_exit_20_with_googles_reason_when_refused` | stderr starts `[account] GET /androidpublisher/v3/`; stdout empty |
| `api_sends_nothing_when_a_post_is_a_dry_run`; `api_is_exit_23_when_a_delete_would_ask_under_no_input` | |
| `api_is_a_usage_error_when_the_method_is_unknown_or_paginate_is_not_a_get` | |

`tests/api.rs` (the body is the decision; the file is `#![cfg(feature = "test-endpoint")]`):

```rust
#[test]
fn api_get_answers_with_the_document_when_run_as_ci_runs_it() {
    // Arrange
    let server = LoopbackServer::start();
    server.then(200, &[("content-type", "application/json")], br#"{"access_token":"t0k","expires_in":3600}"#);
    server.then(200, &[("content-type", "application/json")], br#"{"id":"1","expiryTimeSeconds":"9"}"#);
    let home = tempfile::tempdir().unwrap();
    let key = home.path().join("key.json");
    std::fs::write(&key, droidless_testkit::service_account_json("sa@p1.iam.gserviceaccount.com")).unwrap();
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    droidless.env_clear().env("HOME", home.path()).env("APPDATA", home.path()).env("LOCALAPPDATA", home.path())
        .env("DROIDLESS_SERVICE_ACCOUNT_FILE", &key).env("DROIDLESS_NO_SECRET_STORE", "1")
        .env("DROIDLESS_TEST_ENDPOINT", server.endpoint())
        .args(["--verbose", "api", "GET", "/androidpublisher/v3/applications/com.example/edits/1"]);
    // Act
    let output = droidless.output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "{\n  \"expiryTimeSeconds\": \"9\",\n  \"id\": \"1\"\n}\n");
    let received = server.received();
    assert_eq!(received[0].target, "/oauth2.googleapis.com/token");
    assert_eq!(received[1].target, "/androidpublisher.googleapis.com/androidpublisher/v3/applications/com.example/edits/1");
    assert!(received[1].headers.contains(&("authorization".to_string(), "Bearer t0k".to_string())));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("> GET ") && !stderr.contains("t0k") && !stderr.contains("PRIVATE KEY"));
}
```

(On Windows the test also passes `SystemRoot` from the real environment.)

- [ ] Tests, implementation.
- [ ] Commit: `feat(cli): add the raw api command for google play's hosts`.

### Task 16: `cloud bootstrap`, `auth service-account create | revoke`

**Files:** Modify `crates/droidless-cli/src/commands/{cloud,auth}.rs`, `auth_test.rs`; create `cloud_test.rs`.

**Interfaces:**

```rust
pub(crate) struct BootstrapArgs { #[arg(long, value_name = "ID")] project_id: String, #[arg(long, value_name = "PARENT")] parent: Option<String>,
    #[arg(long, value_name = "ID", default_value = "droidless")] account_id: String, #[arg(long, value_name = "OWNER/REPO")] github: Option<String>, #[command(flatten)] dry: DryRun }
pub(crate) struct SaRevokeArgs { #[command(flatten)] dry: DryRun }
pub(crate) fn bootstrap(args: &BootstrapArgs, always_new_key: bool, ctx: &mut Context<'_>) -> Result<()>;
```

**Rules:**
- A developer is required (Task 14's usage error).
- `Wanted`: `--github` → `Github`; else `Key` when `always_new_key` or the store has no
  `DROIDLESS_SERVICE_ACCOUNT@<developer>`; else `Nothing`. `auth service-account create --github`:
  `[usage] a workload identity has no key to store — use droidless cloud bootstrap --github`.
- **No Cloud login** (`cloud_login()` is `None`): print `by_hand(…)` as the plan, every step
  `manual`, then how to give a login (`gcloud auth application-default login`, or
  `DROIDLESS_GCLOUD_ACCESS_TOKEN`), and that `droidless auth service-account import` takes the key
  made by hand. Exit 0 under `--dry-run`; otherwise
  `[account] no Google Cloud login was found — do the steps above by hand, or log in and run it again`, exit 20.
- With a login, in this order: `Cloud::plan`; print it (human: `+ create project p1`,
  `= service account … exists`, `! invite … to Play [web, by hand]`, and a line when a new key
  will be made and stored); `--dry-run` stops here. When a key is wanted: `account_store()` now,
  and for the vault `vault().data_key()`, so a store that cannot take the key stops the command
  before Google makes one. Ask once: `Make these changes in the Google Cloud project <id>?`.
  `Cloud::apply`. The key goes to `store_or_rescue` (the same store instance: the passphrase was
  asked once) as `DROIDLESS_SERVICE_ACCOUNT@<developer>`. For `Github`, print
  `DROIDLESS_WIF_PROVIDER=…` and `DROIDLESS_WIF_SERVICE_ACCOUNT=…`. Always end with the invitation checklist.
- JSON: `{"developer":"…","done":[…Step…],"dryRun":false,"federation":null,"left":[…],"plan":{…Plan…},"stored":"DROIDLESS_SERVICE_ACCOUNT@123"}`.
  When `apply` fails, `done` and `left` are printed as messages before the error.
- `revoke [--dry-run]`: the developer's entry. A `service_account`: ask
  `Delete the key <keyId> of <clientEmail> at Google and remove it from the store? It cannot be undone.`;
  `Cloud::delete_key` with the Cloud login (a key Google no longer has counts as deleted; no login
  is the `[account]` error above with the console page for the key); then `remove`. If Google
  refuses, the entry stays. An `external_account` entry is only removed from the store, after its
  own question. JSON: `{"deletedAtGoogle":true,"dryRun":false,"keyId":"…","name":"…","removed":true}`.

**Tests** (`run_with`; `DROIDLESS_GCLOUD_ACCESS_TOKEN=tok` unless stated; `ScriptedTransport`; `MemoryStore`):

| Test | Assert |
|---|---|
| `bootstrap_prints_the_plan_and_changes_nothing_when_it_is_a_dry_run` | only reads; `dryRun: true`; the invitation has `web: true, checked: false` |
| `bootstrap_prints_the_steps_by_hand_when_there_is_no_cloud_login` | no token variable, an empty home: under `--dry-run` exit 0 and every step `manual`, nothing sent; without it exit 20 after the same plan |
| `bootstrap_is_exit_23_and_creates_nothing_when_it_would_ask_under_no_input` | only reads sent |
| `bootstrap_stores_the_new_key_under_the_developer_when_confirmed` | `--yes`; the entry holds the decoded key; `stored` in JSON; the key is on neither stream |
| `bootstrap_asks_the_passphrase_once_when_it_stores_a_new_key` | `secrets.backend: vault`, a real vault in the `TempDir`: `ScriptedPassphrase::asked().len() == 1` |
| `bootstrap_creates_nothing_at_google_when_the_vault_cannot_be_unlocked` | a wrong passphrase: exit 20; no `POST` sent |
| `bootstrap_rescues_the_key_to_a_private_file_when_the_store_fails_after_google_made_it` | `fail_puts(true)`: exit 20; stderr names a `droidless-rescued-…` file and `droidless secrets import`; the file holds the key |
| `bootstrap_makes_no_key_when_the_store_already_has_one_for_the_developer` | no `…/keys` request |
| `bootstrap_prints_the_two_ci_variables_when_github_is_wanted` | |
| `create_is_a_usage_error_when_github_is_given` | |
| `revoke_deletes_at_google_then_removes_the_entry_when_confirmed`; `revoke_keeps_the_entry_when_google_refuses`; `revoke_is_exit_23_without_a_terminal_and_no_yes`; `revoke_sends_nothing_when_it_is_a_dry_run` | |

- [ ] Tests, implementation (`droidless-cli` gains `droidless-cloud`).
- [ ] Commit: `feat(cli): bootstrap the cloud project and create or revoke a key`.

### Task 17: `auth status`

**Files:** Modify `crates/droidless-cli/src/commands/auth.rs`, `auth_test.rs`.

**Rules:** it never prompts, opens no secret and sends no request. JSON:

```json
{
  "credential": { "clientEmail": "sa@p1.iam.gserviceaccount.com", "keyId": "kid1", "kind": "service-account", "origin": "store" },
  "developer": "123",
  "held": [],
  "session": null,
  "store": { "adapter": "vault", "locked": true }
}
```

`credential`: from `DROIDLESS_SERVICE_ACCOUNT` or `_FILE` when set (parsed for its email; origin
`environment` or `file`); `{"clientEmail":<DROIDLESS_WIF_SERVICE_ACCOUNT>,"kind":"workload-identity","origin":"github"}`
when `DROIDLESS_WIF_PROVIDER` is set; else the store entry's metadata; else `null`. `held` is
`KeyCache::held`. `session` is `null` until milestone 6. Under `DROIDLESS_NO_SECRET_STORE=1`,
`store` is `null`. Human: one line per fact; with no credential,
`No API credential. Run droidless auth service-account import, or droidless auth service-account create.`

**Tests:** `status_reports_the_stored_account_without_asking_when_the_vault_is_locked`
(`origin == "store"`, `store.locked == true`, nothing sent); `status_prefers_the_variable_when_ci_gives_the_key`
(`origin == "file"`, `store == null`); `status_says_how_to_get_a_credential_when_there_is_none`;
`status_shows_no_key_material_when_printed`.

- [ ] Tests, implementation.
- [ ] Commit: `feat(cli): say which credential and unlock are in use`.

### Task 18: Docs, the roadmap line and the acceptance record

**Files:** Create `docs/credentials.md`, `docs/cloud.md`, `docs/api.md`, `docs/acceptance-m2.md`. Modify `docs/security.md`, `docs/secrets.md`, `docs/README.md`, `docs/architecture.md`, `AGENTS.md`, `docs/superpowers/plans/2026-11-30-roadmap.md`.

- [ ] **`docs/credentials.md`** ("you" form, short sentences): the three credentials of the spec
  and where each is kept; `auth service-account import`, `list`, `create`, `revoke`, `auth status`,
  `developer use`, each with an example, its JSON shape (Tasks 13, 14, 16, 17) and exit codes
  (0, 10, 20, 23, 64; a store failure here is 20); the order a credential is found in (Task 10);
  CI: the variable, the `_FILE` variable, and workload identity on GitHub Actions with a whole
  workflow snippet (`permissions: id-token: write`, the two `DROIDLESS_WIF_*` variables, no
  secret) and a `credential_source` file for other runners; that GitHub Enterprise Server is not
  supported; and, until the acceptance run says otherwise, the sentence
  `Workload identity has not yet been run against Google by the maintainers.`
- [ ] **`docs/cloud.md`**: what `cloud bootstrap` makes, with `--dry-run` output; the ways to give
  it a Cloud login, and the quota-project 403 with its fix; the same steps by hand in the Cloud
  console (what the command prints with no login), ending in `auth service-account import`; the
  Play invitation as a checklist with the Console link, the permissions each group of droidless
  commands needs, and how to check it; the organisation policy that forbids keys, and `--github`.
- [ ] **`docs/api.md`**: `droidless api`, the four hosts and why no other, `--paginate`,
  `--input`, `--dry-run`, the question before a `DELETE`, examples (open an edit, read it, delete
  it), the JSON output rule, exit codes (0, 20, 23, 64).
- [ ] **`docs/security.md`**: "Network" (rustls only, Mozilla's roots compiled in, the full host
  list, no redirect followed, no proxy, what `--verbose` shows and never shows; that the
  `test-endpoint` feature exists for tests and is not in a release); "Tokens" (in memory only, an
  hour, never written; a person's Cloud login is read and not kept; what a service-account key can
  do, and that workload identity leaves no key to steal). **`docs/secrets.md`**: the entry
  `DROIDLESS_SERVICE_ACCOUNT@<developerId>` and the rescue file of a new key.
- [ ] **`docs/architecture.md`**: "Exists" yes for the three new crates; this plan's dependency
  line. **`AGENTS.md`**: rows for an HTTP call, a token source, a Cloud call, a scripted response
  or the loopback server; golden rule 13, **HTTP only through `droidless-http`; no test reaches
  the network** (lanekeep `http-confined`, restricted calls). Link the new pages from `docs/README.md`.
- [ ] **The roadmap** (ruling 5): in `docs/superpowers/plans/2026-11-30-roadmap.md`, Milestone 10,
  append to "Settle first": `how the release build proves it was made without the test-endpoint feature (a check that the string DROIDLESS_TEST_ENDPOINT is absent from each released binary).`
- [ ] `just check` passes. Commit: `docs: explain credentials, the cloud bootstrap and the api command`.
  Open the pull request `feat: add google credentials, the cloud bootstrap and the api command`. The owner merges it.
- [ ] **The owner, by hand, on his Mac, after the merge: the acceptance run of milestone 2.**
  Prerequisite: a service account invited to the developer account with access to the test app.
  Record each line in `docs/acceptance-m2.md` (the scope line, a `# | Criterion | Result` table,
  the steps run, what was not checked), in its own pull request
  `docs: record the milestone 2 acceptance run`, linked from `docs/README.md`:
  1. CI: `system-store` green on four runners.
  2. `droidless auth service-account import --file key.json --developer <id>`: verified, stored in the Keychain.
  3. `droidless api POST /androidpublisher/v3/applications/<test app>/edits`, then `GET` and
     `DELETE` of that edit: 200 each. (The first TLS handshake droidless ever makes: CI's test endpoint is plain HTTP.)
  4. `secrets migrate --to vault`, then `droidless session -- sh -c 'droidless api GET …; droidless api GET …'` asks the passphrase once.
  5. `droidless cloud bootstrap --project-id <a scratch project> --dry-run` lists real state, with
     the Cloud login from `gcloud auth application-default login` (this checks the quota-project
     path); applying it is recorded as run or not run.
  6. Workload identity: either one run of `droidless api GET …` in a scratch GitHub repository
     after `cloud bootstrap --github`, recorded with its outcome (then remove the sentence from
     `docs/credentials.md`); or the line `federation has never run against Google`, and the
     sentence stays.
  7. Not checked: Windows against the real account (milestone 10).
