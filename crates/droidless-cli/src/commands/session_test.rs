use std::time::Duration;

use droidless_core::{EnvPolicy, Os, Output, Streams};
use droidless_secrets::system_adapter;
use droidless_testkit::ScriptedProcessRunner;

use crate::commands::unlock::tests::{Home, PASS};

const SESSION: &str = "DROIDLESS_SESSION";

fn status(status: i32) -> ScriptedProcessRunner {
    ScriptedProcessRunner::new().then(Output {
        status,
        stdout: Default::default(),
        stderr: Default::default(),
    })
}

/// A home whose vault the user has to unlock, and whose command ends with `status`.
fn locked_home(status_of_command: i32) -> Home {
    let home = Home::new(&[PASS]).with_runner(status(status_of_command));
    home.vault_config();
    home.vault();
    home
}

fn session_variable(command: &droidless_core::Command) -> Option<&str> {
    command
        .env
        .iter()
        .find(|(name, _)| name == SESSION)
        .map(|(_, value)| value.as_str())
}

#[test]
fn session_runs_the_command_with_the_session_variable_and_returns_its_code_when_unlocked() {
    // Arrange
    let home = locked_home(7);
    // Act
    let ran = home.run(&["session", "--", "sh", "-c", "exit 7"], true);
    // Assert
    assert_eq!(ran.code, 7, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(commands[0].program, "sh");
    assert_eq!(commands[0].args, ["-c", "exit 7"]);
    assert_eq!(commands[0].streams, Streams::Inherited);
    assert_eq!(commands[0].env_policy, EnvPolicy::Trusted);
    assert!(
        session_variable(&commands[0]).is_some_and(|path| !path.is_empty()),
        "{commands:?}"
    );
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(home.holder.as_ref().unwrap().puts().len(), 1);
}

#[test]
fn session_is_exit_2_when_the_command_dies_of_a_signal() {
    // Arrange
    let home = locked_home(-1);
    // Act
    let ran = home.run(&["session", "--", "sh"], true);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
}

#[test]
fn session_is_exit_23_before_the_command_starts_when_locked_under_no_input() {
    // Arrange
    let home = locked_home(0);
    // Act
    let ran = home.run(&["--no-input", "session", "--", "sh"], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert!(home.asker.asked().is_empty());
}

#[test]
fn session_asks_nothing_when_the_store_is_the_systems() {
    // Arrange
    let home = Home::new(&[]).with_runner(status(0));
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    // Act
    let ran = home.run(&["session", "--", "true"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 1);
    assert_eq!(session_variable(&commands[0]), None);
    assert!(home.holder.as_ref().unwrap().puts().is_empty());
}

#[test]
fn session_asks_nothing_when_it_runs_inside_a_session() {
    // Arrange
    let home = locked_home(0).with_env(SESSION, "/tmp/outer.sock");
    // Act
    let ran = home.run(&["session", "--", "true"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 1);
    assert_eq!(session_variable(&commands[0]), None);
}

#[test]
fn session_asks_nothing_when_there_is_no_vault_yet() {
    // Arrange
    let home = Home::new(&[]).with_runner(status(0));
    home.vault_config();
    // Act
    let ran = home.run(&["session", "--", "true"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert_eq!(home.runner.ran().len(), 1);
}

#[test]
fn session_holds_the_key_for_the_maximum_when_the_config_sets_a_shorter_duration() {
    // Arrange
    let home = locked_home(0);
    home.config("secrets:\n  backend: vault\nunlock:\n  duration: 15m\n  maximum: 2d\n");
    // Act
    let ran = home.run(&["session", "--", "true"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let puts = home.holder.as_ref().unwrap().puts();
    assert_eq!(puts.len(), 1, "{puts:?}");
    assert_eq!(puts[0].1.duration, Duration::from_secs(2 * 24 * 3_600));
    assert_eq!(puts[0].1.idle, None);
}

#[test]
fn session_is_a_config_error_before_asking_when_the_kernel_cannot_pin_callers() {
    // Arrange
    let home = locked_home(0).unpinned();
    // Act
    let ran = home.run(&["session", "--", "true"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[config] the unlock agent cannot run on this system"),
        "{}",
        ran.messages
    );
    assert!(home.asker.asked().is_empty());
    assert!(home.runner.ran().is_empty());
}
