use std::time::{Duration, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use droidless_core::{Error, OsRandom, Random, Result, Secret, Stage};
use droidless_testkit::{rsa_public_key_pem, service_account_json};
use rsa::PublicKey;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::pkcs8::DecodePublicKey;
use rsa::signature::Verifier;
use sha2::Sha256;

use super::*;

fn key() -> ServiceAccountKey {
    let json = Secret::from(service_account_json("bot@p1.iam.gserviceaccount.com"));
    ServiceAccountKey::parse(&json).unwrap()
}

fn part(text: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(text).unwrap()
}

#[derive(Debug)]
struct BrokenRandom;

impl Random for BrokenRandom {
    fn fill(&self, _bytes: &mut [u8]) -> Result<()> {
        Err(Error::new(Stage::Run, "the dice are gone").with_fix("roll again"))
    }
}

#[test]
fn assertion_verifies_with_the_public_key_and_carries_the_claims_when_signed() {
    // Arrange
    let now = UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    let scopes = ["https://www.googleapis.com/auth/androidpublisher"];
    // Act
    let signed = assertion(&key(), &scopes, now, &OsRandom).unwrap();
    // Assert
    let text = String::from_utf8(signed.expose().to_vec()).unwrap();
    let parts: Vec<&str> = text.split('.').collect();
    assert_eq!(parts.len(), 3);
    assert!(!text.contains('='));
    let header: serde_json::Value = serde_json::from_slice(&part(parts[0])).unwrap();
    assert_eq!(
        header,
        serde_json::json!({"alg": "RS256", "kid": "kid1", "typ": "JWT"})
    );
    let claims: serde_json::Value = serde_json::from_slice(&part(parts[1])).unwrap();
    assert_eq!(
        claims,
        serde_json::json!({
            "aud": "https://oauth2.googleapis.com/token",
            "exp": 1_796_043_600_u64,
            "iat": 1_796_040_000_u64,
            "iss": "bot@p1.iam.gserviceaccount.com",
            "scope": "https://www.googleapis.com/auth/androidpublisher",
        })
    );
    let public = PublicKey::from_public_key_pem(rsa_public_key_pem()).unwrap();
    let signature = Signature::try_from(part(parts[2]).as_slice()).unwrap();
    let signed_part = format!("{}.{}", parts[0], parts[1]);
    VerifyingKey::<Sha256>::new(public)
        .verify(signed_part.as_bytes(), &signature)
        .unwrap();
}

#[test]
fn assertion_joins_the_scopes_with_one_space_when_there_are_several() {
    // Arrange
    let now = UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    // Act
    let signed = assertion(&key(), &["a", "b"], now, &OsRandom).unwrap();
    // Assert
    let text = String::from_utf8(signed.expose().to_vec()).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&part(text.split('.').nth(1).unwrap())).unwrap();
    assert_eq!(claims["scope"], "a b");
}

#[test]
fn assertion_returns_the_failure_of_the_random_source_when_it_cannot_fill() {
    // Arrange
    let now = UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    // Act
    let error = assertion(&key(), &["a"], now, &BrokenRandom).unwrap_err();
    // Assert
    assert_eq!(error.to_string(), "[run] the dice are gone — roll again");
}
