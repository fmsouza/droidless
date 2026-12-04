//! The developer's apps, with the Console IDs the app pages are addressed by.

use droidless_core::{Error, Result, Stage};
use serde_json::Value;

use crate::rpc::CONSOLE_FIX;
use crate::{Console, Host, Rpc};

/// One app of the developer account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSummary {
    /// The Console's own ID of the app, which its pages and calls use.
    pub app_id: String,
    /// The package name.
    pub package: String,
    /// The title the Console shows.
    pub name: String,
}

/// The apps of the console's developer, in the order the Console lists them.
///
/// An object without the list is an account without apps (protobuf-JSON leaves an empty list
/// out); an app without its ID, title or package is not a shape droidless knows.
///
/// # Errors
///
/// Fails as the read does, and in the `web` stage (exit 25) when an app lacks a field.
pub fn app_summaries(console: &mut dyn Console) -> Result<Vec<AppSummary>> {
    let rpc = Rpc {
        host: Host::Apps,
        method: "GET",
        path: format!(
            "v1/developers/{}/appSummaries?pageSize=500",
            console.developer()
        ),
        body: None,
    };
    let answer = console.read(&rpc)?;
    let Some(answer) = answer.as_object() else {
        return Err(shape("the app list answer is not an object"));
    };
    let apps = match answer.get("1") {
        None => return Ok(Vec::new()),
        Some(Value::Array(apps)) => apps,
        Some(_) => return Err(shape("the app list is not a list")),
    };
    apps.iter().map(summary).collect()
}

/// The Console ID of the app with `package`.
///
/// # Errors
///
/// Fails as [`app_summaries`] does, and in the `account` stage when the developer has no such app.
pub fn app_id(console: &mut dyn Console, package: &str) -> Result<String> {
    let developer = console.developer().to_owned();
    app_summaries(console)?
        .into_iter()
        .find(|app| app.package == package)
        .map(|app| app.app_id)
        .ok_or_else(|| {
            Error::new(
                Stage::Account,
                format!("{package} is not among developer {developer}'s apps"),
            )
            .with_fix(format!(
                "droidless apps create --package {package} …, or check --developer"
            ))
        })
}

fn summary(app: &Value) -> Result<AppSummary> {
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    let app_id = text(
        app.get("1")
            .and_then(|id| id.get("2"))
            .and_then(|id| id.get("1")),
    );
    let (Some(app_id), Some(name), Some(package)) =
        (app_id, text(app.get("2")), text(app.get("5")))
    else {
        return Err(shape("an app of the list lacks its ID, title or package"));
    };
    Ok(AppSummary {
        app_id,
        package,
        name,
    })
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "apps_test.rs"]
mod tests;
