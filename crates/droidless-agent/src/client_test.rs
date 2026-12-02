use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use droidless_core::{
    Child, Clock, Command, Dirs, EnvPolicy, Output, ProcessRunner, Random, Result, Secret, Sleeper,
    Stage, Streams, SystemClock, ThreadSleeper,
};
use droidless_testkit::{RecordingSleeper, ScriptedProcessRunner, SequenceRandom};
use droidless_vault::{Hold, KeyCache, Place};

use super::*;
use crate::launch::{Launch, start, start_lease, start_lease_with, start_with};
use crate::server::{Timeouts, serve_with};
use crate::state::AgentSettings;
use crate::wire::{Code, Frame, read_frame, write_frame};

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
        cache: runtime.path().join("cache"),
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

/// A directory under `runtime` that others may enter.
fn open_dir(runtime: &tempfile::TempDir) -> PathBuf {
    let open = runtime.path().join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    open
}

/// An agent that greets one connection, reads one request, and hangs up without an answer.
fn greets_then_hangs_up(endpoint: &Endpoint) -> JoinHandle<()> {
    greets_then_answers(endpoint, None)
}

/// An agent that greets one connection, reads one request, answers it with `code` and an empty
/// body when one is given, and hangs up.
fn greets_then_answers(endpoint: &Endpoint, code: Option<Code>) -> JoinHandle<()> {
    let listener = UnixListener::bind(&endpoint.path).unwrap();
    std::thread::spawn(move || {
        let empty = |code| Frame {
            code,
            body: Secret::new(Vec::new()),
        };
        let (mut stream, _) = listener.accept().unwrap();
        read_frame(&mut stream, 1 << 20).unwrap();
        write_frame(&mut stream, &empty(Code::Welcome)).unwrap();
        let _ = read_frame(&mut stream, 1 << 20);
        if let Some(code) = code {
            write_frame(&mut stream, &empty(code)).unwrap();
        }
    })
}

/// A runner whose spawn, instead of running `droidless __agent`, serves the endpoint it names on
/// a thread.
#[derive(Debug, Default)]
struct ServingRunner {
    scripted: ScriptedProcessRunner,
    agents: Mutex<Vec<JoinHandle<Result<()>>>>,
}

impl ServingRunner {
    fn agent(&self) -> JoinHandle<Result<()>> {
        self.agents.lock().unwrap().pop().unwrap()
    }
}

impl ProcessRunner for ServingRunner {
    fn run(&self, command: &Command) -> Result<Output> {
        self.scripted.run(command)
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        let child = self.scripted.spawn(command)?;
        let at = command.args.iter().position(|arg| arg == "--endpoint");
        let path = PathBuf::from(&command.args[at.unwrap() + 1]);
        let lease = command.args.iter().any(|arg| arg == "--lease");
        let agent = serve_on_a_thread(&Endpoint { path, lease });
        self.agents.lock().unwrap().push(agent);
        Ok(child)
    }
}

/// A random source that always gives zeros, and counts how often it was asked.
#[derive(Debug, Default)]
struct Zeros(AtomicUsize);

impl Random for Zeros {
    fn fill(&self, bytes: &mut [u8]) -> Result<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        bytes.fill(0);
        Ok(())
    }
}

/// A clock whose monotonic time jumps a second each time it is read.
#[derive(Debug, Default)]
struct Jumping(Mutex<Duration>);

impl Clock for Jumping {
    fn now(&self) -> SystemTime {
        SystemClock.now()
    }

    fn monotonic(&self) -> Duration {
        let mut time = self.0.lock().unwrap();
        *time += Duration::from_secs(1);
        *time
    }
}

/// The `--endpoint` a recorded command was given.
fn endpoint_arg(command: &Command) -> PathBuf {
    let at = command.args.iter().position(|arg| arg == "--endpoint");
    PathBuf::from(&command.args[at.unwrap() + 1])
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
    let path = open_dir(&runtime).join("lease-00000000.sock");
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
        &SystemClock,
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
        &SystemClock,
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
        &SystemClock,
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
    let runner = ServingRunner::default();
    let (client, guard) = start_lease(
        &endpoint,
        settings(true),
        Path::new(PROGRAM),
        &runner,
        &ThreadSleeper,
        &SystemClock,
        &SequenceRandom::new(),
        user(),
    )
    .unwrap();
    client.put(STORE, &key(), hold()).unwrap();
    // Act
    drop(guard);
    // Assert
    let agent = runner.agent();
    assert!(ends_within(&agent, Duration::from_secs(2)));
    agent.join().unwrap().unwrap();
    let ran = runner.scripted.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].args.last().map(String::as_str), Some("--lease"));
    assert_eq!(client.endpoint(), &endpoint);
    assert!(client.get(STORE).unwrap().is_none());
}

#[test]
fn forget_is_an_error_when_an_agent_answers_but_does_not_lock() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let fake = greets_then_hangs_up(&endpoint);
    let client = AgentClient::new(endpoint, user());
    // Act
    let error = client.forget().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("did not lock"), "{error}");
    assert!(
        error.to_string().contains(" — run droidless lock again"),
        "{error}"
    );
    fake.join().unwrap();
}

#[test]
fn forget_counts_a_bare_refusal_as_nothing_locked_when_that_agent_is_stopping() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    let client = answering(&endpoint);
    client.put(STORE, &key(), hold()).unwrap();
    let stopping = endpoint.path.with_file_name("lease-5709913c.sock");
    let fake = greets_then_answers(
        &Endpoint {
            path: stopping,
            lease: true,
        },
        Some(Code::Refused),
    );
    // Act
    let forgotten = client.forget().unwrap();
    // Assert
    assert_eq!(forgotten, 1);
    fake.join().unwrap();
    assert!(ends_within(&agent, Duration::from_secs(2)));
    agent.join().unwrap().unwrap();
}

#[test]
fn forget_and_held_are_errors_when_the_agent_directory_is_open_to_others() {
    // Arrange
    let (runtime, _dirs) = runtime();
    let path = open_dir(&runtime).join("agent.sock");
    let client = AgentClient::new(Endpoint { path, lease: false }, user());
    // Act
    let forgotten = client.forget();
    let held = client.held();
    // Assert
    assert_eq!(forgotten.unwrap_err().stage(), Stage::Config);
    assert_eq!(held.unwrap_err().stage(), Stage::Config);
}

#[test]
fn forget_is_zero_when_the_agent_directory_is_missing() {
    // Arrange
    let (runtime, _dirs) = runtime();
    let path = runtime.path().join("missing").join("agent.sock");
    let client = AgentClient::new(Endpoint { path, lease: false }, user());
    // Act
    let forgotten = client.forget().unwrap();
    // Assert
    assert_eq!(forgotten, 0);
    assert!(client.held().unwrap().is_empty());
}

#[test]
fn forget_skips_a_stale_lease_socket_when_nothing_listens_on_it() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let stale = endpoint.path.with_file_name("lease-0badf00d.sock");
    drop(UnixListener::bind(&stale).unwrap());
    let client = AgentClient::new(endpoint, user());
    // Act
    let forgotten = client.forget().unwrap();
    // Assert
    assert_eq!(forgotten, 0);
    assert!(droidless_core::fs::is_socket(&stale));
}

#[test]
fn put_is_a_config_error_naming_the_maximum_when_the_hold_is_longer() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    let client = answering(&endpoint);
    let too_long = Hold {
        duration: 8 * 24 * HOUR,
        ..hold()
    };
    // Act
    let error = client.put(STORE, &key(), too_long).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the hold asked for is longer than the unlock agent's maximum — ask for a \
         shorter time with --for, or run droidless lock so the next unlock starts an agent with \
         the configured maximum"
    );
    stopped(&client, agent);
}

#[test]
fn put_is_a_config_error_asking_for_a_report_when_the_key_is_too_large() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let agent = serve_on_a_thread(&endpoint);
    let client = answering(&endpoint);
    let huge = Secret::new(vec![7; 128 * 1024 + 1]);
    // Act
    let error = client.put(STORE, &huge, hold()).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the vault's key is too large for the unlock agent — this is a bug in \
         droidless; please report it"
    );
    stopped(&client, agent);
}

#[test]
fn start_is_a_config_error_and_spawns_nothing_when_the_endpoint_is_a_lease() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = start(
        &lease(&dirs),
        settings(false),
        Path::new(PROGRAM),
        &runner,
        &RecordingSleeper::new(),
        &SystemClock,
        user(),
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().contains("lease"), "{error}");
    assert!(error.to_string().contains("please report it"), "{error}");
    assert!(runner.ran().is_empty());
}

#[test]
fn start_lease_is_a_config_error_and_spawns_nothing_when_the_endpoint_is_a_terminals() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = start_lease(
        &terminal(&dirs),
        settings(true),
        Path::new(PROGRAM),
        &runner,
        &RecordingSleeper::new(),
        &SystemClock,
        &SequenceRandom::new(),
        user(),
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().contains("terminal"), "{error}");
    assert!(error.to_string().contains("please report it"), "{error}");
    assert!(runner.ran().is_empty());
}

#[test]
fn start_lease_picks_another_name_when_the_lease_path_is_taken() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let taken = lease(&dirs);
    std::fs::write(&taken.path, b"in the way").unwrap();
    let runner = ScriptedProcessRunner::new();
    // Act
    let started = start_lease(
        &taken,
        settings(true),
        Path::new(PROGRAM),
        &runner,
        &RecordingSleeper::new(),
        &SystemClock,
        &SequenceRandom::new(),
        user(),
    );
    // Assert
    assert!(started.is_err());
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    let chosen = endpoint_arg(&ran[0]);
    assert_ne!(chosen, taken.path);
    assert_eq!(chosen.parent(), taken.path.parent());
    let name = chosen.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("lease-") && name.ends_with(".sock"),
        "{name}"
    );
}

#[test]
fn start_lease_is_a_config_error_when_three_other_names_are_taken_too() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let path = terminal(&dirs).path.with_file_name("lease-00000000.sock");
    std::fs::write(&path, b"in the way").unwrap();
    let random = Zeros::default();
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = start_lease(
        &Endpoint { path, lease: true },
        settings(true),
        Path::new(PROGRAM),
        &runner,
        &RecordingSleeper::new(),
        &SystemClock,
        &random,
        user(),
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().contains("no free name"), "{error}");
    assert_eq!(random.0.load(Ordering::SeqCst), 3);
    assert!(runner.ran().is_empty());
}

#[test]
fn start_ends_in_bounded_time_when_the_endpoint_accepts_but_never_answers() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let _silent = UnixListener::bind(&endpoint.path).unwrap();
    // Act
    let starting = std::thread::spawn(move || {
        let runner = ScriptedProcessRunner::new();
        let launch = Launch {
            settings: settings(false),
            program: Path::new(PROGRAM),
            runner: &runner,
            sleeper: &RecordingSleeper::new(),
            clock: &Jumping::default(),
            user_id: user(),
            pinned: true,
        };
        start_with(&endpoint, &launch).map(drop)
    });
    // Assert
    assert!(
        ends_within(&starting, Duration::from_secs(3)),
        "start did not give up within 3 s"
    );
    let error = starting.join().unwrap().unwrap_err();
    assert_eq!(error.cause(), "the unlock agent did not start");
}

const UNPINNED_ERROR: &str = "the unlock agent cannot run here: the kernel cannot tell which \
    terminal asks (Linux 6.5 or later is needed)";

#[test]
fn start_lease_is_a_config_error_and_spawns_nothing_when_the_kernel_cannot_pin_callers() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = lease(&dirs);
    let runner = ScriptedProcessRunner::new();
    let launch = Launch {
        settings: settings(true),
        program: Path::new(PROGRAM),
        runner: &runner,
        sleeper: &RecordingSleeper::new(),
        clock: &SystemClock,
        user_id: user(),
        pinned: false,
    };
    // Act
    let error = start_lease_with(&endpoint, &launch, &SequenceRandom::new()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(error.cause(), UNPINNED_ERROR);
    assert!(error.to_string().ends_with(
        " — run droidless unlock instead, which holds the unlock in the kernel keyring"
    ));
    assert!(runner.ran().is_empty());
}

#[test]
fn start_is_a_config_error_and_spawns_nothing_when_the_kernel_cannot_pin_callers() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let endpoint = terminal(&dirs);
    let runner = ScriptedProcessRunner::new();
    let launch = Launch {
        settings: settings(false),
        program: Path::new(PROGRAM),
        runner: &runner,
        sleeper: &RecordingSleeper::new(),
        clock: &SystemClock,
        user_id: user(),
        pinned: false,
    };
    // Act
    let error = start_with(&endpoint, &launch).map(drop).unwrap_err();
    // Assert
    assert_eq!(error.cause(), UNPINNED_ERROR);
    assert!(runner.ran().is_empty());
}
