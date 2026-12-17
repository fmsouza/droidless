//! `droidless live-check` (hidden): reads from a real account and names what Google answers that
//! the pinned discovery document does not list. It never changes anything: its edit is deleted.

use droidless_console::{
    Ads, AppAccess, Category, ConsoleTrack, ContentRating, Countries, CreateApp, CreateEmailList,
    InviteAccount, Operation, Policy, PolicyId, PrivacyPolicy, Probe, Tags, TargetAudience,
    TrackLists, app_summaries, console_tracks, email_lists, probe, probe_data_safety_export,
    probe_publishing,
};
use droidless_core::{Error, Result, Stage};
use droidless_play::call::{Api, Call};
use droidless_play::generated::applications::tracks::releases;
use droidless_play::generated::edits::{apks, bundles, details, images, listings, testers, tracks};
use droidless_play::generated::monetization::{onetimeproducts, subscriptions};
use droidless_play::generated::reporting::vitals::crashrate;
use droidless_play::generated::{generatedapks, reviews, users};
use droidless_play::types::{AppDetails, BundlesListResponse};
use droidless_play::{Edit, PAGE_LIMIT, Play, unknown_fields, unknown_reporting_fields};
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::users::developer_id;
use crate::cli::LiveCheckArgs;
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

/// The account's placeholder the invitation is probed for: nothing is sent to it.
const PROBED_ACCOUNT: &str = "live-check@example.invalid";
/// The name of the email list the probe looks for: nothing is created under it.
const PROBED_LIST: &str = "live-check";

/// The row of one operation's probe: ok when its read fits and each control is where it was;
/// `changed` names the controls that are gone and those only a later selector found; the
/// controls behind a press are named in the message as not probed.
fn web_row<O: Operation>(
    id: &'static str,
    op: &O,
    console: &mut dyn droidless_console::Console,
    app: &str,
) -> Check {
    probe_row(id, probe(op, console, app), op.behind_a_press())
}

/// The row of a probe's findings; `behind` names what the form shows only after a press.
fn probe_row(id: &'static str, found: Probe, behind: &[&str]) -> Check {
    let Probe {
        read_ok,
        controls_missing,
        fallbacks,
        message,
        ..
    } = found;
    let mut changed: Vec<String> = controls_missing
        .iter()
        .map(|name| format!("missing: {name}"))
        .collect();
    changed.extend(
        fallbacks
            .iter()
            .map(|(name, index)| format!("fallback {index}: {name}")),
    );
    let mut text = match (&message, changed.is_empty()) {
        (Some(why), _) => why.clone(),
        (None, true) => {
            "the read has the shape droidless knows and every control is there".to_owned()
        }
        (None, false) if controls_missing.is_empty() => {
            "a control is matched only by a fallback selector: its first selector no longer finds it"
                .to_owned()
        }
        (None, false) => "the form no longer has the controls droidless knows".to_owned(),
    };
    if !behind.is_empty() {
        text = format!(
            "{text}; not probed, because it is behind a press: {}",
            behind.join(", ")
        );
    }
    Check {
        id,
        ok: read_ok && changed.is_empty(),
        changed,
        message: text,
    }
}

/// The track whose countries tab is probed: `alpha`, else the first track that is not internal,
/// production or beta. The internal track has no countries tab, and an open-testing track nobody
/// set up shows an empty state in its place.
fn first_closed_track(tracks: &[ConsoleTrack]) -> Option<&ConsoleTrack> {
    tracks
        .iter()
        .find(|track| track.name == "alpha")
        .or_else(|| {
            tracks
                .iter()
                .find(|track| !["internal", "production", "beta"].contains(&track.name.as_str()))
        })
}

/// The track an operation that needs one is probed with: the internal track, else the first.
fn probed_track(tracks: Vec<ConsoleTrack>) -> Option<ConsoleTrack> {
    let mut first = None;
    for track in tracks {
        if track.name == "internal" {
            return Some(track);
        }
        first.get_or_insert(track);
    }
    first
}

/// `droidless live-check --web`: every Console operation's read and its form's controls, with
/// nothing pressed, filled or saved. The app's operations are probed for `--app`; the
/// developer's (invitation, email lists, create app) once.
fn web_check(context: &mut Context<'_>) -> Result<()> {
    if context.global.app.is_none() {
        return Err(Error::new(Stage::Usage, "live-check --web needs --app")
            .with_fix("pass --app <package>, so no app is picked for you"));
    }
    let package = context.require_app()?.to_owned();
    let developer = context.require_developer()?.to_owned();
    let mut console = context.console(&Ads.checklist(Some(&developer)))?;
    let console = &mut *console;
    let mut checks = Vec::new();

    let app = match app_summaries(console) {
        Ok(apps) if apps.iter().any(|listed| listed.package == package) => {
            checks.push(Check::new("web:apps", true, format!("lists {package}")));
            apps.into_iter()
                .find(|listed| listed.package == package)
                .map(|listed| listed.app_id)
                .unwrap_or_default()
        }
        Ok(_) => {
            checks.push(Check::new(
                "web:apps",
                false,
                format!("does not list {package}"),
            ));
            return finish(context, &checks);
        }
        Err(error) => {
            checks.push(Check::failed("web:apps", &error));
            return finish(context, &checks);
        }
    };

    checks.push(web_row(Ads::ID, &Ads, console, &app));
    checks.push(web_row(AppAccess::ID, &AppAccess, console, &app));
    checks.push(web_row(
        ContentRating::ID,
        &ContentRating::default(),
        console,
        &app,
    ));
    checks.push(web_row(PrivacyPolicy::ID, &PrivacyPolicy, console, &app));
    checks.push(web_row(TargetAudience::ID, &TargetAudience, console, &app));
    checks.push(web_row(Category::ID, &Category, console, &app));
    checks.push(web_row(Tags::ID, &Tags, console, &app));
    for (id, label) in [
        (PolicyId::AdvertisingId, "web:policy:advertising-id"),
        (PolicyId::GovernmentApps, "web:policy:government-apps"),
        (PolicyId::FinancialFeatures, "web:policy:financial-features"),
        (PolicyId::Health, "web:policy:health"),
    ] {
        checks.push(web_row(label, &Policy { id }, console, &app));
    }

    let track = console_tracks(console, &app).map(|tracks| {
        let closed = first_closed_track(&tracks).cloned();
        (probed_track(tracks), closed)
    });
    match track {
        Ok((Some(track), closed)) => {
            checks.push(match &closed {
                Some(closed) => web_row(
                    Countries::ID,
                    &Countries::new(closed.clone()),
                    console,
                    &app,
                ),
                None => Check::new(
                    Countries::ID,
                    true,
                    "nothing to probe: the app has no closed track with a countries tab",
                ),
            });
            checks.push(match email_lists(console) {
                Ok(lists) => web_row(
                    TrackLists::ID,
                    &TrackLists::new(track.clone(), lists),
                    console,
                    &app,
                ),
                Err(error) => Check::failed(TrackLists::ID, &error),
            });
            checks.push(web_row(
                CreateEmailList::ID,
                &CreateEmailList::new(PROBED_LIST, &[], &track.id),
                console,
                &app,
            ));
        }
        Ok((None, _)) => checks.extend(
            [Countries::ID, TrackLists::ID, CreateEmailList::ID]
                .map(|id| Check::new(id, true, "nothing to probe: the app has no track")),
        ),
        Err(error) => checks.extend(
            [Countries::ID, TrackLists::ID, CreateEmailList::ID]
                .map(|id| Check::failed(id, &error)),
        ),
    }

    checks.push(web_row(
        InviteAccount::ID,
        &InviteAccount::new(PROBED_ACCOUNT, &package),
        console,
        &app,
    ));
    checks.push(
        match CreateApp::new(
            false,
            false,
            &[],
            Arc::clone(&context.seams.clock),
            Arc::clone(&context.seams.sleeper),
        ) {
            Ok(create) => web_row(CreateApp::ID, &create, console, &package),
            Err(error) => Check::failed(CreateApp::ID, &error),
        },
    );
    checks.push(probe_row(
        "web:publishing",
        probe_publishing(console, &app),
        &[],
    ));
    checks.push(probe_row(
        "web:data-safety",
        probe_data_safety_export(console, &app),
        &[],
    ));
    finish(context, &checks)
}

/// `droidless live-check`: every check, as a document; exit 20 when one found a problem.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or `--developer`, as the credential does,
/// and in the `account` stage after printing the document when a check found a problem.
pub(crate) fn live_check(context: &mut Context<'_>, args: &LiveCheckArgs) -> Result<()> {
    if args.web {
        return web_check(context);
    }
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

    finish(context, &checks)
}

/// Prints the checks, and fails in the `account` stage when one found a problem.
fn finish(context: &mut Context<'_>, checks: &[Check]) -> Result<()> {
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
