use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::thread::JoinHandle;

use droidless_core::{Dirs, Sleeper, SystemClock, ThreadSleeper};
use droidless_testkit::{FakeClock, SequenceRandom};
use droidless_vault::Hold;

use super::*;
use crate::state::GrantKey;
use crate::wire::{
    LEASE_HELLO, decode_count, decode_held, decode_key, decode_refusal, encode_get, encode_put,
    read_frame, write_frame,
};

const TICK: Duration = Duration::from_millis(20);
const HELLO_TIMEOUT: Duration = Duration::from_millis(100);
const HOUR: Duration = Duration::from_secs(3_600);

fn settings(lease: bool) -> AgentSettings {
    AgentSettings {
        maximum: 7 * 24 * HOUR,
        lock_on_sleep: true,
        lock_on_screen_lock: false,
        lease,
    }
}

fn hold(typed_at: SystemTime) -> Hold {
    Hold {
        duration: 8 * HOUR,
        idle: Some(2 * HOUR),
        typed_at,
    }
}

fn caller(leader: u64, same_user: bool) -> Caller {
    Caller {
        same_user,
        grant: GrantKey { leader, started: 1 },
    }
}

fn frame(code: Code, body: Secret) -> Frame {
    Frame { code, body }
}

fn empty(code: Code) -> Frame {
    frame(code, Secret::new(Vec::new()))
}

fn key() -> Secret {
    Secret::new(b"the data key".to_vec())
}

fn put(store_id: &str, now: SystemTime) -> Frame {
    frame(Code::Put, encode_put(store_id, &key(), hold(now)).unwrap())
}

fn get(store_id: &str) -> Frame {
    frame(Code::Get, encode_get(store_id).unwrap())
}

/// An agent serving on a thread, its socket in a directory under `/tmp` (the macOS `TMPDIR` is
/// long enough to crowd a socket path).
struct Running {
    handle: JoinHandle<Result<()>>,
    endpoint: Endpoint,
    _runtime: tempfile::TempDir,
}

fn runtime() -> (tempfile::TempDir, Dirs) {
    let runtime = tempfile::Builder::new()
        .prefix("dl-")
        .tempdir_in("/tmp")
        .unwrap();
    let dirs = Dirs {
        config: runtime.path().join("config"),
        data: runtime.path().join("data"),
        state: runtime.path().join("state"),
        runtime: Some(runtime.path().to_path_buf()),
    };
    (runtime, dirs)
}

fn serve_on_a_thread(endpoint: &Endpoint, clock: Arc<dyn Clock>) -> JoinHandle<Result<()>> {
    let endpoint = endpoint.clone();
    std::thread::spawn(move || {
        serve_with(
            &endpoint,
            settings(endpoint.lease),
            &*clock,
            &ThreadSleeper,
            TICK,
            HELLO_TIMEOUT,
            droidless_sys::user_id(),
        )
    })
}

fn start_with(lease: bool, clock: Arc<dyn Clock>) -> Running {
    let (runtime, dirs) = runtime();
    let endpoint = if lease {
        Endpoint::lease(&dirs, droidless_sys::user_id(), &SequenceRandom::new()).unwrap()
    } else {
        Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap()
    };
    let handle = serve_on_a_thread(&endpoint, clock);
    Running {
        handle,
        endpoint,
        _runtime: runtime,
    }
}

fn start(lease: bool) -> Running {
    start_with(lease, Arc::new(SystemClock))
}

/// Connects once the agent answers, with a read timeout so a test cannot hang.
fn connect(endpoint: &Endpoint) -> UnixStream {
    for _ in 0..200 {
        if let Ok(stream) = UnixStream::connect(&endpoint.path) {
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            return stream;
        }
        ThreadSleeper.sleep(Duration::from_millis(10));
    }
    panic!("the agent never answered at {}", endpoint.path.display());
}

fn ask(stream: &mut UnixStream, request: &Frame) -> Result<Frame> {
    write_frame(stream, request)?;
    read_frame(stream, 1 << 20)
}

fn greeted(endpoint: &Endpoint, hello: &[u8]) -> UnixStream {
    let mut stream = connect(endpoint);
    let welcome = ask(
        &mut stream,
        &frame(Code::Hello, Secret::new(hello.to_vec())),
    )
    .unwrap();
    assert_eq!(welcome.code, Code::Welcome);
    stream
}

/// Whether the thread ended within `limit` of `Clock::monotonic`.
fn ends_within(handle: &JoinHandle<Result<()>>, limit: Duration) -> bool {
    let clock = SystemClock;
    let start = clock.monotonic();
    while clock.monotonic() - start < limit {
        if handle.is_finished() {
            return true;
        }
        ThreadSleeper.sleep(Duration::from_millis(5));
    }
    handle.is_finished()
}

/// Ends an agent that holds nothing: a `Lock` leaves nothing held.
fn stop(running: Running) {
    let mut stream = greeted(&running.endpoint, b"");
    let _ = ask(&mut stream, &empty(Code::Lock));
    assert!(ends_within(&running.handle, Duration::from_secs(2)));
    running.handle.join().unwrap().unwrap();
}

#[test]
fn authorize_refuses_a_get_when_the_caller_is_another_terminal() {
    // Arrange
    let now = SystemClock.now();
    let mut state = AgentState::new(settings(false), now, Duration::ZERO);
    let put = authorize(&mut state, caller(10, true), &put("store-1", now), now);
    // Act
    let other = authorize(&mut state, caller(11, true), &get("store-1"), now);
    let same = authorize(&mut state, caller(10, true), &get("store-1"), now);
    // Assert
    assert_eq!(put.code, Code::Ok);
    assert_eq!(other.code, Code::Refused);
    assert_eq!(decode_refusal(&other.body), Some(Refusal::NotGranted));
    assert_eq!(same.code, Code::Ok);
    assert_eq!(decode_key(&same.body).unwrap().expose(), key().expose());
}

#[test]
fn authorize_answers_status_and_lock_when_only_the_user_matches() {
    // Arrange
    let now = SystemClock.now();
    let mut state = AgentState::new(settings(false), now, Duration::ZERO);
    authorize(&mut state, caller(10, true), &put("store-1", now), now);
    let another_terminal = caller(11, true);
    let another_user = caller(10, false);
    // Act
    let stranger_status = authorize(&mut state, another_user, &empty(Code::Status), now);
    let stranger_lock = authorize(&mut state, another_user, &empty(Code::Lock), now);
    let status = authorize(&mut state, another_terminal, &empty(Code::Status), now);
    let lock = authorize(&mut state, another_terminal, &empty(Code::Lock), now);
    // Assert
    assert_eq!(stranger_status.code, Code::Refused);
    assert_eq!(stranger_lock.code, Code::Refused);
    assert_eq!(status.code, Code::Ok);
    let held = decode_held(&status.body).unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held.first().unwrap().store_id, "store-1");
    assert_eq!(lock.code, Code::Ok);
    assert_eq!(decode_count(&lock.body).unwrap(), 1);
    assert!(state.held().is_empty());
}

#[test]
fn authorize_refuses_without_an_answer_body_when_the_request_is_malformed_or_not_a_request() {
    // Arrange
    let now = SystemClock.now();
    let mut state = AgentState::new(settings(false), now, Duration::ZERO);
    let requests = [
        frame(Code::Put, Secret::new(vec![0, 0, 0, 9])),
        empty(Code::Welcome),
        empty(Code::Hello),
    ];
    // Act
    let answers: Vec<_> = requests
        .iter()
        .map(|request| authorize(&mut state, caller(10, true), request, now))
        .collect();
    // Assert
    for answer in answers {
        assert_eq!(answer.code, Code::Refused);
        assert_eq!(decode_refusal(&answer.body), None);
    }
    assert!(state.held().is_empty());
}

#[test]
fn serve_gives_the_key_back_when_the_terminal_that_put_it_asks() {
    // Arrange
    let running = start(false);
    let mut stream = greeted(&running.endpoint, b"");
    let now = SystemClock.now();
    // Act
    let put = ask(&mut stream, &put("store-1", now)).unwrap();
    let got = ask(&mut stream, &get("store-1")).unwrap();
    // Assert
    assert_eq!(put.code, Code::Ok);
    assert_eq!(decode_held(&put.body).unwrap().len(), 1);
    assert_eq!(got.code, Code::Ok);
    assert_eq!(decode_key(&got.body).unwrap().expose(), key().expose());
    stop(running);
}

#[test]
fn serve_returns_at_once_when_the_last_key_is_locked_away() {
    // Arrange
    let running = start(false);
    let mut stream = greeted(&running.endpoint, b"");
    ask(&mut stream, &put("store-1", SystemClock.now())).unwrap();
    // Act
    let locked = ask(&mut stream, &empty(Code::Lock)).unwrap();
    let ended = ends_within(&running.handle, Duration::from_secs(1));
    // Assert
    assert_eq!(locked.code, Code::Ok);
    assert_eq!(decode_count(&locked.body).unwrap(), 1);
    assert!(ended, "serve did not return within 1 s");
    running.handle.join().unwrap().unwrap();
    assert!(!droidless_core::fs::exists(&running.endpoint.path));
}

#[test]
fn serve_keeps_running_when_nothing_was_put_yet() {
    // Arrange
    let running = start(false);
    let mut stream = greeted(&running.endpoint, b"");
    // Act
    ThreadSleeper.sleep(TICK * 10);
    let status = ask(&mut stream, &empty(Code::Status)).unwrap();
    // Assert
    assert!(!running.handle.is_finished());
    assert_eq!(status.code, Code::Ok);
    assert!(decode_held(&status.body).unwrap().is_empty());
    drop(stream);
    stop(running);
}

#[test]
fn serve_ends_when_the_lease_connection_closes() {
    // Arrange
    let running = start(true);
    let lease = greeted(&running.endpoint, LEASE_HELLO);
    let mut other = greeted(&running.endpoint, b"");
    ask(&mut other, &put("store-1", SystemClock.now())).unwrap();
    // Act
    drop(lease);
    let ended = ends_within(&running.handle, Duration::from_secs(1));
    // Assert
    assert!(ended, "serve did not return within 1 s");
    running.handle.join().unwrap().unwrap();
}

#[test]
fn serve_keeps_a_lease_agent_when_a_connection_other_than_the_lease_closes() {
    // Arrange
    let running = start(true);
    let lease = greeted(&running.endpoint, LEASE_HELLO);
    let mut other = greeted(&running.endpoint, b"");
    ask(&mut other, &put("store-1", SystemClock.now())).unwrap();
    // Act
    drop(other);
    ThreadSleeper.sleep(TICK * 5);
    // Assert
    assert!(!running.handle.is_finished());
    drop(lease);
    assert!(ends_within(&running.handle, Duration::from_secs(1)));
    running.handle.join().unwrap().unwrap();
}

#[test]
fn a_connection_is_dropped_when_it_sends_no_hello_in_time() {
    // Arrange
    let running = start(false);
    let mut silent = connect(&running.endpoint);
    let mut byte = [0_u8; 1];
    // Act
    let read = silent.read(&mut byte);
    // Assert
    assert_eq!(read.unwrap(), 0, "the agent closed the connection");
    stop(running);
}

#[test]
fn a_connection_is_closed_with_no_answer_when_it_does_not_start_with_hello() {
    // Arrange
    let running = start(false);
    let mut stream = connect(&running.endpoint);
    write_frame(&mut stream, &empty(Code::Status)).unwrap();
    let mut byte = [0_u8; 1];
    // Act
    let read = stream.read(&mut byte);
    // Assert
    assert_eq!(read.unwrap(), 0);
    stop(running);
}

#[test]
fn serve_refuses_a_get_when_the_wall_clock_jumped_as_it_does_after_a_sleep() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemClock.now()));
    let running = start_with(false, clock.clone());
    let mut stream = greeted(&running.endpoint, b"");
    ask(&mut stream, &put("store-1", clock.now())).unwrap();
    clock.set_wall(clock.now() + Duration::from_secs(600));
    // Act
    let answer = ask(&mut stream, &get("store-1"));
    // Assert
    // The ticker may lock first and end the agent, which closes the connection; either way the
    // key is not given.
    assert!(answer.is_err() || answer.unwrap().code == Code::Refused);
    assert!(ends_within(&running.handle, Duration::from_secs(1)));
    running.handle.join().unwrap().unwrap();
}

#[test]
fn serve_replaces_a_stale_socket_when_nothing_answers_on_it() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap();
    drop(UnixListener::bind(&endpoint.path).unwrap());
    // Act
    let handle = serve_on_a_thread(&endpoint, Arc::new(SystemClock));
    let mut stream = greeted(&endpoint, b"");
    let status = ask(&mut stream, &empty(Code::Status)).unwrap();
    // Assert
    assert_eq!(status.code, Code::Ok);
    stop(Running {
        handle,
        endpoint,
        _runtime,
    });
}

#[test]
fn serve_is_a_config_error_when_another_agent_answers_at_the_endpoint() {
    // Arrange
    let running = start(false);
    drop(greeted(&running.endpoint, b""));
    // Act
    let second = serve_on_a_thread(&running.endpoint, Arc::new(SystemClock))
        .join()
        .unwrap();
    // Assert
    let err = second.unwrap_err();
    assert_eq!(err.stage(), Stage::Config);
    assert!(err.to_string().contains("already answers"), "{err}");
    stop(running);
}
