//! Helpers the tests of this crate share: a `Play` over a scripted transport, a `play/` tree on
//! disk, and the answers of an edit that is only read.

use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Method, Response};
use droidless_manifest::{PlayDir, load};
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
