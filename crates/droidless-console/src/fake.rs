//! A Console that answers from a script and records what it was asked, for tests of the
//! operations and commands that drive a [`Console`]. Behind the feature `testing`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use droidless_core::{Error, Result, Secret, Stage};
use serde_json::Value;

use crate::{Console, Control, Rpc};

/// One step a [`ScriptedConsole`] was asked to take. A secret's value is never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleAction {
    /// A read, by its path.
    Read(String),
    /// A page opened, by its path.
    Open(String),
    /// A field filled, by the control's name, with the text.
    Fill(&'static str, String),
    /// A field filled with a secret, by the control's name.
    FillHidden(&'static str),
    /// A checkbox set, by the control's name, to the state.
    Check(&'static str, bool),
    Press(&'static str),
    /// A wait for a control to show, by its name.
    WaitFor(&'static str),
    /// A wait for a control to go, by its name.
    WaitGone(&'static str),
    WaitSaved,
    Download(&'static str),
}

/// A [`Console`] that answers each read from what [`answer`](Self::answer) and
/// [`fail`](Self::fail) queued for a fragment of its path, and records every step as a
/// [`ConsoleAction`]. Clones share it, so a test keeps one while the code under test drives
/// another.
///
/// A control is present by its first selector unless [`present`](Self::present) said otherwise,
/// except to `wait_gone`, which finds it gone unless `present` set it present;
/// waiting for, filling, setting, pressing or downloading a control said absent is the page console's
/// refusal, and is not recorded. A read with nothing queued for it, or a download with no file
/// queued, is an error naming it.
#[derive(Debug, Clone)]
pub struct ScriptedConsole {
    developer: String,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// By path fragment, in the order the fragments were first given.
    reads: Vec<(String, VecDeque<Result<Value>>)>,
    present: Vec<(&'static str, Option<usize>)>,
    downloads: VecDeque<PathBuf>,
    actions: Vec<ConsoleAction>,
}

impl ScriptedConsole {
    #[must_use]
    pub fn new(developer: &str) -> Self {
        Self {
            developer: developer.to_owned(),
            state: Arc::default(),
        }
    }

    /// Queues `body` for the first read whose path contains `fragment`; a fragment's answers are
    /// given in the order they were queued.
    pub fn answer(&self, fragment: &str, body: Value) -> &Self {
        self.queue(fragment, Ok(body))
    }

    /// Queues `error` for the first read whose path contains `fragment`.
    pub fn fail(&self, fragment: &str, error: Error) -> &Self {
        self.queue(fragment, Err(error))
    }

    /// Sets what `present` gives for the control called `name`. The `Console` method of the
    /// same name is reached as `Console::present(&mut console, &control)`.
    pub fn present(&self, name: &'static str, index: Option<usize>) -> &Self {
        let mut state = self.lock();
        state.present.retain(|(known, _)| *known != name);
        state.present.push((name, index));
        drop(state);
        self
    }

    /// Queues the file the next `download` returns.
    pub fn download_file(&self, path: PathBuf) -> &Self {
        self.lock().downloads.push_back(path);
        self
    }

    /// Every step taken, in order.
    #[must_use]
    pub fn actions(&self) -> Vec<ConsoleAction> {
        self.lock().actions.clone()
    }

    fn queue(&self, fragment: &str, answer: Result<Value>) -> &Self {
        let mut state = self.lock();
        match state.reads.iter_mut().find(|(known, _)| known == fragment) {
            Some((_, queued)) => queued.push_back(answer),
            None => state
                .reads
                .push((fragment.to_owned(), VecDeque::from([answer]))),
        }
        drop(state);
        self
    }

    /// Where `present` finds the control: the index set for its name, else its first selector.
    fn index(&self, control: &Control) -> Option<usize> {
        self.lock()
            .present
            .iter()
            .find(|(name, _)| *name == control.name)
            .map_or(Some(0), |(_, index)| *index)
    }

    /// Records `action` on `control`, or refuses as the page console does when it is absent.
    fn act(&self, control: &Control, action: ConsoleAction) -> Result<()> {
        if self.index(control).is_none() {
            return Err(Error::new(
                Stage::ConsoleShape,
                format!("the Console page has no {}", control.name),
            )
            .with_fix("set it present with ScriptedConsole::present"));
        }
        self.record(action);
        Ok(())
    }

    fn record(&self, action: ConsoleAction) {
        self.lock().actions.push(action);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Console for ScriptedConsole {
    fn developer(&self) -> &str {
        &self.developer
    }

    fn read(&mut self, rpc: &Rpc) -> Result<Value> {
        self.record(ConsoleAction::Read(rpc.path.clone()));
        let mut state = self.lock();
        state
            .reads
            .iter_mut()
            .find(|(fragment, queued)| rpc.path.contains(fragment.as_str()) && !queued.is_empty())
            .and_then(|(_, queued)| queued.pop_front())
            .unwrap_or_else(|| {
                Err(Error::new(
                    Stage::Run,
                    format!("ScriptedConsole has no answer for {}", rpc.path),
                )
                .with_fix("queue one with ScriptedConsole::answer"))
            })
    }

    fn open(&mut self, path: &str) -> Result<()> {
        self.record(ConsoleAction::Open(path.to_owned()));
        Ok(())
    }

    fn fill(&mut self, control: &Control, text: &str) -> Result<()> {
        self.act(control, ConsoleAction::Fill(control.name, text.to_owned()))
    }

    fn fill_secret(&mut self, control: &Control, _text: &Secret) -> Result<()> {
        self.act(control, ConsoleAction::FillHidden(control.name))
    }

    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()> {
        self.act(control, ConsoleAction::Check(control.name, on))
    }

    fn press(&mut self, control: &Control) -> Result<()> {
        self.act(control, ConsoleAction::Press(control.name))
    }

    fn present(&mut self, control: &Control) -> Result<Option<usize>> {
        Ok(self.index(control))
    }

    fn wait_for(&mut self, control: &Control) -> Result<usize> {
        self.record(ConsoleAction::WaitFor(control.name));
        self.index(control).ok_or_else(|| {
            Error::new(
                Stage::ConsoleShape,
                format!("the Console page showed no {}", control.name),
            )
            .with_fix("set it present with ScriptedConsole::present")
        })
    }

    fn wait_gone(&mut self, control: &Control) -> Result<()> {
        self.record(ConsoleAction::WaitGone(control.name));
        let scripted = self
            .lock()
            .present
            .iter()
            .find(|(name, _)| *name == control.name)
            .and_then(|(_, index)| *index);
        match scripted {
            None => Ok(()),
            Some(_) => Err(Error::new(
                Stage::ConsoleShape,
                format!("the Console page still showed the {}", control.name),
            )
            .with_fix("set it absent with ScriptedConsole::present")),
        }
    }

    fn wait_saved(&mut self) -> Result<()> {
        self.record(ConsoleAction::WaitSaved);
        Ok(())
    }

    fn download(&mut self, control: &Control, _dir: &Path) -> Result<PathBuf> {
        self.act(control, ConsoleAction::Download(control.name))?;
        self.lock().downloads.pop_front().ok_or_else(|| {
            Error::new(Stage::Run, "ScriptedConsole has no download left")
                .with_fix("queue one with ScriptedConsole::download_file")
        })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
