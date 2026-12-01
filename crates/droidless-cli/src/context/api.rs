//! The account half of a command's context: the transport, the credential of the API calls, the
//! clients made with it, the Play client, and the app a command is for.

use std::path::PathBuf;
use std::sync::Arc;

use droidless_core::{Error, Result, Stage, quoted};
use droidless_google_auth::{
    ApiClient, Chosen, Found, Origin, SERVICE_ACCOUNT, api_credential, person,
};
use droidless_http::{Hosts, Retrying, Traced, Transport, UreqTransport};
use droidless_manifest::{AppFile, PLAY_DIR, load_app, load_project, package_conflict};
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
    pub(crate) fn play(&self) -> Result<Play> {
        Ok(Play::new(self.api()?, Arc::clone(&self.seams.sleeper)))
    }

    /// The package name of the app the command is for: `--app`, else the `package` of
    /// `droidless.yml`, else the one of `play/app.yml`. Found once.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when no app is given or the one found is not a package name, and
    /// in the `config` stage when a file cannot be read or the two name different packages.
    pub(crate) fn require_app(&self) -> Result<&str> {
        if let Some(app) = self.app.get() {
            return Ok(app);
        }
        let found = self.find_app()?;
        Ok(self.app.get_or_init(|| found))
    }

    /// The app of `require_app`, which must also be the one `play/app.yml` is for: a listing
    /// pushed to the wrong app is the costliest mistake a store command can make.
    ///
    /// # Errors
    ///
    /// Fails as `require_app` does, and in the `usage` stage when `--app` is given and `app`
    /// names another package.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "store pull and push (Tasks 13 and 14) read it")
    )]
    pub(crate) fn listing_app(&self, app: Option<&AppFile>) -> Result<String> {
        let wanted = self.require_app()?;
        if self.global.app.is_some()
            && let Some(file) = app.and_then(|app| app.package.as_deref())
            && file != wanted
        {
            let (file, wanted) = (quoted(file, MAX_SHOWN), quoted(wanted, MAX_SHOWN));
            return Err(Error::new(
                Stage::Usage,
                format!("play/app.yml is for {file}, not {wanted}"),
            )
            .with_fix(format!(
                "pass --app {file}, or change package in play/app.yml"
            )));
        }
        Ok(wanted.to_owned())
    }

    /// Refuses `--config`: overlays are not read yet, and one silently ignored could pick the
    /// wrong app. Every store command asks first.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when `--config` is given.
    pub(crate) fn require_no_overlay(&self) -> Result<()> {
        if self.global.config.is_some() {
            return Err(Error::new(Stage::Usage, "overlays are not read yet")
                .with_fix("run the command in the app's project, or pass --project"));
        }
        Ok(())
    }

    /// The project directory: `--project`, else the current one.
    pub(crate) fn project_dir(&self) -> PathBuf {
        self.global
            .project
            .clone()
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// The directory of the listing: `play/` in the project.
    pub(crate) fn play_dir(&self) -> PathBuf {
        self.project_dir().join(PLAY_DIR)
    }

    fn find_app(&self) -> Result<String> {
        let found = match self.global.app.as_deref() {
            Some(app) => app.to_owned(),
            None => self.app_from_files()?,
        };
        if !is_package(&found) {
            return Err(Error::new(
                Stage::Usage,
                format!("{} is not a package name", quoted(&found, MAX_SHOWN)),
            )
            .with_fix("pass the package name, such as com.example.app"));
        }
        Ok(found)
    }

    /// The package `droidless.yml` or `play/app.yml` names.
    fn app_from_files(&self) -> Result<String> {
        let project = load_project(&self.project_dir())?;
        let app = load_app(&self.play_dir())?;
        if let Some((from_project, from_app)) = package_conflict(project.as_ref(), app.as_ref()) {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "droidless.yml is for {} but play/app.yml is for {}",
                    quoted(&from_project, MAX_SHOWN),
                    quoted(&from_app, MAX_SHOWN)
                ),
            )
            .with_fix("make both name the same package"));
        }
        project
            .and_then(|project| project.package)
            .or_else(|| app.and_then(|app| app.package))
            .ok_or_else(|| {
                Error::new(Stage::Usage, "which app is this for?").with_fix(
                    "pass --app <package>, or set package in droidless.yml or play/app.yml",
                )
            })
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
