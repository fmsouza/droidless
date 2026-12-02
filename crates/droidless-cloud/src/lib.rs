//! The Google Cloud bootstrap: what is missing in a project, creating it, and the Play invitation
//! that only a person can send; and the Pub/Sub topic of real-time developer notifications.

mod apply;
mod checklist;
mod federation;
mod operation;
mod plan;
mod pubsub;

#[cfg(test)]
mod fixture;

use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Error, Result, Secret, Sleeper, Stage};
use droidless_google_auth::ApiClient;
use droidless_http::{Body, Method, Request, Response, Url, api_error};

pub use checklist::{by_hand, invitation};
pub use pubsub::{Notifications, PLAY_NOTIFIER, PUBLISHER_ROLE, notifications_by_hand};

/// The scope every call of the bootstrap is made with.
pub const CLOUD_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";

/// The APIs a project needs for droidless.
pub const APIS: &[&str] = &[
    "androidpublisher.googleapis.com",
    "playdeveloperreporting.googleapis.com",
    "iam.googleapis.com",
    "iamcredentials.googleapis.com",
    "sts.googleapis.com",
];

const NOT_FOUND: u16 = 404;
/// How long an operation, or IAM catching up, is waited for between two looks.
const POLL_EVERY: Duration = Duration::from_secs(2);
/// 30 seconds of 2.
const SETTLE_RETRIES: u32 = 15;

/// What the bootstrap leaves behind for a machine to sign in with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    Key,
    /// A workload identity for the GitHub repository `owner/name` whose numeric ID is
    /// `repository_id`: the ID is not reused when a repository is deleted and recreated.
    Github {
        repository: String,
        repository_id: u64,
    },
    Nothing,
}

/// What to bootstrap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootstrap {
    pub developer: String,
    pub project: String,
    pub parent: Option<String>,
    pub account_id: String,
    pub wanted: Wanted,
}

/// One thing the bootstrap does, or that a person does by hand.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// `cloud`, or `notifications` for the Pub/Sub topic of `notifications setup`.
    pub area: &'static str,
    /// `none`, `create`, `enable`, `grant` or `manual`.
    pub action: &'static str,
    pub subject: String,
    pub details: String,
    /// Whether it is done in a web page.
    pub web: bool,
    /// Whether droidless read Google and found it as the step says.
    pub checked: bool,
}

/// What the bootstrap would do.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub developer: String,
    pub project: String,
    pub service_account: String,
    pub steps: Vec<Step>,
}

/// A key Google just made: its file and its ID.
#[derive(Debug)]
pub struct NewKey {
    pub json: Secret,
    pub id: String,
}

/// The workload identity a GitHub workflow signs in with.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Federation {
    pub provider: String,
    pub service_account: String,
}

/// What `apply` did. `left` holds the steps a person does by hand.
#[derive(Debug)]
pub struct Applied {
    pub done: Vec<Step>,
    pub left: Vec<Step>,
    pub key: Option<NewKey>,
    pub federation: Option<Federation>,
}

/// An `apply` that stopped: what it did, what it did not, and why.
#[derive(Debug)]
pub struct Failed {
    pub done: Vec<Step>,
    pub left: Vec<Step>,
    pub error: Error,
}

/// The bootstrap's calls to Google.
#[derive(Debug)]
pub struct Cloud {
    client: ApiClient,
    sleeper: Arc<dyn Sleeper>,
}

impl Cloud {
    #[must_use]
    pub fn new(client: ApiClient, sleeper: Arc<dyn Sleeper>) -> Self {
        Self { client, sleeper }
    }

    /// Sends `request`; the answer comes back whatever its status.
    fn send(&self, request: Request) -> Result<Response> {
        self.client.send(request, &[CLOUD_SCOPE])
    }

    /// Sends a request and turns a non-2xx answer into `api_error`.
    fn call(&self, method: Method, url: &str, body: Option<serde_json::Value>) -> Result<Response> {
        let (request, response) = self.attempt(method, url, body, false)?;
        if response.ok() {
            Ok(response)
        } else {
            Err(api_error(&request, &response))
        }
    }

    /// Sends a request and returns it with its answer, whatever the status. When `settling`, a 404
    /// is tried again every 2 seconds for 30: IAM does not see at once what was just created.
    fn attempt(
        &self,
        method: Method,
        url: &str,
        body: Option<serde_json::Value>,
        settling: bool,
    ) -> Result<(Request, Response)> {
        let mut request = Request::new(method, Url::parse(url)?);
        if let Some(body) = body {
            request = request.body(Body::Json(body));
        }
        let mut retries = 0;
        loop {
            let response = self.send(request.clone())?;
            if settling && response.status == NOT_FOUND && retries < SETTLE_RETRIES {
                retries += 1;
                self.sleeper.sleep(POLL_EVERY);
                continue;
            }
            return Ok((request, response));
        }
    }

    /// A `GET` whose 404 means the thing is not there.
    fn read(&self, url: &str) -> Result<Option<Response>> {
        let (request, response) = self.attempt(Method::Get, url, None, false)?;
        match response.status {
            NOT_FOUND => Ok(None),
            _ if response.ok() => Ok(Some(response)),
            _ => Err(api_error(&request, &response)),
        }
    }
}

/// An error in the `account` stage.
fn account_error(cause: impl Into<String>, fix: &str) -> Error {
    Error::new(Stage::Account, cause).with_fix(fix)
}
