//! A Console that answers from a script and records what it was asked, for tests of the
//! operations and commands that drive a [`Console`]. Behind the feature `testing`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use droidless_core::{Error, Result, Secret, Stage};
use droidless_manifest::Declarations;
use serde_json::Value;

use crate::{
    Access, Audience, AuthorityRating, Console, Control, PolicyAnswer, PolicyId, Rating, Rpc,
    answers,
};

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
    /// A field given an entry and Enter, by the control's name, with the text.
    Enter(&'static str, String),
    /// A checkbox set, by the control's name, to the state.
    Check(&'static str, bool),
    /// A checkbox of the control set by its label, by the control's name, to the state.
    CheckLabelled(&'static str, String, bool),
    Press(&'static str),
    /// An element of the control clicked by the end of its label, by the control's name, with
    /// that end.
    Pick(&'static str, String),
    /// A control's text read, by the control's name.
    Text(&'static str),
    /// A wait for a control to show, by its name.
    WaitFor(&'static str),
    /// A wait for a control to go, by its name.
    WaitGone(&'static str),
    WaitSaved,
    Download(&'static str),
}

/// A download queued for [`ScriptedConsole::download`].
#[derive(Debug)]
enum Download {
    /// A file returned as it is.
    File(PathBuf),
    /// A file of this name and these bytes, written into the download's folder.
    Writes(String, Vec<u8>),
}

/// A [`Console`] that answers each read from what [`answer`](Self::answer) and
/// [`fail`](Self::fail) queued for a fragment of its path, and records every step as a
/// [`ConsoleAction`]. Clones share it, so a test keeps one while the code under test drives
/// another.
///
/// A control is present by its first selector unless [`present`](Self::present) said otherwise,
/// except to `wait_gone`, which finds it gone unless `present` set it present;
/// waiting for, filling, setting, pressing, reading the text of or downloading a control said
/// absent is the page console's refusal, and is not recorded. A read with nothing queued for it,
/// or a download with no file queued, is an error naming it; a control whose text was not set with
/// [`shows_text`](Self::shows_text) shows none (exit 25).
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
    /// The text each control shows, by its name.
    texts: Vec<(&'static str, String)>,
    downloads: VecDeque<Download>,
    /// Whether the next `wait_saved` finds a dialog droidless does not expect.
    dialog_after_save: bool,
    /// Whether the next `wait_saved` sees no saved notice within its wait.
    no_notice: bool,
    /// A press of the named control that fails once it has been pressed this many times.
    press_failure: Option<(&'static str, usize, Error)>,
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

    /// Queues what the Console answers when the declarations of the app `app_id`, with
    /// `package`, hold `held`: the app list, then each declaration's read, in the order the
    /// declarations are read. The news answer has no read. A content rating declared is held as
    /// a submitted questionnaire rated PEGI 3.
    pub fn holds(&self, app_id: &str, package: &str, held: &Declarations) -> &Self {
        let answer_of =
            |answer: Option<bool>| answer.map_or(PolicyAnswer::Unanswered, PolicyAnswer::Answer);
        let features_of = |features: &Option<Vec<String>>| {
            features
                .clone()
                .map_or(PolicyAnswer::Unanswered, PolicyAnswer::Features)
        };
        let rating = held.content_rating.as_ref().map(|rating| Rating {
            email: Some(rating.email.clone()),
            ratings: vec![AuthorityRating {
                authority: 1,
                region: Some("EU".to_owned()),
                rating: "PEGI 3".to_owned(),
                descriptors: Vec::new(),
            }],
        });
        self.answer(
            "appSummaries",
            answers::apps(&self.developer, &[(app_id, package)]),
        );
        self.answer(
            "privacyPolicy:startupData",
            answers::privacy_policy(held.privacy_policy.as_deref()),
        );
        self.answer("adsDeclaration:startupData", answers::ads(held.ads));
        for (id, answer) in [
            (PolicyId::AdvertisingId, answer_of(held.advertising_id)),
            (PolicyId::GovernmentApps, answer_of(held.government_app)),
            (
                PolicyId::FinancialFeatures,
                features_of(&held.financial_features),
            ),
            (PolicyId::Health, features_of(&held.health_features)),
        ] {
            self.answer(
                "policyDeclarations:startupData",
                answers::policy(id, &answer),
            );
        }
        self.answer(
            "testingCredentials:startupData",
            answers::app_access(held.app_access.as_ref().map(Access::declared).as_ref()),
        );
        self.answer(
            "targetAudienceContent:startupData",
            answers::target_audience(
                held.target_audience
                    .as_ref()
                    .map(Audience::declared)
                    .as_ref(),
            ),
        );
        self.answer(
            "filledQuestionnaireOverviews",
            answers::content_rating(rating.as_ref()),
        );
        self
    }

    /// Queues what the Console answers when the store settings of the app `app_id`, with
    /// `package`, hold `category` (its English name, as the page's read-out shows it; empty for
    /// none, so the answer holds no `3.1`) and the tags `app` (ids) of the list `all`
    /// (`(id, English name)`): the app list, then the store settings read; the category read-out
    /// shows `category`.
    pub fn holds_settings(
        &self,
        app_id: &str,
        package: &str,
        category: &str,
        all: &[(&str, &str)],
        app: &[&str],
    ) -> &Self {
        self.answer(
            "appSummaries",
            answers::apps(&self.developer, &[(app_id, package)]),
        );
        self.answer(
            "storesettings",
            answers::store_settings(all, app, !category.is_empty()),
        );
        self.shows_text("category read-out", category)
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

    /// Sets the text the control called `name` shows to `text`.
    pub fn shows_text(&self, name: &'static str, text: &str) -> &Self {
        let mut state = self.lock();
        state.texts.retain(|(known, _)| *known != name);
        state.texts.push((name, text.to_owned()));
        drop(state);
        self
    }

    /// Queues the file the next `download` returns.
    pub fn download_file(&self, path: PathBuf) -> &Self {
        self.lock().downloads.push_back(Download::File(path));
        self
    }

    /// Queues a download that the next `download` writes into its folder as `name`, holding
    /// `bytes`, as the browser does.
    pub fn download_writes(&self, name: &str, bytes: &[u8]) -> &Self {
        self.lock()
            .downloads
            .push_back(Download::Writes(name.to_owned(), bytes.to_vec()));
        self
    }

    /// Makes the next `wait_saved` find a dialog droidless does not expect, and refuse as the
    /// page console does (exit 25).
    pub fn dialog_after_save(&self) -> &Self {
        self.lock().dialog_after_save = true;
        self
    }

    /// Makes the next `wait_saved` see no saved notice within its wait, as the page console
    /// does when the Console shows none.
    pub fn notice_never_shows(&self) -> &Self {
        self.lock().no_notice = true;
        self
    }

    /// Makes the press of the control called `name` that follows its first `after` presses fail
    /// with `error`, as a page that changes under a stepper does. The failed press is not
    /// recorded.
    pub fn press_fails(&self, name: &'static str, after: usize, error: Error) -> &Self {
        self.lock().press_failure = Some((name, after, error));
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

    fn enter(&mut self, control: &Control, text: &str) -> Result<()> {
        self.act(control, ConsoleAction::Enter(control.name, text.to_owned()))
    }

    fn fill_secret(&mut self, control: &Control, _text: &Secret) -> Result<()> {
        self.act(control, ConsoleAction::FillHidden(control.name))
    }

    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()> {
        self.act(control, ConsoleAction::Check(control.name, on))
    }

    fn set_checked_labelled(&mut self, control: &Control, label: &str, on: bool) -> Result<()> {
        self.act(
            control,
            ConsoleAction::CheckLabelled(control.name, label.to_owned(), on),
        )
    }

    fn press(&mut self, control: &Control) -> Result<()> {
        let mut state = self.lock();
        let pressed = state
            .actions
            .iter()
            .filter(|action| **action == ConsoleAction::Press(control.name))
            .count();
        if state
            .press_failure
            .as_ref()
            .is_some_and(|(name, after, _)| *name == control.name && pressed >= *after)
            && let Some((_, _, error)) = state.press_failure.take()
        {
            return Err(error);
        }
        drop(state);
        self.act(control, ConsoleAction::Press(control.name))
    }

    fn pick(&mut self, control: &Control, label_end: &str) -> Result<()> {
        self.act(
            control,
            ConsoleAction::Pick(control.name, label_end.to_owned()),
        )
    }

    fn present(&mut self, control: &Control) -> Result<Option<usize>> {
        Ok(self.index(control))
    }

    fn text(&mut self, control: &Control) -> Result<String> {
        if self.index(control).is_none() {
            return Err(Error::new(
                Stage::ConsoleShape,
                format!("the Console page has no {}", control.name),
            )
            .with_fix("set it present with ScriptedConsole::present"));
        }
        self.record(ConsoleAction::Text(control.name));
        self.lock()
            .texts
            .iter()
            .find(|(name, _)| *name == control.name)
            .map(|(_, text)| text.clone())
            .ok_or_else(|| {
                Error::new(
                    Stage::ConsoleShape,
                    format!("the {} shows no text", control.name),
                )
                .with_fix("set it with ScriptedConsole::shows_text")
            })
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

    fn wait_saved(&mut self) -> Result<bool> {
        self.record(ConsoleAction::WaitSaved);
        if std::mem::take(&mut self.lock().dialog_after_save) {
            return Err(crate::page_console::unexpected_dialog(None));
        }
        Ok(!std::mem::take(&mut self.lock().no_notice))
    }

    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf> {
        self.act(control, ConsoleAction::Download(control.name))?;
        let queued = self.lock().downloads.pop_front();
        match queued {
            Some(Download::File(path)) => Ok(path),
            Some(Download::Writes(name, bytes)) => {
                let path = dir.join(name);
                droidless_core::fs::create_file(&path, &bytes)?;
                Ok(path)
            }
            None => Err(
                Error::new(Stage::Run, "ScriptedConsole has no download left")
                    .with_fix("queue one with ScriptedConsole::download_file"),
            ),
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
