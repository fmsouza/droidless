//! The agent's client: a `KeyCache` that asks the agent over its socket. Each call opens a
//! connection of its own, since the agent drops one left idle. The client checks the agent as the
//! agent checks it: the socket's directory is private to this user and the process at the other
//! end runs as this user, or nothing is sent.

use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Error, Result, Secret, Stage, fs};
use droidless_sys::unix::peer;
use droidless_vault::{Held, Hold, KeyCache};

use crate::endpoint::{Endpoint, TERMINAL_SOCKET};
use crate::state::Refusal;
use crate::wire::{
    Code, Frame, decode_count, decode_held, decode_key, decode_refusal, encode_get, encode_put,
    read_frame, write_frame,
};

/// The largest answer: a key, or every held unlock.
const ANSWER_LIMIT: usize = 256 * 1024;
/// How long the agent has to take a request or give its answer.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// The agent at one endpoint, asked one connection per call.
#[derive(Debug)]
pub struct AgentClient {
    endpoint: Endpoint,
    user_id: u32,
}

impl AgentClient {
    #[must_use]
    pub fn new(endpoint: Endpoint, user_id: u32) -> Self {
        Self { endpoint, user_id }
    }

    /// Where the agent listens.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Whether an agent of this user answers at the endpoint.
    #[must_use]
    pub fn running(&self) -> bool {
        self.open(&self.endpoint).is_some()
    }

    fn open(&self, endpoint: &Endpoint) -> Option<Connection> {
        Connection::open(endpoint, self.user_id, b"", ANSWER_WAIT)
    }

    /// The terminal's agent and every lease in the same directory, the endpoint's own first. None
    /// when the directory is absent; an error when it is not private to this user.
    fn every_agent(&self) -> Result<Vec<Endpoint>> {
        let dir = self
            .endpoint
            .path
            .parent()
            .unwrap_or_else(|| Path::new("/"));
        if !fs::check_private(dir, self.user_id)? {
            return Ok(Vec::new());
        }
        let mut paths: Vec<PathBuf> = vec![self.endpoint.path.clone(), dir.join(TERMINAL_SOCKET)];
        paths.extend(fs::list(dir)?.into_iter().filter(|path| is_lease(path)));
        let mut agents: Vec<Endpoint> = Vec::new();
        for path in paths {
            if !agents.iter().any(|agent| agent.path == path) {
                let lease = is_lease(&path);
                agents.push(Endpoint { path, lease });
            }
        }
        Ok(agents)
    }
}

impl KeyCache for AgentClient {
    /// `None` when no agent answers, or when it refuses: it holds no key for this terminal.
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        let Some(mut connection) = self.open(&self.endpoint) else {
            return Ok(None);
        };
        let request = Frame {
            code: Code::Get,
            body: encode_get(store_id)?,
        };
        // An agent that stops between the greeting and the answer is no agent.
        let Ok(answer) = connection.ask(&request) else {
            return Ok(None);
        };
        match answer.code {
            Code::Ok => decode_key(&answer.body).map(Some),
            _ => Ok(None),
        }
    }

    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        self.endpoint.check(self.user_id)?;
        let Some(mut connection) = self.open(&self.endpoint) else {
            return Err(Error::new(Stage::Config, "the unlock agent is not running")
                .with_fix("run droidless unlock"));
        };
        let answer = connection.ask(&Frame {
            code: Code::Put,
            body: encode_put(store_id, data_key, hold)?,
        })?;
        if answer.code != Code::Ok {
            return Err(refused(decode_refusal(&answer.body)));
        }
        decode_held(&answer.body)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                Error::new(Stage::Config, "the agent's message is malformed")
                    .with_fix("run droidless lock, then try again")
            })
    }

    /// Locks the terminal's agent and every lease; how many unlocks they ended. A socket with no
    /// agent of this user behind it is skipped, and so is one that refuses with no reason: it is
    /// stopping. An agent that answered its greeting and then did not lock is an error, once every
    /// other agent has been asked.
    fn forget(&self) -> Result<usize> {
        let request = Frame {
            code: Code::Lock,
            body: Secret::new(Vec::new()),
        };
        let mut forgotten = 0_usize;
        let mut failed = None;
        for agent in self.every_agent()? {
            let Some(mut connection) = self.open(&agent) else {
                continue;
            };
            let count = connection
                .ask(&request)
                .ok()
                .and_then(|answer| match answer.code {
                    Code::Ok => decode_count(&answer.body).ok(),
                    // Only an agent that is stopping refuses a `Lock` with no reason, and it has
                    // wiped its keys already.
                    Code::Refused if answer.body.expose().is_empty() => Some(0),
                    _ => None,
                });
            match count {
                Some(count) => forgotten = forgotten.saturating_add(count),
                None => failed = failed.or(Some(agent.path)),
            }
        }
        match failed {
            None => Ok(forgotten),
            Some(path) => Err(Error::new(
                Stage::Config,
                format!("the unlock agent at {} did not lock", path.display()),
            )
            .with_fix("run droidless lock again")),
        }
    }

    /// What the terminal's agent and every lease hold. An agent that does not answer is skipped.
    fn held(&self) -> Result<Vec<Held>> {
        let request = Frame {
            code: Code::Status,
            body: Secret::new(Vec::new()),
        };
        Ok(self
            .every_agent()?
            .iter()
            .filter_map(|agent| self.open(agent))
            .filter_map(|mut connection| connection.ask(&request).ok())
            .filter(|answer| answer.code == Code::Ok)
            .filter_map(|answer| decode_held(&answer.body).ok())
            .flatten()
            .collect())
    }
}

/// Whether `path` names a lease's socket: `lease-<…>.sock`.
fn is_lease(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("lease-") && name.ends_with(".sock"))
}

/// Why a `Put` was refused, as an error.
fn refused(refusal: Option<Refusal>) -> Error {
    const LOCK_FIRST: &str = "run droidless lock, then try again";
    let (cause, fix) = match refusal {
        // The agent renews a store only under the key it holds: another key is an older one.
        Some(Refusal::NotGranted) => (
            "the unlock agent holds an older key for this vault",
            LOCK_FIRST,
        ),
        Some(Refusal::Full) => (
            "the unlock agent holds as many unlocks as it can",
            LOCK_FIRST,
        ),
        Some(Refusal::TooLarge) => (
            "the vault's key is too large for the unlock agent",
            "this is a bug in droidless; please report it",
        ),
        Some(Refusal::TooLong) => (
            "the hold asked for is longer than the unlock agent's maximum",
            "ask for a shorter time with --for, or run droidless lock so the next unlock starts \
             an agent with the configured maximum",
        ),
        Some(Refusal::NotHeld) | None => {
            ("the unlock agent refused to hold the unlock", LOCK_FIRST)
        }
    };
    Error::new(Stage::Config, cause).with_fix(fix)
}

/// One conversation with an agent, opened with a `Hello` it answered.
#[derive(Debug)]
pub(crate) struct Connection {
    stream: UnixStream,
}

impl Connection {
    /// Connects to the agent at `endpoint` and greets it with `hello`. `None`, with nothing sent,
    /// unless the socket's directory is private to `user_id` and the process at the other end runs
    /// as `user_id`; `None` too when it does not answer `Welcome`. Each read and write waits
    /// `wait` at most.
    pub(crate) fn open(
        endpoint: &Endpoint,
        user_id: u32,
        hello: &[u8],
        wait: Duration,
    ) -> Option<Self> {
        endpoint.check(user_id).ok()?;
        let stream = UnixStream::connect(&endpoint.path).ok()?;
        if peer(&stream).ok()?.uid() != user_id {
            return None;
        }
        stream.set_read_timeout(Some(wait)).ok()?;
        stream.set_write_timeout(Some(wait)).ok()?;
        let mut connection = Self { stream };
        let welcome = connection
            .ask(&Frame {
                code: Code::Hello,
                body: Secret::new(hello.to_vec()),
            })
            .ok()?;
        (welcome.code == Code::Welcome).then_some(connection)
    }

    /// Sends `request` and reads the answer.
    pub(crate) fn ask(&mut self, request: &Frame) -> Result<Frame> {
        write_frame(&mut self.stream, request)?;
        read_frame(&mut self.stream, ANSWER_LIMIT)
    }
}

#[cfg(test)]
#[path = "client_test.rs"]
mod tests;
