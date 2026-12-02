//! The lookup order for a secret.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use droidless_core::{Env, Error, Result, Secret, Stage, fs};

use crate::{Entry, EntryName, SecretStore};

/// Where a secret was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Env(String),
    File(PathBuf),
    Store(EntryName),
}

/// A secret and where it came from.
#[derive(Debug)]
pub struct Resolved {
    pub secret: Secret,
    pub source: Source,
    pub entry: Option<Entry>,
}

impl Resolved {
    #[must_use]
    pub fn as_password(&self) -> Secret {
        let bytes = self.secret.expose();
        let kept = bytes
            .strip_suffix(b"\r\n")
            .or_else(|| bytes.strip_suffix(b"\n"))
            .unwrap_or(bytes);
        // Built straight into a `Secret`, so no copy is left unwiped.
        Secret::new(kept.to_vec())
    }
}

/// Where a secret is, found without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub source: Source,
    /// The name it is held under: the variable, the `_FILE` variable, or the store entry.
    pub entry: String,
}

type Open<'a> = Box<dyn Fn() -> Result<Arc<dyn SecretStore>> + 'a>;

pub struct Resolver<'a> {
    env: &'a Env,
    open: Open<'a>,
}

impl fmt::Debug for Resolver<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolver").finish_non_exhaustive()
    }
}

impl<'a> Resolver<'a> {
    pub fn new(env: &'a Env, open: impl Fn() -> Result<Arc<dyn SecretStore>> + 'a) -> Self {
        Self {
            env,
            open: Box::new(open),
        }
    }

    pub fn resolve(&self, base: &str, developer: Option<&str>) -> Result<Option<Resolved>> {
        if let Some(resolved) = self.resolve_outside_store(base)? {
            return Ok(Some(resolved));
        }
        if self.env.no_secret_store() {
            return Ok(None);
        }
        self.in_store(base, developer)
    }

    /// As [`resolve`](Self::resolve) without the store: the variable `base`, then the file its
    /// `_FILE` twin names. For a secret droidless never stores, so asking for it opens no store.
    pub fn resolve_outside_store(&self, base: &str) -> Result<Option<Resolved>> {
        if let Some(value) = self.env.get(base).filter(|v| !v.is_empty()) {
            return Ok(Some(Resolved {
                secret: Secret::new(value.as_bytes().to_vec()),
                source: Source::Env(base.to_owned()),
                entry: None,
            }));
        }
        let file_variable = format!("{base}_FILE");
        match self.env.get(&file_variable).filter(|v| !v.is_empty()) {
            Some(path) => read_file(&file_variable, PathBuf::from(path)).map(Some),
            None => Ok(None),
        }
    }

    /// Whether `base` is held, and where, without reading its value: the variable, the variable
    /// `base_FILE` (named, the file not opened), then the store's list. For a command that only
    /// reports.
    pub fn locate(&self, base: &str, developer: Option<&str>) -> Result<Option<Located>> {
        if self.env.get(base).is_some_and(|v| !v.is_empty()) {
            return Ok(Some(Located {
                source: Source::Env(base.to_owned()),
                entry: base.to_owned(),
            }));
        }
        let file_variable = format!("{base}_FILE");
        if let Some(path) = self.env.get(&file_variable).filter(|v| !v.is_empty()) {
            return Ok(Some(Located {
                source: Source::File(PathBuf::from(path)),
                entry: file_variable,
            }));
        }
        if self.env.no_secret_store() {
            return Ok(None);
        }
        let store = (self.open)()?;
        let chosen = pick(store.list()?, base, developer)?;
        Ok(chosen.map(|entry| Located {
            entry: entry.name.as_str().to_owned(),
            source: Source::Store(entry.name),
        }))
    }

    fn in_store(&self, base: &str, developer: Option<&str>) -> Result<Option<Resolved>> {
        let store = (self.open)()?;
        let Some(chosen) = pick(store.list()?, base, developer)? else {
            return Ok(None);
        };
        Ok(store.get(&chosen.name)?.map(|(entry, secret)| Resolved {
            secret,
            source: Source::Store(entry.name.clone()),
            entry: Some(entry),
        }))
    }
}

/// The entry of `entries` that `base` names: the developer's, else the bare one; with no
/// developer and no bare one, the only one.
fn pick(entries: Vec<Entry>, base: &str, developer: Option<&str>) -> Result<Option<Entry>> {
    let candidates: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| entry.name.base() == base)
        .collect();
    let chosen = match developer {
        Some(developer) => find(&candidates, Some(developer)).or_else(|| find(&candidates, None)),
        None => match find(&candidates, None) {
            Some(bare) => Some(bare),
            None if candidates.len() > 1 => return Err(several(base, &candidates)),
            None => candidates.first(),
        },
    };
    Ok(chosen.cloned())
}

fn find<'e>(entries: &'e [Entry], developer: Option<&str>) -> Option<&'e Entry> {
    entries
        .iter()
        .find(|entry| entry.name.developer() == developer)
}

/// Several developers' entries fit and none was named: the command line must say which.
fn several(base: &str, entries: &[Entry]) -> Error {
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    Error::new(
        Stage::Usage,
        format!("several entries are named {base} ({})", names.join(", ")),
    )
    .with_fix("pass --developer")
}

/// The file's bytes, straight into a `Secret`. The error never quotes them.
fn read_file(variable: &str, path: PathBuf) -> Result<Resolved> {
    let secret = fs::read_secret(&path, crate::store::VALUE_MAX).map_err(|error| {
        let prefix = format!("{}: ", path.display());
        let Some(os_error) = error.cause().strip_prefix(&prefix) else {
            // Not a failure of the system: the file is too large, and the error says so.
            return error;
        };
        Error::new(
            Stage::Config,
            format!(
                "{variable} names {}, which cannot be read: {os_error}",
                path.display()
            ),
        )
        .with_fix("check the path and its permissions")
    })?;
    Ok(Resolved {
        secret,
        source: Source::File(path),
        entry: None,
    })
}

#[cfg(test)]
#[path = "resolve_test.rs"]
mod tests;
