//! `droidless signing upload-key …`: make, import, show and export the key that signs bundles
//! (D19, D20, D22).

use std::collections::BTreeMap;
use std::sync::Arc;

use droidless_artifact::{Certificate, KeyAlgorithm};
use droidless_core::{Error, OutputMode, Result, Secret, Stage, fs};
use droidless_sdk::{Jdk, require_jdk};
use droidless_secrets::{
    Entry, EntryName, Kind, Located, Metadata, Resolver, Source, store_or_rescue,
};
use droidless_sign::{
    Made, certificate, create_key, import_key, keystore_dir, resolve_upload_key, sweep_stale,
    write_keystore,
};
use serde_json::{Value, json};

use crate::cli::{
    ToolFlags, UploadKeyCreateArgs, UploadKeyExportArgs, UploadKeyImportArgs, UploadKeyShowArgs,
};
use crate::context::Context;

/// The entry that holds the upload keystore when neither `--entry` nor `droidless.yml` names one.
const DEFAULT_ENTRY: &str = "DROIDLESS_UPLOAD_KEYSTORE";
/// The alias of a new key when none is named.
const DEFAULT_ALIAS: &str = "upload";
/// The distinguished name of a new key's certificate when there is no package to name.
const DEFAULT_DNAME: &str = "CN=droidless upload key";
/// The passwords of the keystore `import` reads, in the environment or a file (`NAME_FILE`).
const IMPORT_STORE_PASSWORD: &str = "DROIDLESS_IMPORT_STORE_PASSWORD";
const IMPORT_KEY_PASSWORD: &str = "DROIDLESS_IMPORT_KEY_PASSWORD";
const REGISTER: &str = "Register it in Play Console: a new app takes it from the first bundle you \
                        upload; for an app that has an upload key, request an upload key reset \
                        with the certificate that droidless signing upload-key export writes.";

/// `droidless signing upload-key create`: a new key made by `keytool`, kept in the store.
///
/// # Errors
///
/// Fails in the `sign` stage when the entry exists or `keytool` fails, in the `sdk` stage when
/// there is no JDK, and in the `config` stage when the store refuses the key.
pub(crate) fn create(context: &mut Context<'_>, args: &UploadKeyCreateArgs) -> Result<()> {
    let (_, _, name) = names(context, args.entry.as_deref())?;
    let dir = keystore_dir(&context.dirs)?;
    sweep_stale(&dir)?;
    refuse_existing(context, &name)?;
    let alias = match &args.alias {
        Some(alias) => alias.clone(),
        None => project_alias(context)?.unwrap_or_else(|| DEFAULT_ALIAS.to_owned()),
    };
    if args.dry.dry_run {
        let human = format!("Would make upload key {alias} in {}.", name.as_str());
        return context
            .ui
            .result(&human, &document(&name, &alias, None, true));
    }
    let dname = match &args.dname {
        Some(dname) => dname.clone(),
        None => context
            .require_app()
            .map_or_else(|_| DEFAULT_DNAME.to_owned(), |app| format!("CN={app}")),
    };
    let jdk = jdk(context, &args.tools)?;
    let made = create_key(
        &*context.seams.runner,
        &jdk.home,
        &dir,
        &alias,
        &dname,
        &*context.seams.random,
    )?;
    keep(context, &name, &made)?;
    made_result(context, "Made", &name, &made)
}

/// `droidless signing upload-key import <file>`: a JKS or PKCS #12 keystore turned into the
/// upload key, kept in the store.
///
/// # Errors
///
/// Fails as `create` does, and in the `input` stage when a password is needed and cannot be asked.
pub(crate) fn import(context: &mut Context<'_>, args: &UploadKeyImportArgs) -> Result<()> {
    let (_, _, name) = names(context, args.entry.as_deref())?;
    let dir = keystore_dir(&context.dirs)?;
    sweep_stale(&dir)?;
    refuse_existing(context, &name)?;
    if !fs::exists(&args.file) {
        return Err(Error::new(
            Stage::Config,
            format!("{} does not exist", args.file.display()),
        )
        .with_fix("pass the keystore file to import"));
    }
    let alias = match &args.alias {
        Some(alias) => Some(alias.clone()),
        None => project_alias(context)?,
    };
    if args.dry.dry_run {
        let human = format!(
            "Would import the upload key of {} into {}.",
            args.file.display(),
            name.as_str()
        );
        let shown = alias.as_deref().unwrap_or(DEFAULT_ALIAS);
        return context
            .ui
            .result(&human, &document(&name, shown, None, true));
    }
    let jdk = jdk(context, &args.tools)?;
    let store_password = store_password(context)?;
    let key_password = key_password(context)?;
    let made = import_key(
        &*context.seams.runner,
        &jdk.home,
        &dir,
        &args.file,
        &store_password,
        key_password.as_ref(),
        alias.as_deref(),
        &*context.seams.random,
    )?;
    keep(context, &name, &made)?;
    made_result(context, "Imported", &name, &made)
}

/// `droidless signing upload-key show`: where the key is and what its certificate is, from the
/// store's list and the environment's names alone: no secret is read.
///
/// # Errors
///
/// Fails in the `sign` stage when nothing holds the key.
pub(crate) fn show(context: &mut Context<'_>, args: &UploadKeyShowArgs) -> Result<()> {
    let (base, developer, _) = names(context, args.entry.as_deref())?;
    let (key, password) = {
        let resolver = resolver(context);
        let key = resolver
            .locate(&base, developer.as_deref())?
            .ok_or_else(|| no_upload_key(&base))?;
        let password = resolver.locate(&format!("{base}_PASSWORD"), developer.as_deref())?;
        (key, password)
    };
    let fields = match &key.source {
        Source::Store(held) => {
            let (store, _) = context.store()?;
            store
                .list()?
                .into_iter()
                .find(|entry| entry.name == *held)
                .map(|entry| entry.metadata.fields)
                .unwrap_or_default()
        }
        Source::Env(_) | Source::File(_) => BTreeMap::new(),
    };
    let field = |name: &str| fields.get(name).cloned();
    let alias = project_alias(context)?.or_else(|| field("alias"));
    let from = |located: &Located| match &located.source {
        Source::Env(name) => format!("the variable {name}"),
        Source::File(path) => format!("the file {} ({})", path.display(), located.entry),
        Source::Store(name) => format!("the store entry {}", name.as_str()),
    };
    let mut lines = vec![format!("Upload key {} is in {}.", key.entry, from(&key))];
    let details = [
        ("Alias", alias.clone()),
        ("Certificate SHA-256", field("certificateSha256")),
        ("Key", field("keyAlgorithm")),
        ("Valid until", field("notAfter")),
    ];
    for (label, value) in details {
        if let Some(value) = value {
            lines.push(format!("{label}: {value}"));
        }
    }
    lines.push(match &password {
        Some(found) => format!("Password: in {}.", from(found)),
        None => "Password: not found.".to_owned(),
    });
    let source = match key.source {
        Source::Env(_) => "environment",
        Source::File(_) => "file",
        Source::Store(_) => "store",
    };
    let value = json!({
        "entry": key.entry,
        "source": source,
        "alias": alias,
        "certificateSha256": field("certificateSha256"),
        "keyAlgorithm": field("keyAlgorithm"),
        "notAfter": field("notAfter"),
        "passwordHeld": password.is_some(),
        "dryRun": false,
    });
    context.ui.result(&lines.join("\n"), &value)
}

/// `droidless signing upload-key export`: the certificate as PEM, to the standard output or to a
/// new file.
///
/// # Errors
///
/// Fails in the `sign` stage when no key is found or `keytool` fails, in the `config` stage when
/// `--out` exists.
pub(crate) fn export(context: &mut Context<'_>, args: &UploadKeyExportArgs) -> Result<()> {
    let (base, developer, name) = names(context, args.entry.as_deref())?;
    if let Some(out) = &args.out
        && fs::exists(out)
    {
        return Err(
            Error::new(Stage::Config, format!("{} exists", out.display()))
                .with_fix("choose another --out, or move it away"),
        );
    }
    let dir = keystore_dir(&context.dirs)?;
    sweep_stale(&dir)?;
    let alias = project_alias(context)?;
    let key = resolve_upload_key(
        &resolver(context),
        &base,
        developer.as_deref(),
        alias.as_deref(),
    )?;
    let jdk = jdk(context, &args.tools)?;
    let (parsed, pem) = {
        let keystore = write_keystore(&dir, &key.keystore, &*context.seams.random)?;
        certificate(&*context.seams.runner, &jdk.home, &keystore, &key)?
    };
    if let Some(out) = &args.out {
        fs::write_new_with(out, &*context.seams.random, &mut |file| {
            file.write_all(pem.as_bytes()).map_err(|e| {
                Error::new(
                    Stage::Config,
                    format!("cannot write {}: {e}", out.display()),
                )
                .with_fix("check the directory and its space")
            })
        })?;
    }
    let mut value = document(&name, &key.alias, Some(&parsed), false);
    if let Some(object) = value.as_object_mut() {
        object.insert("certificate".to_owned(), json!(pem));
        object.insert(
            "out".to_owned(),
            json!(args.out.as_ref().map(|out| out.display().to_string())),
        );
    }
    match &args.out {
        Some(out) => {
            let human = format!(
                "Wrote the certificate of {} (SHA-256 {}) to {}.",
                key.alias,
                parsed.sha256,
                out.display()
            );
            context.ui.result(&human, &value)
        }
        None if context.ui.mode() == OutputMode::Json => context.ui.result(&pem, &value),
        None => context.ui.text(&pem),
    }
}

/// The entry's base name, the developer and the stored name: `--entry`, else `droidless.yml`'s
/// `signing.uploadKey`, else the default.
fn names(context: &Context<'_>, flag: Option<&str>) -> Result<(String, Option<String>, EntryName)> {
    let base = match flag {
        Some(entry) => entry.to_owned(),
        None => context
            .project_file()?
            .and_then(|file| file.signing.as_ref())
            .and_then(|signing| signing.upload_key.clone())
            .unwrap_or_else(|| DEFAULT_ENTRY.to_owned()),
    };
    let developer = context.developer()?.map(str::to_owned);
    let name = EntryName::of(&base, developer.as_deref())?;
    Ok((base, developer, name))
}

/// `signing.alias` of `droidless.yml`.
fn project_alias(context: &Context<'_>) -> Result<Option<String>> {
    Ok(context
        .project_file()?
        .and_then(|file| file.signing.as_ref())
        .and_then(|signing| signing.alias.clone()))
}

/// The resolver over the environment and the command's store.
fn resolver<'c>(context: &'c Context<'_>) -> Resolver<'c> {
    Resolver::new(context.env, move || context.store().map(|(store, _)| store))
}

/// The JDK, as `setup` finds it.
fn jdk(context: &Context<'_>, tools: &ToolFlags) -> Result<Jdk> {
    let pins = (context.seams.sdk_pins)()?;
    let minimum = super::setup::jdk_minimum(context, &pins)?;
    let project = context.project_dir();
    let runner = Arc::clone(&context.seams.runner);
    let places = super::setup::places(context, &project);
    require_jdk(&places, tools.jdk.as_deref(), minimum, &*runner)
}

/// Refuses to make or import a key when a variable would hide what is stored (the resolver reads
/// the environment first), or the store already holds either entry under its exact name. A bare
/// entry does not block a developer's: they are different names.
fn refuse_existing(context: &Context<'_>, name: &EntryName) -> Result<()> {
    let base = name.base();
    for variable in [
        base.to_owned(),
        format!("{base}_FILE"),
        format!("{base}_PASSWORD"),
        format!("{base}_PASSWORD_FILE"),
    ] {
        if context.env.get(&variable).is_some_and(|v| !v.is_empty()) {
            return Err(Error::new(
                Stage::Sign,
                format!("{variable} is set and would hide the upload key droidless stores"),
            )
            .with_fix("unset it, then run this again"));
        }
    }
    let password = EntryName::of(&format!("{base}_PASSWORD"), name.developer())?;
    let (store, _) = context.store()?;
    let held = store.list()?;
    for wanted in [name, &password] {
        if held.iter().any(|entry| entry.name == *wanted) {
            return Err(already(wanted));
        }
    }
    Ok(())
}

fn already(held: &EntryName) -> Error {
    Error::new(
        Stage::Sign,
        format!("the store already holds {}", held.as_str()),
    )
    .with_fix(format!(
        "remove it with droidless secrets rm {0}, or pass --entry <other>",
        held.as_str()
    ))
}

fn no_upload_key(entry: &str) -> Error {
    Error::new(
        Stage::Sign,
        format!("no upload key: droidless found no {entry} in the environment or the store"),
    )
    .with_fix(format!(
        "run droidless signing upload-key create or import, or set {entry}"
    ))
}

/// The password of the keystore to import: the variable or file, else the terminal. Not the
/// variable the stored result is read through: that one must stay unset.
fn store_password(context: &Context<'_>) -> Result<Secret> {
    let found = resolver(context).resolve_outside_store(IMPORT_STORE_PASSWORD)?;
    match found {
        Some(found) => Ok(found.as_password()),
        None => context.ask_secret("Keystore password"),
    }
}

/// The key's own password: the variable or file, else a question where one can be asked; an empty
/// answer means it is the store's.
fn key_password(context: &Context<'_>) -> Result<Option<Secret>> {
    if let Some(found) = resolver(context).resolve_outside_store(IMPORT_KEY_PASSWORD)? {
        return Ok(Some(found.as_password()));
    }
    let interaction = context.settings.interaction;
    if interaction.no_input || !interaction.terminal {
        return Ok(None);
    }
    let typed = context.ask_secret("Key password (press Enter if it is the store's)")?;
    Ok((!typed.expose().is_empty()).then_some(typed))
}

/// Puts the keystore and its password in the store (D20), each through `store_or_rescue`.
fn keep(context: &Context<'_>, name: &EntryName, made: &Made) -> Result<()> {
    let (store, _) = context.store()?;
    let created = super::secrets::now(context);
    let fields = BTreeMap::from([
        ("alias".to_owned(), made.alias.clone()),
        (
            "certificateSha256".to_owned(),
            made.certificate.sha256.clone(),
        ),
        (
            "keyAlgorithm".to_owned(),
            algorithm(&made.certificate.key_algorithm),
        ),
        ("notAfter".to_owned(), made.certificate.not_after.clone()),
    ]);
    let entry = |name: EntryName, kind: Kind, fields: BTreeMap<String, String>| Entry {
        metadata: Metadata {
            kind,
            developer: name.developer().map(str::to_owned),
            created,
            expires: None,
            fields,
        },
        name,
    };
    let keystore = entry(name.clone(), Kind::UploadKey, fields);
    let password_name = EntryName::of(&format!("{}_PASSWORD", name.base()), name.developer())?;
    let password = entry(password_name, Kind::Password, BTreeMap::new());
    let random = &*context.seams.random;
    store_or_rescue(&*store, &keystore, &made.keystore, &context.dirs, random)?;
    store_or_rescue(&*store, &password, &made.password, &context.dirs, random)
}

/// What `create` and `import` answer: the certificate's fingerprint and where to register it.
fn made_result(context: &mut Context<'_>, verb: &str, name: &EntryName, made: &Made) -> Result<()> {
    let human = format!(
        "{verb} upload key {} in {} (certificate SHA-256 {}). {REGISTER}",
        made.alias,
        name.as_str(),
        made.certificate.sha256
    );
    let value = document(name, &made.alias, Some(&made.certificate), false);
    context.ui.result(&human, &value)
}

/// The JSON document of a key: `certificate` is `None` when nothing was made.
fn document(name: &EntryName, alias: &str, certificate: Option<&Certificate>, dry: bool) -> Value {
    json!({
        "entry": name.as_str(),
        "alias": alias,
        "certificateSha256": certificate.map(|c| c.sha256.clone()),
        "keyAlgorithm": certificate.map(|c| algorithm(&c.key_algorithm)),
        "notAfter": certificate.map(|c| c.not_after.clone()),
        "dryRun": dry,
    })
}

fn algorithm(algorithm: &KeyAlgorithm) -> String {
    match algorithm {
        KeyAlgorithm::Rsa => "rsa".to_owned(),
        KeyAlgorithm::Ec => "ec".to_owned(),
        KeyAlgorithm::Other(oid) => oid.clone(),
    }
}

#[cfg(test)]
#[path = "signing_test.rs"]
mod tests;
