//! `droidless unlock` and `droidless lock`.

use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Error, Result, Stage, parse_duration, rfc3339};
use droidless_secrets::Adapter;
use droidless_vault::{Hold, KeyCache as _};
use serde_json::json;

use crate::cli::UnlockArgs;
use crate::context::Context;

const DURATION_FIX: &str = "write it like 90s, 30m, 8h or 2d";

/// Holds the vault's data key for this terminal: the passphrase is asked once, and the agent
/// holds the key until the unlock ends.
///
/// # Errors
///
/// Fails in the `usage` stage for a duration that is not one or is more than the maximum; in the
/// `config` stage when nothing here can hold an unlock, the passphrase is wrong or the key cannot
/// be held; in the `input` stage when asking is not allowed.
pub(crate) fn unlock(context: &mut Context<'_>, args: &UnlockArgs) -> Result<()> {
    let config = context.config.unlock;
    let duration = asked_span(
        "--for",
        args.duration.as_deref(),
        config.duration,
        config.maximum,
    )?;
    let idle = asked_span("--idle", args.idle.as_deref(), config.idle, config.maximum)?;
    if let Some(label) = system_label(context)? {
        return context.ui.result(
            &format!(
                "The {label} is unlocked by the system; there is nothing for droidless to hold."
            ),
            &json!({ "held": null }),
        );
    }
    let vault = context.vault()?;
    let mut places = context.places();
    if let Some(why) = places.none() {
        return Err(Error::new(
            Stage::Config,
            format!("nothing can hold the unlock here ({why})"),
        )
        .with_fix("unlock for each command instead, or use the system's own secret store"));
    }
    // The passphrase first: a wrong one starts no agent.
    let key = vault.data_key()?;
    let typed_at = context.seams.clock.now();
    let id = vault.id()?.ok_or_else(|| {
        Error::new(Stage::Config, "the vault is gone").with_fix("run droidless secrets init")
    })?;
    // Without the program there is no agent to start.
    context.program()?;
    if let Some(note) = places.start_agent()? {
        context.ui.message(&note);
    }
    let held = places.put(
        &id,
        &key,
        Hold {
            duration,
            idle: Some(idle),
            typed_at,
        },
    )?;
    let until = rfc3339(UNIX_EPOCH + Duration::from_secs(held.until));
    let used = held
        .idle_until
        .map_or_else(String::new, |_| format!(" ({} without use)", span(idle)));
    context.ui.result(
        &format!(
            "The secret store stays unlocked for this terminal until {until}{used}. \
             droidless lock ends it."
        ),
        &json!({ "held": held }),
    )
}

/// Drops every unlock held for this terminal and for its sessions.
///
/// # Errors
///
/// Fails in the `config` stage when an agent that answers does not lock.
pub(crate) fn lock(context: &mut Context<'_>) -> Result<()> {
    let forgotten = context.places().forget()?;
    // A store that cannot be chosen is no reason to leave an unlock held: it only changes the words.
    let system = context
        .store()
        .ok()
        .and_then(|(_, choice)| system_name(choice.adapter));
    let human = match system {
        Some(label) => format!("The {label} is locked by the system, not by droidless."),
        None => match forgotten {
            0 => "Nothing was unlocked.".to_owned(),
            1 => "Locked. 1 unlock ended.".to_owned(),
            more => format!("Locked. {more} unlocks ended."),
        },
    };
    context
        .ui
        .result(&human, &json!({ "forgotten": forgotten }))
}

/// The label of the system's store, when it is the one chosen.
fn system_label(context: &Context<'_>) -> Result<Option<&'static str>> {
    let (_, choice) = context.store()?;
    Ok(system_name(choice.adapter))
}

fn system_name(adapter: Adapter) -> Option<&'static str> {
    match adapter {
        Adapter::Keychain | Adapter::CredentialManager | Adapter::SecretService => {
            Some(adapter.label())
        }
        Adapter::Vault | Adapter::Helper => None,
    }
}

/// The duration the user typed for `option`, else `default`; never more than `maximum`.
fn asked_span(
    option: &str,
    text: Option<&str>,
    default: Duration,
    maximum: Duration,
) -> Result<Duration> {
    let Some(text) = text else {
        return Ok(default);
    };
    let asked = parse_duration(text).ok_or_else(|| {
        Error::new(Stage::Usage, format!("{option} {text:?} is not a duration"))
            .with_fix(DURATION_FIX)
    })?;
    if asked > maximum {
        return Err(Error::new(
            Stage::Usage,
            format!("{option} is more than the maximum of {}", span(maximum)),
        )
        .with_fix("ask for less, or raise unlock.maximum in config.yml"));
    }
    Ok(asked)
}

/// A duration as the largest whole unit that has it exactly: `7d`, `2h`, `90m`, `45s`.
pub(super) fn span(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (count, unit) = [(86_400, 'd'), (3_600, 'h'), (60, 'm')]
        .into_iter()
        .find(|(size, _)| seconds != 0 && seconds.is_multiple_of(*size))
        .map_or((seconds, 's'), |(size, unit)| (seconds / size, unit));
    format!("{count}{unit}")
}

#[cfg(test)]
#[path = "unlock_test.rs"]
pub(in crate::commands) mod tests;
