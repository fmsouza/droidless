//! The frames the agent and its clients exchange.

use std::fmt;
use std::io::{self, Read, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use droidless_core::{Error, Result, Secret, Stage};
use droidless_vault::{Held, Hold, Place};
use zeroize::Zeroizing;

use crate::state::Refusal;

/// The version of the wire format.
pub const PROTOCOL: u16 = 1;

/// What a frame asks or answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Hello = 1,
    Status = 10,
    Get = 11,
    Put = 12,
    Lock = 14,
    Join = 15,
    Welcome = 100,
    Ok = 110,
    Refused = 111,
}

/// A message: a code and a body. The body can hold a key, so it is a `Secret`.
pub struct Frame {
    pub code: Code,
    pub body: Secret,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("code", &self.code)
            .field("body_len", &self.body.expose().len())
            .finish()
    }
}

const MAGIC: [u8; 4] = *b"DLAG";
const HEADER_LEN: usize = 12;
const FIX: &str = "run droidless lock, then try again";

impl Code {
    fn from_wire(value: u16) -> Option<Self> {
        Some(match value {
            1 => Self::Hello,
            10 => Self::Status,
            11 => Self::Get,
            12 => Self::Put,
            14 => Self::Lock,
            15 => Self::Join,
            100 => Self::Welcome,
            110 => Self::Ok,
            111 => Self::Refused,
            _ => return None,
        })
    }
}

fn malformed() -> Error {
    Error::new(Stage::Config, "the agent's message is malformed").with_fix(FIX)
}

/// Writes `frame`: the magic, the version, the code and the body's length, then the body.
pub fn write_frame(out: &mut dyn Write, frame: &Frame) -> Result<()> {
    let body = frame.body.expose();
    let len = u32::try_from(body.len()).map_err(|_| {
        Error::new(Stage::Config, "a message for the agent is too large").with_fix(FIX)
    })?;
    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(&MAGIC);
    header.extend_from_slice(&PROTOCOL.to_be_bytes());
    header.extend_from_slice(&(frame.code as u16).to_be_bytes());
    header.extend_from_slice(&len.to_be_bytes());
    let sent = out
        .write_all(&header)
        .and_then(|()| out.write_all(body))
        .and_then(|()| out.flush());
    sent.map_err(|e| {
        Error::new(Stage::Config, format!("cannot send to the agent: {e}")).with_fix(FIX)
    })
}

/// Reads one frame. A body over `limit` is refused before any of it is read or allocated.
pub fn read_frame(input: &mut dyn Read, limit: usize) -> Result<Frame> {
    let mut header = [0_u8; HEADER_LEN];
    read_all(input, &mut header)?;
    let [m0, m1, m2, m3, v0, v1, c0, c1, l0, l1, l2, l3] = header;
    if [m0, m1, m2, m3] != MAGIC {
        return Err(malformed());
    }
    let version = u16::from_be_bytes([v0, v1]);
    if version != PROTOCOL {
        return Err(Error::new(
            Stage::Config,
            format!("the agent speaks protocol {version}; this droidless speaks {PROTOCOL}"),
        )
        .with_fix(FIX));
    }
    let code = Code::from_wire(u16::from_be_bytes([c0, c1])).ok_or_else(malformed)?;
    let len = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).map_err(|_| malformed())?;
    if len > limit {
        return Err(malformed());
    }
    let mut body = Zeroizing::new(vec![0_u8; len]);
    read_all(input, &mut body)?;
    Ok(Frame {
        code,
        body: Secret::new(std::mem::take(&mut *body)),
    })
}

/// Fills `buf`; a short read is a malformed message.
fn read_all(input: &mut dyn Read, buf: &mut [u8]) -> Result<()> {
    input.read_exact(buf).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => malformed(),
        _ => Error::new(Stage::Config, format!("cannot read from the agent: {e}")).with_fix(FIX),
    })
}

/// The body of the `Hello` that opens a lease: the agent ends when that connection closes.
pub const LEASE_HELLO: &[u8] = b"lease";

// The bodies. Each field is a byte string (a u32 length, then the bytes) or a big-endian integer,
// in the order of the matching `AgentState` function's parameters. Times and durations are whole
// seconds; an absent duration or deadline is a 0 byte, a present one a 1 byte and its value. A
// body that carries a key is built in a buffer reserved whole up front, so it never grows and
// leaves no copy behind, and wiped on drop.

/// A `Put`: the store, the key, then the hold (duration, idle, the time the passphrase was typed).
pub fn encode_put(store_id: &str, key: &Secret, hold: Hold) -> Result<Secret> {
    let mut body = Body::with_capacity(
        field_len(store_id.as_bytes()) + field_len(key.expose()) + U64 + OPTION + U64,
    );
    body.bytes(store_id.as_bytes())?;
    body.bytes(key.expose())?;
    body.u64(hold.duration.as_secs());
    body.option(hold.idle.map(|idle| idle.as_secs()));
    body.u64(seconds_since_epoch(hold.typed_at));
    Ok(body.finish())
}

pub fn decode_put(body: &Secret) -> Result<(String, Secret, Hold)> {
    let mut fields = Fields::new(body);
    let store_id = fields.text()?;
    let key = fields.secret()?;
    let duration = Duration::from_secs(fields.u64()?);
    let idle = fields.option()?.map(Duration::from_secs);
    let typed_at = UNIX_EPOCH
        .checked_add(Duration::from_secs(fields.u64()?))
        .ok_or_else(malformed)?;
    fields.end()?;
    let hold = Hold {
        duration,
        idle,
        typed_at,
    };
    Ok((store_id, key, hold))
}

/// A `Get`: the store.
pub fn encode_get(store_id: &str) -> Result<Secret> {
    let mut body = Body::with_capacity(field_len(store_id.as_bytes()));
    body.bytes(store_id.as_bytes())?;
    Ok(body.finish())
}

pub fn decode_get(body: &Secret) -> Result<String> {
    let mut fields = Fields::new(body);
    let store_id = fields.text()?;
    fields.end()?;
    Ok(store_id)
}

/// A `Join`: the store, then the key the caller knows for it.
pub fn encode_join(store_id: &str, key: &Secret) -> Result<Secret> {
    let mut body = Body::with_capacity(field_len(store_id.as_bytes()) + field_len(key.expose()));
    body.bytes(store_id.as_bytes())?;
    body.bytes(key.expose())?;
    Ok(body.finish())
}

pub fn decode_join(body: &Secret) -> Result<(String, Secret)> {
    let mut fields = Fields::new(body);
    let store_id = fields.text()?;
    let key = fields.secret()?;
    fields.end()?;
    Ok((store_id, key))
}

/// The `Ok` to a `Get`: the key.
pub fn encode_key(key: &Secret) -> Result<Secret> {
    let mut body = Body::with_capacity(field_len(key.expose()));
    body.bytes(key.expose())?;
    Ok(body.finish())
}

pub fn decode_key(body: &Secret) -> Result<Secret> {
    let mut fields = Fields::new(body);
    let key = fields.secret()?;
    fields.end()?;
    Ok(key)
}

/// The `Ok` to a `Status` (every held unlock) and to a `Put` (the one it holds): a u32 count,
/// then for each the store, the end, the idle deadline and whether it is a lease. The place is
/// always the agent.
pub fn encode_held(held: &[Held]) -> Result<Secret> {
    let mut body = Body::with_capacity(0);
    body.u32(u32::try_from(held.len()).map_err(|_| too_large())?);
    for one in held {
        body.bytes(one.store_id.as_bytes())?;
        body.u64(one.until);
        body.option(one.idle_until);
        body.u8(u8::from(one.lease));
    }
    Ok(body.finish())
}

pub fn decode_held(body: &Secret) -> Result<Vec<Held>> {
    let mut fields = Fields::new(body);
    let count = fields.u32()?;
    // No capacity from the count: a false count runs out of bytes before it allocates much.
    let mut held = Vec::new();
    for _ in 0..count {
        let store_id = fields.text()?;
        let until = fields.u64()?;
        let idle_until = fields.option()?;
        let lease = fields.flag()?;
        held.push(Held {
            store_id,
            place: Place::Agent,
            until,
            idle_until,
            lease,
        });
    }
    fields.end()?;
    Ok(held)
}

/// The `Ok` to a `Lock`: how many unlocks it ended, as a u64.
#[must_use]
pub fn encode_count(count: usize) -> Secret {
    let mut body = Body::with_capacity(U64);
    body.u64(u64::try_from(count).unwrap_or(u64::MAX));
    body.finish()
}

pub fn decode_count(body: &Secret) -> Result<usize> {
    let mut fields = Fields::new(body);
    let count = usize::try_from(fields.u64()?).map_err(|_| malformed())?;
    fields.end()?;
    Ok(count)
}

/// The body of a `Refused`: why, as a u16; empty when the request itself made no sense.
#[must_use]
pub fn encode_refusal(refusal: Option<Refusal>) -> Secret {
    let Some(refusal) = refusal else {
        return Secret::new(Vec::new());
    };
    let code: u16 = match refusal {
        Refusal::NotGranted => 1,
        Refusal::NotHeld => 2,
        Refusal::Full => 3,
        Refusal::TooLarge => 4,
        Refusal::TooLong => 5,
    };
    Secret::new(code.to_be_bytes().to_vec())
}

/// Why the agent refused; `None` when it did not say, or said something this droidless does not
/// know.
#[must_use]
pub fn decode_refusal(body: &Secret) -> Option<Refusal> {
    match body.expose() {
        [0, 1] => Some(Refusal::NotGranted),
        [0, 2] => Some(Refusal::NotHeld),
        [0, 3] => Some(Refusal::Full),
        [0, 4] => Some(Refusal::TooLarge),
        [0, 5] => Some(Refusal::TooLong),
        _ => None,
    }
}

const U32: usize = 4;
const U64: usize = 8;
const OPTION: usize = 1 + U64;

fn field_len(bytes: &[u8]) -> usize {
    U32.saturating_add(bytes.len())
}

fn too_large() -> Error {
    Error::new(Stage::Config, "a message for the agent is too large").with_fix(FIX)
}

/// Seconds since the epoch; a time before it is the epoch.
fn seconds_since_epoch(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// A body being written, in a buffer that is wiped on drop.
struct Body(Zeroizing<Vec<u8>>);

impl Body {
    fn with_capacity(capacity: usize) -> Self {
        Self(Zeroizing::new(Vec::with_capacity(capacity)))
    }

    fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let len = u32::try_from(bytes.len()).map_err(|_| too_large())?;
        self.u32(len);
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    fn option(&mut self, value: Option<u64>) {
        self.u8(u8::from(value.is_some()));
        self.u64(value.unwrap_or(0));
    }

    fn finish(mut self) -> Secret {
        Secret::new(std::mem::take(&mut *self.0))
    }
}

/// A body being read, field by field; any shortfall or leftover is a malformed message.
struct Fields<'a> {
    rest: &'a [u8],
}

impl<'a> Fields<'a> {
    fn new(body: &'a Secret) -> Self {
        Self {
            rest: body.expose(),
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let (field, rest) = self.rest.split_at_checked(len).ok_or_else(malformed)?;
        self.rest = rest;
        Ok(field)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| malformed())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(u8::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    fn flag(&mut self) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed()),
        }
    }

    fn option(&mut self) -> Result<Option<u64>> {
        let present = self.flag()?;
        let value = self.u64()?;
        Ok(present.then_some(value))
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let len = usize::try_from(self.u32()?).map_err(|_| malformed())?;
        self.take(len)
    }

    fn text(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| malformed())
    }

    /// A field copied into an allocation of its own, exactly its size, wiped on drop.
    fn secret(&mut self) -> Result<Secret> {
        Ok(Secret::new(self.bytes()?.to_vec()))
    }

    fn end(self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(malformed())
        }
    }
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
