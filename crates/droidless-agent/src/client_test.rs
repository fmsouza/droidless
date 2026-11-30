use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;

use droidless_core::{
    Clock, Dirs, EnvPolicy, Result, Secret, Sleeper, Stage, Streams, SystemClock, ThreadSleeper,
};
use droidless_testkit::{RecordingSleeper, ScriptedProcessRunner, SequenceRandom};
use droidless_vault::{Hold, KeyCache, Place};

use super::*;
use crate::launch::{start, start_lease};
use crate::server::{Timeouts, serve_with};
use crate::state::AgentSettings;

const TICK: Duration = Duration::from_millis(20);
const TIMEOUTS: Timeouts = Timeouts {
    hello: Duration::from_secs(1),
    idle: Duration::from_secs(1),
    write: Duration::from_millis(200),
};
const HOUR: Duration = Duration::from_secs(3_600);
const STORE: &str = "store-1";
const PROGRAM: &str = "/opt/droidless/bin/droidless";

fn settings(lease: bool) -> AgentSettings {
    AgentSettings {
        maximum: 7 * 24 * HOUR,
        lock_on_sleep: true,
        lock_on_screen_lock: false,
        lease,
    }
}

fn hold() -> Hold {
    Hold {
        duration: 8 * HOUR,
        idle: Some(2 * HOUR),
        typed_at: SystemClock.now(),
    }
}

fn key() -> Secret {
    Secret::new(b"the data key".to_vec())
}

fn user() -> u32 {
    droidless_sys::user_id()
}

/// A runtime directory under `/tmp`: the macOS `TMPDIR` is long enough to crowd a socket path.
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

fn terminal(dirs: &Dirs) -> Endpoint {
    Endpoint::terminal(dirs, user()).unwrap()
}

fn lease(dirs: &Dirs) -> Endpoint {
    Endpoint::lease(dirs, user(), &SequenceRandom::new()).unwrap()
}

/// An agent serving `endpoint` on a thread, never through `serve`, which hardens the process.
fn serve_on_a_thread(endpoint: &Endpoint) -> JoinHandle<Result<()>> {
    let endpoint = endpoint.clone();
    std::thread::spawn(move || {
        serve_with(
            &endpoint,
            settings(endpoint.lease),
            &SystemClock,
            &ThreadSleeper,
            TICK,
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

/// Ends the agent through `client`, and checks that it ended well.
fn stopped(client: &AgentClient, agent: JoinHandle<Result<()>>) {
    client.forget().unwrap();
    assert!(ends_within(&agent, Duration::from_secs(2)));
    agent.join().unwrap().unwrap();
}

fn slept_in_all(sleeper: &RecordingSleeper) -> Duration {
    sleeper.slept().iter().sum()
}

#[test]
fn get_returns_the_key_when_the_same_terminal_put_it() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    answering(&endpoint).put(STORE, &key(), hold()).unwrap();
    let asker = AgentClient::new(endpoint, user());
    // Act
    let got = asker.get(STORE).unwrap();
    let held = asker.held().unwrap();
    // Assert
    assert_eq!(got.unwrap().expose(), key().expose());
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].place, Place::Agent);
    assert_eq!(held[0].store_id, STORE);
    stopped(&asker, agent);
}

#[test]
fn get_is_none_when_no_agent_runs() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let client = AgentClient::new(terminal(&dirs), user());
    // Act
    let got = client.get(STORE).unwrap();
    // Assert
    assert!(got.is_none());
    assert!(!client.running());
    assert!(client.held().unwrap().is_empty());
    assert_eq!(client.forget().unwrap(), 0);
}

#[test]
fn get_is_none_when_the_socket_directory_is_open_to_others() {
    // Arrange
    let (runtime, _dirs) = runtime();
    let open = runtime.path().join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = open.join("lease-00000000.sock");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let client = AgentClient::new(Endpoint { path, lease: true }, user());
    // Act
    let got = client.get(STORE).unwrap();
    // Assert
    assert!(got.is_none());
    let accepted = listener.accept().map(drop).unwrap_err();
    assert_eq!(accepted.kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn put_is_a_config_error_when_the_agent_holds_another_key_for_the_store() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    let client = answering(&endpoint);
    client.put(STORE, &key(), hold()).unwrap();
    let newer = Secret::new(b"a newer data key".to_vec());
    // Act
    let error = client.put(STORE, &newer, hold()).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the unlock agent holds an older key for this vault — run droidless lock, then \
         try again"
    );
    assert_eq!(error.exit_code(), 10);
    stopped(&client, agent);
}

#[test]
fn forget_ends_the_agent_when_it_held_one_key() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    let client = answering(&endpoint);
    client.put(STORE, &key(), hold()).unwrap();
    // Act
    let forgotten = client.forget().unwrap();
    // Assert
    assert_eq!(forgotten, 1);
    assert!(ends_within(&agent, Duration::from_secs(2)));
    agent.join().unwrap().unwrap();
    assert!(!client.running());
}

#[test]
fn forget_locks_the_leases_too_when_a_lease_agent_runs_beside_the_terminal() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let terminal_endpoint = terminal(&dirs);
    let lease_endpoint = lease(&dirs);
    let terminal_agent = serve_on_a_thread(&terminal_endpoint);
    let lease_agent = serve_on_a_thread(&lease_endpoint);
    let client = answering(&terminal_endpoint);
    client.put(STORE, &key(), hold()).unwrap();
    answering(&lease_endpoint)
        .put("store-2", &key(), hold())
        .unwrap();
    // Act
    let held = client.held().unwrap();
    let forgotten = client.forget().unwrap();
    // Assert
    assert_eq!(held.len(), 2);
    assert_eq!(held.iter().filter(|one| one.lease).count(), 1);
    assert_eq!(forgotten, 2);
    for agent in [terminal_agent, lease_agent] {
        assert!(ends_within(&agent, Duration::from_secs(2)));
        agent.join().unwrap().unwrap();
    }
}

#[test]
fn start_uses_the_agent_that_already_answers_when_there_is_one() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    answering(&endpoint);
    let runner = ScriptedProcessRunner::new();
    let sleeper = RecordingSleeper::new();
    // Act
    let client = start(
        &endpoint,
        settings(false),
        Path::new(PROGRAM),
        &runner,
        &sleeper,
        user(),
    )
    .unwrap();
    // Assert
    assert!(runner.ran().is_empty());
    assert!(sleeper.slept().is_empty());
    assert!(client.running());
    stopped(&client, agent);
}

#[test]
fn start_is_a_config_error_after_five_seconds_of_tries_when_nothing_comes_up() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let runner = ScriptedProcessRunner::new();
    let sleeper = RecordingSleeper::new();
    // Act
    let error = start(
        &endpoint,
        settings(false),
        Path::new(PROGRAM),
        &runner,
        &sleeper,
        user(),
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(error.cause(), "the unlock agent did not start");
    assert_eq!(runner.ran().len(), 1);
    assert_eq!(slept_in_all(&sleeper), Duration::from_secs(5));
    assert_eq!(sleeper.slept().len(), 100);
    assert!(
        sleeper
            .slept()
            .iter()
            .all(|slept| *slept == Duration::from_millis(50))
    );
}

#[test]
fn start_spawns_the_agent_detached_with_an_empty_environment_when_none_runs() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let unguarded = AgentSettings {
        lock_on_sleep: false,
        lock_on_screen_lock: false,
        ..settings(false)
    };
    let runner = ScriptedProcessRunner::new();
    // Act
    let started = start(
        &endpoint,
        unguarded,
        Path::new(PROGRAM),
        &runner,
        &RecordingSleeper::new(),
        user(),
    );
    // Assert
    assert!(started.is_err());
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    let command = &ran[0];
    assert_eq!(command.program, PROGRAM);
    let path = endpoint.path.to_str().unwrap();
    assert_eq!(
        command.args,
        [
            "__agent",
            "--endpoint",
            path,
            "--maximum",
            "604800",
            "--no-sleep-lock",
            "--no-screen-lock",
        ]
    );
    assert_eq!(command.streams, Streams::Null);
    assert_eq!(command.env_policy, EnvPolicy::Empty);
    assert!(command.env.is_empty());
    assert_eq!(command.cwd, Some(PathBuf::from("/")));
}

#[test]
fn the_agent_ends_when_the_lease_guard_is_dropped() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = lease(&dirs);
    // The spawn is scripted: the agent it would start is this thread's.
    let agent = serve_on_a_thread(&endpoint);
    let runner = ScriptedProcessRunner::new();
    let (client, guard) = start_lease(
        &endpoint,
        settings(true),
        Path::new(PROGRAM),
        &runner,
        &ThreadSleeper,
        user(),
    )
    .unwrap();
    client.put(STORE, &key(), hold()).unwrap();
    // Act
    drop(guard);
    // Assert
    assert!(ends_within(&agent, Duration::from_secs(2)));
    agent.join().unwrap().unwrap();
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].args.last().map(String::as_str), Some("--lease"));
    assert!(client.get(STORE).unwrap().is_none());
}
