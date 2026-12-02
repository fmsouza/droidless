use droidless_core::Stage;

use super::*;
use crate::cli::Cli;

fn global(args: &[&str]) -> GlobalArgs {
    let mut argv = vec!["droidless"];
    argv.extend(args);
    argv.push("lock");
    <Cli as clap::Parser>::try_parse_from(argv).unwrap().global
}

fn env(pairs: &[(&str, &str)]) -> Env {
    Env::from_pairs(pairs.iter().copied())
}

#[test]
fn no_input_is_on_when_the_flag_the_variable_or_the_registry_says_so() {
    // Arrange
    let cases = [
        (global(&["--no-input"]), env(&[]), Prompts::MayAsk),
        (
            global(&[]),
            env(&[("DROIDLESS_NO_INPUT", "1")]),
            Prompts::MayAsk,
        ),
        (global(&[]), env(&[]), Prompts::Never),
    ];
    // Act
    let no_input: Vec<bool> = cases
        .iter()
        .map(|(global, env, prompts)| {
            Settings::from(global, env, true, true, *prompts)
                .unwrap()
                .interaction
                .no_input
        })
        .collect();
    // Assert
    assert_eq!(no_input, [true, true, true]);
}

#[test]
fn no_input_is_off_when_neither_flag_variable_nor_registry_says_so() {
    // Arrange
    let (global, env) = (global(&[]), env(&[("DROIDLESS_NO_INPUT", "0")]));
    // Act
    let settings = Settings::from(&global, &env, true, true, Prompts::MayAsk).unwrap();
    // Assert
    assert!(!settings.interaction.no_input);
}

#[test]
fn from_is_a_config_error_when_the_variable_is_not_a_boolean_even_with_the_flag() {
    // Arrange
    let (global, env) = (
        global(&["--no-input"]),
        env(&[("DROIDLESS_NO_INPUT", "maybe")]),
    );
    // Act
    let outcome = Settings::from(&global, &env, true, true, Prompts::MayAsk);
    // Assert
    assert_eq!(outcome.unwrap_err().stage(), Stage::Config);
}

#[test]
fn settings_follow_the_options_and_the_terminal_when_json_yes_and_verbose_are_given() {
    // Arrange
    let global = global(&["--json", "--yes", "--verbose"]);
    // Act
    let settings = Settings::from(&global, &env(&[]), false, false, Prompts::MayAsk).unwrap();
    // Assert
    assert_eq!(settings.mode, OutputMode::Json);
    assert!(settings.interaction.yes);
    assert!(!settings.interaction.terminal);
    assert!(settings.verbose);
}

#[test]
fn mode_is_human_and_yes_is_off_when_no_option_is_given() {
    // Arrange
    let global = global(&[]);
    // Act
    let settings = Settings::from(&global, &env(&[]), true, true, Prompts::MayAsk).unwrap();
    // Assert
    assert_eq!(settings.mode, OutputMode::Human);
    assert!(!settings.interaction.yes);
    assert!(settings.interaction.terminal);
    assert!(!settings.verbose);
}

#[test]
fn stdout_terminal_is_its_own_when_stdin_is_a_terminal_and_stdout_is_not() {
    // Arrange
    let global = global(&[]);
    // Act
    let settings = Settings::from(&global, &env(&[]), true, false, Prompts::MayAsk).unwrap();
    // Assert
    assert!(settings.interaction.terminal);
    assert!(!settings.stdout_terminal);
}
