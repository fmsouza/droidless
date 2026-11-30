//! The Linux kernel keyring as a `KeyCache`: the fallback where the agent cannot pin its callers.
//! A key lives in the session keyring, for an hour at most. Every process of the login session
//! possesses that keyring and can read the key; a tool that droidless starts joins a session
//! keyring of its own, so it cannot.
//!
//! A key is a `user` key described as `droidless:<store id>:<until>`, where `<until>` is when it
//! expires, in seconds since the Unix epoch. The kernel does not tell a key's remaining time, so
//! the description is where `held` reads `until` from.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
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
/// The start of the description of the keys `works` adds and revokes. It has no `:`, so it is
/// outside `PREFIX`, and a counter makes each one's own, so two probes never meet.
const PROBE: &str = "droidless-probe";
/// The most links read from the keyring; a keyring this full is an error, since there may be more
/// (a read of one link more is refused by the kernel).
const MAX_LINKS: usize = 1_024;
/// The payload a key has until it is restricted.
const PLACEHOLDER: [u8; 1] = [0];

static PROBES: AtomicU64 = AtomicU64::new(0);

/// The session keyring of the kernel, as a place that holds data keys.
#[derive(Debug)]
pub struct KernelKeyring {
    clock: Arc<dyn Clock>,
    /// Where keys are held; `None` is the session keyring.
    ring: Option<KeyRing>,
}

/// A held key and what its description says.
struct Entry {
    key: Key,
    /// The store and the expiry, or `None` for a key that is named like ours and is not.
    parsed: Option<(String, u64)>,
}

impl KernelKeyring {
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self { clock, ring: None }
    }

    /// A keyring that holds its keys in `ring` instead of the session keyring.
    #[cfg(test)]
    fn in_keyring(clock: Arc<dyn Clock>, ring: KeyRing) -> Self {
        Self {
            clock,
            ring: Some(ring),
        }
    }

    fn ring(&self) -> Result<KeyRing> {
        self.ring.map_or_else(session, Ok)
    }

    /// Whether the kernel lets this process do what `put`, `get`, `held` and `forget` do: it runs
    /// each call on a probe key that has a timeout, then revokes the key.
    #[must_use]
    pub fn works(&self) -> bool {
        let Ok(ring) = self.ring() else {
            return false;
        };
        let name = format!(
            "{PROBE}:{}:{}",
            std::process::id(),
            PROBES.fetch_add(1, Ordering::Relaxed)
        );
        let Ok(key) = ring.add_key(&name, &PLACEHOLDER) else {
            return false;
        };
        let cycle = || -> std::result::Result<bool, KeyError> {
            key.set_perms(possessor_only())?;
            key.set_timeout(60)?;
            key.update(&b"probe")?;
            let mut buffer = [0_u8; 8];
            let read = key.read(&mut buffer)?;
            let listed = ring.get_links(MAX_LINKS)?.contains(&key);
            Ok(read == 5 && listed)
        };
        let worked = cycle().unwrap_or(false);
        // A probe that cannot be revoked still expires.
        key.revoke().is_ok() && worked
    }

    fn now(&self) -> u64 {
        self.clock
            .now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    /// Every key of ours in the keyring.
    fn entries(&self) -> Result<Vec<Entry>> {
        let links = self.ring()?.get_links(MAX_LINKS).map_err(refused)?;
        if links.len() >= MAX_LINKS {
            return Err(Error::new(
                Stage::Config,
                format!("the kernel keyring holds {MAX_LINKS} keys or more"),
            )
            .with_fix("clear the session keyring with keyctl clear @s"));
        }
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
            entries.push(Entry { key, parsed });
        }
        Ok(entries)
    }

    fn revoke_store(&self, store_id: &str) -> Result<()> {
        for entry in self.entries()? {
            if matches!(&entry.parsed, Some((id, _)) if id == store_id) {
                gone(entry.key.revoke()).map_err(refused)?;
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

/// A key that has expired or been revoked since it was listed is as good as revoked.
fn gone(result: std::result::Result<(), KeyError>) -> std::result::Result<(), KeyError> {
    match result {
        Err(KeyError::KeyDoesNotExist | KeyError::KeyRevoked | KeyError::KeyExpired) => Ok(()),
        other => other,
    }
}

fn possessor_only() -> linux_keyutils::KeyPermissions {
    let possessor = Permission::VIEW
        | Permission::READ
        | Permission::WRITE
        | Permission::SEARCH
        | Permission::LINK
        | Permission::SETATTR;
    KeyPermissionsBuilder::builder().posessor(possessor).build()
}

fn held(store_id: &str, until: u64) -> Held {
    Held {
        store_id: store_id.to_owned(),
        place: Place::KernelKeyring,
        until,
        idle_until: None,
        lease: false,
        granted: true,
    }
}

impl KeyCache for KernelKeyring {
    /// `None` when no key is held, or when the one held has expired or been revoked.
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        let newest = self
            .entries()?
            .into_iter()
            .filter_map(|entry| match &entry.parsed {
                Some((id, until)) if id == store_id => Some((*until, entry.key)),
                _ => None,
            })
            .max_by_key(|(until, _)| *until);
        let Some((_, key)) = newest else {
            return Ok(None);
        };
        // A read into no buffer answers the length of the key.
        let length = match key.read(&mut [0_u8; 0]) {
            Ok(length) => length,
            Err(KeyError::KeyDoesNotExist | KeyError::KeyRevoked | KeyError::KeyExpired) => {
                return Ok(None);
            }
            Err(error) => return Err(refused(error)),
        };
        let mut buffer = Zeroizing::new(vec![0_u8; length]);
        match key.read(&mut *buffer) {
            Ok(read) if read == length => {}
            Ok(_) => {
                return Err(Error::new(
                    Stage::Config,
                    "the kernel keyring changed the key while it was read",
                )
                .with_fix("try again"));
            }
            Err(KeyError::KeyDoesNotExist | KeyError::KeyRevoked | KeyError::KeyExpired) => {
                return Ok(None);
            }
            Err(error) => return Err(refused(error)),
        }
        Ok(Some(Secret::new(std::mem::take(&mut *buffer))))
    }

    /// The key is added with a placeholder, restricted to its possessor and given its timeout, and
    /// only then does it get the data key. A key that cannot be restricted never held the data key.
    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        if hold.idle.is_some() {
            return Err(Error::new(
                Stage::Usage,
                "the kernel keyring cannot end an unlock after idle time",
            )
            .with_fix("leave out --idle"));
        }
        let now = self.now();
        let typed = hold
            .typed_at
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        // The hour counts from now, whatever the time the passphrase was typed at.
        let until = typed
            .saturating_add(hold.duration.as_secs())
            .min(now.saturating_add(LONGEST.as_secs()));
        self.revoke_store(store_id)?;
        let remaining = until.saturating_sub(now);
        // A timeout of zero is no timeout: a hold that has run out is not stored.
        let Some(seconds) = usize::try_from(remaining)
            .ok()
            .filter(|&seconds| seconds > 0)
        else {
            return Ok(held(store_id, until));
        };
        let key = self
            .ring()?
            .add_key(&format!("{PREFIX}{store_id}:{until}"), &PLACEHOLDER)
            .map_err(refused)?;
        let fill = || -> std::result::Result<(), KeyError> {
            key.set_perms(possessor_only())?;
            key.set_timeout(seconds)?;
            key.update(&data_key.expose())
        };
        if let Err(error) = fill() {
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
                Err(KeyError::KeyDoesNotExist | KeyError::KeyRevoked | KeyError::KeyExpired) => {}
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
            .filter_map(|entry| entry.parsed)
            .map(|(id, until)| held(&id, until))
            .collect())
    }
}

#[cfg(test)]
#[path = "keyring_test.rs"]
mod tests;
