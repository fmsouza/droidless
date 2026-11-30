# droidless Milestone 1 (Foundation) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A public `fmsouza/droidless` repository whose whole gate is green on Linux, macOS and
Windows, with a `droidless` binary that answers `--version` and already has the error model, exit
codes, JSON output and `--no-input` rules every later command uses.

**Architecture:** A virtual Cargo workspace with three crates: `droidless-core` (errors, secrets,
clock, sleeper, process runner, environment, output, prompts), `droidless-testkit` (fakes) and
`droidless-cli` (the `droidless` binary, clap). Everything that touches the outside world is a
trait in `droidless-core`, injected. The gate (`just check`) and the CI are bucketkeep's, adapted.

**Tech Stack:** Rust (edition 2024, resolver 3), clap 4 (derive), serde, serde_json, zeroize,
assert_cmd; just, lefthook, lanekeep, typos, committed, cargo-deny, cargo-machete, cargo-nextest,
git-cliff; GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-30-droidless-design.md`. Read it first.

**Templates** (read-only; copy from them, never edit them):
`/Users/fred/projects/personal/bucketkeep` (called `$BK`) and
`/Users/fred/projects/personal/xless` (called `$XL`).

## Global Constraints

- Rust edition 2024, resolver 3. The toolchain is the newest stable release on the day Task 2
  starts, pinned exactly in `rust-toolchain.toml`; `rust-version` is its `major.minor`.
- Synchronous code. No async runtime.
- `unsafe_code = "forbid"` in the workspace lints.
- No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!`, `println!`, `eprintln!`,
  `mem::forget` or `process::exit` outside tests.
- Time through `Clock`, sleeping through `Sleeper`, processes through `ProcessRunner`. The
  environment is read in `crates/droidless-core/src/env.rs` only.
- Every external crate is declared once in `[workspace.dependencies]` with a comment saying why,
  and is on the list in `lanekeep/rules/approved-dependencies.rule.ts`. Members use
  `workspace = true` and `[lints] workspace = true`.
- Unit tests live in a sibling `<name>_test.rs`, included with
  `#[cfg(test)] #[path = "<name>_test.rs"] mod tests;`. Test names are `outcome_when_condition`.
  Every test has `// Arrange`, `// Act`, `// Assert`.
- TDD: write the failing test, run it, see it fail, implement, see it pass.
- Every error prints as `[stage] cause — fix` (an em dash with a space on each side).
- `--json`: one document on stdout, keys sorted, two-space indent; everything else on stderr.
- A secret never comes from argv.
- Licence `MIT OR Apache-2.0`. Workspace version `0.0.0` until milestone 10.
- Commits: Conventional Commits, lowercase imperative subject of at most 72 characters, no
  attribution lines. Never push to `main` after Task 1; squash merge only.
- Every GitHub Actions `uses:` is a 40-character SHA with the tag in a trailing comment. Take
  each SHA from the same action in `$BK/.github/workflows/`.
- Run every command from `/Users/fred/projects/personal/droidless`.

## Review Focus

1. **Standard output is closed** (`droidless --version | head -c0`): the program ends quietly
   with its normal exit code, no panic text. Pinned in Task 6.
2. **`DROIDLESS_NO_INPUT` holds something other than `1`** (`0`, `true`, empty, `yes`): only the
   documented values are taken, anything else is a `config` error that names the variable, never
   a silent "off". Pinned in Task 5.
3. **An error under `--json`**: stdout stays empty (no half document), the error is on stderr in
   the same `[stage] cause — fix` form. Pinned in Task 8.
4. **A secret inside another value's `Debug`**: a struct that holds a `Secret` prints
   `<redacted>`, not bytes. Pinned in Task 4.
5. **Input ends while a question waits** (stdin closed at a `[y/N]` prompt on a terminal): the
   answer is "no", not a hang and not a panic. Pinned in Task 7.

## File structure

| Path | Responsibility |
|---|---|
| `Cargo.toml` | Workspace, shared metadata, every dependency, lints, release profile |
| `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml` | Toolchain pin, format, test relaxations |
| `crates/droidless-core/src/lib.rs` | Module list and re-exports only |
| `crates/droidless-core/src/error.rs` | `Stage`, `Error`, `Result` |
| `crates/droidless-core/src/secret.rs` | `Secret` |
| `crates/droidless-core/src/time.rs` | `Clock`, `Sleeper`, `SystemClock`, `ThreadSleeper` |
| `crates/droidless-core/src/env.rs` | `Env`: the only reader of the process environment |
| `crates/droidless-core/src/process.rs` | `Command`, `Output`, `ProcessRunner`, `SystemProcessRunner`, `child_env` |
| `crates/droidless-core/src/output.rs` | `OutputMode`, `render_json`, `Ui` |
| `crates/droidless-core/src/interaction.rs` | `Interaction::confirm` |
| `crates/droidless-testkit/src/{lib,clock,sleeper,process}.rs` | `FakeClock`, `RecordingSleeper`, `ScriptedProcessRunner` |
| `crates/droidless-cli/src/main.rs` | `fn main() -> ExitCode`: real stdin, stdout, stderr, environment, then `app::run` |
| `crates/droidless-cli/src/cli.rs` | The clap definitions |
| `crates/droidless-cli/src/app.rs` | `run`: parse, dispatch, map errors to exit codes |
| `crates/droidless-cli/tests/cli.rs` | End-to-end tests of the built binary |
| `justfile`, `lefthook.yml`, `lanekeep.json`, `lanekeep/`, `deny.toml`, `typos.toml`, `committed.toml`, `cliff.toml` | The gate |
| `scripts/check-doc-links.py`, `scripts/github-settings.sh` | Doc links; repository settings |
| `.github/workflows/{ci,pr-title,security,codeql}.yml`, `.github/dependabot.yml` | CI |
| `README.md`, `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `docs/README.md`, `docs/architecture.md` | Docs |

---

### Task 1: Root commit on `main`

The repository has no commit yet and its unborn branch is `docs/droidless-design`.

**Files:**
- Create: `LICENSE-MIT`, `LICENSE-APACHE`, `.gitignore`, `.editorconfig`, `README.md`
- Existing, to commit: `docs/superpowers/specs/2026-11-30-droidless-design.md`, `docs/superpowers/plans/*.md`

- [ ] **Step 1:** `git branch -m main`. Expected: `git status` says `On branch main`, `No commits yet`.
- [ ] **Step 2:** Copy `$BK/LICENSE-MIT`, `$BK/LICENSE-APACHE` and `$BK/.editorconfig` unchanged.
- [ ] **Step 3:** Write `.gitignore`:

```
/target/
/.superpowers/
/.lanekeep/
/lanekeep/fixtures/.lanekeep/
/lanekeep/fixtures/.lk-rules/
/dist/
/spikes/console/captures/
/spikes/console/profile/
/spikes/*/target/
.droidless/
.DS_Store
```

- [ ] **Step 4:** Write `README.md`: the title, the first paragraph of the spec's Intent in "you"
  form, one line "droidless is not released yet", the "Google software" note (droidless contains
  and distributes no Android SDK; not made or supported by Google), and the licence section of
  `$BK/README.md`. Nothing about planned commands.
- [ ] **Step 5:** Commit.

```bash
git add LICENSE-MIT LICENSE-APACHE .gitignore .editorconfig README.md docs
git commit -m "docs: add the design, the plans and the licences"
```

- [ ] **Step 6:** `git switch -c build/foundation`. Tasks 2 to 10 commit on this branch.

### Task 2: Workspace and toolchain

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`,
  `crates/droidless-core/{Cargo.toml,src/lib.rs}`, `crates/droidless-testkit/{Cargo.toml,src/lib.rs}`,
  `crates/droidless-cli/{Cargo.toml,src/main.rs}`

**Interfaces:**
- Produces: packages `droidless-core`, `droidless-testkit` (`publish = false`), `droidless-cli`
  with `[[bin]] name = "droidless"`.

- [ ] **Step 1:** `rustup update stable && rustc +stable --version`. Note the version `X.Y.Z`.
- [ ] **Step 2:** Write `rust-toolchain.toml` as `$BK/rust-toolchain.toml` with
  `channel = "X.Y.Z"` and no `targets` line. Copy `$BK/rustfmt.toml` and `$BK/clippy.toml`
  unchanged.
- [ ] **Step 3:** Write the root `Cargo.toml` from `$BK/Cargo.toml`:
  - `members = ["crates/*"]`, no `default-members`.
  - `[workspace.package]`: `version = "0.0.0"`, `edition = "2024"`, `rust-version = "X.Y"`,
    `license = "MIT OR Apache-2.0"`, `repository` and `homepage`
    `https://github.com/fmsouza/droidless`, the same `authors`,
    `keywords = ["android", "google-play", "cli", "release", "ci"]`,
    `categories = ["command-line-utilities", "development-tools"]`.
  - `[workspace.dependencies]`, each with a one-line reason comment:
    `droidless-core = { version = "0.0.0", path = "crates/droidless-core" }`,
    `droidless-testkit = { version = "0.0.0", path = "crates/droidless-testkit" }`,
    `clap = { version = "4", features = ["derive"] }`,
    `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `zeroize = "1"`,
    `assert_cmd = "2"`.
  - `[workspace.lints.rust]`: bucketkeep's table, with `unsafe_code = "forbid"` in place of
    `unsafe_op_in_unsafe_fn`.
  - `[workspace.lints.clippy]`: bucketkeep's table unchanged.
  - `[profile.release]`: bucketkeep's, plus `strip = true`. No `wasm` profile.
- [ ] **Step 4:** Write the three member manifests (`name`, the `.workspace = true` fields,
  `[lints] workspace = true`). `droidless-core` and `droidless-testkit`: `src/lib.rs` holding only
  a `//!` line saying what the crate is. `droidless-cli`: `src/main.rs` with
  `fn main() -> std::process::ExitCode { std::process::ExitCode::SUCCESS }`.
- [ ] **Step 5:** Run `cargo build --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`.
  Expected: all three succeed; `Cargo.lock` exists.
- [ ] **Step 6:** Commit.

```bash
git add Cargo.toml Cargo.lock rust-toolchain.toml rustfmt.toml clippy.toml crates
git commit -m "build: add the workspace with its three crates"
```

### Task 3: Errors, stages and exit codes

**Files:**
- Create: `crates/droidless-core/src/error.rs`, `crates/droidless-core/src/error_test.rs`
- Modify: `crates/droidless-core/src/lib.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stage {
    Run, Config, Sdk, Build, Check, Sign, Upload, Prepare,
    Account, Preflight, InReview, Input, WebSession, ConsoleShape, Usage,
}
impl Stage {
    pub const fn exit_code(self) -> u8;
    pub const fn label(self) -> &'static str;
}
#[derive(Debug)]
pub struct Error { /* stage, cause, fix: private */ }
impl Error {
    pub fn new(stage: Stage, cause: impl Into<String>) -> Self;
    #[must_use] pub fn with_fix(self, fix: impl Into<String>) -> Self;
    pub fn stage(&self) -> Stage;
    pub fn exit_code(&self) -> u8;
}
impl std::fmt::Display for Error;
impl std::error::Error for Error;
pub type Result<T> = core::result::Result<T, Error>;
```

- [ ] **Step 1: Write the failing tests** in `error_test.rs`:

```rust
#[test]
fn exit_code_matches_the_spec_table_when_asked_for_every_stage() {
    // Arrange
    let table = [
        (Stage::Run, 2, "run"), (Stage::Config, 10, "config"), (Stage::Sdk, 11, "sdk"),
        (Stage::Build, 12, "build"), (Stage::Check, 13, "check"), (Stage::Sign, 14, "sign"),
        (Stage::Upload, 15, "upload"), (Stage::Prepare, 19, "prepare"),
        (Stage::Account, 20, "account"), (Stage::Preflight, 21, "release"),
        (Stage::InReview, 22, "release"), (Stage::Input, 23, "input"),
        (Stage::WebSession, 24, "web"), (Stage::ConsoleShape, 25, "web"),
        (Stage::Usage, 64, "usage"),
    ];
    // Act
    let got: Vec<_> = table.iter().map(|(s, _, _)| (s.exit_code(), s.label())).collect();
    // Assert
    let want: Vec<_> = table.iter().map(|(_, c, l)| (*c, *l)).collect();
    assert_eq!(got, want);
}

#[test]
fn display_is_stage_cause_and_fix_when_a_fix_is_given() {
    // Arrange
    let error = Error::new(Stage::Config, "droidless.yml has no package").with_fix("add `package:`");
    // Act
    let text = error.to_string();
    // Assert
    assert_eq!(text, "[config] droidless.yml has no package — add `package:`");
}

#[test]
fn display_has_no_dash_when_no_fix_is_given() {
    // Arrange
    let error = Error::new(Stage::Sign, "jarsigner was not found");
    // Act
    let text = error.to_string();
    // Assert
    assert_eq!(text, "[sign] jarsigner was not found");
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-core error`. Expected: does not compile (`Stage` not found).
- [ ] **Step 3:** Implement `error.rs` to the interface above; add `mod error; pub use error::{Error, Result, Stage};` to `lib.rs`.
- [ ] **Step 4:** Run `cargo test -p droidless-core error`. Expected: 3 passed.
- [ ] **Step 5:** Commit: `git commit -am "feat(core): add stages, exit codes and the error form"` (after `git add` of the new files).

### Task 4: `Secret`

**Files:**
- Create: `crates/droidless-core/src/secret.rs`, `crates/droidless-core/src/secret_test.rs`
- Modify: `crates/droidless-core/src/lib.rs`, `crates/droidless-core/Cargo.toml` (add `zeroize`)

**Interfaces:**
- Produces:

```rust
pub struct Secret(/* zeroize::Zeroizing<Vec<u8>> */);
impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self;
    pub fn expose(&self) -> &[u8];
}
impl From<String> for Secret;
impl Clone for Secret;
impl std::fmt::Debug for Secret;    // writes "<redacted>"
impl std::fmt::Display for Secret;  // writes "<redacted>"
```

`Secret` implements neither `Serialize` nor `PartialEq`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn debug_is_redacted_when_a_struct_holds_a_secret() {
    // Arrange
    #[derive(Debug)]
    struct Login { user: &'static str, password: Secret }
    let login = Login { user: "ana", password: Secret::from(String::from("hunter2")) };
    // Act
    let text = format!("{login:?} {}", login.password);
    // Assert
    assert!(!text.contains("hunter2"));
    assert_eq!(text.matches("<redacted>").count(), 2);
    assert!(text.contains(login.user));
}

#[test]
fn expose_returns_the_bytes_when_asked() {
    // Arrange
    let secret = Secret::new(vec![1, 2, 3]);
    // Act
    let bytes = secret.expose();
    // Assert
    assert_eq!(bytes, [1, 2, 3]);
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-core secret`. Expected: does not compile.
- [ ] **Step 3:** Implement `secret.rs`; export `Secret` from `lib.rs`.
- [ ] **Step 4:** Run `cargo test -p droidless-core secret`. Expected: 2 passed.
- [ ] **Step 5:** Commit: `feat(core): add a secret type that never prints its bytes`.

### Task 5: Environment, clock, sleeper, process runner, and their fakes

**Files:**
- Create: `crates/droidless-core/src/{env,time,process}.rs` with `env_test.rs`, `process_test.rs`;
  `crates/droidless-testkit/src/{clock,sleeper,process}.rs` with `process_test.rs`
- Modify: both `lib.rs`; `crates/droidless-testkit/Cargo.toml` (depends on `droidless-core`).
  `droidless-core` does not depend on `droidless-testkit`, not even for tests.

**Interfaces:**
- Consumes: `Error`, `Result`, `Stage` (Task 3).
- Produces, in `droidless-core`:

```rust
// env.rs
pub struct Env { /* BTreeMap<String, String> */ }
impl Env {
    pub fn from_process() -> Self;                       // the only std::env reader
    pub fn from_pairs<I, K, V>(pairs: I) -> Self where I: IntoIterator<Item = (K, V)>, K: Into<String>, V: Into<String>;
    pub fn get(&self, name: &str) -> Option<&str>;
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)>;
    pub fn no_input(&self) -> Result<bool>;              // reads DROIDLESS_NO_INPUT
}
// time.rs
pub trait Clock: Send + Sync { fn now(&self) -> std::time::SystemTime; }
pub trait Sleeper: Send + Sync { fn sleep(&self, duration: std::time::Duration); }
pub struct SystemClock;   // impl Clock
pub struct ThreadSleeper; // impl Sleeper
// process.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command { pub program: String, pub args: Vec<String>, pub env: Vec<(String, String)>, pub cwd: Option<std::path::PathBuf>, pub stdin: Option<Vec<u8>> }
impl Command { pub fn new(program: impl Into<String>) -> Self; #[must_use] pub fn arg(self, arg: impl Into<String>) -> Self; #[must_use] pub fn env(self, name: impl Into<String>, value: impl Into<String>) -> Self; }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output { pub status: i32, pub stdout: Vec<u8>, pub stderr: Vec<u8> }
pub trait ProcessRunner: Send + Sync { fn run(&self, command: &Command) -> Result<Output>; }
pub struct SystemProcessRunner { /* parent: Env */ }
impl SystemProcessRunner { pub fn new(parent: Env) -> Self; }
pub fn child_env(parent: &Env, command: &Command) -> Vec<(String, String)>;
```

- Produces, in `droidless-testkit`:

```rust
pub struct FakeClock;            // FakeClock::at(SystemTime), .advance(Duration); impl Clock
pub struct RecordingSleeper;     // .slept() -> Vec<Duration>; impl Sleeper; never sleeps
pub struct ScriptedProcessRunner; // ::new(), .then(Output) -> Self, .ran() -> Vec<Command>; impl ProcessRunner
```

`child_env` rule: every parent variable, except those whose name starts with `DROIDLESS_` and
`GOOGLE_APPLICATION_CREDENTIALS`; then the command's own `env`, which wins. The child also gets
`DROIDLESS_NO_SECRET_STORE=1`. `SystemProcessRunner` clears the child's environment and sets
exactly `child_env`. A program that cannot be started is an `Error` of `Stage::Run` whose cause
names the program. `ScriptedProcessRunner` with an empty queue returns that same error.

`Env::no_input`: unset, empty, `0` or `false` is `false`; `1` or `true` is `true`
(ASCII case-insensitive); anything else is `Error::new(Stage::Config, …)` whose cause contains
`DROIDLESS_NO_INPUT` and the value.

- [ ] **Step 1: Write the failing tests:**

```rust
// env_test.rs
#[test]
fn no_input_is_read_when_the_value_is_documented() {
    // Arrange
    let cases = [(None, false), (Some(""), false), (Some("0"), false), (Some("false"), false),
                 (Some("1"), true), (Some("TRUE"), true)];
    // Act
    let got: Vec<_> = cases.iter().map(|(value, _)| {
        let env = Env::from_pairs(value.map(|v| ("DROIDLESS_NO_INPUT", v)));
        env.no_input().ok()
    }).collect();
    // Assert
    let want: Vec<_> = cases.iter().map(|(_, on)| Some(*on)).collect();
    assert_eq!(got, want);
}

#[test]
fn no_input_is_a_config_error_when_the_value_is_unknown() {
    // Arrange
    let env = Env::from_pairs([("DROIDLESS_NO_INPUT", "yes")]);
    // Act
    let error = env.no_input().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("DROIDLESS_NO_INPUT"));
    assert!(error.to_string().contains("yes"));
}

// process_test.rs
#[test]
fn child_env_drops_droidless_and_google_secrets_when_the_parent_has_them() {
    // Arrange
    let parent = Env::from_pairs([("PATH", "/bin"), ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "x"),
                                  ("GOOGLE_APPLICATION_CREDENTIALS", "/k.json"), ("JAVA_HOME", "/jdk")]);
    let command = Command::new("gradle").env("ANDROID_HOME", "/sdk");
    // Act
    let mut env = child_env(&parent, &command);
    env.sort();
    // Assert
    assert_eq!(env, [("ANDROID_HOME", "/sdk"), ("DROIDLESS_NO_SECRET_STORE", "1"),
                     ("JAVA_HOME", "/jdk"), ("PATH", "/bin")]
        .map(|(k, v)| (k.to_string(), v.to_string())));
}

#[test]
fn child_env_keeps_a_droidless_variable_when_the_command_sets_it() {
    // Arrange
    let parent = Env::from_pairs([("DROIDLESS_X", "parent")]);
    let command = Command::new("tool").env("DROIDLESS_X", "command");
    // Act
    let env = child_env(&parent, &command);
    // Assert
    assert!(env.contains(&("DROIDLESS_X".to_string(), "command".to_string())));
}

#[test]
fn run_is_a_run_error_when_the_program_does_not_exist() {
    // Arrange
    let runner = SystemProcessRunner::new(Env::from_pairs([("PATH", "")]));
    // Act
    let error = runner.run(&Command::new("droidless-no-such-program")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("droidless-no-such-program"));
}

// droidless-testkit/src/process_test.rs
#[test]
fn run_returns_the_scripted_outputs_in_order_when_called_twice() {
    // Arrange
    let first = Output { status: 0, stdout: b"a".to_vec(), stderr: vec![] };
    let second = Output { status: 3, stdout: vec![], stderr: b"b".to_vec() };
    let runner = ScriptedProcessRunner::new().then(first.clone()).then(second.clone());
    // Act
    let got = [runner.run(&Command::new("one")).unwrap(), runner.run(&Command::new("two")).unwrap()];
    // Assert
    assert_eq!(got, [first, second]);
    assert_eq!(runner.ran().iter().map(|c| c.program.as_str()).collect::<Vec<_>>(), ["one", "two"]);
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-core -p droidless-testkit`. Expected: does not compile.
- [ ] **Step 3:** Implement the three core modules and the three fakes to the interfaces above.
  `SystemTime::now` and `thread::sleep` appear only in `time.rs`; `std::env` only in `env.rs`;
  `std::process::Command` only in `process.rs`.
- [ ] **Step 4:** Run `cargo test -p droidless-core -p droidless-testkit`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(core): add the environment, clock, sleeper and process seams`.

### Task 6: Output

**Files:**
- Create: `crates/droidless-core/src/output.rs`, `output_test.rs`
- Modify: `lib.rs`; `crates/droidless-core/Cargo.toml` (add `serde`, `serde_json`)

**Interfaces:**
- Consumes: `Error`, `Result`, `Stage`.
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode { Human, Json }
pub fn render_json<T: serde::Serialize>(value: &T) -> Result<String>;
pub struct Ui<'a> { /* out: &'a mut dyn Write, err: &'a mut dyn Write, mode */ }
impl<'a> Ui<'a> {
    pub fn new(out: &'a mut dyn std::io::Write, err: &'a mut dyn std::io::Write, mode: OutputMode) -> Self;
    pub fn mode(&self) -> OutputMode;
    pub fn result<T: serde::Serialize>(&mut self, human: &str, value: &T) -> Result<()>;
    pub fn message(&mut self, text: &str);
    pub fn error(&mut self, error: &Error);
}
```

`render_json`: keys sorted at every depth, two-space indent, `/` not escaped, one trailing
newline. `Ui::result` writes `human` plus a newline to `out` in `Human` mode and the JSON document
in `Json` mode. `message` and `error` always write to `err`. A write that fails with
`io::ErrorKind::BrokenPipe` is ignored; any other write failure on `out` is
`Error::new(Stage::Run, …)`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn render_json_sorts_keys_and_indents_by_two_when_given_a_nested_value() {
    // Arrange
    let value = serde_json::json!({"b": 1, "a": {"url": "https://x/y", "k": [true]}});
    // Act
    let text = render_json(&value).unwrap();
    // Assert
    assert_eq!(text, "{\n  \"a\": {\n    \"k\": [\n      true\n    ],\n    \"url\": \"https://x/y\"\n  },\n  \"b\": 1\n}\n");
}

#[test]
fn result_goes_to_stdout_and_message_to_stderr_when_in_json_mode() {
    // Arrange
    let (mut out, mut err) = (Vec::new(), Vec::new());
    // Act
    {
        let mut ui = Ui::new(&mut out, &mut err, OutputMode::Json);
        ui.message("reading");
        ui.result("done", &serde_json::json!({"ok": true})).unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "{\n  \"ok\": true\n}\n");
    assert_eq!(String::from_utf8(err).unwrap(), "reading\n");
}

#[test]
fn result_is_ok_when_stdout_is_a_closed_pipe() {
    // Arrange
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> { Err(std::io::ErrorKind::BrokenPipe.into()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    let (mut out, mut err) = (Closed, Vec::new());
    let mut ui = Ui::new(&mut out, &mut err, OutputMode::Human);
    // Act
    let outcome = ui.result("droidless 0.0.0", &"0.0.0");
    // Assert
    assert!(outcome.is_ok());
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-core output`. Expected: does not compile.
- [ ] **Step 3:** Implement `output.rs`. `serde_json::Map` sorts keys when the `preserve_order`
  feature is off; keep it off and serialize through `serde_json::Value`.
- [ ] **Step 4:** Run `cargo test -p droidless-core output`. Expected: 3 passed.
- [ ] **Step 5:** Commit: `feat(core): add json and human output on separate streams`.

### Task 7: Prompts and `--no-input`

**Files:**
- Create: `crates/droidless-core/src/interaction.rs`, `interaction_test.rs`
- Modify: `lib.rs`

**Interfaces:**
- Consumes: `Error`, `Result`, `Stage`.
- Produces:

```rust
#[derive(Debug, Clone, Copy)]
pub struct Interaction { pub yes: bool, pub no_input: bool, pub terminal: bool }
impl Interaction {
    pub fn confirm(&self, question: &str, input: &mut dyn std::io::BufRead, err: &mut dyn std::io::Write) -> Result<bool>;
}
```

Rules, first match wins: `yes` → `Ok(true)`, nothing read, nothing written. `no_input` or not
`terminal` → `Error::new(Stage::Input, format!("this would ask: {question}")).with_fix("pass --yes")`.
Otherwise write `"{question} [y/N] "` to `err`, read one line: `y` or `yes` (ASCII
case-insensitive, surrounding whitespace ignored) is `Ok(true)`; anything else, and end of input,
is `Ok(false)`.

- [ ] **Step 1: Write the failing tests:**

```rust
fn ask(interaction: Interaction, typed: &str) -> (Result<bool>, String) {
    let mut input = std::io::Cursor::new(typed.as_bytes().to_vec());
    let mut err = Vec::new();
    let outcome = interaction.confirm("Delete the track alpha?", &mut input, &mut err);
    (outcome, String::from_utf8(err).unwrap())
}

#[test]
fn confirm_is_true_without_asking_when_yes_is_set() {
    // Arrange
    let interaction = Interaction { yes: true, no_input: true, terminal: false };
    // Act
    let (outcome, shown) = ask(interaction, "");
    // Assert
    assert!(outcome.unwrap());
    assert_eq!(shown, "");
}

#[test]
fn confirm_is_exit_23_when_no_input_is_set_or_there_is_no_terminal() {
    // Arrange
    let cases = [Interaction { yes: false, no_input: true, terminal: true },
                 Interaction { yes: false, no_input: false, terminal: false }];
    // Act
    let errors: Vec<_> = cases.into_iter().map(|i| ask(i, "y\n").0.unwrap_err()).collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 23);
        assert_eq!(error.to_string(), "[input] this would ask: Delete the track alpha? — pass --yes");
    }
}

#[test]
fn confirm_follows_the_answer_when_asked_on_a_terminal() {
    // Arrange
    let interaction = Interaction { yes: false, no_input: false, terminal: true };
    let answers = [("y\n", true), (" YES \n", true), ("n\n", false), ("\n", false), ("maybe\n", false)];
    // Act
    let got: Vec<_> = answers.iter().map(|(typed, _)| ask(interaction, typed).0.unwrap()).collect();
    // Assert
    assert_eq!(got, answers.map(|(_, want)| want));
}

#[test]
fn confirm_is_false_when_input_ends_before_an_answer() {
    // Arrange
    let interaction = Interaction { yes: false, no_input: false, terminal: true };
    // Act
    let (outcome, shown) = ask(interaction, "");
    // Assert
    assert!(!outcome.unwrap());
    assert_eq!(shown, "Delete the track alpha? [y/N] ");
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-core interaction`. Expected: does not compile.
- [ ] **Step 3:** Implement `interaction.rs`.
- [ ] **Step 4:** Run `cargo test -p droidless-core interaction`. Expected: 4 passed.
- [ ] **Step 5:** Commit: `feat(core): add confirmation that refuses to ask under --no-input`.

### Task 8: The `droidless` binary

**Files:**
- Create: `crates/droidless-cli/src/{cli,app}.rs`, `crates/droidless-cli/src/cli_test.rs`,
  `crates/droidless-cli/tests/cli.rs`
- Modify: `crates/droidless-cli/src/main.rs`, `crates/droidless-cli/Cargo.toml`
  (`droidless-core`, `clap`; dev: `assert_cmd`)

**Interfaces:**
- Consumes: `Env`, `Ui`, `OutputMode`, `Error`, `Stage` from `droidless-core`.
- Produces:

```rust
// cli.rs
#[derive(Debug, clap::Parser)]
#[command(name = "droidless", version, about = "One tool for the whole life of an Android app on Google Play")]
pub struct Cli { #[command(flatten)] pub global: GlobalArgs }
#[derive(Debug, clap::Args)]
pub struct GlobalArgs {
    #[arg(long, global = true, value_name = "ID")] pub developer: Option<String>,
    #[arg(long, global = true, value_name = "PACKAGE")] pub app: Option<String>,
    #[arg(long, global = true)] pub json: bool,
    #[arg(long, global = true)] pub yes: bool,
    #[arg(long, global = true)] pub no_input: bool,
    #[arg(long, global = true)] pub verbose: bool,
    #[arg(long, global = true, value_name = "DIR")] pub project: Option<std::path::PathBuf>,
    #[arg(long, global = true, value_name = "OVERLAY")] pub config: Option<std::path::PathBuf>,
}
// app.rs
pub fn run(args: Vec<std::ffi::OsString>, env: &Env, out: &mut dyn std::io::Write, err: &mut dyn std::io::Write) -> u8;
```

`run` behaviour: `--version` prints `droidless 0.0.0` and a newline to `out`, returns 0. `--help`
prints help to `out`, returns 0. No arguments: help to `err`, returns 64. Any other parse failure:
`[usage] <clap's first message line, without its "error: " prefix> — run droidless --help` to
`err`, nothing on `out`, returns 64. `main` passes `std::env::args_os()`, `Env::from_process()`,
locked stdout and stderr, and returns `ExitCode::from(code)`.

- [ ] **Step 1: Write the failing tests.** `tests/cli.rs`:

```rust
use assert_cmd::Command;

#[test]
fn version_is_printed_on_stdout_when_asked() {
    // Arrange
    let mut droidless = Command::cargo_bin("droidless").unwrap();
    // Act
    let output = droidless.arg("--version").output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "droidless 0.0.0\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn exit_is_64_and_stdout_is_empty_when_an_option_is_unknown_under_json() {
    // Arrange
    let mut droidless = Command::cargo_bin("droidless").unwrap();
    // Act
    let output = droidless.args(["--json", "--no-such-option"]).output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[usage] "));
    assert!(stderr.trim_end().ends_with("— run droidless --help"));
}

#[test]
fn exit_is_64_when_no_command_is_given() {
    // Arrange
    let mut droidless = Command::cargo_bin("droidless").unwrap();
    // Act
    let output = droidless.output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}
```

`src/cli_test.rs`:

```rust
#[test]
fn no_option_is_named_like_a_secret_when_the_whole_command_tree_is_walked() {
    // Arrange
    let forbidden = ["password", "passphrase", "secret", "token", "private-key", "credential"];
    let mut pending = vec![<Cli as clap::CommandFactory>::command()];
    let mut offenders = Vec::new();
    // Act
    while let Some(command) = pending.pop() {
        for arg in command.get_arguments() {
            let name = arg.get_long().unwrap_or_else(|| arg.get_id().as_str()).to_ascii_lowercase();
            if forbidden.iter().any(|word| name.contains(word)) {
                offenders.push(format!("{} --{name}", command.get_name()));
            }
        }
        pending.extend(command.get_subcommands().cloned());
    }
    // Assert
    assert!(offenders.is_empty(), "secrets never come from argv: {offenders:?}");
}
```

- [ ] **Step 2:** Run `cargo test -p droidless-cli`. Expected: does not compile, then (with stubs) the three end-to-end tests fail.
- [ ] **Step 3:** Implement `cli.rs`, `app.rs` and `main.rs`. Use `Cli::try_parse_from`; map
  `clap::error::ErrorKind::DisplayHelp` and `DisplayVersion` to stdout and 0, everything else as
  above. No `process::exit`.
- [ ] **Step 4:** Run `cargo test -p droidless-cli`. Expected: 4 passed.
- [ ] **Step 5:** Run `cargo run -q -p droidless-cli -- --version | head -c0; echo "exit ${PIPESTATUS[0]}"`.
  Expected: `exit 0` and no panic text.
- [ ] **Step 6:** Commit: `feat(cli): add the droidless binary with its shared options`.

### Task 9: The gate

**Files:**
- Create: `justfile`, `lefthook.yml`, `committed.toml`, `typos.toml`, `deny.toml`, `cliff.toml`,
  `lanekeep.json`, `lanekeep/rules/**`, `lanekeep/fixtures/**`, `lanekeep/selftest.sh`,
  `scripts/check-doc-links.py`, `docs/README.md`, `docs/architecture.md`

- [ ] **Step 1:** Copy unchanged: `$BK/committed.toml`, `$BK/cliff.toml`, `$BK/lefthook.yml`,
  `$XL/scripts/check-doc-links.py`.
- [ ] **Step 2:** Copy and adapt `$BK/deny.toml`: under `[bans]` add
  `deny = [{ crate = "native-tls" }, { crate = "openssl" }, { crate = "openssl-sys" }]`.
- [ ] **Step 3:** Copy and adapt `$BK/typos.toml`: `extend-exclude = ["target/", "*.lock"]`;
  `[default.extend-words]` holds only `droidless = "droidless"`.
- [ ] **Step 4:** Copy `$BK/lanekeep/` whole. In `selftest.sh`, `fixtures/lanekeep.json` and every
  rule file, replace the namespace `bucketkeep` with `droidless`. In
  `rules/approved-dependencies.rule.ts` replace the list with exactly: `clap`, `serde`,
  `serde_json`, `zeroize`, `assert_cmd`, each with its reason. In the `unsafe-confined` fixtures
  keep the cases; the allowed path becomes `**/droidless-sys/**`. Rewrite the
  `approved-dependencies` fixture manifests so the good case names only crates on the new list
  and each bad case still names one that is not.
- [ ] **Step 5:** Write `lanekeep.json` from `$BK/lanekeep.json`: `"namespaces": ["droidless"]`;
  the `no-restricted-calls` list becomes:

| `call` | allowed only in | `reason` |
|---|---|---|
| `*SystemTime::now`, `*Instant::now` | `crates/droidless-core/src/time.rs`, `crates/droidless-testkit/**` | take time from a `Clock` |
| `*thread::sleep` | `crates/droidless-core/src/time.rs` | sleep through a `Sleeper` |
| `*env::var*`, `*env::vars*` | `crates/droidless-core/src/env.rs` | the environment is read in one place |
| `*env::args*` | `crates/droidless-cli/src/main.rs` | arguments enter in `main` |
| `*process::Command::*` | `crates/droidless-core/src/process.rs` | processes go through a `ProcessRunner` |
| `*process::exit` | nowhere | return an `ExitCode` from `main` |

  and `unsafe-confined` allows `crates/droidless-sys/**`.
- [ ] **Step 6:** Write `justfile` from `$BK/justfile`, keeping `setup`, `fmt`, `fmt-check`,
  `lanekeep`, `typos`, `deny`, `next-version`, `changelog`, with:

```just
check: fmt-check lint test lanekeep typos deny machete docs

lint:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

test:
    cargo nextest run --workspace --all-features --locked

machete:
    cargo machete

docs:
    python3 -I scripts/check-doc-links.py --index docs/README.md README.md CONTRIBUTING.md AGENTS.md SECURITY.md docs/*.md
```

- [ ] **Step 7:** Write `docs/README.md` (an index linking `architecture.md` and the spec) and
  `docs/architecture.md`: the crate table of the spec's Workspace section, marking the three
  crates that exist, and the rule "dependencies point toward `droidless-core`".
- [ ] **Step 8:** Run `just setup && just check`. Expected: every recipe passes;
  `lanekeep/selftest.sh` prints only `ok` lines. Fix what it finds in the code of Tasks 2 to 8,
  never by weakening a rule.
- [ ] **Step 9:** Commit: `build: add the gate that ci and the hooks run`.

### Task 10: Agent and contributor docs

**Files:**
- Create: `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`
- Modify: `README.md`, `docs/README.md`

- [ ] **Step 1:** Write `AGENTS.md` in the shape of `$BK/AGENTS.md`, at most 80 lines: one
  paragraph on what droidless is, with the spec and architecture paths; a "Where does my code
  go?" table for the three crates and their modules (file structure above); golden rules, each
  naming its enforcer:
  1. TDD, red then green (review).
  2. Test shape: `outcome_when_condition`, Arrange/Act/Assert, sibling `*_test.rs` (lanekeep).
  3. Reviewed dependencies (lanekeep `approved-dependencies`).
  4. No `unsafe` outside `droidless-sys` (workspace lint, lanekeep).
  5. No panics, no printing outside `Ui` (clippy).
  6. Secrets are `droidless_core::Secret` and never come from argv (lanekeep `secret-fields`, `cli_test.rs`).
  7. Time, sleep, processes and the environment through their seams (lanekeep restricted calls).
  8. Every error is `[stage] cause — fix` with a code from the table in the spec (`error_test.rs`).
  9. Pinned actions (lanekeep `actions-pinned`).
  10. Conventional commits; the pull request title is the history (`committed`).

  Then the commands: `just check`, `just setup`, `cargo nextest run -p <crate>`,
  `lanekeep check --format agent`.
- [ ] **Step 2:** `CLAUDE.md` holds one line: `@AGENTS.md`.
- [ ] **Step 3:** `CONTRIBUTING.md` from `$BK/CONTRIBUTING.md`, adapted, plus these rules from
  `$XL/CONTRIBUTING.md`: tests pass as root and as a user, under any umask and locale, in
  parallel; CI uses no Google secret; never commit a file of Google's SDK or a capture of Console
  traffic.
- [ ] **Step 4:** `SECURITY.md` from `$BK/SECURITY.md`, adapted. `CHANGELOG.md` from
  `$BK/CHANGELOG.md` (it points to the Releases page).
- [ ] **Step 5:** Link `CONTRIBUTING.md` and `docs/README.md` from `README.md`.
- [ ] **Step 6:** Run `just check`. Expected: passes, including `docs`.
- [ ] **Step 7:** Commit: `docs: add the agent guide and the contributor rules`.

### Task 11: CI

**Files:**
- Create: `.github/workflows/{ci,pr-title,security,codeql}.yml`, `.github/dependabot.yml`

- [ ] **Step 1:** Copy unchanged: `$BK/.github/workflows/pr-title.yml`, `security.yml`,
  `codeql.yml`, `$BK/.github/dependabot.yml`.
- [ ] **Step 2:** Write `ci.yml` from `$BK/.github/workflows/ci.yml`, keeping its header, `on`,
  `permissions`, `concurrency`, `env`, action pins and the final aggregator job, with these jobs:
  - `lint` (ubuntu-24.04): `cargo fmt --all -- --check`; the clippy line of `just lint`;
    `cargo doc` with `RUSTDOCFLAGS: -D warnings`.
  - `test`, matrix `[ubuntu-24.04, ubuntu-24.04-arm, macos-15, windows-2025]`:
    `taiki-e/install-action` with `tool: cargo-nextest@<the version in $BK or newer>`, then
    `cargo nextest run --workspace --all-features --locked`.
  - `lanekeep`: as in bucketkeep.
  - `hygiene`: typos, `cargo deny check`, `cargo machete`, and the `docs` recipe's command.
  - `ci`: `needs: [lint, test, lanekeep, hygiene]`, bucketkeep's "Every job passed" step.
  No `wasm`, `s3-compat` or benchmark job.
- [ ] **Step 3:** Run `just lanekeep`. Expected: `actions-pinned` reports nothing.
- [ ] **Step 4:** Commit: `ci: check every push on linux, macos and windows`.

### Task 12: The GitHub repository

Creating a public repository is visible to everyone and is the owner's call: **stop and ask the
owner to confirm before Step 2.**

**Files:**
- Create: `scripts/github-settings.sh`

- [ ] **Step 1:** Write `scripts/github-settings.sh` from `$XL/scripts/github-settings.sh`:
  default repository `fmsouza/droidless`; the required status checks are exactly
  `{ "context": "title" }` and `{ "context": "ci" }`; in the tag ruleset comment, name
  `nightly.yml` and git-cliff where xless names `release.yml` and `next-version.sh`. Commit on
  `build/foundation`: `build: add the script that applies the repository settings`.
- [ ] **Step 2 (after the owner confirms):**

```bash
gh repo create fmsouza/droidless --public \
  --description "One command-line tool for the whole life of an Android app on Google Play" \
  --source . --remote origin
git push -u origin main
git push -u origin build/foundation
```

- [ ] **Step 3:** Open the pull request.

```bash
gh pr create --base main --head build/foundation \
  --title "build: lay the workspace, the gate and the command-line skeleton" \
  --body "Milestone 1 of docs/superpowers/plans/2026-11-30-m1-foundation.md."
```

- [ ] **Step 4:** Wait for the checks. Expected: `title` and `ci` pass, with `test` green on all
  four runners. Fix failures on the branch with new commits.
- [ ] **Step 5:** Run `scripts/github-settings.sh`. Expected: `created ruleset 'main protection'`
  and `created ruleset 'release tags'`.
- [ ] **Step 6:** The owner squash-merges the pull request. Do not merge it yourself.
- [ ] **Step 7:** Write `docs/acceptance-m1.md`: the scope line, a `# | Criterion | Result` table
  (gate green locally; `ci` green on four runners; `droidless --version`; exit 64 on a usage
  error; rulesets applied; squash-only merging), and what was not checked. Link it from `docs/README.md`, or the `docs` recipe fails. Open it as
  its own pull request titled `docs: record the milestone 1 acceptance run`.
