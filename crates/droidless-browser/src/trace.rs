//! The `--verbose` trace of the CDP exchange, with secrets hidden.

use std::fmt;

use droidless_core::{Messages, looks_secret_name};

/// Where trace lines go.
pub trait TraceSink: Send + Sync + fmt::Debug {
    fn line(&self, text: &str);
}

/// `--verbose` writes through the command's own messages.
impl TraceSink for Messages {
    fn line(&self, text: &str) {
        Self::line(self, text);
    }
}

/// Whether a JSON key holds a secret, as `looks_secret_name` decides on the key.
pub(crate) fn hides_secret(key: &str) -> bool {
    looks_secret_name(key)
}
