use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Env, OsRandom, Result, Secret, Stage};
use droidless_http::testing::ScriptedTransport;
use droidless_testkit::{FakeClock, service_account_json};

use super::*;

const EMAIL: &str = "bot@p1.iam.gserviceaccount.com";
const PROVIDER: &str =
    "projects/1/locations/global/workloadIdentityPools/droidless/providers/github";

/// Every way to a credential: a key in the variable, a GitHub job's identity and the store.
fn all_ways() -> Vec<(&'static str, String)> {
    vec![
        (SERVICE_ACCOUNT, service_account_json(EMAIL)),
        ("DROIDLESS_WIF_PROVIDER", PROVIDER.to_string()),
        ("DROIDLESS_WIF_SERVICE_ACCOUNT", EMAIL.to_string()),
        (
            "ACTIONS_ID_TOKEN_REQUEST_URL",
            "https://run-1.actions.githubusercontent.com/t?x=1".to_string(),
        ),
        (
            "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
            "request-secret".to_string(),
        ),
    ]
}

fn without(pairs: &[(&'static str, String)], name: &str) -> Vec<(&'static str, String)> {
    pairs
        .iter()
        .filter(|(key, _)| *key != name)
        .cloned()
        .collect()
}

/// What the command line's lookup does: the variable first, else the store, which holds `stored`.
fn variable_else(env: &Env, stored: Secret) -> impl Fn() -> Result<Option<Found>> + '_ {
    move || {
        Ok(Some(match env.get(SERVICE_ACCOUNT) {
            Some(json) => Found {
                json: Secret::from(json.to_string()),
                origin: Origin::Environment,
            },
            None => Found {
                json: stored.clone(),
                origin: Origin::Store,
            },
        }))
    }
}

fn choose(env: &Env, lookup: &dyn Fn() -> Result<Option<Found>>) -> Result<Chosen> {
    api_credential(
        env,
        Some("123"),
        lookup,
        Arc::new(ScriptedTransport::new()),
        Arc::new(FakeClock::at(
            UNIX_EPOCH + Duration::from_secs(1_796_040_000),
        )),
        Arc::new(OsRandom),
    )
}

#[test]
fn api_credential_takes_the_variable_before_federation_and_the_store_when_all_exist() {
    // Arrange
    let all = all_ways();
    let no_variable = without(&all, SERVICE_ACCOUNT);
    let store_only = without(&no_variable, "DROIDLESS_WIF_PROVIDER");
    let stored = Secret::from(service_account_json(EMAIL));
    // Act
    let origins: Vec<Origin> = [all, no_variable, store_only]
        .into_iter()
        .map(|pairs| {
            let env = Env::from_pairs(pairs);
            choose(&env, &variable_else(&env, stored.clone()))
                .unwrap()
                .origin
        })
        .collect();
    // Assert
    assert_eq!(
        origins,
        [Origin::Environment, Origin::Github, Origin::Store]
    );
}

#[test]
fn api_credential_takes_the_file_variable_before_federation_when_both_are_set() {
    // Arrange
    let mut pairs = without(&all_ways(), SERVICE_ACCOUNT);
    pairs.push((
        "DROIDLESS_SERVICE_ACCOUNT_FILE",
        "/keys/key.json".to_string(),
    ));
    let env = Env::from_pairs(pairs);
    let json = Secret::from(service_account_json(EMAIL));
    let lookup = || {
        Ok(Some(Found {
            json: json.clone(),
            origin: Origin::File,
        }))
    };
    // Act
    let chosen = choose(&env, &lookup).unwrap();
    // Assert
    assert_eq!(chosen.origin, Origin::File);
    assert_eq!(chosen.source.identity().kind, "service-account");
}

#[test]
fn api_credential_is_an_account_error_naming_both_ways_when_there_is_none() {
    // Arrange
    let env = Env::from_pairs([("HOME", "/home/me")]);
    // Act
    let error = choose(&env, &|| Ok(None)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] there is no API credential for developer 123 — run droidless auth \
         service-account import --developer 123, or set DROIDLESS_SERVICE_ACCOUNT_FILE"
    );
}

#[test]
fn api_credential_names_no_developer_in_the_fix_when_none_is_given() {
    // Arrange
    let env = Env::from_pairs([("HOME", "/home/me")]);
    // Act
    let error = api_credential(
        &env,
        None,
        &|| Ok(None),
        Arc::new(ScriptedTransport::new()),
        Arc::new(FakeClock::at(
            UNIX_EPOCH + Duration::from_secs(1_796_040_000),
        )),
        Arc::new(OsRandom),
    )
    .map(|_| ())
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] there is no API credential — run droidless auth service-account import, or \
         set DROIDLESS_SERVICE_ACCOUNT_FILE"
    );
}

#[test]
fn api_credential_builds_a_federation_source_when_the_stored_json_is_an_external_account() {
    // Arrange
    let env = Env::from_pairs([("HOME", "/home/me")]);
    let json = Secret::from(
        serde_json::json!({
            "type": "external_account",
            "audience": format!("//iam.googleapis.com/{PROVIDER}"),
            "subject_token_type": "urn:ietf:params:oauth:token-type:id_token",
            "token_url": "https://sts.googleapis.com/v1/token",
            "credential_source": {"file": if cfg!(windows) { r"C:\run\token" } else { "/run/token" }},
        })
        .to_string(),
    );
    // Act
    let chosen = choose(&env, &variable_else(&env, json)).unwrap();
    // Assert
    assert_eq!(chosen.origin, Origin::Store);
    assert_eq!(chosen.source.identity().kind, "workload-identity");
}

#[test]
fn api_credential_is_a_config_error_naming_where_the_json_came_from_when_it_is_not_a_key() {
    // Arrange
    let bad = Secret::from(String::from(
        r#"{"type":"service_account","private_key":"LEAK"}"#,
    ));
    let env = Env::from_pairs([("DROIDLESS_SERVICE_ACCOUNT_FILE", "/keys/bad.json")]);
    let found = |origin| {
        let bad = bad.clone();
        move || {
            Ok(Some(Found {
                json: bad.clone(),
                origin,
            }))
        }
    };
    // Act
    let errors: Vec<_> = [Origin::Environment, Origin::File, Origin::Store]
        .into_iter()
        .map(|origin| choose(&env, &found(origin)).unwrap_err())
        .collect();
    // Assert
    let named = [
        "DROIDLESS_SERVICE_ACCOUNT: ",
        "/keys/bad.json",
        "the secret store",
    ];
    for (error, name) in errors.iter().zip(named) {
        let text = error.to_string();
        assert_eq!(error.stage(), Stage::Config);
        assert!(text.contains(name), "{text}");
        assert!(text.contains("is not a service-account key"), "{text}");
        assert!(!text.contains("LEAK"), "{text}");
        assert_eq!(text.matches(" — ").count(), 1, "{text}");
    }
}

#[test]
fn api_credential_is_a_config_error_when_the_json_is_a_persons_login() {
    // Arrange
    let env = Env::from_pairs([("HOME", "/home/me")]);
    let login = Secret::from(String::from(
        r#"{"type":"authorized_user","client_id":"i","client_secret":"LEAK","refresh_token":"r"}"#,
    ));
    // Act
    let error = choose(&env, &variable_else(&env, login)).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.starts_with("[config] the secret store"), "{text}");
    assert!(!text.contains("LEAK"), "{text}");
}

#[test]
fn api_credential_is_a_config_error_naming_the_variable_when_federation_lacks_an_account() {
    // Arrange
    let env = Env::from_pairs(without(
        &without(&all_ways(), SERVICE_ACCOUNT),
        "DROIDLESS_WIF_SERVICE_ACCOUNT",
    ));
    // Act
    let error = choose(&env, &|| Ok(None)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error.cause().contains("DROIDLESS_WIF_SERVICE_ACCOUNT"),
        "{error}"
    );
}
