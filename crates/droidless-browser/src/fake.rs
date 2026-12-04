//! A page that answers from a script and records what it was asked, for tests of what drives a
//! [`Page`]. Behind the feature `testing`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use droidless_core::{Error, Result, Secret, Stage};
use serde_json::Value;

use crate::Page;
use crate::page::not_shown;

/// How much of an unanswered script its error names.
const NAMED: usize = 80;

/// A [`Page`] that answers each script from what [`on`](Self::on) queued, and records the
/// navigations, clicks, keys and scripts it was given. Clones share it, so a test keeps one while
/// the code under test drives another.
///
/// `url` gives what [`at`](Self::at) set (`about:blank` at first); a navigation does not change
/// it. `wait_until` takes one answer per evaluation and times out once none is left.
/// `call_with_secret` is recorded as `({function})(<secret>)`, and is answered as a script with
/// that text. An unanswered script is an error naming its first 80 characters. `close` marks it
/// [`closed`](Self::closed).
#[derive(Debug, Clone, Default)]
pub struct ScriptedPage {
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// By fragment, in the order the fragments were first given.
    answers: Vec<(String, VecDeque<Value>)>,
    url: Option<String>,
    downloads: VecDeque<PathBuf>,
    navigations: Vec<String>,
    clicks: Vec<(f64, f64)>,
    /// The keys pressed, by name.
    keys: Vec<String>,
    scripts: Vec<String>,
    closed: bool,
}

impl ScriptedPage {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `answer` for the first script containing `fragment`; a fragment's answers are given
    /// in the order they were queued.
    pub fn on(&self, fragment: &str, answer: Value) -> &Self {
        let mut state = self.lock();
        match state
            .answers
            .iter_mut()
            .find(|(known, _)| known == fragment)
        {
            Some((_, queued)) => queued.push_back(answer),
            None => state
                .answers
                .push((fragment.to_owned(), VecDeque::from([answer]))),
        }
        self
    }

    /// Sets what `url` returns.
    pub fn at(&self, url: &str) -> &Self {
        self.lock().url = Some(url.to_owned());
        self
    }

    /// Queues the file the next `wait_download` returns.
    pub fn download(&self, path: PathBuf) -> &Self {
        self.lock().downloads.push_back(path);
        self
    }

    #[must_use]
    pub fn navigations(&self) -> Vec<String> {
        self.lock().navigations.clone()
    }

    #[must_use]
    pub fn clicks(&self) -> Vec<(f64, f64)> {
        self.lock().clicks.clone()
    }

    /// The keys pressed, in order, by name (`Enter`).
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.lock().keys.clone()
    }

    /// Whether the page was closed.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.lock().closed
    }

    /// Every script evaluated, and every `call_with_secret` as `({function})(<secret>)`.
    #[must_use]
    pub fn scripts(&self) -> Vec<String> {
        self.lock().scripts.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records `script` and gives it the next answer of the first fragment it contains that has
    /// one left.
    fn answer(&self, script: &str) -> Option<Value> {
        let mut state = self.lock();
        state.scripts.push(script.to_owned());
        state
            .answers
            .iter_mut()
            .find(|(fragment, queued)| script.contains(fragment.as_str()) && !queued.is_empty())
            .and_then(|(_, queued)| queued.pop_front())
    }
}

impl Page for ScriptedPage {
    fn navigate(&mut self, url: &str) -> Result<()> {
        self.lock().navigations.push(url.to_owned());
        Ok(())
    }

    fn url(&mut self) -> Result<String> {
        Ok(self
            .lock()
            .url
            .clone()
            .unwrap_or_else(|| "about:blank".to_owned()))
    }

    fn evaluate(&mut self, script: &str) -> Result<Value> {
        self.answer(script).ok_or_else(|| unanswered(script))
    }

    fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        self.lock().clicks.push((x, y));
        Ok(())
    }

    fn press_enter(&mut self) -> Result<()> {
        self.lock().keys.push("Enter".to_owned());
        Ok(())
    }

    fn wait_until(&mut self, what: &str, script: &str, timeout: Duration) -> Result<()> {
        while let Some(answer) = self.answer(script) {
            if answer == Value::Bool(true) {
                return Ok(());
            }
        }
        Err(not_shown(what, timeout))
    }

    fn allow_downloads(&mut self, _dir: &Path) -> Result<()> {
        Ok(())
    }

    fn wait_download(&mut self, _timeout: Duration) -> Result<PathBuf> {
        self.lock().downloads.pop_front().ok_or_else(|| {
            Error::new(Stage::Run, "ScriptedPage has no download left")
                .with_fix("queue one with ScriptedPage::download")
        })
    }

    fn call_with_secret(&mut self, function: &str, _secret: &Secret) -> Result<Value> {
        let recorded = format!("({function})(<secret>)");
        self.answer(&recorded).ok_or_else(|| unanswered(&recorded))
    }

    fn close(self: Box<Self>) -> Result<()> {
        self.lock().closed = true;
        Ok(())
    }
}

fn unanswered(script: &str) -> Error {
    let named: String = script.chars().take(NAMED).collect();
    Error::new(
        Stage::Run,
        format!("ScriptedPage has no answer for {named}"),
    )
    .with_fix("queue one with ScriptedPage::on")
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
