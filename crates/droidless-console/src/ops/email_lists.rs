//! The developer's email lists of testers: read from the Console's list of them, and a new one
//! made through the create-list dialog of a track's Testers tab ("Forms → Testers and
//! countries"). Changing a list's addresses has no recorded control, so it is a step by hand.

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::email_list_checklist;
use serde_json::Value;

use super::track_testers::testers_page;
use crate::rpc::CONSOLE_FIX;
use crate::{Console, Control, Host, Operation, Rpc};

/// The Testers tab's button that opens the create-list dialog.
const CREATE_LIST: Control = Control {
    name: "create email list button",
    selectors: &[r#"[debug-id="create-list-button"]"#],
};
/// The dialog's name field.
const LIST_NAME: Control = Control {
    name: "email list name field",
    selectors: &[r#"[debug-id="list-name"]"#],
};
/// The dialog's address field, which takes one address at a time, each ended by Enter.
const EMAILS: Control = Control {
    name: "email addresses field",
    selectors: &[r#"[debug-id="email-input"]"#],
};
/// The create-list dialog's own component, which goes once Create is pressed; the page's
/// `create-email-list-component`, by its element or by a `debug-id` of that name.
const CREATE_DIALOG: Control = Control {
    name: "create email list dialog",
    selectors: &[
        "create-email-list-component",
        r#"[debug-id="create-email-list-component"]"#,
    ],
};
/// The dialog's Create button.
const CREATE: Control = Control {
    name: "Create button",
    selectors: &[r#"[debug-id="create-button"]"#],
};

/// One email list of the developer account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailList {
    /// The Console's ID of the list, which a track names it by.
    pub id: String,
    pub name: String,
    /// The addresses, as the Console lists them.
    pub addresses: Vec<String>,
    /// How many addresses the Console counts.
    pub count: u64,
    /// Whether Google made the list (the licence testers'), not a person.
    pub google_made: bool,
}

/// The email lists of the console's developer: `GET …/emaillists`, in the Console's order. An
/// answer without the list is a developer without lists (protobuf-JSON leaves an empty list out).
///
/// # Errors
///
/// Fails as the read does, and in the `web` stage (exit 25) when the answer is not an object or a
/// list lacks its ID or name.
pub fn email_lists(console: &mut dyn Console) -> Result<Vec<EmailList>> {
    let rpc = Rpc {
        host: Host::Apps,
        method: "GET",
        path: format!("v1/developers/{}/emaillists", console.developer()),
        body: None,
    };
    let answer = console.read(&rpc)?;
    let Some(answer) = answer.as_object() else {
        return Err(shape("the email lists answer is not an object"));
    };
    match answer.get("1") {
        None => Ok(Vec::new()),
        Some(Value::Array(lists)) => lists.iter().map(email_list).collect(),
        Some(_) => Err(shape("the email lists are not a list")),
    }
}

/// One list: `1.3.1` its ID, `2` its name, `3` its count, `4` its addresses (`[{"1": …}]`), `5`
/// set when Google made it.
fn email_list(list: &Value) -> Result<EmailList> {
    let id = list
        .pointer("/1/3/1")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let name = list.get("2").and_then(Value::as_str).map(str::to_owned);
    let (Some(id), Some(name)) = (id, name) else {
        return Err(shape(
            "an email list of the Console's answer lacks its ID or name",
        ));
    };
    let addresses = match list.get("4") {
        None => Vec::new(),
        Some(Value::Array(addresses)) => addresses
            .iter()
            .map(|address| {
                address
                    .get("1")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        shape(&format!("an address of the email list {name} is not text"))
                    })
            })
            .collect::<Result<Vec<String>>>()?,
        Some(_) => {
            return Err(shape(&format!(
                "the addresses of the email list {name} are not a list"
            )));
        }
    };
    Ok(EmailList {
        id,
        name,
        addresses,
        count: number(list.get("3")),
        google_made: number(list.get("5")) != 0,
    })
}

/// A protobuf-JSON number, which may come as text; none is 0, as protobuf-JSON leaves 0 out.
fn number(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        Some(Value::Bool(true)) => 1,
        _ => 0,
    }
}

/// `addresses` lowercased, sorted, without repeats: how a list's addresses compare.
fn normalized<'a>(addresses: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut addresses: Vec<String> = addresses.map(str::to_lowercase).collect();
    addresses.sort();
    addresses.dedup();
    addresses
}

/// Creates the email list `name` holding `addresses`, through the create-list dialog of a track's
/// Testers tab. Its value is the addresses of the developer's list named `name`, lowercased and
/// sorted, `None` while there is no such list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateEmailList {
    name: String,
    addresses: Vec<String>,
    /// The Console's ID of the track whose Testers tab holds the dialog.
    track_id: String,
}

impl CreateEmailList {
    /// The list `name` with `addresses` (repeats dropped, compared without case), made on the
    /// Testers tab of the track whose Console ID is `track_id`.
    #[must_use]
    pub fn new(name: &str, addresses: &[String], track_id: &str) -> Self {
        Self {
            name: name.to_owned(),
            addresses: normalized(addresses.iter().map(String::as_str)),
            track_id: track_id.to_owned(),
        }
    }

    /// The value the write sends: the list's addresses.
    #[must_use]
    pub fn wanted(&self) -> Option<Vec<String>> {
        Some(self.addresses.clone())
    }
}

impl Operation for CreateEmailList {
    type Value = Option<Vec<String>>;
    const ID: &'static str = "web:email-list";

    fn name(&self) -> &'static str {
        "the email list"
    }

    fn page(&self, app: &str) -> String {
        testers_page(app, &self.track_id)
    }

    fn read(&self, console: &mut dyn Console, _app: &str) -> Result<Option<Vec<String>>> {
        Ok(email_lists(console)?
            .into_iter()
            .find(|list| list.name == self.name)
            .map(|list| normalized(list.addresses.iter().map(String::as_str))))
    }

    /// Opens the dialog, fills the name, enters each address followed by Enter, presses Create
    /// and waits for the dialog to go, so the save's wait does not take it for another dialog. A
    /// dialog that shows after it is not one droidless expects: the save's wait refuses it (exit
    /// 25).
    fn write(
        &self,
        console: &mut dyn Console,
        app: &str,
        want: &Option<Vec<String>>,
    ) -> Result<()> {
        let Some(addresses) = want else {
            return Err(super::unwritable("the removal of an email list"));
        };
        console.open(&self.page(app))?;
        console.wait_for(&CREATE_LIST)?;
        console.press(&CREATE_LIST)?;
        console.wait_for(&LIST_NAME)?;
        console.fill(&LIST_NAME, &self.name)?;
        for address in addresses {
            console.enter(&EMAILS, address)?;
        }
        console.press(&CREATE)?;
        console.wait_gone(&CREATE_DIALOG)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        email_list_checklist(developer, &self.name)
    }

    /// The tab's own control: the dialog's show only once it is opened, which `probe` does not.
    fn controls(&self) -> &'static [Control] {
        &[CREATE_LIST]
    }

    fn behind_a_press(&self) -> &'static [&'static str] {
        &["the create-list dialog's fields"]
    }
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "email_lists_test.rs"]
mod tests;
