//! The Console's answers to droidless's reads, built from the values they hold, for tests of the
//! operations and of the commands that drive a [`ScriptedConsole`](crate::ScriptedConsole).
//! Behind the feature `testing`.
//!
//! Each builder writes the shape the read parses, so a value read back from it is the one given.
//! An answer droidless has not seen (ads declared, features it cannot name) is written as the
//! Console's ids, which the read reports as it reports them from the Console.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_manifest::AgeGroup;
use serde_json::{Value, json};

use crate::ops::{ads, app_access, policy, privacy_policy, publishing, target_audience};
use crate::{Access, Audience, PolicyAnswer, PolicyId, Rating};

/// `value` as a varint.
pub(crate) fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(value & 0x7F).unwrap_or(0);
        value >>= 7;
        if value == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

/// Varint field `field` holding `value`.
pub(crate) fn number(field: u64, value: u64) -> Vec<u8> {
    let mut out = varint(field << 3);
    out.extend(varint(value));
    out
}

/// Length-delimited field `field` holding `inner`: a message, text or packed numbers.
pub(crate) fn bytes(field: u64, inner: &[u8]) -> Vec<u8> {
    let mut out = varint((field << 3) | 2);
    out.extend(varint(u64::try_from(inner.len()).unwrap_or(u64::MAX)));
    out.extend_from_slice(inner);
    out
}

/// Field `field` holding `text`.
pub(crate) fn text(field: u64, text: &str) -> Vec<u8> {
    bytes(field, text.as_bytes())
}

/// Field `field` holding `values`, packed.
pub(crate) fn packed(field: u64, values: &[u64]) -> Vec<u8> {
    let inner: Vec<u8> = values.iter().flat_map(|value| varint(*value)).collect();
    bytes(field, &inner)
}

/// A `:startupData` answer: an `Any` of `type_name` holding `payload`.
pub(crate) fn answer(type_name: &str, payload: &[u8]) -> Value {
    json!({"1": {"1": format!("type.googleapis.com/{type_name}"), "2": STANDARD.encode(payload)}})
}

/// The developer's app list, holding each `(app ID, package)` of `apps`, titled by its package.
#[must_use]
pub fn apps(developer: &str, apps: &[(&str, &str)]) -> Value {
    let list: Vec<Value> = apps
        .iter()
        .map(|(id, package)| {
            json!({"1": {"1": {"1": developer}, "2": {"1": id}}, "2": package, "5": package})
        })
        .collect();
    json!({ "1": list })
}

/// The developer's email lists, each `(ID, name, addresses)` of `lists`.
#[must_use]
pub fn email_lists(developer: &str, lists: &[(&str, &str, &[&str])]) -> Value {
    let lists: Vec<Value> = lists
        .iter()
        .map(|(id, name, addresses)| {
            let addresses: Vec<Value> = addresses.iter().map(|a| json!({"1": a})).collect();
            json!({"1": {"1": {"1": developer}, "3": {"1": id}}, "2": name,
                "3": addresses.len(), "4": addresses})
        })
        .collect();
    json!({ "1": lists })
}

/// One track of the tracks answer: its Console `id`, its `name`, the IDs of the email `lists`
/// that test it, its `countries` and whether they are synced with production.
#[must_use]
pub fn track(id: &str, name: &str, lists: &[&str], countries: &[&str], synced: bool) -> Value {
    let lists: Vec<Value> = lists.iter().map(|list| json!({"3": {"1": list}})).collect();
    let countries: Vec<Value> = countries.iter().map(|code| json!({"1": code})).collect();
    let mut availability = json!({ "2": countries });
    if synced && let Some(fields) = availability.as_object_mut() {
        fields.insert("1".to_owned(), json!(true));
    }
    json!({"1": {"3": {"1": id}}, "3": name, "5": {"3": {"1": lists}}, "8": {"1": availability}})
}

/// The app's tracks answer, holding `tracks` (each built by [`track`]).
#[must_use]
pub fn tracks(tracks: &[Value]) -> Value {
    json!({ "1": tracks })
}

/// The store settings' answer: every tag of `all`, `(id, English name)`, the app's tags by id,
/// and, when `category`, a category (`3.1` 33, Travel & Local). The contact details are
/// example.com's.
#[must_use]
pub fn store_settings(all: &[(&str, &str)], app: &[&str], category: bool) -> Value {
    let all: Vec<Value> = all
        .iter()
        .map(|(id, name)| json!({"1": {"1": id}, "2": name, "3": "", "6": 1}))
        .collect();
    let tags = if app.is_empty() {
        json!({ "2": all })
    } else {
        let app: Vec<Value> = app.iter().map(|id| json!({"1": id})).collect();
        json!({ "2": all, "3": app, "5": app })
    };
    let mut answer =
        json!({"2": tags, "4": {"1": "contact@example.com", "3": "https://example.com"}, "5": 1});
    if category && let Some(fields) = answer.as_object_mut() {
        fields.insert("3".to_owned(), json!({"1": 33}));
    }
    answer
}

/// The privacy policy's page data: its address, or none.
#[must_use]
pub fn privacy_policy(url: Option<&str>) -> Value {
    let payload = url.map_or_else(Vec::new, |url| bytes(1, &text(1, url)));
    answer(privacy_policy::STARTUP_TYPE, &payload)
}

/// The ads declaration's page data: `Some(false)` is "no ads", `Some(true)` an answer droidless
/// has not seen (the read refuses it), `None` no answer.
#[must_use]
pub fn ads(contains_ads: Option<bool>) -> Value {
    let payload = match contains_ads {
        None => Vec::new(),
        Some(false) => number(1, 1),
        Some(true) => number(1, 2),
    };
    answer(ads::STARTUP_TYPE, &payload)
}

/// The policy read of declaration `id`, answering `held`. Named features are written as option
/// ids droidless cannot name, as the Console's own are.
#[must_use]
pub fn policy(id: PolicyId, held: &PolicyAnswer) -> Value {
    let question = number(1, id.question());
    let recorded = match (held, id.none()) {
        (PolicyAnswer::Unanswered, _) => None,
        (PolicyAnswer::Answer(yes), _) => {
            Some([question, bytes(9, &number(1, u64::from(*yes)))].concat())
        }
        (PolicyAnswer::Features(features), Some((none, _))) if features.is_empty() => {
            Some([question, bytes(6, &packed(1, &[none]))].concat())
        }
        (PolicyAnswer::Features(_), _) => Some([question, bytes(6, &packed(1, &[1]))].concat()),
        (PolicyAnswer::SetInConsole(ids), _) => {
            Some([question, bytes(6, &packed(1, ids))].concat())
        }
    };
    let payload = recorded.map_or_else(Vec::new, |recorded| bytes(1, &recorded));
    answer(policy::STARTUP_TYPE, &payload)
}

/// App access's page data: restricted or not, and each login without its password.
#[must_use]
pub fn app_access(held: Option<&Access>) -> Value {
    let payload = held.map_or_else(Vec::new, |access| {
        let mut inner = if access.restricted {
            number(1, 1)
        } else {
            Vec::new()
        };
        for login in &access.logins {
            let fields = [
                text(2, &login.username),
                text(4, &login.instructions),
                text(5, &login.name),
            ]
            .concat();
            inner.extend(bytes(2, &fields));
        }
        bytes(1, &inner)
    });
    answer(app_access::STARTUP_TYPE, &payload)
}

/// The target audience's page data: the age groups, and field 11 at 1 when it does not appeal to
/// children.
#[must_use]
pub fn target_audience(held: Option<&Audience>) -> Value {
    let payload = held.map_or_else(Vec::new, |audience| {
        let ids: Vec<u64> = audience
            .ages
            .iter()
            .filter_map(|age| AgeGroup::ALL.iter().position(|known| known == age))
            .filter_map(|index| u64::try_from(index).ok())
            .map(|index| index.saturating_add(1))
            .collect();
        let mut payload = bytes(1, &packed(1, &ids));
        if audience.appeals_to_children == Some(false) {
            payload.extend(number(11, 1));
        }
        payload
    });
    answer(target_audience::STARTUP_TYPE, &payload)
}

/// The submitted questionnaires' overview: `held`'s ratings, or none submitted.
#[must_use]
pub fn content_rating(held: Option<&Rating>) -> Value {
    let Some(rating) = held else {
        return json!({});
    };
    let ratings: Vec<Value> = rating
        .ratings
        .iter()
        .map(|rating| {
            json!({
                "1": rating.authority,
                "4": rating.rating,
                "6": rating.region,
                "7": rating.descriptors,
            })
        })
        .collect();
    json!({"1": [{"2": rating.email, "10": ratings}]})
}

/// The Publishing overview's page data, as recorded with nothing waiting (managed publishing off,
/// last published 2023-11-14T22:13:20Z, field 18 a stand-in token), and, when `pending`, one more
/// field droidless has not seen, as changes waiting would add.
#[must_use]
pub fn publishing(pending: bool) -> Value {
    publishing_managed(1, pending)
}

/// As [`publishing`], with managed publishing's value `managed` (1 is off).
#[must_use]
pub fn publishing_managed(managed: u64, pending: bool) -> Value {
    let mut payload = [
        bytes(1, &number(1, managed)),
        bytes(12, &number(1, 1)),
        text(18, "token"),
        bytes(21, &number(1, 1_700_000_000)),
    ]
    .concat();
    if pending {
        payload.extend(bytes(5, &text(1, "Store listing")));
    }
    answer(publishing::STARTUP_TYPE, &payload)
}
