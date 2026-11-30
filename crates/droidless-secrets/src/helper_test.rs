use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

#[cfg(unix)]
use droidless_core::SystemProcessRunner;
use droidless_core::{
    Child, Command, EnvPolicy, Output, check_run_streams, check_spawn_streams, fs,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;
use crate::contract;
use crate::{Kind, Metadata};

const PROGRAM: &str = if cfg!(windows) {
    "droidless-credential-fake.exe"
} else {
    "droidless-credential-fake"
};

/// A credential helper of Docker's shape, in memory: it keeps one object per `ServerURL`, answers
/// from the queue first when something is queued, and records every command it was given.
#[derive(Debug, Default)]
struct FakeHelper {
    held: Mutex<BTreeMap<String, Value>>,
    queued: Mutex<VecDeque<Output>>,
    ran: Mutex<Vec<Command>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn output(status: i32, stdout: &[u8], stderr: &[u8]) -> Output {
    Output {
        status,
        stdout: Zeroizing::new(stdout.to_vec()),
        stderr: Zeroizing::new(stderr.to_vec()),
    }
}

impl FakeHelper {
    fn queue(&self, answer: Output) {
        lock(&self.queued).push_back(answer);
    }

    fn ran(&self) -> Vec<Command> {
        lock(&self.ran).clone()
    }

    fn answer(&self, verb: &str, stdin: &[u8]) -> Output {
        let mut held = lock(&self.held);
        let request = String::from_utf8_lossy(stdin).to_string();
        match verb {
            "store" => {
                let object: Value = serde_json::from_slice(stdin).unwrap_or(Value::Null);
                let key = object["ServerURL"].as_str().unwrap_or_default().to_string();
                held.insert(key, object);
                output(0, b"", b"")
            }
            "get" => match held.get(&request) {
                Some(object) => output(0, object.to_string().as_bytes(), b""),
                None => output(1, b"credentials not found in native keychain\n", b""),
            },
            "erase" => {
                held.remove(&request);
                output(0, b"", b"")
            }
            "list" => {
                let all: BTreeMap<&String, &Value> =
                    held.iter().map(|(k, v)| (k, &v["Username"])).collect();
                output(0, json!(all).to_string().as_bytes(), b"")
            }
            _ => output(2, b"", b"unknown verb"),
        }
    }
}

impl ProcessRunner for FakeHelper {
    fn run(&self, command: &Command) -> Result<Output> {
        check_run_streams(command)?;
        lock(&self.ran).push(command.clone());
        if let Some(answer) = lock(&self.queued).pop_front() {
            return Ok(answer);
        }
        let verb = command.args.first().map_or("", String::as_str);
        let stdin = command.stdin.as_deref().map_or(&[][..], Vec::as_slice);
        Ok(self.answer(verb, stdin))
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        check_spawn_streams(command)?;
        Err(Error::new(Stage::Run, "the fake helper cannot be spawned"))
    }
}

/// A `bin` directory with a helper file in it, and an environment whose `PATH` is that directory.
// windows: only the Unix tests read `root` (it keeps the directory alive) and `bin`.
#[cfg_attr(not(unix), allow(dead_code))]
struct Install {
    root: TempDir,
    bin: PathBuf,
    env: Env,
    lock: PathBuf,
    user_id: u32,
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

/// A helper file whose content is `script` and whose mode is `file_mode`.
fn install(script: &str, file_mode: u32) -> Install {
    let root = TempDir::new().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    set_mode(&bin, 0o755);
    let program = bin.join(PROGRAM);
    std::fs::write(&program, script).unwrap();
    set_mode(&program, file_mode);
    let env = Env::from_pairs([("PATH", bin.to_str().unwrap())]);
    let user_id = fs::owner_and_mode(root.path())
        .unwrap()
        .map_or(0, |(uid, _)| uid);
    Install {
        lock: root.path().join("locks").join("secrets.lock"),
        root,
        bin,
        env,
        user_id,
    }
}

fn store_over(install: &Install, runner: Arc<dyn ProcessRunner>) -> Result<HelperStore> {
    HelperStore::new(
        "fake",
        &install.env,
        runner,
        install.lock.clone(),
        install.user_id,
    )
}

fn fake_store(install: &Install, helper: &Arc<FakeHelper>) -> HelperStore {
    store_over(install, helper.clone()).unwrap()
}

fn entry(name: &str, created: u64) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: None,
            created,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

#[test]
fn contract_passes_when_run_against_a_helper() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    contract::run(&store);
    // Assert
    assert!(store.list().unwrap().is_empty());
}

/// A helper in POSIX sh that keeps one file per name under `$HOME/store`: the whole `store`
/// request is the file, `get` gives it back, and `list` cuts the pair out of each.
#[cfg(unix)]
const SH_HELPER: &str = r#"#!/bin/sh
d="$HOME/store"; mkdir -p "$d"
case "$1" in
store) j=$(cat); k=$(printf %s "$j" | sed 's/^{"ServerURL":"\([^"]*\)".*/\1/'); printf %s "$j" > "$d/$k" ;;
get) k=$(cat)
  [ -f "$d/$k" ] || { echo "credentials not found in native keychain"; exit 1; }
  cat "$d/$k" ;;
erase) k=$(cat); rm -f "${d:?}/${k:?}" ;;
list) printf '{'; s=
  for f in "$d"/*; do
    [ -f "$f" ] || continue
    printf %s "$s"; sed 's/^{"ServerURL":\("[^"]*"\),"Username":\(".*"\),"Secret":".*}$/\1:\2/' "$f"; s=,
  done; printf '}' ;;
esac
"#;

#[cfg(unix)]
#[test]
fn contract_passes_when_run_against_a_real_shell_helper() {
    // Arrange
    let mut install = install(SH_HELPER, 0o755);
    let home = install.root.path().join("home");
    let path = format!("{}:/usr/bin:/bin", install.bin.display());
    install.env = Env::from_pairs([("PATH", path.as_str()), ("HOME", home.to_str().unwrap())]);
    let runner = Arc::new(SystemProcessRunner::new(install.env.clone()));
    let store = store_over(&install, runner).unwrap();
    // Act
    contract::run(&store);
    // Assert
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn put_sends_the_value_as_base64_on_stdin_only_when_storing() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    store
        .put(&entry("A@1", 5), &Secret::new(vec![0, 1, 255]))
        .unwrap();
    // Assert
    let ran = helper.ran();
    let command = ran.last().unwrap();
    assert_eq!(command.args, ["store"]);
    let stdin = String::from_utf8(command.stdin.as_deref().unwrap().to_vec()).unwrap();
    assert!(stdin.contains(r#""ServerURL":"droidless:A@1""#));
    assert!(stdin.contains(r#""Secret":"b64:AAH/""#));
    assert!(command.args.iter().all(|arg| !arg.contains("AAH/")));
    assert!(command.env.iter().all(|(_, value)| !value.contains("AAH/")));
}

#[test]
fn get_is_none_when_the_helper_says_not_found() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    helper.queue(output(
        1,
        b"credentials not found in native keychain\n",
        b"",
    ));
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    let found = store.get(&EntryName::parse("A@1").unwrap()).unwrap();
    // Assert
    assert!(found.is_none());
}

#[test]
fn get_is_a_config_error_that_quotes_nothing_when_the_helper_fails() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    helper.queue(output(2, b"", b"leak s3cret"));
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    let error = store.get(&EntryName::parse("A@1").unwrap()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    let text = error.to_string();
    assert!(!text.contains("s3cret"), "{text}");
    assert!(text.contains("exit 2"), "{text}");
    assert!(
        text.contains("the helper droidless-credential-fake failed (get, exit 2)"),
        "{text}"
    );
}

#[test]
fn get_is_a_config_error_when_the_secret_has_no_b64_prefix() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let description = entry("A@1", 5).metadata.describe();
    let answer = json!({"ServerURL": "droidless:A@1", "Username": description, "Secret": "AAH/"});
    helper.queue(output(0, answer.to_string().as_bytes(), b""));
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    let error = store.get(&EntryName::parse("A@1").unwrap()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(!error.to_string().contains("AAH/"));
}

#[test]
fn list_ignores_other_programs_when_the_helper_holds_more() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let description = entry("A@1", 5).metadata.describe();
    let held = json!({
        "https://registry.example.com": "someone",
        "xless:ASC_KEY": "{}",
        "droidless:A@1": description,
    });
    helper.queue(output(0, held.to_string().as_bytes(), b""));
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    let listed = store.list().unwrap();
    // Assert
    assert_eq!(listed, [entry("A@1", 5)]);
}

#[cfg(unix)]
#[test]
fn new_is_a_config_error_when_the_helper_is_group_writable() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o775);
    // Act
    let error = store_over(&install, helper).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(
        error.to_string().contains("can be changed by others"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn new_is_a_config_error_when_the_helper_directory_is_group_writable() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o755);
    set_mode(&install.bin, 0o775);
    // Act
    let error = store_over(&install, helper).unwrap_err();
    // Assert
    assert!(
        error.to_string().contains("can be changed by others"),
        "{error}"
    );
}

#[test]
fn new_is_a_config_error_when_the_helper_is_not_on_path() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let mut install = install("#!/bin/sh\n", 0o755);
    install.env = Env::from_pairs([("PATH", "relative/bin")]);
    // Act
    let error = store_over(&install, helper).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(
        error
            .to_string()
            .contains("droidless-credential-fake is not on PATH"),
        "{error}"
    );
}

#[test]
fn the_helper_gets_a_cut_down_environment_and_a_timeout_when_it_runs() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    store.list().unwrap();
    // Assert
    let ran = helper.ran();
    let command = ran.first().unwrap();
    let wanted: Vec<String> = [
        "HOME",
        "PATH",
        "LANG",
        "LC_*",
        "XDG_*",
        "DBUS_SESSION_BUS_ADDRESS",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "GNUPGHOME",
        "GPG_TTY",
        "PASSWORD_STORE_*",
        "TMPDIR",
        "TERM",
        "TZ",
        "USER",
        "LOGNAME",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(command.env_policy, EnvPolicy::Only(wanted));
    assert_eq!(command.timeout, Some(Duration::from_secs(120)));
}

/// Another `root/links` directory whose only entry is a symlink to the helper in `root/bin`;
/// `PATH` is the links directory. `target_dir_mode` is the mode of the target's directory.
#[cfg(unix)]
fn linked(file_mode: u32, target_dir_mode: u32) -> Install {
    let mut install = install("#!/bin/sh\n", file_mode);
    let links = install.root.path().join("links");
    std::fs::create_dir(&links).unwrap();
    set_mode(&links, 0o755);
    std::os::unix::fs::symlink(install.bin.join(PROGRAM), links.join(PROGRAM)).unwrap();
    set_mode(&install.bin, target_dir_mode);
    install.env = Env::from_pairs([("PATH", links.to_str().unwrap())]);
    install
}

#[cfg(unix)]
#[test]
fn new_runs_the_resolved_target_when_the_helper_is_a_symlink_to_a_safe_file() {
    // Arrange
    let install = linked(0o755, 0o755);
    let helper = Arc::new(FakeHelper::default());
    let target = std::fs::canonicalize(install.bin.join(PROGRAM)).unwrap();
    let store = fake_store(&install, &helper);
    // Act
    store.list().unwrap();
    // Assert
    assert_eq!(helper.ran()[0].program, target.to_str().unwrap());
}

#[cfg(unix)]
#[test]
fn new_is_a_config_error_naming_the_target_when_the_link_points_at_a_writable_file() {
    // Arrange
    let install = linked(0o757, 0o755);
    let target = std::fs::canonicalize(install.bin.join(PROGRAM)).unwrap();
    // Act
    let error = store_over(&install, Arc::new(FakeHelper::default())).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.contains("can be changed by others"), "{text}");
    assert!(text.contains(target.to_str().unwrap()), "{text}");
}

#[cfg(unix)]
#[test]
fn new_is_a_config_error_when_the_link_points_into_a_group_writable_directory() {
    // Arrange
    let install = linked(0o755, 0o775);
    // Act
    let error = store_over(&install, Arc::new(FakeHelper::default())).unwrap_err();
    // Assert
    assert!(
        error.to_string().contains("can be changed by others"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn new_finds_the_helper_when_the_path_directory_is_a_symlink_to_a_safe_directory() {
    // Arrange
    let mut install = install("#!/bin/sh\n", 0o755);
    let alias = install.root.path().join("alias");
    std::os::unix::fs::symlink(&install.bin, &alias).unwrap();
    install.env = Env::from_pairs([("PATH", alias.to_str().unwrap())]);
    // Act
    let store = store_over(&install, Arc::new(FakeHelper::default()));
    // Assert
    assert!(store.is_ok());
}

#[cfg(unix)]
#[test]
fn new_is_a_config_error_when_the_link_is_dangling() {
    // Arrange
    let install = linked(0o755, 0o755);
    std::fs::remove_file(install.bin.join(PROGRAM)).unwrap();
    // Act
    let error = store_over(&install, Arc::new(FakeHelper::default())).unwrap_err();
    // Assert
    assert!(error.to_string().contains("is not on PATH"), "{error}");
}

#[cfg(unix)]
#[test]
fn new_skips_a_directory_and_a_plain_file_when_a_later_path_entry_has_the_helper() {
    // Arrange
    let mut install = install("#!/bin/sh\n", 0o755);
    let root = install.root.path();
    let (plain, directory) = (root.join("plain"), root.join("directory"));
    std::fs::create_dir(&plain).unwrap();
    std::fs::write(plain.join(PROGRAM), "#!/bin/sh\n").unwrap();
    set_mode(&plain.join(PROGRAM), 0o644);
    std::fs::create_dir_all(directory.join(PROGRAM)).unwrap();
    let path = format!(
        "{}:{}:{}",
        plain.display(),
        directory.display(),
        install.bin.display()
    );
    install.env = Env::from_pairs([("PATH", path.as_str())]);
    let helper = Arc::new(FakeHelper::default());
    let store = fake_store(&install, &helper);
    // Act
    store.list().unwrap();
    // Assert
    let wanted = std::fs::canonicalize(install.bin.join(PROGRAM)).unwrap();
    assert_eq!(helper.ran()[0].program, wanted.to_str().unwrap());
}

#[cfg(unix)]
#[test]
fn new_runs_the_first_helper_when_two_path_directories_both_have_one() {
    // Arrange
    let mut install = install("#!/bin/sh\n", 0o755);
    let second = install.root.path().join("second");
    std::fs::create_dir(&second).unwrap();
    set_mode(&second, 0o755);
    std::fs::write(second.join(PROGRAM), "#!/bin/sh\n").unwrap();
    set_mode(&second.join(PROGRAM), 0o755);
    let path = format!("{}:{}", install.bin.display(), second.display());
    install.env = Env::from_pairs([("PATH", path.as_str())]);
    let helper = Arc::new(FakeHelper::default());
    let store = fake_store(&install, &helper);
    // Act
    store.list().unwrap();
    // Assert
    let wanted = std::fs::canonicalize(install.bin.join(PROGRAM)).unwrap();
    assert_eq!(helper.ran()[0].program, wanted.to_str().unwrap());
}

#[test]
fn get_is_a_config_error_that_quotes_nothing_when_the_description_does_not_parse() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let description =
        r#"{"created":1,"developer":null,"expires":null,"fields":{},"kind":"s3cret"}"#;
    let answer =
        json!({"ServerURL": "droidless:A@1", "Username": description, "Secret": "b64:AAH/"});
    helper.queue(output(0, answer.to_string().as_bytes(), b""));
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    // Act
    let error = store.get(&EntryName::parse("A@1").unwrap()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(!error.to_string().contains("s3cret"), "{error}");
}

#[test]
fn put_and_list_keep_the_description_when_it_has_quotes_backslashes_and_controls() {
    // Arrange
    let helper = Arc::new(FakeHelper::default());
    let install = install("#!/bin/sh\n", 0o755);
    let store = fake_store(&install, &helper);
    let mut awkward = entry("A@1", 5);
    awkward.metadata.fields =
        BTreeMap::from([("k\"\\".to_string(), "say \"hi\"\\ \u{1}\t\n".to_string())]);
    // Act
    store.put(&awkward, &Secret::new(vec![1])).unwrap();
    let listed = store.list().unwrap();
    // Assert
    assert_eq!(listed, [awkward.clone()]);
    assert_eq!(listed[0].metadata.describe(), awkward.metadata.describe());
}
