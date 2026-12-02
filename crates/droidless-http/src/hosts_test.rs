use droidless_core::Secret;

use super::*;
use crate::{Method, Request};

const ANDROIDPUBLISHER_SCOPE: &str = "https://www.googleapis.com/auth/androidpublisher";

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

#[test]
fn api_url_is_a_usage_error_when_the_target_only_looks_like_googles() {
    // Arrange
    let targets = [
        "http://androidpublisher.googleapis.com/androidpublisher/v3/x",
        "https://androidpublisher.googleapis.com@evil.example/androidpublisher/v3/x",
        "https://user:pw@androidpublisher.googleapis.com/androidpublisher/v3/x",
        "https://androidpublisher.googleapis.com.evil.example/androidpublisher/v3/x",
        "https://androidpublisher.googleapis.com./androidpublisher/v3/x",
        "https://androidpublisher.googleapis.com:8443/androidpublisher/v3/x",
        "https://www.googleapis.com/oauth2/v3/userinfo",
        "https://www.googleapis.com/androidpublisher/%2e%2e/oauth2/x",
        "/androidpublisher/../oauth2/v3/x",
        "https://iam.googleapis.com/v1/projects/p/serviceAccounts",
        "https://evil.example/androidpublisher/v3/x",
        "//evil.example/androidpublisher/v3/x",
        "tcp://androidpublisher.googleapis.com/androidpublisher/v3/x",
        "androidpublisher/v3/x",
    ];
    // Act
    let codes: Vec<Option<u8>> = targets
        .iter()
        .map(|target| api_url(target).err().map(|error| error.exit_code()))
        .collect();
    // Assert
    assert_eq!(codes, vec![Some(64); targets.len()]);
}

#[test]
fn api_url_gives_the_host_and_its_scope_when_the_target_is_accepted() {
    // Arrange
    let publisher = "androidpublisher.googleapis.com";
    let cases = [
        (
            "/androidpublisher/v3/applications/a/edits",
            publisher,
            ANDROIDPUBLISHER_SCOPE,
        ),
        (
            "https://ANDROIDPUBLISHER.googleapis.com/androidpublisher/v3/x",
            publisher,
            ANDROIDPUBLISHER_SCOPE,
        ),
        (
            "https://www.googleapis.com/upload/androidpublisher/v3/x",
            "www.googleapis.com",
            ANDROIDPUBLISHER_SCOPE,
        ),
        (
            "https://playdeveloperreporting.googleapis.com/v1beta1/apps:search",
            "playdeveloperreporting.googleapis.com",
            "https://www.googleapis.com/auth/playdeveloperreporting",
        ),
        (
            "https://storage.googleapis.com/storage/v1/b/pubsite_prod_1/o",
            "storage.googleapis.com",
            "https://www.googleapis.com/auth/devstorage.read_only",
        ),
    ];
    // Act
    let found: Vec<(String, String)> = cases
        .iter()
        .map(|(target, _, _)| {
            let (url, scope) = api_url(target).unwrap();
            (url.host().to_string(), scope.to_string())
        })
        .collect();
    // Assert
    let expected: Vec<(String, String)> = cases
        .iter()
        .map(|(_, host, scope)| (host.to_string(), scope.to_string()))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn api_url_refusal_names_the_four_hosts_when_the_host_is_not_googles() {
    // Arrange
    let other = "https://evil.example/x";
    let schemeless = "androidpublisher/v3/x";
    // Act
    let error = api_url(other).unwrap_err();
    let hint = api_url(schemeless).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] droidless api accepts only Google Play's API hosts (androidpublisher.googleapis.com, www.googleapis.com, playdeveloperreporting.googleapis.com, storage.googleapis.com) — use a URL under https://androidpublisher.googleapis.com/androidpublisher/"
    );
    assert_eq!(
        hint.to_string(),
        "[usage] give the full https URL for another Google API — or start the target with /androidpublisher/ for the Play API"
    );
}

#[test]
fn check_is_an_account_error_when_the_host_is_not_listed() {
    // Arrange
    let hosts = Hosts::google();
    let other = url("https://example.com/");
    // Act
    let error = hosts.check(&other).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.cause(), "droidless does not talk to example.com");
}

#[test]
fn check_accepts_the_listed_hosts_when_they_are_google_s() {
    // Arrange
    let listed = [
        "androidpublisher.googleapis.com",
        "www.googleapis.com",
        "playdeveloperreporting.googleapis.com",
        "storage.googleapis.com",
        "oauth2.googleapis.com",
        "sts.googleapis.com",
        "iamcredentials.googleapis.com",
        "iam.googleapis.com",
        "cloudresourcemanager.googleapis.com",
        "serviceusage.googleapis.com",
    ];
    // Act
    let refused: Vec<&str> = listed
        .into_iter()
        .filter(|host| {
            Hosts::google()
                .check(&url(&format!("https://{host}/x")))
                .is_err()
        })
        .collect();
    // Assert
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn check_accepts_githubs_token_host_when_it_ends_in_the_actions_suffix() {
    // Arrange
    let hosts = Hosts::google();
    let run = url("https://run-1.actions.githubusercontent.com/x");
    let lookalike = url("https://actions.githubusercontent.com.evil.example/");
    let bare = url("https://actions.githubusercontent.com/");
    // Act
    let results = [
        hosts.check(&run),
        hosts.check(&lookalike),
        hosts.check(&bare),
    ];
    // Assert
    assert!(results[0].is_ok());
    assert!(results[1].is_err());
    assert!(results[2].is_err());
}

#[test]
fn check_accepts_an_image_host_when_it_ends_in_googleusercontent() {
    // Arrange
    let hosts = Hosts::google();
    let image = url("https://lh3.googleusercontent.com/abc=s0");
    let lookalike = url("https://evilgoogleusercontent.com/abc");
    let bare = url("https://googleusercontent.com/abc");
    // Act
    let results = [
        hosts.check(&image),
        hosts.check(&lookalike),
        hosts.check(&bare),
    ];
    // Assert
    assert!(IMAGE_SUFFIX.starts_with('.'));
    assert!(results[0].is_ok(), "{:?}", results[0]);
    assert_eq!(results[1].as_ref().unwrap_err().exit_code(), 20);
    assert_eq!(results[2].as_ref().unwrap_err().exit_code(), 20);
}

#[test]
fn check_request_refuses_a_bearer_when_the_host_is_an_image_host() {
    // Arrange
    let hosts = Hosts::google();
    let address = url("https://lh3.googleusercontent.com/abc=s0");
    let with_token = Request::new(Method::Get, address.clone()).bearer(Secret::new(b"t".to_vec()));
    let without = Request::new(Method::Get, address);
    let api = Request::new(
        Method::Get,
        url("https://androidpublisher.googleapis.com/x"),
    )
    .bearer(Secret::new(b"t".to_vec()));
    // Act
    let refused = hosts.check_request(&with_token).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 2);
    assert_eq!(
        refused.to_string(),
        "[run] droidless sends no token to lh3.googleusercontent.com — report this as a bug"
    );
    assert!(hosts.check_request(&without).is_ok());
    assert!(hosts.check_request(&api).is_ok());
}

#[test]
fn check_request_refuses_a_bearer_token_when_the_host_is_dl_google_com() {
    // Arrange
    let hosts = Hosts::google();
    let address = url("https://dl.google.com/android/repository/tools.zip");
    let with_token = Request::new(Method::Get, address.clone()).bearer(Secret::new(b"t".to_vec()));
    let without = Request::new(Method::Get, address);
    // Act
    let refused = hosts.check_request(&with_token).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 2);
    assert_eq!(
        refused.to_string(),
        "[run] droidless sends no token to dl.google.com — report this as a bug"
    );
    assert!(hosts.check_request(&without).is_ok());
}

#[test]
fn route_is_the_url_itself_when_no_test_endpoint_is_set() {
    // Arrange
    let target = url("https://oauth2.googleapis.com/token?a=1");
    // Act
    let routed = Hosts::google().route(&target);
    // Assert
    assert_eq!(routed, "https://oauth2.googleapis.com/token?a=1");
}

#[cfg(feature = "test-endpoint")]
mod test_endpoint {
    use super::*;
    use droidless_core::Env;

    fn hosts(endpoint: &str) -> droidless_core::Result<Hosts> {
        Hosts::from_env(&Env::from_pairs([("DROIDLESS_TEST_ENDPOINT", endpoint)]))
    }

    #[test]
    fn route_sends_the_request_to_the_loopback_address_given_when_the_test_endpoint_is_set() {
        // Arrange
        let token = url("https://oauth2.googleapis.com/token");
        let with_query = url("https://iam.googleapis.com/v1/x?a=1&b=2");
        // Act
        let v4 = hosts("http://127.0.0.1:4010").unwrap();
        let v6 = hosts("http://[::1]:4010").unwrap();
        // Assert
        assert_eq!(
            v4.route(&token),
            "http://127.0.0.1:4010/oauth2.googleapis.com/token"
        );
        assert_eq!(
            v6.route(&token),
            "http://[::1]:4010/oauth2.googleapis.com/token"
        );
        assert_eq!(
            v4.route(&with_query),
            "http://127.0.0.1:4010/iam.googleapis.com/v1/x?a=1&b=2"
        );
        assert!(v4.check(&url("https://example.com/")).is_err());
    }

    #[test]
    fn from_env_is_a_config_error_when_the_test_endpoint_is_not_loopback() {
        // Arrange
        let endpoints = [
            "http://10.0.0.1:80",
            "https://127.0.0.1:1",
            "http://localhost:1",
            "http://127.0.0.1",
        ];
        // Act
        let errors: Vec<Option<String>> = endpoints
            .iter()
            .map(|endpoint| hosts(endpoint).err().map(|error| error.to_string()))
            .collect();
        // Assert
        let expected = Some(
            "[config] DROIDLESS_TEST_ENDPOINT must be a loopback address with a port — set it to http://127.0.0.1:<port> or http://[::1]:<port>, or unset it".to_string(),
        );
        assert_eq!(errors, vec![expected; endpoints.len()]);
    }

    #[test]
    fn from_env_is_google_alone_when_the_test_endpoint_is_not_set() {
        // Arrange
        let env = Env::from_pairs::<[(&str, &str); 0], _, _>([]);
        // Act
        let hosts = Hosts::from_env(&env).unwrap();
        // Assert
        assert_eq!(hosts, Hosts::google());
    }
}

#[test]
fn api_url_puts_a_bare_upload_path_on_the_publisher_host_when_given_one() {
    // Arrange
    let upload = "/upload/androidpublisher/v3/applications/a/edits/1/bundles";
    let escape = "/upload/androidpublisher/../../oauth2/x";
    // Act
    let (url, _scope) = api_url(upload).unwrap();
    let error = api_url(escape).unwrap_err();
    // Assert
    assert_eq!(url.host(), "androidpublisher.googleapis.com");
    assert_eq!(url.path(), upload);
    assert_eq!(error.exit_code(), 64);
}

#[test]
fn hosts_accept_pubsub_when_a_cloud_call_goes_there() {
    // Arrange
    let hosts = Hosts::google();
    let topic = url("https://pubsub.googleapis.com/v1/projects/p1/topics/play-notifications");
    // Act
    let checked = hosts.check(&topic);
    let as_api = api_url("https://pubsub.googleapis.com/v1/projects/p1/topics/t");
    // Assert
    assert!(checked.is_ok(), "{checked:?}");
    assert_eq!(as_api.unwrap_err().exit_code(), 64);
}
