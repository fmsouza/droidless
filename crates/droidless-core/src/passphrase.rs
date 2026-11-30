//! Passphrases: read from the terminal device only, never from stdin.

use std::fmt;
use std::io;

use crate::{Error, Interaction, Result, Secret, Stage};

const MIN_CHARACTERS: usize = 8;

/// Where a passphrase is read from.
pub trait PassphraseSource: Send + Sync + fmt::Debug {
    /// Show `prompt` and read one passphrase.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when there is no terminal to read from.
    fn read(&self, prompt: &str) -> Result<Secret>;
}

/// The terminal device itself (`/dev/tty`, or `CONIN$` on Windows) with echo off.
///
/// It never reads stdin, so a piped stdin cannot answer for the user.
#[derive(Debug, Clone, Copy, Default)]
pub struct TtyPassphrase;

impl PassphraseSource for TtyPassphrase {
    fn read(&self, prompt: &str) -> Result<Secret> {
        match rpassword::prompt_password(format!("{prompt}: ")) {
            // The returned buffer becomes the secret's, so it is wiped on drop.
            Ok(typed) => Ok(Secret::from(typed)),
            Err(error) if matches!(error.kind(), io::ErrorKind::UnexpectedEof) => Err(Error::new(
                Stage::Input,
                format!("no passphrase was entered for: {prompt}"),
            )
            .with_fix("run the command again and type the passphrase")),
            Err(_) => Err(would_ask(prompt)),
        }
    }
}

fn would_ask(prompt: &str) -> Error {
    Error::new(Stage::Input, format!("this would ask: {prompt}"))
        .with_fix("run droidless unlock first, or give the secret as NAME or NAME_FILE")
}

impl Interaction {
    /// Ask for a passphrase on the terminal.
    ///
    /// `--yes` changes nothing: a passphrase cannot be assumed. Under `--no-input`,
    /// or with no terminal, nothing is read.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when asking is not allowed or the source cannot read.
    pub fn passphrase(&self, prompt: &str, source: &dyn PassphraseSource) -> Result<Secret> {
        if self.no_input || !self.terminal {
            return Err(would_ask(prompt));
        }
        source.read(prompt)
    }

    /// Ask for a new passphrase twice and require the two entries to match.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when asking is not allowed, the entries differ,
    /// or the passphrase has fewer than 8 characters.
    pub fn new_passphrase(&self, source: &dyn PassphraseSource) -> Result<Secret> {
        let first = self.passphrase("New secret store passphrase", source)?;
        let second = self.passphrase("Repeat the passphrase", source)?;
        if first.expose() != second.expose() {
            return Err(Error::new(Stage::Input, "the two passphrases differ")
                .with_fix("run the command again"));
        }
        if characters(&first) < MIN_CHARACTERS {
            return Err(Error::new(
                Stage::Input,
                format!("the passphrase is shorter than {MIN_CHARACTERS} characters"),
            )
            .with_fix("choose a longer one"));
        }
        Ok(first)
    }
}

/// The passphrase's length in characters, counted without copying it.
fn characters(secret: &Secret) -> usize {
    std::str::from_utf8(secret.expose())
        .map_or_else(|_| secret.expose().len(), |text| text.chars().count())
}

#[cfg(test)]
#[path = "passphrase_test.rs"]
mod tests;
