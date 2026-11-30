//! The agent's server: it takes connections, ticks, and answers each request through
//! `authorize`. It writes no log.

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, Scope};
use std::time::{Duration, SystemTime};

use droidless_core::{Clock, Error, Result, Secret, Sleeper, Stage};
use droidless_sys::{awake_time, screen_locked};

use crate::endpoint::Endpoint;
use crate::state::{AgentSettings, AgentState, Refusal, Tick};
use crate::stream::{Caller, Listener, Stream, UnixSocketListener, check_pinning};
use crate::wire::{
    Code, Frame, LEASE_HELLO, decode_get, decode_join, decode_put, encode_count, encode_held,
    encode_key, encode_refusal, read_frame, write_frame,
};

/// How long a connection has to send its `Hello`, and how large that may be.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const HELLO_LIMIT: usize = 4 * 1024;
/// The largest request: a `Put` of the largest key the state takes (128 KiB) and its fields.
const REQUEST_LIMIT: usize = 256 * 1024;
/// How long the accept loop waits after a failed `accept` before it tries again.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

/// Runs the agent at `endpoint` until nothing is left to hold: the body of the hidden `__agent`
/// command. The process is hardened first (no core dumps, not dumpable, no debugger) and leaves
/// the terminal's session. `tick` is how often held keys are checked; 5 s in use.
pub fn serve(
    endpoint: &Endpoint,
    settings: AgentSettings,
    clock: &dyn Clock,
    sleeper: &dyn Sleeper,
    tick: Duration,
) -> Result<()> {
    droidless_sys::harden_process().map_err(|e| unhardened(&e))?;
    droidless_sys::deny_attach().map_err(|e| unhardened(&e))?;
    // A process that already leads its own session (started with one) has nothing to leave.
    let _ = droidless_sys::unix::leave_session();
    serve_with(
        endpoint,
        settings,
        clock,
        sleeper,
        tick,
        HELLO_TIMEOUT,
        droidless_sys::user_id(),
    )
}

/// `serve` without hardening the process, so tests can run it on a thread.
pub(crate) fn serve_with(
    endpoint: &Endpoint,
    settings: AgentSettings,
    clock: &dyn Clock,
    sleeper: &dyn Sleeper,
    tick: Duration,
    hello_timeout: Duration,
    user_id: u32,
) -> Result<()> {
    endpoint.check(user_id)?;
    check_pinning()?;
    let listener = UnixSocketListener::bind(&endpoint.path, user_id)?;
    let agent = Agent {
        state: Mutex::new(AgentState::new(settings, clock.now(), awake_time())),
        stopped: AtomicBool::new(false),
        lease_taken: AtomicBool::new(false),
        lease: endpoint.lease,
        listener: &listener,
        clock,
        hello_timeout,
        poll: tick.max(Duration::from_millis(1)),
    };
    // Every thread is joined before this returns: at most one `tick` after the stop, which wipes
    // the keys and removes the socket first.
    thread::scope(|scope| {
        let served = thread::Builder::new()
            .spawn_scoped(scope, || agent.tick_until_stopped(sleeper, tick))
            .map(|_| agent.accept_until_stopped(scope, sleeper))
            .map_err(|e| {
                Error::new(
                    Stage::Run,
                    format!("the agent cannot start its ticker: {e}"),
                )
                .with_fix("try again")
            });
        agent.stopped.store(true, Ordering::SeqCst);
        agent.lock_everything();
        listener.remove();
        served
    })
}

/// The one place a request meets the state. Another user is refused and touches nothing (the
/// server closes such a connection before any request). `Status` and `Lock` need the user only;
/// `Get`, `Put` and `Join` are granted or refused by the state for the caller's terminal. A
/// request that does not parse, or is not a request, is refused with no reason.
pub(crate) fn authorize(
    state: &mut AgentState,
    caller: Caller,
    frame: &Frame,
    now: SystemTime,
) -> Frame {
    let answer = if caller.same_user {
        outcome(state, caller, frame, now)
    } else {
        Err(None)
    };
    match answer {
        Ok(body) => Frame {
            code: Code::Ok,
            body,
        },
        Err(refusal) => Frame {
            code: Code::Refused,
            body: encode_refusal(refusal),
        },
    }
}

fn outcome(
    state: &mut AgentState,
    caller: Caller,
    frame: &Frame,
    now: SystemTime,
) -> core::result::Result<Secret, Option<Refusal>> {
    let malformed = |_: Error| None;
    match frame.code {
        Code::Status => encode_held(&state.held()).map_err(malformed),
        Code::Lock => Ok(encode_count(state.lock())),
        Code::Get => {
            let store_id = decode_get(&frame.body).map_err(malformed)?;
            let key = state.get(caller.grant, &store_id, now).map_err(Some)?;
            encode_key(&key).map_err(malformed)
        }
        Code::Put => {
            let (store_id, key, hold) = decode_put(&frame.body).map_err(malformed)?;
            // The key has an allocation of its own: keep it out of swap where the system lets us.
            let _ = droidless_sys::lock_memory(key.expose());
            let held = state
                .put(caller.grant, &store_id, key, hold, now)
                .map_err(Some)?;
            encode_held(&[held]).map_err(malformed)
        }
        Code::Join => {
            let (store_id, key) = decode_join(&frame.body).map_err(malformed)?;
            state
                .join(caller.grant, &store_id, &key, now)
                .map_err(Some)?;
            Ok(Secret::new(Vec::new()))
        }
        Code::Hello | Code::Welcome | Code::Ok | Code::Refused => Err(None),
    }
}

/// What every thread of a running agent shares.
#[derive(Debug)]
struct Agent<'a> {
    state: Mutex<AgentState>,
    stopped: AtomicBool,
    /// Whether a lease connection was taken: only the first one counts.
    lease_taken: AtomicBool,
    lease: bool,
    listener: &'a dyn Listener,
    clock: &'a dyn Clock,
    hello_timeout: Duration,
    /// How often a waiting read looks at the stop flag.
    poll: Duration,
}

impl<'a> Agent<'a> {
    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Sets the stop flag and wakes the accept loop, so `serve` returns.
    fn stop(&self) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            self.listener.wake();
        }
    }

    /// The state. A lock poisoned by a thread that panicked is treated as a reason to drop
    /// everything and stop: `None`.
    fn state(&self) -> Option<MutexGuard<'_, AgentState>> {
        match self.state.lock() {
            Ok(state) => Some(state),
            Err(poisoned) => {
                let mut state = poisoned.into_inner();
                state.lock();
                drop(state);
                self.stop();
                None
            }
        }
    }

    fn lock_everything(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.lock();
    }

    fn tick_until_stopped(&self, sleeper: &dyn Sleeper, tick: Duration) {
        loop {
            sleeper.sleep(tick);
            if self.is_stopped() {
                return;
            }
            let Some(mut state) = self.state() else {
                return;
            };
            let ticked = state.tick(self.clock.now(), awake_time(), screen_locked());
            drop(state);
            if ticked == Tick::Exit {
                self.stop();
                return;
            }
        }
    }

    /// One thread per connection; a connection whose thread cannot start is closed. A failed
    /// `accept` never ends the server.
    fn accept_until_stopped<'scope>(
        &'scope self,
        scope: &'scope Scope<'scope, '_>,
        sleeper: &dyn Sleeper,
    ) where
        'a: 'scope,
    {
        loop {
            let accepted = self.listener.accept();
            if self.is_stopped() {
                return;
            }
            match accepted {
                Ok(stream) => {
                    let _ =
                        thread::Builder::new().spawn_scoped(scope, move || self.converse(stream));
                }
                Err(_) => sleeper.sleep(ACCEPT_BACKOFF),
            }
        }
    }

    /// A connection: `Hello` in time, then requests until it closes or the agent stops. Any
    /// failure closes this connection only.
    fn converse(&self, mut stream: Box<dyn Stream>) {
        let deadline = self.clock.monotonic().saturating_add(self.hello_timeout);
        let Some(hello) = self.read(&mut *stream, HELLO_LIMIT, Some(deadline)) else {
            return;
        };
        if hello.code != Code::Hello {
            return;
        }
        let Ok(caller) = stream.caller() else {
            return;
        };
        if !caller.same_user {
            return;
        }
        let _lease = (self.lease
            && hello.body.expose() == LEASE_HELLO
            && !self.lease_taken.swap(true, Ordering::SeqCst))
        .then(|| LeaseConnection(self));
        let welcome = Frame {
            code: Code::Welcome,
            body: Secret::new(Vec::new()),
        };
        if write_frame(&mut *stream, &welcome).is_err() {
            return;
        }
        while let Some(request) = self.read(&mut *stream, REQUEST_LIMIT, None) {
            let Some((answer, stop)) = self.answer(caller, &request) else {
                return;
            };
            let carries_key = request.code == Code::Get && answer.code == Code::Ok;
            let sent = (!carries_key || stream.still_there().unwrap_or(false))
                && write_frame(&mut *stream, &answer).is_ok();
            if stop {
                self.stop();
            }
            if !sent {
                return;
            }
        }
    }

    /// The answer to `request`, after a tick at the same moment, so a request straight after a
    /// sleep or a screen lock finds the keys already gone. Also whether the agent should stop
    /// once it is sent: nothing is held, and the tick said so or the request was a `Lock`.
    fn answer(&self, caller: Caller, request: &Frame) -> Option<(Frame, bool)> {
        let mut state = self.state()?;
        let now = self.clock.now();
        let ticked = state.tick(now, awake_time(), screen_locked());
        let answer = authorize(&mut state, caller, request, now);
        let stop = state.held().is_empty() && (ticked == Tick::Exit || request.code == Code::Lock);
        Some((answer, stop))
    }

    fn read(
        &self,
        stream: &mut dyn Stream,
        limit: usize,
        deadline: Option<Duration>,
    ) -> Option<Frame> {
        let mut patient = Patient {
            stream,
            agent: self,
            deadline,
        };
        read_frame(&mut patient, limit).ok()
    }
}

/// The lease's own connection: when it closes, whatever closed it, the agent stops.
struct LeaseConnection<'s, 'a>(&'s Agent<'a>);

impl Drop for LeaseConnection<'_, '_> {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// Reads that wait in short steps, so a waiting connection notices the agent stopping, and that
/// give up at `deadline` (of `Clock::monotonic`), when there is one.
struct Patient<'s, 'a> {
    stream: &'s mut dyn Stream,
    agent: &'s Agent<'a>,
    deadline: Option<Duration>,
}

impl Read for Patient<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.agent.is_stopped() {
                return Err(io::Error::other("the agent is stopping"));
            }
            let mut wait = self.agent.poll;
            if let Some(deadline) = self.deadline {
                let left = deadline.saturating_sub(self.agent.clock.monotonic());
                if left.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                wait = wait.min(left);
            }
            self.stream.set_read_timeout(wait)?;
            match self.stream.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                other => return other,
            }
        }
    }
}

fn unhardened(cause: &io::Error) -> Error {
    Error::new(
        Stage::Run,
        format!("the unlock agent cannot protect its memory: {cause}"),
    )
    .with_fix("unlock for each command instead")
}

#[cfg(test)]
#[path = "server_test.rs"]
mod tests;
