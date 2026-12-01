//! Where the agent listens: on Unix a socket in a directory only the user can enter; on Windows a
//! named pipe named after the user's SID, whose security descriptor admits that user alone.

use std::path::{Path, PathBuf};

#[cfg(unix)]
use droidless_core::fs;
use droidless_core::{Dirs, Env, Error, Random, Result, Stage};

/// The variable that names a lease's socket to the commands of a `session`. It is no credential:
/// the agent still checks who connects.
const SESSION_VARIABLE: &str = "DROIDLESS_SESSION";
#[cfg(unix)]
const DIR_NAME: &str = "droidless-agent";
#[cfg(unix)]
pub(crate) const TERMINAL_SOCKET: &str = "agent.sock";
/// What every pipe of the agent is named with, before the user's SID.
#[cfg(any(windows, test))]
const PIPE_PREFIX: &str = r"\\.\pipe\droidless-agent-";
/// Where Windows lists its pipes.
#[cfg(windows)]
const PIPE_DIR: &str = r"\\.\pipe\";

/// The size of `sun_path`: a socket's path must fit in it with its terminating NUL.
#[cfg(target_os = "macos")]
pub(crate) const SOCKET_PATH_LIMIT: usize = 104;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) const SOCKET_PATH_LIMIT: usize = 108;

/// The socket of an agent, the one for the terminal or a lease's; on Windows, its pipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub path: PathBuf,
    /// A lease agent ends when the connection that opened the lease closes.
    pub lease: bool,
}

impl Endpoint {
    /// `<agent dir>/agent.sock`, its directory created 0700 and checked private. On Windows the
    /// pipe `\\.\pipe\droidless-agent-<SID>`; `dirs` and `user_id` are not read.
    pub fn terminal(dirs: &Dirs, user_id: u32) -> Result<Self> {
        #[cfg(unix)]
        return Self::prepared(dirs, user_id, TERMINAL_SOCKET.to_string(), false);
        #[cfg(windows)]
        {
            let _ = (dirs, user_id);
            Ok(Self {
                path: pipe_name(&this_user_sid()?).into(),
                lease: false,
            })
        }
    }

    /// `<agent dir>/lease-<8 lower-case hex>.sock`, its directory created 0700 and checked
    /// private. On Windows the pipe `\\.\pipe\droidless-agent-<SID>-lease-<8 lower-case hex>`;
    /// `dirs` and `user_id` are not read.
    pub fn lease(dirs: &Dirs, user_id: u32, random: &dyn Random) -> Result<Self> {
        #[cfg(unix)]
        return Self::prepared(
            dirs,
            user_id,
            format!("lease-{}.sock", lease_hex(random)?),
            true,
        );
        #[cfg(windows)]
        {
            let _ = (dirs, user_id);
            Ok(Self {
                path: lease_pipe_name(&this_user_sid()?, &lease_hex(random)?).into(),
                lease: true,
            })
        }
    }

    /// Another lease beside this one (in the same directory, or of the same user), under a new
    /// random name.
    pub(crate) fn another_lease(&self, random: &dyn Random) -> Result<Self> {
        let hex = lease_hex(random)?;
        #[cfg(unix)]
        {
            let endpoint = Self {
                path: self.path.with_file_name(format!("lease-{hex}.sock")),
                lease: true,
            };
            check_length(&endpoint.path)?;
            Ok(endpoint)
        }
        #[cfg(windows)]
        {
            let _ = self;
            Ok(Self {
                path: lease_pipe_name(&this_user_sid()?, &hex).into(),
                lease: true,
            })
        }
    }

    /// The lease named by `DROIDLESS_SESSION`, when it is set. Nothing is checked here: whoever
    /// binds or connects to it checks it first.
    #[must_use]
    pub fn from_session_variable(env: &Env) -> Option<Self> {
        env.get(SESSION_VARIABLE)
            .filter(|path| !path.is_empty())
            .map(|path| Self {
                path: PathBuf::from(path),
                lease: true,
            })
    }

    /// Fails unless the socket's path fits the system's limit and its directory exists and is
    /// private to `user_id`. On Windows, unless it names a pipe of this user's agent: the pipe's
    /// security descriptor does what the directory's permissions do on Unix, and `user_id` is not
    /// read. Nothing is bound or connected to before this passes.
    pub(crate) fn check(&self, user_id: u32) -> Result<()> {
        #[cfg(unix)]
        {
            check_length(&self.path)?;
            let dir = self.path.parent().unwrap_or_else(|| Path::new("/"));
            if fs::check_private(dir, user_id)? {
                Ok(())
            } else {
                Err(Error::new(
                    Stage::Config,
                    format!("the agent's directory {} does not exist", dir.display()),
                )
                .with_fix("run droidless unlock again"))
            }
        }
        #[cfg(windows)]
        {
            let _ = user_id;
            check_pipe(&self.path, &this_user_sid()?)
        }
    }

    #[cfg(unix)]
    fn prepared(dirs: &Dirs, user_id: u32, name: String, lease: bool) -> Result<Self> {
        let endpoint = Self::placed(dirs, user_id, name, lease)?;
        endpoint.prepare(user_id)?;
        Ok(endpoint)
    }

    /// The endpoint at its path, with nothing created: its directory may not exist.
    #[cfg(unix)]
    fn placed(dirs: &Dirs, user_id: u32, name: String, lease: bool) -> Result<Self> {
        let run_user = Path::new("/run/user").join(user_id.to_string());
        let runtime = match dirs.runtime.as_deref() {
            Some(runtime) => Some((runtime, is_private(runtime, user_id)?)),
            None => None,
        };
        let dir = agent_dir(runtime, user_id, fs::is_dir(&run_user));
        let endpoint = Self {
            path: dir.join(name),
            lease,
        };
        check_length(&endpoint.path)?;
        Ok(endpoint)
    }

    /// `terminal`, but its directory is not created and not checked, so asking for the endpoint
    /// leaves nothing behind. `prepare` makes it ready to bind. On Windows it is `terminal`.
    pub(crate) fn terminal_unprepared(dirs: &Dirs, user_id: u32) -> Result<Self> {
        #[cfg(unix)]
        return Self::placed(dirs, user_id, TERMINAL_SOCKET.to_string(), false);
        #[cfg(windows)]
        return Self::terminal(dirs, user_id);
    }

    /// Creates the directory 0700 and checks it private. On Windows there is nothing to create.
    pub(crate) fn prepare(&self, user_id: u32) -> Result<()> {
        #[cfg(unix)]
        {
            let dir = self.path.parent().unwrap_or_else(|| Path::new("/"));
            fs::create_private_dir(dir)?;
        }
        self.check(user_id)
    }
}

/// 8 lower-case hex digits from `random`: what tells one lease from another.
fn lease_hex(random: &dyn Random) -> Result<String> {
    let mut suffix = [0_u8; 4];
    random.fill(&mut suffix)?;
    Ok(suffix.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Whether `runtime` is this user's alone: owned by `user_id`, and closed to the group and
/// others. One that is absent counts as private: it is made so.
#[cfg(unix)]
fn is_private(runtime: &Path, user_id: u32) -> Result<bool> {
    Ok(fs::owner_and_mode(runtime)?
        .is_none_or(|(owner, mode)| owner == user_id && mode & 0o077 == 0))
}

/// `<runtime>/droidless-agent` when the runtime directory is private to the user, else
/// `<runtime>/droidless-agent-<uid>` (a shared one, such as `/tmp`, holds every user's); with no
/// runtime directory, `/run/user/<uid>/droidless-agent` when that directory exists; else
/// `/tmp/droidless-agent-<uid>`.
#[cfg(unix)]
pub(crate) fn agent_dir(runtime: Option<(&Path, bool)>, user_id: u32, run_user: bool) -> PathBuf {
    match runtime {
        Some((runtime, true)) => runtime.join(DIR_NAME),
        Some((runtime, false)) => runtime.join(format!("{DIR_NAME}-{user_id}")),
        None if run_user => Path::new("/run/user")
            .join(user_id.to_string())
            .join(DIR_NAME),
        None => PathBuf::from(format!("/tmp/{DIR_NAME}-{user_id}")),
    }
}

/// A socket path the system can bind: its bytes, as the system sees them, and a NUL fit in
/// `sun_path`.
#[cfg(unix)]
pub(crate) fn check_length(path: &Path) -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    if path.as_os_str().as_bytes().len() >= SOCKET_PATH_LIMIT {
        return Err(Error::new(
            Stage::Config,
            format!("the agent's socket path is too long ({})", path.display()),
        )
        .with_fix("set XDG_RUNTIME_DIR to a shorter directory"));
    }
    Ok(())
}

/// `\\.\pipe\droidless-agent-<sid>`: the terminal's pipe.
#[cfg(any(windows, test))]
pub(crate) fn pipe_name(sid: &str) -> String {
    format!("{PIPE_PREFIX}{sid}")
}

/// `\\.\pipe\droidless-agent-<sid>-lease-<hex>`: a lease's pipe.
#[cfg(any(windows, test))]
pub(crate) fn lease_pipe_name(sid: &str, hex: &str) -> String {
    format!("{PIPE_PREFIX}{sid}-lease-{hex}")
}

/// Which of the pipes of the user `sid` `name` is: `Some(false)` the terminal's, `Some(true)` a
/// lease's (8 lower-case hex digits), `None` neither.
#[cfg(any(windows, test))]
pub(crate) fn pipe_kind(name: &str, sid: &str) -> Option<bool> {
    let terminal = pipe_name(sid);
    if name == terminal {
        return Some(false);
    }
    let hex = name.strip_prefix(&terminal)?.strip_prefix("-lease-")?;
    let lease = hex.len() == 8
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    lease.then_some(true)
}

/// Fails unless `path` names a pipe of the agent of the user `sid`.
#[cfg(any(windows, test))]
pub(crate) fn check_pipe(path: &Path, sid: &str) -> Result<()> {
    if path
        .to_str()
        .and_then(|name| pipe_kind(name, sid))
        .is_some()
    {
        Ok(())
    } else {
        Err(Error::new(
            Stage::Config,
            format!(
                "{} is not a pipe of this user's unlock agent",
                path.display()
            ),
        )
        .with_fix("unset DROIDLESS_SESSION, or run droidless unlock again"))
    }
}

/// This user's SID, which every pipe of the agent is named after.
#[cfg(windows)]
pub(crate) fn this_user_sid() -> Result<String> {
    droidless_sys::windows::pipe::user_sid().map_err(|e| {
        Error::new(
            Stage::Config,
            format!("the agent cannot read this user's SID: {e}"),
        )
        .with_fix("try again")
    })
}

/// The terminal's pipe and every lease pipe of this user there is now. A listing of the pipes
/// that fails gives the terminal's pipe alone: one odd pipe name elsewhere must not stop a lock.
#[cfg(windows)]
pub(crate) fn every_pipe() -> Result<Vec<Endpoint>> {
    let sid = this_user_sid()?;
    let mut pipes = vec![Endpoint {
        path: pipe_name(&sid).into(),
        lease: false,
    }];
    let listed = droidless_core::fs::list(Path::new(PIPE_DIR)).unwrap_or_default();
    pipes.extend(
        listed
            .into_iter()
            .filter(|path| path.to_str().and_then(|name| pipe_kind(name, &sid)) == Some(true))
            .map(|path| Endpoint { path, lease: true }),
    );
    Ok(pipes)
}

#[cfg(test)]
#[path = "endpoint_test.rs"]
mod tests;
