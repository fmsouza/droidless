use super::*;

fn marshalled(value: Value) -> Vec<u8> {
    let mut out = Zeroizing::new(Vec::new());
    marshal(&[value], &mut out);
    out.to_vec()
}

#[test]
fn marshal_pads_to_each_types_alignment_when_values_follow_each_other() {
    // Arrange
    let cases = [
        (
            Value::Struct(vec![Value::Byte(1), Value::U32(2)]),
            vec![1, 0, 0, 0, 2, 0, 0, 0],
        ),
        (Value::Str("ab".into()), vec![2, 0, 0, 0, 0x61, 0x62, 0]),
        (
            Value::Array("u".into(), vec![Value::U32(1)]),
            vec![4, 0, 0, 0, 1, 0, 0, 0],
        ),
        (
            Value::Variant(Box::new(Value::U32(7))),
            vec![1, 0x75, 0, 0, 7, 0, 0, 0],
        ),
        (
            Value::Bytes(Secret::new(vec![9, 8])),
            vec![2, 0, 0, 0, 9, 8],
        ),
    ];
    // Act
    let written: Vec<Vec<u8>> = cases
        .iter()
        .map(|(value, _)| marshalled(value.clone()))
        .collect();
    // Assert
    for ((value, expected), bytes) in cases.iter().zip(&written) {
        assert_eq!(bytes, expected, "{value:?}");
    }
}

#[test]
fn unmarshal_is_a_config_error_and_never_panics_when_the_bytes_lie() {
    // Arrange
    let cases: [(&str, &[u8]); 5] = [
        ("s", &[0xff, 0xff, 0xff, 0x7f, 0x61]),
        ("s", &[1, 0, 0, 0, 0x61, 0x62]),
        ("s", &[1, 0, 0, 0, 0xff, 0]),
        ("z", &[0; 8]),
        ("au", &[0, 0, 0, 0x40]),
    ];
    // Act
    let errors: Vec<String> = cases
        .iter()
        .map(|(signature, bytes)| match unmarshal(signature, bytes) {
            Ok(values) => format!("read {values:?}"),
            Err(error) => error.to_string(),
        })
        .collect();
    // Assert
    for ((signature, bytes), error) in cases.iter().zip(&errors) {
        assert_eq!(
            error, "[config] the D-Bus message is malformed",
            "{signature} {bytes:02x?}"
        );
    }
}

/// A value written out in full, the bytes of a `Bytes` included, to compare two values.
fn shown(value: &Value) -> String {
    let all = |values: &[Value]| values.iter().map(shown).collect::<Vec<_>>().join(", ");
    match value {
        Value::Bytes(secret) => format!("Bytes({:?})", secret.expose()),
        Value::Array(element, items) => format!("Array({element}, [{}])", all(items)),
        Value::Struct(fields) => format!("Struct({})", all(fields)),
        Value::DictEntry(key, value) => format!("DictEntry({}, {})", shown(key), shown(value)),
        Value::Variant(inner) => format!("Variant({})", shown(inner)),
        other => format!("{other:?}"),
    }
}

fn entry(key: &str, value: Value) -> Value {
    Value::DictEntry(Box::new(Value::Str(key.into())), Box::new(value))
}

#[test]
fn unmarshal_gives_back_what_marshal_wrote_when_values_nest() {
    // Arrange
    let attributes = Value::Array(
        "{ss}".into(),
        vec![Value::DictEntry(
            Box::new(Value::Str("application".into())),
            Box::new(Value::Str("droidless".into())),
        )],
    );
    let properties = Value::Array(
        "{sv}".into(),
        vec![
            entry(
                "org.freedesktop.Secret.Item.Label",
                Value::Variant(Box::new(Value::Str("droidless A@1".into()))),
            ),
            entry(
                "org.freedesktop.Secret.Item.Attributes",
                Value::Variant(Box::new(attributes)),
            ),
        ],
    );
    let secret = Value::Struct(vec![
        Value::Path("/org/freedesktop/secrets/session/s1".into()),
        Value::Bytes(Secret::new(Vec::new())),
        Value::Bytes(Secret::new(b"hunter2".to_vec())),
        Value::Str("application/octet-stream".into()),
    ]);
    let values = vec![properties, secret];
    let mut bytes = Zeroizing::new(Vec::new());
    marshal(&values, &mut bytes);
    // Act
    let read = unmarshal("a{sv}(oayays)", &bytes).unwrap();
    // Assert
    assert_eq!(signature_of(&read), "a{sv}(oayays)");
    let shown_read: Vec<String> = read.iter().map(shown).collect();
    let shown_written: Vec<String> = values.iter().map(shown).collect();
    assert_eq!(shown_read, shown_written);
}

/// A xorshift generator: deterministic, so a failure here fails the same way every run.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }
}

/// How much a read built: its values, plus the bytes of its strings and `ay`s.
fn weight(value: &Value) -> (usize, usize) {
    let sum = |values: &[Value]| {
        values
            .iter()
            .map(weight)
            .fold((0, 0), |(n, b), (vn, vb)| (n + vn, b + vb))
    };
    let (nodes, payload) = match value {
        Value::Str(text) | Value::Path(text) | Value::Signature(text) => (0, text.len()),
        Value::Bytes(secret) => (0, secret.expose().len()),
        Value::Array(_, items) | Value::Struct(items) => sum(items),
        Value::DictEntry(key, value) => sum(&[(**key).clone(), (**value).clone()]),
        Value::Variant(inner) => weight(inner),
        _ => (0, 0),
    };
    (nodes + 1, payload)
}

#[test]
fn unmarshal_only_returns_and_builds_no_more_than_its_input_when_the_bytes_are_random() {
    // Arrange
    let signatures = [
        "s",
        "u",
        "ay",
        "av",
        "aay",
        "a{sv}",
        "a{ss}",
        "(oayays)",
        "a{sv}(oayays)",
        "a(oayays)",
        "aaav",
        "g",
        "o",
    ];
    let mut valid = Zeroizing::new(Vec::new());
    marshal(
        &[
            Value::Array(
                "{sv}".into(),
                vec![entry(
                    "k",
                    Value::Variant(Box::new(Value::Array(
                        "s".into(),
                        vec![Value::Str("v".into())],
                    ))),
                )],
            ),
            Value::Struct(vec![
                Value::Path("/s".into()),
                Value::Bytes(Secret::new(vec![1])),
                Value::Bytes(Secret::new(vec![2, 3])),
                Value::Str("t".into()),
            ]),
        ],
        &mut valid,
    );
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    let mut inputs: Vec<Vec<u8>> = (0..=valid.len()).map(|len| valid[..len].to_vec()).collect();
    for _ in 0..2000 {
        let mut flipped = valid.to_vec();
        let at = random.below(flipped.len());
        flipped[at] = u8::try_from(random.next() & 0xff).unwrap();
        inputs.push(flipped);
        let len = random.below(96);
        inputs.push(
            (0..len)
                .map(|_| u8::try_from(random.next() >> 56).unwrap())
                .collect(),
        );
    }
    // Act
    let results: Vec<(usize, Option<(usize, usize)>)> = inputs
        .iter()
        .flat_map(|bytes| signatures.iter().map(move |signature| (bytes, signature)))
        .map(|(bytes, signature)| {
            let built = unmarshal(signature, bytes).ok().map(|values| {
                values
                    .iter()
                    .map(weight)
                    .fold((0, 0), |(n, b), (vn, vb)| (n + vn, b + vb))
            });
            (bytes.len(), built)
        })
        .collect();
    // Assert
    assert!(
        results.iter().any(|(_, built)| built.is_some()),
        "some inputs are valid"
    );
    for (len, built) in results {
        if let Some((nodes, payload)) = built {
            assert!(
                payload <= len,
                "{payload} bytes of text from {len} bytes of input"
            );
            assert!(
                nodes <= 17 * (len + 1),
                "{nodes} values from {len} bytes of input"
            );
        }
    }
}

#[test]
fn message_length_is_a_config_error_when_the_message_is_over_16_mib() {
    // Arrange
    let fixed = |body: u32, fields: u32| {
        let mut bytes = [0; FIXED];
        bytes[..4].copy_from_slice(&[b'l', 2, 0, 1]);
        bytes[4..8].copy_from_slice(&body.to_le_bytes());
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        bytes[12..].copy_from_slice(&fields.to_le_bytes());
        bytes
    };
    let largest = fixed((16 << 20) - 24, 5);
    let too_long = fixed((16 << 20) - 23, 5);
    let fields_too_long = fixed(0, (4 << 20) + 1);
    // Act
    let lengths = [largest, too_long, fields_too_long]
        .map(|bytes| message_length(&bytes).map_err(|e| e.to_string()));
    // Assert
    assert_eq!(
        lengths,
        [
            Ok(16 << 20),
            Err("[config] the D-Bus message is malformed".to_string()),
            Err("[config] the D-Bus message is malformed".to_string()),
        ]
    );
}

#[test]
fn decode_reads_the_header_and_body_when_the_peer_writes_big_endian() {
    // Arrange: a reply to serial 7 whose body is the `u` 42, in big-endian order.
    let mut bytes = vec![b'B', 2, 0, 1, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 15];
    bytes.extend([5, 1, b'u', 0, 0, 0, 0, 7]);
    bytes.extend([8, 1, b'g', 0, 1, b'u', 0, 0]);
    bytes.extend([0, 0, 0, 42]);
    let fixed: [u8; FIXED] = bytes[..FIXED].try_into().unwrap();
    // Act
    let length = message_length(&fixed).unwrap();
    let message = decode(Zeroizing::new(bytes)).unwrap();
    // Assert
    assert_eq!(length, 36);
    assert_eq!(
        (message.header.kind, message.header.reply_serial),
        (Kind::MethodReturn, Some(7))
    );
    assert!(matches!(&message.body().unwrap()[..], [Value::U32(42)]));
}
