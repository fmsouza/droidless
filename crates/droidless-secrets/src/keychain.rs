//! `KeychainStore`: secrets in the macOS default keychain, one generic password per entry.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use droidless_core::{Error, Result, Secret, Stage};
use security_framework::base::Error as SecError;
use security_framework::item::{
    ItemClass, ItemSearchOptions, ItemUpdateOptions, Limit, update_item,
};
use security_framework::os::macos::keychain::SecKeychain;
use security_framework::passwords::{
    get_generic_password, set_generic_password, set_generic_password_options,
};
use security_framework::passwords_options::PasswordOptions;

use crate::model::{Adapter, Entry, EntryName, Metadata, StoreStatus};
use crate::store::{SecretStore, check_value_size};

/// The service every droidless item is kept under; other programs' items are never touched.
const SERVICE: &str = "droidless";
const FIX: &str = "unlock the login keychain, or choose another store with secrets.backend";

const ERR_ITEM_NOT_FOUND: i32 = -25300;
const ERR_AUTH_FAILED: i32 = -25293;
const ERR_USER_CANCELED: i32 = -128;

/// One write at a time in this process: a put changes the comment and then the value, and two
/// puts of one name must not interleave. Other processes are serialised only by the Keychain.
static WRITES: Mutex<()> = Mutex::new(());

/// The secret store in the default keychain.
#[derive(Debug, Default)]
pub struct KeychainStore;

impl KeychainStore {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Whether the default keychain opens.
    pub fn probe(&self) -> Result<()> {
        SecKeychain::default().map(|_| ()).map_err(refused)
    }

    /// The readable entries, and how many droidless items were skipped as unreadable.
    fn scan(&self) -> Result<(Vec<Entry>, usize)> {
        let mut search = ItemSearchOptions::new();
        search
            .class(ItemClass::generic_password())
            .service(SERVICE)
            .load_attributes(true)
            .load_data(false)
            .limit(Limit::All);
        let found = match search.search() {
            Ok(found) => found,
            Err(e) if e.code() == ERR_ITEM_NOT_FOUND => Vec::new(),
            Err(e) => return Err(refused(e)),
        };
        let items: Vec<HashMap<String, String>> = found
            .iter()
            .filter_map(|result| result.simplify_dict())
            .collect();
        Ok(scan_items(&items))
    }
}

impl SecretStore for KeychainStore {
    fn adapter(&self) -> Adapter {
        Adapter::Keychain
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        let mut search = item_query(name);
        search
            .load_attributes(true)
            .load_data(false)
            .limit(Limit::Max(1));
        let found = match search.search() {
            Ok(found) => found,
            Err(e) if e.code() == ERR_ITEM_NOT_FOUND => return Ok(None),
            Err(e) => return Err(refused(e)),
        };
        let Some(attributes) = found.iter().find_map(|result| result.simplify_dict()) else {
            return Ok(None);
        };
        let Some(entry) = entry_from(&attributes)? else {
            return Ok(None);
        };
        match get_generic_password(SERVICE, name.as_str()) {
            Ok(bytes) => Ok(Some((entry, Secret::new(bytes)))),
            Err(e) if e.code() == ERR_ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(refused(e)),
        }
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        let account = entry.name.as_str();
        let label = label_for(&entry.name);
        let comment = entry.metadata.describe();
        let _one_writer = write_lock();
        // An item that exists is updated (comment and label first, then the value, which keeps
        // them); one that does not is added. Another process may add or remove in between, so
        // the pair is tried again a few times.
        for _ in 0..3 {
            let mut update = ItemUpdateOptions::new();
            update.set_comment(&comment).set_label(&label);
            match update_item(&item_query(&entry.name), &update) {
                Ok(()) => {
                    set_generic_password(SERVICE, account, secret.expose()).map_err(refused)?;
                    return Ok(());
                }
                Err(e) if e.code() == ERR_ITEM_NOT_FOUND => {
                    let mut options = PasswordOptions::new_generic_password(SERVICE, account);
                    options.set_label(&label);
                    options.set_comment(&comment);
                    match set_generic_password_options(secret.expose(), options) {
                        Ok(()) => return Ok(()),
                        Err(e) if e.code() == ERR_ITEM_NOT_FOUND => {}
                        Err(e) => return Err(refused(e)),
                    }
                }
                Err(e) => return Err(refused(e)),
            }
        }
        Err(Error::new(
            Stage::Config,
            "the Keychain item kept changing while it was written",
        )
        .with_fix("stop other programs using the same entry, then try again"))
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        let _one_writer = write_lock();
        match item_query(name).delete() {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ERR_ITEM_NOT_FOUND => Ok(false),
            Err(e) => Err(refused(e)),
        }
    }

    fn list(&self) -> Result<Vec<Entry>> {
        Ok(self.scan()?.0)
    }

    fn status(&self) -> Result<StoreStatus> {
        let location = "the default keychain".to_string();
        if let Err(error) = self.probe() {
            return Ok(StoreStatus {
                adapter: Adapter::Keychain,
                location,
                available: false,
                locked: None,
                entries: 0,
                detail: error.to_string(),
            });
        }
        let (entries, skipped) = self.scan()?;
        let detail = if skipped == 0 {
            String::new()
        } else {
            format!("{skipped} entries skipped: their description does not parse")
        };
        Ok(StoreStatus {
            adapter: Adapter::Keychain,
            location,
            available: true,
            // The safe Security API does not report a keychain's lock state.
            locked: None,
            entries: entries.len(),
            detail,
        })
    }
}

fn write_lock() -> MutexGuard<'static, ()> {
    WRITES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn item_query(name: &EntryName) -> ItemSearchOptions {
    let mut search = ItemSearchOptions::new();
    search
        .class(ItemClass::generic_password())
        .service(SERVICE)
        .account(name.as_str());
    search
}

fn label_for(name: &EntryName) -> String {
    format!("droidless {name}", name = name.as_str())
}

/// The entry an item's attributes describe: `None` for another program's item, an error for a
/// droidless item whose account or comment does not parse.
fn entry_from(attributes: &HashMap<String, String>) -> Result<Option<Entry>> {
    if attributes.get("svce").map(String::as_str) != Some(SERVICE) {
        return Ok(None);
    }
    let account = attributes.get("acct").map_or("", String::as_str);
    let comment = attributes.get("icmt").map_or("", String::as_str);
    Ok(Some(Entry {
        name: EntryName::parse(account)?,
        metadata: Metadata::from_description(comment)?,
    }))
}

/// The droidless entries among the items, sorted by name, once each, and the unreadable count.
fn scan_items(items: &[HashMap<String, String>]) -> (Vec<Entry>, usize) {
    let mut entries = BTreeMap::new();
    let mut skipped = 0;
    for item in items {
        match entry_from(item) {
            Ok(Some(entry)) => {
                entries.insert(entry.name.clone(), entry);
            }
            Ok(None) => {}
            Err(_) => skipped += 1,
        }
    }
    (entries.into_values().collect(), skipped)
}

fn refused(error: SecError) -> Error {
    refusal(error.code(), error.message().as_deref())
}

fn refusal(code: i32, message: Option<&str>) -> Error {
    let message = message.map_or_else(|| format!("error code {code}"), str::to_string);
    let cause = if matches!(code, ERR_AUTH_FAILED | ERR_USER_CANCELED) {
        format!("the Keychain refused: access was denied ({message})")
    } else {
        format!("the Keychain refused: {message}")
    };
    Error::new(Stage::Config, cause).with_fix(FIX)
}

#[cfg(test)]
#[path = "keychain_test.rs"]
mod tests;
