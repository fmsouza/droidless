use super::*;

#[test]
fn console_url_names_the_developer_when_one_is_given() {
    // Arrange
    let developer = Some("4976052831");
    // Act
    let apps = console_url(developer, ConsolePage::AppList);
    let users = console_url(developer, ConsolePage::UsersAndPermissions);
    // Assert
    assert_eq!(
        apps,
        "https://play.google.com/console/u/0/developers/4976052831/app-list"
    );
    assert_eq!(
        users,
        "https://play.google.com/console/u/0/developers/4976052831/users-and-permissions"
    );
}

#[test]
fn console_url_is_the_console_when_there_is_no_developer() {
    // Arrange
    let developer = None;
    // Act
    let url = console_url(developer, ConsolePage::AppList);
    // Assert
    assert_eq!(url, "https://play.google.com/console");
}

#[test]
fn console_url_is_the_console_when_the_developer_is_not_an_id() {
    // Arrange
    let developers = ["", "12/../x", "a b", "1?x=2"];
    // Act
    let urls: Vec<String> = developers
        .iter()
        .map(|developer| console_url(Some(developer), ConsolePage::AppList))
        .collect();
    // Assert
    assert!(
        urls.iter()
            .all(|url| url == "https://play.google.com/console")
    );
    assert_eq!(urls.len(), 4);
}

#[test]
fn web_step_serializes_without_verify_when_droidless_cannot_check() {
    // Arrange
    let step = WebStep {
        title: String::from("Declarations"),
        steps: vec![String::from("Open App content")],
        console: String::from("https://play.google.com/console"),
        verify: None,
    };
    // Act
    let json = serde_json::to_value(&step).unwrap();
    // Assert
    assert_eq!(
        json,
        serde_json::json!({
            "title": "Declarations",
            "steps": ["Open App content"],
            "console": "https://play.google.com/console",
        })
    );
}

#[test]
fn web_step_serializes_verify_when_droidless_can_check() {
    // Arrange
    let step = WebStep {
        title: String::from("t"),
        steps: Vec::new(),
        console: String::from("c"),
        verify: Some(String::from("run it again")),
    };
    // Act
    let json = serde_json::to_value(&step).unwrap();
    // Assert
    assert_eq!(json["verify"], "run it again");
}

#[test]
fn web_step_refusal_joins_the_steps_when_there_are_two() {
    // Arrange
    let step = WebStep {
        title: String::from("Create promo codes"),
        steps: vec![
            String::from("Open Play Console › Monetize with Play › Promo codes"),
            String::from("Choose Create promotion — one-time product or subscription"),
        ],
        console: String::from("https://play.google.com/console"),
        verify: None,
    };
    // Act
    let error = step.refusal("the promo codes page");
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.to_string(),
        "[web] the promo codes page needs a Play Console session; sign in with droidless auth \
         login, or do it by hand — Create promo codes: Open Play Console › Monetize with Play › Promo codes; Choose \
         Create promotion: one-time product or subscription; start at \
         https://play.google.com/console"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[test]
fn instructions_write_the_step_in_one_line_without_a_dash_when_its_text_has_one() {
    // Arrange
    let step = WebStep {
        title: String::from("Rename — the app"),
        steps: vec![
            String::from("Open Store settings"),
            String::from("Save — done"),
        ],
        console: String::from("https://play.google.com/console"),
        verify: None,
    };
    // Act
    let text = step.instructions();
    // Assert
    assert_eq!(
        text,
        "Rename: the app: Open Store settings; Save: done; start at https://play.google.com/console"
    );
}

#[test]
fn not_automated_points_to_the_checklist_without_auth_login_when_no_session_helps() {
    // Arrange
    let step = WebStep {
        title: String::from("Create promo codes"),
        steps: vec![String::from(
            "Open Play Console › Monetize with Play › Promo codes",
        )],
        console: String::from("https://play.google.com/console"),
        verify: None,
    };
    // Act
    let error = step.not_automated("the promo codes page");
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.to_string(),
        "[web] droidless does not automate the promo codes page in the Play Console yet; do it by \
         hand — Create promo codes: Open Play Console › Monetize with Play › Promo codes; start at \
         https://play.google.com/console"
    );
    assert!(!error.to_string().contains("auth login"));
}
