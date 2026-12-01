use super::*;
use droidless_core::Secret;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

#[test]
fn parse_is_a_usage_error_when_the_url_is_not_one_droidless_accepts() {
    // Arrange
    let texts = [
        "http://iam.googleapis.com/x",
        "https://user@iam.googleapis.com/x",
        "https://user:pw@iam.googleapis.com/x",
        "https://iam.googleapis.com./x",
        "https://iam.googleapis.com:8443/x",
        "https://iam.googleapis.com/x#frag",
        "file:///etc/passwd",
        "not a url",
    ];
    // Act
    let errors: Vec<_> = texts
        .iter()
        .map(|text| Url::parse(text).unwrap_err())
        .collect();
    // Assert
    let codes: Vec<u8> = errors.iter().map(Error::exit_code).collect();
    assert_eq!(codes, vec![64; texts.len()]);
    for (text, error) in texts.iter().zip(&errors) {
        let cut = text.split(['?', '#']).next().unwrap_or(text);
        let start = format!("{cut} is not an https URL droidless accepts: ");
        assert!(
            text.contains('@') || error.cause().starts_with(&start),
            "{error}"
        );
        assert!(error.to_string().contains(" — "), "{error}");
    }
}

#[test]
fn parse_error_omits_the_user_and_password_when_the_url_carries_them() {
    // Arrange
    let text = "https://alice:s3cret@iam.googleapis.com/x?a=1";
    // Act
    let error = Url::parse(text).unwrap_err();
    // Assert
    let shown = error.to_string();
    assert!(!shown.contains("s3cret"), "{shown}");
    assert!(!shown.contains("alice"), "{shown}");
    assert!(
        shown.contains("https://iam.googleapis.com/x is not"),
        "{shown}"
    );
    assert!(!shown.contains("a=1"), "{shown}");
}

#[test]
fn debug_shows_query_names_but_not_values_when_a_url_and_request_are_formatted() {
    // Arrange
    let target = url("https://storage.googleapis.com/o?upload_id=u-9911&alt=media");
    let request = Request::new(Method::Get, target.clone());
    // Act
    let shown = format!("{target:?} {request:?}");
    // Assert
    assert!(shown.contains("?upload_id&alt"), "{shown}");
    assert!(!shown.contains("u-9911"), "{shown}");
    assert!(!shown.contains("media"), "{shown}");
}

#[test]
fn parse_lowercases_the_host_and_accepts_port_443_when_given() {
    // Arrange
    let text = "https://IAM.Googleapis.com:443/V1/x?a=1";
    // Act
    let parsed = url(text);
    // Assert
    assert_eq!(parsed.host(), "iam.googleapis.com");
    assert_eq!(parsed.path(), "/V1/x");
    assert_eq!(parsed.as_str(), "https://iam.googleapis.com/V1/x?a=1");
}

#[test]
fn parse_resolves_dot_segments_when_they_are_encoded() {
    // Arrange
    let text = "https://www.googleapis.com/androidpublisher/%2e%2e/oauth2/x";
    // Act
    let parsed = url(text);
    // Assert
    assert_eq!(parsed.path(), "/oauth2/x");
}

#[test]
fn with_query_replaces_the_parameter_when_it_is_already_there() {
    // Arrange
    let original = url("https://iam.googleapis.com/x?a=1&b=2&a=3");
    // Act
    let changed = original.with_query("a", "9 9");
    let added = original.with_query("c", "4");
    // Assert
    assert_eq!(changed.as_str(), "https://iam.googleapis.com/x?b=2&a=9+9");
    assert_eq!(
        added.as_str(),
        "https://iam.googleapis.com/x?a=1&b=2&a=3&c=4"
    );
    assert_eq!(
        original.as_str(),
        "https://iam.googleapis.com/x?a=1&b=2&a=3"
    );
}

#[test]
fn parse_of_a_method_ignores_case_when_the_name_is_known() {
    // Arrange
    let names = ["get", "PaTcH", "TRACE"];
    // Act
    let parsed = names.map(Method::parse);
    // Assert
    assert_eq!(parsed, [Some(Method::Get), Some(Method::Patch), None]);
    assert_eq!(Method::Delete.as_str(), "DELETE");
    assert!(!Method::Get.changes());
    assert!(Method::Put.changes());
}

#[test]
fn content_type_is_given_by_the_body_when_it_has_one() {
    // Arrange
    let bytes = Body::Bytes {
        content_type: "application/zip".to_string(),
        bytes: vec![1],
    };
    let json = Body::Json(serde_json::json!({}));
    let form = Body::SecretForm(Vec::new());
    // Act
    let types = [
        Body::Empty.content_type(),
        json.content_type(),
        form.content_type(),
        bytes.content_type(),
    ];
    // Assert
    assert_eq!(
        types,
        [
            None,
            Some("application/json"),
            Some("application/x-www-form-urlencoded"),
            Some("application/zip"),
        ]
    );
}

#[test]
fn header_finds_the_value_when_the_name_differs_in_case() {
    // Arrange
    let response = Response {
        status: 200,
        headers: vec![("Content-Type".to_string(), "text/plain".to_string())],
        body: b"{\"a\":1}".to_vec(),
    };
    // Act
    let found = response.header("content-type");
    let missing = response.header("x");
    // Assert
    assert_eq!(found, Some("text/plain"));
    assert_eq!(missing, None);
}

#[test]
fn json_and_ok_read_the_answer_when_the_status_is_2xx_and_the_body_is_json() {
    // Arrange
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: b"{\"a\":1}".to_vec(),
    };
    // Act
    let value = response.json().unwrap();
    // Assert
    assert!(response.ok());
    assert_eq!(value["a"], 1);
}

#[test]
fn json_is_an_error_without_the_body_when_the_body_is_not_json() {
    // Arrange
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: b"hunter2".to_vec(),
    };
    // Act
    let error = response.json().unwrap_err();
    // Assert
    assert!(!error.to_string().contains("hunter2"));
}

#[test]
fn debug_shows_no_body_or_token_when_a_request_and_response_are_formatted_with_debug() {
    // Arrange
    let request = Request::new(Method::Post, url("https://iam.googleapis.com/x"))
        .bearer(Secret::from("tok-123".to_string()))
        .header("X-Note", "header-value-9")
        .body(Body::Json(serde_json::json!({"private": "body-text-7"})));
    let response = Response {
        status: 403,
        headers: Vec::new(),
        body: b"response-body-5".to_vec(),
    };
    // Act
    let shown = format!("{request:?} {response:?}");
    // Assert
    assert!(shown.contains("Post"), "{shown}");
    assert!(shown.contains("https://iam.googleapis.com/x"), "{shown}");
    assert!(shown.contains("<redacted>"), "{shown}");
    assert!(shown.contains("403"), "{shown}");
    assert!(shown.contains("15 bytes"), "{shown}");
    for hidden in [
        "tok-123",
        "body-text-7",
        "response-body-5",
        "header-value-9",
    ] {
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
    }
}

#[test]
fn debug_hides_the_purchase_token_when_a_url_path_holds_one() {
    // Arrange
    let url = Url::parse(
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET?a=1",
    )
    .unwrap();
    // Act
    let text = format!("{url:?}");
    // Assert
    assert!(!text.contains("SECRET"), "{text}");
    assert!(text.contains("/tokens/<redacted>?a"), "{text}");
}

#[test]
fn append_query_keeps_earlier_values_when_the_name_repeats() {
    // Arrange
    let start = url("https://iam.googleapis.com/x?id=a");
    // Act
    let both = start.append_query("id", "b");
    // Assert
    assert_eq!(both.query(), Some("id=a&id=b"));
}

#[test]
fn parse_error_quotes_no_query_or_fragment_when_the_url_carries_them() {
    // Arrange
    let texts = [
        (
            "http://iam.googleapis.com/x?key=K3Y&access_token=T0K",
            "http://iam.googleapis.com/x is not",
        ),
        (
            "https://iam.googleapis.com/x#access_token=T0K",
            "https://iam.googleapis.com/x is not",
        ),
        (
            "http://androidpublisher.googleapis.com/p/purchases/products/a/tokens/PT0KEN?x=1",
            "http://androidpublisher.googleapis.com/p/purchases/products/a/tokens/<redacted> is not",
        ),
    ];
    // Act
    let errors: Vec<_> = texts
        .iter()
        .map(|(text, _)| Url::parse(text).unwrap_err())
        .collect();
    // Assert
    for ((_, start), error) in texts.iter().zip(&errors) {
        let shown = error.to_string();
        assert!(
            error.cause().starts_with(&format!("{start} ")) || error.cause().starts_with(start),
            "{shown}"
        );
        for secret in ["K3Y", "T0K", "PT0KEN", "?"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
        assert_eq!(shown.matches(" — ").count(), 1, "{shown}");
    }
    assert!(
        errors[0]
            .cause()
            .starts_with("http://iam.googleapis.com/x is not an https URL droidless accepts: ")
    );
}
