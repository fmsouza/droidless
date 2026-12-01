//! Starting the agent: in the background for the terminal, or as a lease that ends with its guard.

#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use droidless_core::fs;
use droidless_core::{
    Clock, Command, EnvPolicy, Error, ProcessRunner, Random, Result, Sleeper, Stage, Streams,
};
#[cfg(windows)]
use droidless_sys::windows::pipe::PipeStream;

use crate::client::{AgentClient, Connection};
use crate::endpoint::Endpoint;
use crate::state::AgentSettings;
use crate::stream::{UNPINNED, kernel_pins_callers};
use crate::wire::LEASE_HELLO;

/// How long to wait between two tries to reach a starting agent.
const TRY_EVERY: Duration = Duration::from_millis(50);
/// Most tries before the agent counts as not started: 5 s of waits in all.
const TRIES: u32 = 100;
/// How long a starting agent may take, by `Clock::monotonic`, whatever each try took.
const START_WAIT: Duration = Duration::from_secs(5);
/// How long one try waits for the agent's greeting.
const TRY_WAIT: Duration = Duration::from_millis(200);
/// How many other names a lease tries when its socket's path is taken.
const LEASE_NAMES: usize = 3;
const BUG: &str = "this is a bug in droidless; please report it";
/// What `CreateFileW` fails with when no pipe has the name (winerror.h).
#[cfg(windows)]
const ERROR_FILE_NOT_FOUND: i32 = 2;

/// The lease's own connection, opened first: dropping it closes it, and the lease agent ends.
#[derive(Debug)]
pub struct LeaseGuard {
    _connection: Connection,
}

/// What starting an agent needs.
#[derive(Debug)]
pub(crate) struct Launch<'a> {
    pub settings: AgentSettings,
    pub program: &'a Path,
    pub runner: &'a dyn ProcessRunner,
    pub sleeper: &'a dyn Sleeper,
    pub clock: &'a dyn Clock,
    pub user_id: u32,
    /// Whether the kernel can pin the agent's callers; `kernel_pins_callers()` outside tests.
    pub pinned: bool,
}

/// The terminal's agent at `endpoint`: the one that already answers there, else a new one started
/// from `program` and waited for. `settings.lease` is not read: this agent is never a lease.
pub fn start(
    endpoint: &Endpoint,
    settings: AgentSettings,
    program: &Path,
    runner: &dyn ProcessRunner,
    sleeper: &dyn Sleeper,
    clock: &dyn Clock,
    user_id: u32,
) -> Result<AgentClient> {
    let launch = Launch {
        settings,
        program,
        runner,
        sleeper,
        clock,
        user_id,
        pinned: kernel_pins_callers(),
    };
    start_with(endpoint, &launch)
}

pub(crate) fn start_with(endpoint: &Endpoint, launch: &Launch<'_>) -> Result<AgentClient> {
    if endpoint.lease {
        return Err(Error::new(
            Stage::Config,
            format!(
                "a terminal's unlock agent cannot be started at a lease's socket ({})",
                endpoint.path.display()
            ),
        )
        .with_fix(BUG));
    }
    let greet = || Connection::open(endpoint, launch.user_id, b"", TRY_WAIT).map(drop);
    if greet().is_some() {
        return Ok(AgentClient::new(endpoint.clone(), launch.user_id));
    }
    ensure_pinning(launch)?;
    spawn(endpoint, launch, false)?;
    wait_for(launch, greet)?;
    Ok(AgentClient::new(endpoint.clone(), launch.user_id))
}

/// A new lease agent, started from `program`, and its guard: the agent's first connection, opened
/// as soon as it answers. The agent ends when the guard is dropped. When `endpoint`'s path is
/// taken, the lease takes another name in the same directory: the client says which.
/// `settings.lease` is not read: this agent is always a lease.
#[expect(
    clippy::too_many_arguments,
    reason = "the seams are passed by the caller, one each, as `start` takes them"
)]
pub fn start_lease(
    endpoint: &Endpoint,
    settings: AgentSettings,
    program: &Path,
    runner: &dyn ProcessRunner,
    sleeper: &dyn Sleeper,
    clock: &dyn Clock,
    random: &dyn Random,
    user_id: u32,
) -> Result<(AgentClient, LeaseGuard)> {
    let launch = Launch {
        settings,
        program,
        runner,
        sleeper,
        clock,
        user_id,
        pinned: kernel_pins_callers(),
    };
    start_lease_with(endpoint, &launch, random)
}

pub(crate) fn start_lease_with(
    endpoint: &Endpoint,
    launch: &Launch<'_>,
    random: &dyn Random,
) -> Result<(AgentClient, LeaseGuard)> {
    let user_id = launch.user_id;
    if !endpoint.lease {
        return Err(Error::new(
            Stage::Config,
            format!(
                "a lease cannot be started at a terminal's socket ({})",
                endpoint.path.display()
            ),
        )
        .with_fix(BUG));
    }
    ensure_pinning(launch)?;
    let endpoint = free_lease(endpoint, random, user_id)?;
    spawn(&endpoint, launch, true)?;
    let connection = wait_for(launch, || {
        Connection::open(&endpoint, user_id, LEASE_HELLO, TRY_WAIT)
    })?;
    Ok((
        AgentClient::new(endpoint, user_id),
        LeaseGuard {
            _connection: connection,
        },
    ))
}

/// Fails, before anything is spawned, where the kernel cannot pin the agent's callers: the agent
/// would end as it starts, and the caller would wait out its tries for nothing.
fn ensure_pinning(launch: &Launch<'_>) -> Result<()> {
    if launch.pinned {
        return Ok(());
    }
    Err(Error::new(
        Stage::Config,
        format!("the unlock agent cannot run here: {UNPINNED}"),
    )
    .with_fix("run droidless unlock instead, which holds the unlock in the kernel keyring"))
}

/// `endpoint`, or another lease beside it, whose path is free: nothing is there, or a socket
/// nothing answers on (the agent replaces it). On Windows: no pipe has the name.
fn free_lease(endpoint: &Endpoint, random: &dyn Random, user_id: u32) -> Result<Endpoint> {
    endpoint.check(user_id)?;
    let mut candidate = endpoint.clone();
    let mut picked = 0;
    loop {
        if is_free(&candidate.path) {
            return Ok(candidate);
        }
        if picked == LEASE_NAMES {
            return Err(no_free_name(endpoint));
        }
        picked += 1;
        candidate = candidate.another_lease(random)?;
    }
}

#[cfg(unix)]
fn is_free(path: &Path) -> bool {
    !fs::exists(path) || (fs::is_socket(path) && UnixStream::connect(path).is_err())
}

/// Free only when connecting finds no pipe of that name; a busy pipe, or one this user may not
/// open, is taken.
#[cfg(windows)]
fn is_free(path: &Path) -> bool {
    path.to_str().is_some_and(|name| {
        PipeStream::connect(name).is_err_and(|e| e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND))
    })
}

#[cfg(unix)]
fn no_free_name(endpoint: &Endpoint) -> Error {
    let dir = endpoint.path.parent().unwrap_or_else(|| Path::new("/"));
    Error::new(
        Stage::Config,
        format!("no free name for a lease's socket in {}", dir.display()),
    )
    .with_fix("remove the lease-*.sock files nothing uses there, then try again")
}

#[cfg(windows)]
fn no_free_name(endpoint: &Endpoint) -> Error {
    let _ = endpoint;
    Error::new(Stage::Config, "no free name for a lease's pipe")
        .with_fix("run droidless lock to end the leases nothing uses, then try again")
}

/// Starts `program __agent …` with no streams, an empty environment and `/` as its directory.
/// `Null` streams make it a detached spawn: a runner with an `own_session` hook starts it in a
/// session of its own, and the agent also leaves the terminal's session as it starts. On Windows
/// the runner starts it with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`.
fn spawn(endpoint: &Endpoint, launch: &Launch<'_>, lease: bool) -> Result<()> {
    endpoint.check(launch.user_id)?;
    let settings = launch.settings;
    let mut command = Command::new(text(launch.program)?)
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
    #[cfg(windows)]
    stop_inheriting_standard_handles()?;
    // The child is not waited for: it outlives this process.
    launch.runner.spawn(&command).map(drop)
}

/// On Windows every inheritable handle of this process goes to the agent: std's `CreateProcessW`
/// passes `bInheritHandles = TRUE`, and `Null` streams replace only the child's own standard
/// handles. Inheriting this process's standard output would keep a pipe that a parent reads to
/// its end open for as long as the agent runs, so they are made not inheritable first. Other
/// children are unaffected: std gives each child a duplicate of them, not the handles themselves
/// (see `droidless_sys::windows::stop_inheriting_standard_handles`). It is done here, not in
/// `droidless-core`'s runner, because the core depends on no other crate and makes no Win32 call.
#[cfg(windows)]
fn stop_inheriting_standard_handles() -> Result<()> {
    droidless_sys::windows::stop_inheriting_standard_handles().map_err(|e| {
        Error::new(
            Stage::Config,
            format!("the unlock agent cannot be started apart from this terminal: {e}"),
        )
        .with_fix("unlock for each command instead")
    })
}

/// Tries `reach` every `TRY_EVERY`, at most `TRIES` times and for at most `START_WAIT`, until it
/// gives something.
fn wait_for<T>(launch: &Launch<'_>, mut reach: impl FnMut() -> Option<T>) -> Result<T> {
    let deadline = launch.clock.monotonic().saturating_add(START_WAIT);
    for _ in 0..TRIES {
        launch.sleeper.sleep(TRY_EVERY);
        if let Some(reached) = reach() {
            return Ok(reached);
        }
        if launch.clock.monotonic() >= deadline {
            break;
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
