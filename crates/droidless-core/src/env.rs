//! The process environment, read once and passed around as a value.

use std::collections::BTreeMap;
use std::fmt;

use crate::{Error, Result, Stage};

const NO_INPUT: &str = "DROIDLESS_NO_INPUT";

/// A snapshot of environment variables.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Env {
    vars: BTreeMap<String, String>,
}

/// Names only: a value may be a credential.
impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut vars = f.debug_map();
        for name in self.vars.keys() {
            vars.entry(name, &format_args!("<redacted>"));
        }
        vars.finish()
    }
}

impl Env {
    /// Snapshots the process environment. Variables that are not valid Unicode are skipped.
    /// This is the only place the crate reads `std::env`.
    #[must_use]
    pub fn from_process() -> Self {
        Self::from_pairs(
            std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))),
        )
    }

    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            vars: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Whether prompts are disabled, from `DROIDLESS_NO_INPUT`.
    pub fn no_input(&self) -> Result<bool> {
        let value = self.get(NO_INPUT).unwrap_or("");
        if value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false") {
            Ok(false)
        } else if value == "1" || value.eq_ignore_ascii_case("true") {
            Ok(true)
        } else {
            Err(Error::new(
                Stage::Config,
                format!("{NO_INPUT} is \"{value}\", which is not a boolean"),
            )
            .with_fix("set it to 1, true, 0 or false, or unset it"))
        }
    }
}

#[cfg(test)]
#[path = "env_test.rs"]
mod tests;
