use std::time::SystemTime;

use droidless_core::Clock;

use super::*;

#[test]
fn sleep_moves_the_clock_and_records_when_asked_to_sleep() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));

    // Act
    sleeper.sleep(Duration::from_millis(50));
    sleeper.sleep(Duration::from_secs(2));

    // Assert
    assert_eq!(clock.monotonic(), Duration::from_millis(2050));
    assert_eq!(
        clock.now(),
        SystemTime::UNIX_EPOCH + Duration::from_millis(2050)
    );
    assert_eq!(
        sleeper.slept(),
        vec![Duration::from_millis(50), Duration::from_secs(2)]
    );
}
