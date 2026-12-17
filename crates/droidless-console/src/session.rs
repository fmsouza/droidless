//! The Play Console session: droidless's own browser profile under the data directory, the file
//! beside it that says which developer accounts the sign-in reaches, and the `Console` a command
//! drives through a browser started on that profile.
//!
//! The profile holds the sign-in. The read script droidless injects uses the `SAPISID` cookie
//! inside the page to build the Authorization header; droidless's program never receives the
//! cookie or the hash. The file is droidless's own, so `auth status` answers without starting a
//! browser.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_browser::{Browser, BrowserPath, LaunchOptions, Page, TraceSink, run_window};
use droidless_core::{
    Clock, Error, Interaction, Messages, ProcessRunner, Random, Result, Secret, Sleeper, Stage, fs,
    rfc3339,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::page_console::{SIGN_IN_HOST, challenge, host};
use crate::rpc::CONSOLE_FIX;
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
const SIGN_IN_LINE: &str = "Sign in to Google in the browser droidless opened, then quit the \
                            browser once the Play Console shows";

/// How long a headless browser has to land on a developer page or on Google's sign-in.
const OPEN_WAIT: Duration = Duration::from_secs(60);

/// How often the page's address is read during a wait.
const POLL: Duration = Duration::from_millis(500);

/// What marks the script that reads the developer list, for a test's `ScriptedPage`.
pub(crate) const DEVELOPERS: &str = "droidless: developers";

/// The marker of the wait for a page's page data.
pub(crate) const PAGE_DATA: &str = "droidless: page data";

/// Whether the page's page data has arrived. The Console sends it in a meta tag at the end of a
/// page over a megabyte long, so the picker's address shows well before it.
const PAGE_DATA_JS: &str = r#"(() => {
  const meta = document.querySelector('meta.initialChunks[itemprop="startupData"]');
  return meta !== null || Boolean(window.serializedInitialChunks && window.serializedInitialChunks.startupData);
})()"#;

/// The fix for a session that does not reach the Console.
const LOGIN_AGAIN: &str = "run droidless auth login again";

/// The notice the Console shows once a save is done: a panel of the snackbar host every page
/// has. Not yet seen after a save (the research document's "Forms"), so the read-back after a
/// save is what decides whether it took.
const SAVED: Control = Control {
    name: "saved notice",
    selectors: &["material-snackbar-panel"],
};

/// The developer picker, whose page data lists every developer account the sign-in reaches.
const PICKER: &str = "https://play.google.com/console/u/0/developers/?hl=en";

/// What the page the picker's address shows says about developers: `list`, the picker's
/// developer list (`startupData["4"]`), and `page`, a developer page's own path
/// (`startupData["1"]["1"]`, `/console/u/{n}/developers/{dev}`); each null when absent. An account
/// that reaches one developer may be sent past the picker to that developer's page. The page data
/// is the `startupData` meta tag's content, where the Console has kept it since 2026-12, or the
/// older `window.serializedInitialChunks`.
const DEVELOPER_LIST_JS: &str = r#"(() => {
  let data = null;
  try {
    const meta = document.querySelector('meta.initialChunks[itemprop="startupData"]');
    const text = meta ? meta.getAttribute("content") : window.serializedInitialChunks.startupData;
    data = JSON.parse(text);
  } catch (e) { data = null; }
  const list = data && Array.isArray(data["4"]) ? data["4"] : null;
  const page = data && data["1"] && typeof data["1"]["1"] === "string" ? data["1"]["1"] : null;
  return {list, page};
})()"#;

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

/// Starts the browser headless on the session's profile at a URL, with the DevTools pipe, and
/// gives its page.
pub(crate) type Launch<'a> = dyn FnMut(&str) -> Result<Box<dyn Page>> + 'a;

/// Starts the browser visibly on the session's profile at a URL, without the DevTools pipe, which
/// Google refuses a sign-in in, and waits until the user quits it.
pub(crate) type Window<'a> = dyn FnMut(&str) -> Result<()> + 'a;

/// Where a headless browser landed: a developer page, with its developer's ID, the developer
/// picker, or Google's sign-in.
#[derive(Debug)]
enum Landed {
    Developer(String),
    /// The developer picker: the sign-in reaches several developer accounts, or not the one asked
    /// for.
    Picker,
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
    /// terminal; otherwise the browser is started visibly, without the DevTools pipe, for the user
    /// to sign in, `messages` says so, and once the user quits it it is started headless again.
    /// Then the developer picker's page data says which developer accounts the sign-in reaches
    /// (read where it stands when the app list sent it to the picker), and the page goes back to
    /// the app list. On any failure the browser is closed.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when Google asks to sign in and no one can, when Google still asks
    /// after the user quits the browser, when the user does not quit it within 10 minutes, when
    /// the Console does not open in 60 s, when the sign-in does not reach `developer` (the cause
    /// names those it reaches), or when the picker has no developer list; and as
    /// [`Browser::launch`] does.
    #[expect(
        clippy::too_many_arguments,
        reason = "the browser, the profile, the developer, who may be asked, the time seams and the trace"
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
        trace: Option<Arc<dyn TraceSink>>,
    ) -> Result<Session> {
        let profile = profile_dir(data);
        fs::ensure_private_dir(&profile)?;
        let mut launch = launcher(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
            trace,
        );
        let mut window = windower(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
        );
        Self::open_with(
            &mut launch,
            &mut window,
            developer,
            interaction,
            &messages,
            clock,
            sleeper,
        )
    }

    /// Starts the browser at `path`, visibly and without the DevTools pipe, on the profile under
    /// `data` (made private first), at the Console; waits up to 10 minutes for the user to sign in
    /// and quit it; then starts it headless at the Console and writes the session file with every
    /// developer account the developer picker's page data lists, the one it lands on first. A
    /// sign-in that reaches several developers lands on the picker, whose own list is written.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage when the user does not quit the browser within 10 minutes, when
    /// the headless browser lands on Google's sign-in or on neither page within 60 s, when the
    /// picker has no developer list, when the profile or the file cannot be written, and as
    /// [`Browser::launch`] does.
    #[expect(
        clippy::too_many_arguments,
        reason = "the browser, the profile, the randomness, the messages, the time seams and the trace"
    )]
    pub fn login(
        runner: &dyn ProcessRunner,
        path: &BrowserPath,
        data: &Path,
        random: &dyn Random,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
        trace: Option<Arc<dyn TraceSink>>,
    ) -> Result<SessionFile> {
        let profile = profile_dir(data);
        let mut launch = launcher(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
            trace,
        );
        let mut window = windower(
            runner,
            path,
            &profile,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
        );
        Self::login_with(
            &mut launch,
            &mut window,
            data,
            random,
            messages,
            clock,
            sleeper,
        )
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

    /// [`Session::open`], with the headless browser started by `launch` and the visible one by
    /// `window`.
    pub(crate) fn open_with(
        launch: &mut Launch<'_>,
        window: &mut Window<'_>,
        developer: &str,
        interaction: Interaction,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<Session> {
        let url =
            format!("https://{CONSOLE_HOST}/console/u/0/developers/{developer}/app-list?hl=en");
        let page = launch(&url)?;
        let (mut page, mut landing) = on_page(page, |page| landed(page, &*clock, &*sleeper))?;
        if let Landed::SignIn = landing {
            shut(page);
            if interaction.no_input || !interaction.terminal {
                return Err(challenge());
            }
            messages.line(SIGN_IN_LINE);
            window(&url)?;
            page = launch(&url)?;
            (page, landing) = on_page(page, |page| landed(page, &*clock, &*sleeper))?;
            if let Landed::SignIn = landing {
                shut(page);
                return Err(challenge());
            }
        }
        let (page, ()) = on_page(page, |page| {
            // The developer's own page sends a sign-in that does not reach it to the picker.
            let reached = match landing {
                Landed::Picker => listed(page)?,
                Landed::Developer(_) | Landed::SignIn => developers(page)?,
            };
            if !reached.iter().any(|reached| reached.id == developer) {
                return Err(not_reached(developer, &reached));
            }
            page.navigate(&url)
        })?;
        Ok(Self::with_page(page, developer, clock, sleeper))
    }

    /// [`Session::login`], with the headless browser started by `launch` and the visible one by
    /// `window`.
    pub(crate) fn login_with(
        launch: &mut Launch<'_>,
        window: &mut Window<'_>,
        data: &Path,
        random: &dyn Random,
        messages: &Messages,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<SessionFile> {
        fs::ensure_private_dir(&profile_dir(data))?;
        messages.line(SIGN_IN_LINE);
        window(CONSOLE)?;
        let page = launch(CONSOLE)?;
        let (page, landing) = on_page(page, |page| landed(page, &*clock, &*sleeper))?;
        let id = match landing {
            Landed::Developer(id) => Some(id),
            Landed::Picker => None,
            Landed::SignIn => {
                shut(page);
                return Err(Error::new(
                    Stage::WebSession,
                    "the sign-in was not finished before the browser was quit",
                )
                .with_fix(
                    "run droidless auth login and quit the browser only once the Play Console \
                     shows",
                ));
            }
        };
        let reached = match id {
            // On the picker the list is the page's own; it must name someone.
            None => {
                let (page, reached) = on_page(page, |page| {
                    let reached = listed(page)?;
                    if reached.is_empty() {
                        return Err(Error::new(
                            Stage::ConsoleShape,
                            "the Console's developer picker lists no developer account",
                        )
                        .with_fix(CONSOLE_FIX));
                    }
                    Ok(reached)
                })?;
                page.close()?;
                reached
            }
            Some(id) => {
                let (page, mut reached) = on_page(page, developers)?;
                page.close()?;
                let landed_on = match reached.iter().position(|reached| reached.id == id) {
                    Some(at) => reached.remove(at),
                    None => DeveloperRef {
                        id,
                        name: String::new(),
                    },
                };
                reached.insert(0, landed_on);
                reached
            }
        };
        let file = SessionFile {
            developers: reached,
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

    fn enter(&mut self, control: &Control, text: &str) -> Result<()> {
        self.console()?.enter(control, text)
    }

    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()> {
        self.console()?.set_checked(control, on)
    }

    fn set_checked_labelled(&mut self, control: &Control, label: &str, on: bool) -> Result<()> {
        self.console()?.set_checked_labelled(control, label, on)
    }

    fn pick(&mut self, control: &Control, label_end: &str) -> Result<()> {
        self.console()?.pick(control, label_end)
    }

    fn press(&mut self, control: &Control) -> Result<()> {
        self.console()?.press(control)
    }

    fn present(&mut self, control: &Control) -> Result<Option<usize>> {
        self.console()?.present(control)
    }

    fn text(&mut self, control: &Control) -> Result<String> {
        self.console()?.text(control)
    }

    fn wait_for(&mut self, control: &Control) -> Result<usize> {
        self.console()?.wait_for(control)
    }

    fn wait_gone(&mut self, control: &Control) -> Result<()> {
        self.console()?.wait_gone(control)
    }

    fn wait_saved(&mut self) -> Result<bool> {
        self.console()?.wait_saved()
    }

    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf> {
        self.console()?.download(control, dir)
    }
}

/// Starts the real browser at `path` on `profile`, headless, with the DevTools pipe, tracing the
/// exchange to `trace` when it is given.
fn launcher<'a>(
    runner: &'a dyn ProcessRunner,
    path: &'a BrowserPath,
    profile: &'a Path,
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
    trace: Option<Arc<dyn TraceSink>>,
) -> impl FnMut(&str) -> Result<Box<dyn Page>> + 'a {
    move |url| {
        let options = LaunchOptions {
            profile: profile.to_path_buf(),
            headless: true,
            url: url.to_owned(),
        };
        let browser = Browser::launch_traced(
            runner,
            path,
            &options,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
            trace.clone(),
        )?;
        Ok(Box::new(browser.into_page()?) as Box<dyn Page>)
    }
}

/// Starts the real browser at `path` on `profile`, visibly, without the DevTools pipe, and waits
/// until the user quits it.
fn windower<'a>(
    runner: &'a dyn ProcessRunner,
    path: &'a BrowserPath,
    profile: &'a Path,
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
) -> impl FnMut(&str) -> Result<()> + 'a {
    move |url| run_window(runner, path, profile, url, &*clock, &*sleeper)
}

/// Closes a page droidless is done with; one that does not close is killed by its drop.
fn shut(page: Box<dyn Page>) {
    let _ = page.close();
}

/// Runs `step` on `page` and gives the page back with its result; on an error the page is
/// closed, so its browser is asked to quit rather than killed.
fn on_page<T>(
    mut page: Box<dyn Page>,
    step: impl FnOnce(&mut dyn Page) -> Result<T>,
) -> Result<(Box<dyn Page>, T)> {
    match step(&mut *page) {
        Ok(value) => Ok((page, value)),
        Err(error) => {
            shut(page);
            Err(error)
        }
    }
}

/// The developer accounts the sign-in reaches, from the picker page's data. When the picker has
/// no list, as when it sends an account that reaches one developer to that developer's page, it
/// is that one developer, named by the page's address or its page data, without a name.
fn developers(page: &mut dyn Page) -> Result<Vec<DeveloperRef>> {
    page.navigate(PICKER)?;
    listed(page)
}

/// The developer accounts the page the browser is on lists, as [`developers`] reads them.
fn listed(page: &mut dyn Page) -> Result<Vec<DeveloperRef>> {
    let url = page.url()?;
    if host(&url) == Some(SIGN_IN_HOST) {
        return Err(challenge());
    }
    // A wait that runs out is judged by the read: no list and no page is the refusal below.
    page.wait_until(&format!("/* {PAGE_DATA} */ {PAGE_DATA_JS}"), OPEN_WAIT)?;
    let answer = page.evaluate(&format!("/* {DEVELOPERS} */ {DEVELOPER_LIST_JS}"))?;
    let Some(Value::Array(entries)) = answer.get("list") else {
        let own = answer
            .get("page")
            .and_then(Value::as_str)
            .map(|path| format!("https://{CONSOLE_HOST}{path}"));
        let one = developer_of(&url).or_else(|| own.as_deref().and_then(developer_of));
        return match one {
            Some(id) => Ok(vec![DeveloperRef {
                id: id.to_owned(),
                name: String::new(),
            }]),
            None => Err(Error::new(
                Stage::ConsoleShape,
                "the Console page has no developer list",
            )
            .with_fix(CONSOLE_FIX)),
        };
    };
    entries
        .iter()
        .map(|entry| {
            let id = entry
                .get("1")
                .and_then(|id| id.get("1"))
                .and_then(Value::as_str);
            let name = entry.get("3").map_or(Some(""), Value::as_str);
            match (id, name) {
                (Some(id), Some(name)) => Ok(DeveloperRef {
                    id: id.to_owned(),
                    name: name.to_owned(),
                }),
                _ => Err(Error::new(
                    Stage::ConsoleShape,
                    "the Console's developer list is in a shape droidless does not know",
                )
                .with_fix(CONSOLE_FIX)),
            }
        })
        .collect()
}

/// The refusal for a developer the sign-in does not reach, naming those it does.
fn not_reached(developer: &str, reached: &[DeveloperRef]) -> Error {
    let names: Vec<String> = reached
        .iter()
        .map(|reached| format!("{} ({})", reached.id, reached.name))
        .collect();
    let reaches = if names.is_empty() {
        String::from("no developer account")
    } else {
        names.join(", ")
    };
    Error::new(
        Stage::WebSession,
        format!(
            "the Google account signed in does not reach developer {developer}; it reaches \
             {reaches}"
        ),
    )
    .with_fix(format!(
        "sign in with the Google account that has developer {developer} (droidless auth \
         login), or set the right developer"
    ))
}

/// Reads the page's address until it is a developer page or Google's sign-in, for up to 60 s.
fn landed(page: &mut dyn Page, clock: &dyn Clock, sleeper: &dyn Sleeper) -> Result<Landed> {
    let start = clock.monotonic();
    loop {
        let url = page.url()?;
        if let Some(id) = developer_of(&url) {
            return Ok(Landed::Developer(id.to_owned()));
        }
        if is_picker(&url) {
            return Ok(Landed::Picker);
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

/// Whether `url` is the Console's developer picker: `/console/developers/` or
/// `/console/u/N/developers/`, with nothing after `developers/` but a query or a fragment.
fn is_picker(url: &str) -> bool {
    if host(url) != Some(CONSOLE_HOST) {
        return false;
    }
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let path = rest.find('/').and_then(|at| rest.get(at..)).unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or("");
    let Some(rest) = path.strip_prefix("/console/") else {
        return false;
    };
    let rest = match rest
        .strip_prefix("u/")
        .and_then(|rest| rest.split_once('/'))
    {
        Some((user, rest)) if digits(user) => rest,
        Some(_) => return false,
        None => rest,
    };
    matches!(rest, "developers" | "developers/")
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
#[path = "session_test.rs"]
mod tests;
