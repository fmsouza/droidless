use droidless_core::Stage;
use droidless_vault::{Held, Hold};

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

/// A connection that fails every read and write, as one the agent has dropped.
struct Broken;

impl std::io::Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::ConnectionReset.into())
    }
}

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn frames_are_config_errors_when_the_connection_fails() {
    // Arrange
    let sent = frame(Code::Status, b"");
    // Act
    let write = write_frame(&mut Broken, &sent).unwrap_err();
    let read = read_frame(&mut Broken, 1024).unwrap_err();
    // Assert
    assert_eq!(write.stage(), Stage::Config);
    assert_eq!(write.exit_code(), 10);
    assert!(
        write.cause().starts_with("cannot send to the agent"),
        "{write}"
    );
    assert_eq!(read.stage(), Stage::Config);
    assert_eq!(read.exit_code(), 10);
    assert!(
        read.cause().starts_with("cannot read from the agent"),
        "{read}"
    );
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

fn whole_seconds(secs: u64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)
}

fn sample_hold(idle: Option<u64>) -> Hold {
    Hold {
        duration: std::time::Duration::from_secs(8 * 3_600),
        idle: idle.map(std::time::Duration::from_secs),
        typed_at: whole_seconds(1_700_000_000),
    }
}

fn sample_held(store_id: &str, idle_until: Option<u64>, lease: bool, granted: bool) -> Held {
    Held {
        store_id: store_id.to_string(),
        place: droidless_vault::Place::Agent,
        until: 1_700_028_800,
        idle_until,
        lease,
        granted,
    }
}

#[test]
fn encode_put_lays_out_each_field_in_order_when_given_a_store_a_key_and_a_hold() {
    // Arrange
    let key = Secret::new(b"k3y".to_vec());

    // Act
    let body = encode_put("ab", &key, sample_hold(Some(7_200))).unwrap();

    // Assert
    let mut expected = vec![0, 0, 0, 2, b'a', b'b', 0, 0, 0, 3, b'k', b'3', b'y'];
    expected.extend_from_slice(&28_800_u64.to_be_bytes());
    expected.push(1);
    expected.extend_from_slice(&7_200_u64.to_be_bytes());
    expected.extend_from_slice(&1_700_000_000_u64.to_be_bytes());
    assert_eq!(body.expose(), expected.as_slice());
}

#[test]
fn decode_put_gives_back_what_encode_put_wrote_when_round_tripped() {
    // Arrange
    let key = Secret::new(vec![0, 1, 2, 255]);
    let cases = [sample_hold(Some(7_200)), sample_hold(None)];

    // Act
    let decoded: Vec<_> = cases
        .iter()
        .map(|hold| decode_put(&encode_put("store-1", &key, *hold).unwrap()).unwrap())
        .collect();

    // Assert
    for ((store_id, got_key, got_hold), hold) in decoded.iter().zip(cases) {
        assert_eq!(store_id, "store-1");
        assert_eq!(got_key.expose(), key.expose());
        assert_eq!(*got_hold, hold);
    }
}

#[test]
fn decode_get_gives_back_the_store_when_round_tripped() {
    // Arrange
    let body = encode_get("store-1").unwrap();

    // Act
    let store_id = decode_get(&body).unwrap();

    // Assert
    assert_eq!(body.expose(), b"\x00\x00\x00\x07store-1");
    assert_eq!(store_id, "store-1");
}

#[test]
fn decode_key_gives_back_the_key_when_round_tripped() {
    // Arrange
    let key = Secret::new(b"the key".to_vec());

    // Act
    let body = encode_key(&key).unwrap();
    let got = decode_key(&body).unwrap();

    // Assert
    assert_eq!(body.expose(), b"\x00\x00\x00\x07the key");
    assert_eq!(got.expose(), b"the key");
}

#[test]
fn held_round_trips_the_grant_when_encoded() {
    // Arrange
    let held = vec![
        sample_held("one", Some(1_700_007_200), false, true),
        sample_held("two", None, true, false),
    ];

    // Act
    let got = decode_held(&encode_held(&held).unwrap()).unwrap();
    let none = decode_held(&encode_held(&[]).unwrap()).unwrap();

    // Assert
    assert_eq!(got, held);
    assert!(none.is_empty());
}

#[test]
fn decode_count_gives_back_the_count_when_round_tripped() {
    // Arrange
    let body = encode_count(3);

    // Act
    let count = decode_count(&body).unwrap();

    // Assert
    assert_eq!(body.expose(), 3_u64.to_be_bytes());
    assert_eq!(count, 3);
}

#[test]
fn decode_refusal_gives_back_each_refusal_when_round_tripped() {
    // Arrange
    let all = [
        Refusal::NotGranted,
        Refusal::NotHeld,
        Refusal::Full,
        Refusal::TooLarge,
        Refusal::TooLong,
    ];

    // Act
    let got: Vec<_> = all
        .iter()
        .map(|refusal| decode_refusal(&encode_refusal(Some(*refusal))))
        .collect();
    let unknown = decode_refusal(&encode_refusal(None));

    // Assert
    assert_eq!(got, all.map(Some));
    assert_eq!(unknown, None);
}

#[test]
fn decoding_is_a_config_error_when_the_body_is_short_long_or_not_text() {
    // Arrange
    let whole = encode_get("store-1").unwrap();
    let mut long = whole.expose().to_vec();
    long.push(0);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("short length", vec![0, 0]),
        ("short field", whole.expose().get(..6).unwrap().to_vec()),
        ("trailing bytes", long),
        ("not UTF-8", vec![0, 0, 0, 2, 0xff, 0xfe]),
        ("huge length", vec![0xff, 0xff, 0xff, 0xff]),
    ];

    // Act
    let errors: Vec<_> = cases
        .iter()
        .map(|(what, body)| (*what, decode_get(&Secret::new(body.clone())).unwrap_err()))
        .collect();
    let bad_flag = decode_held(&Secret::new({
        let mut body = 1_u32.to_be_bytes().to_vec();
        body.extend_from_slice(&[0, 0, 0, 1, b'x']);
        body.extend_from_slice(&0_u64.to_be_bytes());
        body.push(7);
        body
    }));

    // Assert
    for (what, err) in errors {
        assert_eq!(err.stage(), Stage::Config, "{what}");
        assert!(err.to_string().contains("malformed"), "{what}");
    }
    let bad_grant = decode_held(&Secret::new({
        let mut body = 1_u32.to_be_bytes().to_vec();
        body.extend_from_slice(&[0, 0, 0, 1, b'x']);
        body.extend_from_slice(&0_u64.to_be_bytes());
        body.extend_from_slice(&[0; 9]);
        body.extend_from_slice(&[0, 7]);
        body
    }));
    assert!(bad_flag.is_err());
    assert!(bad_grant.is_err());
}

#[test]
fn frame_is_malformed_when_the_code_is_the_old_join() {
    // Arrange
    let wire = header(b"DLAG", 1, 15, 0);

    // Act
    let error = read_frame(&mut wire.as_slice(), 1024).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("malformed"));
}
