//! The account half of a command's context: the transport, the credential of the API calls, the
//! clients made with it, the Play client, and the app a command is for.

use std::path::PathBuf;
use std::sync::Arc;

use droidless_core::{Error, Result, Stage, quoted};
use droidless_google_auth::{
    ApiClient, Chosen, Found, Origin, SERVICE_ACCOUNT, api_credential, person,
};
use droidless_http::{Hosts, Retrying, Traced, Transport, UreqTransport};
use droidless_manifest::{AppFile, PLAY_DIR, load_app, package_conflict};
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
        let developer = self.developer()?;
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

    /// The app of `require_app` when one is known; `None` only when there is no `--app` and
    /// neither `droidless.yml` nor `play/app.yml` names a package. Found once.
    ///
    /// # Errors
    ///
    /// Fails as `require_app` does, but for the missing app: a package that is not a package
    /// name, or files that name two packages, are refused.
    pub(crate) fn known_app(&self) -> Result<Option<&str>> {
        if let Some(app) = self.app.get() {
            return Ok(Some(app));
        }
        let Some(found) = self.find_known_app()? else {
            return Ok(None);
        };
        Ok(Some(self.app.get_or_init(|| found)))
    }

    /// The app of `require_app`, which must also be the one `play/app.yml` is for: a listing
    /// pushed to the wrong app is the costliest mistake a store command can make.
    ///
    /// # Errors
    ///
    /// Fails as `require_app` does, and in the `usage` stage when `--app` is given and `app`
    /// names another package.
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

    /// The project directory: with `--config`, the overlay's project in its work copy; else
    /// `--project`, else the current one.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the overlay cannot be read.
    pub(crate) fn project_dir(&self) -> Result<PathBuf> {
        if let (Some(work), Some(overlay)) = (self.work_copy()?, self.overlay()?) {
            return Ok(overlay
                .dir
                .components()
                .filter(|part| !matches!(part, std::path::Component::CurDir))
                .fold(work, |path, part| path.join(part)));
        }
        Ok(self
            .global
            .project
            .clone()
            .unwrap_or_else(|| PathBuf::from(".")))
    }

    /// The directory of the listing: `play/` beside the overlay with `--config` (D4), else in
    /// the project.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the overlay cannot be read.
    pub(crate) fn play_dir(&self) -> Result<PathBuf> {
        if let Some(overlay) = self.overlay()? {
            let beside = overlay
                .file
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));
            return Ok(beside.join(PLAY_DIR));
        }
        Ok(self.project_dir()?.join(PLAY_DIR))
    }

    fn find_app(&self) -> Result<String> {
        self.find_known_app()?.ok_or_else(|| {
            Error::new(Stage::Usage, "which app is this for?")
                .with_fix("pass --app <package>, or set package in droidless.yml or play/app.yml")
        })
    }

    /// `--app`, else the package the files name, checked to be a package name; `None` when
    /// neither gives one.
    fn find_known_app(&self) -> Result<Option<String>> {
        let found = match self.global.app.as_deref() {
            Some(app) => app.to_owned(),
            None => match self.app_from_files()? {
                Some(app) => app,
                None => return Ok(None),
            },
        };
        refuse_non_package(&found)?;
        Ok(Some(found))
    }

    /// The package `droidless.yml` or `play/app.yml` names, if either does.
    fn app_from_files(&self) -> Result<Option<String>> {
        let project = self.project_file()?;
        let app = load_app(&self.play_dir()?)?;
        if let Some((from_project, from_app)) = package_conflict(project, app.as_ref()) {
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
        Ok(project
            .and_then(|project| project.package.clone())
            .or_else(|| app.and_then(|app| app.package)))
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

/// Refuses `name` unless it is a package name.
///
/// # Errors
///
/// Fails in the `usage` stage when `name` is not a package name.
pub(crate) fn refuse_non_package(name: &str) -> Result<()> {
    if is_package(name) {
        return Ok(());
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not a package name", quoted(name, MAX_SHOWN)),
    )
    .with_fix("pass the package name, such as com.example.app"))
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
