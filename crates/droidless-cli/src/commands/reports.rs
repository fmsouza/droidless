//! `droidless reports …`: Play's monthly reports, read from the account's Cloud Storage bucket
//! (D12). The bucket and a report's name are checked before any token is asked for, and a name
//! never steers a write outside the directory it is downloaded to.

use std::path::{Component, Path, PathBuf};

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::PAGE_LIMIT;
use droidless_play::bucket::{ReportObject, get_object, list_objects};
use serde_json::json;

use crate::cli::{ReportKind, ReportsDownload, ReportsList};
use crate::context::Context;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// The longest object name Cloud Storage accepts, in bytes.
const MAX_NAME: usize = 1024;

/// What every Play report bucket is named starting with.
const BUCKET_PREFIX: &str = "pubsite_prod_";

/// The longest part of a bucket's name after its prefix.
const MAX_BUCKET_REST: usize = 200;

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// What a 403 of the bucket needs added to its fix.
const PERMISSION: &str = "the service account needs View app information set to Global in Play Console › Users and permissions for bulk reports, and View financial data set to Global for financial reports";

impl ReportKind {
    /// The folder of the bucket the reports of the kind are in.
    const fn prefix(self) -> &'static str {
        match self {
            Self::Installs => "stats/installs/",
            Self::Crashes => "stats/crashes/",
            Self::Ratings => "stats/ratings/",
            Self::StorePerformance => "stats/store_performance/",
            Self::Reviews => "reviews/",
            Self::Subscriptions => "financial-stats/subscriptions/",
            Self::Sales => "sales/",
            Self::Earnings => "earnings/",
            Self::Invoices => "invoice_billing_reports/",
        }
    }

    /// Whether each report of the kind is for one app, named in the file's name.
    const fn per_app(self) -> bool {
        !matches!(self, Self::Sales | Self::Earnings | Self::Invoices)
    }
}

/// The bucket `--bucket` names, else `reports.bucket` of the config, without a `gs://` and a
/// trailing `/`.
fn bucket(context: &Context<'_>, given: Option<&str>) -> Result<String> {
    let Some(text) = given.or(context.config.reports_bucket.as_deref()) else {
        return Err(
            Error::new(Stage::Usage, "droidless does not know your report bucket")
                .with_fix("pass --bucket, or set reports.bucket in config.yml"),
        );
    };
    let bare = text.strip_prefix("gs://").unwrap_or(text);
    let bare = bare.strip_suffix('/').unwrap_or(bare);
    let fits = bare.strip_prefix(BUCKET_PREFIX).is_some_and(|rest| {
        (1..=MAX_BUCKET_REST).contains(&rest.len())
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    });
    if fits {
        return Ok(bare.to_owned());
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not a Play report bucket", quoted(text, MAX_SHOWN)),
    )
    .with_fix("copy the Cloud Storage URI from Play Console › Download reports"))
}

/// The refusal of a report's name.
fn not_a_name(name: &str) -> Error {
    Error::new(
        Stage::Usage,
        format!("{} is not a report's name", quoted(name, MAX_SHOWN)),
    )
    .with_fix("pass a name droidless reports list prints")
}

/// `name` when it can be a report's name: at most 1024 bytes, no backslash, and no segment empty,
/// `.` or `..`, so neither the request nor a file named after it can climb out of its folder.
fn report_name(name: &str) -> Result<&str> {
    let fits = name.len() <= MAX_NAME
        && !name.contains('\\')
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."));
    if fits {
        Ok(name)
    } else {
        Err(not_a_name(name))
    }
}

/// The file in the current directory a report is downloaded to without `--out`: the last
/// segment of its name, which must be one plain file name on every system, so no drive (`C:`)
/// or control character reaches the path.
pub(super) fn local_file(name: &str) -> Result<PathBuf> {
    let last = report_name(name)?.rsplit('/').next().unwrap_or_default();
    let plain = !last.contains(':')
        && !last.chars().any(char::is_control)
        && matches!(
            Path::new(last).components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        );
    if plain {
        Ok(PathBuf::from(last))
    } else {
        Err(not_a_name(name))
    }
}

/// `error` with the permissions the bucket needs named in its fix when Google answered 403.
fn refused(error: Error) -> Error {
    if error.status() != Some(403) {
        return error;
    }
    let fix = match error.fix() {
        Some(fix) => format!("{fix}; {PERMISSION}"),
        None => PERMISSION.to_owned(),
    };
    Error::new(error.stage(), error.cause())
        .with_fix(fix)
        .with_status(403)
}

/// The app whose reports a per-app kind keeps: `--app`, else the one the project's files name,
/// else none, when no file names one.
fn known_app(context: &Context<'_>) -> Result<Option<String>> {
    match context.require_app() {
        Ok(app) => Ok(Some(app.to_owned())),
        Err(error) if context.global.app.is_none() && error.stage() == Stage::Usage => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the report `object` is for `app`: Play names a per-app report `<kind>_<package>_…`.
fn is_for(object: &ReportObject, app: &str) -> bool {
    let file = object.name.rsplit('/').next().unwrap_or_default();
    file.contains(&format!("_{app}_"))
}

/// One line of `reports list`: the report, its size in bytes and when it was last written.
fn line(object: &ReportObject) -> String {
    format!(
        "{}  {}  {}",
        object.name,
        object.size.as_deref().unwrap_or(NONE),
        object.updated.as_deref().unwrap_or(NONE),
    )
}

/// `droidless reports list`.
///
/// # Errors
///
/// Fails in the `usage` stage when no bucket is known or it is not a Play report bucket, or with
/// an `--app` that is not a package name; in the `account` stage when Google refuses a page, a
/// 403 naming the permissions the bucket needs.
pub(crate) fn list(context: &mut Context<'_>, args: &ReportsList) -> Result<()> {
    let bucket = bucket(context, args.bucket.as_deref())?;
    let prefix = args.kind.map_or("", ReportKind::prefix);
    let app = match args.kind {
        Some(kind) if kind.per_app() => known_app(context)?,
        _ => None,
    };
    let call = list_objects(&bucket, prefix)?;
    let pages = context.play()?.all(call, PAGE_LIMIT).map_err(refused)?;
    let objects: Vec<ReportObject> = pages
        .into_iter()
        .flat_map(|page| page.items)
        .filter(|object| app.as_deref().is_none_or(|app| is_for(object, app)))
        .collect();
    let human = if objects.is_empty() {
        "No reports found.".to_owned()
    } else {
        objects.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context.ui.result(
        &human,
        &json!({"bucket": bucket, "prefix": prefix, "objects": objects}),
    )
}

/// `droidless reports download`: one report, as Play wrote it, streamed to a file that does not
/// exist yet.
///
/// # Errors
///
/// Fails in the `usage` stage when the name is not a report's name, or no bucket is known or it is
/// not a Play report bucket; in the `account` stage when Google refuses, a 403 naming the
/// permissions the bucket needs; in the `config` stage when the file exists or cannot be written.
pub(crate) fn download(context: &mut Context<'_>, args: &ReportsDownload) -> Result<()> {
    let name = report_name(&args.object)?;
    let out = match &args.out {
        Some(out) => out.clone(),
        None => local_file(name)?,
    };
    let bucket = bucket(context, args.bucket.as_deref())?;
    let call = get_object(&bucket, name)?;
    let play = context.play()?;
    let shown = out.display().to_string();
    context
        .ui
        .message(&format!("Downloading to {shown}\u{2026}"));
    let bytes = play
        .download(call, &out, &*context.seams.random)
        .map_err(refused)?;
    context.ui.result(
        &format!("Downloaded {bytes} bytes to {shown}."),
        &json!({"bucket": bucket, "object": name, "path": shown, "bytes": bytes}),
    )
}

#[cfg(test)]
#[path = "reports_test.rs"]
mod tests;
