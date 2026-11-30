//! Where an unlock is held, and why. `Places` routes the vault's unlock to the unlock agent, or,
//! where the agent cannot run, to the Linux kernel keyring, which is weaker: every process of the
//! login session can read it, and it ends the unlock after an hour at most and cannot end it on
//! idle time. A command that must say so gets the reason from `start_agent`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use droidless_core::{Clock, Dirs, Env, Error, ProcessRunner, Result, Secret, Sleeper, Stage};
use droidless_vault::{Held, Hold, KeyCache};

use crate::client::AgentClient;
use crate::endpoint::Endpoint;
use crate::launch::{Launch, start_with};
use crate::state::AgentSettings;
use crate::stream::{UNPINNED, kernel_pins_callers};

/// Why nothing is held when build tools run.
const BUILD_TOOLS: &str = "build tools hold nothing";
const NOT_RUNNING: &str = "the unlock agent is not running";

/// What starting the terminal's agent needs.
#[derive(Debug, Clone)]
pub struct CacheDeps {
    pub program: PathBuf,
    pub runner: Arc<dyn ProcessRunner>,
    pub sleeper: Arc<dyn Sleeper>,
    pub clock: Arc<dyn Clock>,
    pub settings: AgentSettings,
    pub user_id: u32,
}

/// The places an unlock may be held in here, and the reason when an agent is not one of them.
#[derive(Debug)]
pub struct Places {
    /// The terminal's agent or the session's lease.
    agent: Option<AgentClient>,
    /// Where the agent's directory is, when the agent may be started.
    endpoint: Option<Endpoint>,
    keyring: Keyring,
    /// Takes the agent's role: nothing is started, and every call goes to it.
    holder: Option<Arc<dyn KeyCache>>,
    /// The agent is the session's lease: it is used whether or not it answers, and never started.
    lease: bool,
    /// Why no agent can run here; empty when one can.
    why_not: String,
    deps: CacheDeps,
}

/// The kernel keyring: given, or the system's, asked once when first needed.
#[derive(Debug)]
enum Keyring {
    Given(Option<Arc<dyn KeyCache>>),
    System(OnceLock<Option<Arc<dyn KeyCache>>>),
}

/// The places for this run, from the environment and the system. On Linux the kernel keyring is
/// one of them when the kernel lets this process use it.
#[must_use]
pub fn places(dirs: &Dirs, env: &Env, deps: CacheDeps) -> Places {
    build(
        dirs,
        env,
        deps,
        Keyring::System(OnceLock::new()),
        None,
        kernel_pins_callers(),
    )
}

/// `places` with the kernel keyring, a holder that takes the agent's role, and whether the kernel
/// can pin the agent's callers ([`kernel_pins_callers`] outside tests) given.
#[must_use]
pub fn places_with(
    dirs: &Dirs,
    env: &Env,
    deps: CacheDeps,
    keyring: Option<Arc<dyn KeyCache>>,
    holder: Option<Arc<dyn KeyCache>>,
    pinned: bool,
) -> Places {
    places_pinned(dirs, env, deps, keyring, holder, pinned)
}

/// `places_with`, with the kernel's answer to whether it can pin callers given: tests choose it.
pub(crate) fn places_pinned(
    dirs: &Dirs,
    env: &Env,
    deps: CacheDeps,
    keyring: Option<Arc<dyn KeyCache>>,
    holder: Option<Arc<dyn KeyCache>>,
    pinned: bool,
) -> Places {
    build(dirs, env, deps, Keyring::Given(keyring), holder, pinned)
}

fn build(
    dirs: &Dirs,
    env: &Env,
    deps: CacheDeps,
    keyring: Keyring,
    holder: Option<Arc<dyn KeyCache>>,
    pinned: bool,
) -> Places {
    let mut places = Places {
        agent: None,
        endpoint: None,
        keyring,
        holder,
        lease: false,
        why_not: String::new(),
        deps,
    };
    if env.no_secret_store() {
        places.keyring = Keyring::Given(None);
        places.holder = None;
        BUILD_TOOLS.clone_into(&mut places.why_not);
    } else if let Some(lease) = Endpoint::from_session_variable(env) {
        places.keyring = Keyring::Given(None);
        places.agent = Some(AgentClient::new(lease, places.deps.user_id));
        places.lease = true;
    } else if places.holder.is_some() {
        // The holder is the agent; there is nothing to start.
    } else if !pinned {
        UNPINNED.clone_into(&mut places.why_not);
    } else {
        match Endpoint::terminal_unprepared(dirs, places.deps.user_id) {
            Ok(endpoint) => {
                places.agent = Some(AgentClient::new(endpoint.clone(), places.deps.user_id));
                places.endpoint = Some(endpoint);
            }
            Err(e) => places.why_not = e.cause().to_string(),
        }
    }
    places
}

impl Places {
    /// Why nothing can be held here: no agent can run and there is no keyring.
    #[must_use]
    pub fn none(&self) -> Option<&str> {
        let nowhere = self.agent.is_none() && self.keyring().is_none() && self.holder.is_none();
        (nowhere && !self.why_not.is_empty()).then_some(self.why_not.as_str())
    }

    /// Starts the terminal's agent, for `unlock`. `Ok(Some(note))` when the kernel keyring holds
    /// the unlock instead: the agent's directory cannot be made, it does not start, or it does not
    /// answer within its 5 s. The note says why, for the command to show.
    pub fn start_agent(&mut self) -> Result<Option<String>> {
        if self.holder.is_some() || self.lease {
            return Ok(None);
        }
        let why = match self.endpoint.clone() {
            None => self.why_not.clone(),
            Some(endpoint) => match endpoint.prepare(self.deps.user_id) {
                Err(e) => e.cause().to_string(),
                Ok(()) => {
                    let launch = Launch {
                        settings: self.deps.settings,
                        program: &self.deps.program,
                        runner: self.deps.runner.as_ref(),
                        sleeper: self.deps.sleeper.as_ref(),
                        clock: self.deps.clock.as_ref(),
                        user_id: self.deps.user_id,
                        pinned: true,
                    };
                    match start_with(&endpoint, &launch) {
                        Ok(client) => {
                            self.agent = Some(client);
                            return Ok(None);
                        }
                        Err(e) => e.cause().to_string(),
                    }
                }
            },
        };
        if self.keyring().is_some() {
            Ok(Some(format!(
                "the unlock agent cannot run here ({why}); the kernel keyring holds the unlock \
                 for an hour at most, and idle time does not apply"
            )))
        } else {
            Err(nothing_holds(&why))
        }
    }

    /// The keyring, once asked for: the system's is probed on first use.
    fn keyring(&self) -> Option<&Arc<dyn KeyCache>> {
        match &self.keyring {
            Keyring::Given(keyring) => keyring.as_ref(),
            Keyring::System(probed) => probed.get_or_init(|| system_keyring(&self.deps)).as_ref(),
        }
    }

    /// The agent's role: the holder, else the agent.
    fn agent_role(&self) -> Option<&dyn KeyCache> {
        match (&self.holder, &self.agent) {
            (Some(holder), _) => Some(holder.as_ref()),
            (None, Some(agent)) => Some(agent),
            (None, None) => None,
        }
    }

    /// Whether `put` goes to the agent's role: a holder, a lease, or an agent that answers.
    fn agent_takes_a_put(&self) -> bool {
        self.holder.is_some() || self.lease || self.agent.as_ref().is_some_and(AgentClient::running)
    }

    fn why(&self) -> &str {
        if self.why_not.is_empty() {
            NOT_RUNNING
        } else {
            &self.why_not
        }
    }
}

impl KeyCache for Places {
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        if let Some(role) = self.agent_role()
            && let Some(key) = role.get(store_id)?
        {
            return Ok(Some(key));
        }
        match self.keyring() {
            Some(keyring) => keyring.get(store_id),
            None => Ok(None),
        }
    }

    /// To the agent when it runs, else to the keyring, which cannot end an unlock on idle time:
    /// the idle time is dropped first.
    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        if self.agent_takes_a_put()
            && let Some(role) = self.agent_role()
        {
            return role.put(store_id, data_key, hold);
        }
        match self.keyring() {
            Some(keyring) => keyring.put(store_id, data_key, Hold { idle: None, ..hold }),
            None => Err(nothing_holds(self.why())),
        }
    }

    /// Both are asked, and the first error comes last.
    fn forget(&self) -> Result<usize> {
        let agent = self.agent_role().map(KeyCache::forget);
        let keyring = self.keyring().map(|keyring| keyring.forget());
        let mut forgotten = 0_usize;
        for count in [agent, keyring].into_iter().flatten() {
            forgotten = forgotten.saturating_add(count?);
        }
        Ok(forgotten)
    }

    fn held(&self) -> Result<Vec<Held>> {
        let mut held = Vec::new();
        for answer in [
            self.agent_role().map(KeyCache::held),
            self.keyring().map(|keyring| keyring.held()),
        ]
        .into_iter()
        .flatten()
        {
            held.extend(answer?);
        }
        Ok(held)
    }
}

fn nothing_holds(why: &str) -> Error {
    Error::new(
        Stage::Config,
        format!("nothing can hold the unlock here ({why})"),
    )
    .with_fix(
        "type the passphrase for each command, or, for build tools and CI, set the secret \
         itself in its NAME or NAME_FILE variable",
    )
}

/// The kernel keyring, where this is Linux and the kernel lets this process use it.
#[cfg(target_os = "linux")]
fn system_keyring(deps: &CacheDeps) -> Option<Arc<dyn KeyCache>> {
    let keyring = crate::keyring::KernelKeyring::new(Arc::clone(&deps.clock));
    keyring
        .works()
        .then(|| Arc::new(keyring) as Arc<dyn KeyCache>)
}

#[cfg(not(target_os = "linux"))]
fn system_keyring(_deps: &CacheDeps) -> Option<Arc<dyn KeyCache>> {
    None
}

#[cfg(test)]
#[path = "cache_test.rs"]
mod tests;
