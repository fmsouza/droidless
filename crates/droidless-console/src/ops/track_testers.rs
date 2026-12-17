//! The email lists that test a track: read from the Console's tracks, written through the
//! track's Testers tab, where each list's checkbox is labelled with the list's own name ("Forms →
//! Testers and countries"; "Ruling (Task 16, list rows)").

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::track_lists_checklist;
use serde_json::Value;

use super::{SAVE, app_page, names, unwritable};
use crate::rpc::CONSOLE_FIX;
use crate::{Console, Control, EmailList, Host, Operation, Rpc};

/// The table of the developer's email lists on the Testers tab.
const LIST_TABLE: Control = Control {
    name: "email list table",
    selectors: &[r#"[debug-id="email-list-table"]"#],
};
/// The internal track's Save button: its Testers tab saves with its own, where a closed track's
/// uses the publishing bar's.
const INTERNAL_SAVE: Control = Control {
    name: "internal track Save button",
    selectors: &[r#"[debug-id="save-button"]"#],
};
/// The controls of a closed track's Testers tab, and of the internal track's.
const CLOSED_CONTROLS: [Control; 2] = [LIST_TABLE, SAVE];
const INTERNAL_CONTROLS: [Control; 2] = [LIST_TABLE, INTERNAL_SAVE];
/// A list's checkbox in the table; `set_checked_labelled` narrows it to one list by its name.
const LIST_CHECKBOX: Control = Control {
    name: "email list checkbox",
    selectors: &[r#"[debug-id="email-list-table"] mat-checkbox"#],
};

/// A track as the Console's tracks read gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleTrack {
    /// The Console's numeric ID of the track, which its pages are addressed by.
    pub id: String,
    /// The track's name: `production`, `beta`, `alpha`, or a closed track's own.
    pub name: String,
    /// The IDs of the email lists that test it, in the Console's order.
    pub lists: Vec<String>,
    /// Its countries, as ISO codes in the Console's order (a country's regions are left out).
    pub countries: Vec<String>,
    /// Whether it takes its countries from production.
    pub synced_with_production: bool,
}

/// The Testers tab of the track whose Console ID is `track_id`.
pub(crate) fn testers_page(app: &str, track_id: &str) -> String {
    app_page(app, &format!("tracks/{track_id}?tab=testers"))
}

/// The app's tracks: `GET …/apps/{app}/tracks`, in the Console's order.
///
/// # Errors
///
/// Fails as the read does, and in the `web` stage (exit 25) when the answer is not an object or a
/// track, a list on it or a country of it is not in the recorded shape.
pub fn console_tracks(console: &mut dyn Console, app: &str) -> Result<Vec<ConsoleTrack>> {
    let rpc = Rpc {
        host: Host::Apps,
        method: "GET",
        path: format!("v1/developers/{}/apps/{app}/tracks", console.developer()),
        body: None,
    };
    let answer = console.read(&rpc)?;
    let Some(answer) = answer.as_object() else {
        return Err(shape("the tracks answer is not an object"));
    };
    match answer.get("1") {
        None => Ok(Vec::new()),
        Some(Value::Array(tracks)) => tracks.iter().map(track).collect(),
        Some(_) => Err(shape("the tracks are not a list")),
    }
}

/// The app's track named `name`.
///
/// # Errors
///
/// Fails as [`console_tracks`] does, and in the `usage` stage naming the app's tracks when it has
/// none by that name.
pub fn console_track(console: &mut dyn Console, app: &str, name: &str) -> Result<ConsoleTrack> {
    let tracks = console_tracks(console, app)?;
    let known = names(tracks.iter().map(|track| track.name.as_str()));
    tracks
        .into_iter()
        .find(|track| track.name == name)
        .ok_or_else(|| {
            Error::new(
                Stage::Usage,
                format!("the app has no track {name}; its tracks are {known}"),
            )
            .with_fix("pass one of the app's tracks with --track")
        })
}

/// One track: `1.3.1` its ID, `3` its name, `5.3.1` its lists (`[{"3": {"1": id}}]`), `8.1.1` set
/// when synced with production, `8.1.2` its countries (`[{"1": code, "3": [region…]}]`).
fn track(track: &Value) -> Result<ConsoleTrack> {
    let (Some(id), Some(name)) = (
        text_or_number(track.pointer("/1/3/1")),
        track.get("3").and_then(Value::as_str).map(str::to_owned),
    ) else {
        return Err(shape(
            "a track of the Console's answer lacks its ID or name",
        ));
    };
    let lists = items(
        track.pointer("/5/3/1"),
        &format!("the email lists on the track {name}"),
    )?
    .iter()
    .map(|list| {
        list.pointer("/3/1")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| shape(&format!("an email list on the track {name} lacks its ID")))
    })
    .collect::<Result<Vec<String>>>()?;
    let countries = items(
        track.pointer("/8/1/2"),
        &format!("the countries of the track {name}"),
    )?
    .iter()
    .map(|country| {
        country
            .get("1")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| shape(&format!("a country of the track {name} lacks its code")))
    })
    .collect::<Result<Vec<String>>>()?;
    let synced_with_production = track.pointer("/8/1/1").and_then(Value::as_bool) == Some(true);
    Ok(ConsoleTrack {
        id,
        name,
        lists,
        countries,
        synced_with_production,
    })
}

/// A repeated field: none is empty, as protobuf-JSON leaves an empty list out.
fn items<'a>(value: Option<&'a Value>, what: &str) -> Result<&'a [Value]> {
    match value {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(shape(&format!("{what} are not a list"))),
    }
}

/// An int64 of protobuf-JSON, which comes as text, or as a number from some encoders.
fn text_or_number(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The email lists that test one track, by their IDs, sorted. It writes on the track's Testers
/// tab: it ticks each list the value adds to the track as read and unticks each it drops, then
/// saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLists {
    /// The track, as read before the write.
    track: ConsoleTrack,
    /// The developer's lists, which give a list's name, its checkbox's label.
    lists: Vec<EmailList>,
}

impl TrackLists {
    /// The lists of `track`, as read, among the developer's `lists`.
    #[must_use]
    pub fn new(track: ConsoleTrack, lists: Vec<EmailList>) -> Self {
        Self { track, lists }
    }

    /// The Save button of the track's Testers tab.
    fn save(&self) -> &'static Control {
        if self.track.name == "internal" {
            &INTERNAL_SAVE
        } else {
            &SAVE
        }
    }

    /// The name of the list `id`, its checkbox's label.
    fn label(&self, id: &str) -> Result<&str> {
        self.lists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.as_str())
            .ok_or_else(|| unwritable(&format!("the email list {id}, which has no name")))
    }
}

impl Operation for TrackLists {
    type Value = Vec<String>;
    const ID: &'static str = "web:track-lists";

    fn name(&self) -> &'static str {
        "the email lists of the track"
    }

    fn page(&self, app: &str) -> String {
        testers_page(app, &self.track.id)
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Vec<String>> {
        let mut lists = console_tracks(console, app)?
            .into_iter()
            .find(|track| track.id == self.track.id)
            .map(|track| track.lists)
            .ok_or_else(|| {
                shape(&format!(
                    "the tracks answer no longer holds the track {}",
                    self.track.name
                ))
            })?;
        lists.sort();
        lists.dedup();
        Ok(lists)
    }

    fn write(&self, console: &mut dyn Console, app: &str, want: &Vec<String>) -> Result<()> {
        let mut changes = Vec::new();
        for id in want.iter().filter(|id| !self.track.lists.contains(id)) {
            changes.push((self.label(id)?, true));
        }
        for id in self.track.lists.iter().filter(|id| !want.contains(id)) {
            changes.push((self.label(id)?, false));
        }
        console.open(&self.page(app))?;
        console.wait_for(&LIST_TABLE)?;
        for (label, on) in changes {
            console.set_checked_labelled(&LIST_CHECKBOX, label, on)?;
        }
        console.press(self.save())
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        track_lists_checklist(developer, &self.track.name)
    }

    fn controls(&self) -> &'static [Control] {
        if self.track.name == "internal" {
            &INTERNAL_CONTROLS
        } else {
            &CLOSED_CONTROLS
        }
    }
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "track_testers_test.rs"]
mod tests;
