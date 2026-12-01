//! A client for a test of the Play API: a service account that trades at a scripted transport.

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{OsRandom, Result, Secret};
use droidless_google_auth::{ApiClient, ServiceAccountKey, ServiceAccountSource};
use serde_json::json;

use crate::{FakeClock, ScriptedTransport, service_account_json};

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ))
}

/// A client whose service account trades its assertion at `transport`. It scripts nothing: a test
/// that sends a token calls [`token_answer`] first.
///
/// # Errors
///
/// Fails when the test key cannot be read.
pub fn api_client(transport: &Arc<ScriptedTransport>) -> Result<ApiClient> {
    let key = ServiceAccountKey::parse(&Secret::from(service_account_json(
        "bot@p1.iam.gserviceaccount.com",
    )))?;
    let source = ServiceAccountSource::new(key, transport.clone(), clock(), Arc::new(OsRandom));
    Ok(ApiClient::new(transport.clone(), Box::new(source), clock()))
}

/// Scripts the answer to the client's token request.
pub fn token_answer(transport: &ScriptedTransport) {
    transport.then_json(200, json!({"access_token": "ya29.abc", "expires_in": 3599}));
}
