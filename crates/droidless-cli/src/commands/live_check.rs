//! `droidless live-check` (hidden): reads from a real account and names what Google answers that
//! the pinned discovery document does not list. It never changes anything: its edit is deleted.

use droidless_core::{Error, Result, Stage};
use droidless_play::call::{Api, Call};
use droidless_play::generated::applications::tracks::releases;
use droidless_play::generated::edits::{apks, bundles, details, images, listings, testers, tracks};
use droidless_play::generated::monetization::{onetimeproducts, subscriptions};
use droidless_play::generated::reporting::vitals::crashrate;
use droidless_play::generated::{generatedapks, reviews, users};
use droidless_play::types::{AppDetails, BundlesListResponse};
use droidless_play::{Edit, PAGE_LIMIT, Play, unknown_fields, unknown_reporting_fields};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::users::developer_id;
use crate::context::Context;

/// The track whose testers the check reads.
const TRACK: &str = "internal";

/// One check: what was read, whether it fit, and the fields Google sent that the pin lacks.
#[derive(Debug, serde::Serialize)]
struct Check {
    id: &'static str,
    ok: bool,
    changed: Vec<String>,
    message: String,
}

impl Check {
    fn new(id: &'static str, ok: bool, message: impl Into<String>) -> Self {
        Self {
            id,
            ok,
            changed: Vec::new(),
            message: message.into(),
        }
    }

    fn failed(id: &'static str, error: &Error) -> Self {
        Self::new(id, false, error.to_string())
    }
}

/// Where a call is sent from: inside the edit, or outside it.
#[derive(Clone, Copy)]
enum Sender<'a> {
    Edit(&'a Edit<'a>),
    Play(&'a Play),
}

impl Sender<'_> {
    fn value<R>(self, call: Call<R>) -> Result<Value> {
        match self {
            Self::Edit(edit) => edit.call_value(call),
            Self::Play(play) => play.call_value(call),
        }
    }
}

/// Sends `call` from `from`, then checks its answer against its schema and its type. The
/// answer is returned, as its type, when it fits.
fn read<R: DeserializeOwned>(
    id: &'static str,
    call: Result<Call<R>>,
    from: Sender<'_>,
) -> (Check, Option<R>) {
    let call = match call {
        Ok(call) => call,
        Err(error) => return (Check::failed(id, &error), None),
    };
    let (schema, api) = (call.answer, call.api);
    let value = match from.value(call) {
        Ok(value) => value,
        Err(error) => return (Check::failed(id, &error), None),
    };
    // Each API's answers are checked against its own document's shapes.
    let unknown = if api == Api::Reporting {
        unknown_reporting_fields
    } else {
        unknown_fields
    };
    let changed = schema.map_or_else(Vec::new, |name| unknown(name, &value));
    let typed = serde_json::from_value::<R>(value).ok();
    let mut check = if typed.is_some() {
        Check::new(id, true, "the answer has the shape droidless knows")
    } else {
        Check::new(id, false, "the answer does not fit the type droidless has")
    };
    if !changed.is_empty() {
        check.ok = false;
        check.message = format!(
            "Google sent fields droidless does not list: {}",
            changed.join(", ")
        );
        check.changed = changed;
    }
    (check, typed)
}

/// One check of several reads: it is ok when each read is, names the fields any of them found,
/// and says what each that failed said.
fn together(id: &'static str, parts: Vec<Check>) -> Check {
    let failed: Vec<&str> = parts
        .iter()
        .filter(|part| !part.ok)
        .map(|part| part.message.as_str())
        .collect();
    let message = if failed.is_empty() {
        "the answers have the shape droidless knows".to_owned()
    } else {
        failed.join("; ")
    };
    let ok = failed.is_empty();
    Check {
        id,
        ok,
        changed: parts.into_iter().flat_map(|part| part.changed).collect(),
        message,
    }
}

/// `droidless live-check`: every check, as a document; exit 20 when one found a problem.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or `--developer`, as the credential does,
/// and in the `account` stage after printing the document when a check found a problem.
pub(crate) fn live_check(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let developer = developer_id(context)?.to_owned();
    let play = context.play()?;
    let mut checks = Vec::new();

    checks.push(match play.search_apps(PAGE_LIMIT) {
        Ok(found) if found.iter().any(|listed| listed.package_name == app) => {
            Check::new("apps.search", true, format!("lists {app}"))
        }
        Ok(_) => Check::new("apps.search", false, format!("does not list {app}")),
        Err(error) => Check::failed("apps.search", &error),
    });

    let mut highest = None;
    let edit_checks = play.read(&app, |edit| {
        let mut found = Vec::new();
        let send = Sender::Edit(edit);
        let (details_check, app_details): (_, Option<AppDetails>) = read(
            "edits.details.get",
            details::get(edit.package(), edit.id()),
            send,
        );
        found.push(details_check);
        found.push(
            read(
                "edits.listings.list",
                listings::list(edit.package(), edit.id()),
                send,
            )
            .0,
        );
        let skipped = if app_details.is_some() {
            "skipped: the app has no default language"
        } else {
            "skipped: edits.details.get failed"
        };
        found.push(
            match app_details.and_then(|details| details.default_language) {
                Some(language) => {
                    read(
                        "edits.images.list",
                        images::list(
                            edit.package(),
                            edit.id(),
                            &language,
                            &images::ImageType::Icon,
                        ),
                        send,
                    )
                    .0
                }
                None => Check::new("edits.images.list", true, skipped),
            },
        );
        found.push(
            read(
                "edits.tracks.list",
                tracks::list(edit.package(), edit.id()),
                send,
            )
            .0,
        );
        found.push(
            read(
                "edits.testers.get",
                testers::get(edit.package(), edit.id(), TRACK),
                send,
            )
            .0,
        );
        let (check, listed): (_, Option<BundlesListResponse>) = read(
            "edits.bundles.list",
            bundles::list(edit.package(), edit.id()),
            send,
        );
        highest = listed
            .and_then(|listed| listed.bundles)
            .and_then(|listed| listed.iter().filter_map(|bundle| bundle.version_code).max());
        found.push(check);
        found.push(
            read(
                "edits.apks.list",
                apks::list(edit.package(), edit.id()),
                send,
            )
            .0,
        );
        Ok(found)
    });
    match edit_checks {
        Ok(found) => checks.extend(found),
        Err(error) => checks.extend(
            [
                "edits.details.get",
                "edits.listings.list",
                "edits.images.list",
                "edits.tracks.list",
                "edits.testers.get",
                "edits.bundles.list",
                "edits.apks.list",
            ]
            .map(|id| Check::failed(id, &error)),
        ),
    }

    checks.push(match highest {
        Some(code) => {
            read(
                "generatedapks.list",
                generatedapks::list(&app, code),
                Sender::Play(&play),
            )
            .0
        }
        None => Check::new(
            "generatedapks.list",
            true,
            "skipped: the app has no bundle to list generated APKs for",
        ),
    });
    checks.push(
        read(
            "users.list",
            users::list(
                &format!("developers/{developer}"),
                &users::ListParams::default(),
            ),
            Sender::Play(&play),
        )
        .0,
    );
    checks.push(
        read(
            "reviews.list",
            reviews::list(&app, &reviews::ListParams::default()),
            Sender::Play(&play),
        )
        .0,
    );
    checks.push(
        read(
            "releases.list",
            releases::list(&format!("applications/{app}/tracks/{TRACK}")),
            Sender::Play(&play),
        )
        .0,
    );
    checks.push(together(
        "catalog",
        vec![
            read(
                "catalog",
                subscriptions::list(&app, &subscriptions::ListParams::default()),
                Sender::Play(&play),
            )
            .0,
            read(
                "catalog",
                onetimeproducts::list(&app, &onetimeproducts::ListParams::default()),
                Sender::Play(&play),
            )
            .0,
        ],
    ));

    checks.push(
        read(
            "vitals",
            crashrate::get(&format!("apps/{app}/crashRateMetricSet")),
            Sender::Play(&play),
        )
        .0,
    );

    let problems = checks.iter().filter(|check| !check.ok).count();
    let human = checks
        .iter()
        .map(|check| {
            let word = if check.ok { "ok  " } else { "FAIL" };
            format!("{word}  {}  {}", check.id, check.message)
        })
        .collect::<Vec<_>>()
        .join("\n");
    context
        .ui
        .result(&human, &json!({"checks": checks, "ok": problems == 0}))?;
    if problems == 0 {
        return Ok(());
    }
    Err(Error::new(
        Stage::Account,
        format!("live-check found {problems} problem(s)"),
    )
    .with_fix("see the checks above"))
}

#[cfg(test)]
#[path = "live_check_test.rs"]
mod tests;
