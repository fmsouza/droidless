use droidless_core::{Env, Messages};
use tempfile::TempDir;

use super::*;

/// The variables that name droidless's directories, all under `dir`.
fn scratch(dir: &TempDir) -> Env {
    let at = |name: &str| dir.path().join(name).display().to_string();
    Env::from_pairs([
        ("HOME", at("home")),
        ("APPDATA", at("appdata")),
        ("LOCALAPPDATA", at("local")),
    ])
}

struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn run_args(args: &[&str], env: &Env, out: &mut dyn Write) -> (u8, String) {
    let mut argv = vec![OsString::from("droidless")];
    argv.extend(args.iter().map(OsString::from));
    let (messages, captured) = Messages::capture();
    let mut input = std::io::Cursor::new(Vec::new());
    let io = Io {
        input: &mut input,
        out,
        messages,
        terminal: false,
    };
    (run(argv, env, io), captured.text())
}

#[test]
fn help_is_exit_0_and_writes_no_message_when_stdout_is_a_closed_pipe() {
    // Arrange
    let mut out = Closed;
    // Act
    let (code, messages) = run_args(&["--help"], &Env::default(), &mut out);
    // Assert
    assert_eq!(code, 0);
    assert_eq!(messages, "");
}

#[test]
fn version_is_exit_0_and_writes_no_message_when_stdout_is_a_closed_pipe() {
    // Arrange
    let mut out = Closed;
    // Act
    let (code, messages) = run_args(&["--version"], &Env::default(), &mut out);
    // Assert
    assert_eq!(code, 0);
    assert_eq!(messages, "");
}

#[test]
fn exit_is_64_with_help_in_the_messages_when_there_are_no_arguments() {
    // Arrange
    let mut out = Vec::new();
    // Act
    let (code, messages) = run_args(&[], &Env::default(), &mut out);
    // Assert
    assert_eq!(code, 64);
    assert!(messages.contains("Usage: droidless"));
    assert!(out.is_empty());
}

#[test]
fn exit_is_64_not_implemented_when_a_stubbed_command_is_given() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let mut out = Vec::new();
    // Act
    let (code, messages) = run_args(&["secrets", "status"], &scratch(&dir), &mut out);
    // Assert
    assert_eq!(code, 64);
    assert!(messages.starts_with("[usage] not implemented yet — "));
    assert!(out.is_empty());
}

#[test]
fn exit_is_64_with_the_secrets_help_in_the_messages_when_secrets_has_no_subcommand() {
    // Arrange
    let mut out = Vec::new();
    // Act
    let (code, messages) = run_args(&["secrets"], &Env::default(), &mut out);
    // Assert
    assert_eq!(code, 64);
    assert!(messages.contains("Usage: droidless secrets"));
    assert!(!messages.starts_with("[usage] "));
    assert!(out.is_empty());
}

#[test]
fn agent_is_dispatched_before_the_context_when_the_environment_has_no_home() {
    // Arrange
    let mut out = Vec::new();
    // Act
    let (code, messages) = run_args(&["__agent"], &Env::default(), &mut out);
    // Assert
    assert!(!messages.contains("HOME is not set"), "{messages}");
    assert_eq!(code, 64);
    assert!(messages.starts_with("[usage] not implemented yet — "));
}
