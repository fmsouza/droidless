//! The account half of a command's context: the transport, the credential of the API calls, the
//! clients made with it, the Play client, and the app a command is for.

use std::sync::Arc;

use droidless_core::{Error, Result, Stage, quoted};
use droidless_google_auth::{
    ApiClient, Chosen, Found, Origin, SERVICE_ACCOUNT, api_credential, person,
};
use droidless_http::{Hosts, Retrying, Traced, Transport, UreqTransport};
use droidless_play::Play;
use droidless_secrets::Source;

use super::Context;

const USER_AGENT: &str = concat!("droidless/", env!("CARGO_PKG_VERSION"));
/// The longest part of a typed `--app` that its refusal quotes.
const MAX_SHOWN: usize = 200;

impl Context<'_> {
    /// The command's transport, made on the first call: the seams' or the real one; under
    /// `--verbose` it traces every attempt to the messages; the real one is retried.
    ///
    /// # Errors
    ///
    /// Fails when the hosts cannot be read from the environment.
    pub(crate) fn transport(&self) -> Result<Arc<dyn Transport>> {
        if let Some(built) = self.transport.get() {
            return Ok(Arc::clone(built));
        }
        let built = self.build_transport()?;
        Ok(Arc::clone(self.transport.get_or_init(|| built)))
    }

    /// The credential of the API calls, and where it came from; see [`api_credential`].
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when there is none or the store cannot be read, in the
    /// `config` stage when it is not a credential droidless uses, and in the `usage` stage when
    /// several developers' entries fit and no developer is given.
    pub(crate) fn credential(&self) -> Result<Chosen> {
        let developer = self.developer();
        let resolver = self.account_resolver();
        let lookup = || -> Result<Option<Found>> {
            let Some(resolved) = resolver.resolve(SERVICE_ACCOUNT, developer)? else {
                return Ok(None);
            };
            let origin = match resolved.source {
                Source::Env(_) => Origin::Environment,
                Source::File(_) => Origin::File,
                Source::Store(_) => Origin::Store,
            };
            Ok(Some(Found {
                json: resolved.secret,
                origin,
            }))
        };
        api_credential(
            self.env,
            developer,
            &lookup,
            self.transport()?,
            Arc::clone(&self.seams.clock),
            Arc::clone(&self.seams.random),
        )
    }

    /// The client of the API calls, with the credential of this developer.
    ///
    /// # Errors
    ///
    /// Fails as `credential` does.
    pub(crate) fn api(&self) -> Result<ApiClient> {
        let chosen = self.credential()?;
        Ok(ApiClient::new(
            self.transport()?,
            chosen.source,
            Arc::clone(&self.seams.clock),
        ))
    }

    /// A client with the Google Cloud login of the person at this machine, when there is one.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the login file is not one droidless reads.
    pub(crate) fn cloud_login(&self) -> Result<Option<ApiClient>> {
        let transport = self.transport()?;
        let clock = Arc::clone(&self.seams.clock);
        let login = person(
            self.env,
            Arc::clone(&transport),
            Arc::clone(&clock),
            Arc::clone(&self.seams.random),
        )?;
        Ok(login.map(|source| ApiClient::new(transport, source, clock)))
    }

    /// The Play client: the API client of `api`, waiting through the seams' sleeper.
    ///
    /// # Errors
    ///
    /// Fails as `credential` does.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the app commands of Tasks 12 to 21 call it")
    )]
    pub(crate) fn play(&self) -> Result<Play> {
        Ok(Play::new(self.api()?, Arc::clone(&self.seams.sleeper)))
    }

    /// The package name of the app the command is for, from `--app`.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when no app is given, or the one given is not a package name.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the app commands of Tasks 12 to 21 call it")
    )]
    pub(crate) fn require_app(&self) -> Result<&str> {
        let app = self.global.app.as_deref().ok_or_else(|| {
            Error::new(Stage::Usage, "which app is this for?").with_fix("pass --app <package>")
        })?;
        if !is_package(app) {
            return Err(Error::new(
                Stage::Usage,
                format!("{} is not a package name", quoted(app, MAX_SHOWN)),
            )
            .with_fix("pass the package name, such as com.example.app"));
        }
        Ok(app)
    }

    fn build_transport(&self) -> Result<Arc<dyn Transport>> {
        let (base, real): (Arc<dyn Transport>, bool) = match &self.seams.transport {
            Some(seam) => (Arc::clone(seam), false),
            None => (
                Arc::new(UreqTransport::new(Hosts::from_env(self.env)?, USER_AGENT)),
                true,
            ),
        };
        let base: Arc<dyn Transport> = if self.settings.verbose {
            Arc::new(Traced::new(
                base,
                Arc::new(self.ui.messages()),
                Arc::clone(&self.seams.clock),
            ))
        } else {
            base
        };
        // A test's script answers once: retrying it would eat the next answer.
        if real {
            Ok(Arc::new(Retrying::new(
                base,
                Arc::clone(&self.seams.sleeper),
            )))
        } else {
            Ok(base)
        }
    }
}

/// Whether `name` is a package name: two or more parts joined by dots, each a letter followed by
/// letters, digits or underscores (`^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+$`).
fn is_package(name: &str) -> bool {
    let mut parts = 0;
    for part in name.split('.') {
        let mut chars = part.chars();
        if !chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
            || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return false;
        }
        parts += 1;
    }
    parts >= 2
}

#[cfg(test)]
#[path = "api_test.rs"]
mod tests;
