//! What the tests of this crate share: a client with a fixed token over a scripted transport.

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Result, Secret};
use droidless_google_auth::{AccessToken, ApiClient, Identity, TokenSource};
use droidless_http::Request;
use droidless_http::testing::ScriptedTransport;
use droidless_testkit::{FakeClock, RecordingSleeper};

use crate::{Bootstrap, Cloud, Wanted};

pub(crate) const PROJECT: &str = "my-proj-1";
pub(crate) const EMAIL: &str = "droidless@my-proj-1.iam.gserviceaccount.com";

#[derive(Debug)]
struct FixedToken;

impl TokenSource for FixedToken {
    fn token(&self, _scopes: &[&str]) -> Result<AccessToken> {
        Ok(AccessToken {
            token: Secret::from(String::from("fixed")),
            expires_at: UNIX_EPOCH + Duration::from_secs(1_796_043_600),
        })
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "user",
            identity: String::from("someone@example.com"),
            key_id: None,
        }
    }
}

pub(crate) struct Rig {
    pub(crate) transport: Arc<ScriptedTransport>,
    pub(crate) sleeper: Arc<RecordingSleeper>,
    pub(crate) cloud: Cloud,
}

pub(crate) fn rig() -> Rig {
    let transport = Arc::new(ScriptedTransport::new());
    let sleeper = Arc::new(RecordingSleeper::new());
    let clock = Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ));
    let client = ApiClient::new(transport.clone(), Box::new(FixedToken), clock);
    let cloud = Cloud::new(client, sleeper.clone());
    Rig {
        transport,
        sleeper,
        cloud,
    }
}

pub(crate) fn bootstrap(wanted: Wanted) -> Bootstrap {
    Bootstrap {
        developer: String::from("5555555555"),
        project: String::from(PROJECT),
        parent: None,
        account_id: String::from("droidless"),
        wanted,
    }
}

/// The method and URL of a request, as one line.
pub(crate) fn line(request: &Request) -> String {
    format!("{} {}", request.method.as_str(), request.url.as_str())
}
