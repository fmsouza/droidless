//! The Play Console half of a command's context: the session a `[web]` step drives, its file,
//! and the time it last worked.

use std::sync::Arc;

use droidless_browser::{TraceSink, check_session_system, find_browser};
use droidless_console::{Console, Session, SessionFile};
use droidless_core::{Result, rfc3339};
use droidless_store::WebStep;

use super::Context;

/// What opens the Play Console session in place of a browser: the tests' `ScriptedConsole`.
#[derive(Clone)]
pub(crate) struct ConsoleSeam(Arc<dyn Fn() -> Result<Box<dyn Console>> + Send + Sync>);

impl ConsoleSeam {
    #[cfg(test)]
    pub(crate) fn new(open: impl Fn() -> Result<Box<dyn Console>> + Send + Sync + 'static) -> Self {
        Self(Arc::new(open))
    }
}

impl std::fmt::Debug for ConsoleSeam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsoleSeam").finish_non_exhaustive()
    }
}

impl Context<'_> {
    /// The Play Console session's file, or `None` when no session is held.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when the file cannot be read or is not a session file.
    pub(crate) fn console_session(&self) -> Result<Option<SessionFile>> {
        SessionFile::read(&self.dirs.data)
    }

    /// The Play Console of the command's developer, through the session. A command registered as
    /// never prompting opens it under `--no-input`, so a sign-in Google asks for is refused, never
    /// shown. Once the command succeeds, `finish` records that the session worked.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage with the step's checklist when no session is held, and as
    /// [`Session::open`] does.
    pub(crate) fn console(&mut self, step: &WebStep) -> Result<Box<dyn Console>> {
        if self.console_session()?.is_none() {
            return Err(step.refusal("this step"));
        }
        let developer = self.require_developer()?.to_owned();
        let console = self.open_console(&developer)?;
        self.console_opened = true;
        Ok(console)
    }

    /// Opens the Play Console session of `developer`: the seam's, or a browser on the profile.
    ///
    /// # Errors
    ///
    /// As [`Session::open`].
    pub(crate) fn open_console(&self, developer: &str) -> Result<Box<dyn Console>> {
        if let Some(seam) = &self.seams.console {
            return (seam.0)();
        }
        check_session_system(self.seams.platform.os)?;
        let browser = find_browser(self.env)?;
        let session = Session::open(
            &*self.seams.runner,
            &browser,
            &self.dirs.data,
            developer,
            self.settings.interaction,
            self.ui.messages(),
            Arc::clone(&self.seams.clock),
            Arc::clone(&self.seams.sleeper),
            self.cdp_trace(),
        )?;
        Ok(Box::new(session))
    }

    /// Where the browser's DevTools exchange is traced: the command's messages under `--verbose`,
    /// as the API's requests are, and nowhere otherwise.
    pub(crate) fn cdp_trace(&self) -> Option<Arc<dyn TraceSink>> {
        self.settings
            .verbose
            .then(|| Arc::new(self.ui.messages()) as Arc<dyn TraceSink>)
    }

    /// Records now as the time the session last worked, and gives the file; `None` when no
    /// session is held any more.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or written.
    pub(crate) fn console_worked(&self) -> Result<Option<SessionFile>> {
        let Some(mut file) = self.console_session()? else {
            return Ok(None);
        };
        file.last_worked = Some(rfc3339(self.seams.clock.now()));
        file.write(&self.dirs.data, &*self.seams.random)?;
        Ok(Some(file))
    }
}

#[cfg(test)]
#[path = "console_test.rs"]
mod tests;
