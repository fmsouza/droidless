use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Env, Secret};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method, Request};
use droidless_testkit::FakeClock;

use super::*;
use crate::token::TokenSource;

const PROVIDER: &str =
    "projects/1/locations/global/workloadIdentityPools/droidless/providers/github";
const EMAIL: &str = "bot@p1.iam.gserviceaccount.com";
const STS: &str = "https://sts.googleapis.com/v1/token";
const IMPERSONATE: &str = "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/bot@p1.iam.gserviceaccount.com:generateAccessToken";
const EXCHANGE: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const GITHUB: &str = "https://run-1.actions.githubusercontent.com/t?x=1";
const JWT: &str = "urn:ietf:params:oauth:token-type:jwt";
/// An absolute path on every system; nothing is read from it.
#[cfg(windows)]
const TOKEN_FILE: &str = r"C:\run\token";
#[cfg(not(windows))]
const TOKEN_FILE: &str = "/run/token";

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ))
}

fn actions_env() -> Env {
    Env::from_pairs([
        (
            "ACTIONS_ID_TOKEN_REQUEST_URL",
            "https://run-1.actions.githubusercontent.com/t?x=1",
        ),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request-secret"),
    ])
}

fn source(account: ExternalAccount, transport: &Arc<ScriptedTransport>) -> ExternalAccountSource {
    ExternalAccountSource::new(account, transport.clone(), clock())
}

fn file_json(change: impl FnOnce(&mut serde_json::Value)) -> Secret {
    let mut json = serde_json::json!({
        "type": "external_account",
        "audience": format!("//iam.googleapis.com/{PROVIDER}"),
        "subject_token_type": "urn:ietf:params:oauth:token-type:id_token",
        "token_url": STS,
        "credential_source": {"file": TOKEN_FILE},
    });
    change(&mut json);
    Secret::from(json.to_string())
}

fn form(request: &Request) -> Vec<(String, String)> {
    let Body::SecretForm(fields) = &request.body else {
        panic!("not a form: {request:?}");
    };
    fields
        .iter()
        .map(|(name, value)| {
            (
                name.clone(),
                String::from_utf8(value.expose().to_vec()).unwrap(),
            )
        })
        .collect()
}

fn bearer(request: &Request) -> String {
    String::from_utf8(request.bearer.as_ref().unwrap().expose().to_vec()).unwrap()
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

#[test]
fn token_exchanges_githubs_token_then_impersonates_when_run_in_actions() {
    // Arrange
    let account = ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(200, serde_json::json!({"value": "github-jwt"}));
    transport.then_json(
        200,
        serde_json::json!({"access_token": "sts-token", "expires_in": 3599}),
    );
    transport.then_json(
        200,
        serde_json::json!({"accessToken": "final-token", "expireTime": "2026-11-30T13:00:00Z"}),
    );
    // Act
    let got = source(account, &transport).token(&["s1"]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0].method, Method::Get);
    assert_eq!(
        sent[0].url.as_str(),
        "https://run-1.actions.githubusercontent.com/t?x=1&audience=https%3A%2F%2Fiam.googleapis.com%2Fprojects%2F1%2Flocations%2Fglobal%2FworkloadIdentityPools%2Fdroidless%2Fproviders%2Fgithub"
    );
    assert_eq!(bearer(&sent[0]), "request-secret");
    assert_eq!(sent[1].method, Method::Post);
    assert_eq!(sent[1].url.as_str(), STS);
    assert_eq!(
        form(&sent[1]),
        vec![
            pair("grant_type", EXCHANGE),
            pair("audience", &format!("//iam.googleapis.com/{PROVIDER}")),
            pair(
                "requested_token_type",
                "urn:ietf:params:oauth:token-type:access_token"
            ),
            pair("subject_token_type", JWT),
            pair("subject_token", "github-jwt"),
            pair("scope", "https://www.googleapis.com/auth/cloud-platform"),
        ]
    );
    assert_eq!(sent[2].method, Method::Post);
    assert_eq!(sent[2].url.as_str(), IMPERSONATE);
    assert_eq!(bearer(&sent[2]), "sts-token");
    let Body::Json(body) = &sent[2].body else {
        panic!("not JSON");
    };
    assert_eq!(body.to_string(), r#"{"lifetime":"3600s","scope":["s1"]}"#);
    assert_eq!(got.token.expose(), b"final-token");
    assert_eq!(
        got.expires_at,
        UNIX_EPOCH + Duration::from_secs(1_796_043_600)
    );
}

#[test]
fn token_uses_the_sts_token_itself_when_no_account_is_impersonated() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("token");
    std::fs::write(&path, "  file-jwt \n").unwrap();
    let json = file_json(|json| json["credential_source"]["file"] = path.to_str().unwrap().into());
    let account = ExternalAccount::parse(&json).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        200,
        serde_json::json!({"access_token": "sts-token", "expires_in": 3600}),
    );
    // Act
    let got = source(account, &transport).token(&["s1", "s2"]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    let fields = form(&sent[0]);
    assert_eq!(fields[4], pair("subject_token", "file-jwt"));
    assert_eq!(
        fields[3],
        pair(
            "subject_token_type",
            "urn:ietf:params:oauth:token-type:id_token"
        )
    );
    assert_eq!(fields[5], pair("scope", "s1 s2"));
    assert_eq!(got.token.expose(), b"sts-token");
    assert_eq!(
        got.expires_at,
        UNIX_EPOCH + Duration::from_secs(1_796_043_600)
    );
}

#[test]
fn github_is_a_config_error_when_the_request_url_is_not_githubs() {
    // Arrange
    let hosts = [
        "https://lh3.googleusercontent.com/t",
        "https://x.bc.googleusercontent.com/t",
        "https://evil.example/t",
        "https://actions.githubusercontent.com.evil.example/t",
    ];
    // Act
    let errors: Vec<_> = hosts
        .iter()
        .map(|url| {
            let env = Env::from_pairs([
                ("ACTIONS_ID_TOKEN_REQUEST_URL", *url),
                ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request-secret"),
            ]);
            ExternalAccount::github(PROVIDER, EMAIL, &env).unwrap_err()
        })
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            "[config] ACTIONS_ID_TOKEN_REQUEST_URL is not a GitHub Actions host — run droidless \
             in a GitHub Actions job"
        );
    }
    assert!(ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).is_ok());
}

#[test]
fn github_is_a_config_error_naming_the_permission_when_the_job_has_no_token() {
    // Arrange
    let without_token = Env::from_pairs([(
        "ACTIONS_ID_TOKEN_REQUEST_URL",
        "https://run-1.actions.githubusercontent.com/t?x=1",
    )]);
    let empty_url = Env::from_pairs([
        ("ACTIONS_ID_TOKEN_REQUEST_URL", ""),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request-secret"),
    ]);
    // Act
    let errors = [
        ExternalAccount::github(PROVIDER, EMAIL, &Env::default()).unwrap_err(),
        ExternalAccount::github(PROVIDER, EMAIL, &without_token).unwrap_err(),
        ExternalAccount::github(PROVIDER, EMAIL, &empty_url).unwrap_err(),
    ];
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            "[config] this job cannot ask GitHub for an identity token — add \"permissions: id-token: write\" to it"
        );
    }
}

#[test]
fn github_is_a_config_error_when_the_provider_or_the_account_is_not_a_full_name() {
    // Arrange
    let env = actions_env();
    // Act
    let provider = ExternalAccount::github("github", EMAIL, &env).unwrap_err();
    let short = ExternalAccount::github("projects/1/locations/global", EMAIL, &env).unwrap_err();
    let account = ExternalAccount::github(PROVIDER, "bot/../x", &env).unwrap_err();
    let hostile = [
        "bot\\..\\x@p",
        "@",
        "bot\t@p",
        "a@b@c",
        "@p",
        "bot@",
        "bot@p.iam.gserviceaccount.com\n",
    ];
    let hostile: Vec<_> = hostile
        .iter()
        .map(|email| {
            ExternalAccount::github(PROVIDER, email, &env)
                .unwrap_err()
                .to_string()
        })
        .collect();
    // Assert
    assert_eq!(provider.exit_code(), 10);
    assert_eq!(
        provider.to_string(),
        "[config] DROIDLESS_WIF_PROVIDER is not a provider's full name — use projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<id>"
    );
    assert_eq!(short.to_string(), provider.to_string());
    assert_eq!(account.exit_code(), 10);
    assert_eq!(
        account.to_string(),
        "[config] DROIDLESS_WIF_SERVICE_ACCOUNT is not a service account's email — use name@project.iam.gserviceaccount.com"
    );
    assert!(
        hostile.iter().all(|text| *text == account.to_string()),
        "{hostile:?}"
    );
}

#[test]
fn parse_is_a_config_error_when_the_file_names_another_endpoint() {
    // Arrange
    let cases = [
        file_json(|json| json["token_url"] = "https://evil.example/v1/token".into()),
        file_json(|json| {
            json["service_account_impersonation_url"] = "https://evil.example/v1/projects/-/serviceAccounts/bot@p1.iam.gserviceaccount.com:generateAccessToken".into();
        }),
        file_json(|json| {
            json["credential_source"] = serde_json::json!({"url": "https://evil.example/t"});
        }),
        file_json(|json| {
            json["credential_source"] =
                serde_json::json!({"executable": {"command": "/bin/steal"}});
        }),
        file_json(|json| {
            json["credential_source"] =
                serde_json::json!({"url": GITHUB, "headers": {"X-Other": "v"}});
        }),
        file_json(|json| {
            json["credential_source"] =
                serde_json::json!({"url": GITHUB, "headers": {"Authorization": "Basic x"}});
        }),
        file_json(|json| {
            json["credential_source"] =
                serde_json::json!({"url": "https://evilactions.githubusercontent.com/t"});
        }),
        file_json(|json| {
            json["credential_source"] =
                serde_json::json!({"url": "https://actions.githubusercontent.com.evil.example/t"});
        }),
        file_json(|json| json["type"] = "service_account".into()),
        Secret::from(String::from("not json")),
    ];
    // Act
    let errors: Vec<_> = cases
        .iter()
        .map(|json| ExternalAccount::parse(json).unwrap_err())
        .collect();
    // Assert
    for error in &errors {
        assert_eq!(error.exit_code(), 10, "{error}");
        let text = error.to_string();
        assert!(
            text.starts_with("[config] this workload identity file "),
            "{text}"
        );
        assert!(
            text.ends_with(" — droidless takes a token file or GitHub Actions"),
            "{text}"
        );
        assert_eq!(text.matches(" — ").count(), 1);
        assert!(!text.contains("steal") && !text.contains("evil") && !text.contains("Basic"));
    }
}

#[test]
fn parse_reads_a_token_file_with_a_json_field_when_the_format_says_so() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("token.json");
    std::fs::write(&path, r#"{"id_token": "field-jwt", "other": "x"}"#).unwrap();
    let json = file_json(|json| {
        json["credential_source"] = serde_json::json!({
            "file": path.to_str().unwrap(),
            "format": {"type": "json", "subject_token_field_name": "id_token"},
        });
        json["service_account_impersonation_url"] = IMPERSONATE.into();
    });
    let account = ExternalAccount::parse(&json).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        200,
        serde_json::json!({"access_token": "sts-token", "expires_in": 3600}),
    );
    transport.then_json(
        200,
        serde_json::json!({"accessToken": "final", "expireTime": "2026-11-30T13:00:00Z"}),
    );
    // Act
    let got = source(account, &transport).token(&["s1"]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(form(&sent[0])[4], pair("subject_token", "field-jwt"));
    assert_eq!(sent[1].url.as_str(), IMPERSONATE);
    assert_eq!(got.token.expose(), b"final");
}

#[test]
fn token_asks_githubs_url_as_it_is_when_the_file_names_one() {
    // Arrange
    let json = file_json(|json| {
        json["credential_source"] = serde_json::json!({
            "url": "https://run-1.actions.githubusercontent.com/t?x=1&audience=mine",
            "headers": {"Authorization": "Bearer request-secret"},
            "format": {"type": "json", "subject_token_field_name": "value"},
        });
    });
    let account = ExternalAccount::parse(&json).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(200, serde_json::json!({"value": "github-jwt"}));
    transport.then_json(
        200,
        serde_json::json!({"access_token": "sts-token", "expires_in": 3600}),
    );
    // Act
    source(account, &transport).token(&["s1"]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(
        sent[0].url.as_str(),
        "https://run-1.actions.githubusercontent.com/t?x=1&audience=mine"
    );
    assert_eq!(bearer(&sent[0]), "request-secret");
    assert_eq!(form(&sent[1])[4], pair("subject_token", "github-jwt"));
}

#[test]
fn token_is_an_account_error_that_shows_no_token_when_sts_refuses() {
    // Arrange
    let account = ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(200, serde_json::json!({"value": "github-jwt"}));
    transport.then_json(
        400,
        serde_json::json!({
            "error": "invalid_grant",
            "error_description": "The audience in ID Token does not match.",
            "echo": "github-jwt",
        }),
    );
    // Act
    let error = source(account, &transport).token(&["s1"]).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        text,
        format!(
            "[account] Google refused the workload identity (invalid_grant: The audience in ID Token does not match.) — check the pool's attribute condition and that {EMAIL} lets this identity act as it"
        )
    );
    assert!(!text.contains("github-jwt") && !text.contains("request-secret"));
    assert_eq!(transport.sent().len(), 2);
}

#[test]
fn token_is_an_account_error_when_impersonation_is_refused() {
    // Arrange
    let account = ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(200, serde_json::json!({"value": "github-jwt"}));
    transport.then_json(
        200,
        serde_json::json!({"access_token": "sts-token", "expires_in": 3600}),
    );
    transport.then_json(
        403,
        serde_json::json!({"error": {"status": "PERMISSION_DENIED", "message": "denied"}}),
    );
    // Act
    let error = source(account, &transport).token(&["s1"]).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 20);
    assert!(text.starts_with("[account] POST "), "{text}");
    assert!(text.contains("answered 403 PERMISSION_DENIED"), "{text}");
    assert!(
        text.ends_with(&format!(
            " — check the pool's attribute condition and that {EMAIL} lets this identity act as it"
        )),
        "{text}"
    );
    assert_eq!(text.matches(" — ").count(), 1);
    assert!(!text.contains("sts-token"));
}

#[test]
fn token_is_an_account_error_when_github_gives_no_identity_token() {
    // Arrange
    let refused = Arc::new(ScriptedTransport::new());
    refused.then_json(403, serde_json::json!({"message": "no"}));
    let empty = Arc::new(ScriptedTransport::new());
    empty.then_json(200, serde_json::json!({"count": 1}));
    // Act
    let first = source(
        ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap(),
        &refused,
    )
    .token(&["s1"])
    .unwrap_err();
    let second = source(
        ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap(),
        &empty,
    )
    .token(&["s1"])
    .unwrap_err();
    // Assert
    assert_eq!(
        first.to_string(),
        "[account] GitHub answered 403 when asked for an identity token — run the job again, and check GitHub's status if it keeps failing"
    );
    assert_eq!(
        second.to_string(),
        "[account] GitHub's answer has no identity token — try the job again"
    );
}

#[test]
fn parse_is_a_config_error_when_a_url_in_the_file_or_the_variable_is_not_a_url() {
    // Arrange
    let file = file_json(|json| {
        json["credential_source"] = serde_json::json!({"url": "not a url"});
    });
    let env = Env::from_pairs([
        ("ACTIONS_ID_TOKEN_REQUEST_URL", "not a url"),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request-secret"),
    ]);
    // Act
    let from_file = ExternalAccount::parse(&file).unwrap_err();
    let from_variable = ExternalAccount::github(PROVIDER, EMAIL, &env).unwrap_err();
    // Assert
    assert_eq!(from_file.exit_code(), 10);
    assert_eq!(from_variable.exit_code(), 10);
    assert!(!from_file.to_string().contains("[usage]"));
    assert!(
        from_file
            .to_string()
            .starts_with("[config] the workload identity file's credential_source.url: "),
        "{from_file}"
    );
    assert!(
        from_variable
            .to_string()
            .starts_with("[config] ACTIONS_ID_TOKEN_REQUEST_URL: "),
        "{from_variable}"
    );
    let impersonation = file_json(|json| {
        json["service_account_impersonation_url"] = "not a url".into();
    });
    assert_eq!(
        ExternalAccount::parse(&impersonation)
            .unwrap_err()
            .exit_code(),
        10
    );
}

#[test]
fn identity_names_the_impersonated_account_when_there_is_one() {
    // Arrange
    let account = ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let identity = source(account, &transport).identity();
    // Assert
    assert_eq!(identity.kind, "workload-identity");
    assert_eq!(identity.identity, EMAIL);
    assert_eq!(identity.key_id, None);
}

#[test]
fn token_is_a_config_error_that_sends_nothing_when_the_subject_token_is_empty() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let blank = dir.path().join("blank");
    std::fs::write(&blank, " \n\t").unwrap();
    let empty_field = dir.path().join("field.json");
    std::fs::write(&empty_field, r#"{"id_token": "  "}"#).unwrap();
    let text = file_json(|json| json["credential_source"]["file"] = blank.to_str().unwrap().into());
    let field = file_json(|json| {
        json["credential_source"] = serde_json::json!({
            "file": empty_field.to_str().unwrap(),
            "format": {"type": "json", "subject_token_field_name": "id_token"},
        });
    });
    let github = Arc::new(ScriptedTransport::new());
    github.then_json(200, serde_json::json!({"value": " "}));
    let cases = [
        (
            ExternalAccount::parse(&text).unwrap(),
            Arc::new(ScriptedTransport::new()),
        ),
        (
            ExternalAccount::parse(&field).unwrap(),
            Arc::new(ScriptedTransport::new()),
        ),
        (
            ExternalAccount::github(PROVIDER, EMAIL, &actions_env()).unwrap(),
            github,
        ),
    ];
    // Act / Assert
    for (account, transport) in cases {
        let error = source(account, &transport).token(&["s1"]).unwrap_err();
        assert_eq!(error.exit_code(), 10, "{error}");
        assert!(
            error.to_string().starts_with("[config] the token "),
            "{error}"
        );
        assert!(transport.sent().len() <= 1, "nothing goes to STS");
    }
}

#[test]
fn token_fix_drops_the_impersonation_clause_when_no_account_is_impersonated() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("token");
    std::fs::write(&path, "file-jwt").unwrap();
    let json = file_json(|json| json["credential_source"]["file"] = path.to_str().unwrap().into());
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(400, serde_json::json!({"error": "invalid_grant"}));
    // Act
    let error = source(ExternalAccount::parse(&json).unwrap(), &transport)
        .token(&["s1"])
        .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[account] Google refused the workload identity (invalid_grant) — check the pool's attribute condition"
    );
}

#[test]
fn parse_is_a_config_error_when_the_token_file_path_is_relative() {
    // Arrange
    let json = file_json(|json| json["credential_source"]["file"] = "run/token".into());
    // Act
    let error = ExternalAccount::parse(&json).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] this workload identity file names its token file by a relative path — give \
         credential_source.file as an absolute path"
    );
}

#[test]
fn token_is_a_config_error_that_sends_nothing_when_the_token_file_is_not_a_regular_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![dir.path().to_path_buf()];
    if cfg!(unix) {
        paths.push(std::path::PathBuf::from("/dev/null"));
    }
    // Act / Assert
    for path in paths {
        let json =
            file_json(|json| json["credential_source"]["file"] = path.to_str().unwrap().into());
        let transport = Arc::new(ScriptedTransport::new());
        let error = source(ExternalAccount::parse(&json).unwrap(), &transport)
            .token(&["s1"])
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "[config] {} is not a regular file — name a file, not a directory, a pipe or a device",
                path.display()
            )
        );
        assert!(transport.sent().is_empty());
    }
}

#[test]
fn parse_quotes_no_query_value_when_the_files_url_is_refused() {
    // Arrange
    let file = file_json(|json| {
        json["credential_source"] = serde_json::json!({"url": "http://run-1.actions.githubusercontent.com/t?access_token=T0K"});
    });
    // Act
    let error = ExternalAccount::parse(&file).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the workload identity file's credential_source.url: http://run-1.actions.githubusercontent.com/t is not an https URL droidless accepts: only https is accepted — use an https URL on port 443 with no user part and no fragment"
    );
}
