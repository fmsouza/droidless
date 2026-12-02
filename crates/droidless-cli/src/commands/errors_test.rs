use std::time::{Duration, UNIX_EPOCH};

use droidless_testkit::FakeClock;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";

/// 2026-12-02T00:00:00Z, which is 2026-12-01 in Los Angeles.
const NOW: u64 = 1_796_169_600;

fn run(home: &Home, args: &[&str]) -> Ran {
    run_at(home, NOW, args)
}

fn run_at(home: &Home, now: u64, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    let mut seams = home.seams();
    seams.clock = std::sync::Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(now)));
    home.run_seams(&argv, false, "", seams)
}

fn issue(id: &str) -> Value {
    json!({
        "name": format!("apps/com.example.app/errorIssues/{id}"),
        "type": "CRASH",
        "errorReportCount": "42",
        "distinctUsers": "7",
        "cause": "java.lang.NullPointerException",
        "location": "MainActivity.onCreate",
    })
}

#[test]
fn errors_issues_asks_for_28_days_in_los_angeles_when_days_is_absent() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"errorIssues": [issue("abc")]}));
    // Act
    let ran = run(&home, &["errors", "issues"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "GET /v1beta1/apps/com.example.app/errorIssues:search?{}&pageSize=1000",
            "interval.endTime.day=1&interval.endTime.month=12&interval.endTime.timeZone.id=America%2FLos_Angeles&interval.endTime.year=2026&interval.startTime.day=3&interval.startTime.month=11&interval.startTime.timeZone.id=America%2FLos_Angeles&interval.startTime.year=2026"
        )]
    );
    assert_eq!(
        ran.out,
        "abc  CRASH  42 reports  7 users  java.lang.NullPointerException\n"
    );
}

#[test]
fn errors_issues_counts_back_over_a_year_when_days_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["errors", "issues", "--days", "365", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(calls[0].contains("interval.startTime.day=1&"), "{calls:?}");
    assert!(
        calls[0].contains("interval.startTime.month=12&"),
        "{calls:?}"
    );
    assert!(
        calls[0].contains("interval.startTime.year=2025"),
        "{calls:?}"
    );
    assert_eq!(ran.json(), json!({"packageName": APP, "issues": []}));
}

#[test]
fn errors_issues_ends_on_the_los_angeles_day_when_daylight_saving_time_is_on() {
    // Arrange: 2026-07-01T07:30:00Z is 00:30 on July 1 in Los Angeles (UTC-7), and 23:30 on June 30
    // at UTC-8.
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run_at(&home, 1_782_891_000, &["errors", "issues", "--days", "1"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let call = &home.calls()[0];
    assert!(
        call.contains("interval.endTime.day=1&interval.endTime.month=7&"),
        "{call}"
    );
    assert!(
        call.contains("interval.startTime.day=30&interval.startTime.month=6&"),
        "{call}"
    );
}

#[test]
fn errors_issues_is_exit_64_when_days_is_zero() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["errors", "issues", "--days", "0"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] --days is 0 — pass a number from 1 to 365"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn errors_issues_is_exit_64_when_days_is_more_than_a_year() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["errors", "issues", "--days", "366"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn errors_issues_lists_every_page_when_google_sends_two() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"errorIssues": [issue("a")], "nextPageToken": "PAGE2"}),
    );
    home.answer(200, json!({"errorIssues": [issue("b")]}));
    // Act
    let ran = run(&home, &["errors", "issues"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls()[1].ends_with("&pageToken=PAGE2"),
        "{:?}",
        home.calls()
    );
    assert!(ran.out.starts_with("a  CRASH"), "{}", ran.out);
    assert!(ran.out.contains("\nb  CRASH"), "{}", ran.out);
}

#[test]
fn errors_reports_filters_by_issue_when_one_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"errorReports": [{
            "name": "apps/com.example.app/errorReports/r1",
            "issue": "apps/com.example.app/errorIssues/abc",
            "type": "CRASH",
            "eventTime": "2026-11-30T05:00:00Z",
            "reportText": "stack",
        }]}),
    );
    // Act
    let ran = run(&home, &["errors", "reports", "--issue", "abc"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls[0].starts_with(
            "GET /v1beta1/apps/com.example.app/errorReports:search?filter=errorIssueId+%3D+abc&"
        ),
        "{calls:?}"
    );
    assert!(calls[0].ends_with("&pageSize=100"), "{calls:?}");
    assert_eq!(ran.out, "r1  CRASH  2026-11-30T05:00:00Z  abc\n");
}

#[test]
fn errors_reports_sends_no_filter_when_no_issue_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"errorReports": [{"name": "apps/p/errorReports/r1"}]}),
    );
    // Act
    let ran = run(&home, &["errors", "reports", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!home.calls()[0].contains("filter="), "{:?}", home.calls());
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "reports": [{"name": "apps/p/errorReports/r1"}]})
    );
}

#[test]
fn errors_reports_is_exit_64_when_the_issue_is_not_an_id() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["errors", "reports", "--issue", "a b=c"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] a b=c is not an error issue ID — pass the ID droidless errors issues prints"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn errors_issues_names_the_permission_when_google_answers_403() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let ran = run(&home, &["errors", "issues"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains("View app information"),
        "{}",
        ran.messages
    );
}
