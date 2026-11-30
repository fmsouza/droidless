//! How droidless gets a Google access token: the service-account key, its signed assertion and a
//! token cache.

mod external_account;
mod jwt;
mod service_account;
mod token;
mod user;

pub use external_account::{ExternalAccount, ExternalAccountSource};
pub use jwt::{Rng, RngFailed, assertion};
pub use service_account::{ServiceAccountKey, ServiceAccountSource};
pub use token::{
    AccessToken, CREDENTIAL_MAX, Cached, Identity, TOKEN_URL, TokenSource, oauth_refusal,
};
pub use user::person;
