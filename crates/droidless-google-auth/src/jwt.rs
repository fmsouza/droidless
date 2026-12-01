//! The signed assertion that a service account trades for an access token.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use droidless_core::{Error, Random, Result, Secret, Stage};
use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::{TryCryptoRng, TryRng};
use rsa::signature::{RandomizedSigner, SignatureEncoding};
use sha2::Sha256;

use crate::service_account::ServiceAccountKey;
use crate::token::TOKEN_URL;

/// Feeds `rsa` from a `Random`, and keeps the first failure.
#[derive(Debug)]
pub struct Rng<'a> {
    random: &'a dyn Random,
    failure: Option<Error>,
}

impl<'a> Rng<'a> {
    #[must_use]
    pub fn new(random: &'a dyn Random) -> Self {
        Self {
            random,
            failure: None,
        }
    }

    /// The first failure of the source, once.
    pub fn failed(&mut self) -> Option<Error> {
        self.failure.take()
    }
}

/// The error `Rng` gives `rsa`; the cause is kept in `Rng::failed`.
#[derive(Debug)]
pub struct RngFailed;

impl std::fmt::Display for RngFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the random source failed")
    }
}

impl std::error::Error for RngFailed {}

impl TryRng for Rng<'_> {
    type Error = RngFailed;

    fn try_next_u32(&mut self) -> core::result::Result<u32, RngFailed> {
        let mut bytes = [0_u8; 4];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> core::result::Result<u64, RngFailed> {
        let mut bytes = [0_u8; 8];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> core::result::Result<(), RngFailed> {
        self.random.fill(dst).map_err(|error| {
            self.failure.get_or_insert(error);
            RngFailed
        })
    }
}

impl TryCryptoRng for Rng<'_> {}

/// How long an assertion is valid, in seconds. Google accepts at most an hour.
const LIFETIME: u64 = 3600;

fn part(value: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(value)
}

/// The assertion for `scopes`: `header.claims.signature`, each part base64url without padding,
/// signed with RS256 by the key. The blinding of the signature draws from `random`.
pub fn assertion(
    key: &ServiceAccountKey,
    scopes: &[&str],
    now: SystemTime,
    random: &dyn Random,
) -> Result<Secret> {
    let issued = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| {
            Error::new(Stage::Run, "the system clock is before 1970")
                .with_fix("set the system clock")
        })?
        .as_secs();
    let header = serde_json::json!({"alg": "RS256", "kid": key.private_key_id, "typ": "JWT"});
    let claims = serde_json::json!({
        "aud": TOKEN_URL,
        "exp": issued.saturating_add(LIFETIME),
        "iat": issued,
        "iss": key.client_email,
        "scope": scopes.join(" "),
    });
    let mut text = format!(
        "{}.{}",
        part(header.to_string().as_bytes()),
        part(claims.to_string().as_bytes())
    );
    let signer = SigningKey::<Sha256>::new(key.rsa_key()?);
    let mut rng = Rng::new(random);
    let signed = signer.try_sign_with_rng(&mut rng, text.as_bytes());
    if let Some(failure) = rng.failed() {
        return Err(failure);
    }
    let signature = signed.map_err(|_| {
        Error::new(
            Stage::Config,
            format!("the private key of {} could not sign", key.client_email),
        )
        .with_fix("download a new key for the service account and import it")
    })?;
    text.push('.');
    text.push_str(&part(&signature.to_bytes()));
    Ok(Secret::from(text))
}

#[cfg(test)]
#[path = "jwt_test.rs"]
mod tests;
