use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::*;
use crate::{Os, Stage};

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// A parent with only what a real child needs to start: `PATH`, and `SystemRoot` on Windows.
fn real_parent(extra: &[(&str, &str)]) -> Env {
    let process = Env::from_process();
    let mut pairs: Vec<(String, String)> = ["PATH", "SystemRoot"]
        .into_iter()
        .filter_map(|name| Some((name.to_string(), process.get(name)?.to_string())))
        .collect();
    pairs.extend(owned(extra));
    Env::from_pairs(pairs)
}

/// A child that runs for about five seconds.
fn long_command() -> Command {
    if cfg!(windows) {
        Command::new("ping").arg("-n").arg("6").arg("127.0.0.1")
    } else {
        Command::new("sleep").arg("5")
    }
}

/// A child that prints its environment.
fn env_command() -> Command {
    if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("set")
    } else {
        Command::new("env")
    }
}

fn names(env: &[(String, String)]) -> Vec<&str> {
    env.iter().map(|(name, _)| name.as_str()).collect()
}

#[test]
fn child_env_drops_droidless_and_google_secrets_when_the_parent_has_them() {
    // Arrange
    let parent = Env::from_pairs([
        ("PATH", "/bin"),
        ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "x"),
        ("GOOGLE_APPLICATION_CREDENTIALS", "/k.json"),
        ("JAVA_HOME", "/jdk"),
    ]);
    let command = Command::new("gradle").env("ANDROID_HOME", "/sdk");
    // Act
    let mut env = child_env(&parent, &command);
    env.sort();
    // Assert
    assert_eq!(
        env,
        owned(&[
            ("ANDROID_HOME", "/sdk"),
            ("DROIDLESS_NO_SECRET_STORE", "1"),
            ("JAVA_HOME", "/jdk"),
            ("PATH", "/bin")
        ])
    );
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
fn child_env_drops_a_secret_whatever_its_case_when_the_system_is_windows() {
    // Arrange
    let parent = Env::for_os(
        Os::Windows,
        [
            ("Droidless_Service_Account", "x"),
            ("Path", "C:\\bin"),
            ("PATH_EXTRA", "1"),
        ],
    );
    let command = Command::new("tool").env("PATH", "D:\\bin");
    // Act
    let env = child_env(&parent, &command);
    // Assert
    assert_eq!(
        env,
        owned(&[
            ("DROIDLESS_NO_SECRET_STORE", "1"),
            ("PATH", "D:\\bin"),
            ("PATH_EXTRA", "1")
        ])
    );
}

#[test]
fn child_env_drops_ci_tokens_and_user_named_secrets_when_the_parent_has_them() {
    // Arrange
    let parent = Env::for_os(
        Os::Linux,
        [
            ("GOOGLE_APPLICATION_CREDENTIALS", "/k.json"),
            ("GOOGLE_OAUTH_ACCESS_TOKEN", "a"),
            ("CLOUDSDK_AUTH_ACCESS_TOKEN", "b"),
            ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "c"),
            ("ACTIONS_ID_TOKEN_REQUEST_URL", "https://example.invalid"),
            ("MY_DEMO_PASSWORD", "d"),
            ("MY_DEMO_PASSWORD_FILE", "/p"),
        ],
    );
    let command = Command::new("tool").scrub(["MY_DEMO_PASSWORD"]);
    // Act
    let env = child_env(&parent, &command);
    // Assert
    assert_eq!(env, owned(&[("DROIDLESS_NO_SECRET_STORE", "1")]));
}

#[test]
fn child_env_follows_the_policy_when_one_is_set() {
    // Arrange
    let parent = Env::for_os(
        Os::Linux,
        [
            ("HOME", "/home/me"),
            ("XDG_DATA_HOME", "/home/me/.local/share"),
            ("AWS_SECRET", "a"),
            ("DROIDLESS_SESSION", "s"),
        ],
    );
    let command = Command::new("tool").env("OWN", "1");
    let only = EnvPolicy::Only(vec!["HOME".to_string(), "XDG_*".to_string()]);
    // Act
    let got = [only, EnvPolicy::Trusted, EnvPolicy::Empty]
        .map(|policy| child_env(&parent, &command.clone().env_policy(policy)));
    // Assert
    assert_eq!(
        names(&got[0]),
        ["DROIDLESS_NO_SECRET_STORE", "HOME", "OWN", "XDG_DATA_HOME"]
    );
    assert_eq!(
        names(&got[1]),
        [
            "AWS_SECRET",
            "DROIDLESS_SESSION",
            "HOME",
            "OWN",
            "XDG_DATA_HOME"
        ]
    );
    assert_eq!(names(&got[2]), ["OWN"]);
}

#[test]
fn run_is_a_run_error_when_the_program_does_not_exist() {
    // Arrange
    let runner = SystemProcessRunner::new(Env::from_pairs([("PATH", "")]));
    // Act
    let error = runner
        .run(&Command::new("droidless-no-such-program"))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("droidless-no-such-program"));
}

#[test]
fn run_gives_the_child_only_the_scrubbed_environment_when_the_test_process_has_more() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[("DROIDLESS_X", "x")]));
    // Act
    let output = runner.run(&env_command().env("KEEP", "yes")).unwrap();
    // Assert
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(output.status, 0, "{printed}");
    assert!(lines.contains(&"KEEP=yes"), "{printed}");
    assert!(lines.contains(&"DROIDLESS_NO_SECRET_STORE=1"), "{printed}");
    assert!(
        !lines.iter().any(|line| line.starts_with("DROIDLESS_X=")),
        "{printed}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("CARGO_")),
        "{printed}"
    );
}

#[cfg(windows)]
#[test]
fn run_gives_the_child_the_commands_path_when_the_parent_spells_it_path() {
    // Arrange
    let process = Env::from_process();
    let path = process.get("PATH").unwrap_or_default().to_string();
    let root = process.get("SystemRoot").unwrap_or_default().to_string();
    let parent = Env::for_os(Os::Windows, [("Path", path.clone()), ("SystemRoot", root)]);
    let runner = SystemProcessRunner::new(parent);
    let command = Command::new("cmd")
        .arg("/C")
        .arg("echo %PATH%")
        .env("PATH", format!("{path};C:\\droidless-marker"));
    // Act
    let output = runner.run(&command).unwrap();
    // Assert
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(printed.contains("C:\\droidless-marker"), "{printed}");
}

#[test]
fn run_applies_the_pre_spawn_hook_when_the_policy_is_tool_and_not_when_trusted() {
    // Arrange
    fn mark(process: &mut std::process::Command) {
        process.env("DROIDLESS_TEST_HOOKED", "1");
    }
    let hooks = ProcessHooks {
        pre_spawn: mark,
        kill_tree: |_| {},
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    // Act
    let tool = runner.run(&env_command()).unwrap();
    let trusted = runner
        .run(&env_command().env_policy(EnvPolicy::Trusted))
        .unwrap();
    // Assert
    let hooked = |output: &Output| {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line == "DROIDLESS_TEST_HOOKED=1")
    };
    assert!(hooked(&tool));
    assert!(!hooked(&trusted));
}

#[test]
fn run_is_a_run_error_when_the_child_outlives_its_timeout() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = long_command().timeout(Duration::from_millis(200));
    // Act
    let error = runner.run(&command).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("did not finish"), "{error}");
}

static KILLED: AtomicU32 = AtomicU32::new(0);

#[test]
fn run_calls_the_kill_tree_hook_with_the_pid_when_the_child_outlives_its_timeout() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |pid| KILLED.store(pid, Ordering::SeqCst),
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = long_command().timeout(Duration::from_millis(200));
    // Act
    let error = runner.run(&command).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert_ne!(KILLED.load(Ordering::SeqCst), 0);
}

#[cfg(unix)]
#[test]
fn run_returns_at_the_timeout_when_a_grandchild_holds_the_pipes() {
    // Arrange
    use crate::{Clock, SystemClock};
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = Command::new("sh")
        .arg("-c")
        .arg("sleep 5 & wait")
        .timeout(Duration::from_millis(200));
    // Act
    let before = SystemClock.now();
    let result = runner.run(&command);
    let after = SystemClock.now();
    // Assert
    assert!(result.is_err());
    let waited = after.duration_since(before).unwrap_or_default();
    assert!(waited < Duration::from_secs(2), "{waited:?}");
}

#[test]
fn run_returns_the_status_and_no_output_when_the_streams_are_inherited() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("exit 7")
    } else {
        Command::new("sh").arg("-c").arg("exit 7")
    };
    // Act
    let output = runner.run(&command.streams(Streams::Inherited)).unwrap();
    // Assert
    assert_eq!(output.status, 7);
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn run_is_a_run_error_when_the_streams_are_null() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    // Act
    let error = runner
        .run(&long_command().streams(Streams::Null))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
}

#[test]
fn spawn_returns_at_once_and_kill_stops_the_child_when_it_would_sleep_for_seconds() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    // Act
    let mut child = runner
        .spawn(&long_command().streams(Streams::Null))
        .unwrap();
    // Assert
    assert_ne!(child.id(), 0);
    assert!(child.kill().is_ok());
    assert!(child.wait().is_ok());
}

static SPAWN_HOOKED: AtomicBool = AtomicBool::new(false);

#[test]
fn spawn_applies_the_pre_spawn_hook_when_the_streams_are_null_and_the_env_empty() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| SPAWN_HOOKED.store(true, Ordering::SeqCst),
        kill_tree: |_| {},
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = long_command()
        .env_policy(EnvPolicy::Empty)
        .streams(Streams::Null);
    // Act
    let mut child = runner.spawn(&command).unwrap();
    // Assert
    assert!(SPAWN_HOOKED.load(Ordering::SeqCst));
    assert!(child.kill().is_ok());
    assert!(child.wait().is_ok());
}

#[test]
fn spawn_is_a_run_error_when_the_streams_are_captured() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    // Act
    let error = runner.spawn(&long_command()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
}

#[test]
fn debug_of_a_command_shows_no_stdin_when_it_carries_a_secret() {
    // Arrange
    let command = Command::new("tool").stdin_secret(&Secret::from("s3cret".to_string()));
    // Act
    let shown = format!("{command:?}");
    // Assert
    assert!(!shown.contains("s3cret"), "{shown}");
    assert!(shown.contains("Some(<6 bytes>)"), "{shown}");
}

#[test]
fn debug_hides_env_values_and_stdin_when_command_holds_a_secret() {
    // Arrange
    let command = Command {
        cwd: Some(PathBuf::from("/work")),
        stdin: Some(Zeroizing::new(b"s3cr3t-value".to_vec())),
        ..Command::new("gradle")
            .arg("bundleRelease")
            .env("STORE_PASSWORD", "s3cr3t-value")
            .scrub(["MY_DEMO_PASSWORD"])
            .timeout(Duration::from_secs(9))
    };
    // Act
    let shown = format!("{command:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    for part in [
        "gradle",
        "bundleRelease",
        "STORE_PASSWORD",
        "/work",
        "Some(<12 bytes>)",
        "Tool",
        "Captured",
        "MY_DEMO_PASSWORD",
        "9s",
    ] {
        assert!(shown.contains(part), "{part} missing from {shown}");
    }
}

#[test]
fn debug_hides_streams_when_output_holds_a_secret() {
    // Arrange
    let output = Output {
        status: 3,
        stdout: Zeroizing::new(b"s3cr3t-value".to_vec()),
        stderr: Zeroizing::new(b"s3cr3t-value!".to_vec()),
    };
    // Act
    let shown = format!("{output:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    for part in ["status: 3", "<12 bytes>", "<13 bytes>"] {
        assert!(shown.contains(part), "{part} missing from {shown}");
    }
}

#[test]
fn debug_hides_values_when_system_process_runner_holds_a_secret() {
    // Arrange
    let runner = SystemProcessRunner::new(Env::from_pairs([("API_TOKEN", "s3cr3t-value")]));
    // Act
    let shown = format!("{runner:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    assert!(shown.contains("API_TOKEN"), "{shown}");
}

/// Set in a child that is this test binary again: the role it plays for the test that started it.
#[cfg(unix)]
const ROLE: &str = "DROIDLESS_CORE_TEST_ROLE";

#[cfg(unix)]
#[test]
fn child_stdout_goes_to_stderr_when_streams_are_stderr() {
    // Arrange
    let test = "process::tests::child_stdout_goes_to_stderr_when_streams_are_stderr";
    if Env::from_process().get(ROLE).is_some() {
        // The re-run of this test as a child: it only runs the command.
        let runner = SystemProcessRunner::new(real_parent(&[]));
        let command = Command::new("sh")
            .arg("-c")
            .arg("echo out-from-child")
            .streams(Streams::Stderr);
        let output = runner.run(&command).unwrap();
        assert_eq!(output.status, 0);
        assert!(output.stdout.is_empty());
        return;
    }
    // Act
    let runner = SystemProcessRunner::new(Env::from_process());
    let command = Command::new(Env::current_program().unwrap().to_string_lossy())
        .arg(test)
        .arg("--exact")
        .arg("--nocapture")
        .env(ROLE, "1")
        .env_policy(EnvPolicy::Trusted);
    let output = runner.run(&command).unwrap();
    // Assert
    let out = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status, 0, "{out}{err}");
    assert!(err.lines().any(|line| line == "out-from-child"), "{err}");
    assert!(!out.contains("out-from-child"), "{out}");
}

#[cfg(unix)]
#[test]
fn child_reads_the_value_when_the_command_has_a_secret_env() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = Command::new("sh")
        .arg("-c")
        .arg("printf %s \"$X\"")
        .secret_env("X", &Secret::from("s3cr3t-value".to_string()));
    // Act
    let output = runner.run(&command).unwrap();
    // Assert
    assert_eq!(output.status, 0);
    assert_eq!(&*output.stdout, b"s3cr3t-value");
}

#[test]
fn debug_names_secret_env_without_its_value_when_the_command_has_one() {
    // Arrange
    let command = Command::new("jarsigner").secret_env(
        "DROIDLESS_JARSIGNER_STOREPASS",
        &Secret::from("s3cr3t-value".to_string()),
    );
    // Act
    let shown = format!("{command:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    assert!(shown.contains("DROIDLESS_JARSIGNER_STOREPASS"), "{shown}");
}

#[test]
fn child_env_leaves_out_secret_env_when_listed() {
    // Arrange
    let parent = Env::from_pairs([("PATH", "/bin")]);
    let command = Command::new("tool")
        .env("OWN", "1")
        .secret_env("DROIDLESS_X", &Secret::from("s3cr3t-value".to_string()));
    // Act
    let env = child_env(&parent, &command);
    let secret = child_secret_env(&command);
    // Assert
    assert_eq!(names(&env), ["DROIDLESS_NO_SECRET_STORE", "OWN", "PATH"]);
    assert!(!format!("{env:?}").contains("s3cr3t-value"));
    assert_eq!(secret, [("DROIDLESS_X", "s3cr3t-value")]);
}

#[test]
fn run_starts_the_child_when_streams_are_stderr() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("exit 3")
    } else {
        Command::new("sh").arg("-c").arg("exit 3")
    };
    // Act
    let output = runner.run(&command.streams(Streams::Stderr)).unwrap();
    // Assert
    assert_eq!(output.status, 3);
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn spawn_is_an_error_when_streams_are_stderr() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    // Act
    let error = runner
        .spawn(&long_command().streams(Streams::Stderr))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("stderr"), "{error}");
}

static INHERITED_HOOKED: AtomicBool = AtomicBool::new(false);

#[test]
fn pre_spawn_hook_is_skipped_when_run_starts_an_inherited_child() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| INHERITED_HOOKED.store(true, Ordering::SeqCst),
        kill_tree: |_| {},
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("exit 0")
    } else {
        Command::new("sh").arg("-c").arg("exit 0")
    };
    // Act
    let inherited = runner
        .run(&command.clone().streams(Streams::Inherited))
        .unwrap();
    let hooked_after_inherited = INHERITED_HOOKED.load(Ordering::SeqCst);
    let stderr = runner.run(&command.streams(Streams::Stderr)).unwrap();
    // Assert
    assert_eq!(inherited.status, 0);
    assert!(!hooked_after_inherited);
    assert_eq!(stderr.status, 0);
    assert!(INHERITED_HOOKED.load(Ordering::SeqCst));
}

static STARTED: AtomicU32 = AtomicU32::new(0);
static ENDED: AtomicU32 = AtomicU32::new(0);

#[test]
fn run_reports_the_pid_to_the_started_and_ended_hooks_when_a_child_runs() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |pid| STARTED.store(pid, Ordering::SeqCst),
        ended: |pid| ENDED.store(pid, Ordering::SeqCst),
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("exit 0")
    } else {
        Command::new("sh").arg("-c").arg("exit 0")
    };
    // Act
    let output = runner.run(&command).unwrap();
    // Assert
    assert_eq!(output.status, 0);
    assert_ne!(STARTED.load(Ordering::SeqCst), 0);
    assert_eq!(STARTED.load(Ordering::SeqCst), ENDED.load(Ordering::SeqCst));
}

/// A runner that records what it was given and answers 0.
#[derive(Debug, Default)]
struct Recording {
    ran: std::sync::Mutex<Vec<Command>>,
}

impl ProcessRunner for Recording {
    fn run(&self, command: &Command) -> Result<Output> {
        self.ran
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(command.clone());
        Ok(Output {
            status: 0,
            stdout: Vec::new().into(),
            stderr: Vec::new().into(),
        })
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        self.run(command)?;
        Err(start_error(&command.program, "not started"))
    }
}

#[test]
fn scrubbing_keeps_its_names_from_the_child_when_a_command_names_none() {
    // Arrange
    let recording = std::sync::Arc::new(Recording::default());
    let names = vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()];
    let runner = Scrubbing::new(recording.clone(), names);
    let parent = Env::from_pairs([("MY_KEY", "a"), ("MY_KEY_PASSWORD", "b"), ("PATH", "/bin")]);
    let command = Command::new("git").arg("--version").scrub(["OTHER"]);
    // Act
    runner.run(&command).unwrap();
    let _ = runner.spawn(&command);
    // Assert
    let ran = recording.ran.lock().unwrap().clone();
    assert_eq!(ran.len(), 2);
    for command in &ran {
        assert_eq!(command.scrub, ["OTHER", "MY_KEY", "MY_KEY_PASSWORD"]);
        let names: Vec<String> = child_env(&parent, command)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["DROIDLESS_NO_SECRET_STORE", "PATH"]);
    }
}

#[cfg(unix)]
#[test]
fn child_echoes_through_fd_3_and_4_when_spawned_with_a_devtools_pipe() {
    // Arrange
    use std::io::{Read as _, Write as _};
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = Command::new("sh")
        .arg("-c")
        .arg("head -c 5 <&3 >&4")
        .streams(Streams::Null);
    // Act
    let (mut child, mut pipe) = runner.spawn_with_devtools_pipe(&command).unwrap();
    pipe.to_child.write_all(b"hello").unwrap();
    drop(pipe.to_child);
    let mut echoed = Vec::new();
    pipe.from_child.read_to_end(&mut echoed).unwrap();
    // Assert
    assert_eq!(echoed, b"hello");
    assert_eq!(child.wait().unwrap(), 0);
}

#[test]
fn spawn_with_devtools_pipe_refuses_captured_streams_when_asked_to_capture() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let spawned = runner.spawn(&long_command()).unwrap_err();
    // Act
    let error = runner
        .spawn_with_devtools_pipe(&long_command())
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), spawned.stage());
    assert_eq!(error.to_string(), spawned.to_string());
}

#[test]
fn spawn_with_devtools_pipe_refuses_when_the_runner_has_no_pipe_support() {
    // Arrange
    let runner = Recording::default();
    let command = Command::new("chrome").streams(Streams::Null);
    // Act
    let error = runner
        .spawn_with_devtools_pipe(&command)
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(
        error
            .to_string()
            .contains("chrome cannot be given a devtools pipe"),
        "{error}"
    );
    assert!(runner.ran.lock().unwrap().is_empty());
}

/// A runner that records the commands it is asked to give a devtools pipe, and starts none.
#[derive(Debug, Default)]
struct PipeRecording {
    piped: std::sync::Mutex<Vec<Command>>,
}

impl ProcessRunner for PipeRecording {
    fn run(&self, command: &Command) -> Result<Output> {
        Err(start_error(&command.program, "not run"))
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        Err(start_error(&command.program, "not started"))
    }

    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        self.piped
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(command.clone());
        Err(start_error(&command.program, "not piped"))
    }
}

#[test]
fn scrubbing_forwards_the_devtools_pipe_when_it_wraps_a_runner() {
    // Arrange
    let recording = std::sync::Arc::new(PipeRecording::default());
    let runner = Scrubbing::new(recording.clone(), vec!["MY_KEY".to_owned()]);
    let command = Command::new("chrome")
        .streams(Streams::Null)
        .scrub(["OTHER"]);
    // Act
    let error = runner
        .spawn_with_devtools_pipe(&command)
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert!(error.to_string().contains("not piped"), "{error}");
    let piped = recording.piped.lock().unwrap().clone();
    assert_eq!(piped.len(), 1);
    assert_eq!(piped[0].scrub, ["OTHER", "MY_KEY"]);
}

#[test]
fn try_wait_returns_none_when_the_child_still_runs() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let mut child = runner
        .spawn(&long_command().streams(Streams::Null))
        .unwrap();
    // Act
    let status = child.try_wait();
    // Assert
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(status.unwrap(), None);
}

#[test]
fn try_wait_returns_the_code_when_the_child_has_exited() {
    // Arrange
    let runner = SystemProcessRunner::new(real_parent(&[]));
    let command = if cfg!(windows) {
        Command::new("cmd").arg("/C").arg("exit 3")
    } else {
        Command::new("sh").arg("-c").arg("exit 3")
    };
    let mut child = runner.spawn(&command.streams(Streams::Null)).unwrap();
    // Act
    let mut status = None;
    for _ in 0..5_000_000 {
        status = child.try_wait().unwrap();
        if status.is_some() {
            break;
        }
        std::thread::yield_now();
    }
    // Assert
    assert_eq!(status, Some(3));
}

#[cfg(unix)]
static PIPED_STARTED: AtomicU32 = AtomicU32::new(0);
#[cfg(unix)]
static PIPED_ENDED: AtomicU32 = AtomicU32::new(0);
#[cfg(unix)]
static PIPED_ENDS: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn piped_child_calls_ended_once_when_reaped() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |pid| PIPED_STARTED.store(pid, Ordering::SeqCst),
        ended: |pid| {
            PIPED_ENDED.store(pid, Ordering::SeqCst);
            PIPED_ENDS.fetch_add(1, Ordering::SeqCst);
        },
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .streams(Streams::Null);
    // Act
    let (mut child, _pipe) = runner.spawn_with_devtools_pipe(&command).unwrap();
    let started = PIPED_STARTED.load(Ordering::SeqCst);
    let ends_before_reaping = PIPED_ENDS.load(Ordering::SeqCst);
    child.wait().unwrap();
    child.try_wait().unwrap();
    child.wait().unwrap();
    child.kill().unwrap();
    // Assert
    assert_eq!(started, child.id());
    assert_eq!(ends_before_reaping, 0);
    assert_eq!(PIPED_ENDS.load(Ordering::SeqCst), 1);
    assert_eq!(PIPED_ENDED.load(Ordering::SeqCst), child.id());
}

#[cfg(unix)]
static KILLED_STARTED: AtomicU32 = AtomicU32::new(0);
#[cfg(unix)]
static KILLED_ENDED: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn piped_child_calls_ended_when_killed() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |pid| KILLED_STARTED.store(pid, Ordering::SeqCst),
        ended: |pid| KILLED_ENDED.store(pid, Ordering::SeqCst),
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let (mut child, _pipe) = runner
        .spawn_with_devtools_pipe(&long_command().streams(Streams::Null))
        .unwrap();
    // Act
    child.kill().unwrap();
    // Assert
    assert_ne!(KILLED_STARTED.load(Ordering::SeqCst), 0);
    assert_eq!(KILLED_ENDED.load(Ordering::SeqCst), child.id());
    assert_eq!(child.try_wait().unwrap(), Some(-1));
}

#[cfg(unix)]
static GROUP_KILLED: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn piped_child_kills_its_group_when_killed_while_it_runs() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |pid| GROUP_KILLED.store(pid, Ordering::SeqCst),
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let (mut child, _pipe) = runner
        .spawn_with_devtools_pipe(&long_command().streams(Streams::Null))
        .unwrap();
    // Act
    child.kill().unwrap();
    // Assert
    assert_eq!(GROUP_KILLED.load(Ordering::SeqCst), child.id());
}

#[cfg(unix)]
static REAPED_GROUP_KILLED: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn piped_child_leaves_the_group_alone_when_killed_after_it_was_reaped() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |pid| REAPED_GROUP_KILLED.store(pid, Ordering::SeqCst),
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .streams(Streams::Null);
    let (mut child, _pipe) = runner.spawn_with_devtools_pipe(&command).unwrap();
    child.wait().unwrap();
    // Act
    child.kill().unwrap();
    // Assert
    assert_eq!(REAPED_GROUP_KILLED.load(Ordering::SeqCst), 0);
}

#[cfg(unix)]
#[test]
fn piped_child_takes_what_it_started_when_killed_with_the_session_hooks() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: droidless_sys::unix::own_session,
        kill_tree: droidless_sys::unix::kill_group,
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    // A browser and the helper it starts, which stays in its group; it says so once both run.
    let command = Command::new("sh")
        .arg("-c")
        .arg("sleep 30 & echo started >&4; wait")
        .streams(Streams::Null);
    let (mut child, mut pipe) = runner.spawn_with_devtools_pipe(&command).unwrap();
    let group = child.id();
    let mut started = [0u8; 8];
    std::io::Read::read_exact(&mut pipe.from_child, &mut started).unwrap();
    // Act
    child.kill().unwrap();
    // Assert
    let gone = (0..500).any(|_| {
        let left = droidless_sys::unix::group_has_a_process(group);
        if left {
            crate::Sleeper::sleep(&crate::ThreadSleeper, Duration::from_millis(10));
        }
        !left
    });
    assert!(gone, "the group {group} still has a process");
}

#[cfg(unix)]
static WATCHED_STARTED: AtomicU32 = AtomicU32::new(0);
#[cfg(unix)]
static WATCHED_ENDED: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn spawn_watched_tells_started_and_ended_when_the_child_runs_and_is_reaped() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |pid| WATCHED_STARTED.store(pid, Ordering::SeqCst),
        ended: |pid| WATCHED_ENDED.store(pid, Ordering::SeqCst),
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let command = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .streams(Streams::Null);
    // Act
    let mut child = runner.spawn_watched(&command).unwrap();
    let started = WATCHED_STARTED.load(Ordering::SeqCst);
    let ended_before = WATCHED_ENDED.load(Ordering::SeqCst);
    child.wait().unwrap();
    // Assert
    assert_eq!(started, child.id());
    assert_eq!(ended_before, 0);
    assert_eq!(WATCHED_ENDED.load(Ordering::SeqCst), child.id());
}

#[cfg(unix)]
#[test]
fn spawn_watched_takes_what_it_started_when_killed_with_the_session_hooks() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: droidless_sys::unix::own_session,
        kill_tree: droidless_sys::unix::kill_group,
        started: |_| {},
        ended: |_| {},
    };
    let runner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    // A browser window and the helper it starts, which stays in its group.
    let command = Command::new("sh")
        .arg("-c")
        .arg("sleep 30 & wait")
        .streams(Streams::Null);
    let mut child = runner.spawn_watched(&command).unwrap();
    let group = child.id();
    let helper_runs = (0..500).any(|_| {
        let listed = SystemProcessRunner::new(real_parent(&[]))
            .run(
                &Command::new("pgrep")
                    .arg("-g")
                    .arg(group.to_string())
                    .streams(Streams::Captured),
            )
            .map(|out| String::from_utf8_lossy(&out.stdout).lines().count())
            .unwrap_or(0);
        if listed < 2 {
            crate::Sleeper::sleep(&crate::ThreadSleeper, Duration::from_millis(10));
        }
        listed >= 2
    });
    // Act
    child.kill().unwrap();
    // Assert
    assert!(helper_runs, "the helper never started in the group {group}");
    let gone = (0..500).any(|_| {
        let left = droidless_sys::unix::group_has_a_process(group);
        if left {
            crate::Sleeper::sleep(&crate::ThreadSleeper, Duration::from_millis(10));
        }
        !left
    });
    assert!(gone, "the group {group} still has a process");
}

#[cfg(unix)]
static SCRUBBED_STARTED: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
#[test]
fn scrubbing_hands_the_child_to_the_watching_runner_when_spawn_watched() {
    // Arrange
    let hooks = ProcessHooks {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |pid| SCRUBBED_STARTED.store(pid, Ordering::SeqCst),
        ended: |_| {},
    };
    let inner = SystemProcessRunner::new(real_parent(&[])).with_hooks(hooks);
    let runner = Scrubbing::new(std::sync::Arc::new(inner), vec!["MY_KEY".to_owned()]);
    let command = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .streams(Streams::Null);
    // Act
    let mut child = runner.spawn_watched(&command).unwrap();
    // Assert
    assert_eq!(SCRUBBED_STARTED.load(Ordering::SeqCst), child.id());
    child.wait().unwrap();
}

#[test]
fn spawn_watched_spawns_as_spawn_does_when_the_runner_watches_nothing() {
    // Arrange
    let runner = Recording::default();
    let command = long_command().streams(Streams::Null);
    // Act
    let spawned = runner.spawn_watched(&command);
    // Assert: `Recording` records each spawn, then refuses it.
    assert!(spawned.is_err());
    assert_eq!(runner.ran.lock().unwrap().clone(), [command]);
}
