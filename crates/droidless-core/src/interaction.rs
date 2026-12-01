//! Confirmation: the one place destructive commands ask, and where `--yes`,
//! `--no-input` and a missing terminal are enforced.

use std::io::BufRead;

use crate::{Error, Messages, Result, Stage};

/// What the caller allows: `--yes`, `--no-input`, and whether a terminal is attached.
#[derive(Debug, Clone, Copy)]
pub struct Interaction {
    pub yes: bool,
    pub no_input: bool,
    pub terminal: bool,
}

impl Interaction {
    /// Ask a yes/no question, defaulting to no.
    ///
    /// `--yes` answers true without asking. Under `--no-input`, or with no
    /// terminal, asking is refused. Otherwise the question goes to `messages` and one
    /// line is read from `input`; only `y` or `yes` is true, and end of input or
    /// a read error counts as no.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when the question would have to be asked but
    /// asking is not allowed.
    pub fn confirm(
        &self,
        question: &str,
        input: &mut dyn BufRead,
        messages: &Messages,
    ) -> Result<bool> {
        if self.yes {
            return Ok(true);
        }
        if self.no_input || !self.terminal {
            return Err(
                Error::new(Stage::Input, format!("this would ask: {question}"))
                    .with_fix("pass --yes"),
            );
        }
        // A question that cannot be shown must not stop the answer from being read.
        messages.prompt(&format!("{question} [y/N] "));
        let mut line = String::new();
        if input.read_line(&mut line).is_err() {
            return Ok(false);
        }
        let answer = line.trim();
        Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
    }

    /// Ask whether the user accepts a licence. Only `accepted` (the user's `--accept-licenses`)
    /// or a typed `y` or `yes` at a terminal says yes; `--yes` does not, since a licence is not
    /// a confirmation a script may give for the user.
    ///
    /// Returns false when the typed answer is anything else, or on end of input.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when `accepted` is false and the question would have to be
    /// asked but there is no terminal or `--no-input` is set.
    pub fn accept_licence(
        &self,
        question: &str,
        accepted: bool,
        input: &mut dyn BufRead,
        messages: &Messages,
    ) -> Result<bool> {
        if accepted {
            return Ok(true);
        }
        if self.no_input || !self.terminal {
            return Err(licence_needed());
        }
        messages.prompt(&format!("{question} [y/N] "));
        let mut line = String::new();
        if input.read_line(&mut line).is_err() {
            return Ok(false);
        }
        let answer = line.trim();
        Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
    }
}

/// The refusal when a licence has to be asked and cannot be.
pub fn licence_needed() -> Error {
    Error::new(
        Stage::Input,
        "setup --download needs your acceptance of Google's SDK licences",
    )
    .with_fix("run it at a terminal, or pass --accept-licenses if you accept them")
}

/// The refusal when the licence was asked and not accepted.
pub fn licence_declined() -> Error {
    Error::new(
        Stage::Input,
        "you did not accept the licence; nothing was downloaded",
    )
    .with_fix("run it again to accept")
}

#[cfg(test)]
#[path = "interaction_test.rs"]
mod tests;
