use super::*;

#[test]
fn source_failed_renders_a_fix_when_the_system_source_fails() {
    // Arrange
    let cause = "no entropy";
    // Act
    let text = source_failed(&cause).to_string();
    // Assert
    assert!(text.starts_with("[run] the system's random source failed: no entropy — "));
}
