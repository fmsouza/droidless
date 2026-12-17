# Web session timeout: evidence and retry (issue #25)

**Intent and why.** Issue #25: the web session's browser sometimes does not answer a CDP call
within 60 s, then works on a retry. The issue is open on purpose to collect cases. The wait is
`ANSWER_WAIT` at `crates/droidless-browser/src/cdp.rs:25`. The timeout error is raised in the
answer loop at `crates/droidless-browser/src/cdp.rs:201-223`, which ends a wait that never
answers, so the pipe handling has no bug. The verbose trace today covers only API requests - the
wrapper is built at `crates/droidless-cli/src/context/api.rs:256` - not the CDP exchange, so the
issue's gather list has no debug log yet. Investigation found the bug environmental and
intermittent (a Brave cold start, a profile lock, a profile migration after a browser update, or
the pipe never established). The owner wants droidless to give evidence when it happens again and
handle the slow-browser case itself.

**Goals.**

* The trace hides secret field names through `looks_secret_name` at
  `crates/droidless-core/src/secret.rs:77`.
* `call_secret` logs its pointer without the value - its use is at
  `crates/droidless-browser/src/page.rs:321`.
* The launch is at `crates/droidless-browser/src/launch.rs:49`, where `launch` spawns and checks.
* Its `targets()` call is at `crates/droidless-browser/src/launch.rs:77`.
* The `targets` function is at `crates/droidless-browser/src/launch.rs:132`.
* `Browser::launch` retries the spawn once when the first attempt times out, so the slow-browser
  case resolves itself - a fresh browser, which is what "run the command again" did.

**Non-goals.**

* The 60 s wait is `ANSWER_WAIT` at `crates/droidless-browser/src/cdp.rs:25` and is not
  lengthened.
* No retry at the command level, and no wrapper around `Cdp`.
* No change to the pipe handling or the wait's end.

**Constraints.** The repo's golden rules: TDD red then green; time through `Clock`/`Sleeper`;
errors `[stage] cause - fix`; no `unsafe` outside `droidless-sys`; trace lines through `Ui` and
`Messages`; conventional commits. `TraceSink` is declared at
`crates/droidless-http/src/trace.rs:52`. `Messages` implements it at
`crates/droidless-http/src/trace.rs:57`. The browser crate cannot depend on that crate, so it gets
its own small trait.

**Approaches.** Trace inside `Cdp` plus retry inside `Browser::launch` (picked); a wrapper around
`Cdp` plus command-level retry (the wrapper duplicates Cdp's API, retry sits per command);
lengthening the wait only (masks never-answered cases).

**How it gets made, as decided.**

* `Cdp::new` takes an optional sink; every call traces the command and the answer or failure with
  elapsed milliseconds.
* The launcher closure at `crates/droidless-console/src/session.rs:540` calls `Browser::launch`.
* `open_console` is declared at `crates/droidless-cli/src/context/console.rs:63`.
* `Session::open` is called at `crates/droidless-cli/src/context/console.rs:69`.
* Retry: `Browser::launch` tries the spawn once more on a timeout error, with a fresh browser;
  the retry's failure reports as it does today.

## Dispositions

<!-- enumerate: --callers launch --holds LaunchOptions --like Trace -->

Every item needs `accept:` or `reject:` and a reason of real substance. The script
found these; deciding about them is the part it cannot do for you.

**caller** (5)

- [ ] `caller:crates/droidless-browser/src/launch.rs` -- calls launch()
      accept: launch gains the retry-on-timeout and passes the trace sink into Cdp::new; the
      launch function is at crates/droidless-browser/src/launch.rs:49.
- [ ] `caller:crates/droidless-browser/src/launch_test.rs` -- calls launch()
      accept: its tests cover launch; new red tests for the retry and the trace land here.
- [ ] `caller:crates/droidless-console/src/browser_test.rs` -- calls launch()
      accept: the console's browser tests drive launch through the session; trace and retry are
      covered there.
- [ ] `caller:crates/droidless-console/src/session.rs` -- calls launch()
      accept: Session::open and login plumb the sink through the launcher closure at
      crates/droidless-console/src/session.rs:540.
- [ ] `caller:crates/droidless-console/src/session_test.rs` -- calls launch()
      accept: session tests cover the plumbing; a sink-passing test lands here.

**holds** (1)

- [ ] `holds:crates/droidless-browser/src/launch.rs` -- holds a reference typed LaunchOptions
      accept: LaunchOptions is reused by the retry; its definition is at
      crates/droidless-browser/src/launch.rs:27.

## Premises

- [ ] **P1** a CDP call reports the timeout error when the browser sends no answer in time
      in: crates/droidless-browser/src/cdp_test.rs
      flips: no
      ```rust
      #[test]
      fn premise_p1_no_answer_times_out() {
          // Arrange
          let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
          let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
          let (mut cdp, _browser) = connect(clock.clone(), sleeper.clone());
          // Act
          let refused = cdp
              .call(None, "Runtime.evaluate", json!({"expression": "new Promise(() => {})", "awaitPromise": true}))
              .unwrap_err();
          // Assert
          assert_eq!(refused.stage(), Stage::ConsoleShape);
          assert_eq!(refused.cause(), "the browser did not answer Runtime.evaluate in 60 s");
      }
      ```

- [ ] **P2** Browser::launch kills the browser when it closes before answering
      in: crates/droidless-browser/src/launch_test.rs
      flips: no
      ```rust
      #[test]
      fn premise_p2_launch_kills_when_closed() {
          // Arrange
          let time = Time::real();
          // Act
          let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, drop);
          // Assert
          played.join().unwrap();
          let error = browser.unwrap_err();
          assert_eq!(error.stage(), Stage::WebSession);
          assert_eq!(error.cause(), "the browser closed");
          assert_eq!(runner.killed(), 1);
      }
      ```

**Left to the builder.** The exact trace line format, the retry's error handling, and the tests.