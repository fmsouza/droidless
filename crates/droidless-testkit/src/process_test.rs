use zeroize::Zeroizing;

use droidless_core::{Stage, Streams};

use super::*;

fn output(status: i32, stdout: &[u8], stderr: &[u8]) -> Output {
    Output {
        status,
        stdout: Zeroizing::new(stdout.to_vec()),
        stderr: Zeroizing::new(stderr.to_vec()),
    }
}

#[test]
fn run_returns_the_scripted_outputs_in_order_when_called_twice() {
    // Arrange
    let first = output(0, b"a", b"");
    let second = output(3, b"", b"b");
    let runner = ScriptedProcessRunner::new()
        .then(first.clone())
        .then(second.clone());
    // Act
    let got = [
        runner.run(&Command::new("one")).unwrap(),
        runner.run(&Command::new("two")).unwrap(),
    ];
    // Assert
    assert_eq!(got, [first, second]);
    assert_eq!(
        runner
            .ran()
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
        ["one", "two"]
    );
}

#[test]
fn spawn_gives_a_child_with_the_scripted_status_when_the_runner_is_scripted() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(3, b"", b""));
    // Act
    let mut child = runner
        .spawn(&Command::new("agent").streams(Streams::Null))
        .unwrap();
    // Assert
    assert_eq!(child.id(), 1);
    assert_eq!(child.wait().unwrap(), 3);
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn killed_counts_the_kills_when_a_spawned_child_is_killed() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let mut child = runner
        .spawn(&Command::new("agent").streams(Streams::Null))
        .unwrap();
    // Act
    child.kill().unwrap();
    // Assert
    assert_eq!(runner.killed(), 1);
}

#[test]
fn run_is_a_run_error_when_the_scripted_command_has_null_streams() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, b"", b""));
    // Act
    let error = runner
        .run(&Command::new("tool").streams(Streams::Null))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
}

#[test]
fn spawn_is_a_run_error_when_the_scripted_command_has_captured_streams() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = runner.spawn(&Command::new("agent")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
}

#[test]
fn then_doing_runs_the_effect_before_answering_when_scripted() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("made");
    let seen = marker.clone();
    let answer = output(0, b"done", b"");
    let runner = ScriptedProcessRunner::new().then_doing(
        answer.clone(),
        Box::new(move |command| {
            assert_eq!(command.program, "gradle");
            std::fs::write(&seen, b"x")
        }),
    );
    // Act
    let got = runner.run(&Command::new("gradle")).unwrap();
    // Assert
    assert_eq!(got, answer);
    assert!(marker.exists());
}

fn pipe_answering(bytes: &[u8]) -> DevtoolsPipe {
    DevtoolsPipe {
        to_child: Box::new(std::io::sink()),
        from_child: Box::new(std::io::Cursor::new(bytes.to_vec())),
    }
}

#[test]
fn spawn_with_devtools_pipe_gives_the_queued_pipe_when_one_is_queued() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then_piped(pipe_answering(b"{}"))
        .then(output(0, b"", b""));
    // Act
    let (mut child, mut pipe) = runner
        .spawn_with_devtools_pipe(&Command::new("chrome").streams(Streams::Null))
        .unwrap();
    // Assert
    let mut answer = Vec::new();
    pipe.from_child.read_to_end(&mut answer).unwrap();
    assert_eq!(answer, b"{}");
    assert_eq!(child.id(), 1);
    assert_eq!(child.wait().unwrap(), 0);
    assert_eq!(runner.ran()[0].program, "chrome");
}

#[test]
fn spawn_with_devtools_pipe_is_an_error_when_no_pipe_is_queued() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, b"", b""));
    // Act
    let error = runner
        .spawn_with_devtools_pipe(&Command::new("chrome").streams(Streams::Null))
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(
        error.to_string().contains("no scripted pipe left"),
        "{error}"
    );
}

#[test]
fn spawn_with_devtools_pipe_is_a_run_error_when_the_streams_are_captured() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then_piped(pipe_answering(b""));
    // Act
    let error = runner
        .spawn_with_devtools_pipe(&Command::new("chrome"))
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(runner.ran().is_empty());
}

#[test]
fn try_wait_takes_the_queued_status_when_one_is_queued() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(4, b"", b""));
    let mut child = runner
        .spawn(&Command::new("chrome").streams(Streams::Null))
        .unwrap();
    // Act
    let first = child.try_wait().unwrap();
    // Assert
    assert_eq!(first, Some(4));
    assert_eq!(child.wait().unwrap(), 4);
}

#[test]
fn try_wait_returns_none_when_no_status_is_queued() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let mut child = runner
        .spawn(&Command::new("chrome").streams(Streams::Null))
        .unwrap();
    // Act
    let status = child.try_wait().unwrap();
    // Assert
    assert_eq!(status, None);
}

#[test]
fn watched_names_the_programs_spawned_watched_when_one_of_two_spawns_is() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    // Act
    runner
        .spawn(&Command::new("agent").streams(Streams::Null))
        .unwrap();
    runner
        .spawn_watched(&Command::new("chrome").streams(Streams::Null))
        .unwrap();
    // Assert
    assert_eq!(runner.watched(), ["chrome"]);
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn spawn_watched_is_a_run_error_when_the_scripted_command_has_captured_streams() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = runner.spawn_watched(&Command::new("chrome")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(runner.watched().is_empty());
}
