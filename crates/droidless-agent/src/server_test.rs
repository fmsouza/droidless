use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use droidless_core::{Dirs, Sleeper, SystemClock, ThreadSleeper};
use droidless_testkit::{FakeClock, SequenceRandom};
use droidless_vault::Hold;

use super::*;
use crate::state::GrantKey;
use crate::stream::{Listener, Stream};
use crate::wire::{
    LEASE_HELLO, decode_count, decode_held, decode_key, decode_refusal, encode_get, encode_put,
    read_frame, write_frame,
};

const TICK: Duration = Duration::from_millis(20);
const TIMEOUTS: Timeouts = Timeouts {
    hello: Duration::from_millis(100),
    idle: Duration::from_secs(1),
    write: Duration::from_millis(200),
};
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

/// A caller in this test's own terminal, one the agent finds alive when it prunes.
fn caller_here() -> Caller {
    let (ours, _theirs) = UnixStream::pair().unwrap();
    let (leader, started) = droidless_sys::unix::peer(&ours)
        .unwrap()
        .terminal()
        .unwrap();
    Caller {
        same_user: true,
        grant: GrantKey { leader, started },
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
        cache: runtime.path().join("cache"),
        runtime: Some(runtime.path().to_path_buf()),
    };
    (runtime, dirs)
}

fn serve_on_a_thread(
    endpoint: &Endpoint,
    clock: Arc<dyn Clock>,
    tick: Duration,
) -> JoinHandle<Result<()>> {
    serve_timed(endpoint, clock, tick, TIMEOUTS)
}

fn serve_timed(
    endpoint: &Endpoint,
    clock: Arc<dyn Clock>,
    tick: Duration,
    timeouts: Timeouts,
) -> JoinHandle<Result<()>> {
    let endpoint = endpoint.clone();
    std::thread::spawn(move || {
        serve_with(
            &endpoint,
            settings(endpoint.lease),
            &*clock,
            &ThreadSleeper,
            tick,
            timeouts,
            droidless_sys::user_id(),
        )
    })
}

fn start_with(lease: bool, clock: Arc<dyn Clock>, tick: Duration) -> Running {
    start_timed(lease, clock, tick, TIMEOUTS)
}

fn start_timed(lease: bool, clock: Arc<dyn Clock>, tick: Duration, timeouts: Timeouts) -> Running {
    let (runtime, dirs) = runtime();
    let endpoint = if lease {
        Endpoint::lease(&dirs, droidless_sys::user_id(), &SequenceRandom::new()).unwrap()
    } else {
        Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap()
    };
    let handle = serve_timed(&endpoint, clock, tick, timeouts);
    Running {
        handle,
        endpoint,
        _runtime: runtime,
    }
}

fn start(lease: bool) -> Running {
    start_with(lease, Arc::new(SystemClock), TICK)
}

/// Connects once the agent answers, with a read timeout so a test cannot hang.
fn connect(endpoint: &Endpoint) -> UnixStream {
    for _ in 0..200 {
        if let Ok(stream) = UnixStream::connect(&endpoint.path) {
            // macOS refuses the option, as `InvalidInput`, on a socket whose peer has already
            // closed it: as the agent does at once to a connection over its limit. Such a read
            // ends at once, so it needs no timeout.
            if let Err(e) = stream.set_read_timeout(Some(Duration::from_secs(5))) {
                assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{e}");
            }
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

/// A connection the agent greets once it has a free slot: tried again until it does, or until
/// `limit` of `Clock::monotonic` has passed, waiting on the agent and not on a fixed sleep.
fn greeted_when_free(endpoint: &Endpoint, limit: Duration) -> UnixStream {
    let clock = SystemClock;
    let start = clock.monotonic();
    loop {
        let mut stream = connect(endpoint);
        let welcome = ask(&mut stream, &frame(Code::Hello, Secret::new(Vec::new())));
        if welcome.is_ok_and(|welcome| welcome.code == Code::Welcome) {
            return stream;
        }
        assert!(
            clock.monotonic() - start < limit,
            "the agent never freed a slot"
        );
        ThreadSleeper.sleep(Duration::from_millis(5));
    }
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
    assert!(
        state
            .held(GrantKey {
                leader: 10,
                started: 1
            })
            .is_empty()
    );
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
    assert!(
        state
            .held(GrantKey {
                leader: 10,
                started: 1
            })
            .is_empty()
    );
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
    // A tick far longer than the test: only the tick before each request can see the jump.
    let clock = Arc::new(FakeClock::at(SystemClock.now()));
    let running = start_with(false, clock.clone(), Duration::from_secs(60));
    let mut stream = greeted(&running.endpoint, b"");
    ask(&mut stream, &put("store-1", clock.now())).unwrap();
    clock.set_wall(clock.now() + Duration::from_secs(600));
    // Act
    let answer = ask(&mut stream, &get("store-1")).unwrap();
    // Assert
    assert_eq!(answer.code, Code::Refused);
    assert_eq!(decode_refusal(&answer.body), Some(Refusal::NotGranted));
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
    let handle = serve_on_a_thread(&endpoint, Arc::new(SystemClock), TICK);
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
    let second = serve_on_a_thread(&running.endpoint, Arc::new(SystemClock), TICK)
        .join()
        .unwrap();
    // Assert
    let err = second.unwrap_err();
    assert_eq!(err.stage(), Stage::Config);
    assert!(err.to_string().contains("already answers"), "{err}");
    stop(running);
}

/// A connection driven by the test: scripted bytes in, captured bytes out, a set caller.
#[derive(Debug)]
struct FakeStream {
    input: io::Cursor<Vec<u8>>,
    output: Arc<Mutex<Vec<u8>>>,
    caller: Caller,
    there: bool,
}

impl Read for FakeStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for FakeStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream for FakeStream {
    fn caller(&self) -> Result<Caller> {
        Ok(self.caller)
    }

    fn still_there(&self) -> Result<bool> {
        Ok(self.there)
    }

    fn set_read_timeout(&self, _: Duration) -> io::Result<()> {
        Ok(())
    }

    fn set_write_timeout(&self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct FakeListener;

impl Listener for FakeListener {
    fn accept(&self) -> Result<Box<dyn Stream>> {
        Err(droidless_core::Error::new(Stage::Run, "no connection").with_fix("none"))
    }

    fn wake(&self) {}
}

fn fake_agent<'a>(listener: &'a FakeListener, clock: &'a SystemClock) -> Agent<'a> {
    Agent::new(settings(false), false, listener, clock, TICK, TIMEOUTS)
}

/// Runs one connection that sends `requests` and then closes; what the agent wrote back.
fn converse_with(caller: Caller, there: bool, requests: &[Frame]) -> Vec<u8> {
    let mut input = Vec::new();
    for request in requests {
        write_frame(&mut input, request).unwrap();
    }
    let output = Arc::new(Mutex::new(Vec::new()));
    let stream = FakeStream {
        input: io::Cursor::new(input),
        output: output.clone(),
        caller,
        there,
    };
    fake_agent(&FakeListener, &SystemClock).converse(Box::new(stream));
    output.lock().unwrap().clone()
}

fn frames_in(mut bytes: &[u8]) -> Vec<Code> {
    let mut codes = Vec::new();
    while let Ok(frame) = read_frame(&mut bytes, 1 << 20) {
        codes.push(frame.code);
    }
    codes
}

fn hello() -> Frame {
    empty(Code::Hello)
}

/// A key as large as the agent takes, so a few answers fill the socket's buffers.
fn large_key() -> Secret {
    Secret::new(vec![7; 120 * 1024])
}

fn put_large(stream: &mut UnixStream) {
    let body = encode_put("store-1", &large_key(), hold(SystemClock.now())).unwrap();
    let answer = ask(stream, &frame(Code::Put, body)).unwrap();
    assert_eq!(answer.code, Code::Ok);
}

/// Whether the agent closed the connection: the rest of what it sent, then the end (or, on Linux,
/// a reset when the agent left requests unread). How many bytes came before it.
fn read_to_close(stream: &mut UnixStream) -> (bool, usize) {
    let mut received = 0;
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return (true, received),
            Ok(n) => received += n,
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => return (true, received),
            Err(_) => return (false, received),
        }
    }
}

#[test]
fn a_connection_gets_no_answer_when_the_caller_is_another_user() {
    // Arrange
    let stranger = caller(10, false);
    // Act
    let written = converse_with(stranger, true, &[hello(), empty(Code::Status)]);
    // Assert
    assert!(written.is_empty(), "wrote {} bytes", written.len());
}

#[test]
fn serve_writes_no_key_when_the_caller_is_gone() {
    // Arrange
    let now = SystemClock.now();
    let requests = [hello(), put("store-1", now), get("store-1")];
    // Act
    let written = converse_with(caller_here(), false, &requests);
    // Assert
    assert_eq!(frames_in(&written), [Code::Welcome, Code::Ok]);
    assert!(
        !written
            .windows(key().expose().len())
            .any(|w| w == key().expose())
    );
}

#[test]
fn answer_refuses_a_get_and_a_put_when_the_agent_has_stopped() {
    // Arrange
    let agent = fake_agent(&FakeListener, &SystemClock);
    let terminal = caller(10, true);
    let now = SystemClock.now();
    agent.answer(terminal, &put("store-1", now)).unwrap();
    // Act
    agent.stop();
    let held_after_stop = agent.state.lock().unwrap().held(terminal.grant).len();
    let got = agent.answer(terminal, &get("store-1")).unwrap();
    let put_again = agent.answer(terminal, &put("store-1", now)).unwrap();
    // Assert
    assert_eq!(held_after_stop, 0, "the stop wipes every key at once");
    assert_eq!(got.code, Code::Refused);
    assert_eq!(put_again.code, Code::Refused);
    assert!(agent.state.lock().unwrap().held(terminal.grant).is_empty());
}

#[test]
fn serve_returns_after_a_lock_when_another_connection_never_reads_its_answers() {
    // Arrange
    let running = start(false);
    let mut deaf = greeted(&running.endpoint, b"");
    put_large(&mut deaf);
    for _ in 0..20 {
        write_frame(&mut deaf, &get("store-1")).unwrap();
    }
    ThreadSleeper.sleep(Duration::from_millis(50));
    let mut other = greeted(&running.endpoint, b"");
    // Act
    let locked = ask(&mut other, &empty(Code::Lock)).unwrap();
    let ended = ends_within(&running.handle, Duration::from_secs(1));
    // Assert
    assert_eq!(locked.code, Code::Ok);
    assert!(ended, "serve did not return within 1 s");
    running.handle.join().unwrap().unwrap();
}

#[test]
fn a_connection_is_dropped_when_it_takes_no_answer_within_the_write_timeout() {
    // Arrange
    let running = start(false);
    let mut deaf = greeted(&running.endpoint, b"");
    put_large(&mut deaf);
    for _ in 0..10 {
        write_frame(&mut deaf, &get("store-1")).unwrap();
    }
    // Act
    ThreadSleeper.sleep(TIMEOUTS.write * 3);
    let (closed, received) = read_to_close(&mut deaf);
    // Assert
    assert!(closed, "the connection is still open");
    assert!(
        received < 10 * large_key().expose().len(),
        "every answer arrived ({received} bytes)"
    );
    let mut other = greeted(&running.endpoint, b"");
    ask(&mut other, &empty(Code::Lock)).unwrap();
    assert!(ends_within(&running.handle, Duration::from_secs(1)));
}

#[test]
fn a_connection_is_closed_at_once_when_32_are_already_open() {
    // Arrange: an idle limit no slow machine reaches, so no open connection is closed for being idle.
    let patient = Timeouts {
        idle: Duration::from_secs(600),
        ..TIMEOUTS
    };
    let running = start_timed(false, Arc::new(SystemClock), TICK, patient);
    let open: Vec<_> = (0..32).map(|_| greeted(&running.endpoint, b"")).collect();
    let mut extra = connect(&running.endpoint);
    // Act: a closed connection may refuse the write; what it must not do is stay open.
    let _ = write_frame(&mut extra, &hello());
    let (closed, received) = read_to_close(&mut extra);
    // Assert: the end or a reset, not the read timeout `connect` set.
    assert!(closed, "the 33rd connection was left open, not closed");
    assert_eq!(received, 0, "the 33rd connection was answered");
    drop(open);
    let mut last = greeted_when_free(&running.endpoint, Duration::from_secs(10));
    let _ = ask(&mut last, &empty(Code::Lock));
    assert!(ends_within(&running.handle, Duration::from_secs(5)));
    running.handle.join().unwrap().unwrap();
}

#[test]
fn a_connection_is_closed_when_it_sends_no_request_within_the_idle_limit() {
    // Arrange
    let running = start(false);
    let mut idle = greeted(&running.endpoint, b"");
    // Act
    let (closed, received) = read_to_close(&mut idle);
    // Assert
    assert!(closed, "the idle connection is still open");
    assert_eq!(received, 0);
    stop(running);
}

#[test]
fn serve_keeps_the_lease_connection_when_it_is_idle_past_the_limit() {
    // Arrange
    let running = start(true);
    let mut lease = greeted(&running.endpoint, LEASE_HELLO);
    // Act
    ThreadSleeper.sleep(TIMEOUTS.idle + Duration::from_millis(500));
    let status = ask(&mut lease, &empty(Code::Status));
    // Assert
    assert_eq!(status.unwrap().code, Code::Ok);
    assert!(!running.handle.is_finished());
    drop(lease);
    assert!(ends_within(&running.handle, Duration::from_secs(1)));
}

#[test]
fn a_connection_is_closed_when_its_hello_is_over_4_kib() {
    // Arrange
    let running = start(false);
    let mut at_limit = connect(&running.endpoint);
    let mut over = connect(&running.endpoint);
    // Act
    let welcomed = ask(
        &mut at_limit,
        &frame(Code::Hello, Secret::new(vec![0; 4096])),
    );
    let refused = ask(&mut over, &frame(Code::Hello, Secret::new(vec![0; 4097])));
    // Assert
    assert_eq!(welcomed.unwrap().code, Code::Welcome);
    assert!(refused.is_err(), "a Hello over 4 KiB was answered");
    drop(at_limit);
    stop(running);
}
