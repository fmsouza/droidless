//! One command's context: its environment, directories, config, streams and seams; the secret
//! store it uses, chosen once; and the unlock hint after it.

use std::cell::OnceCell;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use droidless_agent::{AgentSettings, CacheDeps, Places};
use droidless_core::{
    Backend, Clock, Dirs, Env, Error, Interaction, OsRandom, OutputMode, PassphraseSource,
    ProcessRunner, Random, Result, Secret, Sleeper, Stage, SystemClock, SystemProcessRunner,
    ThreadSleeper, TtyPassphrase, Ui, UserConfig,
};
use droidless_secrets::{
    Adapter, Choice, Entry, EntryName, HelperStore, Probe, Resolver, SecretStore, StoreStatus,
    choose, remember, remembered, state_file, system_adapter,
};
use droidless_vault::{KdfParams, KeyCache, VaultDeps, VaultLocation, VaultStore};

use crate::cli::GlobalArgs;
use crate::registry::{Prompts, prompts_at};
use crate::settings::Settings;

const UNLOCK_HINT: &str = "Run droidless unlock to be asked once per terminal.";

/// What a command reaches the system through. Tests replace each one; `system_store` stands for
/// the system's secret store and `holder` for the unlock agent.
#[derive(Debug, Clone)]
pub(crate) struct Seams {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) sleeper: Arc<dyn Sleeper>,
    pub(crate) runner: Arc<dyn ProcessRunner>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) asker: Arc<dyn PassphraseSource>,
    pub(crate) program: PathBuf,
    pub(crate) user_id: u32,
    pub(crate) system_store: Option<Arc<dyn SecretStore>>,
    pub(crate) holder: Option<Arc<dyn KeyCache>>,
}

impl Seams {
    /// The real clock, sleeper, random source and terminal, this program and the real user. On
    /// Unix a tool runs in a session of its own, so it cannot read the terminal, and a timeout
    /// ends it with everything it started.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the running program cannot be found.
    pub(crate) fn real(env: &Env) -> Result<Self> {
        let runner = SystemProcessRunner::new(env.clone());
        #[cfg(unix)]
        let runner = runner.with_hooks(droidless_core::ProcessHooks {
            pre_spawn: droidless_sys::unix::own_session,
            kill_tree: droidless_sys::unix::kill_group,
        });
        Ok(Self {
            clock: Arc::new(SystemClock),
            sleeper: Arc::new(ThreadSleeper),
            runner: Arc::new(runner),
            random: Arc::new(OsRandom),
            asker: Arc::new(TtyPassphrase),
            program: Env::current_program()?,
            user_id: droidless_sys::user_id(),
            system_store: None,
            holder: None,
        })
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
    /// Fails in the `config` stage when the state file or the vault cannot be read, or the store
    /// chosen cannot be opened.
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
    /// is asked once between them.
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
        Ok(self.vault_store())
    }

    /// The store of `adapter`, whether or not it is the chosen one. The vault is one instance
    /// for the whole command.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the store does not exist on this system or its helper
    /// cannot be found.
    pub(crate) fn open(&self, adapter: Adapter) -> Result<Arc<dyn SecretStore>> {
        match adapter {
            Adapter::Vault => Ok(self.vault_store()),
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
            program: self.seams.program.clone(),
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
            // `places` probes the real kernel keyring when first needed; `places_with` would take
            // the keyring as given, and the holder replaces the agent.
            None => droidless_agent::places(&self.dirs, self.env, deps),
            Some(holder) => droidless_agent::places_with(
                &self.dirs,
                self.env,
                deps,
                None,
                Some(Arc::clone(holder)),
            ),
        }
    }

    /// Finds a secret in the environment, then in the chosen store.
    pub(crate) fn resolver(&self) -> Resolver<'_> {
        Resolver::new(self.env, move || self.store().map(|(store, _)| store))
    }

    /// After every command: the hint to unlock once, when the vault asked its passphrase, the
    /// command was not `unlock` or `session`, something here can hold an unlock, and the output
    /// is for a person.
    pub(crate) fn finish(&mut self) {
        let asked = self.vault.get().is_some_and(|vault| vault.asked());
        if asked
            && !matches!(self.path, "unlock" | "session")
            && self.ui.mode() == OutputMode::Human
            && self.places().none().is_none()
        {
            self.ui.message(UNLOCK_HINT);
        }
    }

    fn choose_store(&self) -> Result<Opened> {
        let held = remembered(&self.dirs)?;
        // `choose` reads the vault only when neither the config nor the state file decides.
        let vault_has_entries = self.config.store.backend == Backend::Auto
            && held.is_none()
            && self.vault_store().has_entries()?;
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
                done: Mutex::new(false),
            })
        } else {
            store
        };
        Ok(Opened { store, choice })
    }

    /// Whether the system's store answers: its status says it is available.
    fn probe(&self, adapter: Adapter) -> Probe {
        match self.system_store(adapter).and_then(|store| store.status()) {
            Ok(status) if status.available => Probe::Answers,
            Ok(status) if status.detail.is_empty() => {
                Probe::Absent(format!("the {} store does not answer", adapter.label()))
            }
            Ok(status) => Probe::Absent(status.detail),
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
        ))
    }

    fn location(&self) -> VaultLocation {
        VaultLocation::from_dirs(&self.dirs)
    }

    /// The command's one vault, made on first use with the places as its key cache. Every
    /// passphrase it asks goes through the registry check first.
    fn vault_store(&self) -> Arc<VaultStore> {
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
        Arc::clone(vault)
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
    /// Whether this store has looked at the state file after a put.
    done: Mutex<bool>,
}

impl SecretStore for Remembering {
    fn adapter(&self) -> Adapter {
        self.store.adapter()
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.store.get(name)
    }

    /// A put that fails remembers nothing.
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        self.store.put(entry, secret)?;
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        if !*done {
            // Another command may have remembered a store since this one was chosen.
            if remembered(&self.dirs)?.is_none() {
                remember(
                    &self.dirs,
                    self.store.adapter(),
                    self.clock.now(),
                    &*self.random,
                )?;
            }
            *done = true;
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
}

#[cfg(test)]
#[path = "context_test.rs"]
mod tests;
