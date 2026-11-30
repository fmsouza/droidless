use super::*;

#[test]
fn monotonic_does_not_move_when_only_the_wall_clock_is_set() {
    // Arrange
    let clock = FakeClock::at(SystemTime::UNIX_EPOCH);
    let before = clock.monotonic();
    // Act
    clock.set_wall(SystemTime::UNIX_EPOCH + Duration::from_secs(3600));
    // Assert
    assert_eq!(clock.monotonic(), before);
    assert_eq!(
        clock.now(),
        SystemTime::UNIX_EPOCH + Duration::from_secs(3600)
    );
}

#[test]
fn advance_moves_both_readings_when_given_five_seconds() {
    // Arrange
    let clock = FakeClock::at(SystemTime::UNIX_EPOCH);
    let before = clock.monotonic();
    // Act
    clock.advance(Duration::from_secs(5));
    // Assert
    assert_eq!(clock.monotonic(), before + Duration::from_secs(5));
    assert_eq!(clock.now(), SystemTime::UNIX_EPOCH + Duration::from_secs(5));
}
