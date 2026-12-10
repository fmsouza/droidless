//! The scratch home every command's tests run in: its directories, config and files, the
//! passphrases the user will type, a system store, a scripted transport and an unlock agent that
//! holds nothing.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_console::{Console, DeveloperRef, ScriptedConsole, SessionFile};
use droidless_core::{Arch, Dirs, Env, Interaction, Messages, Os, OsRandom, Platform, Secret, fs};
use droidless_http::{Method, Response};
use droidless_secrets::{Entry, EntryName, Kind, Metadata, SecretStore, system_adapter};
use droidless_testkit::{
    FakeClock, MemoryStore, RecordingSleeper, ScriptedPassphrase, ScriptedProcessRunner,
    ScriptedTransport, fake_jdk, fake_sdk, service_account_json, tools_pins,
};
use droidless_vault::{KdfParams, VaultDeps, VaultLocation, VaultStore};
use serde_json::Value;
use tempfile::TempDir;

use crate::app::{Io, run_with};
use crate::context::{ConsoleSeam, Seams};

/// The group id a home's runs have: fixed, never the real one (M7b pre-flight 7).
pub(crate) const GROUP: u32 = 4242;
/// The passphrase of the vault `Home::vault` makes.
pub(crate) const PASS: &str = "correct horse";
/// Where every token request goes.
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Cheap to derive, so a test vault opens fast.
const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

/// A scratch home: its directories, the passphrases the user will type, a system store, the
/// transport every request goes to, the sleeper every wait goes to and the runner every child
/// process goes to.
pub(crate) struct Home {
    pub(crate) dir: TempDir,
    pub(crate) env: Env,
    pub(crate) dirs: Dirs,
    pub(crate) user: u32,
    pub(crate) asker: Arc<ScriptedPassphrase>,
    pub(crate) system: Arc<MemoryStore>,
    pub(crate) transport: Arc<ScriptedTransport>,
    pub(crate) sleeper: Arc<RecordingSleeper>,
    /// The runner every child process goes to; [`Home::with_runner`] scripts it.
    pub(crate) runner: Arc<ScriptedProcessRunner>,
    /// What opens the Play Console session; [`Home::with_console`] sets it.
    console: Option<ConsoleSeam>,
}

/// `path` as a resume hint prints it: one POSIX shell word, quoted when it holds a backslash or a
/// space, as a Windows path does.
pub(crate) fn hint(path: &Path) -> String {
    crate::commands::shell_word(&path.display().to_string()).into_owned()
}

/// What a run wrote.
pub(crate) struct Ran {
    pub(crate) code: u8,
    pub(crate) out: String,
    /// What stdout got, byte for byte; `out` is it as text, with bad bytes replaced.
    pub(crate) out_bytes: Vec<u8>,
    pub(crate) messages: String,
}

impl Ran {
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap()
    }

    /// Whether the run was refused as a question it may not ask (exit 23, `[input]`), and not as
    /// a command registered as never prompting.
    pub(crate) fn refused_to_ask(&self) -> bool {
        self.code == 23
            && self.messages.starts_with("[input] ")
            && !self.messages.contains("registered as never prompting")
    }
}

impl Home {
    pub(crate) fn new(answers: &[&str]) -> Self {
        let dir = TempDir::new().unwrap();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let env = Env::from_pairs([
            ("HOME", at("home")),
            ("XDG_CONFIG_HOME", at("config")),
            ("XDG_DATA_HOME", at("data")),
            ("XDG_STATE_HOME", at("state")),
            ("APPDATA", at("appdata")),
            ("LOCALAPPDATA", at("local")),
        ]);
        let dirs = Dirs::from_env(&env).unwrap();
        let user = fs::owner_and_mode(dir.path())
            .unwrap()
            .map_or(0, |(uid, _)| uid);
        Self {
            dir,
            env,
            dirs,
            user,
            asker: Arc::new(ScriptedPassphrase::new(answers.iter().copied())),
            system: Arc::new(MemoryStore::new(system_adapter(Os::current()))),
            transport: Arc::new(ScriptedTransport::new()),
            sleeper: Arc::new(RecordingSleeper::new()),
            runner: Arc::new(ScriptedProcessRunner::new()),
            console: None,
        }
    }

    /// The same home, holding a Play Console session that reaches `console`'s developer, opened
    /// as `console`: clones of it, so the test keeps what the command did.
    pub(crate) fn with_console(self, console: ScriptedConsole) -> Self {
        let developer = Console::developer(&console).to_owned();
        self.with_console_opening(&developer, move || {
            Ok(Box::new(console.clone()) as Box<dyn Console>)
        })
    }

    /// The same home, holding a Play Console session that reaches `developer` (its profile and
    /// its file, signed in on 2023-11-01), opened by `open`.
    pub(crate) fn with_console_opening(
        mut self,
        developer: &str,
        open: impl Fn() -> droidless_core::Result<Box<dyn Console>> + Send + Sync + 'static,
    ) -> Self {
        fs::create_private_dir(&droidless_console::profile_dir(&self.dirs.data)).unwrap();
        let file = SessionFile {
            developers: vec![DeveloperRef {
                id: developer.to_owned(),
                name: String::new(),
            }],
            signed_in: "2023-11-01T00:00:00Z".to_owned(),
            last_worked: None,
        };
        file.write(&self.dirs.data, &OsRandom).unwrap();
        self.console = Some(ConsoleSeam::new(open));
        self
    }

    /// The same home, whose child processes answer from `runner`; `runner` then lists what ran.
    pub(crate) fn with_runner(mut self, runner: ScriptedProcessRunner) -> Self {
        self.runner = Arc::new(runner);
        self
    }

    /// The same home, with `name` set to `value` in the environment.
    pub(crate) fn with_env(mut self, name: &str, value: &str) -> Self {
        let mut pairs: Vec<(String, String)> = self
            .env
            .pairs()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        pairs.push((name.to_owned(), value.to_owned()));
        self.env = Env::from_pairs(pairs);
        self
    }

    /// The same home, whose cache directory is `XDG_CACHE_HOME`, `cache`.
    /// On Windows the cache is `<LOCALAPPDATA>\droidless\cache`, so the cache lands below `cache`.
    pub(crate) fn with_cache_home(mut self, cache: &Path) -> Self {
        let name = if self.env.os() == Os::Windows {
            "LOCALAPPDATA"
        } else {
            "XDG_CACHE_HOME"
        };
        self = self.with_env(name, &cache.display().to_string());
        self.dirs = Dirs::from_env(&self.env).unwrap();
        self
    }

    /// The same home, with an Android SDK at `<home>/sdk` in `ANDROID_HOME` and a JDK 17 at
    /// `<home>/jdk` in `JAVA_HOME`: what a command that builds needs first.
    pub(crate) fn with_tools(self) -> Self {
        let (sdk, jdk) = (self.sdk_dir(), self.dir.path().join("jdk"));
        fake_sdk(&sdk, &["platforms;android-36", "build-tools;36.0.0"]).unwrap();
        fake_jdk(&jdk, "17.0.9").unwrap();
        self.with_env("ANDROID_HOME", &sdk.display().to_string())
            .with_env("JAVA_HOME", &jdk.display().to_string())
    }

    /// The SDK [`Home::with_tools`] makes.
    pub(crate) fn sdk_dir(&self) -> PathBuf {
        self.dir.path().join("sdk")
    }

    /// The same home, with a service account in `DROIDLESS_SERVICE_ACCOUNT` and the answer to
    /// one token request scripted: what a command that calls Play needs first.
    pub(crate) fn with_play(self) -> Self {
        let home = self.with_env(
            "DROIDLESS_SERVICE_ACCOUNT",
            &service_account_json("bot@p1.iam.gserviceaccount.com"),
        );
        home.transport.then_json(
            200,
            serde_json::json!({"access_token": "ya29.play", "expires_in": 3599}),
        );
        home
    }

    /// The same home, whose API credential is a service account in a locked vault that [`PASS`]
    /// opens, and the answer to one token request scripted: what a command that calls Play meets
    /// before the vault is unlocked.
    pub(crate) fn with_locked_play(self) -> Self {
        self.config("secrets:\n  backend: vault\n");
        let vault = self.vault_with(&[PASS, PASS]);
        vault.init().unwrap();
        let email = "bot@p1.iam.gserviceaccount.com";
        let entry = Entry {
            name: EntryName::parse("DROIDLESS_SERVICE_ACCOUNT").unwrap(),
            metadata: Metadata {
                kind: Kind::ServiceAccount,
                developer: None,
                created: 1_700_000_000,
                expires: None,
                fields: BTreeMap::from([("clientEmail".to_owned(), email.to_owned())]),
            },
        };
        vault
            .put(&entry, &Secret::from(service_account_json(email)))
            .unwrap();
        self.transport.then_json(
            200,
            serde_json::json!({"access_token": "ya29.play", "expires_in": 3599}),
        );
        self
    }

    /// Scripts `edits.insert`'s answer: the edit `id`.
    pub(crate) fn edit(&self, id: &str) {
        self.answer(
            200,
            serde_json::json!({"id": id, "expiryTimeSeconds": "1700003600"}),
        );
    }

    /// Scripts the next answer: `status` with `body` as JSON.
    pub(crate) fn answer(&self, status: u16, body: Value) {
        self.transport.then_json(status, body);
    }

    /// Scripts the next answer: `status` with no body, as `edits.delete` answers.
    pub(crate) fn empty(&self, status: u16) {
        self.transport.then(Response {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        });
    }

    /// Scripts the next answer: `status` with `body` as it is, as an image host answers.
    pub(crate) fn bytes(&self, status: u16, body: &[u8]) {
        self.transport.then(Response {
            status,
            headers: Vec::new(),
            body: body.to_vec(),
        });
    }

    /// `<METHOD> <path>[?<query>]` of every request sent so far, but the token requests.
    pub(crate) fn calls(&self) -> Vec<String> {
        self.transport
            .sent()
            .iter()
            .filter(|request| {
                !(request.method == Method::Post && request.url.as_str() == TOKEN_URL)
            })
            .map(|request| {
                let path = request.url.path();
                let method = request.method.as_str();
                match request.url.query() {
                    Some(query) => format!("{method} {path}?{query}"),
                    None => format!("{method} {path}"),
                }
            })
            .collect()
    }

    /// The working directory of each command that ran in one that does not exist: the real
    /// runner cannot start such a command, which the scripted one would answer all the same.
    pub(crate) fn missing_cwds(&self) -> Vec<PathBuf> {
        self.runner
            .ran()
            .into_iter()
            .filter_map(|command| command.cwd)
            .filter(|cwd| !cwd.is_dir())
            .collect()
    }

    /// A file under the scratch home, written with `content`.
    pub(crate) fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The project directory `<home>/project`, with each of `files` written under it (their
    /// directories made).
    pub(crate) fn project(&self, files: &[(&str, &[u8])]) -> PathBuf {
        let root = self.dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        for (name, bytes) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        root
    }

    /// The overlay `<home>/overlays/<name>.yml` holding `yaml`, with each of `files` written
    /// beside it (so `play/...` is the overlay directory's listing). A `source: ../project` in
    /// `yaml` names the project [`Home::project`] makes.
    pub(crate) fn overlay(&self, name: &str, yaml: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let root = self.dir.path().join("overlays");
        std::fs::create_dir_all(&root).unwrap();
        for (file, bytes) in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let path = root.join(format!("{name}.yml"));
        std::fs::write(&path, yaml).unwrap();
        path
    }

    /// The work copy of the overlay named `name`: `<cache>/work/<name>`.
    pub(crate) fn work_copy(&self, name: &str) -> PathBuf {
        self.dirs.cache.join("work").join(name)
    }

    /// The system store holding `s3cret` under each of `names` ([`stored_value`]).
    pub(crate) fn system_with(&self, names: &[&str]) {
        for name in names {
            let entry = Entry {
                name: EntryName::parse(name).unwrap(),
                metadata: Metadata {
                    kind: Kind::Generic,
                    developer: None,
                    created: 1_700_000_000,
                    expires: None,
                    fields: BTreeMap::new(),
                },
            };
            self.system.put(&entry, &stored_value(name)).unwrap();
        }
    }

    pub(crate) fn config(&self, yaml: &str) {
        fs::create_private_dir(&self.dirs.config).unwrap();
        std::fs::write(self.dirs.config.join("config.yml"), yaml).unwrap();
    }

    pub(crate) fn location(&self) -> VaultLocation {
        VaultLocation::from_dirs(&self.dirs)
    }

    /// A vault store that answers with `answers`, apart from the one a run uses.
    pub(crate) fn vault_with(&self, answers: &[&str]) -> VaultStore {
        VaultStore::new(
            self.location(),
            VaultDeps {
                asker: Arc::new(ScriptedPassphrase::new(answers.iter().copied())),
                interaction: Interaction {
                    yes: false,
                    no_input: false,
                    terminal: true,
                },
                cache: None,
                clock: Arc::new(FakeClock::at(
                    UNIX_EPOCH + Duration::from_secs(1_700_000_000),
                )),
                random: Arc::new(OsRandom),
                kdf: KDF,
                user_id: self.user,
            },
        )
    }

    /// A vault holding `s3cret` under each of `names` ([`stored_value`]), made with a passphrase
    /// typed elsewhere.
    pub(crate) fn vault(&self, names: &[&str]) {
        let vault = self.vault_with(&[PASS, PASS]);
        vault.init().unwrap();
        for name in names {
            let fields = BTreeMap::from([("clientEmail".to_owned(), "a@b".to_owned())]);
            let entry = Entry {
                name: EntryName::parse(name).unwrap(),
                metadata: Metadata {
                    kind: Kind::ServiceAccount,
                    developer: name.split_once('@').map(|(_, id)| id.to_owned()),
                    created: 1_700_000_000,
                    expires: None,
                    fields,
                },
            };
            vault.put(&entry, &stored_value(name)).unwrap();
        }
    }

    pub(crate) fn seams(&self) -> Seams {
        Seams {
            clock: Arc::new(FakeClock::at(
                UNIX_EPOCH + Duration::from_secs(1_700_000_000),
            )),
            sleeper: self.sleeper.clone(),
            runner: self.runner.clone(),
            random: Arc::new(OsRandom),
            asker: self.asker.clone(),
            program: Ok(PathBuf::from("droidless")),
            user_id: self.user,
            group_id: GROUP,
            system_store: Some(self.system.clone()),
            holder: Some(Arc::new(Held)),
            pins_callers: || true,
            system_keyring: false,
            transport: Some(self.transport.clone()),
            media_workers: 1,
            // A system droidless builds on, whatever the host: the download tests run on every
            // CI system.
            platform: Platform {
                os: Os::Linux,
                arch: Arch::X86_64,
            },
            sdk_pins: tools_pins,
            console: self.console.clone(),
        }
    }

    pub(crate) fn run(&self, args: &[&str], terminal: bool) -> Ran {
        self.run_typing(args, terminal, "")
    }

    /// Runs each of `commands` at a terminal under `--no-input`, and names each that was not
    /// refused as a question it may not ask, with its exit code and what it said.
    pub(crate) fn not_refused_to_ask(&self, commands: &[&[&str]]) -> Vec<String> {
        commands
            .iter()
            .filter_map(|args| {
                let ran = self.run(&[&["--no-input"], *args].concat(), true);
                (!ran.refused_to_ask()).then(|| format!("{args:?}: {} {}", ran.code, ran.messages))
            })
            .collect()
    }

    /// A run whose standard input holds `typed`.
    pub(crate) fn run_typing(&self, args: &[&str], terminal: bool, typed: &str) -> Ran {
        self.run_seams(args, terminal, typed, self.seams())
    }

    /// A run whose system store is `system` in place of the home's own.
    pub(crate) fn run_against(&self, system: Arc<dyn SecretStore>, args: &[&str]) -> Ran {
        let mut seams = self.seams();
        seams.system_store = Some(system);
        self.run_seams(args, true, "", seams)
    }

    pub(crate) fn run_seams(
        &self,
        args: &[&str],
        terminal: bool,
        typed: &str,
        seams: Seams,
    ) -> Ran {
        let mut argv = vec![OsString::from("droidless")];
        argv.extend(args.iter().map(OsString::from));
        let (messages, captured) = Messages::capture();
        let mut out = Vec::new();
        let mut input = Cursor::new(typed.as_bytes().to_vec());
        let code = run_with(
            argv,
            &self.env,
            seams,
            Io {
                input: &mut input,
                out: &mut out,
                messages,
                terminal,
                stdout_terminal: terminal,
            },
        );
        Ran {
            code,
            out: String::from_utf8_lossy(&out).into_owned(),
            out_bytes: out,
            messages: captured.text(),
        }
    }
}

/// An unlock agent that holds nothing.
#[derive(Debug)]
struct Held;

impl droidless_vault::KeyCache for Held {
    fn get(&self, _: &str) -> droidless_core::Result<Option<Secret>> {
        Ok(None)
    }

    fn put(
        &self,
        store_id: &str,
        _: &Secret,
        _: droidless_vault::Hold,
    ) -> droidless_core::Result<droidless_vault::Held> {
        Ok(droidless_vault::Held {
            store_id: store_id.to_owned(),
            place: droidless_vault::Place::Agent,
            until: 0,
            idle_until: None,
            lease: false,
            granted: true,
        })
    }

    fn forget(&self) -> droidless_core::Result<usize> {
        Ok(0)
    }

    fn held(&self) -> droidless_core::Result<Vec<droidless_vault::Held>> {
        Ok(Vec::new())
    }
}

/// What a test store holds under `name`: `s3cret`, or under a keystore's name the first bytes of a
/// PKCS #12 file and then `s3cret`, as droidless checks a keystore's first bytes before signing.
pub(crate) fn stored_value(name: &str) -> Secret {
    if name.ends_with("KEYSTORE") {
        Secret::new(b"\x30\x82s3cret".to_vec())
    } else {
        Secret::from("s3cret".to_owned())
    }
}
