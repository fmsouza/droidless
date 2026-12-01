use std::thread::JoinHandle;
use std::time::Duration;

use droidless_core::{
    Clock, Dirs, OsRandom, Result, Secret, Sleeper, Stage, SystemClock, ThreadSleeper,
};
use droidless_vault::{Hold, KeyCache};

use super::*;
use crate::client::{AgentClient, Connection};
use crate::endpoint::Endpoint;
use crate::server::{Timeouts, serve_with};
use crate::state::AgentSettings;
use crate::wire::{Code, Frame};

const HOUR: Duration = Duration::from_secs(3_600);
const STORE: &str = "store-1";
const TIMEOUTS: Timeouts = Timeouts {
    hello: Duration::from_secs(1),
    idle: Duration::from_secs(1),
    write: Duration::from_millis(200),
};

fn user() -> u32 {
    droidless_sys::user_id()
}

/// Windows names its pipes after the user's SID; the directories are not read.
fn dirs() -> Dirs {
    Dirs {
        config: "config".into(),
        data: "data".into(),
        state: "state".into(),
        cache: "cache".into(),
        runtime: None,
    }
}

/// A lease pipe of this user under a random name, so tests do not meet one another.
fn lease() -> Endpoint {
    Endpoint::lease(&dirs(), user(), &OsRandom).unwrap()
}

/// An agent serving `endpoint` on a thread, never through `serve`, which hardens the process.
fn serve_on_a_thread(endpoint: &Endpoint) -> JoinHandle<Result<()>> {
    let endpoint = endpoint.clone();
    std::thread::spawn(move || {
        serve_with(
            &endpoint,
            AgentSettings {
                maximum: 7 * 24 * HOUR,
                lock_on_sleep: true,
                lock_on_screen_lock: false,
                lease: endpoint.lease,
            },
            &SystemClock,
            &ThreadSleeper,
            Duration::from_millis(20),
            TIMEOUTS,
            user(),
        )
    })
}

/// A client of `endpoint`, once the agent there answers.
fn answering(endpoint: &Endpoint) -> AgentClient {
    let client = AgentClient::new(endpoint.clone(), user());
    for _ in 0..200 {
        if client.running() {
            return client;
        }
        ThreadSleeper.sleep(Duration::from_millis(10));
    }
    panic!("the agent never answered at {}", endpoint.path.display());
}

/// Locks this one agent, and checks that it ended well. `forget` is not used: it would lock every
/// agent of this user, those of other tests among them.
fn stopped(endpoint: &Endpoint, agent: JoinHandle<Result<()>>) {
    let mut connection = Connection::open(endpoint, user(), b"", Duration::from_secs(5)).unwrap();
    let answer = connection
        .ask(&Frame {
            code: Code::Lock,
            body: Secret::new(Vec::new()),
        })
        .unwrap();
    assert_eq!(answer.code, Code::Ok);
    let clock = SystemClock;
    let start = clock.monotonic();
    while !agent.is_finished() && clock.monotonic() - start < Duration::from_secs(2) {
        ThreadSleeper.sleep(Duration::from_millis(5));
    }
    assert!(agent.is_finished(), "the agent did not stop");
    agent.join().unwrap().unwrap();
}

#[test]
fn a_second_listener_cannot_bind_the_pipe_when_one_exists() {
    // Arrange
    let endpoint = lease();
    let _first = NamedPipeListener::bind(&endpoint.path).unwrap();
    // Act
    let second = NamedPipeListener::bind(&endpoint.path);
    // Assert
    let error = second.unwrap_err();
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("is taken already"), "{error}");
}

#[test]
fn get_returns_the_key_when_the_same_logon_session_put_it() {
    // Arrange
    let endpoint = lease();
    let agent = serve_on_a_thread(&endpoint);
    let key = Secret::new(b"the data key".to_vec());
    let hold = Hold {
        duration: 8 * HOUR,
        idle: Some(2 * HOUR),
        typed_at: SystemClock.now(),
    };
    answering(&endpoint).put(STORE, &key, hold).unwrap();
    let asker = AgentClient::new(endpoint.clone(), user());
    // Act
    let got = asker.get(STORE).unwrap();
    // Assert
    assert_eq!(got.unwrap().expose(), key.expose());
    stopped(&endpoint, agent);
}

#[test]
fn caller_is_this_user_in_this_logon_session_when_the_client_is_this_process() {
    // Arrange
    let endpoint = lease();
    let listener = NamedPipeListener::bind(&endpoint.path).unwrap();
    // The client connects to the instance `bind` made, so `accept` finds it there and does not
    // wait.
    let _client =
        droidless_sys::windows::pipe::PipeStream::connect(endpoint.path.to_str().unwrap()).unwrap();
    let stream = listener.accept().unwrap();
    let pid = std::process::id();
    // Act
    let caller = stream.caller().unwrap();
    let there = stream.still_there().unwrap();
    // Assert
    assert!(caller.same_user);
    assert_eq!(
        caller.grant.leader,
        droidless_sys::windows::pipe::logon_id(pid).unwrap()
    );
    assert_eq!(caller.grant.started, 0);
    assert!(there);
}
