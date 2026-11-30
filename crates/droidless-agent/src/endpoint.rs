//! Where the agent listens: a socket in a directory only the user can enter.

use std::path::{Path, PathBuf};

use droidless_core::{Dirs, Env, Error, Random, Result, Stage, fs};

/// The variable that names a lease's socket to the commands of a `session`. It is no credential:
/// the agent still checks who connects.
const SESSION_VARIABLE: &str = "DROIDLESS_SESSION";
const DIR_NAME: &str = "droidless-agent";
pub(crate) const TERMINAL_SOCKET: &str = "agent.sock";

/// The size of `sun_path`: a socket's path must fit in it with its terminating NUL.
#[cfg(target_os = "macos")]
pub(crate) const SOCKET_PATH_LIMIT: usize = 104;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) const SOCKET_PATH_LIMIT: usize = 108;

/// The socket of an agent: the one for the terminal, or a lease's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub path: PathBuf,
    /// A lease agent ends when the connection that opened the lease closes.
    pub lease: bool,
}

impl Endpoint {
    /// `<agent dir>/agent.sock`, its directory created 0700 and checked private.
    pub fn terminal(dirs: &Dirs, user_id: u32) -> Result<Self> {
        Self::prepared(dirs, user_id, TERMINAL_SOCKET.to_string(), false)
    }

    /// `<agent dir>/lease-<8 lower-case hex>.sock`, its directory created 0700 and checked private.
    pub fn lease(dirs: &Dirs, user_id: u32, random: &dyn Random) -> Result<Self> {
        Self::prepared(dirs, user_id, lease_name(random)?, true)
    }

    /// Another lease in the same directory, under a new random name.
    #[cfg(unix)]
    pub(crate) fn another_lease(&self, random: &dyn Random) -> Result<Self> {
        let endpoint = Self {
            path: self.path.with_file_name(lease_name(random)?),
            lease: true,
        };
        check_length(&endpoint.path)?;
        Ok(endpoint)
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
    /// private to `user_id`. Nothing is bound or connected to before this passes.
    pub(crate) fn check(&self, user_id: u32) -> Result<()> {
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

    fn prepared(dirs: &Dirs, user_id: u32, name: String, lease: bool) -> Result<Self> {
        let run_user = Path::new("/run/user").join(user_id.to_string());
        let dir = agent_dir(dirs.runtime.as_deref(), user_id, fs::is_dir(&run_user));
        let endpoint = Self {
            path: dir.join(name),
            lease,
        };
        check_length(&endpoint.path)?;
        fs::create_private_dir(&dir)?;
        endpoint.check(user_id)?;
        Ok(endpoint)
    }
}

/// `lease-<8 lower-case hex>.sock`.
fn lease_name(random: &dyn Random) -> Result<String> {
    let mut suffix = [0_u8; 4];
    random.fill(&mut suffix)?;
    let hex: String = suffix.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("lease-{hex}.sock"))
}

/// `<runtime>/droidless-agent`; else `/run/user/<uid>/droidless-agent` when that directory exists;
/// else `/tmp/droidless-agent-<uid>`.
pub(crate) fn agent_dir(runtime: Option<&Path>, user_id: u32, run_user: bool) -> PathBuf {
    match runtime {
        Some(runtime) => runtime.join(DIR_NAME),
        None if run_user => Path::new("/run/user")
            .join(user_id.to_string())
            .join(DIR_NAME),
        None => PathBuf::from(format!("/tmp/{DIR_NAME}-{user_id}")),
    }
}

/// A socket path the system can bind: its bytes, as the system sees them, and a NUL fit in
/// `sun_path`. Windows has no such limit.
pub(crate) fn check_length(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        if path.as_os_str().as_bytes().len() >= SOCKET_PATH_LIMIT {
            return Err(Error::new(
                Stage::Config,
                format!("the agent's socket path is too long ({})", path.display()),
            )
            .with_fix("set XDG_RUNTIME_DIR to a shorter directory"));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
#[path = "endpoint_test.rs"]
mod tests;
