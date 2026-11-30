//! `SecretServiceStore`: secrets in the Secret Service's default collection (GNOME Keyring,
//! KWallet), one item per entry, over droidless's own D-Bus client.
//!
//! Each operation opens its own connection and a `plain` session, and closes the session at the
//! end. An item carries exactly two attributes, `application=droidless` and
//! `droidless-name=<name>`, and the label `droidless <name> <description>`.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::time::Duration;

#[cfg(target_os = "linux")]
use droidless_core::{Clock, Env};
use droidless_core::{Error, Interaction, Result, Secret, Stage};

use crate::dbus::{Bus, Call, Match, Value};
use crate::model::{Adapter, Entry, EntryName, Metadata, StoreStatus};
use crate::store::{SecretStore, VALUE_MAX, check_value_size};

const DESTINATION: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const SESSION: &str = "org.freedesktop.Secret.Session";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The path that stands for no object: no collection, no prompt.
const NO_OBJECT: &str = "/";

const APPLICATION: &str = "droidless";
const CONTENT_TYPE: &str = "application/octet-stream";

/// How long the service has to answer one method call.
#[cfg(target_os = "linux")]
const CALL_TIMEOUT: Duration = Duration::from_secs(25);
/// How long the keyring's own unlock window may stay open.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

const SERVICE_FIX: &str = "check that the keyring is GNOME Keyring, KWallet or another Secret \
                           Service, or choose another store with secrets.backend";

/// Opens a new connection to the bus, for one operation.
type Connect = Box<dyn Fn() -> Result<Bus> + Send + Sync>;

/// The secret store in the Secret Service's default collection.
pub struct SecretServiceStore {
    connect: Connect,
    interaction: Interaction,
}

impl fmt::Debug for SecretServiceStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretServiceStore")
            .field("interaction", &self.interaction)
            .finish_non_exhaustive()
    }
}

impl SecretServiceStore {
    /// A store on the session bus `env` names, which `user_id` owns. The keyring's unlock window
    /// is opened only when `interaction` allows asking.
    #[cfg(target_os = "linux")]
    #[must_use]
    pub fn new(env: Env, interaction: Interaction, clock: Arc<dyn Clock>, user_id: u32) -> Self {
        Self::over(
            Box::new(move || Bus::session(&env, user_id, Arc::clone(&clock), CALL_TIMEOUT)),
            interaction,
        )
    }

    /// A store whose every operation opens its own connection through `connect`.
    pub(crate) fn over(connect: Connect, interaction: Interaction) -> Self {
        Self {
            connect,
            interaction,
        }
    }

    /// Whether the Secret Service answers and has a default collection. It never asks anything.
    pub fn probe(&self) -> Result<()> {
        self.session(|_| Ok(()))
    }

    /// Runs `operation` in a new connection and session, then closes the session. A connection
    /// whose service has no default collection opens no session and fails.
    fn session<T>(&self, operation: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let mut session = Session::open((self.connect)()?, self.interaction)?;
        let result = operation(&mut session);
        session.close();
        result
    }
}

impl SecretStore for SecretServiceStore {
    fn adapter(&self) -> Adapter {
        Adapter::SecretService
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.session(|session| {
            let collection = session.unlocked_collection()?;
            let found = session.search(&collection, &attributes(name))?;
            let Some(item) = found.first() else {
                return Ok(None);
            };
            // A put replaces value and label in one call, so a label read before and after the
            // value agrees exactly when the value belongs to it.
            for _ in 0..3 {
                let before = session.properties(item)?;
                if before.locked {
                    session.unlock(item)?;
                }
                let secret = session.secret(item)?;
                if session.properties(item)?.label == before.label {
                    let metadata = parse_label(name, &before.label)?;
                    let entry = Entry {
                        name: name.clone(),
                        metadata,
                    };
                    return Ok(Some((entry, secret)));
                }
            }
            Err(Error::new(
                Stage::Config,
                "the Secret Service item kept changing while it was read",
            )
            .with_fix("stop other programs using the same entry, then try again"))
        })
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        self.session(|session| {
            let collection = session.unlocked_collection()?;
            let label = format!(
                "droidless {} {}",
                entry.name.as_str(),
                entry.metadata.describe()
            );
            let properties = Value::Array(
                "{sv}".into(),
                vec![
                    property("org.freedesktop.Secret.Item.Label", Value::Str(label)),
                    property(
                        "org.freedesktop.Secret.Item.Attributes",
                        string_dict(&attributes(&entry.name)),
                    ),
                ],
            );
            let value = Value::Struct(vec![
                Value::Path(session.path.clone()),
                Value::Bytes(Secret::new(Vec::new())),
                Value::Bytes(secret.clone()),
                Value::Str(CONTENT_TYPE.into()),
            ]);
            // The service replaces the item with these attributes, whatever its label was.
            let body = vec![properties, value, Value::Bool(true)];
            let reply = session.call(&collection, COLLECTION, "CreateItem", body)?;
            match &reply[..] {
                [Value::Path(_), Value::Path(prompt)] => session.prompt_unless_none(prompt),
                _ => Err(unexpected("CreateItem")),
            }
        })
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.session(|session| {
            let collection = session.unlocked_collection()?;
            let found = session.search(&collection, &attributes(name))?;
            for item in &found {
                let reply = session.call(item, ITEM, "Delete", Vec::new())?;
                match &reply[..] {
                    [Value::Path(prompt)] => session.prompt_unless_none(prompt)?,
                    _ => return Err(unexpected("Delete")),
                }
            }
            Ok(!found.is_empty())
        })
    }

    fn list(&self) -> Result<Vec<Entry>> {
        self.session(|session| {
            let collection = session.unlocked_collection()?;
            Ok(session.scan(&collection)?.0)
        })
    }

    /// The inherent probe above (inherent functions win over the trait's), which reads no entry.
    fn probe(&self) -> Result<()> {
        Self::probe(self)
    }

    fn value_max(&self) -> usize {
        VALUE_MAX
    }

    fn status(&self) -> Result<StoreStatus> {
        let status = |available, locked, entries, detail| StoreStatus {
            adapter: Adapter::SecretService,
            location: "the Secret Service's default collection".to_string(),
            available,
            locked,
            entries,
            detail,
        };
        let found = self.session(|session| {
            let collection = session.collection.clone();
            Ok(match session.locked(&collection) {
                Ok(true) => status(
                    true,
                    Some(true),
                    0,
                    "the keyring is locked: it asks to be unlocked when an entry is read or written"
                        .to_string(),
                ),
                Ok(false) => match session.scan(&collection) {
                    Ok((entries, 0)) => status(true, Some(false), entries.len(), String::new()),
                    Ok((entries, skipped)) => status(
                        true,
                        Some(false),
                        entries.len(),
                        format!("{skipped} skipped: their name or label does not parse"),
                    ),
                    Err(error) => status(true, Some(false), 0, error.to_string()),
                },
                Err(error) => status(true, None, 0, error.to_string()),
            })
        });
        Ok(found.unwrap_or_else(|error| status(false, None, 0, error.to_string())))
    }
}

/// An item's properties that droidless reads.
#[derive(Debug, Default)]
struct ItemProperties {
    label: String,
    attributes: BTreeMap<String, String>,
    locked: bool,
}

/// One operation's connection, the Secret Service session it opened, and the default collection.
struct Session {
    bus: Bus,
    /// The session's object path.
    path: String,
    /// The default collection's path.
    collection: String,
    interaction: Interaction,
}

impl Session {
    /// Reads the default collection, then opens a `plain` session: the secret travels unencrypted
    /// over the user's own bus.
    ///
    /// gnome-keyring (48 at least) records each caller from an idle callback that the caller's
    /// messages schedule, and can handle a message before that record exists: `ReadAlias` then
    /// answers `/`, and `OpenSession` aborts the whole daemon. So a `Ping`, which the bus library
    /// answers itself, goes first; `ReadAlias` is asked again when it answers `/`; and
    /// `OpenSession` is sent only once `ReadAlias` has named a collection, which it can do only
    /// for a recorded caller.
    fn open(mut bus: Bus, interaction: Interaction) -> Result<Self> {
        bus.call(&Call {
            destination: DESTINATION,
            path: SERVICE_PATH,
            interface: "org.freedesktop.DBus.Peer",
            member: "Ping",
            body: Vec::new(),
        })?;
        let collection = match read_alias(&mut bus)? {
            Some(collection) => collection,
            None => read_alias(&mut bus)?.ok_or_else(no_default_collection)?,
        };
        let reply = bus.call(&Call {
            destination: DESTINATION,
            path: SERVICE_PATH,
            interface: SERVICE,
            member: "OpenSession",
            body: vec![
                Value::Str("plain".into()),
                Value::Variant(Box::new(Value::Str(String::new()))),
            ],
        })?;
        match &reply[..] {
            [_, Value::Path(path)] => Ok(Self {
                bus,
                path: path.clone(),
                collection,
                interaction,
            }),
            _ => Err(unexpected("OpenSession")),
        }
    }

    /// Closes the session. The connection is dropped next, which also ends it, so a failure
    /// here changes nothing.
    fn close(mut self) {
        let path = self.path.clone();
        drop(self.call(&path, SESSION, "Close", Vec::new()));
    }

    fn call(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        body: Vec<Value>,
    ) -> Result<Vec<Value>> {
        self.bus.call(&Call {
            destination: DESTINATION,
            path,
            interface,
            member,
            body,
        })
    }

    /// The default collection's path, once it is unlocked.
    fn unlocked_collection(&mut self) -> Result<String> {
        let collection = self.collection.clone();
        if self.locked(&collection)? {
            self.unlock(&collection)?;
        }
        Ok(collection)
    }

    fn locked(&mut self, collection: &str) -> Result<bool> {
        let body = vec![Value::Str(COLLECTION.into()), Value::Str("Locked".into())];
        let reply = self.call(collection, PROPERTIES, "Get", body)?;
        match reply.first() {
            Some(Value::Variant(value)) => match **value {
                Value::Bool(locked) => Ok(locked),
                _ => Err(unexpected("the Locked property")),
            },
            _ => Err(unexpected("the Locked property")),
        }
    }

    /// Asks the service to unlock `object`; it may answer with a prompt.
    fn unlock(&mut self, object: &str) -> Result<()> {
        let objects = Value::Array("o".into(), vec![Value::Path(object.into())]);
        let reply = self.call(SERVICE_PATH, SERVICE, "Unlock", vec![objects])?;
        match &reply[..] {
            [_, Value::Path(prompt)] => self.prompt_unless_none(prompt),
            _ => Err(unexpected("Unlock")),
        }
    }

    /// Shows the prompt at `prompt`, unless it is `/`, and waits for it to complete. The keyring
    /// draws its own window, so this is refused when asking is not allowed.
    fn prompt_unless_none(&mut self, prompt: &str) -> Result<()> {
        if prompt == NO_OBJECT {
            return Ok(());
        }
        if self.interaction.no_input || !self.interaction.terminal {
            return Err(Error::new(
                Stage::Input,
                "this would ask: the keyring's own unlock window",
            )
            .with_fix("unlock the keyring first"));
        }
        let completed = Match {
            sender: DESTINATION.into(),
            path: prompt.into(),
            interface: PROMPT.into(),
            member: "Completed".into(),
        };
        // Subscribed before the prompt is shown, so a quick answer is not lost.
        self.bus.subscribe(&completed)?;
        self.call(prompt, PROMPT, "Prompt", vec![Value::Str(String::new())])?;
        let body = self.bus.wait_signal(&completed, PROMPT_TIMEOUT)?;
        match body.first() {
            Some(Value::Bool(false)) => Ok(()),
            Some(Value::Bool(true)) => {
                Err(Error::new(Stage::Config, "the keyring was not unlocked")
                    .with_fix("unlock the keyring when it asks, then try again"))
            }
            _ => Err(unexpected("the prompt")),
        }
    }

    /// The items of `collection` that carry every one of `attributes`.
    fn search(&mut self, collection: &str, attributes: &[(&str, &str)]) -> Result<Vec<String>> {
        let body = vec![string_dict(attributes)];
        let reply = self.call(collection, COLLECTION, "SearchItems", body)?;
        let Some(Value::Array(_, items)) = reply.into_iter().next() else {
            return Err(unexpected("SearchItems"));
        };
        items
            .into_iter()
            .map(|item| match item {
                Value::Path(path) => Ok(path),
                _ => Err(unexpected("SearchItems")),
            })
            .collect()
    }

    fn properties(&mut self, item: &str) -> Result<ItemProperties> {
        let reply = self.call(item, PROPERTIES, "GetAll", vec![Value::Str(ITEM.into())])?;
        let Some(Value::Array(_, entries)) = reply.into_iter().next() else {
            return Err(unexpected("an item's properties"));
        };
        let mut properties = ItemProperties::default();
        for entry in entries {
            let Value::DictEntry(key, value) = entry else {
                return Err(unexpected("an item's properties"));
            };
            let (Value::Str(key), Value::Variant(value)) = (*key, *value) else {
                return Err(unexpected("an item's properties"));
            };
            match (key.as_str(), *value) {
                ("Label", Value::Str(label)) => properties.label = label,
                ("Attributes", Value::Array(_, attributes)) => {
                    properties.attributes = read_string_dict(attributes)?;
                }
                ("Locked", Value::Bool(locked)) => properties.locked = locked,
                ("Label" | "Attributes" | "Locked", _) => {
                    return Err(unexpected("an item's properties"));
                }
                _ => {}
            }
        }
        Ok(properties)
    }

    /// The item's value, through this session.
    fn secret(&mut self, item: &str) -> Result<Secret> {
        let body = vec![Value::Path(self.path.clone())];
        let reply = self.call(item, ITEM, "GetSecret", body)?;
        let Some(Value::Struct(fields)) = reply.into_iter().next() else {
            return Err(unexpected("GetSecret"));
        };
        match fields.into_iter().nth(2) {
            Some(Value::Bytes(value)) => Ok(value),
            _ => Err(unexpected("GetSecret")),
        }
    }

    /// The droidless entries in `collection`, sorted by name, once each, and how many items with
    /// droidless's application attribute were skipped because their name or label does not parse.
    fn scan(&mut self, collection: &str) -> Result<(Vec<Entry>, usize)> {
        let found = self.search(collection, &[("application", APPLICATION)])?;
        let mut entries = BTreeMap::new();
        let mut skipped = 0;
        for item in found {
            let properties = self.properties(&item)?;
            match entry_from(&properties) {
                Some(entry) => {
                    entries.insert(entry.name.clone(), entry);
                }
                None => skipped += 1,
            }
        }
        Ok((entries.into_values().collect(), skipped))
    }
}

/// The default collection's path; `None` when the service names none.
fn read_alias(bus: &mut Bus) -> Result<Option<String>> {
    let reply = bus.call(&Call {
        destination: DESTINATION,
        path: SERVICE_PATH,
        interface: SERVICE,
        member: "ReadAlias",
        body: vec![Value::Str("default".into())],
    })?;
    match reply.into_iter().next() {
        Some(Value::Path(path)) if path == NO_OBJECT => Ok(None),
        Some(Value::Path(path)) => Ok(Some(path)),
        _ => Err(unexpected("ReadAlias")),
    }
}

fn no_default_collection() -> Error {
    Error::new(
        Stage::Config,
        "the Secret Service has no default collection",
    )
    .with_fix(
        "set a default keyring (in Seahorse or KWallet), or choose another store with \
         secrets.backend",
    )
}

/// The two attributes an entry's item carries.
fn attributes(name: &EntryName) -> [(&'static str, &str); 2] {
    [
        ("application", APPLICATION),
        ("droidless-name", name.as_str()),
    ]
}

/// The entry an item describes, when its name attribute and its label both parse.
fn entry_from(properties: &ItemProperties) -> Option<Entry> {
    let name = EntryName::parse(properties.attributes.get("droidless-name")?).ok()?;
    let metadata = parse_label(&name, &properties.label).ok()?;
    Some(Entry { name, metadata })
}

/// The metadata in a label `droidless <name> <description>`.
fn parse_label(name: &EntryName, label: &str) -> Result<Metadata> {
    let description = label
        .strip_prefix("droidless ")
        .and_then(|rest| rest.strip_prefix(name.as_str()))
        .and_then(|rest| rest.strip_prefix(' '))
        .ok_or_else(|| {
            Error::new(
                Stage::Config,
                "an entry's label in the Secret Service was not written by droidless",
            )
            .with_fix("remove the entry and store it again")
        })?;
    Metadata::from_description(description)
}

fn property(name: &str, value: Value) -> Value {
    Value::DictEntry(
        Box::new(Value::Str(name.into())),
        Box::new(Value::Variant(Box::new(value))),
    )
}

/// An `a{ss}`.
fn string_dict(pairs: &[(&str, &str)]) -> Value {
    let entries = pairs.iter().map(|(key, value)| {
        Value::DictEntry(
            Box::new(Value::Str((*key).into())),
            Box::new(Value::Str((*value).into())),
        )
    });
    Value::Array("{ss}".into(), entries.collect())
}

fn read_string_dict(entries: Vec<Value>) -> Result<BTreeMap<String, String>> {
    entries
        .into_iter()
        .map(|entry| match entry {
            Value::DictEntry(key, value) => match (*key, *value) {
                (Value::Str(key), Value::Str(value)) => Ok((key, value)),
                _ => Err(unexpected("an item's attributes")),
            },
            _ => Err(unexpected("an item's attributes")),
        })
        .collect()
}

fn unexpected(what: &str) -> Error {
    Error::new(
        Stage::Config,
        format!("the Secret Service answered {what} with something droidless does not understand"),
    )
    .with_fix(SERVICE_FIX)
}

#[cfg(test)]
#[path = "secret_service_test.rs"]
mod tests;
