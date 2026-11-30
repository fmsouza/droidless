//! Starting the agent: in the background for the terminal, or as a lease that ends with its guard.

use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Command, EnvPolicy, Error, ProcessRunner, Result, Sleeper, Stage, Streams};

use crate::client::{AgentClient, Connection};
use crate::endpoint::Endpoint;
use crate::state::AgentSettings;
use crate::wire::LEASE_HELLO;

/// How long to wait between two tries to reach a starting agent.
const TRY_EVERY: Duration = Duration::from_millis(50);
/// How many tries before the agent counts as not started: 5 s in all.
const TRIES: u32 = 100;

/// The lease's own connection, opened first: dropping it closes it, and the lease agent ends.
#[derive(Debug)]
pub struct LeaseGuard {
    _connection: Connection,
}

/// The agent at `endpoint`: the one that already answers there, else a new one started from
/// `program` and waited for.
pub fn start(
    endpoint: &Endpoint,
    settings: AgentSettings,
    program: &Path,
    runner: &dyn ProcessRunner,
    sleeper: &dyn Sleeper,
    user_id: u32,
) -> Result<AgentClient> {
    let client = AgentClient::new(endpoint.clone(), user_id);
    if client.running() {
        return Ok(client);
    }
    spawn(endpoint, settings, program, runner, user_id, false)?;
    wait_for(sleeper, || {
        Connection::open(endpoint, user_id, b"").map(|_| ())
    })?;
    Ok(client)
}

/// A new lease agent at `endpoint`, started from `program`, and its guard: the agent's first
/// connection, opened as soon as it answers. The agent ends when the guard is dropped.
pub fn start_lease(
    endpoint: &Endpoint,
    settings: AgentSettings,
    program: &Path,
    runner: &dyn ProcessRunner,
    sleeper: &dyn Sleeper,
    user_id: u32,
) -> Result<(AgentClient, LeaseGuard)> {
    spawn(endpoint, settings, program, runner, user_id, true)?;
    let connection = wait_for(sleeper, || Connection::open(endpoint, user_id, LEASE_HELLO))?;
    Ok((
        AgentClient::new(endpoint.clone(), user_id),
        LeaseGuard {
            _connection: connection,
        },
    ))
}

/// Starts `program __agent …` detached: no streams, an empty environment, `/` as its directory.
/// The agent leaves the terminal's session as it starts.
fn spawn(
    endpoint: &Endpoint,
    settings: AgentSettings,
    program: &Path,
    runner: &dyn ProcessRunner,
    user_id: u32,
    lease: bool,
) -> Result<()> {
    endpoint.check(user_id)?;
    let mut command = Command::new(text(program)?)
        .arg("__agent")
        .arg("--endpoint")
        .arg(text(&endpoint.path)?)
        .arg("--maximum")
        .arg(settings.maximum.as_secs().to_string())
        .env_policy(EnvPolicy::Empty)
        .streams(Streams::Null);
    if !settings.lock_on_sleep {
        command = command.arg("--no-sleep-lock");
    }
    if !settings.lock_on_screen_lock {
        command = command.arg("--no-screen-lock");
    }
    if lease {
        command = command.arg("--lease");
    }
    command.cwd = Some(PathBuf::from("/"));
    // The child is not waited for: it outlives this process.
    runner.spawn(&command).map(drop)
}

/// Tries `reach` every `TRY_EVERY`, `TRIES` times, until it gives something.
fn wait_for<T>(sleeper: &dyn Sleeper, mut reach: impl FnMut() -> Option<T>) -> Result<T> {
    for _ in 0..TRIES {
        sleeper.sleep(TRY_EVERY);
        if let Some(reached) = reach() {
            return Ok(reached);
        }
    }
    Err(Error::new(Stage::Config, "the unlock agent did not start")
        .with_fix("run droidless unlock again, or unlock for each command instead"))
}

/// A path as an argument; one that is not UTF-8 cannot be passed on.
fn text(path: &Path) -> Result<String> {
    path.to_str().map(str::to_string).ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!("the path {} is not valid UTF-8", path.display()),
        )
        .with_fix("move droidless and its runtime directory to paths in UTF-8")
    })
}
