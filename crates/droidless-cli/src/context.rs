//! One command's context: its environment, directories, config, streams and seams; the secret
//! store it uses, chosen once; and the unlock hint after it. The account half, from the transport
//! to the Play client, is in `context/api.rs`.

mod api;
mod console;

use std::cell::OnceCell;
use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use droidless_agent::{AgentSettings, CacheDeps, Places};
use droidless_core::{
    Backend, Clock, Dirs, Env, Error, Interaction, Messages, Os, OsRandom, OutputMode,
    PassphraseSource, Platform, ProcessRunner, Random, Result, SdkPins, Secret, Sleeper, Stage,
    SystemClock, SystemProcessRunner, ThreadSleeper, TtyPassphrase, Ui, UserConfig,
    licence_declined, licence_needed,
};
use droidless_http::Transport;
use droidless_manifest::{Overlay, ProjectFile, load_overlay, load_project};
use droidless_sdk::{Docker, Pull};
use droidless_secrets::{
    Adapter, Choice, Entry, EntryName, HelperStore, Probe, Resolver, SecretStore, StoreStatus,
    choose, remember, remembered, state_file, system_adapter,
};
use droidless_vault::{KdfParams, KeyCache, VaultDeps, VaultLocation, VaultStore};

use crate::cli::GlobalArgs;
use crate::commands::jdk_major;
use crate::registry::{Prompts, prompts_at};
use crate::settings::Settings;
pub(crate) use api::refuse_non_package;
pub(crate) use console::ConsoleSeam;

const UNLOCK_HINT: &str = "Run droidless unlock to be asked once per terminal.";

/// What a command reaches the system through. Tests replace each one; `system_store` stands for
/// the system's secret store, `holder` for the unlock agent, `pins_callers` and `system_keyring`
/// for the kernel.
#[derive(Debug, Clone)]
pub(crate) struct Seams {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) sleeper: Arc<dyn Sleeper>,
    pub(crate) runner: Arc<dyn ProcessRunner>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) asker: Arc<dyn PassphraseSource>,
    /// The running program, or why it could not be found; [`Context::program`] reports it.
    pub(crate) program: std::result::Result<PathBuf, String>,
    pub(crate) user_id: u32,
    /// The real group id: with `user_id`, whom a Linux build container runs as (M7b D9).
    pub(crate) group_id: u32,
    pub(crate) system_store: Option<Arc<dyn SecretStore>>,
    pub(crate) holder: Option<Arc<dyn KeyCache>>,
    /// Whether the kernel can pin an agent's callers: [`droidless_agent::kernel_pins_callers`].
    pub(crate) pins_callers: fn() -> bool,
    /// Whether an unlock may be held in the real kernel keyring (Linux). Tests say no: a key one
    /// test left there would open another test's vault.
    pub(crate) system_keyring: bool,
    /// The transport every request goes to; `None` is the real one, made when first needed.
    pub(crate) transport: Option<Arc<dyn Transport>>,
    /// How many media groups `store push` uploads at once.
    pub(crate) media_workers: usize,
    /// The system and processor droidless runs on: which tools it downloads, and where it
    /// refuses to build.
    pub(crate) platform: Platform,
    /// The SDK pins of `versions.env`. Tests give pins whose download hash is the fake tools'.
    pub(crate) sdk_pins: fn() -> Result<SdkPins>,
    /// What opens the Play Console session; `None` is the real one, a browser on the profile.
    pub(crate) console: Option<ConsoleSeam>,
}

impl Seams {
    /// The real clock, sleeper, random source and terminal, this program and the real user. On
    /// Unix a tool runs in a session of its own, so it cannot read the terminal, and a timeout
    /// ends it with everything it started, as does droidless being killed while `run` waits for
    /// it (a spawned child, the unlock agent, outlives droidless). A program that cannot be found
    /// fails only where it is used, so `--help` still works.
    pub(crate) fn real(env: &Env) -> Self {
        let runner = SystemProcessRunner::new(env.clone());
        #[cfg(unix)]
        let runner = runner.with_hooks(droidless_core::ProcessHooks {
            pre_spawn: droidless_sys::unix::own_session,
            kill_tree: droidless_sys::unix::kill_group,
            started: droidless_sys::cleanup::watch_group,
            ended: droidless_sys::cleanup::forget_group,
        });
        Self {
            clock: Arc::new(SystemClock),
            sleeper: Arc::new(ThreadSleeper),
            runner: Arc::new(runner),
            random: Arc::new(OsRandom),
            asker: Arc::new(TtyPassphrase),
            program: Env::current_program().map_err(|e| e.cause().to_owned()),
            user_id: droidless_sys::user_id(),
            group_id: droidless_sys::group_id(),
            system_store: None,
            holder: None,
            pins_callers: droidless_agent::kernel_pins_callers,
            system_keyring: true,
            transport: None,
            media_workers: droidless_store::MEDIA_WORKERS,
            platform: Platform::current(),
            sdk_pins: droidless_core::sdk_pins,
            console: None,
        }
    }
}

/// The store chosen for the command, and why.
#[derive(Debug)]
struct Opened {
    store: Arc<dyn SecretStore>,
    choice: Choice,
}

/// One command's context.
pub(crate) struct Context<'a> {
    pub(crate) env: &'a Env,
    pub(crate) dirs: Dirs,
    pub(crate) config: UserConfig,
    pub(crate) ui: Ui<'a>,
    pub(crate) global: &'a GlobalArgs,
    pub(crate) settings: Settings,
    pub(crate) seams: Seams,
    input: &'a mut dyn BufRead,
    /// The command's registry path.
    path: &'static str,
    opened: OnceCell<Opened>,
    vault: OnceCell<Arc<VaultStore>>,
    transport: OnceCell<Arc<dyn Transport>>,
    /// The app the command is for, found on the first call of `require_app`.
    app: OnceCell<String>,
    /// `droidless.yml` of the project, read on the first call of `project_file`.
    project: OnceCell<Option<ProjectFile>>,
    /// The overlay `--config` names, read on the first call of `overlay`.
    overlay: OnceCell<Option<Overlay>>,
    /// Set once Docker was seen to run `linux/amd64` programs (M7b D12): `run --docker` checks
    /// once for its two containers.
    amd64: OnceCell<()>,
    /// The exit code of a command that runs another program and ends with its code.
    pub(crate) exit: u8,
    /// Whether the command opened the Play Console session, so `finish` records that it worked.
    console_opened: bool,
}

impl<'a> Context<'a> {
    /// The context of the command registered at `path`, with the directories `env` names and
    /// the user's config.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the directories cannot be found or the config is not
    /// valid.
    pub(crate) fn new(
        env: &'a Env,
        global: &'a GlobalArgs,
        settings: Settings,
        seams: Seams,
        ui: Ui<'a>,
        input: &'a mut dyn BufRead,
        path: &'static str,
    ) -> Result<Self> {
        let dirs = Dirs::from_env(env)?;
        let config = UserConfig::load(&dirs)?;
        Ok(Self {
            env,
            dirs,
            config,
            ui,
            global,
            settings,
            seams,
            input,
            path,
            opened: OnceCell::new(),
            vault: OnceCell::new(),
            transport: OnceCell::new(),
            app: OnceCell::new(),
            project: OnceCell::new(),
            overlay: OnceCell::new(),
            amd64: OnceCell::new(),
            exit: 0,
            console_opened: false,
        })
    }

    /// Asks for a secret on the terminal, with no echo, through the passphrase seam.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage for a command registered as never prompting, and in the `input`
    /// stage when asking is not allowed.
    pub(crate) fn ask_secret(&self, prompt: &str) -> Result<Secret> {
        may_prompt(self.path)?;
        self.settings
            .interaction
            .passphrase(prompt, &*self.seams.asker)
    }

    /// Asks a yes/no question; see [`Ui::confirm`].
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage for a command registered as never prompting, and in the `input`
    /// stage when asking is not allowed.
    pub(crate) fn confirm(&mut self, question: &str) -> Result<bool> {
        may_prompt(self.path)?;
        self.ui
            .confirm(&self.settings.interaction, question, self.input)
    }

    /// Asks whether the user accepts Google's SDK licences, which only `accepted` (the user's
    /// `--accept-licenses`) or a typed `y` answers: never `--yes`. Under `--json` nothing is
    /// asked, so without `accepted` it is refused.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage for a command registered as never prompting, and in the `input`
    /// stage when the licence is not accepted.
    pub(crate) fn accept_licence(&mut self, question: &str, accepted: bool) -> Result<()> {
        if !accepted {
            may_prompt(self.path)?;
            if self.ui.mode() == OutputMode::Json {
                return Err(licence_needed());
            }
        }
        let interaction = self.settings.interaction;
        if self
            .ui
            .accept_licence(&interaction, question, accepted, self.input)?
        {
            Ok(())
        } else {
            Err(licence_declined())
        }
    }

    /// The command's own input, to its end.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when it cannot be read.
    pub(crate) fn read_input(&mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.input.read_to_end(&mut bytes).map_err(|source| {
            Error::new(Stage::Input, format!("cannot read the input: {source}"))
                .with_fix("check what is piped into droidless")
        })?;
        Ok(bytes)
    }

    /// At most `limit` bytes of the command's own input: what a token on standard input needs,
    /// since [`Context::read_input`] reads to the end first.
    ///
    /// # Errors
    ///
    /// Fails in the `input` stage when it cannot be read.
    pub(crate) fn read_input_up_to(&mut self, limit: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        (&mut *self.input)
            .take(limit)
            .read_to_end(&mut bytes)
            .map_err(|source| {
                Error::new(Stage::Input, format!("cannot read the input: {source}"))
                    .with_fix("check what is piped into droidless")
            })?;
        Ok(bytes)
    }

    /// The developer account: `--developer`, else the `developer` of `droidless.yml`, else the
    /// config's. The file is not read when the flag is given.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `droidless.yml` cannot be read and no `--developer` is
    /// given.
    pub(crate) fn developer(&self) -> Result<Option<&str>> {
        if let Some(developer) = self.global.developer.as_deref() {
            return Ok(Some(developer));
        }
        let from_file = self
            .project_file()?
            .and_then(|file| file.developer.as_deref());
        Ok(from_file.or(self.config.developer.as_deref()))
    }

    /// The overlay `--config` names, read once with the user's home for a leading `~/`; `None`
    /// without `--config`.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the overlay cannot be read or is not valid, or names its
    /// source with `~` and the home is unknown.
    pub(crate) fn overlay(&self) -> Result<Option<&Overlay>> {
        if let Some(overlay) = self.overlay.get() {
            return Ok(overlay.as_ref());
        }
        let loaded = match &self.global.config {
            Some(file) => Some(load_overlay(file, || self.home())?),
            None => None,
        };
        Ok(self.overlay.get_or_init(|| loaded).as_ref())
    }

    /// The overlay's work copy, `<cache>/work/<name>`, where its project is built and which
    /// `prepare` syncs the source to; `None` without `--config`.
    ///
    /// # Errors
    ///
    /// Fails as [`Context::overlay`] does.
    pub(crate) fn work_copy(&self) -> Result<Option<PathBuf>> {
        Ok(self
            .overlay()?
            .map(|overlay| droidless_build::work_copy_path(&self.dirs.cache, &overlay.name)))
    }

    /// The user's home, which a leading `~/` in an overlay's `source` names: `HOME`, and
    /// `USERPROFILE` on Windows.
    fn home(&self) -> Result<PathBuf> {
        let name = if self.env.os() == Os::Windows {
            "USERPROFILE"
        } else {
            "HOME"
        };
        self.env.get(name).map(PathBuf::from).ok_or_else(|| {
            Error::new(Stage::Config, format!("{name} is not set")).with_fix(format!("set {name}"))
        })
    }

    /// The project's `droidless.yml`, read once; with `--config`, the overlay's keys instead,
    /// and a `droidless.yml` in the source is not read. `None` when the project has none.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the file cannot be read or is not valid.
    pub(crate) fn project_file(&self) -> Result<Option<&ProjectFile>> {
        if let Some(overlay) = self.overlay()? {
            return Ok(Some(&overlay.project));
        }
        if let Some(file) = self.project.get() {
            return Ok(file.as_ref());
        }
        let loaded = load_project(&self.project_dir()?)?;
        Ok(self.project.get_or_init(|| loaded).as_ref())
    }

    /// M7b D12, once per command and right after `Docker::require`: on a Linux host that is not
    /// x86-64, fails unless `docker` runs `linux/amd64` programs, before any image is built or
    /// container run. The base it checks with is the one the sign container's image uses for
    /// `droidless.yml`'s `jdk:` (17, or 21 above 17), which `pull` may let Docker pull first; a
    /// `droidless.yml` that cannot be read is reported later, by what reads it.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when Docker cannot run `linux/amd64` programs.
    pub(crate) fn require_amd64(&self, docker: &Docker<'_>, pull: Pull) -> Result<()> {
        if self.amd64.get().is_some() {
            return Ok(());
        }
        let jdk = self.project_file().ok().flatten().and_then(|file| file.jdk);
        docker.require_amd64(self.seams.platform, Some(jdk_major(jdk)), pull, &self.ui)?;
        let _ = self.amd64.set(());
        Ok(())
    }

    /// The store this command uses and why, chosen on the first call. Until something is
    /// remembered, the first entry put in it makes it the remembered store.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the store is closed by `DROIDLESS_NO_SECRET_STORE=1`, the
    /// state file or the vault cannot be read, or the store chosen cannot be opened.
    pub(crate) fn store(&self) -> Result<(Arc<dyn SecretStore>, &Choice)> {
        let opened = match self.opened.get() {
            Some(opened) => opened,
            None => {
                let built = self.choose_store()?;
                self.opened.get_or_init(|| built)
            }
        };
        Ok((Arc::clone(&opened.store), &opened.choice))
    }

    /// The vault, when it is the store chosen: the same instance `store` uses, so the passphrase
    /// is asked once between them. It is the bare vault: an entry put through it is not
    /// remembered, so a command puts entries through `store`.
    ///
    /// # Errors
    ///
    /// Fails as `store` does, and in the `config` stage when another store is chosen.
    pub(crate) fn vault(&self) -> Result<Arc<VaultStore>> {
        let (_, choice) = self.store()?;
        if choice.adapter != Adapter::Vault {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "the secrets are kept in the {} store, not in droidless's encrypted file",
                    choice.adapter.label()
                ),
            )
            .with_fix(
                "use the system's own tool for it, or move the secrets with droidless secrets \
                 migrate --to vault",
            ));
        }
        self.vault_store()
    }

    /// The store of `adapter`, whether or not it is the chosen one. The vault is one instance
    /// for the whole command.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the store is closed by `DROIDLESS_NO_SECRET_STORE=1`,
    /// does not exist on this system or its helper cannot be found.
    pub(crate) fn open(&self, adapter: Adapter) -> Result<Arc<dyn SecretStore>> {
        self.check_open()?;
        match adapter {
            Adapter::Vault => Ok(self.vault_store()?),
            Adapter::Helper => {
                let name = self.config.store.helper.as_deref().ok_or_else(|| {
                    Error::new(Stage::Config, "secrets.helper is not set")
                        .with_fix("set secrets.helper in config.yml to the helper's name")
                })?;
                Ok(Arc::new(HelperStore::new(
                    name,
                    self.env,
                    Arc::clone(&self.seams.runner),
                    self.location().lock(),
                    self.seams.user_id,
                )?))
            }
            Adapter::Keychain | Adapter::CredentialManager | Adapter::SecretService => {
                self.system_store(adapter)
            }
        }
    }

    /// Where an unlock may be held for this command: the holder the seams give, else the
    /// terminal's agent and, on Linux, the kernel keyring.
    pub(crate) fn places(&self) -> Places {
        let unlock = &self.config.unlock;
        let deps = CacheDeps {
            // Unknown, it is empty: `program()` names why, and a command asks it before it starts
            // an agent.
            program: self.seams.program.clone().unwrap_or_default(),
            runner: Arc::clone(&self.seams.runner),
            sleeper: Arc::clone(&self.seams.sleeper),
            clock: Arc::clone(&self.seams.clock),
            settings: AgentSettings {
                maximum: unlock.maximum,
                lock_on_sleep: unlock.lock_on_sleep,
                lock_on_screen_lock: unlock.lock_on_screen_lock,
                lease: false,
            },
            user_id: self.seams.user_id,
        };
        match &self.seams.holder {
            // `places` probes the real kernel keyring when first needed; `places_with` takes the
            // keyring as given (none), and a holder replaces the agent.
            None if self.seams.system_keyring => {
                droidless_agent::places(&self.dirs, self.env, deps)
            }
            holder => droidless_agent::places_with(
                &self.dirs,
                self.env,
                deps,
                None,
                holder.clone(),
                (self.seams.pins_callers)(),
            ),
        }
    }

    /// The running program, to start an agent from. A command calls it before it starts one.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the running program could not be found.
    pub(crate) fn program(&self) -> Result<PathBuf> {
        self.seams.program.clone().map_err(|cause| {
            Error::new(Stage::Run, cause)
                .with_fix("run droidless from a path the system can resolve")
        })
    }

    /// The developer account, which the command needs: `--developer`, else `droidless.yml`'s,
    /// else the config's.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when none names one, and as `developer` does.
    pub(crate) fn require_developer(&self) -> Result<&str> {
        self.developer()?.ok_or_else(|| {
            Error::new(Stage::Usage, "which developer account is this for?")
                .with_fix("pass --developer <id>, or run droidless developer use <id>")
        })
    }

    /// The chosen store, as an account command sees it: every `config` failure of opening or
    /// using it is an `account` failure (ruling 6). Account commands use it, never `store`.
    ///
    /// # Errors
    ///
    /// Fails as `store` does, in the `account` stage.
    pub(crate) fn account_store(&self) -> Result<(Arc<dyn SecretStore>, &Choice)> {
        let (store, choice) = self.store().map_err(account_failure)?;
        Ok((Arc::new(AccountStore(store)), choice))
    }

    /// Finds a secret in the environment, then in the account store.
    pub(crate) fn account_resolver(&self) -> Resolver<'_> {
        Resolver::new(self.env, move || {
            self.account_store().map(|(store, _)| store)
        })
    }

    /// After every command, with its outcome: when the command succeeded and opened the Play
    /// Console session, the time it last worked; the hint to unlock once, when the command
    /// succeeded, the vault asked its passphrase, the command was not `unlock` or `session`,
    /// something here can hold an unlock, and the output is for a person.
    pub(crate) fn finish(&mut self, outcome: &Result<()>) {
        if outcome.is_ok() && self.console_opened {
            // The command did its work; a time that cannot be kept is no reason to fail it.
            let _ = self.console_worked();
        }
        let asked = self.vault.get().is_some_and(|vault| vault.asked());
        if outcome.is_ok()
            && asked
            && !matches!(self.path, "unlock" | "session")
            && self.ui.mode() == OutputMode::Human
            && self.places().none().is_none()
        {
            self.ui.message(UNLOCK_HINT);
        }
    }

    fn choose_store(&self) -> Result<Opened> {
        // Before anything is read or probed: a closed store is not looked at.
        self.check_open()?;
        let held = remembered(&self.dirs)?;
        // `choose` reads the vault only when neither the config nor the state file decides.
        let vault_has_entries = self.config.store.backend == Backend::Auto
            && held.is_none()
            && self.vault_store()?.has_entries()?;
        let probe = |adapter| self.probe(adapter);
        let choice = choose(
            self.config.store.backend,
            self.env.os(),
            held,
            vault_has_entries,
            &state_file(&self.dirs),
            &probe,
        )?;
        if let Some(held) = held
            && held != choice.adapter
            && self.ui.mode() == OutputMode::Human
        {
            self.ui.messages().line(&format!(
                "the entries in the {} store stay there; move them with droidless secrets \
                 migrate --to {}",
                held.label(),
                choice.adapter.label()
            ));
        }
        let store = self.open(choice.adapter)?;
        let store: Arc<dyn SecretStore> = if held.is_none() {
            Arc::new(Remembering {
                store,
                dirs: self.dirs.clone(),
                clock: Arc::clone(&self.seams.clock),
                random: Arc::clone(&self.seams.random),
                messages: self.ui.messages(),
                done: Mutex::new(false),
            })
        } else {
            store
        };
        Ok(Opened { store, choice })
    }

    /// Refuses every store under `DROIDLESS_NO_SECRET_STORE=1`, which droidless gives the tools it
    /// starts: a droidless they run finds no store. A guard against accident, not a boundary.
    fn check_open(&self) -> Result<()> {
        if self.env.no_secret_store() {
            return Err(Error::new(
                Stage::Config,
                "the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1)",
            )
            .with_fix("give the secret in its NAME or NAME_FILE variable"));
        }
        Ok(())
    }

    /// Whether the system's store answers, by its probe: it asks nothing and reads no entry.
    fn probe(&self, adapter: Adapter) -> Probe {
        match self.system_store(adapter).and_then(|store| store.probe()) {
            Ok(()) => Probe::Answers,
            Err(error) => Probe::Absent(error.cause().to_owned()),
        }
    }

    /// The system's store, `adapter`, which must be this system's: the one the seams give, else
    /// the real one.
    fn system_store(&self, adapter: Adapter) -> Result<Arc<dyn SecretStore>> {
        if adapter != system_adapter(self.env.os()) {
            return Err(Error::new(
                Stage::Config,
                format!("the {} store is not this system's", adapter.label()),
            )
            .with_fix(format!(
                "use the {} store, the vault or a helper",
                system_adapter(self.env.os()).label()
            )));
        }
        match &self.seams.system_store {
            Some(store) => Ok(Arc::clone(store)),
            None => Ok(self.real_system_store()),
        }
    }

    #[cfg(target_os = "macos")]
    fn real_system_store(&self) -> Arc<dyn SecretStore> {
        Arc::new(droidless_secrets::KeychainStore::new())
    }

    /// Its writers take the vault's lock.
    #[cfg(windows)]
    fn real_system_store(&self) -> Arc<dyn SecretStore> {
        Arc::new(droidless_secrets::CredentialManagerStore::new(
            self.location().lock(),
            Arc::clone(&self.seams.random),
        ))
    }

    #[cfg(target_os = "linux")]
    fn real_system_store(&self) -> Arc<dyn SecretStore> {
        Arc::new(droidless_secrets::SecretServiceStore::new(
            self.env.clone(),
            self.settings.interaction,
            Arc::clone(&self.seams.clock),
            self.seams.user_id,
        ))
    }

    fn location(&self) -> VaultLocation {
        VaultLocation::from_dirs(&self.dirs)
    }

    /// The command's one vault, made on first use with the places as its key cache. Every
    /// passphrase it asks goes through the registry check first. It is the vault whether or not
    /// it is the store chosen, for a command that creates it as a target.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the store is closed by `DROIDLESS_NO_SECRET_STORE=1`.
    pub(crate) fn vault_store(&self) -> Result<Arc<VaultStore>> {
        self.check_open()?;
        let vault = self.vault.get_or_init(|| {
            let interaction = self.settings.interaction;
            Arc::new(VaultStore::new(
                self.location(),
                VaultDeps {
                    asker: Arc::new(Asker {
                        source: Arc::clone(&self.seams.asker),
                        interaction,
                        path: self.path,
                    }),
                    // `Asker` applies the command's own interaction, after the registry.
                    interaction: Interaction {
                        yes: interaction.yes,
                        no_input: false,
                        terminal: true,
                    },
                    cache: Some(Arc::new(self.places())),
                    clock: Arc::clone(&self.seams.clock),
                    random: Arc::clone(&self.seams.random),
                    kdf: KdfParams::STANDARD,
                    user_id: self.seams.user_id,
                },
            ))
        });
        Ok(Arc::clone(vault))
    }
}

/// Refuses a question from a command registered as never prompting: a programming error.
fn may_prompt(path: &str) -> Result<()> {
    if prompts_at(path) == Prompts::Never {
        return Err(Error::new(
            Stage::Run,
            format!("{path} is registered as never prompting"),
        )
        .with_fix("report this as a bug"));
    }
    Ok(())
}

/// The command's passphrase source: the registry first, then the command's interaction.
#[derive(Debug)]
struct Asker {
    source: Arc<dyn PassphraseSource>,
    interaction: Interaction,
    path: &'static str,
}

impl PassphraseSource for Asker {
    fn read(&self, prompt: &str) -> Result<Secret> {
        may_prompt(self.path)?;
        self.interaction.passphrase(prompt, &*self.source)
    }
}

/// A store that, when nothing is remembered yet, remembers its adapter on the first entry put.
#[derive(Debug)]
struct Remembering {
    store: Arc<dyn SecretStore>,
    dirs: Dirs,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
    /// Where a state file that cannot be written is reported.
    messages: Messages,
    /// Whether this store has looked at the state file after a put.
    done: Mutex<bool>,
}

impl Remembering {
    /// Records the adapter, unless another command has remembered one since this one was chosen.
    fn remember(&self) -> Result<()> {
        if remembered(&self.dirs)?.is_some() {
            return Ok(());
        }
        remember(
            &self.dirs,
            self.store.adapter(),
            self.clock.now(),
            &*self.random,
        )
    }
}

impl SecretStore for Remembering {
    fn adapter(&self) -> Adapter {
        self.store.adapter()
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.store.get(name)
    }

    /// A put that fails remembers nothing. Once the entry is stored the put succeeds: a state
    /// file that cannot be written is reported once, as a message.
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        self.store.put(entry, secret)?;
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        if !*done {
            *done = true;
            if let Err(error) = self.remember() {
                let adapter = self.store.adapter().label();
                self.messages.line(&format!(
                    "the entry is stored, but droidless could not record that the {adapter} \
                     store holds your entries ({}) — make {} writable, or set secrets.backend \
                     in config.yml to {adapter}",
                    error.cause(),
                    state_file(&self.dirs).display(),
                ));
            }
        }
        Ok(())
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.store.remove(name)
    }

    fn list(&self) -> Result<Vec<Entry>> {
        self.store.list()
    }

    fn status(&self) -> Result<StoreStatus> {
        self.store.status()
    }

    fn value_max(&self) -> usize {
        self.store.value_max()
    }

    fn probe(&self) -> Result<()> {
        self.store.probe()
    }
}

/// A `config` failure of the store, as an account command reports it.
fn account_failure(error: Error) -> Error {
    error.restaged(Stage::Config, Stage::Account)
}

/// The chosen store, whose every `config` failure is an `account` failure (ruling 6).
#[derive(Debug)]
struct AccountStore(Arc<dyn SecretStore>);

impl SecretStore for AccountStore {
    fn adapter(&self) -> Adapter {
        self.0.adapter()
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.0.get(name).map_err(account_failure)
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        self.0.put(entry, secret).map_err(account_failure)
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.0.remove(name).map_err(account_failure)
    }

    fn list(&self) -> Result<Vec<Entry>> {
        self.0.list().map_err(account_failure)
    }

    fn status(&self) -> Result<StoreStatus> {
        self.0.status().map_err(account_failure)
    }

    fn value_max(&self) -> usize {
        self.0.value_max()
    }

    fn probe(&self) -> Result<()> {
        self.0.probe().map_err(account_failure)
    }
}

#[cfg(test)]
#[path = "context_test.rs"]
mod tests;
