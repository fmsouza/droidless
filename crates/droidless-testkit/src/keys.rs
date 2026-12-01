//! A service-account key made when the tests run, so no real key is ever committed.

use std::sync::OnceLock;

use droidless_core::OsRandom;
use droidless_google_auth::Rng;
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};

fn pair() -> &'static (String, String) {
    static PAIR: OnceLock<(String, String)> = OnceLock::new();
    PAIR.get_or_init(|| {
        let random = OsRandom;
        let mut rng = Rng::new(&random);
        let Ok(key) = PrivateKey::new(&mut rng, 2048) else {
            return (String::new(), String::new());
        };
        let private = key
            .to_pkcs8_pem(LineEnding::LF)
            .map(|pem| pem.to_string())
            .unwrap_or_default();
        let public = key
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap_or_default();
        (private, public)
    })
}

/// A 2048-bit RSA private key as PKCS#8 PEM; one per test process.
#[must_use]
pub fn rsa_key_pem() -> &'static str {
    &pair().0
}

/// The public half of `rsa_key_pem`, as SPKI PEM.
#[must_use]
pub fn rsa_public_key_pem() -> &'static str {
    &pair().1
}

/// A service-account key file for `email`, signed with `rsa_key_pem`.
#[must_use]
pub fn service_account_json(email: &str) -> String {
    serde_json::json!({
        "type": "service_account",
        "project_id": "p1",
        "private_key_id": "kid1",
        "private_key": rsa_key_pem(),
        "client_email": email,
        "client_id": "1",
        "token_uri": "https://oauth2.googleapis.com/token",
    })
    .to_string()
}
