use droidless_core::{Error, Secret, Stage, fs};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::testing::ScriptedTransport;
use crate::{Body, Failure, Method, Transport, Url};

const SIZE: usize = 614_400;
const SMALL_CHUNK: usize = 262_144;
const MEDIA_TYPE: &str = "application/x-test-media";
const PATH: &str = "/upload/androidpublisher/v3/applications/a/edits/e/bundles";
const SESSION: &str = "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/applications/a/edits/e/bundles?uploadType=resumable&upload_id=U1secret";

fn content(size: usize) -> Vec<u8> {
    (0..size).map(|i| u8::try_from(i % 251).unwrap()).collect()
}

/// A file holding `bytes`, opened; the directory removes it when dropped.
fn scratch(bytes: &[u8]) -> (TempDir, OpenFile) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.aab");
    fs::write_new_private(&path, bytes).unwrap();
    let file = fs::open(&path).unwrap();
    (dir, file)
}

fn target() -> Request {
    Request::new(
        Method::Post,
        Url::parse(&format!("https://androidpublisher.googleapis.com{PATH}")).unwrap(),
    )
}

fn media(file: &mut OpenFile, protocol: Protocol) -> Media<'_> {
    Media {
        file,
        content_type: MEDIA_TYPE,
        max_size: None,
        protocol,
        chunk: SMALL_CHUNK,
    }
}

fn answer(status: u16, headers: &[(&str, &str)]) -> Response {
    Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        body: Vec::new(),
    }
}

fn session_opened(transport: &ScriptedTransport) {
    transport.then(answer(200, &[("Location", SESSION)]));
}

fn resume_incomplete(transport: &ScriptedTransport, range: &str) {
    transport.then(answer(308, &[("Range", range)]));
}

fn run(transport: &ScriptedTransport, target: &Request, media: Media<'_>) -> Result<Response> {
    upload(
        &mut |request| transport.send(&request).map_err(Error::from),
        target,
        media,
    )
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn bytes_of(request: &Request) -> (&str, &[u8]) {
    match &request.body {
        Body::Bytes {
            content_type,
            bytes,
        } => (content_type, bytes),
        other => panic!("the body is not bytes: {other:?}"),
    }
}

fn is_status_query(request: &Request) -> bool {
    request.method == Method::Put
        && header(request, "Content-Range") == Some("bytes */614400")
        && matches!(request.body, Body::Empty)
}

#[test]
fn upload_sends_one_media_request_when_the_file_is_under_the_simple_limit() {
    // Arrange
    let bytes = content(SIZE);
    let (_dir, mut file) = scratch(&bytes);
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({"versionCode": 7}));
    // Act
    let response = run(&transport, &target(), media(&mut file, Protocol::Auto)).unwrap();
    // Assert
    assert_eq!(response.json().unwrap(), json!({"versionCode": 7}));
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url.path(), PATH);
    assert_eq!(sent[0].url.query(), Some("uploadType=media"));
    let (content_type, body) = bytes_of(&sent[0]);
    assert_eq!(content_type, MEDIA_TYPE);
    assert_eq!(body, bytes.as_slice());
}

#[test]
fn upload_sends_multipart_related_when_the_target_has_metadata() {
    // Arrange
    let mut bytes = b"droidless-0".to_vec();
    bytes.extend(content(SIZE - bytes.len()));
    let (_dir, mut file) = scratch(&bytes);
    let metadata = json!({"title": "droidless-1"});
    let target = target().body(Body::Json(metadata.clone()));
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    // Act
    run(&transport, &target, media(&mut file, Protocol::Auto)).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url.query(), Some("uploadType=multipart"));
    let (content_type, body) = bytes_of(&sent[0]);
    assert_eq!(content_type, "multipart/related; boundary=droidless-2");
    let mut expected = format!(
        "--droidless-2\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
         --droidless-2\r\nContent-Type: {MEDIA_TYPE}\r\n\r\n"
    )
    .into_bytes();
    expected.extend_from_slice(&bytes);
    expected.extend_from_slice(b"\r\n--droidless-2--\r\n");
    assert_eq!(body, expected.as_slice());
}

#[test]
fn boundary_takes_the_smallest_free_number_when_parts_hold_earlier_ones() {
    // Arrange
    let metadata = b"{\"a\": \"droidless-0 droidless-1\"}".as_slice();
    let bytes = b"x droidless-123 droidless-3 droidless-007 droidless-".as_slice();
    // Act
    let both = boundary(&[metadata, bytes]);
    let none = boundary(&[b"nothing here".as_slice()]);
    let prefixes = boundary(&[b"droidless-0 droidless-123".as_slice()]);
    let zero_run = boundary(&[b"droidless-01 droidless-12".as_slice()]);
    // Assert
    assert_eq!(both, "droidless-2");
    assert_eq!(none, "droidless-0");
    assert_eq!(prefixes, "droidless-2");
    assert_eq!(zero_run, "droidless-2");
}

#[test]
fn boundary_finishes_quickly_when_a_part_repeats_the_stem_many_times() {
    // Arrange
    let part: Vec<u8> = (0..20_000)
        .flat_map(|n| format!("droidless-{n}").into_bytes())
        .collect();
    let mut steps = 0;
    // Act
    let chosen = boundary_counted(&[part.as_slice()], &mut steps);
    // Assert
    assert_eq!(chosen, "droidless-20000");
    let length = u64::try_from(part.len()).unwrap();
    assert!(steps < 20 * length, "{steps} steps for {length} bytes");
}

#[test]
fn upload_is_exit_20_and_says_the_session_ended_when_a_chunk_answers_410() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    transport.then_json(410, json!({"error": {"status": "GONE"}}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] PUT {PATH} answered 410: the upload session ended before the file was sent — run it again"
        )
    );
    assert_eq!(transport.sent().len(), 2);
}

#[test]
fn upload_sends_the_bearer_on_every_chunk_when_resumable() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-262143");
    resume_incomplete(&transport, "bytes=0-524287");
    transport.then_json(200, json!({}));
    let target = target().bearer(Secret::new(b"t0ken".to_vec()));
    // Act
    run(&transport, &target, media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 4);
    for request in &sent {
        let bearer = request.bearer.as_ref().map(Secret::expose);
        assert_eq!(bearer, Some(b"t0ken".as_slice()), "{request:?}");
    }
}

#[test]
fn upload_opening_request_carries_its_headers_when_resumable() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-262143");
    resume_incomplete(&transport, "bytes=0-524287");
    transport.then_json(200, json!({}));
    let target = target().header("X-Goog-Api-Format-Version", "2");
    // Act
    run(&transport, &target, media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(header(&sent[0], "X-Goog-Api-Format-Version"), Some("2"));
    assert_eq!(header(&sent[0], "X-Upload-Content-Type"), Some(MEDIA_TYPE));
    assert_eq!(header(&sent[1], "X-Goog-Api-Format-Version"), None);
}

#[test]
fn upload_sends_the_file_in_chunks_when_resumable_is_asked() {
    // Arrange
    let bytes = content(SIZE);
    let (_dir, mut file) = scratch(&bytes);
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-262143");
    resume_incomplete(&transport, "bytes=0-524287");
    transport.then_json(200, json!({"versionCode": 7}));
    // Act
    let response = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    assert_eq!(response.json().unwrap(), json!({"versionCode": 7}));
    let sent = transport.sent();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url.path(), PATH);
    assert_eq!(sent[0].url.query(), Some("uploadType=resumable"));
    assert_eq!(header(&sent[0], "X-Upload-Content-Type"), Some(MEDIA_TYPE));
    assert_eq!(header(&sent[0], "X-Upload-Content-Length"), Some("614400"));
    assert!(matches!(sent[0].body, Body::Empty));
    let ranges = [(0, 262_143), (262_144, 524_287), (524_288, 614_399)];
    for (request, (first, last)) in sent[1..].iter().zip(ranges) {
        assert_eq!(request.method, Method::Put);
        assert_eq!(request.url, Url::parse(SESSION).unwrap());
        assert_eq!(
            header(request, "Content-Range"),
            Some(format!("bytes {first}-{last}/614400").as_str())
        );
        let (content_type, body) = bytes_of(request);
        assert_eq!(content_type, MEDIA_TYPE);
        assert_eq!(body, &bytes[first..=last]);
    }
}

#[test]
fn upload_opens_a_session_when_the_file_is_over_the_simple_limit() {
    // Arrange
    let size = usize::try_from(SIMPLE_LIMIT).unwrap() + 1;
    let (_dir, mut file) = scratch(&content(size));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    transport.then_json(200, json!({}));
    let media = Media {
        chunk: CHUNK,
        ..media(&mut file, Protocol::Auto)
    };
    // Act
    run(&transport, &target(), media).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].url.query(), Some("uploadType=resumable"));
    assert_eq!(
        header(&sent[1], "Content-Range"),
        Some("bytes 0-5242880/5242881")
    );
    assert_eq!(bytes_of(&sent[1]).1.len(), size);
}

#[test]
fn upload_resends_from_where_google_says_when_a_308_reports_fewer_bytes() {
    // Arrange
    let bytes = content(SIZE);
    let (_dir, mut file) = scratch(&bytes);
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-99999");
    transport.then_json(200, json!({}));
    // Act
    run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        header(&sent[2], "Content-Range"),
        Some("bytes 100000-362143/614400")
    );
    assert_eq!(bytes_of(&sent[2]).1, &bytes[100_000..362_144]);
}

#[test]
fn upload_asks_google_where_it_stopped_when_a_chunk_fails() {
    // Arrange
    let bytes = content(SIZE);
    let (_dir, mut file) = scratch(&bytes);
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    transport.then_json(503, json!({"error": {"status": "UNAVAILABLE"}}));
    resume_incomplete(&transport, "bytes=0-262143");
    transport.then_json(200, json!({}));
    // Act
    run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 4);
    assert!(is_status_query(&sent[2]));
    assert_eq!(sent[2].url, Url::parse(SESSION).unwrap());
    assert_eq!(
        header(&sent[3], "Content-Range"),
        Some("bytes 262144-524287/614400")
    );
    assert_eq!(bytes_of(&sent[3]).1, &bytes[262_144..524_288]);
}

#[test]
fn upload_sends_nothing_to_a_session_on_another_host_when_google_names_one() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    transport.then(answer(
        200,
        &[("Location", "https://evil.example/upload/x")],
    ));
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] POST {PATH} answered with an upload address droidless does not use (evil.example) — run it again, and report it if it happens again"
        )
    );
    assert_eq!(transport.sent().len(), 1);
}

#[test]
fn upload_sends_nothing_to_a_session_when_its_address_is_not_https_under_upload() {
    // Arrange
    let locations = [
        "http://androidpublisher.googleapis.com/upload/x?upload_id=U1secret",
        "https://androidpublisher.googleapis.com/androidpublisher/x?upload_id=U1secret",
        "not an address",
    ];
    let (_dir, mut file) = scratch(&content(SIZE));
    // Act
    let outcomes: Vec<(Error, usize)> = locations
        .iter()
        .map(|location| {
            let transport = ScriptedTransport::new();
            transport.then(answer(200, &[("Location", location)]));
            transport.then_json(200, json!({}));
            let error =
                run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
            (error, transport.sent().len())
        })
        .collect();
    // Assert
    for ((error, sent), location) in outcomes.iter().zip(locations) {
        assert_eq!(error.stage(), Stage::Account, "{location}");
        assert!(
            error.to_string().starts_with(&format!(
                "[account] POST {PATH} answered with an upload address droidless does not use ("
            )),
            "{error}"
        );
        assert!(!error.to_string().contains("U1secret"), "{error}");
        assert_eq!(*sent, 1, "{location}");
    }
}

#[test]
fn upload_hides_the_upload_id_when_the_session_has_ended() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    transport.then_json(404, json!({"error": {"status": "NOT_FOUND"}}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] PUT {PATH} answered 404: the upload session ended before the file was sent — run it again"
        )
    );
    assert!(!error.to_string().contains("U1secret"));
    assert_eq!(transport.sent().len(), 2);
}

#[test]
fn upload_gives_up_after_three_resumes_when_google_keeps_failing() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    for _ in 0..5 {
        transport.then_json(503, json!({"error": {"status": "UNAVAILABLE"}}));
    }
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] PUT {PATH} answered 503 UNAVAILABLE — Google failed; run it again later"
        )
    );
    let sent = transport.sent();
    assert_eq!(sent.len(), 5);
    assert!(!is_status_query(&sent[1]));
    assert!(sent[2..].iter().all(is_status_query));
}

#[test]
fn upload_fails_when_three_308s_in_a_row_do_not_advance() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    for _ in 0..4 {
        resume_incomplete(&transport, "bytes=0-262143");
    }
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] {PATH} stopped taking the file at byte 262144 of 614400 — run it again, and report it if it happens again"
        )
    );
    assert!(!error.to_string().contains("U1secret"));
    assert_eq!(transport.sent().len(), 5);
}

#[test]
fn upload_is_a_usage_error_when_the_file_is_empty_or_too_large() {
    // Arrange
    let (_empty_dir, mut empty) = scratch(&[]);
    let (_large_dir, mut large) = scratch(&content(SIZE));
    let empty_path = empty.path().display().to_string();
    let large_path = large.path().display().to_string();
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    let too_large = Media {
        max_size: Some(614_399),
        ..media(&mut large, Protocol::Auto)
    };
    // Act
    let empty_error = run(&transport, &target(), media(&mut empty, Protocol::Auto)).unwrap_err();
    let large_error = run(&transport, &target(), too_large).unwrap_err();
    // Assert
    assert_eq!(
        empty_error.to_string(),
        format!("[usage] {empty_path} is empty — upload a file with content")
    );
    assert_eq!(
        large_error.to_string(),
        format!(
            "[usage] {large_path} is 614400 bytes; Google takes at most 614399 for this upload — upload a smaller file"
        )
    );
    assert!(transport.sent().is_empty());
}

#[test]
fn upload_is_a_usage_error_when_the_target_is_not_an_upload_path() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let target = Request::new(
        Method::Post,
        Url::parse("https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/edits/e/bundles").unwrap(),
    );
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target, media(&mut file, Protocol::Auto)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] the upload target is not an /upload/ path — use a path that starts with /upload/"
    );
    assert!(transport.sent().is_empty());
}

#[test]
fn upload_is_a_usage_error_when_the_chunk_is_not_a_positive_multiple_of_256_kib() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    let chunks = [0, 100_000, SMALL_CHUNK + 1];
    // Act
    let errors: Vec<Error> = chunks
        .iter()
        .map(|&chunk| {
            let media = Media {
                chunk,
                ..media(&mut file, Protocol::Resumable)
            };
            run(&transport, &target(), media).unwrap_err()
        })
        .collect();
    // Assert
    for (error, chunk) in errors.iter().zip(chunks) {
        assert_eq!(
            error.to_string(),
            "[usage] the upload chunk size is not a positive multiple of 262144 — use one",
            "{chunk}"
        );
    }
    assert!(transport.sent().is_empty());
}

#[test]
fn upload_is_a_usage_error_when_the_target_body_is_not_json() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let target = target().body(Body::Bytes {
        content_type: "text/plain".to_string(),
        bytes: b"x".to_vec(),
    });
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target, media(&mut file, Protocol::Auto)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] the upload target's body is not JSON metadata — give the metadata as JSON, or no body"
    );
    assert!(transport.sent().is_empty());
}

#[test]
fn upload_is_an_account_error_when_the_session_opens_without_an_address() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    transport.then(answer(200, &[]));
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[account] POST {PATH} answered without an upload address — run it again, and report it if it happens again"
        )
    );
    assert_eq!(transport.sent().len(), 1);
}

#[test]
fn upload_is_an_account_error_when_a_308_says_google_holds_more_than_the_file() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-614400");
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[account] PUT {PATH} answered 308 with a Range droidless cannot read — run it again, and report it if it happens again"
        )
    );
    assert_eq!(transport.sent().len(), 2);
}

#[test]
fn upload_is_an_upload_error_when_the_file_gets_shorter_after_it_is_opened() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    std::fs::File::options()
        .write(true)
        .open(file.path())
        .unwrap()
        .set_len(1000)
        .unwrap();
    let path = file.path().display().to_string();
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Auto)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[upload] {path} got shorter while it was uploaded — leave the file unchanged until the upload ends"
        )
    );
    assert!(transport.sent().is_empty());
}

#[test]
fn upload_returns_googles_error_when_a_chunk_keeps_failing_at_the_same_byte() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    for _ in 0..3 {
        transport.then_json(503, json!({"error": {"status": "UNAVAILABLE"}}));
        transport.then(answer(308, &[]));
    }
    transport.then_json(503, json!({"error": {"status": "UNAVAILABLE"}}));
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[account] PUT {PATH} answered 503 UNAVAILABLE — Google failed; run it again later"
        )
    );
    let sent = transport.sent();
    assert_eq!(sent.len(), 8);
    assert!(sent[2..].iter().step_by(2).all(is_status_query));
}

#[test]
fn upload_asks_google_where_it_stopped_when_sending_a_chunk_fails() {
    // Arrange
    let bytes = content(SIZE);
    let (_dir, mut file) = scratch(&bytes);
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    resume_incomplete(&transport, "bytes=0-262143");
    transport.then_failure(Failure::Network(Error::new(
        Stage::Account,
        "the connection dropped",
    )));
    resume_incomplete(&transport, "bytes=0-399999");
    transport.then_json(200, json!({"versionCode": 7}));
    // Act
    let response = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap();
    // Assert
    assert_eq!(response.json().unwrap(), json!({"versionCode": 7}));
    let sent = transport.sent();
    assert_eq!(sent.len(), 5);
    assert!(is_status_query(&sent[3]));
    assert_eq!(
        header(&sent[4], "Content-Range"),
        Some("bytes 400000-614399/614400")
    );
    assert_eq!(bytes_of(&sent[4]).1, &bytes[400_000..]);
}

#[test]
fn upload_returns_the_chunks_error_when_the_status_query_after_it_fails() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    transport.then_failure(Failure::Network(
        Error::new(Stage::Account, "the connection dropped").with_fix("check the network"),
    ));
    transport.then_json(503, json!({"error": {"status": "UNAVAILABLE"}}));
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[account] the connection dropped — check the network"
    );
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert!(is_status_query(&sent[2]));
}

#[test]
fn upload_fails_when_308s_move_the_offset_back_and_forth() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    session_opened(&transport);
    for _ in 0..3 {
        resume_incomplete(&transport, "bytes=0-99");
        transport.then(answer(308, &[]));
    }
    transport.then_json(200, json!({}));
    // Act
    let error = run(&transport, &target(), media(&mut file, Protocol::Resumable)).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[account] {PATH} stopped taking the file at byte 0 of 614400 — run it again, and report it if it happens again"
        )
    );
    assert_eq!(transport.sent().len(), 5);
}

#[test]
fn upload_is_a_usage_error_when_the_content_type_holds_a_line_break() {
    // Arrange
    let (_dir, mut file) = scratch(&content(SIZE));
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({}));
    let types = [
        "text/plain\r\nX-Evil: 1",
        "text/plain\nX-Evil: 1",
        "text/plain\r",
    ];
    // Act
    let errors: Vec<Error> = types
        .iter()
        .map(|content_type| {
            let media = Media {
                content_type,
                ..media(&mut file, Protocol::Auto)
            };
            run(&transport, &target(), media).unwrap_err()
        })
        .collect();
    // Assert
    for error in &errors {
        assert_eq!(
            error.to_string(),
            "[usage] the upload's content type holds a line break — give a media type such as application/octet-stream"
        );
    }
    assert!(transport.sent().is_empty());
}
