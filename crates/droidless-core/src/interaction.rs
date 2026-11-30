//! Confirmation: the one place destructive commands ask, and where `--yes`,
//! `--no-input` and a missing terminal are enforced.

use std::io::{BufRead, Write};

use crate::{Error, Result, Stage};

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
    /// terminal, asking is refused. Otherwise the question goes to `err` and one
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
        err: &mut dyn Write,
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
        let _ = write!(err, "{question} [y/N] ").and_then(|()| err.flush());
        let mut line = String::new();
        if input.read_line(&mut line).is_err() {
            return Ok(false);
        }
        let answer = line.trim();
        Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
    }
}

#[cfg(test)]
#[path = "interaction_test.rs"]
mod tests;
