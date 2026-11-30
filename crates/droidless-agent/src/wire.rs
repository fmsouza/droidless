//! The frames the agent and its clients exchange.

use std::fmt;
use std::io::{self, Read, Write};

use droidless_core::{Error, Result, Secret, Stage};
use zeroize::Zeroizing;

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
    sent.map_err(|e| Error::new(Stage::Run, format!("cannot send to the agent: {e}")).with_fix(FIX))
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
        _ => Error::new(Stage::Run, format!("cannot read from the agent: {e}")).with_fix(FIX),
    })
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
