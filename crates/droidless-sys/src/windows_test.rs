use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_INVALID_HANDLE, GetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};

use super::pipe::{PipeListener, PipeStream, Process, logon_id, same_user, user_sid};
use super::stop_inheriting_standard_handles;

/// How long any wait in these tests may take: a regression fails the test instead of hanging CI.
const PATIENCE: Duration = Duration::from_secs(5);

/// A pipe name no other test, and no agent, uses.
fn unique_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::SeqCst);
    format!(
        r"\\.\pipe\droidless-sys-test-{}-{}",
        std::process::id(),
        next
    )
}

/// Both ends of one connection, on this thread: the client connects to the instance that `bind`
/// created, so `accept` finds it connected and does not wait. Every wait is bounded.
fn connected(listener: &PipeListener, name: &str) -> (PipeStream, PipeStream) {
    let client = PipeStream::connect(name).unwrap();
    let server = listener.accept().unwrap();
    for end in [&client, &server] {
        end.set_read_timeout(Some(PATIENCE)).unwrap();
        end.set_write_timeout(Some(PATIENCE)).unwrap();
    }
    (client, server)
}

#[test]
fn pipe_round_trips_a_frame_and_names_its_client_when_connected() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (mut client, mut server) = connected(&listener, &name);
    // Act
    client.write_all(b"frame").unwrap();
    let mut frame = [0_u8; 5];
    server.read_exact(&mut frame).unwrap();
    server.write_all(&frame).unwrap();
    let mut echo = [0_u8; 5];
    client.read_exact(&mut echo).unwrap();
    let client_process = server.client_process().unwrap();
    let server_process = client.server_process().unwrap();
    // Assert
    assert_eq!(&echo, b"frame");
    assert_eq!(client_process, std::process::id());
    assert_eq!(server_process, std::process::id());
    assert!(same_user(client_process).unwrap());
    assert_eq!(
        logon_id(client_process).unwrap(),
        logon_id(server_process).unwrap()
    );
}

#[test]
fn user_sid_is_a_string_sid_when_read_from_this_process() {
    // Arrange / Act
    let sid = user_sid().unwrap();
    // Assert
    assert!(sid.starts_with("S-1-"), "{sid}");
}

#[test]
fn a_second_bind_is_refused_when_the_first_instance_exists() {
    // Arrange
    let name = unique_name();
    let _first = PipeListener::bind(&name).unwrap();
    // Act
    let second = PipeListener::bind(&name);
    // Assert
    let error = second.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied, "{error}");
}

#[test]
fn read_fails_timed_out_when_nothing_arrives_in_time() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (mut client, _server) = connected(&listener, &name);
    client
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let mut buffer = [0_u8; 1];
    // Act
    let error = client.read(&mut buffer).unwrap_err();
    // Assert
    assert_eq!(error.kind(), ErrorKind::TimedOut, "{error}");
}

#[test]
fn read_still_takes_what_arrives_when_an_earlier_read_timed_out() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (mut client, mut server) = connected(&listener, &name);
    client
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let mut buffer = [0_u8; 3];
    let _ = client.read(&mut buffer);
    server.write_all(b"abc").unwrap();
    client.set_read_timeout(Some(PATIENCE)).unwrap();
    // Act
    client.read_exact(&mut buffer).unwrap();
    // Assert
    assert_eq!(&buffer, b"abc");
}

#[test]
fn read_ends_when_the_other_end_closes() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (mut client, mut server) = connected(&listener, &name);
    server.write_all(b"last").unwrap();
    drop(server);
    let mut read = Vec::new();
    // Act
    client.read_to_end(&mut read).unwrap();
    // Assert
    assert_eq!(read, b"last");
}

#[test]
fn write_is_refused_when_an_earlier_write_timed_out() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (mut client, _server) = connected(&listener, &name);
    client
        .set_write_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    // More than the pipe's buffers hold, and the server never reads.
    let large = vec![7_u8; 1024 * 1024];
    // Act
    let first = client.write(&large);
    let second = client.write(b"x");
    // Assert
    assert_eq!(first.unwrap_err().kind(), ErrorKind::TimedOut);
    assert_eq!(second.unwrap_err().kind(), ErrorKind::BrokenPipe);
}

#[test]
fn accept_fails_interrupted_when_the_listener_was_woken() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    // Act
    listener.wake();
    let accepted = listener.accept().map(drop);
    // Assert
    assert_eq!(accepted.unwrap_err().kind(), ErrorKind::Interrupted);
}

#[test]
fn connect_is_file_not_found_when_no_pipe_has_the_name() {
    // Arrange
    let name = unique_name();
    // Act
    let error = PipeStream::connect(&name).unwrap_err();
    // Assert
    assert_eq!(error.raw_os_error(), Some(2), "{error}");
}

#[test]
fn a_second_client_connects_when_the_first_is_still_connected() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let (_first, _first_served) = connected(&listener, &name);
    // Act
    // The first accept made the next instance before it returned, so this does not wait.
    let second = PipeStream::connect(&name);
    let served = listener.accept();
    // Assert
    assert!(second.is_ok(), "{second:?}");
    assert!(served.is_ok(), "{served:?}");
}

#[test]
fn same_user_fails_when_the_process_cannot_be_opened() {
    // Arrange
    // PID 0 is the idle process: OpenProcess refuses it (ERROR_INVALID_PARAMETER).
    let pid = 0;
    // Act
    let answer = same_user(pid);
    // Assert
    assert!(answer.is_err(), "{answer:?}");
}

#[test]
fn process_is_running_and_this_user_when_it_is_this_process() {
    // Arrange
    let pid = std::process::id();
    // Act
    let process = Process::open(pid).unwrap();
    // Assert
    assert!(process.running().unwrap());
    assert!(process.same_user().unwrap());
    assert_eq!(process.logon_id().unwrap(), logon_id(pid).unwrap());
}

#[test]
fn standard_output_is_not_inherited_when_inheriting_was_stopped() {
    // Arrange
    // SAFETY: GetStdHandle takes a constant and touches no memory.
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    // Act
    let stopped = stop_inheriting_standard_handles();
    // Assert
    assert!(stopped.is_ok(), "{stopped:?}");
    if output.is_null() || output == INVALID_HANDLE_VALUE {
        return;
    }
    let mut flags: u32 = 0;
    // SAFETY: `output` is this process's standard output; `flags` is valid to write.
    if unsafe { GetHandleInformation(output, &raw mut flags) } == 0 {
        let error = std::io::Error::last_os_error();
        // A console pseudo-handle has no handle flags.
        assert_eq!(
            error.raw_os_error(),
            Some(ERROR_INVALID_HANDLE.cast_signed()),
            "{error}"
        );
        return;
    }
    assert_eq!(flags & HANDLE_FLAG_INHERIT, 0);
}
