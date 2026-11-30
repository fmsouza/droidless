use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use super::pipe::{PipeListener, PipeStream, logon_id, same_user, user_sid};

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

#[test]
fn pipe_round_trips_a_frame_and_names_its_client_when_connected() {
    // Arrange
    let name = unique_name();
    let listener = PipeListener::bind(&name).unwrap();
    let server = thread::spawn(move || {
        let mut stream = listener.accept().unwrap();
        let mut frame = [0_u8; 5];
        stream.read_exact(&mut frame).unwrap();
        stream.write_all(&frame).unwrap();
        let client = stream.client_process().unwrap();
        // Hold the connection until the client has read the echo.
        let mut end = [0_u8; 1];
        let _ = stream.read(&mut end);
        client
    });
    let mut client = PipeStream::connect(&name).unwrap();
    // Act
    client.write_all(b"frame").unwrap();
    let mut echo = [0_u8; 5];
    client.read_exact(&mut echo).unwrap();
    let server_process = client.server_process().unwrap();
    drop(client);
    let client_process = server.join().unwrap();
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
    let server = thread::spawn(move || listener.accept().unwrap());
    let mut client = PipeStream::connect(&name).unwrap();
    let _server_end = server.join().unwrap();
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
    let server = thread::spawn(move || listener.accept().unwrap());
    let mut client = PipeStream::connect(&name).unwrap();
    let mut server_end = server.join().unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let mut buffer = [0_u8; 3];
    let _ = client.read(&mut buffer);
    server_end.write_all(b"abc").unwrap();
    client.set_read_timeout(None).unwrap();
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
    let server = thread::spawn(move || listener.accept().unwrap());
    let mut client = PipeStream::connect(&name).unwrap();
    let mut server_end = server.join().unwrap();
    server_end.write_all(b"last").unwrap();
    drop(server_end);
    let mut read = Vec::new();
    // Act
    client.read_to_end(&mut read).unwrap();
    // Assert
    assert_eq!(read, b"last");
}

#[test]
fn accept_fails_interrupted_when_the_listener_is_woken() {
    // Arrange
    let name = unique_name();
    let listener = std::sync::Arc::new(PipeListener::bind(&name).unwrap());
    let waiting = std::sync::Arc::clone(&listener);
    let accepting = thread::spawn(move || waiting.accept().map(drop));
    // Act
    listener.wake();
    let accepted = accepting.join().unwrap();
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
    let server = thread::spawn(move || {
        let first = listener.accept().unwrap();
        let second = listener.accept().unwrap();
        (first, second)
    });
    // Act
    let first = PipeStream::connect(&name);
    let second = PipeStream::connect(&name);
    let served = server.join();
    // Assert
    assert!(first.is_ok(), "{first:?}");
    assert!(second.is_ok(), "{second:?}");
    assert!(served.is_ok());
}

#[test]
fn same_user_is_false_when_the_process_is_absent() {
    // Arrange
    // PID 0 is the idle process: never this user's, and OpenProcess refuses it.
    let pid = 0;
    // Act
    let answer = same_user(pid);
    // Assert
    assert!(!answer.unwrap_or(false));
}
