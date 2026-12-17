//! `droidless tracks countries …`: the countries of a testing track, read through the Play
//! Console session. A country's checkbox is known only by its English name, so setting them is a
//! step by hand in M6: `set` checks the codes, reads the track and prints what to tick and untick,
//! each code with its row's English name.

use droidless_console::{ConsoleTrack, app_id, console_track, country_codes, country_name};
use droidless_core::{Error, Result, Stage};
use droidless_play::call::segment;
use droidless_store::WebStep;
use droidless_store::declarations::{track_countries_checklist, track_sync_checklist};
use serde_json::{Value, json};

use super::checklist_lines;
use crate::cli::{CountriesSet, TestersTrack};
use crate::context::Context;

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// Each code with the English name its row has on the Countries tab, as `DE Germany`; a code the
/// table does not know (one the Console holds) stands alone.
fn named(codes: &[String]) -> String {
    codes
        .iter()
        .map(|code| match country_name(code) {
            Some(name) => format!("{code} {name}"),
            None => code.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Each code as `{code, name}`; the name is null for a code the table does not know.
fn named_json(codes: &[String]) -> Vec<Value> {
    codes
        .iter()
        .map(|code| json!({"code": code, "name": country_name(code)}))
        .collect()
}

/// The track named `name` of the app, read through the session; `step` is the refusal's checklist
/// when no session is held.
fn read_track(context: &mut Context<'_>, name: &str, step: &WebStep) -> Result<ConsoleTrack> {
    let package = context.require_app()?.to_owned();
    let mut console = context.console(step)?;
    let app = app_id(&mut *console, &package)?;
    let mut track = console_track(&mut *console, &app, name)?;
    track.countries.sort();
    track.countries.dedup();
    Ok(track)
}

/// `droidless tracks countries show`: the track's countries, and whether they follow production.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a track the app does not have, in
/// the `web` stage without a session (with the checklist), and as the reads do.
pub(crate) fn show(context: &mut Context<'_>, args: &TestersTrack) -> Result<()> {
    segment("track", &args.track)?;
    let package = context.require_app()?.to_owned();
    let step = track_countries_checklist(context.developer()?, &args.track);
    let track = read_track(context, &args.track, &step)?;
    let mut human = if track.countries.is_empty() {
        format!("{} has no countries.", track.name)
    } else {
        track.countries.join("\n")
    };
    if track.synced_with_production {
        human.push_str("\nSynced with production.");
    }
    context.ui.result(
        &human,
        &json!({
            "packageName": package,
            "track": track.name,
            "countries": track.countries,
            "syncedWithProduction": track.synced_with_production,
        }),
    )
}

/// `droidless tracks countries set`: checks the codes before anything opens, reads the track and
/// prints the countries to add and remove (or the step that syncs it with production), to do by
/// hand. Nothing is written, with or without `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage with a code that is not an ISO 3166-1 code, without a valid `--app`
/// or with a track the app does not have; in the `web` stage without a session (with the
/// checklist); and as the reads do.
pub(crate) fn set(context: &mut Context<'_>, args: &CountriesSet) -> Result<()> {
    let name = args.track.track.as_str();
    segment("track", name)?;
    if name == "internal" {
        return Err(Error::new(
            Stage::Usage,
            "the internal track has no countries: Play does not give it country availability",
        )
        .with_fix("name a closed track with --track, such as alpha or beta"));
    }
    let sync = args.sync_production;
    let codes = if sync {
        Vec::new()
    } else {
        country_codes(&args.codes)?
    };
    let package = context.require_app()?.to_owned();
    let developer = context.developer()?;
    let step = if sync {
        track_sync_checklist(developer, name)
    } else {
        track_countries_checklist(developer, name)
    };
    let track = read_track(context, name, &step)?;
    let now = &track.countries;
    let (add, remove): (Vec<String>, Vec<String>) = if sync {
        (Vec::new(), Vec::new())
    } else {
        (
            codes
                .iter()
                .filter(|code| !now.contains(code))
                .cloned()
                .collect(),
            now.iter()
                .filter(|code| !codes.contains(code))
                .cloned()
                .collect(),
        )
    };
    let by_hand = if sync {
        !track.synced_with_production
    } else {
        !add.is_empty() || !remove.is_empty() || track.synced_with_production
    };
    let human = if !by_hand && sync {
        format!("The countries of {name} already follow production.")
    } else if !by_hand {
        format!("The countries of {name} already are {}.", and_list(now))
    } else if sync {
        format!(
            "droidless does not sync a track's countries with production yet; do it by hand in Play Console:\n{}",
            checklist_lines(&step)
        )
    } else {
        let mut text =
            "droidless does not set a track's countries yet; do it by hand in Play Console:"
                .to_owned();
        if !add.is_empty() {
            text.push_str(&format!("\n  Add: {}", named(&add)));
        }
        if !remove.is_empty() {
            text.push_str(&format!("\n  Remove: {}", named(&remove)));
        }
        if track.synced_with_production {
            text.push_str(
                "\n  The track takes its countries from production; giving it its own stops that.",
            );
        }
        text.push('\n');
        text.push_str(&checklist_lines(&step));
        text
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": package,
            "track": name,
            "countries": now,
            "syncedWithProduction": track.synced_with_production,
            "syncProduction": sync,
            "add": named_json(&add),
            "remove": named_json(&remove),
            "byHand": by_hand,
            "dryRun": args.dry.dry_run,
            "checklist": step,
        }),
    )
}

#[cfg(test)]
#[path = "countries_test.rs"]
mod tests;
