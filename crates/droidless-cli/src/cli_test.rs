use super::*;

#[test]
fn no_option_is_named_like_a_secret_when_the_whole_command_tree_is_walked() {
    // Arrange
    let forbidden = [
        "password",
        "passphrase",
        "secret",
        "token",
        "private-key",
        "credential",
        "cookie",
        "keystore",
        "api-key",
    ];
    let mut pending = vec![<Cli as clap::CommandFactory>::command()];
    let mut offenders = Vec::new();
    // Act
    while let Some(command) = pending.pop() {
        for arg in command.get_arguments() {
            let name = arg
                .get_long()
                .unwrap_or_else(|| arg.get_id().as_str())
                .to_ascii_lowercase();
            if forbidden.iter().any(|word| name.contains(word)) {
                offenders.push(format!("{} --{name}", command.get_name()));
            }
        }
        pending.extend(command.get_subcommands().cloned());
    }
    // Assert
    assert!(
        offenders.is_empty(),
        "secrets never come from argv: {offenders:?}"
    );
}

#[test]
fn agent_arguments_are_read_when_the_spawn_command_line_is_parsed() {
    // Arrange
    let line = [
        "droidless",
        "__agent",
        "--endpoint",
        "/run/a.sock",
        "--maximum",
        "604800",
        "--no-sleep-lock",
        "--lease",
    ];
    // Act
    let cli = <Cli as clap::Parser>::try_parse_from(line).unwrap();
    // Assert
    let Commands::Agent(args) = cli.command else {
        panic!("not the agent command");
    };
    assert_eq!(args.endpoint, PathBuf::from("/run/a.sock"));
    assert_eq!(args.maximum, 604_800);
    assert!(args.no_sleep_lock && args.lease && !args.no_screen_lock);
}

#[test]
fn session_command_is_everything_after_the_separator_when_it_has_options_of_its_own() {
    // Arrange
    let line = ["droidless", "session", "--", "sh", "-c", "true"];
    // Act
    let cli = <Cli as clap::Parser>::try_parse_from(line).unwrap();
    // Assert
    let Commands::Session(args) = cli.command else {
        panic!("not the session command");
    };
    assert_eq!(args.command, ["sh", "-c", "true"]);
}

#[test]
fn docker_conflicts_with_jdk_when_both_are_given() {
    // Arrange
    let lines: [&[&str]; 8] = [
        &["droidless", "prepare", "--docker", "--sdk", "/sdk"],
        &["droidless", "build", "--docker", "--jdk", "/jdk"],
        &["droidless", "sign", "--docker", "--jdk", "/jdk"],
        &["droidless", "run", "--docker", "--jdk", "/jdk"],
        &["droidless", "setup", "--docker", "--jdk", "/jdk"],
        &["droidless", "build", "--docker", "--sdk", "/sdk"],
        &["droidless", "sign", "--docker", "--sdk", "/sdk"],
        &["droidless", "run", "--docker", "--sdk", "/sdk"],
    ];
    // Act
    let refused: Vec<bool> = lines
        .iter()
        .map(|line| {
            <Cli as clap::Parser>::try_parse_from(*line)
                .is_err_and(|error| error.kind() == clap::error::ErrorKind::ArgumentConflict)
        })
        .collect();
    // Assert
    assert_eq!(refused, [true; 8]);
    for line in [
        &["droidless", "prepare", "--docker"][..],
        &["droidless", "sign", "--docker"],
        &["droidless", "run", "--docker"],
    ] {
        assert!(
            <Cli as clap::Parser>::try_parse_from(line).is_ok(),
            "{line:?}"
        );
    }
}

#[test]
fn config_conflicts_with_project_when_both_are_given() {
    // Arrange
    let line = [
        "droidless",
        "store",
        "validate",
        "--config",
        "a.yml",
        "--project",
        "p",
    ];
    // Act
    let parsed = <Cli as clap::Parser>::try_parse_from(line);
    // Assert
    let error = parsed.unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn prepare_takes_sdk_when_it_is_given() {
    // Arrange
    let line = ["droidless", "prepare", "--sdk", "/sdk"];
    // Act
    let cli = <Cli as clap::Parser>::try_parse_from(line).unwrap();
    // Assert
    let Commands::Prepare(args) = cli.command else {
        panic!("not the prepare command");
    };
    assert_eq!(args.sdk, Some(PathBuf::from("/sdk")));
}

#[test]
fn prepare_refuses_jdk_when_it_is_given() {
    // Arrange
    let line = ["droidless", "prepare", "--jdk", "/jdk"];
    // Act
    let parsed = <Cli as clap::Parser>::try_parse_from(line);
    // Assert
    let error = parsed.unwrap_err();
    assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
}

#[test]
fn only_help_names_every_part_when_a_store_command_is_read() {
    // Arrange
    let store = <Cli as clap::CommandFactory>::command()
        .find_subcommand("store")
        .cloned()
        .unwrap_or_default();
    let names: Vec<&str> = droidless_manifest::Part::ALL
        .iter()
        .map(|part| part.as_str())
        .chain(
            droidless_manifest::WebPart::ALL
                .iter()
                .map(|part| part.as_str()),
        )
        .collect();
    let mut missing = Vec::new();
    // Act
    for command in ["validate", "push", "pull"] {
        let help = store
            .find_subcommand(command)
            .and_then(|sub| {
                sub.get_arguments()
                    .find(|arg| arg.get_long() == Some("only"))
            })
            .and_then(clap::Arg::get_help)
            .map(ToString::to_string)
            .unwrap_or_default();
        for name in &names {
            if !help.contains(name) {
                missing.push(format!("store {command}: {name}"));
            }
        }
    }
    // Assert
    assert!(missing.is_empty(), "{missing:?}");
}
