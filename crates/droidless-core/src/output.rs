//! Output: results go to stdout, messages and errors to stderr.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::{Error, Interaction, Result, Stage};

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

/// `text` with every C0 and C1 control character other than newline, tab and a carriage return
/// that a line feed follows (ESC included) replaced by U+FFFD, so text from outside cannot drive
/// the terminal. A lone carriage return can overwrite a line, so it is replaced. The bidi and
/// direction marks that can reorder what a line shows are replaced too: U+061C, U+200E, U+200F,
/// U+202A to U+202E and U+2066 to U+2069. U+200D, the emoji joiner, stays.
fn without_controls(text: &str) -> String {
    let mut chars = text.chars().peekable();
    let mut safe = String::with_capacity(text.len());
    while let Some(c) = chars.next() {
        let keep = if is_bidi_mark(c) {
            false
        } else {
            !c.is_control() || c == '\n' || c == '\t' || (c == '\r' && chars.peek() == Some(&'\n'))
        };
        safe.push(if keep { c } else { '\u{fffd}' });
    }
    safe
}

/// Whether `c` is a bidi or direction mark that can reorder the text around it.
fn is_bidi_mark(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// The error stream: messages, errors and questions. A handle that can be
/// cloned and shared; every clone writes to the same stream.
#[derive(Clone)]
pub struct Messages(Arc<Mutex<Box<dyn Write + Send>>>);

impl std::fmt::Debug for Messages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Messages").finish_non_exhaustive()
    }
}

impl Messages {
    #[must_use]
    pub fn new(err: Box<dyn Write + Send>) -> Self {
        Self(Arc::new(Mutex::new(err)))
    }

    /// A stream that keeps what is written, and the handle to read it back.
    #[must_use]
    pub fn capture() -> (Self, Captured) {
        let captured = Captured::default();
        (Self::new(Box::new(captured.clone())), captured)
    }

    /// Write `text` and a newline, control characters other than newline and tab replaced by
    /// U+FFFD. Write failures are ignored.
    pub fn line(&self, text: &str) {
        let _ = writeln!(self.stream(), "{}", without_controls(text));
    }

    /// Write `text` with no newline, then flush, so a question shows before the
    /// answer is read, control characters replaced as in [`Messages::line`]. Write failures are
    /// ignored.
    pub fn prompt(&self, text: &str) {
        let mut stream = self.stream();
        let _ = write!(stream, "{}", without_controls(text)).and_then(|()| stream.flush());
    }

    /// A writer that panicked mid-line leaves at worst a partial line; keep writing.
    fn stream(&self) -> MutexGuard<'_, Box<dyn Write + Send>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a [`Messages::capture`] stream received.
#[derive(Debug, Clone, Default)]
pub struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    /// Everything written so far, invalid UTF-8 replaced.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes()).into_owned()
    }

    fn bytes(&self) -> MutexGuard<'_, Vec<u8>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The two output streams of a command and the mode they are written in.
pub struct Ui<'a> {
    out: &'a mut dyn Write,
    messages: Messages,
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
    pub fn new(out: &'a mut dyn Write, messages: Messages, mode: OutputMode) -> Self {
        Self {
            out,
            messages,
            mode,
        }
    }

    #[must_use]
    pub fn mode(&self) -> OutputMode {
        self.mode
    }

    /// The error stream, to share with whatever else writes messages.
    #[must_use]
    pub fn messages(&self) -> Messages {
        self.messages.clone()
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
            OutputMode::Human => format!("{}\n", without_controls(human)),
            OutputMode::Json => render_json(value)?,
        };
        self.write_out(&text)
    }

    /// Write `text` to stdout as it is, in either mode: help and the version.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when stdout cannot be written, except for a
    /// closed pipe, which is ignored.
    pub fn text(&mut self, text: &str) -> Result<()> {
        self.write_out(text)
    }

    /// Write `bytes` to stdout exactly as they are, in either mode: an answer that is not text.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when stdout cannot be written, except for a
    /// closed pipe, which is ignored.
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_out_bytes(bytes)
    }

    /// Ask a yes/no question on the error stream; see [`Interaction::confirm`].
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when the question would have to be asked but
    /// asking is not allowed.
    pub fn confirm(
        &mut self,
        interaction: &Interaction,
        question: &str,
        input: &mut dyn BufRead,
    ) -> Result<bool> {
        interaction.confirm(question, input, &self.messages)
    }

    /// Ask whether the user accepts a licence; see [`Interaction::accept_licence`].
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when the question would have to be asked but asking is not
    /// allowed.
    pub fn accept_licence(
        &mut self,
        interaction: &Interaction,
        question: &str,
        accepted: bool,
        input: &mut dyn BufRead,
    ) -> Result<bool> {
        interaction.accept_licence(question, accepted, input, &self.messages)
    }

    /// Write a progress or status line to stderr. Write failures are ignored.
    pub fn message(&mut self, text: &str) {
        self.messages.line(text);
    }

    /// Write an error, as `[stage] cause — fix`, to stderr. Write failures are ignored.
    pub fn error(&mut self, error: &Error) {
        self.messages.line(&error.to_string());
    }

    fn write_out(&mut self, text: &str) -> Result<()> {
        self.write_out_bytes(text.as_bytes())
    }

    fn write_out_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        match self.out.write_all(bytes).and_then(|()| self.out.flush()) {
            Err(source) if source.kind() != io::ErrorKind::BrokenPipe => Err(Error::new(
                Stage::Run,
                format!("cannot write the result to stdout: {source}"),
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "output_test.rs"]
mod tests;
