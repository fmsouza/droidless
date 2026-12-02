//! Helpers the tests of this crate share: a `Play` over a scripted transport, a `play/` tree on
//! disk, and the answers of an edit that is only read.

use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Method, Response};
use droidless_manifest::{Parts, PlayDir, load, load_for};
use droidless_play::Play;
use droidless_testkit::{RecordingSleeper, api_client, token_answer};
use serde_json::Value;
use tempfile::TempDir;

pub(crate) const PACKAGE: &str = "com.example.app";

/// A `Play` whose client trades at `transport`, which answers the token first.
pub(crate) fn play_over(transport: &Arc<ScriptedTransport>) -> Play {
    token_answer(transport);
    Play::new(
        api_client(transport).unwrap(),
        Arc::new(RecordingSleeper::new()),
    )
}

/// `play/` with `files` (names relative to it) in a scratch directory, read back.
pub(crate) fn tree(files: &[(&str, &[u8])]) -> (TempDir, PlayDir) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    std::fs::create_dir_all(&root).unwrap();
    for (name, bytes) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let play = load(&root).unwrap().unwrap();
    (dir, play)
}

/// As [`tree`], with the catalog files of each catalog directory read.
pub(crate) fn catalog_tree(files: &[(&str, &str)]) -> (TempDir, PlayDir) {
    let bytes: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    let (dir, _) = tree(&bytes);
    let play = load_for(&dir.path().join("play"), &Parts::all())
        .unwrap()
        .unwrap();
    (dir, play)
}

/// `play/subscriptions/pro.yml`: D2's example, with `state` and the price given.
pub(crate) fn pro_file(state: &str, price: &str) -> String {
    format!(
        r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Pro
basePlans:
  - basePlanId: monthly
    state: {state}
    autoRenewingBasePlanType:
      billingPeriodDuration: P1M
    regionalConfigs:
      - regionCode: US
        newSubscriberAvailability: true
        price: {price}
    offers:
      - offerId: trial
        state: ACTIVE
        phases:
          - duration: P7D
            recurrenceCount: 1
            regionalConfigs:
              - regionCode: US
                free: {{}}
        regionalConfigs:
          - regionCode: US
            newSubscriberAvailability: true
"#
    )
}

/// What Play holds of `pro`: the file of [`pro_file`] at `ACTIVE` and 4.99 USD, with Google's
/// defaults the file leaves out.
pub(crate) fn held_pro() -> Value {
    serde_json::json!({
        "packageName": PACKAGE,
        "productId": "pro",
        "listings": [{"languageCode": "en-US", "title": "Pro"}],
        "basePlans": [{
            "basePlanId": "monthly",
            "state": "ACTIVE",
            "autoRenewingBasePlanType": {
                "billingPeriodDuration": "P1M",
                "resubscribeState": "RESUBSCRIBE_STATE_ACTIVE",
                "prorationMode": "SUBSCRIPTION_PRORATION_MODE_CHARGE_ON_NEXT_BILLING_DATE"
            },
            "regionalConfigs": [{
                "regionCode": "US",
                "newSubscriberAvailability": true,
                "price": {"currencyCode": "USD", "units": "4", "nanos": 990_000_000}
            }]
        }]
    })
}

/// What Play holds of the offer `trial` of `pro`'s `monthly`.
pub(crate) fn held_offer(id: &str) -> Value {
    serde_json::json!({
        "packageName": PACKAGE,
        "productId": "pro",
        "basePlanId": "monthly",
        "offerId": id,
        "state": "ACTIVE",
        "phases": [{
            "duration": "P7D",
            "recurrenceCount": 1,
            "regionalConfigs": [{"regionCode": "US", "free": {}}]
        }],
        "regionalConfigs": [{"regionCode": "US", "newSubscriberAvailability": true}]
    })
}

/// Scripts an edit that is only read: `edits.insert`, `details.get`, `listings.list`, one answer
/// per `images`, then `edits.delete`.
pub(crate) fn script_remote(
    transport: &ScriptedTransport,
    details: Value,
    listings: Value,
    images: &[Value],
) {
    transport.then_json(
        200,
        serde_json::json!({"id": "e1", "expiryTimeSeconds": "1"}),
    );
    transport.then_json(200, details);
    transport.then_json(200, listings);
    for answer in images {
        transport.then_json(200, answer.clone());
    }
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

/// `GET <path>` of every read sent: the token, the edit's opening and its deletion are left out.
pub(crate) fn calls(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Get)
        .map(|request| format!("GET {}", request.url.path()))
        .collect()
}

/// Whether `scratch`, a directory this run just made, belongs to root. Root ignores a read-only
/// directory, so a test that relies on a refused write returns early then (as `rescue_test.rs`
/// does); the non-root run covers it.
#[cfg(unix)]
pub(crate) fn runs_as_root(scratch: &std::path::Path) -> bool {
    droidless_core::fs::owner_and_mode(scratch)
        .ok()
        .flatten()
        .is_some_and(|(owner, _)| owner == 0)
}
