use crate::home::{Home, Ran};

fn assert_refused(ran: &Ran, home: &Home) {
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert!(
        ran.messages
            .starts_with(
                "[web] droidless does not automate Play Integrity in the Play Console yet; do it by hand — "
            ),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("Release › App integrity"),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(!ran.messages.contains("auth login"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn integrity_link_is_exit_24_with_its_checklist_when_there_is_no_console_session() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["integrity", "link"], false);
    // Assert
    assert_refused(&ran, &home);
    assert!(
        ran.messages.contains("Link a Cloud project"),
        "{}",
        ran.messages
    );
}

#[test]
fn integrity_show_is_exit_24_with_its_checklist_when_there_is_no_console_session() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["--developer", "123", "integrity", "show"], false);
    // Assert
    assert_refused(&ran, &home);
    assert!(
        ran.messages
            .contains("start at https://play.google.com/console/u/0/developers/123/app-list"),
        "{}",
        ran.messages
    );
}
