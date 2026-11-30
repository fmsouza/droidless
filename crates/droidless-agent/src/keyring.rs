//! The Linux kernel keyring as a `KeyCache`: the fallback where the agent cannot pin its callers.
//! A key lives in the session keyring, for an hour at most, and only the process that holds the
//! keyring can read it. A tool that droidless starts joins a session keyring of its own, so it
//! cannot.
//!
//! A key is a `user` key described as `droidless:<store id>:<until>`, where `<until>` is when it
//! expires, in seconds since the Unix epoch. The kernel does not tell a key's remaining time, so
//! the description is where `held` reads `until` from.

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Clock, Error, Result, Secret, Stage};
use droidless_vault::{Held, Hold, KeyCache, Place};
use linux_keyutils::{
    Key, KeyError, KeyPermissionsBuilder, KeyRing, KeyRingIdentifier, KeyType, Permission,
};
use zeroize::Zeroizing;

/// The longest the kernel keyring holds an unlock.
const LONGEST: Duration = Duration::from_secs(3_600);
/// The start of every description of a key that is ours.
const PREFIX: &str = "droidless:";
/// The description of the key `works` adds and revokes.
const PROBE: &str = "droidless-probe";
/// The most links read from the keyring.
const MAX_LINKS: usize = 1_024;

/// The session keyring of the kernel, as a place that holds data keys.
#[derive(Debug)]
pub struct KernelKeyring {
    clock: Arc<dyn Clock>,
}

/// A held key and what its description says.
struct Entry {
    key: Key,
    store_id: Option<String>,
    until: u64,
}

impl KernelKeyring {
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self { clock }
    }

    /// Whether the kernel lets this process add a key to its session keyring.
    #[must_use]
    pub fn works(&self) -> bool {
        let Ok(ring) = session() else {
            return false;
        };
        ring.add_key(PROBE, b"probe")
            .is_ok_and(|key| key.revoke().is_ok())
    }

    fn now(&self) -> u64 {
        self.clock
            .now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    /// Every key of ours in the session keyring.
    fn entries(&self) -> Result<Vec<Entry>> {
        let links = session()?.get_links(MAX_LINKS).map_err(refused)?;
        let mut entries = Vec::new();
        for key in links.iter().filter_map(|link| link.as_key()) {
            let Ok(metadata) = key.metadata() else {
                continue;
            };
            if metadata.get_type() != KeyType::User {
                continue;
            }
            let Some(rest) = metadata.get_description().strip_prefix(PREFIX) else {
                continue;
            };
            let parsed = rest
                .rsplit_once(':')
                .and_then(|(id, until)| Some((id.to_owned(), until.parse::<u64>().ok()?)));
            entries.push(match parsed {
                Some((id, until)) => Entry {
                    key,
                    store_id: Some(id),
                    until,
                },
                None => Entry {
                    key,
                    store_id: None,
                    until: 0,
                },
            });
        }
        Ok(entries)
    }

    fn revoke_store(&self, store_id: &str) -> Result<()> {
        for entry in self.entries()? {
            if entry.store_id.as_deref() == Some(store_id) {
                entry.key.revoke().map_err(refused)?;
            }
        }
        Ok(())
    }
}

fn session() -> Result<KeyRing> {
    KeyRing::from_special_id(KeyRingIdentifier::Session, true).map_err(refused)
}

fn refused(error: KeyError) -> Error {
    Error::new(
        Stage::Config,
        format!("the kernel keyring refused the request ({error})"),
    )
    .with_fix("unlock with the agent, or allow keyctl calls in this environment")
}

fn held(store_id: &str, until: u64) -> Held {
    Held {
        store_id: store_id.to_owned(),
        place: Place::KernelKeyring,
        until,
        idle_until: None,
        lease: false,
    }
}

impl KeyCache for KernelKeyring {
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        let Some(entry) = self
            .entries()?
            .into_iter()
            .find(|entry| entry.store_id.as_deref() == Some(store_id))
        else {
            return Ok(None);
        };
        // A read into no buffer answers the length of the key.
        let Ok(length) = entry.key.read(&mut [0_u8; 0]) else {
            return Ok(None);
        };
        let mut buffer = Zeroizing::new(vec![0_u8; length]);
        let Ok(read) = entry.key.read(&mut *buffer) else {
            return Ok(None);
        };
        buffer.truncate(read);
        Ok(Some(Secret::new(std::mem::take(&mut *buffer))))
    }

    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        if hold.idle.is_some() {
            return Err(Error::new(
                Stage::Usage,
                "the kernel keyring cannot end an unlock after idle time",
            )
            .with_fix("leave out --idle"));
        }
        let typed = hold
            .typed_at
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let until = typed.saturating_add(hold.duration.min(LONGEST).as_secs());
        self.revoke_store(store_id)?;
        let remaining = until.saturating_sub(self.now());
        // A timeout of zero is no timeout: a hold that has run out is not stored.
        let Some(seconds) = usize::try_from(remaining)
            .ok()
            .filter(|&seconds| seconds > 0)
        else {
            return Ok(held(store_id, until));
        };
        let key = session()?
            .add_key(&format!("{PREFIX}{store_id}:{until}"), data_key.expose())
            .map_err(refused)?;
        let restrict = || -> std::result::Result<(), KeyError> {
            let possessor = Permission::VIEW
                | Permission::READ
                | Permission::WRITE
                | Permission::SEARCH
                | Permission::LINK
                | Permission::SETATTR;
            key.set_perms(KeyPermissionsBuilder::builder().posessor(possessor).build())?;
            key.set_timeout(seconds)
        };
        if let Err(error) = restrict() {
            // A key that is not restricted and bounded must not stay.
            let _ = key.revoke();
            return Err(refused(error));
        }
        Ok(held(store_id, until))
    }

    fn forget(&self) -> Result<usize> {
        let mut forgotten = 0_usize;
        let mut failed = None;
        for entry in self.entries()? {
            match entry.key.revoke() {
                Ok(()) => forgotten = forgotten.saturating_add(1),
                Err(error) => failed = Some(error),
            }
        }
        match failed {
            None => Ok(forgotten),
            Some(error) => Err(refused(error)),
        }
    }

    fn held(&self) -> Result<Vec<Held>> {
        Ok(self
            .entries()?
            .into_iter()
            .filter_map(|entry| Some(held(&entry.store_id?, entry.until)))
            .collect())
    }
}

#[cfg(test)]
#[path = "keyring_test.rs"]
mod tests;
