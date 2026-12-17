# Web session timeout implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give droidless evidence when the web session's browser does not answer a CDP call within 60 s, and handle the slow-browser case itself with one retry.

**Architecture:** `Cdp` gains an optional trace sink that logs every command and answer with its elapsed time, secrets hidden; `Browser::launch` retries the spawn once when the first attempt times out; `Session::open`/`login` and `Context::open_console` plumb the sink from `--verbose`.

**Tech Stack:** Rust, `serde_json`, `droidless-core` seams (`Clock`, `Sleeper`, `Messages`, `secret::looks_secret_name`).

**Spec:** `docs/superpowers/specs/2026-12-15-web-session-timeout-design.md`

## Global Constraints

- TDD, red then green; unit tests in the sibling `*_test.rs`.
- Time through `Clock`/`Sleeper`; measure a span by subtracting two `Clock::monotonic` readings.
- Every error is `[stage] cause - fix` with its exit code.
- No `unsafe` outside `droidless-sys`; no panics or printing outside `Ui`.
- Trace lines go through `Messages`; conventional commits.
- The trace hides secret field names and `call_secret`'s value.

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

## Review Focus

- A `call_secret` frame's secret value is never traced; its pointer shows without the value.
  Pinned by `call_secret_traces_the_pointer_without_the_value` in Task 1, Step 1.
- The retry starts a second browser after a timeout, and the second attempt's failure reports as
  today's error. Pinned by `launch_retries_the_spawn_once_when_the_first_attempt_times_out` and
  `launch_reports_the_timeout_error_when_the_retry_also_times_out` in Task 2, Step 1.
- Trace timing is measured by subtracting two `Clock::monotonic` readings, never `.elapsed()`.
  Pinned by `trace_timing_uses_the_clock_seam` in Task 1, Step 1.
- No trace lines are written when the sink is absent (`--verbose` off). Pinned by
  `call_traces_nothing_when_the_sink_is_absent` in Task 1, Step 1.
- The trace hides every secret field name through `looks_secret_name`. Pinned by
  `trace_hides_secret_field_names` in Task 1, Step 1.

---

### Task 1: Trace sink, secret hiding and CDP exchange trace

**Files:**
- Create: `crates/droidless-browser/src/trace.rs`
- Modify: `crates/droidless-browser/src/cdp.rs:35-78`
- Modify: `crates/droidless-browser/src/lib.rs:5-19`
- Test: `crates/droidless-browser/src/cdp_test.rs`

**Interfaces:**
- Consumes: `pub fn looks_secret_name(name: &str) -> bool` -- crates/droidless-core/src/secret.rs:77.
- Consumes: `pub fn line(&self, text: &str)` -- crates/droidless-core/src/output.rs:96.
- Consumes: `fn monotonic(&self) -> Duration` -- crates/droidless-core/src/time.rs:8.
- Produces: `TraceSink` trait in `trace.rs`; `Cdp::new(pipe: DevtoolsPipe, clock: Arc<dyn Clock>,
  sleeper: Arc<dyn Sleeper>, sink: Option<Arc<dyn TraceSink>>) -> Cdp`; trace lines `> method`
  and `< result/failed` with elapsed milliseconds.

- [ ] **Step 1: Write the failing tests for tracing, call_secret, monotonic clock timing, sink absence and secret hiding**

In `cdp_test.rs`, five tests with a sink recording lines. A `call_secret` frame's secret value is
never traced; its pointer shows without the value - `call_secret_traces_the_pointer_without_the_value`
asserts that. Trace timing is measured by subtracting two `Clock::monotonic` readings, never
`.elapsed()` - `trace_timing_uses_the_clock_seam` asserts that. No trace lines are written when the
sink is absent (`--verbose` off) - `call_traces_nothing_when_the_sink_is_absent` asserts that. The
trace hides every secret field name through `looks_secret_name` - `trace_hides_secret_field_names`
asserts that. `call_traces_the_command_and_answer` asserts the command line and answer line with
elapsed ms.

```rust
#[test]
fn call_traces_the_command_and_answer_when_a_sink_is_given() {
    // Arrange
    // Act: connect with a recording sink, call "Runtime.evaluate"
    // Assert: the sink holds "> Runtime.evaluate" and "< ..." with the elapsed ms
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo nextest run -p droidless-browser call_traces`
Expected: FAIL with "cannot find `TraceSink`" or the sink recording nothing.

- [ ] **Step 3: Implement `TraceSink` in `trace.rs` and the sink/tracing in `cdp.rs`**

`trace.rs`: the `TraceSink` trait (`Send + Sync + fmt::Debug`, `fn line(&self, text: &str)`),
`Messages` implementing it, and secret-hiding using `looks_secret_name`. `cdp.rs`: `Cdp` holds
`Option<Arc<dyn TraceSink>>`; `call`, `call_or_refusal`, `send_only` and `call_secret` write the
command line before sending and the answer or failure after, measuring elapsed time by subtracting
two `monotonic()` readings; `call_secret` writes its pointer at `at` without the value.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo nextest run -p droidless-browser call_traces`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/droidless-browser/src/trace.rs crates/droidless-browser/src/cdp.rs crates/droidless-browser/src/lib.rs crates/droidless-browser/src/cdp_test.rs
git commit -m "feat(browser): trace the CDP exchange under --verbose"
```

### Task 2: Retry the launch once on timeout

**Files:**
- Modify: `crates/droidless-browser/src/launch.rs:49-79`
- Test: `crates/droidless-browser/src/launch_test.rs`

**Interfaces:**
- Consumes: `fn answer(&mut self, id: u64, method: &str) -> Result<Value>` -- crates/droidless-browser/src/cdp.rs:201.
- Consumes: `fn spawn_with_devtools_pipe(` -- crates/droidless-core/src/process.rs:232.
- Produces: `Browser::launch` retries the spawn once when the first attempt's `targets()` check
  times out; the retry's failure reports as today.

- [ ] **Step 1: Write the failing tests for the retry, the second browser and the timeout failure report**

In `launch_test.rs`, the retry starts a second browser after a timeout, and the second attempt's
failure reports as today's error. `launch_retries_the_spawn_once_when_the_first_attempt_times_out`
uses a fake browser whose first pipe never answers but whose second does, asserting two spawns and
a working browser. `launch_reports_the_timeout_error_when_the_retry_also_times_out` asserts the
second attempt's failure reports the timeout error as today.

```rust
#[test]
fn launch_retries_the_spawn_once_when_the_first_attempt_times_out() {
    // Arrange: a runner whose first pipe never answers, second does
    // Act: Browser::launch
    // Assert: two spawns, the browser works
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo nextest run -p droidless-browser launch_retries`
Expected: FAIL with one spawn and the timeout error, not two spawns.

- [ ] **Step 3: Implement the retry in `launch.rs`**

`Browser::launch` runs the spawn and `targets()` check; on a timeout error (`Stage::ConsoleShape`,
cause naming "did not answer"), it drops the browser, spawns again with the same `LaunchOptions`
(`crates/droidless-browser/src/launch.rs:27`), and re-runs the check; the second attempt's failure
reports unchanged.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo nextest run -p droidless-browser launch_retries`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/droidless-browser/src/launch.rs crates/droidless-browser/src/launch_test.rs
git commit -m "feat(browser): retry the browser launch once when it does not answer"
```

### Task 3: Plumb the verbose sink through the session and console context

**Files:**
- Modify: `crates/droidless-console/src/session.rs:213-248`
- Modify: `crates/droidless-console/src/session.rs:527-549`
- Modify: `crates/droidless-cli/src/context/console.rs:63-80`
- Test: `crates/droidless-console/src/session_test.rs`
- Test: `crates/droidless-cli/src/context/console_test.rs`

**Interfaces:**
- Consumes: `pub(crate) verbose: bool,` -- crates/droidless-cli/src/settings.rs:14.
- Consumes: `TraceSink` and `Cdp`'s sink from Task 1; `Messages` from Task 1.
- Produces: `Session::open`/`login` take `Option<Arc<dyn TraceSink>>`; the launcher closure passes
  it to `Browser::launch`; `Context::open_console` builds the sink when `verbose`.

- [ ] **Step 1: Write the failing tests for the sink reaching the launcher and the console building it**

In `session_test.rs`, `session_passes_the_sink_to_the_launcher` asserts the sink reaches the
launcher. In `console_test.rs`, `console_builds_the_sink_when_verbose` asserts `open_console`
builds the sink from `verbose` and messages; no trace lines are written when the sink is absent.

```rust
#[test]
fn session_passes_the_sink_to_the_launcher() {
    // Arrange
    // Act: Session::open_with with a recording sink
    // Assert: the launcher received the sink
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo nextest run -p droidless-console session_passes_the_sink`
Expected: FAIL with the session not carrying a sink.

- [ ] **Step 3: Implement the plumbing**

- `Session::open`/`login` take the sink and pass it through `launcher`.
- `open_console` is declared at crates/droidless-cli/src/context/console.rs:63.
- The verbose setting is at crates/droidless-cli/src/settings.rs:14.
- `open_console` builds the sink from the verbose setting and `self.ui.messages()` when verbose, else `None`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo nextest run -p droidless-console session_passes_the_sink && cargo nextest run -p droidless-cli console_builds_the_sink`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/droidless-console/src/session.rs crates/droidless-console/src/session_test.rs crates/droidless-cli/src/context/console.rs crates/droidless-cli/src/context/console_test.rs
git commit -m "feat(cli): pass the verbose trace through the Console session"
```