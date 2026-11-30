use std::sync::{Mutex, PoisonError};

use droidless_core::{PassphraseSource, Result, Secret};

/// A passphrase source that answers from a script, in order, and remembers the prompts.
#[derive(Debug, Default)]
pub struct ScriptedPassphrase {
    answers: Mutex<Vec<String>>,
    asked: Mutex<Vec<String>>,
}

impl ScriptedPassphrase {
    /// Answers are given back in the order listed; once they run out, the answer is empty.
    #[must_use]
    pub fn new<I, S>(answers: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut answers: Vec<String> = answers.into_iter().map(Into::into).collect();
        answers.reverse();
        Self {
            answers: Mutex::new(answers),
            asked: Mutex::default(),
        }
    }

    /// The prompts shown so far.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl PassphraseSource for ScriptedPassphrase {
    fn read(&self, prompt: &str) -> Result<Secret> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(prompt.to_string());
        let answer = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
            .unwrap_or_default();
        Ok(Secret::from(answer))
    }
}
