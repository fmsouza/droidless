//! The error model: every failure carries a stage, a cause and an optional fix.

use std::fmt;

/// The part of the pipeline a failure came from. Each stage has one exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stage {
    Run,
    Config,
    Sdk,
    Build,
    Check,
    Sign,
    Upload,
    Prepare,
    Account,
    Listing,
    /// A track whose testers the API cannot change; shares the account exit code.
    Testers,
    Preflight,
    InReview,
    Input,
    WebSession,
    ConsoleShape,
    WebWrite,
    Usage,
}

impl Stage {
    /// The process exit code for a failure in this stage.
    #[must_use]
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Run => 2,
            Self::Config => 10,
            Self::Sdk => 11,
            Self::Build => 12,
            Self::Check => 13,
            Self::Sign => 14,
            Self::Upload => 15,
            Self::Prepare => 19,
            Self::Account | Self::Listing | Self::Testers => 20,
            Self::Preflight => 21,
            Self::InReview => 22,
            Self::Input => 23,
            Self::WebSession => 24,
            Self::ConsoleShape => 25,
            Self::WebWrite => 26,
            Self::Usage => 64,
        }
    }

    /// The word printed in square brackets before the cause.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Config => "config",
            Self::Sdk => "sdk",
            Self::Build => "build",
            Self::Check => "check",
            Self::Sign => "sign",
            Self::Upload => "upload",
            Self::Prepare => "prepare",
            Self::Account => "account",
            Self::Listing => "listing",
            Self::Testers => "testers",
            Self::Preflight | Self::InReview => "release",
            Self::Input => "input",
            Self::WebSession | Self::ConsoleShape | Self::WebWrite => "web",
            Self::Usage => "usage",
        }
    }
}

/// A failure: the stage it came from, what went wrong and, when known, how to fix it.
#[derive(Debug)]
pub struct Error {
    stage: Stage,
    cause: String,
    fix: Option<String>,
    status: Option<u16>,
}

impl Error {
    pub fn new(stage: Stage, cause: impl Into<String>) -> Self {
        Self {
            stage,
            cause: cause.into(),
            fix: None,
            status: None,
        }
    }

    #[must_use]
    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    /// The HTTP status Google answered, when the error is Google's answer.
    #[must_use]
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// This error in stage `to`, when it is in stage `from`; any other error is returned as it is.
    #[must_use]
    pub fn restaged(mut self, from: Stage, to: Stage) -> Self {
        if self.stage == from {
            self.stage = to;
        }
        self
    }

    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The cause alone: no stage and no fix.
    #[must_use]
    pub fn cause(&self) -> &str {
        &self.cause
    }

    /// The fix alone, when there is one.
    #[must_use]
    pub fn fix(&self) -> Option<&str> {
        self.fix.as_deref()
    }

    /// The HTTP status Google answered, when the error is Google's answer.
    #[must_use]
    pub fn status(&self) -> Option<u16> {
        self.status
    }

    #[must_use]
    pub fn exit_code(&self) -> u8 {
        self.stage.exit_code()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.stage.label(), self.cause)?;
        if let Some(fix) = &self.fix {
            write!(f, " — {fix}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

pub type Result<T> = core::result::Result<T, Error>;

/// Text from outside droidless made fit for an error's cause: one line, no ` — `, at most `max`
/// characters.
///
/// Every run of whitespace becomes one space and the ends are trimmed; ` — ` becomes `; `; the
/// first `max` characters are kept; then trailing spaces and a trailing ` —` are dropped, so a cut
/// never leaves a dash before droidless's own ` — `.
#[must_use]
pub fn quoted(text: &str, max: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // A leading dash would meet the `: ` the text is quoted after.
    let mut line = joined.trim_start_matches(['—', ' ']).to_owned();
    // A replacement's space can meet the next dash, as in `a — — b`.
    while line.contains(" — ") {
        line = line.replace(" — ", "; ");
    }
    let mut kept: String = line.chars().take(max).collect();
    loop {
        let trimmed = kept.trim_end_matches(' ');
        let trimmed = trimmed.strip_suffix(" —").unwrap_or(trimmed);
        if trimmed.len() == kept.len() {
            return kept;
        }
        kept.truncate(trimmed.len());
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
