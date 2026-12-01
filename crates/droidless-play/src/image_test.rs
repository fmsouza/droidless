use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Response, Url};
use droidless_testkit::{RecordingSleeper, api_client, png, sha256_hex, token_answer};

use super::*;

const ADDRESS: &str = "https://play-lh.googleusercontent.com/abc=s0";

fn play(transport: &Arc<ScriptedTransport>) -> Play {
    Play::new(
        api_client(transport).unwrap(),
        Arc::new(RecordingSleeper::new()),
    )
}

fn address(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn answer(transport: &ScriptedTransport, status: u16, body: Vec<u8>) {
    transport.then(Response {
        status,
        headers: vec![("content-type".to_string(), "image/png".to_string())],
        body,
    });
}

#[test]
fn image_address_appends_s0_when_the_url_has_no_size() {
    // Arrange
    let url = "https://play-lh.googleusercontent.com/abc";
    // Act
    let found = image_address(url);
    // Assert
    assert_eq!(found.unwrap().as_str(), ADDRESS);
}

#[test]
fn image_address_keeps_the_url_when_it_names_a_size_or_has_a_query() {
    // Arrange
    let sized = "https://lh3.googleusercontent.com/abc=w720";
    let queried = "https://lh3.googleusercontent.com/abc?x=1";
    // Act
    let (sized_found, queried_found) = (image_address(sized), image_address(queried));
    // Assert
    assert_eq!(sized_found.unwrap().as_str(), sized);
    assert_eq!(queried_found.unwrap().as_str(), queried);
}

#[test]
fn image_address_is_none_when_the_host_is_not_googleusercontent() {
    // Arrange
    let urls = [
        "https://example.com/a",
        "https://googleusercontent.com.evil.example/a",
        "https://evilgoogleusercontent.com/a",
        "http://lh3.googleusercontent.com/a",
        "not a url",
    ];
    // Act
    let found: Vec<Option<Url>> = urls.iter().map(|url| image_address(url)).collect();
    // Assert
    assert!(found.iter().all(Option::is_none), "{found:?}");
    assert!(image_address("https://lh3.googleusercontent.com/a").is_some());
}

#[test]
fn fetch_image_sends_no_token_when_it_downloads() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    let bytes = png(512, 512, false, 1);
    answer(&transport, 200, bytes.clone());
    // Act
    let fetched = play.fetch_image(&address(ADDRESS)).unwrap();
    // Assert
    assert_eq!(sha256_hex(&fetched), sha256_hex(&bytes));
    let sent = transport.sent();
    assert_eq!(sent.len(), 1, "no token was asked for");
    assert!(sent[0].bearer.is_none());
    assert!(!sent[0].headers.iter().any(
        |(name, _)| name.eq_ignore_ascii_case("authorization") || name == "x-goog-user-project"
    ));
    assert_eq!(sent[0].url.as_str(), ADDRESS);
}

#[test]
fn fetch_image_refuses_more_than_fifteen_mib_when_the_answer_is_larger() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    let size = usize::try_from(MAX_IMAGE).unwrap();
    answer(&transport, 200, vec![0; size + 1]);
    answer(&transport, 200, vec![0; size]);
    // Act
    let refused = play.fetch_image(&address(ADDRESS)).unwrap_err();
    let exact = play.fetch_image(&address(ADDRESS)).unwrap();
    // Assert
    assert_eq!(refused.exit_code(), 20);
    assert_eq!(
        refused.to_string(),
        "[account] GET play-lh.googleusercontent.com sent more than 15728640 bytes for one \
         image — report it; Play stores images of at most 15 MiB"
    );
    assert_eq!(exact.len(), size);
}

#[test]
fn fetch_image_is_its_own_error_without_the_path_when_the_answer_is_404() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    answer(&transport, 404, b"gone".to_vec());
    // Act
    let error = play.fetch_image(&address(ADDRESS)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] GET play-lh.googleusercontent.com answered 404 — run droidless store pull \
         again; report it if it repeats"
    );
    assert!(!error.to_string().contains("abc"));
    assert_eq!(transport.sent().len(), 1, "the only call is the image's");
}

#[test]
fn fetch_image_sends_nothing_when_the_host_is_not_an_image_host() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    token_answer(&transport);
    // Act
    let error = play
        .fetch_image(&address(
            "https://androidpublisher.googleapis.com/secret-path",
        ))
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert!(
        error.to_string().ends_with("— report this as a bug"),
        "{error}"
    );
    assert!(!error.to_string().contains("secret-path"));
    assert!(transport.sent().is_empty());
}
