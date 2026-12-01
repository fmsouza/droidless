use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use droidless_core::{
    Clock, Dirs, Env, ProcessRunner, Result, Secret, Sleeper, Stage, SystemClock,
};
use droidless_testkit::{RecordingSleeper, ScriptedProcessRunner};
use droidless_vault::{Held, Hold, KeyCache, Place};

use super::*;

const HOUR: Duration = Duration::from_secs(3_600);
const STORE: &str = "store-1";
const PROGRAM: &str = "/opt/droidless/bin/droidless";
const NO_AGENT: &str = "the unlock agent cannot run here (the unlock agent did not start); \
    the kernel keyring holds the unlock for an hour at most, and idle time does not apply";

fn user() -> u32 {
    droidless_sys::user_id()
}

fn settings() -> AgentSettings {
    AgentSettings {
        maximum: 7 * 24 * HOUR,
        lock_on_sleep: true,
        lock_on_screen_lock: false,
        lease: false,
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

fn deps(runner: Arc<dyn ProcessRunner>) -> CacheDeps {
    CacheDeps {
        program: Path::new(PROGRAM).to_path_buf(),
        runner,
        sleeper: Arc::new(RecordingSleeper::new()) as Arc<dyn Sleeper>,
        clock: Arc::new(SystemClock) as Arc<dyn Clock>,
        settings: settings(),
        user_id: user(),
    }
}

fn never_starts() -> CacheDeps {
    deps(Arc::new(ScriptedProcessRunner::new()))
}

/// A runtime directory: on Unix under `/tmp`, as the macOS `TMPDIR` is long enough to crowd a
/// socket path; on Windows, whose agent listens on a pipe, in the usual temporary directory.
fn runtime() -> (tempfile::TempDir, Dirs) {
    let mut builder = tempfile::Builder::new();
    builder.prefix("dl-");
    #[cfg(unix)]
    let runtime = builder.tempdir_in("/tmp").unwrap();
    #[cfg(not(unix))]
    let runtime = builder.tempdir().unwrap();
    let dirs = Dirs {
        config: runtime.path().join("config"),
        data: runtime.path().join("data"),
        state: runtime.path().join("state"),
        cache: runtime.path().join("cache"),
        runtime: Some(runtime.path().to_path_buf()),
    };
    (runtime, dirs)
}

fn plain() -> Env {
    Env::from_pairs([("HOME", "/home/someone")])
}

/// A `KeyCache` that keeps what it is given and remembers every `put`.
#[derive(Debug, Default)]
struct Fake {
    keys: Mutex<Vec<(String, Vec<u8>)>>,
    puts: Mutex<Vec<Hold>>,
    place: Option<Place>,
}

impl Fake {
    fn keyring() -> Arc<Self> {
        Arc::new(Self {
            place: Some(Place::KernelKeyring),
            ..Self::default()
        })
    }

    fn holder() -> Arc<Self> {
        Arc::new(Self {
            place: Some(Place::Agent),
            ..Self::default()
        })
    }

    fn puts(&self) -> Vec<Hold> {
        self.puts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl KeyCache for Fake {
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        let keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(keys
            .iter()
            .find(|(id, _)| id == store_id)
            .map(|(_, key)| Secret::new(key.clone())))
    }

    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        self.keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((store_id.to_string(), data_key.expose().to_vec()));
        self.puts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(hold);
        Ok(held(store_id, self.place.unwrap_or(Place::KernelKeyring)))
    }

    fn forget(&self) -> Result<usize> {
        let mut keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        let count = keys.len();
        keys.clear();
        Ok(count)
    }

    fn held(&self) -> Result<Vec<Held>> {
        let keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(keys
            .iter()
            .map(|(id, _)| held(id, self.place.unwrap_or(Place::KernelKeyring)))
            .collect())
    }
}

fn held(store_id: &str, place: Place) -> Held {
    Held {
        store_id: store_id.to_string(),
        place,
        until: 1,
        idle_until: None,
        lease: false,
        granted: true,
    }
}

fn as_cache(fake: &Arc<Fake>) -> Option<Arc<dyn KeyCache>> {
    Some(Arc::clone(fake) as Arc<dyn KeyCache>)
}

#[test]
fn places_hold_nothing_when_build_tools_ask() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let env = Env::from_pairs([("DROIDLESS_NO_SECRET_STORE", "1")]);
    let keyring = Fake::keyring();
    let places = places_with(&dirs, &env, never_starts(), as_cache(&keyring), None, true);
    // Act
    let put = places.put(STORE, &key(), hold());
    // Assert
    assert_eq!(places.none(), Some("build tools hold nothing"));
    assert_eq!(put.unwrap_err().stage(), Stage::Config);
    assert!(keyring.puts().is_empty());
    assert!(places.get(STORE).unwrap().is_none());
    assert_eq!(places.forget().unwrap(), 0);
    assert!(places.held().unwrap().is_empty());
}

#[test]
fn get_falls_back_to_the_keyring_when_no_agent_runs() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let keyring = Fake::keyring();
    keyring.put(STORE, &key(), hold()).unwrap();
    let places = places_with(
        &dirs,
        &plain(),
        never_starts(),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    let found = places.get(STORE).unwrap();
    // Assert
    assert_eq!(found.unwrap().expose(), key().expose());
    assert!(places.none().is_none());
}

#[test]
fn start_agent_notes_the_keyring_when_the_agent_cannot_start() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let keyring = Fake::keyring();
    let runner = Arc::new(ScriptedProcessRunner::new());
    let mut places = places_with(
        &dirs,
        &plain(),
        deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    let note = places.start_agent().unwrap();
    let put = places.put(STORE, &key(), hold()).unwrap();
    // Assert
    assert_eq!(note.as_deref(), Some(NO_AGENT));
    assert_eq!(runner.ran().len(), 1);
    assert_eq!(put.place, Place::KernelKeyring);
    assert_eq!(keyring.puts().len(), 1);
}

#[test]
fn put_clears_the_idle_time_when_it_goes_to_the_keyring() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let keyring = Fake::keyring();
    let places = places_with(
        &dirs,
        &plain(),
        never_starts(),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    places.put(STORE, &key(), hold()).unwrap();
    // Assert
    let puts = keyring.puts();
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0].idle, None);
    assert_eq!(puts[0].duration, 8 * HOUR);
}

#[test]
fn start_agent_is_a_config_error_when_nothing_can_hold_it() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let mut places = places_with(&dirs, &plain(), never_starts(), None, None, true);
    // Act
    let error = places.start_agent().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.cause(),
        "nothing can hold the unlock here (the unlock agent did not start)"
    );
    assert!(error.to_string().contains(" — "));
    assert!(places.none().is_none());
}

#[test]
fn put_is_a_config_error_when_no_agent_runs_and_no_keyring_exists() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let places = places_with(&dirs, &plain(), never_starts(), None, None, true);
    // Act
    let error = places.put(STORE, &key(), hold()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.cause(),
        "nothing can hold the unlock here (the unlock agent is not running)"
    );
}

#[test]
fn start_agent_takes_the_keyring_when_the_kernel_cannot_pin_callers() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let keyring = Fake::keyring();
    let runner = Arc::new(ScriptedProcessRunner::new());
    let mut places = places_with(
        &dirs,
        &plain(),
        deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
        as_cache(&keyring),
        None,
        false,
    );
    // Act
    let note = places.start_agent().unwrap();
    places.put(STORE, &key(), hold()).unwrap();
    // Assert
    assert_eq!(
        note.as_deref(),
        Some(
            "the unlock agent cannot run here (the kernel cannot tell which terminal asks \
             (Linux 6.5 or later is needed)); the kernel keyring holds the unlock for an hour \
             at most, and idle time does not apply"
        )
    );
    assert!(runner.ran().is_empty());
    assert_eq!(keyring.puts().len(), 1);
}

#[test]
fn start_agent_says_why_when_the_kernel_cannot_pin_callers_and_no_keyring_exists() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let mut places = places_with(&dirs, &plain(), never_starts(), None, None, false);
    // Act
    let error = places.start_agent().unwrap_err();
    // Assert
    assert_eq!(
        error.cause(),
        "nothing can hold the unlock here (the kernel cannot tell which terminal asks \
         (Linux 6.5 or later is needed))"
    );
}

// The agent's directory is a Unix one: on Windows the agent listens on a pipe and reads no
// runtime directory, so there is none to fail.
#[cfg(unix)]
#[test]
fn start_agent_notes_the_keyring_when_the_agent_directory_cannot_be_made() {
    // Arrange
    let (runtime, mut dirs) = runtime();
    let file = runtime.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    dirs.runtime = Some(file);
    let keyring = Fake::keyring();
    let runner = Arc::new(ScriptedProcessRunner::new());
    let mut places = places_with(
        &dirs,
        &plain(),
        deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    let note = places.start_agent().unwrap();
    // Assert
    assert!(
        note.unwrap()
            .starts_with("the unlock agent cannot run here (")
    );
    assert!(runner.ran().is_empty());
}

#[cfg(windows)]
#[test]
fn start_agent_starts_the_agent_when_the_runtime_directory_is_a_file_on_windows() {
    // Arrange
    let (runtime, mut dirs) = runtime();
    let file = runtime.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    dirs.runtime = Some(file);
    let keyring = Fake::keyring();
    let runner = Arc::new(ScriptedProcessRunner::new());
    let mut places = places_with(
        &dirs,
        &plain(),
        deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    let note = places.start_agent().unwrap();
    // Assert
    assert_eq!(note.as_deref(), Some(NO_AGENT));
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn get_creates_no_agent_directory_when_no_agent_runs() {
    // Arrange
    let (runtime, dirs) = runtime();
    let keyring = Fake::keyring();
    let places = places_with(
        &dirs,
        &plain(),
        never_starts(),
        as_cache(&keyring),
        None,
        true,
    );
    // Act
    let found = places.get(STORE).unwrap();
    let held = places.held().unwrap();
    let forgotten = places.forget().unwrap();
    // Assert
    assert!(found.is_none());
    assert!(held.is_empty());
    assert_eq!(forgotten, 0);
    assert!(!runtime.path().join("droidless-agent").exists());
}

#[cfg(unix)]
#[test]
fn places_hold_somewhere_when_the_real_probes_run_on_a_plain_environment() {
    // Arrange
    let (_runtime, dirs) = runtime();
    // Act
    let places = places(&dirs, &plain(), never_starts());
    // Assert
    assert_eq!(places.none(), None);
    assert!(places.get(STORE).unwrap().is_none());
}

#[test]
fn start_agent_spawns_nothing_when_a_holder_is_set() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let holder = Fake::holder();
    let keyring = Fake::keyring();
    let runner = Arc::new(ScriptedProcessRunner::new());
    let mut places = places_with(
        &dirs,
        &plain(),
        deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
        as_cache(&keyring),
        as_cache(&holder),
        true,
    );
    // Act
    let note = places.start_agent().unwrap();
    let put = places.put(STORE, &key(), hold()).unwrap();
    // Assert
    assert_eq!(note, None);
    assert!(runner.ran().is_empty());
    assert_eq!(put.place, Place::Agent);
    assert_eq!(holder.puts()[0].idle, Some(2 * HOUR));
    assert!(keyring.puts().is_empty());
    assert_eq!(places.get(STORE).unwrap().unwrap().expose(), key().expose());
}

#[test]
fn forget_sums_the_holder_and_the_keyring_when_both_hold_an_unlock() {
    // Arrange
    let (_runtime, dirs) = runtime();
    let holder = Fake::holder();
    let keyring = Fake::keyring();
    holder.put("a", &key(), hold()).unwrap();
    keyring.put("b", &key(), hold()).unwrap();
    let places = places_with(
        &dirs,
        &plain(),
        never_starts(),
        as_cache(&keyring),
        as_cache(&holder),
        true,
    );
    // Act
    let listed = places.held().unwrap();
    let forgotten = places.forget().unwrap();
    // Assert
    assert_eq!(listed.len(), 2);
    assert_eq!(forgotten, 2);
    assert!(places.held().unwrap().is_empty());
}

#[cfg(unix)]
mod agents {
    use std::thread::JoinHandle;

    use droidless_core::ThreadSleeper;

    use super::*;
    use crate::endpoint::Endpoint;
    use crate::server::{Timeouts, serve_with};

    const TIMEOUTS: Timeouts = Timeouts {
        hello: Duration::from_secs(1),
        idle: Duration::from_secs(1),
        write: Duration::from_millis(200),
    };

    /// An agent serving `endpoint` on a thread, never through `serve`, which hardens the process.
    fn serve_on_a_thread(endpoint: &Endpoint) -> JoinHandle<Result<()>> {
        let endpoint = endpoint.clone();
        std::thread::spawn(move || {
            serve_with(
                &endpoint,
                AgentSettings {
                    lease: endpoint.lease,
                    ..settings()
                },
                &SystemClock,
                &ThreadSleeper,
                Duration::from_millis(20),
                TIMEOUTS,
                user(),
            )
        })
    }

    /// Waits until an agent answers at `endpoint`.
    fn answering(endpoint: &Endpoint) {
        let client = crate::AgentClient::new(endpoint.clone(), user());
        for _ in 0..200 {
            if client.running() {
                return;
            }
            ThreadSleeper.sleep(Duration::from_millis(10));
        }
        panic!("the agent never answered at {}", endpoint.path.display());
    }

    fn stopped(places: &Places, agent: JoinHandle<Result<()>>) {
        places.forget().unwrap();
        agent.join().unwrap().unwrap();
    }

    #[test]
    fn places_use_only_the_lease_when_the_session_variable_is_set() {
        // Arrange
        let (_runtime, dirs) = runtime();
        let lease =
            Endpoint::lease(&dirs, user(), &droidless_testkit::SequenceRandom::new()).unwrap();
        let agent = serve_on_a_thread(&lease);
        answering(&lease);
        let env = Env::from_pairs([("DROIDLESS_SESSION", lease.path.to_str().unwrap())]);
        let keyring = Fake::keyring();
        let runner = Arc::new(ScriptedProcessRunner::new());
        let mut places = places_with(
            &dirs,
            &env,
            deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
            as_cache(&keyring),
            None,
            true,
        );
        // Act
        let note = places.start_agent().unwrap();
        let put = places.put(STORE, &key(), hold()).unwrap();
        let found = places.get(STORE).unwrap();
        // Assert
        assert_eq!(note, None);
        assert!(runner.ran().is_empty());
        assert_eq!(put.place, Place::Agent);
        assert!(put.lease);
        assert_eq!(found.unwrap().expose(), key().expose());
        assert!(keyring.puts().is_empty());
        stopped(&places, agent);
    }

    #[test]
    fn put_goes_to_the_agent_when_one_runs() {
        // Arrange
        let (_runtime, dirs) = runtime();
        let terminal = Endpoint::terminal(&dirs, user()).unwrap();
        let agent = serve_on_a_thread(&terminal);
        answering(&terminal);
        let keyring = Fake::keyring();
        let runner = Arc::new(ScriptedProcessRunner::new());
        let mut places = places_with(
            &dirs,
            &plain(),
            deps(Arc::clone(&runner) as Arc<dyn ProcessRunner>),
            as_cache(&keyring),
            None,
            true,
        );
        // Act
        let note = places.start_agent().unwrap();
        let put = places.put(STORE, &key(), hold()).unwrap();
        // Assert
        assert_eq!(note, None);
        assert!(runner.ran().is_empty());
        assert_eq!(put.place, Place::Agent);
        assert!(put.idle_until.is_some());
        assert!(keyring.puts().is_empty());
        stopped(&places, agent);
    }
}
