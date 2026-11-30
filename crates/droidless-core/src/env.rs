//! The process environment, read once and passed around as a value.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use crate::{Error, Os, Result, Stage};

const NO_INPUT: &str = "DROIDLESS_NO_INPUT";
pub(crate) const NO_SECRET_STORE: &str = "DROIDLESS_NO_SECRET_STORE";

/// A snapshot of environment variables.
#[derive(Clone, PartialEq, Eq)]
pub struct Env {
    os: Os,
    vars: BTreeMap<String, String>,
}

impl Default for Env {
    fn default() -> Self {
        Self::from_pairs(std::iter::empty::<(String, String)>())
    }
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

    /// The path of the running program. Read here, with the rest of the environment.
    pub fn current_program() -> Result<PathBuf> {
        std::env::current_exe().map_err(|e| {
            Error::new(
                Stage::Run,
                format!("could not find the running program: {e}"),
            )
            .with_fix("run droidless from a path the system can resolve")
        })
    }

    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self::for_os(Os::current(), pairs)
    }

    /// Variables as `os` names them: on Windows a name has no case, so two pairs whose names
    /// differ only in ASCII case are one variable, the last winning with its own spelling.
    pub fn for_os<I, K, V>(os: Os, pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut vars = BTreeMap::new();
        for (name, value) in pairs {
            let name = name.into();
            if os == Os::Windows {
                vars.retain(|k: &String, _| !k.eq_ignore_ascii_case(&name));
            }
            vars.insert(name, value.into());
        }
        Self { os, vars }
    }

    #[must_use]
    pub fn os(&self) -> Os {
        self.os
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        if self.os == Os::Windows {
            self.vars
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        } else {
            self.vars.get(name).map(String::as_str)
        }
    }

    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Whether secret stores are forbidden: `DROIDLESS_NO_SECRET_STORE` is `1`.
    #[must_use]
    pub fn no_secret_store(&self) -> bool {
        self.get(NO_SECRET_STORE) == Some("1")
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
