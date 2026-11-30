use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use droidless_core::SystemClock;
use zeroize::Zeroizing;

use super::*;
use crate::contract;
use crate::dbus::Value;
use crate::dbus::testing::{
    FIXED, Header, Kind as MessageKind, Message, decode, encode, message_length,
};
use crate::{Kind, Metadata};

const COLLECTION: &str = "/org/freedesktop/secrets/collection/login";
const SESSION: &str = "/org/freedesktop/secrets/session/s1";
const PROMPT: &str = "/p/1";
/// The unique name the scripted service answers `GetNameOwner` with and stamps its messages with.
const OWNER: &str = ":1.3";
const LABEL_PROPERTY: &str = "org.freedesktop.Secret.Item.Label";
const ATTRIBUTES_PROPERTY: &str = "org.freedesktop.Secret.Item.Attributes";

/// A reply's body, or the name of the error it is.
type Reply = std::result::Result<Vec<Value>, &'static str>;

/// An item the scripted service holds.
#[derive(Debug, Clone)]
struct Item {
    path: String,
    label: String,
    attributes: BTreeMap<String, String>,
    value: Vec<u8>,
}

#[derive(Debug, Default)]
struct State {
    items: Vec<Item>,
    made: u32,
    no_default: bool,
    /// How many `ReadAlias` calls answer `/` before the collection, as gnome-keyring does when it
    /// handles a caller's message before it has recorded the caller.
    early_aliases: u32,
    locked: bool,
    /// Whether the unlock window is dismissed rather than answered.
    dismiss: bool,
    /// Every call, by member, with its body, in the order it came.
    calls: Vec<(String, Vec<Value>)>,
}

/// A Secret Service, and the bus in front of it, played over one socket per connection. Like the
/// real one it matches `SearchItems` and `replace` by attribute subset.
#[derive(Debug, Default)]
struct Scripted(Mutex<State>);

impl Scripted {
    fn new(change: impl FnOnce(&mut State)) -> Arc<Self> {
        let scripted = Self::default();
        change(&mut scripted.state());
        Arc::new(scripted)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn seed(&self, label: &str, attributes: &[(&str, &str)], secret: &[u8]) {
        let mut state = self.state();
        state.made += 1;
        let item = Item {
            path: format!("{COLLECTION}/{}", state.made),
            label: label.into(),
            attributes: attributes
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            value: secret.to_vec(),
        };
        state.items.push(item);
    }

    fn items(&self) -> Vec<Item> {
        self.state().items.clone()
    }

    /// The members called, in order.
    fn members(&self) -> Vec<String> {
        self.state().calls.iter().map(|(m, _)| m.clone()).collect()
    }

    /// The bodies of every call of `member`.
    fn calls(&self, member: &str) -> Vec<Vec<Value>> {
        let state = self.state();
        let calls = state.calls.iter().filter(|(m, _)| m == member);
        calls.map(|(_, body)| body.clone()).collect()
    }

    /// Plays the bus's authentication, then answers calls until the client hangs up.
    fn serve(&self, mut peer: UnixStream) {
        if read_line(&mut peer).is_none()
            || peer
                .write_all(b"OK 0123456789abcdef0123456789abcdef\r\n")
                .is_err()
            || read_line(&mut peer).is_none()
        {
            return;
        }
        let mut serial = 0;
        while let Some(call) = receive(&mut peer) {
            let (reply, completed) = self.answer(&call);
            serial += 1;
            let mut header = Header::new(MessageKind::MethodReturn, serial);
            header.reply_serial = Some(call.header.serial);
            header.sender = Some(OWNER.into());
            let body = match reply {
                Ok(body) => body,
                Err(name) => {
                    header.kind = MessageKind::Error;
                    header.error_name = Some(name.into());
                    vec![Value::Str("scripted".into())]
                }
            };
            if peer.write_all(&encode(&header, &body).unwrap()).is_err() {
                return;
            }
            if let Some(dismissed) = completed {
                serial += 1;
                let mut signal = Header::new(MessageKind::Signal, serial);
                signal.sender = Some(OWNER.into());
                signal.path = Some(PROMPT.into());
                signal.interface = Some("org.freedesktop.Secret.Prompt".into());
                signal.member = Some("Completed".into());
                let unlocked = Value::Array("o".into(), vec![Value::Path(COLLECTION.into())]);
                let body = [Value::Bool(dismissed), Value::Variant(Box::new(unlocked))];
                if peer.write_all(&encode(&signal, &body).unwrap()).is_err() {
                    return;
                }
            }
        }
    }

    /// The reply to `call` (an error name when it fails), and whether a prompt then completes,
    /// dismissed or not.
    fn answer(&self, call: &Message) -> (Reply, Option<bool>) {
        let body = call.body().unwrap();
        let member = call.header.member.clone().unwrap_or_default();
        let path = call.header.path.clone().unwrap_or_default();
        let mut state = self.state();
        state.calls.push((member.clone(), body.clone()));
        let reply = match member.as_str() {
            "Hello" => vec![Value::Str(":1.7".into())],
            "GetNameOwner" => vec![Value::Str(OWNER.into())],
            "AddMatch" | "Close" | "Ping" => Vec::new(),
            "OpenSession" => vec![
                Value::Variant(Box::new(Value::Str(String::new()))),
                Value::Path(SESSION.into()),
            ],
            "ReadAlias" => {
                let early = state.early_aliases > 0;
                state.early_aliases = state.early_aliases.saturating_sub(1);
                let alias = if state.no_default || early {
                    "/"
                } else {
                    COLLECTION
                };
                vec![Value::Path(alias.into())]
            }
            "Get" if path == COLLECTION => {
                vec![Value::Variant(Box::new(Value::Bool(state.locked)))]
            }
            "GetAll" => {
                let Some(item) = state.items.iter().find(|item| item.path == path) else {
                    return (Err("org.freedesktop.Secret.Error.NoSuchObject"), None);
                };
                let properties = [
                    ("Label", Value::Str(item.label.clone())),
                    ("Attributes", string_dict(&item.attributes)),
                    ("Locked", Value::Bool(state.locked)),
                ];
                vec![variant_dict(properties)]
            }
            "Unlock" if state.locked => vec![
                Value::Array("o".into(), Vec::new()),
                Value::Path(PROMPT.into()),
            ],
            "Unlock" => vec![body[0].clone(), Value::Path("/".into())],
            "Prompt" => {
                let dismissed = state.dismiss;
                state.locked &= dismissed;
                return (Ok(Vec::new()), Some(dismissed));
            }
            "SearchItems" => {
                let wanted = strings(&body[0]);
                let found = state
                    .items
                    .iter()
                    .filter(|item| has_all(&item.attributes, &wanted))
                    .map(|item| Value::Path(item.path.clone()));
                vec![Value::Array("o".into(), found.collect())]
            }
            _ if state.locked => return (Err("org.freedesktop.Secret.Error.IsLocked"), None),
            "CreateItem" => vec![Value::Path(state.create(&body)), Value::Path("/".into())],
            "GetSecret" => {
                let Some(item) = state.items.iter().find(|item| item.path == path) else {
                    return (Err("org.freedesktop.Secret.Error.NoSuchObject"), None);
                };
                vec![Value::Struct(vec![
                    Value::Path(SESSION.into()),
                    Value::Bytes(Secret::new(Vec::new())),
                    Value::Bytes(Secret::new(item.value.clone())),
                    Value::Str("application/octet-stream".into()),
                ])]
            }
            "Delete" => {
                state.items.retain(|item| item.path != path);
                vec![Value::Path("/".into())]
            }
            _ => return (Err("org.freedesktop.DBus.Error.UnknownMethod"), None),
        };
        (Ok(reply), None)
    }
}

impl State {
    /// `CreateItem(properties, secret, replace)`: the item's path.
    fn create(&mut self, body: &[Value]) -> String {
        let [properties, Value::Struct(secret), Value::Bool(replace)] = body else {
            panic!("CreateItem with {body:?}");
        };
        let properties = variants(properties);
        let label = match properties.get(LABEL_PROPERTY) {
            Some(Value::Str(label)) => label.clone(),
            _ => String::new(),
        };
        let attributes = properties
            .get(ATTRIBUTES_PROPERTY)
            .map(strings)
            .unwrap_or_default();
        let Some(Value::Bytes(value)) = secret.get(2) else {
            panic!("a secret without a value: {secret:?}");
        };
        let value = value.expose().to_vec();
        if *replace
            && let Some(item) = self
                .items
                .iter_mut()
                .find(|item| has_all(&item.attributes, &attributes))
        {
            item.label = label;
            item.attributes = attributes;
            item.value = value;
            return item.path.clone();
        }
        self.made += 1;
        let path = format!("{COLLECTION}/{}", self.made);
        self.items.push(Item {
            path: path.clone(),
            label,
            attributes,
            value,
        });
        path
    }
}

fn has_all(attributes: &BTreeMap<String, String>, wanted: &BTreeMap<String, String>) -> bool {
    wanted.iter().all(|(k, v)| attributes.get(k) == Some(v))
}

fn string_dict(map: &BTreeMap<String, String>) -> Value {
    let entries = map.iter().map(|(k, v)| {
        Value::DictEntry(
            Box::new(Value::Str(k.clone())),
            Box::new(Value::Str(v.clone())),
        )
    });
    Value::Array("{ss}".into(), entries.collect())
}

fn variant_dict<const N: usize>(entries: [(&str, Value); N]) -> Value {
    let entries = entries.into_iter().map(|(k, v)| {
        Value::DictEntry(
            Box::new(Value::Str(k.into())),
            Box::new(Value::Variant(Box::new(v))),
        )
    });
    Value::Array("{sv}".into(), entries.collect())
}

/// An `a{ss}`.
fn strings(value: &Value) -> BTreeMap<String, String> {
    let Value::Array(_, entries) = value else {
        panic!("not a dict: {value:?}");
    };
    entries
        .iter()
        .map(|entry| match entry {
            Value::DictEntry(k, v) => match (&**k, &**v) {
                (Value::Str(k), Value::Str(v)) => (k.clone(), v.clone()),
                other => panic!("not a string pair: {other:?}"),
            },
            other => panic!("not a dict entry: {other:?}"),
        })
        .collect()
}

/// An `a{sv}`, each variant opened.
fn variants(value: &Value) -> BTreeMap<String, Value> {
    let Value::Array(_, entries) = value else {
        panic!("not a dict: {value:?}");
    };
    entries
        .iter()
        .map(|entry| match entry {
            Value::DictEntry(k, v) => match (&**k, &**v) {
                (Value::Str(k), Value::Variant(v)) => (k.clone(), (**v).clone()),
                other => panic!("not a string and a variant: {other:?}"),
            },
            other => panic!("not a dict entry: {other:?}"),
        })
        .collect()
}

/// One authentication line, or `None` once the client has gone.
fn read_line(stream: &mut UnixStream) -> Option<String> {
    let mut line = Vec::new();
    while !line.ends_with(b"\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).ok()?;
        line.push(byte[0]);
    }
    String::from_utf8(line).ok()
}

/// The next whole message, or `None` once the client has gone.
fn receive(stream: &mut UnixStream) -> Option<Message> {
    let mut fixed = [0; FIXED];
    stream.read_exact(&mut fixed).ok()?;
    let mut bytes = Zeroizing::new(vec![0; message_length(&fixed).unwrap()]);
    bytes[..FIXED].copy_from_slice(&fixed);
    stream.read_exact(&mut bytes[FIXED..]).ok()?;
    Some(decode(bytes).unwrap())
}

/// A store whose every operation opens a new connection to `service`.
fn store(service: &Arc<Scripted>, interaction: Interaction) -> SecretServiceStore {
    let service = Arc::clone(service);
    SecretServiceStore::over(
        Box::new(move || {
            let (client, peer) = UnixStream::pair().unwrap();
            let service = Arc::clone(&service);
            thread::spawn(move || service.serve(peer));
            Bus::over(client, 1000, Arc::new(SystemClock), Duration::from_secs(5))
        }),
        interaction,
    )
}

fn on_a_terminal() -> Interaction {
    Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    }
}

fn entry(name: &str, fields: &[(&str, &str)]) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: Some("1".into()),
            created: 7,
            expires: None,
            fields: fields
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
        },
    }
}

fn label(entry: &Entry) -> String {
    format!(
        "droidless {} {}",
        entry.name.as_str(),
        entry.metadata.describe()
    )
}

fn ours(name: &str) -> [(&'static str, &str); 2] {
    [("application", "droidless"), ("droidless-name", name)]
}

/// A locked default collection holding `A@1` with the value `5`.
fn locked_with_an_entry(change: impl FnOnce(&mut State)) -> (Arc<Scripted>, Entry) {
    let service = Scripted::new(|state| {
        state.locked = true;
        change(state);
    });
    let held = entry("A@1", &[]);
    service.seed(&label(&held), &ours("A@1"), &[5]);
    (service, held)
}

#[test]
fn adapter_is_secret_service_when_asked() {
    // Arrange
    let store = store(&Scripted::new(|_| {}), on_a_terminal());
    // Act
    let adapter = store.adapter();
    // Assert
    assert_eq!(adapter, Adapter::SecretService);
}

#[test]
fn contract_passes_when_run_against_a_scripted_service() {
    // Arrange
    let service = Scripted::new(|_| {});
    let (store, other) = (
        store(&service, on_a_terminal()),
        store(&service, on_a_terminal()),
    );
    // Act
    contract::run(&store);
    contract::run_concurrent(&store, &other);
    // Assert
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn put_keeps_one_item_when_the_metadata_changes() {
    // Arrange
    let service = Scripted::new(|_| {});
    let store = store(&service, on_a_terminal());
    let first = entry("A@1", &[("v", "1")]);
    let second = entry("A@1", &[("v", "2")]);
    // Act
    store.put(&first, &Secret::new(vec![1])).unwrap();
    store.put(&second, &Secret::new(vec![2])).unwrap();
    // Assert
    let items = service.items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, label(&second));
    assert_eq!(items[0].value, [2]);
}

#[test]
fn put_sends_two_attributes_and_asks_to_replace_when_an_item_is_put() {
    // Arrange
    let service = Scripted::new(|_| {});
    let store = store(&service, on_a_terminal());
    let put = entry("A@1", &[]);
    // Act
    store.put(&put, &Secret::new(vec![1, 2])).unwrap();
    // Assert
    let calls = service.calls("CreateItem");
    let [properties, Value::Struct(secret), Value::Bool(replace)] = &calls[0][..] else {
        panic!("CreateItem with {:?}", calls[0]);
    };
    let properties = variants(properties);
    assert_eq!(
        strings(&properties[ATTRIBUTES_PROPERTY]),
        BTreeMap::from([
            ("application".to_string(), "droidless".to_string()),
            ("droidless-name".to_string(), "A@1".to_string()),
        ])
    );
    assert!(matches!(&properties[LABEL_PROPERTY], Value::Str(text) if *text == label(&put)));
    assert!(*replace);
    let [
        Value::Path(session),
        Value::Bytes(parameters),
        Value::Bytes(value),
        Value::Str(content_type),
    ] = &secret[..]
    else {
        panic!("the secret is {secret:?}");
    };
    assert_eq!(session, SESSION);
    assert!(parameters.expose().is_empty());
    assert_eq!(value.expose(), [1, 2]);
    assert_eq!(content_type, "application/octet-stream");
}

#[test]
fn get_is_an_input_error_and_prompts_nothing_when_locked_under_no_input() {
    // Arrange
    let (service, held) = locked_with_an_entry(|_| {});
    let interaction = Interaction {
        yes: false,
        no_input: true,
        terminal: true,
    };
    let store = store(&service, interaction);
    // Act
    let error = store.get(&held.name).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert_eq!(
        error.to_string(),
        "[input] this would ask: the keyring's own unlock window — unlock the keyring first"
    );
    assert_eq!(service.calls("Unlock").len(), 1);
    assert!(service.calls("Prompt").is_empty());
}

#[test]
fn get_is_an_input_error_and_prompts_nothing_when_locked_without_a_terminal() {
    // Arrange
    let (service, held) = locked_with_an_entry(|_| {});
    let interaction = Interaction {
        yes: true,
        no_input: false,
        terminal: false,
    };
    let store = store(&service, interaction);
    // Act
    let error = store.get(&held.name).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert!(service.calls("Prompt").is_empty());
}

#[test]
fn get_waits_for_the_prompt_when_the_collection_is_locked_on_a_terminal() {
    // Arrange
    let (service, held) = locked_with_an_entry(|_| {});
    let store = store(&service, on_a_terminal());
    // Act
    let (found, secret) = store.get(&held.name).unwrap().unwrap();
    // Assert
    assert_eq!(found, held);
    assert_eq!(secret.expose(), [5]);
    let members = service.members();
    let position = |member: &str| members.iter().position(|m| m == member).unwrap();
    assert!(position("AddMatch") < position("Prompt"), "{members:?}");
    assert_eq!(service.calls("Prompt")[0].len(), 1);
}

#[test]
fn get_is_a_config_error_when_the_unlock_window_is_dismissed() {
    // Arrange
    let (service, held) = locked_with_an_entry(|state| state.dismiss = true);
    let store = store(&service, on_a_terminal());
    // Act
    let error = store.get(&held.name).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the keyring was not unlocked — unlock the keyring when it asks, then try again"
    );
}

#[test]
fn get_reads_the_alias_again_when_the_first_answer_names_no_collection() {
    // Arrange
    let service = Scripted::new(|state| state.early_aliases = 1);
    let held = entry("A@1", &[]);
    service.seed(&label(&held), &ours("A@1"), &[5]);
    let store = store(&service, on_a_terminal());
    // Act
    let found = store.get(&held.name);
    // Assert
    let (entry, secret) = found.unwrap().unwrap();
    assert_eq!((entry, secret.expose()), (held, &[5][..]));
    assert_eq!(service.calls("ReadAlias").len(), 2);
}

#[test]
fn probe_is_an_error_when_there_is_no_default_collection() {
    // Arrange
    let service = Scripted::new(|state| state.no_default = true);
    let store = store(&service, on_a_terminal());
    // Act
    let error = store.probe().unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the Secret Service has no default collection \
         — set a default keyring (in Seahorse or KWallet), or choose another store with secrets.backend"
    );
}

#[test]
fn get_pings_and_reads_the_alias_before_opening_a_session_when_it_connects() {
    // Arrange
    let service = Scripted::new(|_| {});
    let store = store(&service, on_a_terminal());
    // Act
    let found = store.get(&EntryName::parse("A@1").unwrap()).unwrap();
    // Assert
    assert!(found.is_none());
    let members = service.members();
    let secret_service: Vec<&str> = members
        .iter()
        .map(String::as_str)
        .filter(|m| !matches!(*m, "Hello" | "GetNameOwner" | "AddMatch"))
        .take(3)
        .collect();
    assert_eq!(secret_service, ["Ping", "ReadAlias", "OpenSession"]);
}

#[test]
fn probe_asks_nothing_and_closes_its_session_when_the_collection_is_locked() {
    // Arrange
    let (service, _) = locked_with_an_entry(|_| {});
    let store = store(&service, on_a_terminal());
    // Act
    let probed = store.probe();
    // Assert
    assert!(probed.is_ok(), "{probed:?}");
    let members = service.members();
    assert!(!members.iter().any(|m| m == "Unlock" || m == "Prompt"));
    assert_eq!(members.last().map(String::as_str), Some("Close"));
}

#[test]
fn status_reports_the_lock_and_asks_nothing_when_the_collection_is_locked() {
    // Arrange
    let (service, _) = locked_with_an_entry(|_| {});
    let store = store(&service, on_a_terminal());
    // Act
    let status = store.status().unwrap();
    // Assert
    assert!(status.available);
    assert_eq!(status.locked, Some(true));
    assert_eq!(status.adapter, Adapter::SecretService);
    assert!(service.calls("Unlock").is_empty());
}

#[test]
fn list_skips_items_whose_label_is_not_ours_when_they_share_the_application_attribute() {
    // Arrange
    let service = Scripted::new(|_| {});
    let kept = entry("A@1", &[]);
    service.seed(&label(&kept), &ours("A@1"), &[1]);
    service.seed("B@1 from another program", &ours("B@1"), &[2]);
    service.seed("droidless C@1 not json", &ours("C@1"), &[3]);
    service.seed(&label(&entry("D@1", &[])), &ours("E@1"), &[4]);
    let foreign = entry("F@1", &[]);
    service.seed(
        &label(&foreign),
        &[("application", "other"), ("droidless-name", "F@1")],
        &[5],
    );
    let store = store(&service, on_a_terminal());
    // Act
    let listed = store.list().unwrap();
    // Assert
    assert_eq!(listed, [kept]);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "touches the real Secret Service; CI sets DROIDLESS_TEST_SYSTEM_STORE=1 with gnome-keyring started for the job"]
fn contract_passes_when_run_against_the_system_store() {
    // Arrange
    let env = droidless_core::Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_SYSTEM_STORE"), Some("1"));
    let interaction = Interaction {
        yes: false,
        no_input: true,
        terminal: false,
    };
    let (clock, user_id) = (Arc::new(SystemClock), droidless_sys::user_id());
    let store = SecretServiceStore::new(env.clone(), interaction, clock.clone(), user_id);
    let other = SecretServiceStore::new(env, interaction, clock, user_id);
    store.probe().unwrap();
    // Act
    contract::run(&store);
    contract::run_concurrent(&store, &other);
    // Assert
    assert!(store.list().unwrap().is_empty());
}
