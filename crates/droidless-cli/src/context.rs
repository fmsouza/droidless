//! One command's context: its environment, directories, config, streams and seams; the secret
//! store it uses, chosen once; and the unlock hint after it.

use std::cell::OnceCell;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use droidless_agent::{AgentSettings, CacheDeps, Places};
use droidless_core::{
    Backend, Clock, Dirs, Env, Error, Interaction, Messages, OsRandom, OutputMode,
    PassphraseSource, ProcessRunner, Random, Result, Secret, Sleeper, Stage, SystemClock,
    SystemProcessRunner, ThreadSleeper, TtyPassphrase, Ui, UserConfig,
};
use droidless_google_auth::{
    ApiClient, Chosen, Found, Origin, SERVICE_ACCOUNT, api_credential, person,
};
use droidless_http::{Hosts, Retrying, Traced, Transport, UreqTransport};
use droidless_secrets::{
    Adapter, Choice, Entry, EntryName, HelperStore, Probe, Resolver, SecretStore, Source,
    StoreStatus, choose, remember, remembered, state_file, system_adapter,
};
use droidless_vault::{KdfParams, KeyCache, VaultDeps, VaultLocation, VaultStore};

use crate::cli::GlobalArgs;
use crate::registry::{Prompts, prompts_at};
use crate::settings::Settings;

const UNLOCK_HINT: &str = "Run droidless unlock to be asked once per terminal.";
const USER_AGENT: &str = concat!("droidless/", env!("CARGO_PKG_VERSION"));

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
    pub(crate) system_store: Option<Arc<dyn SecretStore>>,
    pub(crate) holder: Option<Arc<dyn KeyCache>>,
    /// Whether the kernel can pin an agent's callers: [`droidless_agent::kernel_pins_callers`].
    pub(crate) pins_callers: fn() -> bool,
    /// Whether an unlock may be held in the real kernel keyring (Linux). Tests say no: a key one
    /// test left there would open another test's vault.
    pub(crate) system_keyring: bool,
    /// The transport every request goes to; `None` is the real one, made when first needed.
    pub(crate) transport: Option<Arc<dyn Transport>>,
}

impl Seams {
    /// The real clock, sleeper, random source and terminal, this program and the real user. On
    /// Unix a tool runs in a session of its own, so it cannot read the terminal, and a timeout
    /// ends it with everything it started. A program that cannot be found fails only where it is
    /// used, so `--help` still works.
    pub(crate) fn real(env: &Env) -> Self {
        let runner = SystemProcessRunner::new(env.clone());
        #[cfg(unix)]
        let runner = runner.with_hooks(droidless_core::ProcessHooks {
            pre_spawn: droidless_sys::unix::own_session,
            kill_tree: droidless_sys::unix::kill_group,
        });
        Self {
            clock: Arc::new(SystemClock),
            sleeper: Arc::new(ThreadSleeper),
            runner: Arc::new(runner),
            random: Arc::new(OsRandom),
            asker: Arc::new(TtyPassphrase),
            program: Env::current_program().map_err(|e| e.cause().to_owned()),
            user_id: droidless_sys::user_id(),
            system_store: None,
            holder: None,
            pins_callers: droidless_agent::kernel_pins_callers,
            system_keyring: true,
            transport: None,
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
    /// The exit code of a command that runs another program and ends with its code.
    pub(crate) exit: u8,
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
            exit: 0,
        })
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

    /// The developer account: `--developer`, else the config's.
    pub(crate) fn developer(&self) -> Option<&str> {
        self.global
            .developer
            .as_deref()
            .or(self.config.developer.as_deref())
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

    /// The developer account, which the command needs: `--developer`, else the config's.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when neither names one.
    pub(crate) fn require_developer(&self) -> Result<&str> {
        self.developer().ok_or_else(|| {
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

    /// The command's transport, made on the first call: the seams' or the real one; under
    /// `--verbose` it traces every attempt to the messages; the real one is retried.
    ///
    /// # Errors
    ///
    /// Fails when the hosts cannot be read from the environment.
    pub(crate) fn transport(&self) -> Result<Arc<dyn Transport>> {
        if let Some(built) = self.transport.get() {
            return Ok(Arc::clone(built));
        }
        let built = self.build_transport()?;
        Ok(Arc::clone(self.transport.get_or_init(|| built)))
    }

    /// The credential of the API calls, and where it came from; see [`api_credential`].
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when there is none or the store cannot be read, and in the
    /// `config` stage when it is not a credential droidless uses.
    pub(crate) fn credential(&self) -> Result<Chosen> {
        let developer = self.developer();
        let resolver = self.account_resolver();
        let lookup = || -> Result<Option<Found>> {
            let Some(resolved) = resolver.resolve(SERVICE_ACCOUNT, developer)? else {
                return Ok(None);
            };
            let origin = match resolved.source {
                Source::Env(_) => Origin::Environment,
                Source::File(_) => Origin::File,
                Source::Store(_) => Origin::Store,
            };
            Ok(Some(Found {
                json: resolved.secret,
                origin,
            }))
        };
        api_credential(
            self.env,
            developer,
            &lookup,
            self.transport()?,
            Arc::clone(&self.seams.clock),
            Arc::clone(&self.seams.random),
        )
    }

    /// The client of the API calls, with the credential of this developer.
    ///
    /// # Errors
    ///
    /// Fails as `credential` does.
    pub(crate) fn api(&self) -> Result<ApiClient> {
        let chosen = self.credential()?;
        Ok(ApiClient::new(
            self.transport()?,
            chosen.source,
            Arc::clone(&self.seams.clock),
        ))
    }

    /// A client with the Google Cloud login of the person at this machine, when there is one.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the login file is not one droidless reads.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the cloud bootstrap of a later task calls it")
    )]
    pub(crate) fn cloud_login(&self) -> Result<Option<ApiClient>> {
        let transport = self.transport()?;
        let clock = Arc::clone(&self.seams.clock);
        let login = person(
            self.env,
            Arc::clone(&transport),
            Arc::clone(&clock),
            Arc::clone(&self.seams.random),
        )?;
        Ok(login.map(|source| ApiClient::new(transport, source, clock)))
    }

    fn build_transport(&self) -> Result<Arc<dyn Transport>> {
        let (base, real): (Arc<dyn Transport>, bool) = match &self.seams.transport {
            Some(seam) => (Arc::clone(seam), false),
            None => (
                Arc::new(UreqTransport::new(Hosts::from_env(self.env)?, USER_AGENT)),
                true,
            ),
        };
        let base: Arc<dyn Transport> = if self.settings.verbose {
            Arc::new(Traced::new(
                base,
                Arc::new(self.ui.messages()),
                Arc::clone(&self.seams.clock),
            ))
        } else {
            base
        };
        // A test's script answers once: retrying it would eat the next answer.
        if real {
            Ok(Arc::new(Retrying::new(
                base,
                Arc::clone(&self.seams.sleeper),
            )))
        } else {
            Ok(base)
        }
    }

    /// After every command, with its outcome: the hint to unlock once, when the command
    /// succeeded, the vault asked its passphrase, the command was not `unlock` or `session`,
    /// something here can hold an unlock, and the output is for a person.
    pub(crate) fn finish(&mut self, outcome: &Result<()>) {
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
