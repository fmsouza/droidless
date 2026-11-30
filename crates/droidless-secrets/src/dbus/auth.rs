//! The authentication that opens a connection: EXTERNAL, as the user the process runs as.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use droidless_core::{Error, Result, Stage};

use super::failed;

const NOT_A_BUS: &str = "check that DBUS_SESSION_BUS_ADDRESS names a D-Bus session bus";

/// The longest line the peer may answer with.
const MAX_LINE: usize = 512;

/// A NUL byte, `AUTH EXTERNAL` with the user ID, then `BEGIN` once the peer says `OK`.
pub(super) fn authenticate(stream: &mut UnixStream, user_id: u32, timeout: Duration) -> Result<()> {
    let hex: String = user_id
        .to_string()
        .bytes()
        .map(|digit| format!("{digit:02x}"))
        .collect();
    send(
        stream,
        format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes(),
        timeout,
    )?;
    let answer = read_line(stream, timeout)?;
    if answer.starts_with("REJECTED") {
        return Err(Error::new(
            Stage::Config,
            format!("the D-Bus session bus refused droidless's credentials ({answer})"),
        )
        .with_fix("run droidless as the user who owns the desktop session"));
    }
    if answer != "OK" && !answer.starts_with("OK ") {
        return Err(Error::new(
            Stage::Config,
            format!(
                "the D-Bus session bus gave an unexpected answer to the authentication ({answer})"
            ),
        )
        .with_fix(NOT_A_BUS));
    }
    send(stream, b"BEGIN\r\n", timeout)
}

fn send(stream: &mut UnixStream, line: &[u8], timeout: Duration) -> Result<()> {
    stream
        .write_all(line)
        .map_err(|error| failed(&error, timeout))
}

/// One line from the peer, without its `\r\n`, read a byte at a time so that nothing after it is
/// taken off the socket. Only printable ASCII is kept, as the line is shown in errors.
fn read_line(stream: &mut UnixStream, timeout: Duration) -> Result<String> {
    let mut line = Vec::new();
    while !line.ends_with(b"\r\n") {
        if line.len() >= MAX_LINE {
            return Err(Error::new(
                Stage::Config,
                "the D-Bus session bus answered the authentication with a line too long",
            )
            .with_fix(NOT_A_BUS));
        }
        let mut byte = [0];
        stream
            .read_exact(&mut byte)
            .map_err(|error| failed(&error, timeout))?;
        line.extend_from_slice(&byte);
    }
    line.truncate(line.len().saturating_sub(2));
    Ok(line
        .into_iter()
        .filter(|byte| byte.is_ascii_graphic() || *byte == b' ')
        .map(char::from)
        .collect())
}
