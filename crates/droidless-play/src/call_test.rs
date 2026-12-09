use serde::Deserialize;

use super::*;

fn spec() -> MediaSpec {
    MediaSpec {
        max_size: 10,
        accept: &["application/octet-stream"],
        has_metadata: false,
    }
}

#[test]
fn segment_encodes_everything_but_unreserved_bytes_when_given_an_address() {
    // Arrange
    let value = "a@b.com";
    // Act
    let plain = segment("email", value).unwrap();
    let slashed = segment("name", "x/y").unwrap();
    let kept = segment("name", "Az09-._~").unwrap();
    // Assert
    assert_eq!(plain, "a%40b.com");
    assert_eq!(slashed, "x%2Fy");
    assert_eq!(kept, "Az09-._~");
}

#[test]
fn segment_encodes_every_byte_of_a_multibyte_character_when_given_one() {
    // Arrange / Act
    let encoded = segment("name", "é").unwrap();
    // Assert
    assert_eq!(encoded, "%C3%A9");
}

#[test]
fn segment_is_a_usage_error_without_the_value_when_it_is_dot_dot() {
    // Arrange
    let values = ["", ".", ".."];
    // Act
    let errors: Vec<Error> = values
        .iter()
        .map(|value| segment("package", value).unwrap_err())
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.stage(), Stage::Usage);
        assert_eq!(error.cause(), "the package given is empty, \".\" or \"..\"");
        assert_eq!(error.fix(), Some("give the real package"));
    }
}

#[test]
fn reserved_keeps_slashes_and_refuses_dot_pieces_when_expanded() {
    // Arrange / Act
    let kept = reserved("name", "developers/1/users/a@b.com").unwrap();
    let dots = reserved("name", "developers/../x").unwrap_err();
    let empty = reserved("name", "a//b").unwrap_err();
    // Assert
    assert_eq!(kept, "developers/1/users/a%40b.com");
    assert_eq!(dots.stage(), Stage::Usage);
    assert!(!dots.cause().contains("developers"));
    assert_eq!(empty.stage(), Stage::Usage);
}

#[test]
fn call_new_puts_the_path_on_the_publisher_host_when_given_a_relative_path() {
    // Arrange / Act
    let call: Call<Empty> = Call::new(
        Method::Get,
        "androidpublisher/v3/applications/a.b",
        Some("App"),
    )
    .unwrap();
    // Assert
    assert_eq!(
        call.request.url.as_str(),
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a.b"
    );
    assert_eq!(call.request.method, Method::Get);
    assert_eq!(call.answer, Some("App"));
    assert!(call.media.is_none());
    assert!(call.paging.is_none());
}

#[test]
fn call_upload_joins_the_path_without_a_double_slash_when_it_starts_with_one() {
    // Arrange / Act
    let call: Call<Empty> = Call::upload("/upload/androidpublisher/v3/x", spec(), None).unwrap();
    // Assert
    assert_eq!(
        call.request.url.as_str(),
        "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/x"
    );
    assert_eq!(call.request.method, Method::Post);
    assert_eq!(call.media, Some(spec()));
}

#[test]
fn call_query_appends_repeated_values_when_given_twice() {
    // Arrange
    let call: Call<Empty> = Call::new(Method::Get, "p", None).unwrap();
    // Act
    let call = call.query("track", "a").query("track", "b c");
    // Assert
    assert_eq!(call.request.url.query(), Some("track=a&track=b+c"));
}

#[test]
fn call_json_sets_a_json_body_when_given_a_serializable_value() {
    // Arrange
    let call: Call<Empty> = Call::new(Method::Post, "p", None).unwrap();
    // Act
    let call = call.json(&serde_json::json!({"a": 1})).unwrap();
    // Assert
    assert!(matches!(call.request.body, Body::Json(ref v) if v["a"] == 1));
}

#[test]
fn call_paged_records_the_paging_when_asked() {
    // Arrange
    let call: Call<Empty> = Call::new(Method::Get, "p", None).unwrap();
    // Act
    let call = call.paged(Paging::TokenPagination);
    // Assert
    assert_eq!(call.paging, Some(Paging::TokenPagination));
}

#[test]
fn media_download_adds_alt_media_when_asked() {
    // Arrange
    let call: Call<Download> = Call::new(Method::Get, "p", None).unwrap();
    // Act
    let call = call.media_download();
    // Assert
    assert_eq!(call.request.url.query(), Some("alt=media"));
}

#[test]
fn download_service_builds_the_call_on_the_download_prefix_when_given_a_path() {
    // Arrange
    let path = "androidpublisher/v3/applications/p/generatedApks/1/downloads/d:download";
    // Act
    let call: Call<Download> = Call::download_service(path, None).unwrap();
    let call = call.media_download();
    // Assert
    assert_eq!(call.request.method, Method::Get);
    assert_eq!(
        call.request.url.path(),
        "/download/androidpublisher/v3/applications/p/generatedApks/1/downloads/d:download"
    );
    assert_eq!(call.request.url.query(), Some("alt=media"));
}

#[test]
fn empty_accepts_any_body_when_deserialized() {
    // Arrange
    let bodies = ["{}", "[1,2]", "\"text\"", "null", "{\"a\":{\"b\":[1]}}"];
    // Act
    let parsed: Vec<bool> = bodies
        .iter()
        .map(|body| Empty::deserialize(&mut serde_json::Deserializer::from_str(body)).is_ok())
        .collect();
    // Assert
    assert_eq!(parsed, vec![true; bodies.len()]);
}

#[test]
fn call_at_builds_on_the_reporting_root_when_the_api_is_reporting() {
    // Arrange
    let path = "v1beta1/apps/p/crashRateMetricSet";
    // Act
    let call = Call::<Empty>::at(Api::Reporting, Method::Get, path, None).unwrap();
    // Assert
    assert_eq!(call.api, Api::Reporting);
    assert_eq!(
        call.request.url.as_str(),
        "https://playdeveloperreporting.googleapis.com/v1beta1/apps/p/crashRateMetricSet"
    );
}

#[test]
fn call_new_and_its_upload_stay_on_the_publisher_when_given_no_api() {
    // Arrange
    let path = "androidpublisher/v3/applications/p/edits";
    // Act
    let plain = Call::<Empty>::new(Method::Post, path, None).unwrap();
    let upload = Call::<Empty>::upload(&format!("/upload/{path}"), spec(), None).unwrap();
    let download = Call::<Download>::download_service(path, None).unwrap();
    // Assert
    for call_api in [plain.api, upload.api, download.api] {
        assert_eq!(call_api, Api::Publisher);
    }
    assert_eq!(
        plain.request.url.as_str(),
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/p/edits"
    );
}

#[test]
fn api_names_the_root_and_scope_droidless_http_allows_when_asked() {
    // Arrange
    let apis = [Api::Publisher, Api::Reporting, Api::Storage];
    // Act
    let named: Vec<(&str, &str)> = apis.iter().map(|api| (api.root(), api.scope())).collect();
    // Assert
    assert_eq!(
        named,
        [
            (
                "https://androidpublisher.googleapis.com/",
                "https://www.googleapis.com/auth/androidpublisher"
            ),
            (
                "https://playdeveloperreporting.googleapis.com/",
                "https://www.googleapis.com/auth/playdeveloperreporting"
            ),
            (
                "https://storage.googleapis.com/",
                "https://www.googleapis.com/auth/devstorage.read_only"
            ),
        ]
    );
    for (root, scope) in named {
        let host = root.trim_start_matches("https://").trim_end_matches('/');
        assert!(
            droidless_http::API_HOSTS.contains(&(host, scope)),
            "{host} {scope}"
        );
    }
}

const REFUSAL: &str = "POST /androidpublisher/v3/applications/a/edits/e:commit answered 403 PERMISSION_DENIED: The alpha track has been upgraded to use open or closed testing; switch back to communities-based testing before using the API for this track.";

#[test]
fn closed_testing_refusal_names_the_track_and_console_path_when_google_refuses_it() {
    // Arrange
    let error = Error::new(Stage::Account, REFUSAL)
        .with_fix("grant it in Play Console under Users and permissions")
        .with_status(403);
    // Act
    let named = closed_testing_refusal(error, "alpha");
    // Assert
    assert_eq!(
        named.to_string(),
        "[testers] alpha uses Play Console's closed testing, whose testers the API cannot change \
         \u{2014} add the group in Play Console under Test and release \u{2192} Closed testing \u{2192} alpha \u{2192} Testers"
    );
    assert_eq!(named.exit_code(), 20);
    assert_eq!(named.status(), Some(403));
}

#[test]
fn closed_testing_refusal_keeps_the_error_when_it_is_any_other_refusal() {
    // Arrange
    let other = Error::new(Stage::Account, "POST /x answered 403 PERMISSION_DENIED: no")
        .with_fix("grant it in Play Console under Users and permissions")
        .with_status(403);
    let not_forbidden = Error::new(Stage::Account, REFUSAL).with_status(409);
    // Act
    let first = closed_testing_refusal(other, "alpha");
    let second = closed_testing_refusal(not_forbidden, "alpha");
    // Assert
    assert_eq!(first.stage(), Stage::Account);
    assert!(
        first
            .fix()
            .is_some_and(|fix| fix.contains("Users and permissions"))
    );
    assert_eq!(second.stage(), Stage::Account);
}
