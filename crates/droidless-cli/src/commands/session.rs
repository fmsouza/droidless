//! `droidless session -- <command>`: runs a command with the vault unlocked for it alone.

use std::path::Path;
use std::sync::Arc;

use droidless_agent::{AgentSettings, Endpoint, start_lease};
use droidless_core::{Command, EnvPolicy, Error, Result, Stage, Streams};
use droidless_secrets::Adapter;
use droidless_vault::{Hold, KeyCache};

use crate::cli::SessionArgs;
use crate::context::Context;

/// The variable that tells the commands of a session where their lease is.
const SESSION_VARIABLE: &str = "DROIDLESS_SESSION";
/// What a command that ended without an exit code, such as by a signal, exits with.
const ABNORMAL: u8 = 2;

/// Runs the command given. When it needs the vault, unlocks it once for the command's own
/// lease agent, which ends when the command does.
///
/// # Errors
///
/// Fails as `unlock` does when the vault cannot be unlocked, in the `config` stage before asking
/// when the kernel cannot pin a lease agent's callers, in the `run` stage when the command cannot
/// be started, and in the `usage` stage when there is none.
pub(crate) fn session(context: &mut Context<'_>, args: &SessionArgs) -> Result<()> {
    if !needs_a_lease(context)? {
        return run(context, &args.command, None);
    }
    // Where no lease agent can run (Linux before 6.5), say so before the passphrase is asked.
    if !(context.seams.pins_callers)() {
        return Err(Error::new(
            Stage::Config,
            "the unlock agent cannot run on this system: the kernel cannot tell which process \
             asks (Linux 6.5 or later is needed)",
        )
        .with_fix("unlock for each command instead, or upgrade to Linux 6.5 or later"));
    }
    let vault = context.vault()?;
    // The passphrase first, so that locked under --no-input nothing is started.
    let key = vault.data_key()?;
    let typed_at = context.seams.clock.now();
    let id = vault.id()?.ok_or_else(|| {
        Error::new(Stage::Config, "the vault is gone").with_fix("run droidless secrets init")
    })?;
    let program = context.program()?;
    // The guard lives until the command has ended: dropping it ends the lease agent.
    let (path, cache, _guard) = lease(context, &program)?;
    cache.put(
        &id,
        &key,
        Hold {
            // `unlock.duration` and the idle time are for a person at a terminal. A lease already
            // ends with its command, on `lock`, on sleep and on screen lock; the clock is only the
            // backstop for a command that hangs, so a long release is not cut mid-run.
            duration: context.config.unlock.maximum,
            idle: None,
            typed_at,
        },
    )?;
    run(context, &args.command, Some(&path))
}

/// Whether the command is given a lease: not when it runs inside a session already, when the
/// system's store (or a helper) is the store, or when there is no vault yet.
fn needs_a_lease(context: &Context<'_>) -> Result<bool> {
    if context
        .env
        .get(SESSION_VARIABLE)
        .is_some_and(|value| !value.is_empty())
    {
        return Ok(false);
    }
    let (_, choice) = context.store()?;
    if choice.adapter != Adapter::Vault {
        return Ok(false);
    }
    Ok(context.vault()?.id()?.is_some())
}

/// The lease's socket, what puts into it, and its guard, when it is a real one.
type Lease = (
    String,
    Arc<dyn KeyCache>,
    Option<droidless_agent::LeaseGuard>,
);

/// A lease agent started from `program`; where the seams give a holder, that holder in its place.
fn lease(context: &Context<'_>, program: &Path) -> Result<Lease> {
    let seams = &context.seams;
    let endpoint = Endpoint::lease(&context.dirs, seams.user_id, &*seams.random)?;
    if let Some(holder) = &seams.holder {
        return Ok((text(&endpoint.path)?, Arc::clone(holder), None));
    }
    let unlock = &context.config.unlock;
    let settings = AgentSettings {
        maximum: unlock.maximum,
        lock_on_sleep: unlock.lock_on_sleep,
        lock_on_screen_lock: unlock.lock_on_screen_lock,
        lease: true,
    };
    let (client, guard) = start_lease(
        &endpoint,
        settings,
        program,
        &*seams.runner,
        &*seams.sleeper,
        &*seams.clock,
        &*seams.random,
        seams.user_id,
    )?;
    // The lease may have taken another name beside the one asked for.
    let path = text(&client.endpoint().path)?;
    Ok((path, Arc::new(client), Some(guard)))
}

/// Runs `command` with the user's own environment and streams; `lease` is where its commands
/// find the lease. Its exit code becomes this command's.
fn run(context: &mut Context<'_>, command: &[String], lease: Option<&str>) -> Result<()> {
    let Some((program, arguments)) = command.split_first() else {
        return Err(Error::new(Stage::Usage, "there is no command to run")
            .with_fix("write it after --, as in droidless session -- ./deploy.sh"));
    };
    let mut child = Command::new(program)
        .env_policy(EnvPolicy::Trusted)
        .streams(Streams::Inherited);
    child.args = arguments.to_vec();
    if let Some(lease) = lease {
        child = child.env(SESSION_VARIABLE, lease);
    }
    let output = context.seams.runner.run(&child)?;
    context.exit = exit_code(output.status);
    Ok(())
}

/// The exit code for a status: its own when it fits, and 2 when the command ended without one.
fn exit_code(status: i32) -> u8 {
    u8::try_from(status).unwrap_or(ABNORMAL)
}

fn text(path: &Path) -> Result<String> {
    path.to_str().map(str::to_owned).ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!("the path {} is not valid UTF-8", path.display()),
        )
        .with_fix("move droidless's runtime directory to a path in UTF-8")
    })
}

#[cfg(test)]
#[path = "session_test.rs"]
mod tests;
