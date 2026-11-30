//! The connections the agent serves on Windows: instances of a named pipe that only this user may
//! open, and the process at the client end, by its token's user and logon session.

use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use droidless_core::{Error, Result, Stage};
use droidless_sys::windows::pipe::{PipeListener, PipeStream, Process};

use crate::state::GrantKey;
use crate::stream::{Caller, Listener, Stream};

/// A connection over a named pipe.
#[derive(Debug)]
pub(crate) struct NamedPipe {
    stream: PipeStream,
    pinned: OnceLock<Pinned>,
}

/// The client, as `caller` first found it, held open: its PID cannot name another process while
/// this lives, even after it exits.
#[derive(Debug)]
struct Pinned {
    process: Process,
    same_user: bool,
    /// The logon session; 0 for another user, whose token is not read.
    logon: u64,
}

impl NamedPipe {
    fn pinned(&self) -> Result<&Pinned> {
        if let Some(pinned) = self.pinned.get() {
            return Ok(pinned);
        }
        let pid = self.stream.client_process().map_err(|e| unpinned(&e))?;
        let process = Process::open(pid).map_err(|e| unpinned(&e))?;
        let same_user = process.same_user().map_err(|e| unpinned(&e))?;
        let logon = if same_user {
            process.logon_id().map_err(|e| unpinned(&e))?
        } else {
            0
        };
        let pinned = Pinned {
            process,
            same_user,
            logon,
        };
        Ok(self.pinned.get_or_init(|| pinned))
    }
}

impl Stream for NamedPipe {
    /// This user's client in its logon session: the logon ID stands where a terminal's session
    /// leader stands on Unix, with no start time.
    fn caller(&self) -> Result<Caller> {
        let pinned = self.pinned()?;
        Ok(Caller {
            same_user: pinned.same_user,
            grant: GrantKey {
                leader: pinned.logon,
                started: 0,
            },
        })
    }

    /// The process held since `caller` has not exited, and is still in the same logon session.
    /// One whose state cannot be read is not there.
    fn still_there(&self) -> Result<bool> {
        Ok(self.pinned.get().is_some_and(|pinned| {
            pinned.process.running().unwrap_or(false)
                && pinned
                    .process
                    .logon_id()
                    .is_ok_and(|logon| logon == pinned.logon)
        }))
    }

    fn set_read_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.stream.set_read_timeout(Some(timeout))
    }

    fn set_write_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.stream.set_write_timeout(Some(timeout))
    }
}

impl Read for NamedPipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buf)
    }
}

impl Write for NamedPipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// A named pipe the agent listens on. The pipe goes when the listener and every connection have
/// closed: there is nothing to remove.
#[derive(Debug)]
pub(crate) struct NamedPipeListener {
    listener: PipeListener,
}

impl NamedPipeListener {
    /// Creates the pipe `path`, which must not exist yet: a second agent of the same name is
    /// refused here.
    pub(crate) fn bind(path: &Path) -> Result<Self> {
        let name = path.to_str().ok_or_else(|| {
            Error::new(
                Stage::Config,
                format!(
                    "the agent's pipe name {} is not valid Unicode",
                    path.display()
                ),
            )
            .with_fix("run droidless unlock again")
        })?;
        let listener = PipeListener::bind(name).map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                Error::new(
                    Stage::Config,
                    format!("the agent's pipe {name} is taken already"),
                )
                .with_fix("use the agent there, or run droidless lock to end it")
            } else {
                Error::new(
                    Stage::Config,
                    format!("the agent cannot listen at {name}: {e}"),
                )
                .with_fix("try again")
            }
        })?;
        Ok(Self { listener })
    }
}

impl Listener for NamedPipeListener {
    fn accept(&self) -> Result<Box<dyn Stream>> {
        let stream = self.listener.accept().map_err(|e| {
            Error::new(
                Stage::Run,
                format!("the agent cannot take a connection: {e}"),
            )
            .with_fix("try again")
        })?;
        Ok(Box::new(NamedPipe {
            stream,
            pinned: OnceLock::new(),
        }))
    }

    /// Sets the listener's wake event rather than connecting to the pipe: a connection could find
    /// every instance busy, and the event is not lost when no `accept` waits yet.
    fn wake(&self) {
        self.listener.wake();
    }
}

fn unpinned(cause: &io::Error) -> Error {
    Error::new(
        Stage::Run,
        format!("the agent cannot tell who is at the other end of its pipe: {cause}"),
    )
    .with_fix("try again")
}

#[cfg(test)]
#[path = "pipe_test.rs"]
mod tests;
