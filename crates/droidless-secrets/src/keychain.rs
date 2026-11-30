//! `KeychainStore`: secrets in the macOS default keychain, one generic password per entry.

use std::collections::{BTreeMap, HashMap};

use core_foundation::data::CFData;
use droidless_core::{Error, Result, Secret, Stage};
use security_framework::base::Error as SecError;
use security_framework::item::{
    ItemClass, ItemSearchOptions, ItemUpdateOptions, ItemUpdateValue, Limit, update_item,
};
use security_framework::os::macos::keychain::SecKeychain;
use security_framework::passwords::{get_generic_password, set_generic_password_options};
use security_framework::passwords_options::PasswordOptions;

use crate::model::{Adapter, Entry, EntryName, Metadata, StoreStatus};
use crate::store::{SecretStore, VALUE_MAX, check_value_size};

/// The service every droidless item is kept under; other programs' items are never touched.
const SERVICE: &str = "droidless";
const FIX: &str = "unlock the login keychain, or choose another store with secrets.backend";

const ERR_ITEM_NOT_FOUND: i32 = -25300;
const ERR_AUTH_FAILED: i32 = -25293;
const ERR_USER_CANCELED: i32 = -128;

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
        let mut search = service_query()?;
        search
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
        // A put changes value and description in one call, so attributes read before and after
        // the value agree exactly when the value belongs to them.
        for _ in 0..3 {
            let Some(before) = read_attributes(name)? else {
                return Ok(None);
            };
            let bytes = match get_generic_password(SERVICE, name.as_str()) {
                Ok(bytes) => bytes,
                Err(e) if e.code() == ERR_ITEM_NOT_FOUND => return Ok(None),
                Err(e) => return Err(refused(e)),
            };
            if read_attributes(name)?.as_ref() == Some(&before) {
                return Ok(entry_from(&before)?.map(|entry| (entry, Secret::new(bytes))));
            }
        }
        Err(Error::new(
            Stage::Config,
            "the Keychain item kept changing while it was read",
        )
        .with_fix("stop other programs using the same entry, then try again"))
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        let account = entry.name.as_str();
        let label = label_for(&entry.name);
        let comment = entry.metadata.describe();
        // One update changes value, comment and label together. An item that does not exist is
        // added instead; another process may add or remove in between, so this is tried again.
        for _ in 0..3 {
            let mut update = ItemUpdateOptions::new();
            update
                .set_value(ItemUpdateValue::Data(CFData::from_buffer(secret.expose())))
                .set_comment(&comment)
                .set_label(&label);
            match update_item(&item_query(&entry.name)?, &update) {
                Ok(()) => return Ok(()),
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
        match item_query(name)?.delete() {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ERR_ITEM_NOT_FOUND => Ok(false),
            Err(e) => Err(refused(e)),
        }
    }

    fn list(&self) -> Result<Vec<Entry>> {
        Ok(self.scan()?.0)
    }

    /// The inherent probe above (inherent functions win over the trait's), which reads no entry.
    fn probe(&self) -> Result<()> {
        Self::probe(self)
    }

    fn value_max(&self) -> usize {
        VALUE_MAX
    }

    fn status(&self) -> Result<StoreStatus> {
        let status = |available, entries, detail| StoreStatus {
            adapter: Adapter::Keychain,
            location: "the default keychain".to_string(),
            available,
            // The safe Security API does not report a keychain's lock state.
            locked: None,
            entries,
            detail,
        };
        if let Err(error) = self.probe() {
            return Ok(status(false, 0, error.to_string()));
        }
        Ok(match self.scan() {
            Ok((entries, 0)) => status(true, entries.len(), String::new()),
            Ok((entries, skipped)) => status(
                true,
                entries.len(),
                format!("{skipped} skipped: their account or description does not parse"),
            ),
            Err(error) => status(true, 0, error.to_string()),
        })
    }
}

/// A search for droidless generic passwords, in the default keychain only.
fn service_query() -> Result<ItemSearchOptions> {
    let default = SecKeychain::default().map_err(refused)?;
    let mut search = ItemSearchOptions::new();
    search
        .class(ItemClass::generic_password())
        .service(SERVICE)
        .keychains(&[default]);
    Ok(search)
}

fn item_query(name: &EntryName) -> Result<ItemSearchOptions> {
    let mut search = service_query()?;
    search.account(name.as_str());
    Ok(search)
}

/// An item's attributes, without its value; `None` when there is no such item.
fn read_attributes(name: &EntryName) -> Result<Option<HashMap<String, String>>> {
    let mut search = item_query(name)?;
    search
        .load_attributes(true)
        .load_data(false)
        .limit(Limit::Max(1));
    match search.search() {
        Ok(found) => Ok(found.iter().find_map(|result| result.simplify_dict())),
        Err(e) if e.code() == ERR_ITEM_NOT_FOUND => Ok(None),
        Err(e) => Err(refused(e)),
    }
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
