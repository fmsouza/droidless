//! The connections the agent serves: who is at the other end, as the kernel says, and whether
//! that process is still there. A Unix socket here; a named pipe on Windows, in `pipe.rs`.

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::OnceLock;
use std::time::Duration;

use droidless_core::Result;
#[cfg(unix)]
use droidless_core::{Error, Stage};
#[cfg(unix)]
use droidless_sys::unix::{PinnedPeer, peer};

use crate::state::GrantKey;

/// One connection to the agent.
pub(crate) trait Stream: Read + Write + Send + std::fmt::Debug {
    /// The process at the other end, from the kernel, pinned against PID reuse. On macOS call it
    /// after the first request has been read: the socket names whoever last used the other end.
    /// On Windows, the PID the pipe recorded when the client opened it, with its token's user and
    /// logon session.
    fn caller(&self) -> Result<Caller>;
    /// Whether the process `caller` pinned is still there (and, on macOS, still at the other end;
    /// on Windows, a process of that PID still opens and is in the same logon session). `false`
    /// before `caller` was asked.
    fn still_there(&self) -> Result<bool>;
    /// How long a read waits before it fails with `WouldBlock` or `TimedOut`; never zero.
    fn set_read_timeout(&self, timeout: Duration) -> io::Result<()>;
    /// How long a write waits before it fails with `WouldBlock` or `TimedOut`; never zero.
    fn set_write_timeout(&self, timeout: Duration) -> io::Result<()>;
}

/// Who sent a request: whether it is this user, and the terminal it runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    pub same_user: bool,
    pub grant: GrantKey,
}

/// Where the agent takes its connections.
pub(crate) trait Listener: Send + Sync + std::fmt::Debug {
    fn accept(&self) -> Result<Box<dyn Stream>>;
    /// Makes a blocked `accept` return: on Unix by connecting to the listener itself, on Windows
    /// by setting the listener's wake event.
    fn wake(&self);
}

/// A connection over a Unix socket.
#[cfg(unix)]
#[derive(Debug)]
pub(crate) struct UnixSocket {
    stream: UnixStream,
    user_id: u32,
    pinned: OnceLock<PinnedPeer>,
}

#[cfg(unix)]
impl UnixSocket {
    fn pinned(&self) -> Result<&PinnedPeer> {
        if let Some(pinned) = self.pinned.get() {
            return Ok(pinned);
        }
        let pinned = peer(&self.stream).map_err(|e| unpinned(&e))?;
        Ok(self.pinned.get_or_init(|| pinned))
    }
}

#[cfg(unix)]
impl Stream for UnixSocket {
    fn caller(&self) -> Result<Caller> {
        let pinned = self.pinned()?;
        let (leader, started) = pinned.terminal().map_err(|e| unpinned(&e))?;
        Ok(Caller {
            same_user: pinned.uid() == self.user_id,
            grant: GrantKey { leader, started },
        })
    }

    fn still_there(&self) -> Result<bool> {
        match self.pinned.get() {
            Some(pinned) => pinned.still_there().map_err(|e| unpinned(&e)),
            None => Ok(false),
        }
    }

    fn set_read_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.stream.set_read_timeout(Some(timeout))
    }

    fn set_write_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.stream.set_write_timeout(Some(timeout))
    }
}

#[cfg(unix)]
impl Read for UnixSocket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buf)
    }
}

#[cfg(unix)]
impl Write for UnixSocket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// A listening Unix socket. Its path is removed when the agent stops.
#[cfg(unix)]
#[derive(Debug)]
pub(crate) struct UnixSocketListener {
    listener: UnixListener,
    path: PathBuf,
    user_id: u32,
}

#[cfg(unix)]
impl UnixSocketListener {
    /// Binds `path`. A socket already there is replaced only when nothing answers on it; anything
    /// else in the way is left alone and refused.
    pub(crate) fn bind(path: &Path, user_id: u32) -> Result<Self> {
        if droidless_core::fs::exists(path) {
            if !droidless_core::fs::is_socket(path) {
                return Err(Error::new(
                    Stage::Config,
                    format!("{} is in the way of the agent's socket", path.display()),
                )
                .with_fix("remove it, then try again"));
            }
            if UnixStream::connect(path).is_ok() {
                return Err(Error::new(
                    Stage::Config,
                    format!("an unlock agent already answers at {}", path.display()),
                )
                .with_fix("use that agent, or run droidless lock to end it"));
            }
            droidless_core::fs::remove(path)?;
        }
        let listener = UnixListener::bind(path).map_err(|e| {
            Error::new(
                Stage::Config,
                format!("the agent cannot listen at {}: {e}", path.display()),
            )
            .with_fix("check the directory is yours, then try again")
        })?;
        Ok(Self {
            listener,
            path: path.to_path_buf(),
            user_id,
        })
    }

    /// Removes the socket's path, so no client finds an agent that no longer serves.
    pub(crate) fn remove(&self) {
        let _ = droidless_core::fs::remove(&self.path);
    }
}

#[cfg(unix)]
impl Listener for UnixSocketListener {
    fn accept(&self) -> Result<Box<dyn Stream>> {
        let (stream, _) = self.listener.accept().map_err(|e| {
            Error::new(
                Stage::Run,
                format!("the agent cannot take a connection: {e}"),
            )
            .with_fix("try again")
        })?;
        Ok(Box::new(UnixSocket {
            stream,
            user_id: self.user_id,
            pinned: OnceLock::new(),
        }))
    }

    fn wake(&self) {
        let _ = UnixStream::connect(&self.path);
    }
}

/// Fails where the kernel cannot pin the process at the other end of a socket: no agent may run
/// there.
#[cfg(unix)]
pub(crate) fn check_pinning() -> Result<()> {
    let (ours, _theirs) = UnixStream::pair().map_err(|e| unpinned(&e))?;
    peer(&ours).map(drop).map_err(|e| unpinned(&e))
}

#[cfg(unix)]
fn unpinned(cause: &io::Error) -> Error {
    if cause.kind() == io::ErrorKind::Unsupported {
        Error::new(
            Stage::Config,
            format!("the unlock agent cannot run on this system: {cause}"),
        )
        .with_fix("unlock for each command instead, or upgrade to Linux 6.5 or later")
    } else {
        Error::new(
            Stage::Run,
            format!("the agent cannot tell who is at the other end of its socket: {cause}"),
        )
        .with_fix("try again")
    }
}
