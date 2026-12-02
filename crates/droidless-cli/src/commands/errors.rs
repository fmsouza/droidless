//! `droidless errors …`: the error issues and reports Google groups for an app (D11).

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::PAGE_LIMIT;
use droidless_play::generated::reporting::vitals::errors::{issues, reports};
use serde_json::{Value, json};

use super::vitals::{Civil, last_segment, los_angeles_today, reporting};
use crate::cli::{ErrorsIssues, ErrorsReports};
use crate::context::Context;

/// How far back a read goes when `--days` is not given.
const DEFAULT_DAYS: u32 = 28;

/// The most days Google keeps.
const MAX_DAYS: u32 = 365;

/// The most issues Google gives in one page.
const ISSUES_PAGE_SIZE: i32 = 1000;

/// The most reports Google gives in one page.
const REPORTS_PAGE_SIZE: i32 = 100;

/// The longest issue ID an error accepts.
const MAX_ID: usize = 200;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// The time zone Google reads an interval in.
const ZONE: &str = "America/Los_Angeles";

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// The days back `--days` asks for.
fn days(days: Option<u32>) -> Result<u32> {
    let days = days.unwrap_or(DEFAULT_DAYS);
    if (1..=MAX_DAYS).contains(&days) {
        return Ok(days);
    }
    Err(Error::new(Stage::Usage, format!("--days is {days}"))
        .with_fix("pass a number from 1 to 365"))
}

/// `id` when it can be an error issue ID, so no filter is built from anything else.
fn check(id: &str) -> Result<&str> {
    let fits = !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
    if fits {
        return Ok(id);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not an error issue ID", quoted(id, MAX_SHOWN)),
    )
    .with_fix("pass the ID droidless errors issues prints"))
}

/// The interval of the last `days` days, ending today in Los Angeles: the days it starts and
/// ends on.
fn interval(context: &Context<'_>, days: u32) -> Result<(Civil, Civil)> {
    let end = los_angeles_today(context.seams.clock.now())?;
    Ok((end.back(u64::from(days))?, end))
}

/// The text of a field Google sends, or a dash.
fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or(NONE)
}

/// One line of `errors issues`: the issue, its type, how many reports and users, and its cause.
fn issue_line(issue: &Value) -> String {
    format!(
        "{}  {}  {} reports  {} users  {}",
        last_segment(issue, "name"),
        text(issue, "type"),
        text(issue, "errorReportCount"),
        text(issue, "distinctUsers"),
        text(issue, "cause"),
    )
}

/// One line of `errors reports`: the report, its type, when it happened and its issue.
fn report_line(report: &Value) -> String {
    format!(
        "{}  {}  {}  {}",
        last_segment(report, "name"),
        text(report, "type"),
        text(report, "eventTime"),
        last_segment(report, "issue"),
    )
}

/// `droidless errors issues`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a `--days` outside 1 to 365, and in
/// the `account` stage when Google refuses a page.
pub(crate) fn issues(context: &mut Context<'_>, args: &ErrorsIssues) -> Result<()> {
    let days = days(args.days)?;
    let app = context.require_app()?.to_owned();
    let (start, end) = interval(context, days)?;
    let call = issues::search(
        &format!("apps/{app}"),
        &issues::SearchParams {
            interval_start_time_year: Some(start.year),
            interval_start_time_month: Some(start.month.cast_signed()),
            interval_start_time_day: Some(start.day.cast_signed()),
            interval_start_time_time_zone_id: Some(ZONE.to_owned()),
            interval_end_time_year: Some(end.year),
            interval_end_time_month: Some(end.month.cast_signed()),
            interval_end_time_day: Some(end.day.cast_signed()),
            interval_end_time_time_zone_id: Some(ZONE.to_owned()),
            page_size: Some(ISSUES_PAGE_SIZE),
            ..issues::SearchParams::default()
        },
    )?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT).map_err(reporting)? {
        for issue in page.error_issues.unwrap_or_default() {
            found.push(serde_json::to_value(&issue).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No error issues found.".to_owned()
    } else {
        found.iter().map(issue_line).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "issues": found}))
}

/// `droidless errors reports`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with an `--issue` that is not an issue ID
/// or with a `--days` outside 1 to 365, and in the `account` stage when Google refuses a page.
pub(crate) fn reports(context: &mut Context<'_>, args: &ErrorsReports) -> Result<()> {
    let days = days(args.days)?;
    let filter = args
        .issue
        .as_deref()
        .map(|id| check(id).map(|id| format!("errorIssueId = {id}")))
        .transpose()?;
    let app = context.require_app()?.to_owned();
    let (start, end) = interval(context, days)?;
    let call = reports::search(
        &format!("apps/{app}"),
        &reports::SearchParams {
            filter,
            interval_start_time_year: Some(start.year),
            interval_start_time_month: Some(start.month.cast_signed()),
            interval_start_time_day: Some(start.day.cast_signed()),
            interval_start_time_time_zone_id: Some(ZONE.to_owned()),
            interval_end_time_year: Some(end.year),
            interval_end_time_month: Some(end.month.cast_signed()),
            interval_end_time_day: Some(end.day.cast_signed()),
            interval_end_time_time_zone_id: Some(ZONE.to_owned()),
            page_size: Some(REPORTS_PAGE_SIZE),
            ..reports::SearchParams::default()
        },
    )?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT).map_err(reporting)? {
        for report in page.error_reports.unwrap_or_default() {
            found.push(serde_json::to_value(&report).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No error reports found.".to_owned()
    } else {
        found.iter().map(report_line).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "reports": found}))
}

/// The error for an issue or report Google listed that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "an error issue or report Google listed could not be read as JSON",
    )
    .with_fix("report this as a bug")
}

#[cfg(test)]
#[path = "errors_test.rs"]
mod tests;
