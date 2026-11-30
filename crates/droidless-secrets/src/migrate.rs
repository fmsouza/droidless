//! Moving every entry from one store to another.

use std::collections::BTreeSet;

use droidless_core::{Error, Result, Stage};

use crate::{Entry, EntryName, SecretStore};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MigrateReport {
    pub from: String,
    pub to: String,
    pub copied: Vec<String>,
    pub removed: Vec<String>,
    pub kept: Vec<String>,
}

pub fn migrate(
    from: &dyn SecretStore,
    to: &dyn SecretStore,
    dry_run: bool,
    confirm_removal: &mut dyn FnMut(&[Entry]) -> Result<bool>,
) -> Result<MigrateReport> {
    let entries = from.list()?;
    let target = to.adapter().label();
    let held: BTreeSet<EntryName> = to.list()?.into_iter().map(|e| e.name).collect();
    let clashes: Vec<&str> = entries
        .iter()
        .filter(|entry| held.contains(&entry.name))
        .map(|entry| entry.name.as_str())
        .collect();
    if !clashes.is_empty() {
        return Err(Error::new(
            Stage::Config,
            format!("{target} already has {}", clashes.join(", ")),
        )
        .with_fix("remove them there first"));
    }
    let mut report = MigrateReport {
        from: from.adapter().label().to_owned(),
        to: target.to_owned(),
        copied: Vec::new(),
        removed: Vec::new(),
        kept: Vec::new(),
    };
    if dry_run {
        report.kept = names(&entries);
        return Ok(report);
    }
    for entry in &entries {
        copy_one(from, to, entry)
            .map_err(|cause| stopped(entry, target, &report.from, &cause, &report.copied))?;
        report.copied.push(entry.name.as_str().to_owned());
    }
    if entries.is_empty() {
        return Ok(report);
    }
    if confirm_removal(&entries)? {
        for entry in &entries {
            from.remove(&entry.name).map_err(|cause| {
                Error::new(
                    Stage::Config,
                    format!(
                        "could not remove {} from {}: {}",
                        entry.name.as_str(),
                        report.from,
                        cause.cause()
                    ),
                )
                .with_fix(format!(
                    "every entry is in {target} already; remove the rest from {} by hand",
                    report.from
                ))
            })?;
            report.removed.push(entry.name.as_str().to_owned());
        }
    } else {
        report.kept = names(&entries);
    }
    Ok(report)
}

fn names(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry.name.as_str().to_owned())
        .collect()
}

/// Copies one entry, then reads it back from the target and compares value and metadata.
fn copy_one(
    from: &dyn SecretStore,
    to: &dyn SecretStore,
    entry: &Entry,
) -> std::result::Result<(), String> {
    let (found, secret) = from
        .get(&entry.name)
        .map_err(|e| e.cause().to_owned())?
        .ok_or("it is gone from the old store")?;
    to.put(&found, &secret).map_err(|e| e.cause().to_owned())?;
    let copy = to.get(&entry.name).map_err(|e| e.cause().to_owned())?;
    match copy {
        Some((copied, value)) if copied == found && value.expose() == secret.expose() => Ok(()),
        _ => Err("the copy differs from the original".to_owned()),
    }
}

fn stopped(entry: &Entry, target: &str, source: &str, cause: &str, copied: &[String]) -> Error {
    let name = entry.name.as_str();
    let left = if copied.is_empty() {
        format!("nothing was removed from {source} and nothing was copied to {target}")
    } else {
        format!(
            "nothing was removed from {source}; the copies in {target} ({}) stay there, and \
             you can remove them by hand or with `droidless secrets rm`",
            copied.join(", ")
        )
    };
    Error::new(
        Stage::Config,
        format!("could not copy {name} to {target}: {cause}"),
    )
    .with_fix(format!("{left}, then try again"))
}

#[cfg(test)]
#[path = "migrate_test.rs"]
mod tests;
