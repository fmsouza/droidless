//! Google's error bodies as droidless errors.

use droidless_core::{Error, Stage, quoted};

use crate::hosts::API_HOSTS;
use crate::message::{Request, Response};
use crate::trace::{hide_path_secrets, shown_path};

/// The longest part of Google's message that an error quotes.
const MAX_MESSAGE: usize = 300;

/// What `error` in Google's body says, when the body has Google's shape.
struct Detail {
    status: Option<String>,
    reason: Option<String>,
    message: Option<String>,
    permission: Option<String>,
}

fn text(value: &serde_json::Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn detail(request: &Request, response: &Response) -> Option<Detail> {
    let body: serde_json::Value = serde_json::from_slice(&response.body).ok()?;
    let error = body.get("error").filter(|error| error.is_object())?;
    let details = error
        .get("details")
        .and_then(serde_json::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let reason = details
        .iter()
        .find_map(|item| text(item, "reason"))
        .or_else(|| {
            error
                .get("errors")
                .and_then(|errors| errors.get(0))
                .and_then(|first| text(first, "reason"))
        });
    let permission = details.iter().find_map(|item| {
        item.get("metadata")
            .and_then(|metadata| text(metadata, "permission"))
    });
    Some(Detail {
        status: text(error, "status"),
        reason,
        // Google may echo the path, and with it a purchase token; it is hidden before the cut.
        message: text(error, "message").map(|message| {
            quoted(
                &hide_path_secrets(&message, request.url.path()),
                MAX_MESSAGE,
            )
        }),
        permission,
    })
}

/// The error for a non-2xx answer: the request, Google's status and reason, and a fix.
#[must_use]
pub fn api_error(request: &Request, response: &Response) -> Error {
    let status = response.status;
    let mut cause = format!(
        "{} {} answered {status}",
        request.method.as_str(),
        shown_path(request.url.path())
    );
    let detail = detail(request, response);
    if let Some(detail) = &detail {
        if let Some(name) = &detail.status {
            cause.push(' ');
            cause.push_str(name);
        }
        if let Some(reason) = &detail.reason {
            cause.push_str(&format!(" ({reason})"));
        }
        if let Some(message) = &detail.message {
            cause.push_str(&format!(": {message}"));
        }
    }
    Error::new(Stage::Account, cause)
        .with_fix(fix(request, status, detail.as_ref()))
        .with_status(status)
}

fn fix(request: &Request, status: u16, detail: Option<&Detail>) -> String {
    match status {
        401 => unauthorized(request).to_string(),
        403 => forbidden(request, detail),
        404 => "check the name, and that the account was given access to it".to_string(),
        409 => "it changed meanwhile; run the command again".to_string(),
        429 => "Google's quota is used up; wait, then run it again".to_string(),
        500.. => "Google failed; run it again later".to_string(),
        _ => "check the request's name, parameters and body".to_string(),
    }
}

/// Whether the request went to a host of the API calls, which a stored credential answers for;
/// every other host is the bootstrap's, which a person's Cloud login answers for.
fn is_api_host(request: &Request) -> bool {
    let host = request.url.host();
    API_HOSTS.iter().any(|(name, _)| *name == host)
}

fn unauthorized(request: &Request) -> &'static str {
    if is_api_host(request) {
        "the credential was refused; check it with droidless auth status"
    } else {
        "your Google Cloud login was refused; run gcloud auth application-default login again, or \
         give a fresh DROIDLESS_GCLOUD_ACCESS_TOKEN"
    }
}

fn forbidden(request: &Request, detail: Option<&Detail>) -> String {
    let reason = detail.and_then(|detail| detail.reason.as_deref());
    let message = detail.and_then(|detail| detail.message.as_deref());
    if matches!(reason, Some("SERVICE_DISABLED" | "accessNotConfigured")) {
        return "the API is not enabled in the Cloud project; run droidless cloud bootstrap"
            .to_string();
    }
    if reason == Some("USER_PROJECT_DENIED")
        || message.is_some_and(|message| message.to_lowercase().contains("quota project"))
    {
        return "your Cloud login has no quota project; set DROIDLESS_GCLOUD_ACCESS_TOKEN to the output of gcloud auth print-access-token".to_string();
    }
    let named = detail
        .and_then(|detail| detail.permission.as_deref())
        .map_or(String::new(), |permission| format!(" ({permission})"));
    if is_api_host(request) {
        format!(
            "the account lacks a permission for this{named}; grant it in Play Console under Users and permissions"
        )
    } else {
        format!(
            "your Google Cloud login lacks a permission for this{named}; ask an owner of the project"
        )
    }
}

#[cfg(test)]
#[path = "google_test.rs"]
mod tests;
