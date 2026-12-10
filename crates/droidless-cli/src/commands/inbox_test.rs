use crate::home::{Home, Ran};

fn assert_refused(ran: &Ran, home: &Home) {
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert!(
        ran.messages
            .starts_with(
                "[web] droidless does not automate the Console inbox in the Play Console yet; do it by hand — "
            ),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(!ran.messages.contains("auth login"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn inbox_list_is_exit_24_with_its_checklist_when_there_is_no_console_session() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["inbox", "list"], false);
    // Assert
    assert_refused(&ran, &home);
    assert!(ran.messages.contains("Inbox"), "{}", ran.messages);
}

#[test]
fn inbox_show_names_the_message_without_its_dash_when_the_id_holds_one() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["inbox", "show", "m1 — x"], false);
    // Assert
    assert_refused(&ran, &home);
    assert!(ran.messages.contains("m1; x"), "{}", ran.messages);
}
