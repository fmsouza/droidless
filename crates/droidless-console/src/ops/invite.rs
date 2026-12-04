//! Inviting the API account to the developer account through the invite form ("Forms → The
//! invite form"), with the app-level permissions droidless's commands call for one app, and
//! reading it back from the Console's users read ("On the wire → JSON reads").
//!
//! The read-back checks that the account is listed with app permissions for the app; it does not
//! compare the permissions, whose numbers in the read are not matched to their names
//! ("Ruling (Task 18, invite form)").

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::provision::invite_checklist;
use serde_json::Value;

use crate::rpc::CONSOLE_FIX;
use crate::{Console, Control, Host, Operation, Rpc};

/// The invite form: a developer-level page, with no app in its path.
const INVITE_PAGE: &str = "users-and-permissions/invite";

/// The address field.
const EMAIL: Control = Control {
    name: "invite email field",
    selectors: &[r#"[debug-id="email-input"]"#],
};
/// The app-permissions card's button that opens the app picker.
const ADD_APP: Control = Control {
    name: "add app button",
    selectors: &[r#"[debug-id="add-app-button"]"#],
};
/// The picker's search field, which shows once the picker is open.
const APP_SEARCH: Control = Control {
    name: "app search field",
    selectors: &[r#"[debug-id="popup-picker-search"]"#],
};
/// An app of the picker, labelled `{app name}, {package}` (the user's own data); the one wanted is
/// chosen by the end of its label.
const APP_OPTION: Control = Control {
    name: "app option",
    selectors: &["[role=option]"],
};
/// The bottom bar's Invite button.
const INVITE: Control = Control {
    name: "Invite button",
    selectors: &[r#"[debug-id="bottom-bar-primary-action-button"]"#],
};

/// The app-level permissions the invitation gives, each the end of its checkbox's
/// `app-permission-can-*` debug-id: what droidless's commands call. Not the permission to manage
/// permissions, financial data or deep links. Mirrored in `docs/cloud.md`.
pub const APP_PERMISSIONS: [&str; 10] = [
    "view-non-financial-data",
    "view-app-quality",
    "manage-draft-apps",
    "manage-orders",
    "manage-public-apks",
    "manage-track-apks",
    "manage-track-users",
    "manage-public-listing",
    "reply-to-reviews",
    "manage-app-content",
];

/// The checkboxes of [`APP_PERMISSIONS`], in the same order, in the app-permissions dialog.
const PERMISSIONS: [Control; 10] = [
    Control {
        name: "view non-financial data permission",
        selectors: &[r#"[debug-id="app-permission-can-view-non-financial-data"]"#],
    },
    Control {
        name: "view app quality permission",
        selectors: &[r#"[debug-id="app-permission-can-view-app-quality"]"#],
    },
    Control {
        name: "manage draft apps permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-draft-apps"]"#],
    },
    Control {
        name: "manage orders permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-orders"]"#],
    },
    Control {
        name: "manage public apks permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-public-apks"]"#],
    },
    Control {
        name: "manage track apks permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-track-apks"]"#],
    },
    Control {
        name: "manage track users permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-track-users"]"#],
    },
    Control {
        name: "manage public listing permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-public-listing"]"#],
    },
    Control {
        name: "reply to reviews permission",
        selectors: &[r#"[debug-id="app-permission-can-reply-to-reviews"]"#],
    },
    Control {
        name: "manage app content permission",
        selectors: &[r#"[debug-id="app-permission-can-manage-app-content"]"#],
    },
];

/// Where an account stands among the developer's users, for one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invitation {
    /// The users read does not list the account.
    NotListed,
    /// The account is listed with account permissions (`5`) and no app permissions for the app:
    /// account-wide permissions, taken to cover the app; the API calls prove it.
    ListedAccountWide,
    /// The account is listed, with neither account permissions nor app permissions for the app.
    ListedWithoutTheApp,
    /// The account is listed with app permissions for the app.
    ListedForTheApp,
}

/// Invites the account `email` with [`APP_PERMISSIONS`] for the app `package`. Its value is where
/// the account stands for the app; the write sends [`Invitation::ListedForTheApp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteAccount {
    email: String,
    package: String,
}

impl InviteAccount {
    #[must_use]
    pub fn new(email: &str, package: &str) -> Self {
        Self {
            email: email.to_owned(),
            package: package.to_owned(),
        }
    }

    /// Where the account stands before its app exists, as `read` finds it for an app the Console
    /// does not hold yet: [`Invitation::ListedForTheApp`] cannot be the answer.
    ///
    /// # Errors
    ///
    /// As [`Operation::read`].
    pub fn read_before_create(&self, console: &mut dyn Console) -> Result<Invitation> {
        self.standing(console, None)
    }

    /// The account among the developer's users, for the app whose Console ID is `app`; `None`
    /// for an app not made yet.
    fn standing(&self, console: &mut dyn Console, app: Option<&str>) -> Result<Invitation> {
        let rpc = users_rpc(console);
        let answer = console.read(&rpc)?;
        let Some(answer) = answer.as_object() else {
            return Err(shape("the Console's users answer is not an object"));
        };
        let users = match answer.get("1") {
            None => return Ok(Invitation::NotListed),
            Some(Value::Array(users)) => users,
            Some(_) => return Err(shape("the Console's users are not a list")),
        };
        for user in users {
            let Some(address) = user.get("1").and_then(Value::as_str) else {
                return Err(shape(
                    "a user of the Console's users answer lacks its address",
                ));
            };
            if !address.eq_ignore_ascii_case(&self.email) {
                continue;
            }
            let apps = app_ids(user, address)?;
            if app.is_some_and(|app| apps.contains(&app)) {
                return Ok(Invitation::ListedForTheApp);
            }
            return Ok(if account_wide(user, address)? {
                Invitation::ListedAccountWide
            } else {
                Invitation::ListedWithoutTheApp
            });
        }
        Ok(Invitation::NotListed)
    }
}

impl Operation for InviteAccount {
    type Value = Invitation;
    const ID: &'static str = "web:invite";

    fn name(&self) -> &'static str {
        "the invitation of the API account"
    }

    fn page(&self, _app: &str) -> String {
        INVITE_PAGE.to_owned()
    }

    /// Reads `GET …/users` on the platform host and finds the account, compared without case;
    /// `app` is the Console ID of the app. App permissions for the app come first; else account
    /// permissions make the account [`Invitation::ListedAccountWide`].
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Invitation> {
        self.standing(console, Some(app))
    }

    /// Opens the form, enters the address, picks the app by the end of its label, ticks each
    /// permission and presses Invite. How the picker's choice is confirmed and how the
    /// permissions dialog is applied are not recorded: a dialog still in the way of Invite is
    /// refused (exit 25).
    fn write(&self, console: &mut dyn Console, _app: &str, want: &Invitation) -> Result<()> {
        if *want != Invitation::ListedForTheApp {
            return Err(super::unwritable("an invitation without the app"));
        }
        console.open(INVITE_PAGE)?;
        console.wait_for(&EMAIL)?;
        console.enter(&EMAIL, &self.email)?;
        console.press(&ADD_APP)?;
        console.wait_for(&APP_SEARCH)?;
        console.pick(&APP_OPTION, &format!(", {}", self.package))?;
        console.wait_for(&PERMISSIONS[0])?;
        for permission in &PERMISSIONS {
            console.set_checked(permission, true)?;
        }
        console.press(&INVITE)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        invite_checklist(developer)
    }

    /// The form's own controls: the picker and the permissions dialog show only once opened.
    fn controls(&self) -> &'static [Control] {
        &[EMAIL, ADD_APP, INVITE]
    }

    fn behind_a_press(&self) -> &'static [&'static str] {
        &["the app picker", "the permissions dialog"]
    }
}

/// The developer's users: `GET …/users` on the platform host.
fn users_rpc(console: &dyn Console) -> Rpc {
    Rpc {
        host: Host::Platform,
        method: "GET",
        path: format!("v1/developers/{}/users", console.developer()),
        body: None,
    }
}

/// The Console IDs of the apps `user` (whose address is `address`) has app permissions for: each
/// entry of `6`, its app at `1.1`.
fn app_ids<'a>(user: &'a Value, address: &str) -> Result<Vec<&'a str>> {
    let entries = match user.get("6") {
        None => return Ok(Vec::new()),
        Some(Value::Array(entries)) => entries,
        Some(_) => {
            return Err(shape(&format!(
                "the app permissions of {address} in the Console's users answer are not a list"
            )));
        }
    };
    entries
        .iter()
        .map(|entry| {
            entry
                .pointer("/1/1")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    shape(&format!(
                        "an app permission of {address} in the Console's users answer lacks its app"
                    ))
                })
        })
        .collect()
}

/// Whether `user` (whose address is `address`) holds account permissions: a non-empty `5`.
fn account_wide(user: &Value, address: &str) -> Result<bool> {
    match user.get("5") {
        None => Ok(false),
        Some(Value::Array(permissions)) => Ok(!permissions.is_empty()),
        Some(_) => Err(shape(&format!(
            "the account permissions of {address} in the Console's users answer are not a list"
        ))),
    }
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "invite_test.rs"]
mod tests;
