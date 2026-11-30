//! Output: results go to stdout, messages and errors to stderr.

use std::io::{self, Write};

use serde::Serialize;

use crate::{Error, Result, Stage};

/// How a command writes its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Human,
    Json,
}

/// Render a value as one JSON document: keys sorted at every depth, two-space
/// indent, `/` unescaped, one trailing newline.
///
/// Going through `serde_json::Value` sorts the keys, because its map is ordered
/// by key while the `preserve_order` feature stays off.
///
/// # Errors
///
/// Fails in the `run` stage when the value cannot be represented as JSON.
pub fn render_json<T: Serialize>(value: &T) -> Result<String> {
    let value = serde_json::to_value(value).map_err(|source| {
        Error::new(
            Stage::Run,
            format!("cannot render the result as JSON: {source}"),
        )
    })?;
    let mut text = serde_json::to_string_pretty(&value).map_err(|source| {
        Error::new(
            Stage::Run,
            format!("cannot render the result as JSON: {source}"),
        )
    })?;
    text.push('\n');
    Ok(text)
}

/// The two output streams of a command and the mode they are written in.
pub struct Ui<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    mode: OutputMode,
}

impl std::fmt::Debug for Ui<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ui")
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl<'a> Ui<'a> {
    pub fn new(out: &'a mut dyn Write, err: &'a mut dyn Write, mode: OutputMode) -> Self {
        Self { out, err, mode }
    }

    #[must_use]
    pub fn mode(&self) -> OutputMode {
        self.mode
    }

    /// Write the command's result to stdout: `human` plus a newline in human
    /// mode, the JSON document of `value` in JSON mode.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when `value` cannot be rendered or stdout
    /// cannot be written, except for a closed pipe, which is ignored.
    pub fn result<T: Serialize>(&mut self, human: &str, value: &T) -> Result<()> {
        let text = match self.mode {
            OutputMode::Human => format!("{human}\n"),
            OutputMode::Json => render_json(value)?,
        };
        match self
            .out
            .write_all(text.as_bytes())
            .and_then(|()| self.out.flush())
        {
            Err(source) if source.kind() != io::ErrorKind::BrokenPipe => Err(Error::new(
                Stage::Run,
                format!("cannot write the result to stdout: {source}"),
            )),
            _ => Ok(()),
        }
    }

    /// Write a progress or status line to stderr. Write failures are ignored.
    pub fn message(&mut self, text: &str) {
        self.write_err(text);
    }

    /// Write an error, as `[stage] cause — fix`, to stderr. Write failures are ignored.
    pub fn error(&mut self, error: &Error) {
        self.write_err(&error.to_string());
    }

    fn write_err(&mut self, text: &str) {
        let _ = writeln!(self.err, "{text}");
    }
}

#[cfg(test)]
#[path = "output_test.rs"]
mod tests;
