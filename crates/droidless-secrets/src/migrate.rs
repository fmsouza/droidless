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
        .with_fix(format!(
            "remove each from {target} with droidless secrets rm NAME --store {target}, then try \
             again"
        )));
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
        if let Err(failure) = copy_one(from, to, entry) {
            // A copy whose `put` went through is in the target, whatever the read-back said.
            let mut left = report.copied.clone();
            if failure.put_done {
                left.push(entry.name.as_str().to_owned());
            }
            return Err(stopped(entry, target, &report.from, &failure.cause, &left));
        }
        report.copied.push(entry.name.as_str().to_owned());
    }
    if entries.is_empty() {
        return Ok(report);
    }
    if confirm_removal(&entries)? {
        for (index, entry) in entries.iter().enumerate() {
            let result = from.remove(&entry.name);
            match result {
                Ok(true) => report.removed.push(entry.name.as_str().to_owned()),
                Ok(false) => {}
                Err(cause) => {
                    let rest = names(entries.get(index..).unwrap_or_default());
                    return Err(removal_stopped(entry, &report, cause.cause(), &rest));
                }
            }
        }
    } else {
        report.kept = names(&entries);
    }
    Ok(report)
}

fn removal_stopped(entry: &Entry, report: &MigrateReport, cause: &str, rest: &[String]) -> Error {
    let removed = if report.removed.is_empty() {
        "none".to_owned()
    } else {
        report.removed.join(", ")
    };
    Error::new(
        Stage::Config,
        format!(
            "could not remove {} from {}: {cause}; already removed: {removed}",
            entry.name.as_str(),
            report.from
        ),
    )
    .with_fix(format!(
        "still in {from}: {}; every entry is in {} already, so remove the rest with droidless \
         secrets rm NAME --store {from}",
        rest.join(", "),
        report.to,
        from = report.from,
    ))
}

fn names(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry.name.as_str().to_owned())
        .collect()
}

/// Why a copy stopped, and whether its `put` had gone through by then.
struct CopyFailure {
    cause: String,
    put_done: bool,
}

/// Copies one entry, then reads it back from the target and compares value and metadata.
fn copy_one(
    from: &dyn SecretStore,
    to: &dyn SecretStore,
    entry: &Entry,
) -> std::result::Result<(), CopyFailure> {
    let before = |cause: String| CopyFailure {
        cause,
        put_done: false,
    };
    let after = |cause: String| CopyFailure {
        cause,
        put_done: true,
    };
    let (found, secret) = from
        .get(&entry.name)
        .map_err(|e| before(e.cause().to_owned()))?
        .ok_or_else(|| before("it is gone from the old store".to_owned()))?;
    to.put(&found, &secret)
        .map_err(|e| before(e.cause().to_owned()))?;
    let copy = to
        .get(&entry.name)
        .map_err(|e| after(e.cause().to_owned()))?;
    match copy {
        Some((copied, value)) if copied == found && value.expose() == secret.expose() => Ok(()),
        _ => Err(after("the copy differs from the original".to_owned())),
    }
}

fn stopped(entry: &Entry, target: &str, source: &str, cause: &str, copied: &[String]) -> Error {
    let name = entry.name.as_str();
    let left = if copied.is_empty() {
        format!("nothing was removed from {source} and nothing was copied to {target}")
    } else {
        format!(
            "nothing was removed from {source}; the copies in {target} ({}) stay there: remove \
             each with droidless secrets rm NAME --store {target}",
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
