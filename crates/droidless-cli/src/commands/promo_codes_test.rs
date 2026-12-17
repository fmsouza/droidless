use crate::home::Home;

#[test]
fn promo_codes_is_exit_24_with_its_checklist_when_there_is_no_console_session() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["--json", "promo-codes"], false);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert!(
        ran.messages
            .starts_with(
                "[web] droidless does not automate the promo codes page in the Play Console yet; do it by hand — "
            ),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("Monetize with Play › Promo codes"),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(!ran.messages.contains("auth login"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}
