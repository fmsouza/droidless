use std::time::{Duration, UNIX_EPOCH};

use droidless_http::Body;
use droidless_testkit::FakeClock;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const CRASH: &str = "/v1beta1/apps/com.example.app/crashRateMetricSet";

/// 2026-12-02T00:00:00Z.
const NOW: u64 = 1_796_169_600;

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    let mut seams = home.seams();
    seams.clock = std::sync::Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(NOW)));
    home.run_seams(&argv, false, "", seams)
}

/// The JSON body of the `index`th request that is not a token request.
fn body(home: &Home, index: usize) -> Value {
    let sent = home.transport.sent();
    let request = sent
        .iter()
        .filter(|request| request.url.path().starts_with("/v1beta1/"))
        .nth(index)
        .unwrap();
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

/// The freshness of a crash rate metric set whose data ends on 2026-11-30.
fn fresh() -> Value {
    json!({
        "name": "apps/com.example.app/crashRateMetricSet",
        "freshnessInfo": {"freshnesses": [
            {"aggregationPeriod": "HOURLY",
             "latestEndTime": {"year": 2026, "month": 11, "day": 30, "hours": 22,
                               "timeZone": {"id": "UTC"}}},
            {"aggregationPeriod": "DAILY",
             "latestEndTime": {"year": 2026, "month": 11, "day": 30,
                               "timeZone": {"id": "America/Los_Angeles"}}},
        ]},
    })
}

fn row(day: u32, country: &str, rate: &str) -> Value {
    json!({
        "aggregationPeriod": "DAILY",
        "startTime": {"year": 2026, "month": 11, "day": day,
                      "timeZone": {"id": "America/Los_Angeles"}},
        "dimensions": [{"dimension": "countryCode", "stringValue": country}],
        "metrics": [
            {"metric": "crashRate", "decimalValue": {"value": rate}},
            {"metric": "distinctUsers", "decimalValue": {"value": "1200"}},
        ],
    })
}

#[test]
fn vitals_query_reads_freshness_then_queries_28_days_when_no_dates_are_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(200, json!({"rows": [row(29, "US", "0.012")]}));
    // Act
    let ran = run(&home, &["vitals", "query", "crash"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {CRASH}"), format!("POST {CRASH}:query")]
    );
    let zone = json!({"id": "America/Los_Angeles"});
    assert_eq!(
        body(&home, 1),
        json!({
            "timelineSpec": {
                "aggregationPeriod": "DAILY",
                "startTime": {"year": 2026, "month": 11, "day": 2, "timeZone": zone},
                "endTime": {"year": 2026, "month": 11, "day": 30, "timeZone": zone},
            },
            "metrics": ["crashRate", "userPerceivedCrashRate", "distinctUsers"],
            "pageSize": 10000,
        })
    );
    assert_eq!(ran.out, "2026-11-29  US  0.012  1200\n");
}

#[test]
fn vitals_query_sends_utc_when_hourly() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(
        200,
        json!({"rows": [{
            "startTime": {"year": 2026, "month": 11, "day": 30, "hours": 5},
            "metrics": [{"metric": "crashRate", "decimalValue": {"value": "0.5"}}],
        }]}),
    );
    // Act
    let ran = run(&home, &["vitals", "query", "crash", "--hourly"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let spec = &body(&home, 1)["timelineSpec"];
    assert_eq!(spec["aggregationPeriod"], "HOURLY");
    assert_eq!(spec["startTime"]["timeZone"]["id"], "UTC");
    assert_eq!(spec["endTime"]["timeZone"]["id"], "UTC");
    assert_eq!(spec["endTime"]["hours"], 22);
    assert_eq!(spec["startTime"]["day"], 2);
    assert_eq!(ran.out, "2026-11-30T05:00  0.5\n");
}

#[test]
fn vitals_query_follows_the_next_page_token_in_the_body_when_google_sends_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(
        200,
        json!({"rows": [row(28, "US", "0.1")], "nextPageToken": "PAGE2"}),
    );
    home.answer(200, json!({"rows": [row(29, "US", "0.2")]}));
    // Act
    let ran = run(&home, &["vitals", "query", "crash", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(body(&home, 1).get("pageToken").is_none());
    assert_eq!(body(&home, 2)["pageToken"], "PAGE2");
    let document = ran.json();
    assert_eq!(document["rows"].as_array().unwrap().len(), 2);
    assert_eq!(document["packageName"], APP);
    assert_eq!(document["metricSet"], "crash");
    assert_eq!(document["period"], "DAILY");
    assert_eq!(document["from"], "2026-11-02");
    assert_eq!(document["to"], "2026-11-30");
}

#[test]
fn vitals_query_refuses_a_repeated_page_token_when_google_sends_it_twice() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(
        200,
        json!({"rows": [row(28, "US", "0.1")], "nextPageToken": "PAGE2"}),
    );
    home.answer(
        200,
        json!({"rows": [row(29, "US", "0.2")], "nextPageToken": "PAGE2"}),
    );
    // Act
    let ran = run(&home, &["vitals", "query", "crash"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[account] {CRASH}:query did not stop paging after 2 pages — run it again, and report it if it happens again"
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn vitals_query_passes_dimensions_through_when_by_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(200, json!({}));
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "crash",
            "--by",
            "versionCode",
            "--by",
            "countryCode",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        body(&home, 1)["dimensions"],
        json!(["versionCode", "countryCode"])
    );
    assert_eq!(ran.out, "No rows found.\n");
}

#[test]
fn vitals_query_replaces_the_default_metrics_when_metric_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(200, json!({}));
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "crash",
            "--metric",
            "crashRate28dUserWeighted",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        body(&home, 1)["metrics"],
        json!(["crashRate28dUserWeighted"])
    );
}

#[test]
fn vitals_query_sends_the_dates_given_when_from_and_to_are_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(200, json!({}));
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "anr",
            "--from",
            "2026-11-10",
            "--to",
            "2026-11-20",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            "GET /v1beta1/apps/com.example.app/anrRateMetricSet".to_owned(),
            "POST /v1beta1/apps/com.example.app/anrRateMetricSet:query".to_owned(),
        ]
    );
    let spec = &body(&home, 1)["timelineSpec"];
    assert_eq!(spec["startTime"]["day"], 10);
    assert_eq!(spec["endTime"]["day"], 20);
    assert_eq!(
        body(&home, 1)["metrics"],
        json!(["anrRate", "userPerceivedAnrRate", "distinctUsers"])
    );
}

#[test]
fn vitals_query_is_exit_64_when_from_is_after_to() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "crash",
            "--from",
            "2026-11-20",
            "--to",
            "2026-11-10",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] --from is not before --to — pass a --to after --from"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn vitals_query_is_exit_64_when_a_date_is_not_a_date() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["vitals", "query", "crash", "--to", "yesterday"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] yesterday is not a date — write it as 2026-11-30"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn vitals_query_is_exit_20_when_freshness_has_no_data_for_the_period() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"name": "apps/com.example.app/crashRateMetricSet"}),
    );
    // Act
    let ran = run(&home, &["vitals", "query", "crash"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[account] Google has no DAILY data for crash yet — pass --from and --to"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("GET {CRASH}")]);
}

#[test]
fn vitals_freshness_prints_googles_answer_when_the_set_exists() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    // Act
    let ran = run(&home, &["vitals", "freshness", "crash", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {CRASH}")]);
    let document = ran.json();
    assert_eq!(document["packageName"], APP);
    assert_eq!(
        document["freshness"]["freshnessInfo"]["freshnesses"][1]["latestEndTime"]["day"],
        30
    );
}

#[test]
fn vitals_freshness_names_the_set_when_asked_for_each_set() {
    // Arrange
    let names = [
        ("anr", "anrRateMetricSet"),
        ("excessive-wakeups", "excessiveWakeupRateMetricSet"),
        ("stuck-wakelocks", "stuckBackgroundWakelockRateMetricSet"),
        ("slow-start", "slowStartRateMetricSet"),
        ("slow-rendering", "slowRenderingRateMetricSet"),
        ("lmk", "lmkRateMetricSet"),
        ("errors", "errorCountMetricSet"),
        ("crash", "crashRateMetricSet"),
    ];
    // Act
    let ran: Vec<(&str, u8, Vec<String>)> = names
        .iter()
        .map(|(set, _)| {
            let home = Home::new(&[]).with_play();
            home.answer(200, json!({}));
            let ran = run(&home, &["vitals", "freshness", set]);
            (*set, ran.code, home.calls())
        })
        .collect();
    // Assert
    for ((set, name), (_, code, calls)) in names.iter().zip(&ran) {
        assert_eq!(*code, 0, "{set}");
        assert_eq!(calls, &[format!("GET /v1beta1/apps/{APP}/{name}")]);
    }
}

#[test]
fn vitals_anomalies_lists_every_page_when_google_sends_two() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"anomalies": [{
            "name": "apps/com.example.app/anomalies/a1",
            "metricSet": "apps/com.example.app/crashRateMetricSet",
            "metric": {"metric": "crashRate", "decimalValue": {"value": "0.09"}},
        }], "nextPageToken": "PAGE2"}),
    );
    home.answer(
        200,
        json!({"anomalies": [{"name": "apps/com.example.app/anomalies/a2"}]}),
    );
    // Act
    let ran = run(&home, &["vitals", "anomalies"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            "GET /v1beta1/apps/com.example.app/anomalies?pageSize=100".to_owned(),
            "GET /v1beta1/apps/com.example.app/anomalies?pageSize=100&pageToken=PAGE2".to_owned(),
        ]
    );
    assert_eq!(
        ran.out,
        "a1  crashRateMetricSet  crashRate  0.09\na2  -  -  -\n"
    );
}

#[test]
fn vitals_anomalies_prints_a_document_when_json_is_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"anomalies": [{"name": "apps/p/anomalies/a1"}]}));
    // Act
    let ran = run(&home, &["vitals", "anomalies", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "anomalies": [{"name": "apps/p/anomalies/a1"}]})
    );
}

#[test]
fn vitals_query_names_the_permission_when_google_answers_403() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let ran = run(&home, &["vitals", "query", "crash"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "the service account needs View app information in Play Console, and the Play Developer Reporting API enabled in its Cloud project"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn vitals_query_is_exit_64_and_sends_nothing_when_from_is_to() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "crash",
            "--from",
            "2026-11-20",
            "--to",
            "2026-11-20",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] --from is not before --to — pass a --to after --from"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn vitals_query_names_the_end_of_googles_data_when_from_is_not_before_it_and_to_is_not_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    // Act
    let ran = run(&home, &["vitals", "query", "crash", "--from", "2026-11-30"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] --from is not before the end of Google's data, 2026-11-30 — pass an earlier --from"
    );
    assert_eq!(home.calls(), [format!("GET {CRASH}")]);
}

#[test]
fn vitals_query_reads_the_last_day_hourly_when_from_is_that_day_and_to_is_not_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, fresh());
    home.answer(200, json!({}));
    // Act
    let ran = run(
        &home,
        &[
            "vitals",
            "query",
            "crash",
            "--hourly",
            "--from",
            "2026-11-30",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        body(&home, 1)["timelineSpec"]["endTime"]["hours"],
        json!(22)
    );
}
