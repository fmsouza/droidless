use super::*;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn parse_duration_reads_each_unit_when_it_is_documented() {
    // Arrange
    let cases = ["90s", "30m", "8h", "2d", "45"];
    // Act
    let got: Vec<_> = cases.iter().map(|text| parse_duration(text)).collect();
    // Assert
    let want: Vec<_> = [90, 1800, 28800, 172_800, 45]
        .into_iter()
        .map(|s| Some(Duration::from_secs(s)))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn parse_duration_is_none_when_the_text_is_not_a_duration() {
    // Arrange
    let thirty_digits = "9".repeat(30);
    let cases = [
        "",
        "0",
        "0s",
        "-1h",
        "1.5h",
        "3w",
        "h",
        "1h ",
        &thirty_digits,
    ];
    // Act
    let got: Vec<_> = cases.iter().map(|text| parse_duration(text)).collect();
    // Assert
    assert_eq!(got, vec![None; cases.len()]);
}

#[test]
fn parse_duration_is_none_when_the_days_overflow() {
    // Arrange
    let text = format!("{}d", u64::MAX);
    // Act
    let got = parse_duration(&text);
    // Assert
    assert_eq!(got, None);
}

#[test]
fn rfc3339_is_utc_seconds_when_given_a_known_instant() {
    // Arrange
    let time = UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    // Act
    let text = rfc3339(time);
    // Assert
    assert_eq!(text, "2026-11-30T12:00:00Z");
}

#[test]
fn rfc3339_counts_back_when_the_instant_is_before_the_epoch() {
    // Arrange
    let time = UNIX_EPOCH - Duration::from_secs(1);
    // Act
    let text = rfc3339(time);
    // Assert
    assert_eq!(text, "1969-12-31T23:59:59Z");
}

#[test]
fn parse_date_is_midnight_utc_when_the_date_is_real() {
    // Arrange
    let leap = "2028-02-29";
    let not_leap = "2027-02-29";
    // Act
    let got = parse_date(leap).map(rfc3339);
    let rejected = parse_date(not_leap);
    // Assert
    assert_eq!(got.as_deref(), Some("2028-02-29T00:00:00Z"));
    assert_eq!(rejected, None);
}

#[test]
fn parse_date_is_none_when_the_text_is_not_a_date() {
    // Arrange
    let cases = [
        "",
        "2026-1-01",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "+026-11-30",
        "2026/11/30",
        "2026-11-30T00",
    ];
    // Act
    let got: Vec<_> = cases.iter().map(|text| parse_date(text)).collect();
    // Assert
    assert_eq!(got, vec![None; cases.len()]);
}

#[test]
fn parse_date_is_none_or_a_time_and_never_panics_when_the_year_is_at_an_extreme() {
    // Arrange
    let cases = ["0000-01-01", "0001-01-01", "9999-12-31"];
    // Act
    let got: Vec<_> = cases.iter().map(|text| parse_date(text)).collect();
    // Assert
    for (text, time) in cases.iter().zip(got) {
        if let Some(time) = time {
            assert!(rfc3339(time).starts_with(&text[..4]), "{text}");
        }
    }
}

#[test]
fn parse_rfc3339_reads_googles_timestamps_when_they_are_valid() {
    // Arrange
    let noon = UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    // Act
    let plain = parse_rfc3339("2026-11-30T12:00:00Z");
    let fraction = parse_rfc3339("2026-11-30T12:00:00.123456789Z");
    let offset = parse_rfc3339("2026-11-30T13:00:00+01:00");
    let behind = parse_rfc3339("2026-11-30T07:00:00-05:00");
    let invalid = parse_rfc3339("2026-13-01T00:00:00Z");
    // Assert
    assert_eq!(plain, Some(noon));
    assert_eq!(fraction, Some(noon + Duration::from_nanos(123_456_789)));
    assert_eq!(offset, Some(noon));
    assert_eq!(behind, Some(noon));
    assert_eq!(invalid, None);
}

#[test]
fn parse_rfc3339_is_none_when_the_text_is_not_a_timestamp() {
    // Arrange
    let cases = [
        "",
        "2026-11-30",
        "2026-11-30T12:00:00",
        "2026-11-30T24:00:00Z",
        "2026-11-30T12:60:00Z",
        "2026-11-30T12:00:00.Z",
        "2026-11-30T12:00:00+01",
        "2026-11-30T12:00:00+24:00",
        "2026-11-30 12:00:00Z",
        "2026-11-30T12:00:00Zjunk",
    ];
    // Act
    let got: Vec<_> = cases.iter().map(|text| parse_rfc3339(text)).collect();
    // Assert
    assert!(got.iter().all(Option::is_none), "{got:?}");
}
