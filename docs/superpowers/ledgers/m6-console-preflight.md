# Pre-flight conflict scan: plan 6 (the Play Console steps), tasks 1 to 22

Plan: `docs/superpowers/plans/2026-12-03-m6-console.md` (955 lines: D1–D10, Global Constraints,
Review Focus, Tasks 1–22). Binding: the design `docs/superpowers/specs/2026-12-03-m6-console-automation-design.md`
(cited "design L…"), then the main spec. Branch `m6/console` at `49c9f27`, read 2026-12-03. Nothing
in the plan or the code was changed. Checked against: `droidless-core/src/{error,process,os,env,dirs,fs,interaction}.rs`;
`droidless-sys/src/{lib,unix,cleanup}.rs` and its `Cargo.toml`; `droidless-testkit/src/process.rs`;
`droidless-store/src/{web,build,plan,push,pull,submit,preflight}.rs`, `provision/{plan,apply}.rs`;
`droidless-manifest/src/{app,parts,layout}.rs`; `droidless-cli/src/{cli,registry,context}.rs`,
`commands/{auth,store,provision,live_check}.rs`; `droidless-cloud/src/checklist.rs`;
`droidless-secrets/src/resolve.rs`; `lanekeep.json`, `lanekeep/selftest.sh`,
`lanekeep/rules/{secret-fields,test-naming,approved-dependencies,unsafe-confined,http-confined}.rule.ts`;
`docs/{automate,credentials,config,architecture}.md`; `spike/console:docs/research/console-session.md`.

Present and matching: `Stage::{WebSession, ConsoleShape, Account}` with 24/25/20 and label `web`
(`error.rs:44–66`), the error test table (`error_test.rs:4–22`); `Command`, `Streams::{Inherited, Null}`,
`check_spawn_streams`, `EnvPolicy::Tool` (`process.rs`); `droidless_sys::unix` is `pub` and holds
`pre_exec` precedent `own_session` (`unix.rs:103`); `Os::current`, `Env::{get, os}`, `Dirs::{data, state, cache}`;
`fs::{is_executable_file, create_private_dir, remove_tree, write_atomic}`; `WebStep{title, steps, console,
verify}`, `WebStep::refusal`, `console_url`, `ConsolePage` (`web.rs`); `WebPart` and `Parts::web`
(`parts.rs`); `AppFile.{category, tags, declarations}` (`app.rs:28–38`); `NotChecked`, `FieldChange`,
`StorePlan` (`plan.rs`); `Resolver::resolve(base, Option<&str>)` (`resolve.rs:69`); `Interaction{yes,
no_input, terminal}`; `Context::finish` (`context.rs:513`); `cleanup::{watch_group, forget_group}`;
`live-check` already hidden (`cli.rs:125`); `sha2` already a workspace dependency.

## 1. Pairs of tasks that share a file or an interface

| Pair | Produced vs consumed | Agree? |
|---|---|---|
| 1 ↔ 9 | `Stage::WebWrite` (26) → `write_verified` | Yes |
| 1 ↔ 8 ↔ 22 | research doc: copied (1), "On the wire/Forms/Settled" (8), final (22) | No: 1.5's shapes have no source in the repo (F19) |
| 1 ↔ 22 | the main spec: exit table + credentials (1), Commands table (22) | Yes; `docs/automate.md` exit table left out (F28) |
| 2 ↔ 5 | `DevtoolsPipe`, `spawn_with_devtools_pipe`, `then_piped` → `Browser::launch` and its test | Partly: close "waits up to 5 s" needs a `try_wait` `Child` lacks (F4); browser not watched on kill (F3) |
| 2 ↔ other runners | the new trait method vs `Scrubbing` and three test runners | No (F2) |
| 2 ↔ 21 | Windows branch refuses until 21 adds `devtools_handles` | Yes; sys returns `io::Result` (F30) |
| 3 ↔ 5, 8 | `find_browser`, `BrowserPath` → launch, `Session::open` | Yes; symlink rule wrong (F9) |
| 4 ↔ 5 | `Cdp::call` (blocking) → `navigate` 60 s, `wait_download`, `close` 5 s | No: no timeout path without `recv_timeout` (F4) |
| 5 ↔ 7 | `Page`, `ScriptedPage`, `call_with_secret` → `PageConsole`, `fill_secret` | Partly: the secret rides in a `serde_json::Value` (F5); `wait_until` has no `what` (F30) |
| 6 ↔ existing code | `console-confined` vs `play.google.com/console` literals | No (F1) |
| 6 ↔ 7 | rule allows `crates/droidless-console/` before 7 creates it; refuses `:contains(` there | Yes |
| 7 ↔ 8 | `PageConsole::new(…, saved: Control, …)` → `Session`; `saved` comes from 8.5 | No: 8.1 needs 8.4/8.5 output (F7) |
| 7 ↔ 9 ↔ 20 | `Console::present -> bool` → `probe` → live-check "fallbacks" | No (F17) |
| 8 ↔ existing `auth` | "Create `commands/auth.rs`"; status JSON gains `console` | No: file exists; `session: null` already shipped (F8) |
| 8 ↔ 13, 15–20 | `Context::console() -> Session` → CLI tests with `ScriptedConsole` | No: no seam (F6) |
| 9 ↔ 10–19 | `Operation`, `app_id`, `write_verified`, `checklist() -> WebStep` | Yes (console depends on store) |
| 10 ↔ 19 | `apps create` called from `provision apply` | No: apply stops on the app blocker first (F15) |
| 11 ↔ 12 | `Declarations`, `AppAccess`, `Login`, `ContentRating` | Partly: `password_secret` refused by lanekeep (F10); `ContentRating` fields undefined in 11 (F35) |
| 11 ↔ 13 | typed `declarations` → `WebState::Declarations` | Yes; `app_test.rs:73`, `parts_test.rs:98` break (F35) |
| 12 ↔ 13 | 12's `push_*` tests → 13's web push | No: 12 tests a push 13 builds (F12); flags never added (F22) |
| 13 ↔ 14 | `ConsoleWebParts` "with the ops of 11, 12 and 14" | No: 14 comes after 13 (F12) |
| 13 ↔ store | `web_changes` (D4) vs `is_empty`, `PullItem.part`, pull's app.yml path | No (F13) |
| 13/14 ↔ manifest | `WebState::Settings{category, tags}` vs `WebPart::Settings` held by `type`, `managedPublishing` | No (F14) |
| 14 ↔ D6 | tag cache written "by every tag-list read" (an `Operation::read`) | Partly: ops have no dirs or `Random` (F36) |
| 15 ↔ store.rs | Console download → `play/data-safety.csv` | Partly: skips `--from`'s checks (F26) |
| 16 ↔ cli.rs | `testers add --list` vs required `GROUP` | No (F27) |
| 17 ↔ submit.rs | `release submit` "calls `send`" from `waits()` | No: store cannot call console (F15) |
| 18 ↔ cli.rs | `users invite --service-account [--app]` vs global `--app`, required `EMAIL` | No (F18) |
| 19 ↔ store checklists | ops' `checklist()` "moved" vs store's no-session use | No (F16) |
| 20 ↔ live_check.rs | `Check{id: &'static str}` ← `"web:<op>"` | Partly (F31) |
| 22 ↔ docs | `config.md` for app.yml keys; `credentials.md`; `automate.md` | No (F28) |

## 2. Each task against itself and the code

| Task | Agrees? |
|---|---|
| 1 | Mostly. Step 5 copies shapes "from the design", which holds none (F19). |
| 2 | No. A required trait method breaks four implementors not in Files (F2); spawned browser unwatched (F3); dup2 order (F30). |
| 3 | No. `find_browser_skips_a_symlinked_program…` contradicts `fs::is_executable_file` and Linux PATH links (F9). Workspace entry missing from Files (F35). |
| 4 | Mostly. `call_keeps_events_that_arrive_before_the_answer` lacks `_when_` (F11); no timeout (F4). |
| 5 | No. 5 s close needs `try_wait` (F4); secret in `Value` (F5); `wait_until` has no `what`, `Page.enable` unnamed (F30). |
| 6 | No. Step 4 "clean" cannot hold: 1 production + 6 test files hit the rule; rule not registered in either `lanekeep.json`; one good file cannot prove the allow paths (F1). |
| 7 | Mostly. `ConsoleAction::FillSecret(&'static str)` refused by secret-fields (F10); dialogs (F20); fixtures/CI (F24, F25). |
| 8 | No. "Create auth.rs" (exists, F8); Step 1 needs Steps 4–5 (F7); no CLI seam (F6); `Session::open` has no `Messages` (F32). |
| 9 | Mostly. `probe_lists_missing_controls_without_pressing_anything` lacks `_when_` (F11); `apps list --web` untested, unit variant (F34). |
| 10 | Mostly. No Files block; `create_refuses_without_every_accept_name` (F11); provision path (F15). |
| 11 | No. `password_secret: Option<String>` (F10); three names lack `_when_` (F11); ops modules and tests files absent from Files (F35). |
| 12 | No. Three `push_*` tests before the push exists (F12); `--accept iarc-terms`, `--resend-*` never reach `cli.rs` (F22); rating hash has no dirs (F36); `content-rating.yml` has no layout slot (F39). |
| 13 | No. Uses 14's ops (F12); D4 gaps (F13); Settings keys (F14); no console seam for its CLI tests (F6). |
| 14 | No. `tag_slug("Maps & Navigation") = maps-navigation` vs the design's `maps-and-navigation` (F21); one name lacks `_when_` (F11). |
| 15 | Mostly (F26). |
| 16 | No. `GROUP` required; registry lines unnamed; three names lack `_when_`; "before opening" vs a read-returned ISO list (F27, F11). |
| 17 | No. `submit` lives in store (F15); two names lack `_when_` (F11). |
| 18 | No. `--app` clash and `EMAIL` required (F18); two names lack `_when_` (F11); permission set not concrete (F38). |
| 19 | No. Blockers stop apply before create/invite (F15); "moved" checklists (F16); "existing test" `apply_prints_checklists_when_no_session_is_held` does not exist (F33). |
| 20 | Mostly. Fallbacks unreportable (F17); `Check.id` (F31). |
| 21 | Yes, given F30's `io::Result`. |
| 22 | Mostly (F28). |

## 3. Findings

Counts: **0 plan-breaking, 22 must-amend, 18 minor.** Each: what is wrong — ruling (plan text) — cost if wrong.

1. **Must-amend.** Task 6. The rule refuses `play.google.com/console` outside two crates with one
   exception (`store/web.rs`), but `droidless-cloud/src/checklist.rs:27` holds it in a format string,
   and so do `cloud/checklist_test.rs:75`, `cli/commands/{integrity,release,notifications}_test.rs`,
   `store/{web,preflight}_test.rs`. The rule is also not added to `lanekeep.json:131–138` or
   `lanekeep/fixtures/lanekeep.json`, and `good/console-confined.rs` (one file) cannot exercise path
   allows; the precedent is folder cases (`good/http-confined/crates/droidless-http/…`). — Ruling: the
   host `play.google.com/console` is allowed in `store/web.rs`, `cloud/checklist.rs` and `**/*_test.rs`
   (checklist links); `clients6.google.com` and DevTools method names keep the two-crate rule
   everywhere. Files add both `lanekeep.json`s; fixtures are folders `bad|good/console-confined.<case>/crates/…`,
   one bad case per refused pattern with an `.expect`. — Cost: Step 4 cannot be green.
2. **Must-amend.** Task 2. `ProcessRunner` (`process.rs:200–205`) is implemented by `Scrubbing`
   (`:228`), `ScriptedProcessRunner`, and test runners `core/process_test.rs:621`,
   `secrets/helper_test.rs:83`, `agent/client_test.rs:179`. — Ruling: the new method has a default
   body refusing with `Stage::Run` "{program} cannot be given a devtools pipe"; `SystemProcessRunner`
   and `ScriptedProcessRunner` override it; `Scrubbing` forwards it (scrubbed). — Cost: three crates
   stop compiling, or scrubbing is bypassed for the browser.
3. **Must-amend.** D8, Task 5. `Drop` kills the browser on every path but not on SIGINT/SIGTERM: a
   spawned child is not registered with `cleanup::watch_group` (only `run` calls `started`,
   `context.rs:78–82`), so a Ctrl-C leaves headless Chrome holding the profile lock and the next
   command's Chrome hands off and exits ("the browser closed"). — Ruling: `spawn_with_devtools_pipe`
   calls `hooks.started(pid)`; `Browser::close`/`Drop` call `hooks.ended`. Test in Task 5:
   `launch_registers_the_browser_for_cleanup_when_spawned`. — Cost: a stuck profile after any interrupt.
4. **Must-amend.** Tasks 4–5. `Cdp::call` reads the pipe blocking, yet `navigate` (60 s),
   `wait_download` and `close` (5 s) need deadlines; `recv_timeout` is refused outside `process.rs`
   (`lanekeep.json:125`) and `Child` has no `try_wait` (`process.rs:193–198`). — Ruling: Cdp reads on
   one thread into an `mpsc` channel; waits poll `try_recv` every 50 ms through `Sleeper` against
   `Clock::monotonic`; `Child` gains `try_wait(&mut self) -> Result<Option<i32>>` (real child and
   `ScriptedChild`; default `Ok(None)`). Tests: `navigate_refuses_when_no_load_comes_in_60_s` (fake clock).
   — Cost: a hung Chrome hangs droidless forever, or a lanekeep failure.
5. **Must-amend.** Task 5 `call_with_secret`. Building `Runtime.callFunctionOn` params as a
   `serde_json::Value` copies the password into an unzeroized `String`; `Secret` cannot serialise by
   design. — Ruling: `Cdp::call_secret(session, method, params, at: &str, secret: &Secret)` writes the
   frame into a `Zeroizing<Vec<u8>>`, splicing the JSON-escaped secret at `at`; test
   `call_secret_sends_the_value_only_in_the_frame_when_filling`. — Cost: the reviewer password left in freed memory.
6. **Must-amend.** Tasks 8, 13, 15–20. `Context::console() -> Result<Session>` is concrete and `Seams`
   (`context.rs:39–67`) has no browser seam, so CLI tests cannot use `ScriptedConsole`; and
   `Session::with_page(ScriptedPage)` implies a generic `Session<P>` the plan never declares. —
   Ruling: `Context::console(&mut self, step: &WebStep) -> Result<Box<dyn Console>>`; `Seams` gains
   `console: Option<Arc<dyn Fn() -> Result<Box<dyn Console>> + Send + Sync>>` (`None` = real);
   `Home::with_console(ScriptedConsole)`; `Session` holds `PageConsole<Box<dyn Page>>`; drop the
   name `console_or` and refuse with `step.refusal(…)`. — Cost: every CLI test of Tasks 13–20 needs a real browser.
7. **Must-amend.** Task 8. Step 1 implements `Session::login` reading "the developer list" and
   `PageConsole::new(…, saved: Control, …)`, whose shapes come from Steps 4–5. — Ruling: Step 1 covers
   the session file, login by URL only (one developer, from `/developers/\d+/`), logout and status;
   new Step 5b, after "Forms", adds the developer-list read and the saved signal with
   `login_lists_every_reached_developer_when_the_list_is_read`. — Cost: TDD against an invented shape.
8. **Must-amend.** Task 8. `commands/auth.rs` exists (707 lines, `status` at :625); `auth status --json`
   already ships `"session": null` (`auth.rs:698`, `docs/credentials.md:204`, `auth_test.rs:991`);
   `AuthCommand::Status` is a unit variant (`cli.rs:283`). — Ruling: "Modify"; the console state fills
   `session: {held, developers, signedIn, lastWorked}` (no new `console` key); `Status(StatusArgs{check})`;
   docs/credentials.md updated. — Cost: two keys for one thing in a documented JSON.
9. **Must-amend.** Task 3. "Skips a symlinked program" contradicts `fs::is_executable_file`
   (`fs.rs:134`, follows links, precedent `secrets/helper.rs:90`), and distro Chrome on PATH is a
   link (`/usr/bin/google-chrome → /etc/alternatives/…`). — Ruling: follow links like `helper.rs`;
   replace the test with `find_browser_follows_a_linked_program_when_path_holds_a_symlink`. Golden
   rule 12 governs files droidless reads/writes, not a program it starts. — Cost: no browser found on most Linux.
10. **Must-amend.** Tasks 7, 11. lanekeep `secret-fields` refuses `Login.password_secret: Option<String>`
    (name ends in `secret`) and `ConsoleAction::FillSecret(&'static str)` (tuple variant snake-cases to
    `fill_secret`). — Ruling: `password_entry: Option<String>` with `#[serde(rename = "passwordSecret")]`;
    `ConsoleAction::FillHidden(&'static str)`. — Cost: `just check` red.
11. **Must-amend.** Test names without `_when_` (lanekeep `test-naming`): T4 `call_keeps_events_that_arrive_before_the_answer`;
    T9 `probe_lists_missing_controls_without_pressing_anything`; T10 `create_refuses_without_every_accept_name`;
    T11 `parse_refuses_an_unknown_declaration_key`, `validate_refuses_an_unknown_financial_feature_naming_the_allowed_ones`,
    `read_maps_1_to_no_ads`; T14 `tag_slug_turns_maps_and_navigation_into_maps_navigation`; T16
    `lists_create_confirms_the_expected_dialog_only`, `add_list_reads_back_the_list_on_the_track`,
    `countries_set_refuses_an_unknown_code_before_opening`; T17 `send_refuses_under_no_input_without_yes`,
    `send_prints_pending_changes_before_asking`; T18 `invite_takes_the_email_from_the_credential`,
    `invite_reads_back_the_permissions`. — Ruling: rename to `…_when_<state>` (e.g.
    `call_keeps_events_when_they_arrive_before_the_answer`, `send_refuses_when_no_input_lacks_yes`). — Cost: 14 lanekeep errors.
12. **Must-amend.** Task order. Task 12 names `push_writes_nothing_when_a_new_login_has_no_password`
    (Review Focus 5), `push_refuses_without_accept_iarc_terms…`, `push_skips_the_rating…`, but the web
    push is Task 13; Task 13's `ConsoleWebParts` uses Task 14's ops. — Ruling: the three push tests
    move to Task 13 (Review Focus 5 cites Task 13); Task 12 keeps op-level tests; Task 13 wires
    declarations only, Task 14 adds Settings to `ConsoleWebParts` (its Files gain `console/src/web_parts.rs`). — Cost: red tests that cannot go green in their task.
13. **Must-amend.** D4, Task 13. `StorePlan::is_empty` (`plan.rs:80`) reads only `changes`, so a
    web-only push says nothing to send; `PullItem.part: Part` (`pull.rs:33`) cannot name a web part;
    pull rewrites `app.yml` only under `Part::Details` (`pull.rs:406`). — Ruling: `is_empty` also
    checks `web_changes`; `PullItem` gains `web: Option<WebPart>` (part stays `Part::Details` for
    `app.yml`); pull rewrites `app.yml` when Details or a web part is read. Tests:
    `push_sends_web_changes_when_only_declarations_differ`, `pull_writes_app_yml_when_only_declarations_are_asked`. — Cost: a silent no-op push.
14. **Must-amend.** Tasks 13–14. `Parts::web` selects `Settings` when `type` or `managedPublishing`
    is set (`parts.rs:204–207`); `WebState::Settings` holds only category and tags, so those keys
    would be neither diffed nor reported. — Ruling: the settings diff covers `category` and `tags`;
    `type` and `managedPublishing` stay one `NotChecked` line ("M6b") whenever set, session or not. — Cost: a push that implies they match.
15. **Must-amend.** Tasks 10, 17, 19. droidless-console depends on droidless-store (`WebStep`,
    `WebParts`), so store's `submit::waits` (`submit.rs:249,364`) and `provision::apply`
    (`provision/apply.rs:78`) cannot call console ops; and `provision apply` refuses on the first
    blocker (`commands/provision.rs:129–135`) — the app and access blockers — before any step. —
    Ruling: the CLI orchestrates. `release submit`: on `waits`' `Stage::WebSession` with a session,
    the CLI runs `review send`. `provision apply` with a session: runs the `access` and `app` web
    steps first (create needs `--accept` names and `--name`/`--language`, added to
    `ProvisionApplyArgs`, else the step stays a checklist), re-observes, then the API apply, then
    declarations and lists. — Cost: Task 19's test cannot pass for create/invite.
16. **Must-amend.** Task 19, design L285. "Checklists moved" into console ops breaks store's own
    no-session output (`provision/plan.rs:140–175`, `submit.rs:364`, `preflight.rs:278`). — Ruling:
    the texts stay in store as `pub fn` per step; each op's `checklist()` returns that function's
    `WebStep`. One text per step, as the design intends; `--json` unchanged. — Cost: a dependency cycle or two copies.
17. **Must-amend.** Tasks 7, 9, 20; design L153–155 ("reports which selector matched"). `present ->
    bool` and `Probe{controls_missing}` cannot report a fallback. — Ruling: `present -> Result<Option<usize>>`
    (the matching selector's index); `Probe` gains `fallbacks: Vec<(&'static str, usize)>`; test
    `probe_names_a_fallback_when_the_first_selector_is_missing`. — Cost: breakage seen only when the last selector goes.
18. **Must-amend.** Task 18. `UsersInviteArgs` takes `--app` while `GlobalArgs.app` exists
    (`cli.rs:1785`; clap panics on duplicate ids) and `EMAIL` is required (`cli.rs:625`). — Ruling:
    use the global `--app`; `email: Option<String>` with `required_unless_present = "service_account"`,
    `conflicts_with`. — Cost: the CLI tree panics at start.
19. **Must-amend.** Task 1 Step 5 copies `privacyPolicy`, `adsDeclaration`, … "from the design"; the
    design holds no shapes and the Portavia notes are off the repository (design L344–345). — Ruling:
    Step 5 adds only the empty sections; "known from the Portavia run" is written in Task 8 Step 4,
    from the controller's notes, with placeholders. — Cost: invented shapes committed as known.
20. **Must-amend.** Task 7; design L160–161. No `Console` method or `PageConsole` rule closes tours or
    refuses an unexpected dialog. — Ruling: `PageConsole::press` and `wait_saved` check for a
    `[role=dialog]`/`mat-dialog-container` that is not the step's expected control: a tour's close
    control is pressed; anything else is `Stage::ConsoleShape` "the Console showed a dialog droidless
    does not expect"; test `press_refuses_when_an_unexpected_dialog_is_open`. — Cost: a stray confirm pressed.
21. **Must-amend.** Task 14 vs design L214 (`maps-and-navigation`). — Ruling: `tag_slug` spells `&` as
    `and` before slugging; test `tag_slug_spells_ampersand_as_and_when_the_name_has_one`. — Cost: the
    design's own example fails validation.
22. **Must-amend.** Tasks 12–13. `--accept iarc-terms`, `--resend-logins`, `--resend-rating` are in no
    task's `cli.rs` change, and `WebParts::write` carries no options. — Ruling: Task 13 adds them to
    `store push`; `ConsoleWebParts::new(console, WebOptions{accept, resend_logins, resend_rating, dirs, random})`.
    — Cost: Review Focus 5's guard and the IARC rule cannot be reached.
23. **Minor.** D2 vs design L288–291 (testkit). Precedent `droidless-http`'s `testing` feature with
    `cfg(any(test, feature = "testing"))` and a testkit re-export (`testkit/src/transport.rs:3`)
    shows the cycle works. — Ruling: keep fakes in their crates, name the feature `testing`, record the deviation in the ledger.
24. **Minor.** Task 7 fixtures live in `droidless-browser/fixtures` but the test is in droidless-console,
    and run over `file://` where the design serves them from the loopback server (L290). — Ruling:
    `droidless-console/fixtures/`, served by testkit's loopback server, so `read`'s `fetch` is exercised too.
25. **Minor.** Task 7 CI: `apt install chromium` on ubuntu-24.04 is a snap shim. — Ruling: use the
    runner's preinstalled `google-chrome`; pass `--disable-background-networking --disable-component-update` in the test.
26. **Minor.** Task 15 bypasses `--from`'s 1 MiB limit, `refuse_findings` and lock (`store.rs:318–350`)
    and `rename`s across volumes. — Ruling: the downloaded path is fed to the `--from` code path.
27. **Minor.** Task 16: `GROUP` is `required = true` (`cli.rs:519`) → `required_unless_present = "list"`;
    name the five registry lines (`testers lists list` Never, the rest MayAsk); "before opening" means
    before the form page — the ISO list read comes first.
28. **Minor.** Docs: `docs/automate.md:97–98` exit table (24, 25 amended, 26) in Task 1; Task 22's
    `config.md` is the user config — `declarations`/`category`/`tags` go to `docs/listing.md`, and
    `config.md` gets a `DROIDLESS_BROWSER` row; `architecture.md:126` testkit "browser" fake; the
    `google-session` refusal text (`commands/secrets.rs:242`) is reworded.
29. **Minor.** `find_browser(env, os)` duplicates `Env::os` (`env.rs:87`): take `&Env` only. "No browser
    found" as `WebSession` (24) is accepted: the step cannot run.
30. **Minor.** `wait_until` gains `what: &str`; `Browser::page` sends `Page.enable`; `devtools_handles`
    returns `io::Result` (sys has no core dependency); `devtools_fds` first dups both fds above 4, so
    a source already on 3 or 4 is not clobbered.
31. **Minor.** `Check.id: &'static str` (`live_check.rs:25`): ops expose `const ID: &'static str = "web:…"`;
    `Operation` has an associated type, so live-check lists its probes by hand.
32. **Minor.** `Session::open` takes `messages: Messages` to print its line. Commands registered
    `Never` (`store data-safety pull`, `release review status`, `auth status --check`) open the session
    with `no_input = true`, so a challenge is exit 24, never a reopened window (`registry.rs:1–2`).
33. **Minor.** Task 19's "existing test" `apply_prints_checklists_when_no_session_is_held` does not
    exist; write it new.
34. **Minor.** Task 9's `apps list --web` is not in the design, has no test and needs `List(AppsListArgs)`
    (`cli.rs:423`). — Ruling: keep, with `apps_list_shows_console_ids_when_web_is_given`.
35. **Minor.** Files lists: workspace `Cargo.toml` entries with comments for the two crates (golden
    rule 3); Task 11's `ops/{privacy_policy,ads,policy}.rs` and the fixes to `app_test.rs:73`,
    `parts_test.rs:98`; `ContentRating{email, category, answers}` defined in Task 11.
36. **Minor.** The tag cache (D6) and the rating hash need dirs and `Random` (`fs::write_atomic`);
    `ConsoleWebParts` writes both, not `Operation::read`. Test 14's cache test moves to `web_parts_test.rs`.
37. **Minor.** Task 8 Step 4's logger records `leafblower` calls by URL and method only, never body,
    to keep the "reads no token" anti-goal (design L64–68).
38. **Minor.** Task 18's permission set is not in code (`cloud/checklist.rs:27` points at
    `docs/cloud.md:217`). — Ruling: a `const` list in `ops/invite.rs`, mirrored in `docs/cloud.md`.
39. **Minor.** `content-rating.yml` falls into `Slot::Kept` (`layout.rs:73–84`): Task 12 adds a
    `Slot::ContentRating` and a `PlayDir` field, so pull writes and push reads it.
40. **Minor.** `WEB_REASON` (`build.rs:14`) and `WebStep::refusal` (`web.rs:36`) say "does not have
    yet"; with M6 they name `droidless auth login` (Task 13).
