use crate::home::Home;

fn config_text(home: &Home) -> Option<String> {
    std::fs::read_to_string(home.dirs.config.join("config.yml")).ok()
}

#[test]
fn use_writes_the_developer_when_it_is_a_number() {
    // Arrange
    let home = Home::new(&[]);
    home.config("# mine\nunlock: {}\n");
    // Act
    let ran = home.run(&["--json", "developer", "use", "123"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["developer"], "123");
    assert_eq!(json["dryRun"], false);
    assert_eq!(
        config_text(&home).unwrap(),
        "# mine\nunlock: {}\ndeveloper: \"123\"\n"
    );
}

#[test]
fn use_says_so_in_a_sentence_when_asked_as_text() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["developer", "use", "123"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "The developer is now 123.\n");
    assert_eq!(config_text(&home).unwrap(), "developer: \"123\"\n");
}

#[test]
fn use_writes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["--json", "developer", "use", "123", "--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(ran.json()["developer"], "123");
    assert_eq!(config_text(&home), None);
}

#[test]
fn use_is_a_usage_error_when_the_id_is_not_digits() {
    // Arrange
    let home = Home::new(&[]);
    let too_long = "1".repeat(33);
    let ids = ["abc", "12a", "", too_long.as_str()];
    // Act
    let ran: Vec<_> = ids
        .iter()
        .map(|id| home.run(&["developer", "use", id], false))
        .collect();
    // Assert
    for (id, ran) in ids.iter().zip(&ran) {
        assert_eq!(ran.code, 64, "{id:?}: {}", ran.messages);
        assert!(
            ran.messages
                .contains("[usage] a developer ID is the number in your Play Console URL"),
            "{}",
            ran.messages
        );
    }
    assert_eq!(config_text(&home), None);
}

#[test]
fn use_is_a_config_error_and_changes_nothing_when_the_file_cannot_take_the_line() {
    // Arrange
    let home = Home::new(&[]);
    home.config("{developer: \"1\"}");
    // Act
    let ran = home.run(&["developer", "use", "123"], false);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(config_text(&home).unwrap(), "{developer: \"1\"}");
}

#[test]
fn stubs_are_a_usage_error_when_the_command_is_not_built_yet() {
    // Arrange
    let home = Home::new(&[]);
    let stubs = [
        (vec!["auth", "status"], "auth status"),
        (
            vec!["auth", "service-account", "list"],
            "auth service-account list",
        ),
        (
            vec!["cloud", "bootstrap", "--project-id", "p"],
            "cloud bootstrap",
        ),
        (vec!["api", "GET", "/androidpublisher/v3/x"], "api"),
    ];
    // Act
    let ran: Vec<_> = stubs
        .iter()
        .map(|(args, _)| home.run(args, false))
        .collect();
    // Assert
    for ((_, path), ran) in stubs.iter().zip(&ran) {
        assert_eq!(ran.code, 64, "{path}: {}", ran.messages);
        let want = format!("[usage] {path} is not built yet — this build does not have it yet");
        assert!(ran.messages.contains(&want), "{path}: {}", ran.messages);
    }
}
