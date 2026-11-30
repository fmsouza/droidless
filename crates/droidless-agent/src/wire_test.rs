use droidless_core::Stage;

use super::*;

fn frame(code: Code, body: &[u8]) -> Frame {
    Frame {
        code,
        body: Secret::new(body.to_vec()),
    }
}

fn bytes_of(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    write_frame(&mut out, frame).unwrap();
    out
}

fn header(magic: &[u8; 4], version: u16, code: u16, len: u32) -> Vec<u8> {
    let mut out = magic.to_vec();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&code.to_be_bytes());
    out.extend_from_slice(&len.to_be_bytes());
    out
}

#[test]
fn read_frame_gives_back_what_write_frame_wrote_when_round_tripped() {
    // Arrange
    let sent = frame(Code::Put, b"store\x00key");
    let wire = bytes_of(&sent);

    // Act
    let got = read_frame(&mut wire.as_slice(), 1024).unwrap();

    // Assert
    assert_eq!(&wire[..4], b"DLAG");
    assert_eq!(wire[4..12], [0, 1, 0, 12, 0, 0, 0, 9]);
    assert_eq!(got.code, Code::Put);
    assert_eq!(got.body.expose(), b"store\x00key");
}

#[test]
fn read_frame_gives_back_an_empty_body_when_the_frame_has_none() {
    // Arrange
    let wire = bytes_of(&frame(Code::Lock, b""));

    // Act
    let got = read_frame(&mut wire.as_slice(), 0).unwrap();

    // Assert
    assert_eq!(got.code, Code::Lock);
    assert!(got.body.expose().is_empty());
}

#[test]
fn read_frame_is_a_config_error_when_the_bytes_are_not_a_frame() {
    // Arrange
    let mut over_limit = header(b"DLAG", 1, 12, 2000);
    over_limit.extend_from_slice(&[0; 2000]);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("magic", header(b"NOPE", 1, 12, 0)),
        ("limit", over_limit),
        ("code", header(b"DLAG", 1, 999, 0)),
        ("short header", vec![b'D', b'L', b'A', b'G', 0]),
        ("short body", {
            let mut wire = header(b"DLAG", 1, 12, 10);
            wire.extend_from_slice(&[1, 2, 3]);
            wire
        }),
        ("nothing", Vec::new()),
    ];

    // Act
    let errors: Vec<_> = cases
        .iter()
        .map(|(what, wire)| (*what, read_frame(&mut wire.as_slice(), 1024).unwrap_err()))
        .collect();

    // Assert
    assert_eq!(errors.len(), 6);
    for (what, err) in errors {
        assert_eq!(err.stage(), Stage::Config, "{what}");
        assert_eq!(
            err.to_string(),
            "[config] the agent's message is malformed — run droidless lock, then try again",
            "{what}"
        );
    }
}

#[test]
fn read_frame_names_the_version_when_the_peer_is_newer() {
    // Arrange
    let wire = header(b"DLAG", 2, 999, 0);

    // Act
    let err = read_frame(&mut wire.as_slice(), 1024).unwrap_err();

    // Assert
    assert_eq!(err.stage(), Stage::Config);
    assert_eq!(
        err.to_string(),
        "[config] the agent speaks protocol 2; this droidless speaks 1 — run droidless lock, then try again"
    );
}

#[test]
fn read_frame_stops_at_the_limit_when_the_body_is_exactly_that_long() {
    // Arrange
    let wire = bytes_of(&frame(Code::Get, &[7; 16]));

    // Act
    let at_limit = read_frame(&mut wire.as_slice(), 16);
    let over_limit = read_frame(&mut wire.as_slice(), 15);

    // Assert
    assert_eq!(at_limit.unwrap().body.expose().len(), 16);
    assert!(over_limit.is_err());
}

#[test]
fn debug_shows_no_body_when_a_frame_is_formatted() {
    // Arrange
    let secret = frame(Code::Put, b"hunter2-hunter2");

    // Act
    let shown = format!("{secret:?}");

    // Assert
    assert!(shown.contains("Put"));
    assert!(shown.contains("15"));
    assert!(!shown.contains("hunter2"));
}
