//! `droidless secrets status`, `list`, `init` and `passwd`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Backend, Error, Os, Result, Secret, Stage, fs, parse_date, rfc3339};
use droidless_secrets::{
    Adapter, Entry, EntryName, Kind, Metadata, SecretStore, VALUE_MAX, migrate as move_all,
    remember, remembered,
};
use droidless_vault::{Held, KeyCache, Place};
use serde_json::json;

use crate::cli::{DryRun, ExportArgs, ImportArgs, ListArgs, MigrateArgs, RmArgs};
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

/// The stored secrets: names and metadata, never a value. Those of the store in use, or of the
/// adapter `--store` names.
pub(crate) fn list(context: &mut Context<'_>, args: &ListArgs) -> Result<()> {
    let store = match args.store.as_deref() {
        Some(label) => context.open(adapter_named(label)?)?,
        None => context.store()?.0,
    };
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
        vault.check_passphrase()?;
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
pub(super) fn held_line(held: &Held) -> String {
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

/// Stores the contents of a file as a secret.
pub(crate) fn import(context: &mut Context<'_>, args: &ImportArgs) -> Result<()> {
    let name = entry_name(context, &args.name)?;
    let kind = match &args.kind {
        Some(label) => Kind::from_label(label).ok_or_else(|| {
            Error::new(Stage::Usage, format!("\"{label}\" is not a kind of secret"))
                .with_fix("use service-account, upload-key, password or generic")
        })?,
        None => Kind::for_name(name.base()),
    };
    if kind == Kind::GoogleSession {
        return Err(Error::new(
            Stage::Usage,
            "google-session entries are made by droidless auth login",
        )
        .with_fix("run droidless auth login"));
    }
    let expires = args.expires.as_deref().map(parse_expiry).transpose()?;
    let fields = parse_fields(&args.fields)?;
    let secret = fs::read_secret(&args.file, VALUE_MAX)?;
    if kind == Kind::ServiceAccount {
        check_service_account(&args.file, &secret)?;
    }
    let (store, _) = context.store()?;
    let entry = Entry {
        name: name.clone(),
        metadata: Metadata {
            kind,
            developer: name.developer().map(str::to_owned),
            created: now(context),
            expires,
            fields,
        },
    };
    let placed = store_from_file(
        context,
        &*store,
        &entry,
        &secret,
        &Source {
            file: &args.file,
            delete_file: args.delete_file,
            dry_run: args.dry.dry_run,
        },
    )?;
    let replaced = placed.replaced;
    let mut document = placed.fields(&name);
    if let Some(object) = document.as_object_mut() {
        object.insert("kind".to_owned(), json!(kind.label()));
    }
    let human = match placed.state {
        State::DryRun => {
            let verb = if replaced { "replace" } else { "store" };
            format!(
                "Would {verb} the entry {name} ({}).",
                kind.label(),
                name = name.as_str()
            )
        }
        State::Declined => format!("The entry {} was left as it was.", name.as_str()),
        State::Stored => format!(
            "Stored the entry {} ({}){}.",
            name.as_str(),
            kind.label(),
            if replaced {
                ", replacing the old one"
            } else {
                ""
            }
        ),
    };
    context.ui.result(&human, &document)
}

/// The seconds since the epoch on the context's clock.
pub(super) fn now(context: &Context<'_>) -> u64 {
    context
        .seams
        .clock
        .now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The file an entry is made from, and what was asked about it.
pub(super) struct Source<'a> {
    pub(super) file: &'a Path,
    pub(super) delete_file: bool,
    pub(super) dry_run: bool,
}

/// What `store_from_file` did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    DryRun,
    Declined,
    Stored,
}

/// The outcome of `store_from_file`.
pub(super) struct Placed {
    pub(super) state: State,
    pub(super) replaced: bool,
    pub(super) deleted_file: bool,
}

impl Placed {
    /// The `name`, `replaced`, `deletedFile` and `dryRun` fields every import answers with.
    pub(super) fn fields(&self, name: &EntryName) -> serde_json::Value {
        json!({
            "deletedFile": self.deleted_file,
            "dryRun": self.state == State::DryRun,
            "name": name.as_str(),
            "replaced": self.replaced,
        })
    }
}

/// The flow that `secrets import` and `auth service-account import` share, from a read file to
/// a stored entry: asks before replacing an entry of the same name (declined: nothing is
/// stored), puts the entry through `store`, then deals with the file. With `--dry-run` it only
/// looks.
pub(super) fn store_from_file(
    context: &mut Context<'_>,
    store: &dyn SecretStore,
    entry: &Entry,
    secret: &Secret,
    source: &Source<'_>,
) -> Result<Placed> {
    let name = entry.name.as_str();
    let replaced = store.list()?.iter().any(|held| held.name == entry.name);
    if source.dry_run {
        return Ok(Placed {
            state: State::DryRun,
            replaced,
            deleted_file: false,
        });
    }
    if replaced && !context.confirm(&format!("Replace the entry {name}?"))? {
        return Ok(Placed {
            state: State::Declined,
            replaced: false,
            deleted_file: false,
        });
    }
    store.put(entry, secret)?;
    let deleted_file = delete_source(context, source.file, name, source.delete_file)?;
    Ok(Placed {
        state: State::Stored,
        replaced,
        deleted_file,
    })
}

/// Writes a stored secret, in clear, to a file that does not exist yet.
pub(crate) fn export(context: &mut Context<'_>, args: &ExportArgs) -> Result<()> {
    let name = entry_name(context, &args.name)?;
    let (store, _) = context.store()?;
    let out = args.out.display().to_string();
    if fs::exists(&args.out) {
        return Err(
            Error::new(Stage::Config, format!("{out} exists")).with_fix("choose another path")
        );
    }
    if args.dry.dry_run {
        if !store.list()?.iter().any(|entry| entry.name == name) {
            return Err(no_entry(&name));
        }
        if fs::exists(&args.out) {
            return Err(
                Error::new(Stage::Config, format!("{out} exists")).with_fix("choose another path")
            );
        }
        return context.ui.result(
            &format!("Would write the entry {} to {out}.", name.as_str()),
            &json!({ "dryRun": true, "name": name.as_str(), "out": out }),
        );
    }
    let (_, secret) = store.get(&name)?.ok_or_else(|| no_entry(&name))?;
    fs::write_new_private(&args.out, secret.expose())?;
    context.ui.message(&format!(
        "The copy in {out} is in clear; delete it when you are done with it."
    ));
    context.ui.result(
        &format!("Wrote the entry {} to {out}.", name.as_str()),
        &json!({ "dryRun": false, "name": name.as_str(), "out": out }),
    )
}

/// Removes a stored secret, after asking: from the store in use, or from the adapter `--store`
/// names, such as the one a `migrate` left copies in.
pub(crate) fn rm(context: &mut Context<'_>, args: &RmArgs) -> Result<()> {
    let name = entry_name(context, &args.name)?;
    let store = match args.store.as_deref() {
        Some(label) => context.open(adapter_named(label)?)?,
        None => context.store()?.0,
    };
    if !store.list()?.iter().any(|entry| entry.name == name) {
        return Err(no_entry(&name));
    }
    let document = |removed: bool| json!({ "dryRun": args.dry.dry_run, "name": name.as_str(), "removed": removed });
    if args.dry.dry_run {
        return context.ui.result(
            &format!("Would remove the entry {}.", name.as_str()),
            &document(false),
        );
    }
    let question = format!(
        "Remove the entry {}? It cannot be recovered.",
        name.as_str()
    );
    if !context.confirm(&question)? {
        return context.ui.result(
            &format!("The entry {} was kept.", name.as_str()),
            &document(false),
        );
    }
    let removed = store.remove(&name)?;
    let human = if removed {
        format!("Removed the entry {}.", name.as_str())
    } else {
        format!("The entry {} was already gone.", name.as_str())
    };
    context.ui.result(&human, &document(removed))
}

/// Moves every entry to another adapter. The entries are in the remembered store when it is not
/// the one chosen, else in the chosen one.
pub(crate) fn migrate(context: &mut Context<'_>, args: &MigrateArgs) -> Result<()> {
    let target = adapter_named(&args.to)?;
    let (chosen_store, choice) = context.store()?;
    let chosen = choice.adapter;
    let (source, from) = match remembered(&context.dirs)? {
        Some(held) if held != chosen => (held, context.open(held)?),
        _ => (chosen, chosen_store),
    };
    if source == target {
        return Err(Error::new(
            Stage::Usage,
            format!("the secrets are already in {}", target.label()),
        )
        .with_fix("name another adapter"));
    }
    let interaction = context.settings.interaction;
    if !args.dry.dry_run && !interaction.yes && (interaction.no_input || !interaction.terminal) {
        let held = from.list()?.len();
        if held > 0 {
            return Err(Error::new(
                Stage::Input,
                format!(
                    "this would ask: Remove the {held} entries from {}, now that {} has them?",
                    source.label(),
                    target.label()
                ),
            )
            .with_fix("pass --yes"));
        }
    }
    let to = context.open(target)?;
    if target == Adapter::Vault && !args.dry.dry_run {
        let vault = context.vault_store()?;
        if vault.id()?.is_none() {
            vault.init()?;
        }
    }
    let (from_label, to_label) = (source.label(), target.label());
    let mut recorded = false;
    // Every copy has been read back when this is asked, so the target holds the entries from
    // here on, whatever the removal does.
    let mut ask = |entries: &[Entry]| {
        record(context, target)?;
        recorded = true;
        let question = format!(
            "Remove the {} entries from {from_label}, now that {to_label} has them?",
            entries.len()
        );
        context.confirm(&question)
    };
    let report = move_all(&*from, &*to, args.dry.dry_run, &mut ask)?;
    if args.dry.dry_run {
        let human = format!(
            "Would move {} entries from {from_label} to {to_label}.",
            report.kept.len()
        );
        return context.ui.result(&human, &report_document(&report, true)?);
    }
    if !recorded {
        record(context, target)?;
    }
    if !report.kept.is_empty() {
        context.ui.message(&format!(
            "The originals stay in {from_label}: {}. Remove each with droidless secrets rm NAME \
             --store {from_label}.",
            report.kept.join(", ")
        ));
    }
    let human = format!(
        "Moved {} entries from {from_label} to {to_label}; removed {} from {from_label}.",
        report.copied.len(),
        report.removed.len()
    );
    context.ui.result(&human, &report_document(&report, false)?)
}

/// The adapter a `--to` or `--store` option names.
fn adapter_named(label: &str) -> Result<Adapter> {
    Adapter::from_label(label).ok_or_else(|| {
        Error::new(Stage::Usage, format!("\"{label}\" is not an adapter"))
            .with_fix("use keychain, credential-manager, secret-service, vault or helper")
    })
}

fn report_document(
    report: &droidless_secrets::MigrateReport,
    dry_run: bool,
) -> Result<serde_json::Value> {
    let mut document = serde_json::to_value(report).map_err(|error| {
        Error::new(
            Stage::Run,
            format!("the report could not be written: {error}"),
        )
        .with_fix("report this as a bug")
    })?;
    if let Some(object) = document.as_object_mut() {
        object.insert("dryRun".to_owned(), json!(dry_run));
    }
    Ok(document)
}

/// Records that `target` holds the entries, and says what to set when the config names another
/// adapter: the next command would otherwise open the store the entries left.
fn record(context: &mut Context<'_>, target: Adapter) -> Result<()> {
    let label = target.label();
    let backend = context.config.store.backend;
    if backend != Backend::Auto && backend.label() != label {
        context.ui.message(&format!(
            "config.yml names {}; set secrets.backend to {label} so droidless uses it.",
            backend.label()
        ));
    }
    remember(
        &context.dirs,
        target,
        context.seams.clock.now(),
        &*context.seams.random,
    )
    .map_err(|error| {
        Error::new(
            Stage::Config,
            format!(
                "the entries were copied to {label}, but droidless could not record that it holds \
                 them ({})",
                error.cause()
            ),
        )
        .with_fix(format!("set secrets.backend in config.yml to {label}"))
    })
}

/// The name as typed, with the `--developer` account appended when it names none. The config's
/// developer is not used: it would make an entry stored without one unreachable.
fn entry_name(context: &Context<'_>, text: &str) -> Result<EntryName> {
    match context.global.developer.as_deref() {
        Some(developer) if !text.contains('@') => EntryName::parse(&format!("{text}@{developer}")),
        _ => EntryName::parse(text),
    }
}

fn no_entry(name: &EntryName) -> Error {
    Error::new(
        Stage::Config,
        format!("there is no entry {}", name.as_str()),
    )
    .with_fix("see droidless secrets list")
}

fn parse_expiry(text: &str) -> Result<u64> {
    parse_date(text)
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_secs())
        .ok_or_else(|| {
            Error::new(Stage::Usage, format!("\"{text}\" is not a date"))
                .with_fix("write it as YYYY-MM-DD")
        })
}

fn parse_fields(fields: &[String]) -> Result<BTreeMap<String, String>> {
    fields
        .iter()
        .map(|field| {
            field
                .split_once('=')
                .filter(|(key, _)| !key.is_empty())
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .ok_or_else(|| {
                    Error::new(Stage::Usage, format!("\"{field}\" is not KEY=VALUE"))
                        .with_fix("write --field KEY=VALUE")
                })
        })
        .collect()
}

/// What a service account key file must say about itself; every other key is skipped unread.
#[derive(serde::Deserialize)]
struct KeyType {
    #[serde(rename = "type")]
    kind: String,
}

/// Refuses a file that is not a Google service account key. The error names the path, never
/// the contents.
fn check_service_account(path: &Path, secret: &Secret) -> Result<()> {
    // Only an object is parsed: a serde error about any other value would quote it.
    let object = secret
        .expose()
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b'{');
    let is_key = object
        && serde_json::from_slice::<KeyType>(secret.expose())
            .is_ok_and(|key| matches!(key.kind.as_str(), "service_account" | "external_account"));
    if is_key {
        return Ok(());
    }
    Err(Error::new(
        Stage::Config,
        format!("{} is not a service account key", path.display()),
    )
    .with_fix("pass the JSON key file made in the Google Cloud console"))
}

/// Deals with the file an entry was made from: deletes it when asked to, or when a person says
/// so at a terminal; otherwise keeps it and says so. Whether it was deleted.
pub(super) fn delete_source(
    context: &mut Context<'_>,
    file: &Path,
    name: &str,
    delete_file: bool,
) -> Result<bool> {
    let path = file.display().to_string();
    let interaction = context.settings.interaction;
    let delete = if delete_file {
        true
    } else if interaction.terminal && !interaction.no_input && !interaction.yes {
        context.confirm(&format!("Delete {path}, now that it is in the store?"))?
    } else {
        false
    };
    if delete {
        fs::remove(file).map_err(|error| {
            Error::new(
                Stage::Config,
                format!(
                    "the entry {} was stored, but {path} could not be deleted ({})",
                    name,
                    error.cause()
                ),
            )
            .with_fix("delete the file by hand")
        })?;
    } else if !delete_file {
        context.ui.message(&format!(
            "{path} still holds the secret in clear; delete it, or import with --delete-file."
        ));
    }
    Ok(delete)
}

#[cfg(test)]
#[path = "secrets_test.rs"]
mod tests;
