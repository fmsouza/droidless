//! `droidless secrets status`, `list`, `init` and `passwd`.

use std::fmt::Write as _;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Error, Os, Result, Stage, rfc3339};
use droidless_secrets::{Adapter, SecretStore as _, remember, remembered};
use droidless_vault::{Held, KeyCache, Place};
use serde_json::json;

use crate::cli::DryRun;
use crate::context::Context;

/// Which adapter holds the secrets and why, and what is known of it without asking anything.
pub(crate) fn status(context: &mut Context<'_>) -> Result<()> {
    let (store, choice) = context.store()?;
    let (adapter, reason, remembered) = (choice.adapter, choice.reason.clone(), choice.remembered);
    let status = store.status()?;
    // An agent that cannot be reached holds nothing that can be seen: status still answers.
    let held = context.places().held().unwrap_or_default();
    let screen_lock = screen_lock(context.env.os(), context.config.unlock.lock_on_screen_lock);
    // Only the vault is locked by droidless; another store has no unlock to hold.
    let locked = adapter == Adapter::Vault && status.locked.unwrap_or(true);

    let mut human = format!(
        "Secrets are kept in {} ({reason}).\nlocation: {}\nentries: {}\nlocked: {}\nscreen lock: {screen_lock}",
        adapter.label(),
        status.location,
        status.entries,
        yes_no(locked),
    );
    for unlock in &held {
        let _ = write!(human, "\nheld: {}", held_line(unlock));
    }
    if !status.detail.is_empty() {
        let _ = write!(human, "\n{}", status.detail);
    }
    let document = json!({
        "adapter": adapter.label(),
        "available": status.available,
        "detail": status.detail,
        "entries": status.entries,
        "held": held,
        "location": status.location,
        "locked": locked,
        "reason": reason,
        "remembered": remembered,
        "screenLock": screen_lock,
    });
    context.ui.result(&human, &document)
}

/// The stored secrets: names and metadata, never a value.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let (store, _) = context.store()?;
    let entries = store.list()?;
    let mut lines = Vec::new();
    let mut documents = Vec::new();
    for entry in &entries {
        let metadata = &entry.metadata;
        let created = rfc3339(UNIX_EPOCH + Duration::from_secs(metadata.created));
        let mut line = format!(
            "{}  {}  {}",
            entry.name.as_str(),
            metadata.kind.label(),
            created.get(..10).unwrap_or(&created)
        );
        for (key, value) in &metadata.fields {
            let _ = write!(line, "  {key}={value}");
        }
        lines.push(line);
        documents.push(json!({
            "created": created,
            "developer": metadata.developer,
            "expires": metadata.expires.map(|at| rfc3339(UNIX_EPOCH + Duration::from_secs(at))),
            "fields": metadata.fields,
            "kind": metadata.kind.label(),
            "name": entry.name.as_str(),
        }));
    }
    let human = if lines.is_empty() {
        "No secrets are stored.".to_owned()
    } else {
        lines.join("\n")
    };
    context.ui.result(&human, &json!({ "entries": documents }))
}

/// Creates the vault when it is the store chosen; any other store needs no setup.
pub(crate) fn init(context: &mut Context<'_>, args: &DryRun) -> Result<()> {
    let (_, choice) = context.store()?;
    let adapter = choice.adapter;
    if adapter != Adapter::Vault {
        let store = context.open(adapter)?;
        store.probe()?;
        let location = store.status()?.location;
        let label = adapter.label();
        return context.ui.result(
            &format!("The {label} needs no setup."),
            &json!({
                "adapter": label,
                "created": false,
                "dryRun": args.dry_run,
                "location": location,
            }),
        );
    }
    let vault = context.vault()?;
    let location = vault.status()?.location;
    if args.dry_run {
        if vault.id()?.is_some() {
            return Err(already_there(&location));
        }
        return context.ui.result(
            &format!("Would create the vault at {location}."),
            &json!({
                "adapter": "vault",
                "created": false,
                "dryRun": true,
                "location": location,
            }),
        );
    }
    vault.init()?;
    if remembered(&context.dirs)?.is_none() {
        remember(
            &context.dirs,
            Adapter::Vault,
            context.seams.clock.now(),
            &*context.seams.random,
        )
        .map_err(|error| {
            Error::new(
                Stage::Config,
                format!(
                    "the vault was created, but droidless could not record that it holds your \
                     entries ({})",
                    error.cause()
                ),
            )
            .with_fix("set secrets.backend in config.yml to vault")
        })?;
    }
    context.ui.result(
        &format!("Created the vault at {location}."),
        &json!({
            "adapter": "vault",
            "created": true,
            "dryRun": false,
            "location": location,
        }),
    )
}

/// Changes the vault's passphrase; with `--dry-run`, only checks the old one.
pub(crate) fn passwd(context: &mut Context<'_>, args: &DryRun) -> Result<()> {
    let (_, choice) = context.store()?;
    if choice.adapter != Adapter::Vault {
        return Err(Error::new(
            Stage::Config,
            format!(
                "the {} has no passphrase of droidless's",
                choice.adapter.label()
            ),
        )
        .with_fix("change it with the system's own tool"));
    }
    let vault = context.vault()?;
    if args.dry_run {
        vault.data_key()?;
        return context.ui.result(
            "The passphrase is right; nothing was changed.",
            &json!({ "changed": false, "dryRun": true }),
        );
    }
    vault.change_passphrase()?;
    context.ui.result(
        "The vault's passphrase was changed.",
        &json!({ "changed": true, "dryRun": false }),
    )
}

/// What the screen locking does to an unlock here: only the macOS agent watches for it.
fn screen_lock(os: Os, enabled: bool) -> &'static str {
    match (enabled, os) {
        (false, _) => "off",
        (true, Os::Macos) => "ends an unlock",
        (true, Os::Linux | Os::Windows) => "no effect on this system",
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// One held unlock, as a line: where it is and when it ends.
fn held_line(held: &Held) -> String {
    let place = match held.place {
        Place::Agent => "agent",
        Place::KernelKeyring => "kernel keyring",
    };
    let until = rfc3339(UNIX_EPOCH + Duration::from_secs(held.until));
    let mut line = format!("{place} until {until}");
    if let Some(idle) = held.idle_until {
        let _ = write!(
            line,
            ", or {} without use",
            rfc3339(UNIX_EPOCH + Duration::from_secs(idle))
        );
    }
    line
}

fn already_there(location: &str) -> Error {
    Error::new(
        Stage::Config,
        format!("there is a secret store already at {location}"),
    )
    .with_fix("change its passphrase with droidless secrets passwd, or move it away first")
}

#[cfg(test)]
#[path = "secrets_test.rs"]
mod tests;
