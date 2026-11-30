//! What the agent holds, and when it lets go. Pure: no I/O, no clock, no environment.
//! Every time comes in as a parameter.

use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use droidless_core::Secret;
use droidless_vault::{Held, Hold, Place};

/// Most stores the agent holds at once.
const MAX_ITEMS: usize = 8;
/// Longest key the agent takes.
const MAX_KEY_BYTES: usize = 128 * 1024;
/// Most (terminal, store) grants at once.
const MAX_GRANTS: usize = 64;
/// How far the wall clock may run ahead of the awake time before the machine counts as slept.
const SLEEP_GAP: Duration = Duration::from_secs(30);
/// How long a new agent waits for its first key.
const FIRST_KEY_WAIT: Duration = Duration::from_secs(60);

/// A terminal: on Windows a logon session and 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GrantKey {
    pub leader: u64,
    pub started: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentSettings {
    /// No hold lasts longer than this from when the passphrase was typed.
    pub maximum: Duration,
    pub lock_on_sleep: bool,
    pub lock_on_screen_lock: bool,
    /// A lease has no idle deadline.
    pub lease: bool,
}

/// Why the agent says no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotGranted,
    NotHeld,
    Full,
    TooLarge,
    TooLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    Keep,
    Exit,
}

struct Item {
    key: Secret,
    typed_at: SystemTime,
    until: SystemTime,
    idle: Option<Duration>,
    idle_until: Option<SystemTime>,
}

impl Item {
    fn is_over(&self, now: SystemTime) -> bool {
        now > self.until || self.idle_until.is_some_and(|idle_until| now > idle_until)
    }

    fn held(&self, store_id: &str, lease: bool) -> Held {
        Held {
            store_id: store_id.to_string(),
            place: Place::Agent,
            until: epoch_seconds(self.until),
            idle_until: self.idle_until.map(epoch_seconds),
            lease,
        }
    }
}

/// The agent's memory: the held keys and who may ask for them.
#[derive(Debug)]
pub struct AgentState {
    settings: AgentSettings,
    items: BTreeMap<String, Item>,
    grants: HashSet<(GrantKey, String)>,
    /// Whether any key was ever put: after one, an empty agent has no reason to stay.
    used: bool,
    started_awake: Duration,
    last_wall: SystemTime,
    last_awake: Duration,
}

impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Item")
            .field("until", &self.until)
            .finish_non_exhaustive()
    }
}

impl AgentState {
    pub fn new(settings: AgentSettings, now: SystemTime, awake: Duration) -> Self {
        Self {
            settings,
            items: BTreeMap::new(),
            grants: HashSet::new(),
            used: false,
            started_awake: awake,
            last_wall: now,
            last_awake: awake,
        }
    }

    /// Holds `key` for `store_id` and grants `caller`. A store already held is only renewed, and
    /// only under the same key; its `typed_at` stays the earlier one.
    pub fn put(
        &mut self,
        caller: GrantKey,
        store_id: &str,
        key: Secret,
        hold: Hold,
        now: SystemTime,
    ) -> core::result::Result<Held, Refusal> {
        if key.expose().len() > MAX_KEY_BYTES {
            return Err(Refusal::TooLarge);
        }
        if hold.duration > self.settings.maximum {
            return Err(Refusal::TooLong);
        }
        self.drop_over(now);
        let existing = self.items.get(store_id);
        let typed_at = match existing {
            Some(item) if !same_bytes(item.key.expose(), key.expose()) => {
                return Err(Refusal::NotGranted);
            }
            Some(item) => item.typed_at,
            None if self.items.len() >= MAX_ITEMS => return Err(Refusal::Full),
            None => hold.typed_at,
        };
        if existing.is_none() {
            // Grants left by an earlier key must not open this one.
            self.grants.retain(|(_, id)| id != store_id);
        }
        self.grant(caller, store_id)?;
        let idle = if self.settings.lease { None } else { hold.idle };
        // Any sum the clock cannot hold is a hold too long; a hold already over is too.
        let until = typed_at
            .checked_add(self.settings.maximum)
            .zip(now.checked_add(hold.duration))
            .map(|(cap, asked)| cap.min(asked))
            .filter(|until| *until > now)
            .ok_or(Refusal::TooLong)?;
        let idle_until = match idle {
            Some(idle) => Some(now.checked_add(idle).ok_or(Refusal::TooLong)?),
            None => None,
        };
        let item = Item {
            key,
            typed_at,
            until,
            idle,
            idle_until,
        };
        let held = item.held(store_id, self.settings.lease);
        self.items.insert(store_id.to_string(), item);
        self.used = true;
        Ok(held)
    }

    /// The key for `store_id`, if `caller` was granted it. Using it moves the idle deadline.
    pub fn get(
        &mut self,
        caller: GrantKey,
        store_id: &str,
        now: SystemTime,
    ) -> core::result::Result<Secret, Refusal> {
        if !self.grants.contains(&(caller, store_id.to_string())) {
            return Err(Refusal::NotGranted);
        }
        self.drop_over(now);
        let item = self.items.get_mut(store_id).ok_or(Refusal::NotHeld)?;
        if let Some(idle) = item.idle {
            // A deadline the clock cannot hold is no deadline; `until` still bounds the item.
            item.idle_until = now.checked_add(idle);
        }
        Ok(item.key.clone())
    }

    /// Grants `caller` the store when `key` is the key held for it at `now`.
    pub fn join(
        &mut self,
        caller: GrantKey,
        store_id: &str,
        key: &Secret,
        now: SystemTime,
    ) -> core::result::Result<(), Refusal> {
        self.drop_over(now);
        let item = self.items.get(store_id).ok_or(Refusal::NotHeld)?;
        if !same_bytes(item.key.expose(), key.expose()) {
            return Err(Refusal::NotGranted);
        }
        self.grant(caller, store_id)
    }

    /// Drops every item and every grant; how many items there were.
    pub fn lock(&mut self) -> usize {
        let count = self.items.len();
        self.items.clear();
        self.grants.clear();
        count
    }

    pub fn held(&self) -> Vec<Held> {
        self.items
            .iter()
            .map(|(id, item)| item.held(id, self.settings.lease))
            .collect()
    }

    /// Lets go of what is over, and of everything when the machine slept or the screen locked.
    /// `Exit` when nothing is held and the agent has no reason to wait.
    pub fn tick(&mut self, now: SystemTime, awake: Duration, screen_locked: Option<bool>) -> Tick {
        let wall_passed = now.duration_since(self.last_wall).unwrap_or_default();
        let awake_passed = awake.saturating_sub(self.last_awake);
        self.last_wall = now;
        self.last_awake = awake;
        let slept = wall_passed >= awake_passed.saturating_add(SLEEP_GAP);
        if (self.settings.lock_on_sleep && slept)
            || (self.settings.lock_on_screen_lock && screen_locked == Some(true))
        {
            self.lock();
        }
        self.drop_over(now);
        let waiting = !self.used && awake.saturating_sub(self.started_awake) < FIRST_KEY_WAIT;
        if self.items.is_empty() && !waiting {
            Tick::Exit
        } else {
            Tick::Keep
        }
    }

    fn drop_over(&mut self, now: SystemTime) {
        self.items.retain(|_, item| !item.is_over(now));
    }

    fn grant(&mut self, caller: GrantKey, store_id: &str) -> core::result::Result<(), Refusal> {
        let grant = (caller, store_id.to_string());
        if !self.grants.contains(&grant) {
            if self.grants.len() >= MAX_GRANTS {
                return Err(Refusal::Full);
            }
            self.grants.insert(grant);
        }
        Ok(())
    }
}

fn epoch_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Whether two byte strings are equal. Every byte is compared, with no early exit, and the
/// lengths are folded into the same result, so the time taken does not say where they differ.
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for n in 0..a.len().max(b.len()) {
        let x = a.get(n).copied().unwrap_or(0);
        let y = b.get(n).copied().unwrap_or(0);
        diff |= usize::from(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
