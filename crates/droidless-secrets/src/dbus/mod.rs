//! A small blocking D-Bus client: one connection to the session bus, method calls and one signal.
//!
//! `zbus` needs an async runtime and the other clients link C libdbus, so droidless speaks the
//! protocol itself: EXTERNAL authentication over a unix socket, little-endian messages, no file
//! descriptors.

mod auth;
mod wire;

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Env, Error, Result, Stage};
use zeroize::Zeroizing;

pub(crate) use wire::Value;
use wire::{FIXED, Header, Kind, Message};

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

/// A connection to a message bus, authenticated and named.
#[derive(Debug)]
pub(crate) struct Bus {
    stream: UnixStream,
    serial: u32,
    /// The stream's read timeout, named when a read runs out of it.
    timeout: Option<Duration>,
}

impl Bus {
    /// Connects to the session bus, with `timeout` on every read and write.
    pub(crate) fn session(env: &Env, timeout: Duration) -> Result<Self> {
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
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|error| failed(&error, Some(timeout)))?;
        Self::over(stream, droidless_sys::user_id())
    }

    /// Authenticates as `user_id` over `stream` and says `Hello` to the bus.
    pub(crate) fn over(mut stream: UnixStream, user_id: u32) -> Result<Self> {
        let timeout = stream.read_timeout().ok().flatten();
        auth::authenticate(&mut stream, user_id, timeout)?;
        let mut bus = Self {
            stream,
            serial: 0,
            timeout,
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

    /// Calls a method and returns the reply's body. Messages that are not its reply are skipped.
    pub(crate) fn call(&mut self, call: &Call<'_>) -> Result<Vec<Value>> {
        let serial = self.send(call)?;
        loop {
            let message = self.receive()?;
            if message.header.reply_serial != Some(serial) {
                continue;
            }
            match message.header.kind {
                Kind::MethodReturn => return message.body(),
                Kind::Error => return Err(peer_error(&message)),
                _ => {}
            }
        }
    }

    /// Waits for a signal from `path`, asking the bus first to route it here.
    pub(crate) fn wait_signal(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
    ) -> Result<Vec<Value>> {
        let rule = format!("type='signal',path='{path}',interface='{interface}',member='{member}'");
        self.call(&Call {
            destination: BUS_NAME,
            path: BUS_PATH,
            interface: BUS_NAME,
            member: "AddMatch",
            body: vec![Value::Str(rule)],
        })?;
        loop {
            let message = self.receive()?;
            let header = &message.header;
            if header.kind == Kind::Signal
                && header.path.as_deref() == Some(path)
                && header.interface.as_deref() == Some(interface)
                && header.member.as_deref() == Some(member)
            {
                return message.body();
            }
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
        self.stream
            .write_all(&bytes)
            .map_err(|error| failed(&error, self.timeout))?;
        Ok(self.serial)
    }

    /// The next message, read into one buffer of the length its header gives, once checked.
    fn receive(&mut self) -> Result<Message> {
        let mut fixed = [0; FIXED];
        self.read(&mut fixed)?;
        let mut bytes = Zeroizing::new(vec![0; wire::message_length(&fixed)?]);
        let (start, rest) = bytes.split_at_mut(FIXED);
        start.copy_from_slice(&fixed);
        self.read(rest)?;
        wire::decode(bytes)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<()> {
        self.stream
            .read_exact(buffer)
            .map_err(|error| failed(&error, self.timeout))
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
    match text {
        Some(text) => Error::new(Stage::Config, format!("{name}: {text}")),
        None => Error::new(Stage::Config, name),
    }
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

/// A failed read or write: a timeout names how long the peer had.
fn failed(error: &io::Error, timeout: Option<Duration>) -> Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => Error::new(
            Stage::Config,
            format!(
                "the D-Bus peer did not answer in {} s",
                timeout.unwrap_or_default().as_secs()
            ),
        )
        .with_fix("check that the keyring is running and answering, then try again"),
        io::ErrorKind::UnexpectedEof => {
            Error::new(Stage::Config, "the D-Bus peer closed the connection")
        }
        _ => Error::new(
            Stage::Config,
            format!("the D-Bus connection failed ({error})"),
        ),
    }
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
