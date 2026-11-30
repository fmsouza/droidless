//! A small blocking D-Bus client: one connection to the session bus, method calls and one signal.
//!
//! `zbus` needs an async runtime and the other clients link C libdbus, so droidless speaks the
//! protocol itself: EXTERNAL authentication over a unix socket, little-endian messages, no file
//! descriptors.

mod auth;
mod wire;

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Clock, Env, Error, Result, Stage};
use zeroize::Zeroizing;

pub(crate) use wire::Value;
use wire::{FIXED, Header, Kind, Message};

/// The wire format, for tests that play a peer.
#[cfg(test)]
pub(crate) mod testing {
    pub(crate) use super::wire::{FIXED, Header, Kind, Message, decode, encode, message_length};
}

/// The message bus itself, which answers `Hello` and `AddMatch`.
const BUS_NAME: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

const BUS_FIX: &str =
    "start droidless in a desktop session, or set DBUS_SESSION_BUS_ADDRESS to its unix: address";

/// A method call: where it goes, what it calls and its arguments.
#[derive(Debug)]
pub(crate) struct Call<'a> {
    pub(crate) destination: &'a str,
    pub(crate) path: &'a str,
    pub(crate) interface: &'a str,
    pub(crate) member: &'a str,
    pub(crate) body: Vec<Value>,
}

/// A signal: who sends it, from which object, and its interface and name. The sender is a
/// unique name such as `:1.42`, or a well-known name such as `org.freedesktop.secrets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) sender: String,
    pub(crate) path: String,
    pub(crate) interface: String,
    pub(crate) member: String,
}

/// A connection to a message bus, authenticated and named.
#[derive(Debug)]
pub(crate) struct Bus {
    stream: UnixStream,
    serial: u32,
    clock: Arc<dyn Clock>,
    /// How long a method call may take, from sending it to its reply.
    timeout: Duration,
    /// Set by a failed read or write, after which the stream may be part-way through a message.
    broken: bool,
    subscriptions: Vec<Subscription>,
    /// Signals subscribed to that arrived while something else was being waited for.
    pending: VecDeque<Message>,
}

/// The most signals kept for `wait_signal`; past it the oldest is dropped.
const MAX_PENDING: usize = 64;

/// A signal subscribed to, with the unique name of its sender.
#[derive(Debug, Clone)]
struct Subscription {
    signal: Match,
    sender: String,
}

impl Subscription {
    fn matches(&self, message: &Message) -> bool {
        let header = &message.header;
        header.kind == Kind::Signal
            && header.sender.as_deref() == Some(self.sender.as_str())
            && header.path.as_deref() == Some(self.signal.path.as_str())
            && header.interface.as_deref() == Some(self.signal.interface.as_str())
            && header.member.as_deref() == Some(self.signal.member.as_str())
    }
}

impl Bus {
    /// Connects to the session bus as `user_id`; each method call then has `timeout` to be answered.
    pub(crate) fn session(
        env: &Env,
        user_id: u32,
        clock: Arc<dyn Clock>,
        timeout: Duration,
    ) -> Result<Self> {
        let stream = match address(env)? {
            Address::Configured(socket) => connect(&socket).map_err(|error| {
                Error::new(
                    Stage::Config,
                    format!("the D-Bus session bus did not accept a connection ({error})"),
                )
                .with_fix(BUS_FIX)
            })?,
            Address::Default(path) => connect(&Socket::Path(path)).map_err(|_| no_bus())?,
        };
        Self::over(stream, user_id, clock, timeout)
    }

    /// Authenticates as `user_id` over `stream` and says `Hello` to the bus. Authentication and
    /// each method call have `timeout`.
    pub(crate) fn over(
        mut stream: UnixStream,
        user_id: u32,
        clock: Arc<dyn Clock>,
        timeout: Duration,
    ) -> Result<Self> {
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|error| failed(&error, timeout))?;
        auth::authenticate(&mut stream, user_id, timeout)?;
        let mut bus = Self {
            stream,
            serial: 0,
            clock,
            timeout,
            broken: false,
            subscriptions: Vec::new(),
            pending: VecDeque::new(),
        };
        bus.call(&Call {
            destination: BUS_NAME,
            path: BUS_PATH,
            interface: BUS_NAME,
            member: "Hello",
            body: Vec::new(),
        })?;
        Ok(bus)
    }

    /// Calls a method and returns the reply's body, within the bus's timeout counted from now.
    /// Signals subscribed to that arrive first are kept for `wait_signal`; anything else that is
    /// not the reply is skipped.
    pub(crate) fn call(&mut self, call: &Call<'_>) -> Result<Vec<Value>> {
        self.usable()?;
        let deadline = self.deadline(self.timeout);
        let serial = self.send(call)?;
        loop {
            let message = self.receive(deadline, self.timeout)?;
            if message.header.reply_serial != Some(serial) {
                self.keep(message);
                continue;
            }
            match message.header.kind {
                Kind::MethodReturn => return message.body(),
                Kind::Error => return Err(peer_error(&message)),
                _ => {}
            }
        }
    }

    /// Asks the bus to route the signals `signal` names here, and returns once it has. From then
    /// on such a signal is kept, even when it arrives while a method call waits for its reply.
    /// Subscribe before the call that makes the signal come.
    pub(crate) fn subscribe(&mut self, signal: &Match) -> Result<()> {
        let sender = if signal.sender.starts_with(':') {
            signal.sender.clone()
        } else {
            self.name_owner(&signal.sender)?
        };
        let rule = format!(
            "type='signal',sender='{sender}',path='{}',interface='{}',member='{}'",
            signal.path, signal.interface, signal.member
        );
        self.call(&Call {
            destination: BUS_NAME,
            path: BUS_PATH,
            interface: BUS_NAME,
            member: "AddMatch",
            body: vec![Value::Str(rule)],
        })?;
        self.subscriptions.push(Subscription {
            signal: signal.clone(),
            sender,
        });
        Ok(())
    }

    /// The body of the next signal `signal` names, which must have been subscribed to: one kept
    /// since, else the next to arrive within `budget`.
    pub(crate) fn wait_signal(&mut self, signal: &Match, budget: Duration) -> Result<Vec<Value>> {
        self.usable()?;
        let subscription = self
            .subscriptions
            .iter()
            .find(|subscription| subscription.signal == *signal)
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    Stage::Config,
                    "droidless waited for a D-Bus signal it had not subscribed to",
                )
                .with_fix("this is a bug in droidless; please report it")
            })?;
        if let Some(at) = self
            .pending
            .iter()
            .position(|kept| subscription.matches(kept))
            && let Some(kept) = self.pending.remove(at)
        {
            return kept.body();
        }
        let deadline = self.deadline(budget);
        loop {
            let message = self.receive(deadline, budget)?;
            if subscription.matches(&message) {
                return message.body();
            }
            self.keep(message);
        }
    }

    /// The unique name that owns the well-known `name` now.
    fn name_owner(&mut self, name: &str) -> Result<String> {
        let reply = self.call(&Call {
            destination: BUS_NAME,
            path: BUS_PATH,
            interface: BUS_NAME,
            member: "GetNameOwner",
            body: vec![Value::Str(name.into())],
        })?;
        match reply.into_iter().next() {
            Some(Value::Str(owner)) => Ok(owner),
            _ => Err(wire::malformed()),
        }
    }

    /// Keeps `message` for `wait_signal` when it is a signal subscribed to; skips it otherwise.
    /// Past `MAX_PENDING` the oldest kept signal is dropped.
    fn keep(&mut self, message: Message) {
        if self
            .subscriptions
            .iter()
            .any(|subscription| subscription.matches(&message))
        {
            if self.pending.len() >= MAX_PENDING {
                self.pending.pop_front();
            }
            self.pending.push_back(message);
        }
    }

    fn send(&mut self, call: &Call<'_>) -> Result<u32> {
        // Serials are never 0; after `u32::MAX` they start again at 1.
        self.serial = self.serial.checked_add(1).unwrap_or(1);
        let mut header = Header::new(Kind::MethodCall, self.serial);
        header.path = Some(call.path.into());
        header.interface = Some(call.interface.into());
        header.member = Some(call.member.into());
        header.destination = Some(call.destination.into());
        let bytes = wire::encode(&header, &call.body)?;
        if let Err(error) = self.stream.write_all(&bytes) {
            self.broken = true;
            return Err(failed(&error, self.timeout));
        }
        Ok(self.serial)
    }

    fn usable(&self) -> Result<()> {
        if self.broken {
            return Err(Error::new(
                Stage::Config,
                "the D-Bus connection is unusable after an earlier error",
            )
            .with_fix("open a new connection and try again"));
        }
        Ok(())
    }

    /// The monotonic reading `budget` from now.
    fn deadline(&self, budget: Duration) -> Duration {
        self.clock.monotonic().saturating_add(budget)
    }

    /// The next message, read into one buffer of the length its header gives, once checked. Each
    /// read may take only what is left before `deadline`; `budget` is named when it runs out.
    /// Any failure once reading has started leaves the `Bus` broken.
    fn receive(&mut self, deadline: Duration, budget: Duration) -> Result<Message> {
        if deadline <= self.clock.monotonic() {
            return Err(timed_out(budget));
        }
        let message = self.read_message(deadline, budget);
        self.broken |= message.is_err();
        message
    }

    fn read_message(&mut self, deadline: Duration, budget: Duration) -> Result<Message> {
        let mut fixed = [0; FIXED];
        self.read(&mut fixed, deadline, budget)?;
        let mut bytes = Zeroizing::new(vec![0; wire::message_length(&fixed)?]);
        let (start, rest) = bytes.split_at_mut(FIXED);
        start.copy_from_slice(&fixed);
        self.read(rest, deadline, budget)?;
        wire::decode(bytes)
    }

    fn read(&mut self, buffer: &mut [u8], deadline: Duration, budget: Duration) -> Result<()> {
        let left = deadline.saturating_sub(self.clock.monotonic());
        if left.is_zero() {
            return Err(timed_out(budget));
        }
        // macOS refuses a new timeout once the peer has closed, even with its last messages still
        // to be read; the read then reports the closed connection itself.
        let _ = self.stream.set_read_timeout(Some(left));
        self.stream
            .read_exact(buffer)
            .map_err(|error| failed(&error, budget))
    }
}

/// An `ERROR` reply: its name, then the first string of its body when it has one.
fn peer_error(message: &Message) -> Error {
    let name = message
        .header
        .error_name
        .as_deref()
        .unwrap_or("an unnamed D-Bus error");
    let text = message.body().ok().and_then(|body| {
        body.into_iter().find_map(|value| match value {
            Value::Str(text) => Some(text),
            _ => None,
        })
    });
    let cause = match text {
        Some(text) => format!("{name}: {text}"),
        None => name.to_string(),
    };
    Error::new(Stage::Config, cause)
        .with_fix("check that the keyring is running and unlocked, then try again")
}

/// A socket the session bus listens on.
#[derive(Debug)]
enum Socket {
    Path(PathBuf),
    #[cfg(target_os = "linux")]
    Abstract(Vec<u8>),
}

/// Where the session bus is: named in `DBUS_SESSION_BUS_ADDRESS`, or the systemd default.
#[derive(Debug)]
enum Address {
    Configured(Socket),
    Default(PathBuf),
}

fn no_bus() -> Error {
    Error::new(Stage::Config, "no D-Bus session bus was found").with_fix(BUS_FIX)
}

/// The first usable entry of `DBUS_SESSION_BUS_ADDRESS`, else `$XDG_RUNTIME_DIR/bus`. A bus
/// configured only over another transport is refused rather than passed over for the default.
fn address(env: &Env) -> Result<Address> {
    let configured = env.get("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let mut refused = None;
    for entry in configured.split(';').filter(|entry| !entry.is_empty()) {
        let (transport, parameters) = entry.split_once(':').unwrap_or((entry, ""));
        if transport != "unix" {
            refused.get_or_insert(transport);
            continue;
        }
        if let Some(socket) = unix_socket(parameters) {
            return Ok(Address::Configured(socket));
        }
    }
    if let Some(transport) = refused {
        return Err(Error::new(
            Stage::Config,
            format!("droidless reaches the session bus over a unix socket only ({transport})"),
        )
        .with_fix(BUS_FIX));
    }
    match env.get("XDG_RUNTIME_DIR") {
        Some(dir) if !dir.is_empty() => Ok(Address::Default(Path::new(dir).join("bus"))),
        _ => Err(no_bus()),
    }
}

/// The socket a `unix:` entry names: `path=`, or on Linux `abstract=`.
fn unix_socket(parameters: &str) -> Option<Socket> {
    parameters.split(',').find_map(|parameter| {
        let (key, value) = parameter.split_once('=')?;
        let value = unescape(value)?;
        match key {
            "path" => Some(Socket::Path(PathBuf::from(OsStr::from_bytes(&value)))),
            #[cfg(target_os = "linux")]
            "abstract" => Some(Socket::Abstract(value)),
            _ => None,
        }
    })
}

/// An address value with its `%xx` escapes decoded; `None` when an escape is broken.
fn unescape(value: &str) -> Option<Vec<u8>> {
    let mut bytes = value.bytes();
    let mut out = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            out.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            out.push(byte);
        }
    }
    Some(out)
}

fn connect(socket: &Socket) -> io::Result<UnixStream> {
    match socket {
        Socket::Path(path) => UnixStream::connect(path),
        #[cfg(target_os = "linux")]
        Socket::Abstract(name) => {
            use std::os::linux::net::SocketAddrExt;
            let address = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
            UnixStream::connect_addr(&address)
        }
    }
}

/// A wait as it is shown: whole seconds as `n s`, anything else in milliseconds, rounded up.
fn shown(wait: Duration) -> String {
    if wait.subsec_nanos() == 0 {
        format!("{} s", wait.as_secs())
    } else {
        let millis = wait.as_nanos().div_ceil(1_000_000);
        format!("{millis} ms")
    }
}

fn timed_out(budget: Duration) -> Error {
    Error::new(
        Stage::Config,
        format!("the D-Bus peer did not answer in {}", shown(budget)),
    )
    .with_fix("check that the keyring is running and answering, then try again")
}

/// A failed read or write: a timeout names how long the peer had.
fn failed(error: &io::Error, timeout: Duration) -> Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => timed_out(timeout),
        io::ErrorKind::UnexpectedEof => {
            Error::new(Stage::Config, "the D-Bus peer closed the connection")
                .with_fix("check that the keyring is running, then try again")
        }
        _ => Error::new(
            Stage::Config,
            format!("the D-Bus connection failed ({error})"),
        )
        .with_fix(
            "check that a D-Bus session bus is running (DBUS_SESSION_BUS_ADDRESS), then try again",
        ),
    }
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
