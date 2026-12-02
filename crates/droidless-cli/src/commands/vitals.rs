//! `droidless vitals …`: Android vitals through the Play Developer Reporting API (D10), and the
//! reading of time and refusals that `errors` shares (D11).

use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clap::ValueEnum;
use droidless_core::{Error, Result, Stage, parse_date, quoted, rfc3339};
use droidless_http::shown_path;
use droidless_play::generated::reporting::anomalies::{self, ListParams};
use droidless_play::{PAGE_LIMIT, Play};
use serde_json::{Value, json};

use crate::cli::{MetricSet, VitalsQuery, VitalsSet};
use crate::context::Context;

/// The most rows Google gives in one page of a query.
const PAGE_SIZE: i32 = 10_000;

/// The most anomalies Google gives in one page.
const ANOMALY_PAGE_SIZE: i32 = 100;

/// How far back a query reads when `--from` is not given.
const DEFAULT_DAYS: u64 = 28;

/// The one time zone Google supports for a daily query.
const DAILY_ZONE: &str = "America/Los_Angeles";

/// The one time zone Google supports for an hourly query.
const HOURLY_ZONE: &str = "UTC";

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// What a 403 of the Reporting API needs added to its fix.
const PERMISSION: &str = "the service account needs View app information in Play Console, and the Play Developer Reporting API enabled in its Cloud project";

/// `error` with the permission these calls need named in its fix when Google answered 403.
pub(super) fn reporting(error: Error) -> Error {
    super::with_403_fix(error, PERMISSION)
}

/// A calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Civil {
    pub(super) year: i32,
    pub(super) month: u32,
    pub(super) day: u32,
}

/// The error for a time that cannot be read back as a day.
fn unreadable() -> Error {
    Error::new(Stage::Run, "a time could not be read as a calendar day")
        .with_fix("report this as a bug")
}

impl Civil {
    /// The day `time` falls on, in UTC.
    fn of(time: SystemTime) -> Result<Self> {
        let text = rfc3339(time);
        let mut parts = text.get(..10).unwrap_or_default().split('-');
        let mut next = || parts.next().and_then(|part| part.parse::<u32>().ok());
        match (next(), next(), next()) {
            (Some(year), Some(month), Some(day)) => Ok(Self {
                year: i32::try_from(year).map_err(|_| unreadable())?,
                month,
                day,
            }),
            _ => Err(unreadable()),
        }
    }

    /// Midnight UTC of the day.
    fn midnight(self) -> Result<SystemTime> {
        parse_date(&format!(
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        ))
        .ok_or_else(unreadable)
    }

    /// The day `days` before this one.
    pub(super) fn back(self, days: u64) -> Result<Self> {
        let earlier = self
            .midnight()?
            .checked_sub(Duration::from_secs(days * 86_400))
            .ok_or_else(unreadable)?;
        Self::of(earlier)
    }

    /// Google's `Date` fields of the day, in `zone`.
    pub(super) fn date_time(self, zone: &str) -> Value {
        json!({
            "year": self.year,
            "month": self.month,
            "day": self.day,
            "timeZone": {"id": zone},
        })
    }
}

/// The `n`th Sunday of `month` in `year`, as midnight UTC.
fn nth_sunday(year: i32, month: u32, n: u64) -> Result<SystemTime> {
    let first = Civil {
        year,
        month,
        day: 1,
    }
    .midnight()?;
    let days = first
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unreadable())?
        .as_secs()
        / 86_400;
    // 1970-01-01 was a Thursday, the fourth day of a week that starts on Sunday.
    let weekday = (days + 4) % 7;
    let to_sunday = (7 - weekday) % 7 + 7 * (n - 1);
    Ok(first + Duration::from_secs(to_sunday * 86_400))
}

/// The day it is in Los Angeles at `now`: United States daylight saving time, which starts at
/// 10:00 UTC on the second Sunday of March and ends at 09:00 UTC on the first Sunday of November.
pub(super) fn los_angeles_today(now: SystemTime) -> Result<Civil> {
    let year = Civil::of(now)?.year;
    let starts = nth_sunday(year, 3, 2)? + Duration::from_secs(10 * 3_600);
    let ends = nth_sunday(year, 11, 1)? + Duration::from_secs(9 * 3_600);
    let hours = if now >= starts && now < ends { 7 } else { 8 };
    let local = now
        .checked_sub(Duration::from_secs(hours * 3_600))
        .ok_or_else(unreadable)?;
    Civil::of(local)
}

impl MetricSet {
    /// The name Google gives the set of `package`.
    pub(crate) fn metric_set_name(self, package: &str) -> String {
        let set = match self {
            Self::Crash => "crashRateMetricSet",
            Self::Anr => "anrRateMetricSet",
            Self::ExcessiveWakeups => "excessiveWakeupRateMetricSet",
            Self::StuckWakelocks => "stuckBackgroundWakelockRateMetricSet",
            Self::SlowStart => "slowStartRateMetricSet",
            Self::SlowRendering => "slowRenderingRateMetricSet",
            Self::Lmk => "lmkRateMetricSet",
            Self::Errors => "errorCountMetricSet",
        };
        format!("apps/{package}/{set}")
    }

    /// The metrics a query reads when `--metric` is not given.
    pub(crate) fn default_metrics(self) -> &'static [&'static str] {
        match self {
            Self::Crash => &["crashRate", "userPerceivedCrashRate", "distinctUsers"],
            Self::Anr => &["anrRate", "userPerceivedAnrRate", "distinctUsers"],
            Self::ExcessiveWakeups => &["excessiveWakeupRate", "distinctUsers"],
            Self::StuckWakelocks => &["stuckBgWakelockRate", "distinctUsers"],
            Self::SlowStart => &["slowStartRate", "distinctUsers"],
            Self::SlowRendering => &[
                "slowRenderingRate20Fps",
                "slowRenderingRate30Fps",
                "distinctUsers",
            ],
            Self::Lmk => &["userPerceivedLmkRate", "distinctUsers"],
            Self::Errors => &["errorReportCount", "distinctUsers"],
        }
    }

    /// The name the command line gives the set.
    fn cli_name(self) -> String {
        self.to_possible_value()
            .map_or_else(String::new, |value| value.get_name().to_owned())
    }
}

/// Runs `$body` with `$module` the generated calls of the set `$set`.
macro_rules! with_set {
    ($set:expr, $module:ident => $body:expr) => {{
        use droidless_play::generated::reporting::vitals as calls;
        match $set {
            MetricSet::Crash => {
                use calls::crashrate as $module;
                $body
            }
            MetricSet::Anr => {
                use calls::anrrate as $module;
                $body
            }
            MetricSet::ExcessiveWakeups => {
                use calls::excessivewakeuprate as $module;
                $body
            }
            MetricSet::StuckWakelocks => {
                use calls::stuckbackgroundwakelockrate as $module;
                $body
            }
            MetricSet::SlowStart => {
                use calls::slowstartrate as $module;
                $body
            }
            MetricSet::SlowRendering => {
                use calls::slowrenderingrate as $module;
                $body
            }
            MetricSet::Lmk => {
                use calls::lmkrate as $module;
                $body
            }
            MetricSet::Errors => {
                use calls::errors::counts as $module;
                $body
            }
        }
    }};
}

/// The set `name` as Google describes it: its `get`.
fn describe(play: &Play, set: MetricSet, name: &str) -> Result<Value> {
    with_set!(set, sets => play.call_value(sets::get(name)?))
}

/// One page of the query of the set `name`, and the path it was sent to.
fn query_page(play: &Play, set: MetricSet, name: &str, body: &Value) -> Result<(Value, String)> {
    with_set!(set, sets => {
        let request = serde_json::from_value(body.clone()).map_err(|_| {
            Error::new(Stage::Run, "a query could not be written as Google's request")
                .with_fix("report this as a bug")
        })?;
        let call = sets::query(name, &request)?;
        let path = call.request.url.path().to_owned();
        play.call_value(call).map(|answer| (answer, path))
    })
}

/// Every page of the query `body` of the set `name`, in order. The generator marks paging only
/// for a query parameter, and a query sends its `pageToken` in the body, so each page is sent
/// from the one before it. The loop stops after [`PAGE_LIMIT`] pages or a token that comes back.
///
/// # Errors
///
/// Fails in the `account` stage as `Play::call_value` does for any page, and after `PAGE_LIMIT`
/// pages or a token that comes back twice.
pub(super) fn query_pages(
    play: &Play,
    set: MetricSet,
    name: &str,
    body: &Value,
) -> Result<Vec<Value>> {
    let mut body = body.clone();
    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    loop {
        let (page, path) = query_page(play, set, name, &body)?;
        let next = page
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(str::to_owned);
        pages.push(page);
        let Some(token) = next else {
            return Ok(pages);
        };
        if pages.len() >= PAGE_LIMIT || !seen.insert(token.clone()) {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "{} did not stop paging after {} pages",
                    shown_path(&path),
                    pages.len()
                ),
            )
            .with_fix("run it again, and report it if it happens again"));
        }
        if let Some(object) = body.as_object_mut() {
            object.insert("pageToken".to_owned(), Value::String(token));
        }
    }
}

/// `text` as a day, for `--from` and `--to`.
fn day(text: &str) -> Result<Civil> {
    let time = parse_date(text).ok_or_else(|| {
        Error::new(
            Stage::Usage,
            format!("{} is not a date", quoted(text, MAX_SHOWN)),
        )
        .with_fix("write it as 2026-11-30")
    })?;
    Civil::of(time)
}

/// The number at `key` of a Google date-time.
fn field(time: &Value, key: &str) -> Option<u64> {
    time.get(key).and_then(Value::as_u64)
}

/// The day a Google date-time falls on.
fn civil_of(time: &Value) -> Option<Civil> {
    Some(Civil {
        year: i32::try_from(field(time, "year")?).ok()?,
        month: u32::try_from(field(time, "month")?).ok()?,
        day: u32::try_from(field(time, "day")?).ok()?,
    })
}

/// A Google date-time as the command prints it: the day, and for an hourly one the hour.
fn stamp(time: &Value, hourly: bool) -> String {
    let Some(day) = civil_of(time) else {
        return NONE.to_owned();
    };
    let date = format!("{:04}-{:02}-{:02}", day.year, day.month, day.day);
    if hourly {
        format!("{date}T{:02}:00", field(time, "hours").unwrap_or(0))
    } else {
        date
    }
}

/// The text of a value Google sends for a dimension.
fn dimension(value: &Value) -> String {
    ["stringValue", "int64Value", "valueLabel"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .unwrap_or(NONE)
        .to_owned()
}

/// The text of a metric's value, as Google sends it.
fn metric(value: &Value) -> String {
    value
        .pointer("/decimalValue/value")
        .and_then(Value::as_str)
        .unwrap_or(NONE)
        .to_owned()
}

/// One line of a query: the day or hour, the dimension values, then the metric values.
fn row_line(row: &Value, hourly: bool) -> String {
    let mut parts = vec![
        row.get("startTime")
            .map_or_else(|| NONE.to_owned(), |time| stamp(time, hourly)),
    ];
    let each = |key: &str| {
        row.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    parts.extend(each("dimensions").iter().map(dimension));
    parts.extend(each("metrics").iter().map(metric));
    parts.join("  ")
}

/// The last segment of the resource name at `key`.
pub(super) fn last_segment(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .and_then(|name| name.rsplit('/').next())
        .filter(|segment| !segment.is_empty())
        .unwrap_or(NONE)
        .to_owned()
}

/// The day the data of `set` ends for `period`, from its freshness.
fn latest_end(freshness: &Value, period: &str) -> Option<Value> {
    freshness
        .pointer("/freshnessInfo/freshnesses")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("aggregationPeriod").and_then(Value::as_str) == Some(period))?
        .get("latestEndTime")
        .cloned()
}

/// `time`, a Google date-time, with its day moved to `day` and its zone to `zone`.
fn moved(time: &Value, day: Civil, zone: &str) -> Value {
    let mut moved = time.clone();
    if let Some(object) = moved.as_object_mut() {
        object.insert("year".to_owned(), json!(day.year));
        object.insert("month".to_owned(), json!(day.month));
        object.insert("day".to_owned(), json!(day.day));
        object.insert("timeZone".to_owned(), json!({"id": zone}));
    }
    moved
}

/// The refusal of a `--from` that is not before `--to`, which the period does not include.
fn not_before_to() -> Error {
    Error::new(Stage::Usage, "--from is not before --to").with_fix("pass a --to after --from")
}

/// `droidless vitals query`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a date that is not one or a `--from`
/// that is not before the end of the period, and in the `account` stage when Google refuses a read or has no data to end on.
pub(crate) fn query(context: &mut Context<'_>, args: &VitalsQuery) -> Result<()> {
    let from = args.from.as_deref().map(day).transpose()?;
    let to = args.to.as_deref().map(day).transpose()?;
    if let (Some(from), Some(to)) = (from, to)
        && from >= to
    {
        return Err(not_before_to());
    }
    let app = context.require_app()?.to_owned();
    let play = context.play()?;
    let name = args.set.metric_set_name(&app);
    let (period, zone) = if args.hourly {
        ("HOURLY", HOURLY_ZONE)
    } else {
        ("DAILY", DAILY_ZONE)
    };
    let freshness = describe(&play, args.set, &name).map_err(reporting)?;
    let hour = |day: Civil| {
        let mut time = day.date_time(zone);
        if args.hourly
            && let Some(object) = time.as_object_mut()
        {
            object.insert("hours".to_owned(), json!(0));
        }
        time
    };
    let end = match to {
        Some(to) => hour(to),
        None => {
            let latest = latest_end(&freshness, period).ok_or_else(|| {
                Error::new(
                    Stage::Account,
                    format!(
                        "Google has no {period} data for {} yet",
                        args.set.cli_name()
                    ),
                )
                .with_fix("pass --from and --to")
            })?;
            let day = civil_of(&latest).ok_or_else(|| {
                Error::new(
                    Stage::Account,
                    format!("Google ended the {period} data of {name} on no day"),
                )
                .with_fix("pass --from and --to")
            })?;
            moved(&latest, day, zone)
        }
    };
    let end_day = civil_of(&end).ok_or_else(unreadable)?;
    let start = match from {
        Some(from) => hour(from),
        None => moved(&end, end_day.back(DEFAULT_DAYS)?, zone),
    };
    let start_day = civil_of(&start).ok_or_else(unreadable)?;
    // `--to` is not included, so the period is empty unless it ends after midnight of its day.
    let end_hours = end.get("hours").and_then(Value::as_u64).unwrap_or(0);
    if start_day > end_day || (start_day == end_day && end_hours == 0) {
        if to.is_some() {
            return Err(not_before_to());
        }
        return Err(Error::new(
            Stage::Usage,
            format!(
                "--from is not before the end of Google's data, {:04}-{:02}-{:02}",
                end_day.year, end_day.month, end_day.day
            ),
        )
        .with_fix("pass an earlier --from"));
    }
    let metrics: Vec<&str> = if args.metrics.is_empty() {
        args.set.default_metrics().to_vec()
    } else {
        args.metrics.iter().map(String::as_str).collect()
    };
    let mut body = json!({
        "timelineSpec": {"aggregationPeriod": period, "startTime": start, "endTime": end},
        "metrics": metrics,
        "pageSize": PAGE_SIZE,
    });
    if !args.by.is_empty()
        && let Some(object) = body.as_object_mut()
    {
        object.insert("dimensions".to_owned(), json!(args.by));
    }
    let mut rows = Vec::new();
    for page in query_pages(&play, args.set, &name, &body).map_err(reporting)? {
        if let Some(found) = page.get("rows").and_then(Value::as_array) {
            rows.extend(found.iter().cloned());
        }
    }
    let human = if rows.is_empty() {
        "No rows found.".to_owned()
    } else {
        rows.iter()
            .map(|row| row_line(row, args.hourly))
            .collect::<Vec<_>>()
            .join("\n")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "metricSet": args.set.cli_name(),
            "period": period,
            "from": stamp(&start, args.hourly),
            "to": stamp(&end, args.hourly),
            "rows": rows,
        }),
    )
}

/// `droidless vitals freshness`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the read.
pub(crate) fn freshness(context: &mut Context<'_>, args: &VitalsSet) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let name = args.set.metric_set_name(&app);
    let answer = describe(&context.play()?, args.set, &name).map_err(reporting)?;
    let human = answer
        .pointer("/freshnessInfo/freshnesses")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            let period = entry
                .get("aggregationPeriod")
                .and_then(Value::as_str)
                .unwrap_or(NONE);
            let hourly = period == "HOURLY";
            let latest = entry
                .get("latestEndTime")
                .map_or_else(|| NONE.to_owned(), |time| stamp(time, hourly));
            format!("{period}  {latest}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let human = if human.is_empty() {
        "Google reports no data for this set yet.".to_owned()
    } else {
        human
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "freshness": answer}))
}

/// One line of `vitals anomalies`: the anomaly, its metric set, its metric and the value.
fn anomaly_line(anomaly: &Value) -> String {
    let named = anomaly
        .pointer("/metric/metric")
        .and_then(Value::as_str)
        .unwrap_or(NONE);
    let value = anomaly
        .get("metric")
        .map_or_else(|| NONE.to_owned(), metric);
    format!(
        "{}  {}  {named}  {value}",
        last_segment(anomaly, "name"),
        last_segment(anomaly, "metricSet"),
    )
}

/// `droidless vitals anomalies`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses a page.
pub(crate) fn anomalies(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let call = anomalies::list(
        &format!("apps/{app}"),
        &ListParams {
            page_size: Some(ANOMALY_PAGE_SIZE),
            ..ListParams::default()
        },
    )?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT).map_err(reporting)? {
        for anomaly in page.anomalies.unwrap_or_default() {
            found.push(serde_json::to_value(&anomaly).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No anomalies found.".to_owned()
    } else {
        found
            .iter()
            .map(anomaly_line)
            .collect::<Vec<_>>()
            .join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "anomalies": found}))
}

#[cfg(test)]
#[path = "vitals_test.rs"]
mod tests;
