//! The agent's server: it takes connections, ticks, and answers each request through
//! `authorize`. It writes no log.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, Scope};
use std::time::{Duration, SystemTime};

use droidless_core::{Clock, Error, Result, Secret, Sleeper, Stage};
use droidless_sys::{awake_time, screen_locked};

use crate::endpoint::Endpoint;
#[cfg(windows)]
use crate::pipe::NamedPipeListener;
use crate::state::{AgentSettings, AgentState, Refusal, Tick};
use crate::stream::{Caller, Listener, Stream};
#[cfg(unix)]
use crate::stream::{UnixSocketListener, check_pinning};
use crate::wire::{
    Code, Frame, LEASE_HELLO, decode_get, decode_put, encode_count, encode_held, encode_key,
    encode_refusal, read_frame, write_frame,
};

/// How large a `Hello` may be.
const HELLO_LIMIT: usize = 4 * 1024;
/// The largest request: a `Put` of the largest key the state takes (128 KiB) and its fields.
const REQUEST_LIMIT: usize = 256 * 1024;
/// How long the accept loop waits after a failed `accept` before it tries again.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);
/// Most connections served at once; one more is closed as soon as it is taken.
const MAX_CONNECTIONS: usize = 32;
/// The longest a thread waits before it looks at the stop flag again.
const STEP: Duration = Duration::from_millis(100);

/// Runs the agent at `endpoint` until nothing is left to hold: the body of the hidden `__agent`
/// command. The process is hardened first (no core dumps, not dumpable, no debugger; on Windows
/// no error dialog) and, on Unix, leaves the terminal's session; on Windows it was started
/// detached already. `tick` is how often held keys are checked; 5 s in use.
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
    #[cfg(unix)]
    let _ = droidless_sys::unix::leave_session();
    serve_with(
        endpoint,
        settings,
        clock,
        sleeper,
        tick,
        Timeouts::IN_USE,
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
    timeouts: Timeouts,
    user_id: u32,
) -> Result<()> {
    endpoint.check(user_id)?;
    #[cfg(unix)]
    let listener = {
        check_pinning()?;
        UnixSocketListener::bind(&endpoint.path, user_id)?
    };
    #[cfg(windows)]
    let listener = NamedPipeListener::bind(&endpoint.path)?;
    let agent = Agent::new(settings, endpoint.lease, &listener, clock, tick, timeouts);
    // Every thread is joined before this returns. The stop wipes the keys at once; each thread
    // then notices it within `STEP`, or once the write it is blocked in ends, within the write
    // timeout.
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
        agent.stop();
        #[cfg(unix)]
        listener.remove();
        served
    })
}

/// The one place a request meets the state. Another user is refused and touches nothing (the
/// server closes such a connection before any request). `Status` and `Lock` need the user only;
/// `Get` and `Put` are granted or refused by the state for the caller's terminal. A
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
        Code::Status => encode_held(&state.held(caller.grant)).map_err(malformed),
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
        Code::Hello | Code::Welcome | Code::Ok | Code::Refused => Err(None),
    }
}

/// How long a connection may take: to send its `Hello`, to send each request after it (a lease's
/// own connection waits as long as it likes), and to take each answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timeouts {
    pub hello: Duration,
    pub idle: Duration,
    pub write: Duration,
}

impl Timeouts {
    pub(crate) const IN_USE: Self = Self {
        hello: Duration::from_secs(10),
        idle: Duration::from_secs(10),
        write: Duration::from_secs(5),
    };
}

/// What every thread of a running agent shares.
#[derive(Debug)]
struct Agent<'a> {
    state: Mutex<AgentState>,
    /// Set, under the state's lock, together with wiping every key.
    stopped: AtomicBool,
    /// Whether a lease connection was taken: only the first one counts.
    lease_taken: AtomicBool,
    /// Connections being served now.
    live: AtomicUsize,
    lease: bool,
    listener: &'a dyn Listener,
    clock: &'a dyn Clock,
    timeouts: Timeouts,
    /// How often a waiting thread looks at the stop flag.
    poll: Duration,
}

impl<'a> Agent<'a> {
    fn new(
        settings: AgentSettings,
        lease: bool,
        listener: &'a dyn Listener,
        clock: &'a dyn Clock,
        tick: Duration,
        timeouts: Timeouts,
    ) -> Self {
        Self {
            state: Mutex::new(AgentState::new(settings, clock.now(), awake_time())),
            stopped: AtomicBool::new(false),
            lease_taken: AtomicBool::new(false),
            live: AtomicUsize::new(0),
            lease,
            listener,
            clock,
            timeouts,
            poll: tick.min(STEP).max(Duration::from_millis(1)),
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Wipes every key and sets the stop flag, then wakes the accept loop so `serve` returns.
    /// Never called with the state's lock held.
    fn stop(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first = self.stop_holding(&mut state);
        drop(state);
        self.wake_if(first);
    }

    /// The stop, by a thread that holds the state: whether it is the first.
    fn stop_holding(&self, state: &mut AgentState) -> bool {
        state.lock();
        !self.stopped.swap(true, Ordering::SeqCst)
    }

    fn wake_if(&self, first: bool) {
        if first {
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
                let first = self.stop_holding(&mut state);
                drop(state);
                self.wake_if(first);
                None
            }
        }
    }

    /// A tick of the state, then the grants of terminals that are gone dropped. A logon session
    /// on Windows has no leader to ask, so there every terminal counts as alive.
    fn tick(&self, state: &mut AgentState, now: SystemTime) -> Tick {
        let ticked = state.tick(now, awake_time(), screen_locked());
        #[cfg(unix)]
        state.prune(&|grant| droidless_sys::unix::session_alive(grant.leader, grant.started));
        #[cfg(windows)]
        state.prune(&|_| true);
        ticked
    }

    /// Ticks every `tick`, sleeping in short steps so a stop is seen soon.
    fn tick_until_stopped(&self, sleeper: &dyn Sleeper, tick: Duration) {
        let mut slept = Duration::ZERO;
        loop {
            sleeper.sleep(self.poll);
            if self.is_stopped() {
                return;
            }
            slept = slept.saturating_add(self.poll);
            if slept < tick {
                continue;
            }
            slept = Duration::ZERO;
            let Some(mut state) = self.state() else {
                return;
            };
            if self.tick(&mut state, self.clock.now()) == Tick::Exit {
                let first = self.stop_holding(&mut state);
                drop(state);
                self.wake_if(first);
                return;
            }
        }
    }

    /// One thread per connection, at most `MAX_CONNECTIONS`; a connection over that, or whose
    /// thread cannot start, is closed. A failed `accept` never ends the server.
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
                    if self.live.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                        continue;
                    }
                    self.live.fetch_add(1, Ordering::SeqCst);
                    let slot = Slot(&self.live);
                    let _ = thread::Builder::new().spawn_scoped(scope, move || {
                        let _slot = slot;
                        self.converse(stream);
                    });
                }
                Err(_) => sleeper.sleep(ACCEPT_BACKOFF),
            }
        }
    }

    /// A connection: `Hello` in time, then requests, each in time unless this is the lease's own
    /// connection, until it closes or the agent stops. Any failure closes this connection only.
    fn converse(&self, mut stream: Box<dyn Stream>) {
        let Some(hello) = self.read(&mut *stream, HELLO_LIMIT, Some(self.timeouts.hello)) else {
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
        let lease = (self.lease
            && hello.body.expose() == LEASE_HELLO
            && !self.lease_taken.swap(true, Ordering::SeqCst))
        .then(|| LeaseConnection(self));
        let idle = if lease.is_some() {
            None
        } else {
            Some(self.timeouts.idle)
        };
        let welcome = Frame {
            code: Code::Welcome,
            body: Secret::new(Vec::new()),
        };
        if !self.send(&mut *stream, &welcome) {
            return;
        }
        while let Some(request) = self.read(&mut *stream, REQUEST_LIMIT, idle) {
            let Some(answer) = self.answer(caller, &request) else {
                return;
            };
            let carries_key = request.code == Code::Get && answer.code == Code::Ok;
            // The answer, a key among them, is a `Secret`: dropped and wiped when it is not sent.
            let sent = (!carries_key || stream.still_there().unwrap_or(false))
                && self.send(&mut *stream, &answer);
            if !sent {
                return;
            }
        }
    }

    /// The answer to `request`, after a tick at the same moment, so a request straight after a
    /// sleep or a screen lock finds the keys already gone. Once stopped, every request is refused.
    /// The agent stops, before the answer is sent, when nothing is held and the tick said so or the
    /// request was a `Lock`.
    fn answer(&self, caller: Caller, request: &Frame) -> Option<Frame> {
        let mut state = self.state()?;
        if self.is_stopped() {
            return Some(Frame {
                code: Code::Refused,
                body: encode_refusal(None),
            });
        }
        let now = self.clock.now();
        let ticked = self.tick(&mut state, now);
        let answer = authorize(&mut state, caller, request, now);
        let stop = state.held(caller.grant).is_empty()
            && (ticked == Tick::Exit || request.code == Code::Lock);
        let first = stop && self.stop_holding(&mut state);
        drop(state);
        self.wake_if(first);
        Some(answer)
    }

    /// One frame, read within `within` when given.
    fn read(
        &self,
        stream: &mut dyn Stream,
        limit: usize,
        within: Option<Duration>,
    ) -> Option<Frame> {
        let deadline = within.map(|within| self.clock.monotonic().saturating_add(within));
        let mut patient = Patient {
            stream,
            agent: self,
            deadline,
        };
        read_frame(&mut patient, limit).ok()
    }

    /// Writes `frame` within the write timeout; false when it could not.
    fn send(&self, stream: &mut dyn Stream, frame: &Frame) -> bool {
        let deadline = self.clock.monotonic().saturating_add(self.timeouts.write);
        let mut patient = Patient {
            stream,
            agent: self,
            deadline: Some(deadline),
        };
        write_frame(&mut patient, frame).is_ok()
    }
}

/// A connection being served: counted while its thread runs, or until the thread fails to start.
struct Slot<'s>(&'s AtomicUsize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The lease's own connection: when it closes, whatever closed it, the agent stops.
struct LeaseConnection<'s, 'a>(&'s Agent<'a>);

impl Drop for LeaseConnection<'_, '_> {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// Reads that wait in short steps, and writes that wait once, each giving up at `deadline` (of
/// `Clock::monotonic`) when there is one. A read gives up once the agent has stopped. A write is
/// never retried after it timed out: it may have sent part of a frame (on Windows a cancelled
/// pipe write does not say reliably how much), so the timeout ends the connection. A stopping
/// agent therefore still sends the answer to the request that stopped it, and waits for a stalled
/// write until its deadline at most.
struct Patient<'s, 'a> {
    stream: &'s mut dyn Stream,
    agent: &'s Agent<'a>,
    deadline: Option<Duration>,
}

impl Patient<'_, '_> {
    /// What is left until the deadline; `None` without one. `TimedOut` once it has passed.
    fn left(&self) -> io::Result<Option<Duration>> {
        let Some(deadline) = self.deadline else {
            return Ok(None);
        };
        let left = deadline.saturating_sub(self.agent.clock.monotonic());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(Some(left))
    }

    /// How long the next step of a read may wait; `TimedOut` once the deadline has passed.
    fn wait(&self) -> io::Result<Duration> {
        Ok(self
            .left()?
            .map_or(self.agent.poll, |left| left.min(self.agent.poll)))
    }

    fn stopping(&self) -> io::Result<()> {
        if self.agent.is_stopped() {
            Err(io::Error::other("the agent is stopping"))
        } else {
            Ok(())
        }
    }
}

/// Whether an I/O error only means the wait ran out, or was interrupted.
fn waited(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

impl Read for Patient<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            self.stopping()?;
            let wait = self.wait()?;
            self.stream.set_read_timeout(wait)?;
            match self.stream.read(buf) {
                Err(e) if waited(&e) => {}
                other => return other,
            }
        }
    }
}

impl Write for Patient<'_, '_> {
    /// One write, waiting until the deadline (the write timeout when there is none). A write
    /// that ran out of time is `TimedOut` and is not tried again. A partial write is not a
    /// timeout: `write_all` goes on with the rest, within the same deadline.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let wait = self.left()?.unwrap_or(self.agent.timeouts.write);
        self.stream.set_write_timeout(wait)?;
        match self.stream.write(buf) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Err(io::ErrorKind::TimedOut.into())
            }
            other => other,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn unhardened(cause: &io::Error) -> Error {
    Error::new(
        Stage::Run,
        format!("the unlock agent cannot protect its memory: {cause}"),
    )
    .with_fix("unlock for each command instead")
}

// These tests use Unix sockets; the Windows ones are in pipe_test.rs.
#[cfg(test)]
#[cfg(unix)]
#[path = "server_test.rs"]
mod tests;
