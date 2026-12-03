//! The Play Console session: droidless's own browser profile under the data directory, the file
//! beside it that says which developer accounts the sign-in reaches, and the `Console` a command
//! drives through a browser started on that profile.
//!
//! The profile holds the sign-in; droidless never reads its cookies. The file is droidless's own,
//! so `auth status` answers without starting a browser.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_browser::{Browser, BrowserPath, LaunchOptions, Page};
use droidless_core::{
    Clock, Error, Interaction, Messages, ProcessRunner, Random, Result, Secret, Sleeper, Stage, fs,
    rfc3339,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::page_console::{SIGN_IN_HOST, challenge, host};
use crate::{Console, Control, PageConsole, Rpc};

/// The browser's profile directory, under the data directory.
const PROFILE: &str = "console-profile";

/// The session file, under the data directory.
const FILE: &str = "console-session.json";

/// Where `auth login` opens the Console; Google sends a browser that is not signed in to its
/// sign-in first.
const CONSOLE: &str = "https://play.google.com/console?hl=en";

/// The Console's host, whose developer pages a sign-in ends on.
const CONSOLE_HOST: &str = "play.google.com";

/// What the user is told when a visible browser opens for them to sign in.
const SIGN_IN_LINE: &str = "Sign in to Google in the browser droidless opened; it closes by itself";

/// How long a headless browser has to land on a developer page or on Google's sign-in.
const OPEN_WAIT: Duration = Duration::from_secs(60);

/// How long the user has to sign in, in a visible browser.
const SIGN_IN_WAIT: Duration = Duration::from_secs(600);

/// How often the page's address is read during a wait.
const POLL: Duration = Duration::from_millis(500);

/// The fix for a session that does not reach the Console.
const LOGIN_AGAIN: &str = "run droidless auth login again";

/// The notice the Console shows once a save is done. A placeholder until the research
/// document's "Forms" records the Console's own.
const SAVED: Control = Control {
    name: "saved notice",
    selectors: &["[role=status]"],
};

/// The browser's profile directory under `data`.
#[must_use]
pub fn profile_dir(data: &Path) -> PathBuf {
    data.join(PROFILE)
}

/// The session file under `data`.
#[must_use]
pub fn session_file(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// Removes the profile and the session file under `data`; whether either was there.
///
/// # Errors
///
/// Fails when either cannot be removed.
pub fn remove_session(data: &Path) -> Result<bool> {
    let profile = fs::remove_tree(&profile_dir(data))?;
    let file = fs::remove(&session_file(data))?;
    Ok(profile || file)
}

/// A developer account the session reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeveloperRef {
    pub id: String,
    /// The account's name, empty when the Console has not given it.
    pub name: String,
}

/// What droidless keeps about the session: the developer accounts it reaches, when it was signed
/// in and when it last worked, each as RFC 3339.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionFile {
    pub developers: Vec<DeveloperRef>,
    pub signed_in: String,
    pub last_worked: Option<String>,
}

impl SessionFile {
    /// The session file under `data`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when it cannot be read or is not a session file.
    pub fn read(data: &Path) -> Result<Option<Self>> {
        let path = session_file(data);
        let Some(bytes) = fs::read_optional(&path)? else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes).map(Some).map_err(|_| {
            Error::new(
                Stage::WebSession,
                format!("{} is not a session file droidless wrote", path.display()),
            )
            .with_fix(LOGIN_AGAIN)
        })
    }

    /// Writes it as the session file under `data`, in one step.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn write(&self, data: &Path, random: &dyn Random) -> Result<()> {
        let path = session_file(data);
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|source| {
            Error::new(
                Stage::Run,
                format!("cannot write {}: {source}", path.display()),
            )
            .with_fix("report it as a droidless bug")
        })?;
        bytes.push(b'\n');
        fs::write_atomic(&path, &bytes, random)
    }
}

/// Starts the browser on the session's profile at a URL, headless or not, and gives its page.
pub(crate) type Launch<'a> = dyn FnMut(&str, bool) -> Result<Box<dyn Page>> + 'a;

/// Where a headless browser landed.
enum Landed {
    Developer,
    SignIn,
}

/// The Play Console of one developer account, in a browser started on the session's profile.
/// Dropped, it closes the browser.
pub struct Session {
    developer: String,
    /// `None` only once closed.
    console: Option<PageConsole<Box<dyn Page>>>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("developer", &self.developer)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Starts the browser at `path`, headless, on the profile under `data`, at `developer`'s
    /// app list. When Google asks to sign in, it is refused under `--no-input` or without a
    /// terminal; otherwise the browser is started visibly for the user to sign in, `messages`
    /// says so, and once a developer page shows it is started headless again.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when Google asks to sign in and no one can, when the user does not
    /// sign in within 10 minutes, or when the Console does not open in 60 s; and as
    /// [`Browser::launch`] does.
    #[expect(
        clippy::too_many_arguments,
        reason = "the browser, the profile, the developer, who may be asked, and the time seams"
    )]
    pub fn open(
        runner: &dyn ProcessRunner,
        path: &BrowserPath,
        data: &Path,
        developer: &str,
        interaction: Interaction,
        messages: Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<Session> {
        let profile = profile_dir(data);
        fs::create_private_dir(&profile)?;
        let mut launch = launcher(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
        );
        Self::open_with(
            &mut launch,
            developer,
            interaction,
            &messages,
            clock,
            sleeper,
        )
    }

    /// Starts the browser at `path`, visibly, on the profile under `data` (made private first), at
    /// the Console; waits up to 10 minutes for the user to sign in and reach a developer page;
    /// closes the browser and writes the session file with that developer.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when no developer page shows within 10 minutes, when the profile
    /// or the file cannot be written, and as [`Browser::launch`] does.
    pub fn login(
        runner: &dyn ProcessRunner,
        path: &BrowserPath,
        data: &Path,
        random: &dyn Random,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<SessionFile> {
        let profile = profile_dir(data);
        let mut launch = launcher(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
        );
        Self::login_with(&mut launch, data, random, messages, clock, sleeper)
    }

    /// The session of `developer` on a page already open at the Console.
    #[must_use]
    pub fn with_page(
        page: Box<dyn Page>,
        developer: &str,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Session {
        Session {
            developer: developer.to_owned(),
            console: Some(PageConsole::new(
                page,
                developer.to_owned(),
                SAVED,
                clock,
                sleeper,
            )),
        }
    }

    /// Closes the browser.
    ///
    /// # Errors
    ///
    /// Fails when the browser cannot be killed.
    pub fn close(mut self) -> Result<()> {
        match self.console.take() {
            Some(console) => console.close(),
            None => Ok(()),
        }
    }

    /// [`Session::open`], with the browser started by `launch`.
    pub(crate) fn open_with(
        launch: &mut Launch<'_>,
        developer: &str,
        interaction: Interaction,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<Session> {
        let url =
            format!("https://{CONSOLE_HOST}/console/u/0/developers/{developer}/app-list?hl=en");
        let mut page = launch(&url, true)?;
        if let Landed::SignIn = landed(&mut *page, &*clock, &*sleeper)? {
            shut(page);
            if interaction.no_input || !interaction.terminal {
                return Err(challenge());
            }
            let mut visible = launch(&url, false)?;
            messages.line(SIGN_IN_LINE);
            let signed_in = signed_in(&mut *visible, &*clock, &*sleeper);
            let closed = visible.close();
            signed_in?;
            closed?;
            page = launch(&url, true)?;
            if let Landed::SignIn = landed(&mut *page, &*clock, &*sleeper)? {
                shut(page);
                return Err(challenge());
            }
        }
        Ok(Self::with_page(page, developer, clock, sleeper))
    }

    /// [`Session::login`], with the browser started by `launch`.
    pub(crate) fn login_with(
        launch: &mut Launch<'_>,
        data: &Path,
        random: &dyn Random,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<SessionFile> {
        fs::create_private_dir(&profile_dir(data))?;
        let mut page = launch(CONSOLE, false)?;
        messages.line(SIGN_IN_LINE);
        let reached = signed_in(&mut *page, &*clock, &*sleeper);
        let closed = page.close();
        let id = reached?;
        closed?;
        let file = SessionFile {
            developers: vec![DeveloperRef {
                id,
                name: String::new(),
            }],
            signed_in: rfc3339(clock.now()),
            last_worked: None,
        };
        file.write(data, random)?;
        Ok(file)
    }

    fn console(&mut self) -> Result<&mut PageConsole<Box<dyn Page>>> {
        self.console.as_mut().ok_or_else(|| {
            Error::new(Stage::Run, "the Play Console session is closed")
                .with_fix("report it as a droidless bug")
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(console) = self.console.take() {
            // A browser that does not close is killed by the page's own drop.
            let _ = console.close();
        }
    }
}

impl Console for Session {
    fn developer(&self) -> &str {
        &self.developer
    }

    fn read(&mut self, rpc: &Rpc) -> Result<Value> {
        self.console()?.read(rpc)
    }

    fn open(&mut self, path: &str) -> Result<()> {
        self.console()?.open(path)
    }

    fn fill(&mut self, control: &Control, text: &str) -> Result<()> {
        self.console()?.fill(control, text)
    }

    fn fill_secret(&mut self, control: &Control, text: &Secret) -> Result<()> {
        self.console()?.fill_secret(control, text)
    }

    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()> {
        self.console()?.set_checked(control, on)
    }

    fn press(&mut self, control: &Control) -> Result<()> {
        self.console()?.press(control)
    }

    fn present(&mut self, control: &Control) -> Result<Option<usize>> {
        self.console()?.present(control)
    }

    fn wait_saved(&mut self) -> Result<()> {
        self.console()?.wait_saved()
    }

    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf> {
        self.console()?.download(control, dir)
    }
}

/// Starts the real browser at `path` on `profile`.
fn launcher<'a>(
    runner: &'a dyn ProcessRunner,
    path: &'a BrowserPath,
    profile: &'a Path,
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
) -> impl FnMut(&str, bool) -> Result<Box<dyn Page>> + 'a {
    move |url, headless| {
        let options = LaunchOptions {
            profile: profile.to_path_buf(),
            headless,
            url: url.to_owned(),
        };
        let browser = Browser::launch(
            runner,
            path,
            &options,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
        )?;
        Ok(Box::new(browser.into_page()?) as Box<dyn Page>)
    }
}

/// Closes a page droidless is done with; one that does not close is killed by its drop.
fn shut(page: Box<dyn Page>) {
    let _ = page.close();
}

/// Reads the page's address until it is a developer page or Google's sign-in, for up to 60 s.
fn landed(page: &mut dyn Page, clock: &dyn Clock, sleeper: &dyn Sleeper) -> Result<Landed> {
    let start = clock.monotonic();
    loop {
        let url = page.url()?;
        if developer_of(&url).is_some() {
            return Ok(Landed::Developer);
        }
        if host(&url) == Some(SIGN_IN_HOST) {
            return Ok(Landed::SignIn);
        }
        if clock.monotonic().saturating_sub(start) >= OPEN_WAIT {
            return Err(Error::new(
                Stage::WebSession,
                format!("the Play Console did not open in {} s", OPEN_WAIT.as_secs()),
            )
            .with_fix(LOGIN_AGAIN));
        }
        sleeper.sleep(POLL);
    }
}

/// Reads the page's address until it is a developer page, for up to 10 minutes, and gives the
/// developer's ID.
fn signed_in(page: &mut dyn Page, clock: &dyn Clock, sleeper: &dyn Sleeper) -> Result<String> {
    let start = clock.monotonic();
    loop {
        let url = page.url()?;
        if let Some(id) = developer_of(&url) {
            return Ok(id.to_owned());
        }
        if clock.monotonic().saturating_sub(start) >= SIGN_IN_WAIT {
            return Err(Error::new(
                Stage::WebSession,
                format!(
                    "no Play Console developer page opened in {} minutes",
                    SIGN_IN_WAIT.as_secs() / 60
                ),
            )
            .with_fix("run droidless auth login again, and sign in within 10 minutes"));
        }
        sleeper.sleep(POLL);
    }
}

/// The developer ID of a Console developer page, `https://play.google.com/console/u/N/developers/ID/…`.
fn developer_of(url: &str) -> Option<&str> {
    if host(url) != Some(CONSOLE_HOST) {
        return None;
    }
    let (_, rest) = url.split_once("://")?;
    let path = rest.get(rest.find('/')?..)?;
    let rest = path.strip_prefix("/console/u/")?;
    let (user, rest) = rest.split_once('/')?;
    let rest = rest.strip_prefix("developers/")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let id = rest.get(..end)?;
    (digits(user) && digits(id)).then_some(id)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
#[path = "session_test.rs"]
mod tests;
