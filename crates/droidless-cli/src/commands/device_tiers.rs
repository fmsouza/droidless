//! `droidless device-tiers …`: the device tier configs of an app (D18). Play has no way to
//! change or delete one.

use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, parse_yaml_value, quoted};
use droidless_play::generated::applications::device_tier_configs::{
    self, CreateParams, ListParams,
};
use droidless_play::types::DeviceTierConfig;
use droidless_play::{PAGE_LIMIT, to_wire};
use serde_json::{Value, json};

use crate::cli::{DeviceTierCreate, DeviceTierId};
use crate::context::Context;

/// The most a device tier config file may hold.
const FILE_LIMIT: u64 = 1024 * 1024;

/// The most device tier configs Google gives in one page of a list.
const PAGE_SIZE: i32 = 100;

/// The most digits of a device tier config ID.
const MAX_ID_DIGITS: usize = 20;

/// How much of a typed ID an error shows.
const MAX_SHOWN: usize = 60;

/// How much of a file's path an error shows.
const MAX_PATH_SHOWN: usize = 200;

/// `path` as an error shows it: on one line, without the separator of cause and fix.
fn shown_path(path: &Path) -> String {
    quoted(&path.display().to_string(), MAX_PATH_SHOWN)
}

/// What `create` says before it sends, because nothing can take a config back.
const FOREVER: &str = "Device tier configs cannot be changed or deleted afterwards.";

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// `id` when it can be a device tier config ID, so no path of a call is built from anything else.
fn check(id: &str) -> Result<&str> {
    if !id.is_empty() && id.len() <= MAX_ID_DIGITS && id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(id);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not a device tier config ID", quoted(id, MAX_SHOWN)),
    )
    .with_fix("pass the ID that droidless device-tiers list prints"))
}

/// `count` and its noun, in the plural unless it is one.
fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// How many entries the array at `path` of `config` holds; none when it is absent.
fn count(config: &Value, path: &[&str]) -> usize {
    path.iter()
        .try_fold(config, |value, key| value.get(*key))
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// One line of a list: the config, its tiers and its device groups.
fn line(config: &Value) -> String {
    format!(
        "{}  {}, {}",
        config
            .get("deviceTierConfigId")
            .and_then(Value::as_str)
            .unwrap_or(NONE),
        counted(count(config, &["deviceTierSet", "deviceTiers"]), "tier"),
        counted(count(config, &["deviceGroups"]), "device group"),
    )
}

/// `droidless device-tiers list`: the device tier configs of the app, newest first.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses a page.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let params = ListParams {
        page_size: Some(PAGE_SIZE),
        ..ListParams::default()
    };
    let call = device_tier_configs::list(&app, &params)?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT)? {
        for config in page.device_tier_configs.unwrap_or_default() {
            found.push(serde_json::to_value(&config).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No device tier configs found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context.ui.result(
        &human,
        &json!({"packageName": app, "deviceTierConfigs": found}),
    )
}

/// The error for a value that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "a device tier config could not be written as JSON",
    )
    .with_fix("report this as a bug")
}

/// `droidless device-tiers show`: one device tier config as Google sends it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or config ID, and in the `account` stage
/// when Google refuses the read or has no such config.
pub(crate) fn show(context: &mut Context<'_>, args: &DeviceTierId) -> Result<()> {
    let id = check(&args.id)?;
    let app = context.require_app()?.to_owned();
    let config = context
        .play()?
        .call_value(device_tier_configs::get(&app, id)?)?;
    context.ui.result(
        &format!("{config:#}"),
        &json!({"packageName": app, "deviceTierConfig": config}),
    )
}

/// The text of the file at `path`, at most 1 MiB.
fn read_text(path: &Path) -> Result<String> {
    let mut file = fs::open(path)?;
    if file.len() > FILE_LIMIT {
        return Err(Error::new(
            Stage::Usage,
            format!("{} is larger than 1 MiB", shown_path(path)),
        )
        .with_fix("pass the device tier config file"));
    }
    let bytes = file.read_at(0, usize::try_from(FILE_LIMIT).unwrap_or(usize::MAX))?;
    String::from_utf8(bytes).map_err(|_| {
        Error::new(
            Stage::Config,
            format!("{} is not UTF-8 text", shown_path(path)),
        )
        .with_fix("save the file as UTF-8")
    })
}

/// The file's value: JSON when its name ends `.json`, YAML 1.2 otherwise.
fn read_value(path: &Path) -> Result<Value> {
    let text = read_text(path)?;
    let shown = shown_path(path);
    let json = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
    if json {
        return serde_json::from_str(&text).map_err(|error| {
            Error::new(
                Stage::Config,
                format!(
                    "{shown} is not valid JSON at line {} column {}",
                    error.line(),
                    error.column()
                ),
            )
            .with_fix("fix the JSON syntax")
        });
    }
    parse_yaml_value(&text, &shown)
}

/// The tiers of `value` at level 0, which Play defines itself as the fallback.
fn level_zero(value: &Value) -> bool {
    value
        .get("deviceTierSet")
        .and_then(|set| set.get("deviceTiers"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|tier| tier.get("level").and_then(Value::as_i64) == Some(0))
}

/// Whether a tier of `value` has a `level` that is not a whole number.
fn not_whole_level(value: &Value) -> bool {
    value
        .get("deviceTierSet")
        .and_then(|set| set.get("deviceTiers"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|tier| tier.get("level").is_some_and(|level| !level.is_i64()))
}

/// The config the file holds as Google takes it, or one line for each way it does not fit.
fn config_of(value: &Value) -> std::result::Result<(DeviceTierConfig, Value), Vec<String>> {
    let (wire, found) = to_wire("DeviceTierConfig", value, &[]);
    let mut problems: Vec<String> = found
        .iter()
        .map(|problem| format!("{} {}", problem.path, problem.reason))
        .collect();
    if value.get("deviceTierConfigId").is_some() {
        problems.push("deviceTierConfigId is set by Google — remove it".to_owned());
    }
    if not_whole_level(value) {
        problems.push("deviceTierSet.deviceTiers[].level is not a whole number".to_owned());
    }
    if level_zero(value) {
        problems.push(
            "deviceTierSet.deviceTiers[].level 0 is Play's fallback tier — start at 1".to_owned(),
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    match serde_json::from_value::<DeviceTierConfig>(wire.clone()) {
        Ok(config) => Ok((config, wire)),
        Err(error) => Err(vec![format!("does not fit Google's schema: {error}")]),
    }
}

/// `droidless device-tiers create`: creates a device tier config from a file. It says that the
/// config can never be changed or deleted, and asks first (the controller's ruling over D18). Under `--dry-run` it prints the
/// request and sends nothing.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or for a file that is over 1 MiB or is not
/// a config Google takes, in the `config` stage when the file cannot be read, and in the
/// `account` stage when Google refuses the config.
pub(crate) fn create(context: &mut Context<'_>, args: &DeviceTierCreate) -> Result<()> {
    let value = read_value(&args.file)?;
    let (config, _) = match config_of(&value) {
        Ok(found) => found,
        Err(problems) => {
            for problem in &problems {
                context.ui.message(problem);
            }
            return Err(Error::new(
                Stage::Usage,
                format!(
                    "{} is not a device tier config Google takes: {} problem(s)",
                    shown_path(&args.file),
                    problems.len()
                ),
            )
            .with_fix("fix them"));
        }
    };
    let app = context.require_app()?.to_owned();
    let params = CreateParams {
        allow_unknown_devices: args.allow_unknown_devices.then_some(true),
    };
    let call = device_tier_configs::create(&app, &config, &params)?;
    if args.dry.dry_run {
        context.ui.message(FOREVER);
        let wire = serde_json::to_value(&config).map_err(|_| unreadable())?;
        return context.ui.result(
            &format!("Would create a device tier config:\n{wire:#}"),
            &json!({
                "packageName": app,
                "action": "create",
                "changed": false,
                "dryRun": true,
                "body": wire,
            }),
        );
    }
    let question = format!("Create device tier config for {app}? It can never be deleted.");
    if !context.confirm(&question)? {
        return context.ui.result(
            "Did not create a device tier config.",
            &json!({"packageName": app, "action": "create", "changed": false, "dryRun": false}),
        );
    }
    context.ui.message(FOREVER);
    let made = context.play()?.call_value(call)?;
    let id = made
        .get("deviceTierConfigId")
        .and_then(Value::as_str)
        .unwrap_or(NONE);
    context.ui.result(
        &format!("Created device tier config {id}."),
        &json!({
            "packageName": app,
            "action": "create",
            "deviceTierConfig": made,
            "changed": true,
            "dryRun": false,
        }),
    )
}

#[cfg(test)]
#[path = "device_tiers_test.rs"]
mod tests;
