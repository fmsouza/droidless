use droidless_testkit::{ManifestEncoding, ManifestFixture};

use super::*;

fn read(fixture: &ManifestFixture) -> Manifest {
    read_manifest(&fixture.bytes()).unwrap()
}

#[test]
fn read_manifest_gives_package_version_and_sdks_when_compiled_as_primitives() {
    // Arrange
    let fixture = ManifestFixture::default();

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(manifest.package, "com.example.app");
    assert_eq!(manifest.version_code, Attr::Value(42));
    assert_eq!(manifest.version_name, Attr::Value("1.2.3".to_owned()));
    assert_eq!(manifest.min_sdk, Attr::Value(Sdk::Level(24)));
    assert_eq!(manifest.target_sdk, Attr::Value(Sdk::Level(36)));
    assert!(!manifest.debuggable);
    assert!(manifest.permissions.is_empty());
}

#[test]
fn read_manifest_reads_the_value_text_when_no_compiled_item_is_present() {
    // Arrange
    let fixture = ManifestFixture {
        encoding: ManifestEncoding::Text,
        debuggable: true,
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(manifest.version_code, Attr::Value(42));
    assert_eq!(manifest.version_name, Attr::Value("1.2.3".to_owned()));
    assert_eq!(manifest.min_sdk, Attr::Value(Sdk::Level(24)));
    assert_eq!(manifest.target_sdk, Attr::Value(Sdk::Level(36)));
    assert!(manifest.debuggable);
}

#[test]
fn read_manifest_reads_the_attribute_by_resource_id_when_its_name_is_empty() {
    // Arrange
    let fixture = ManifestFixture {
        encoding: ManifestEncoding::ResourceId,
        debuggable: true,
        permissions: vec!["android.permission.INTERNET".to_owned()],
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(manifest.version_code, Attr::Value(42));
    assert_eq!(manifest.version_name, Attr::Value("1.2.3".to_owned()));
    assert_eq!(manifest.min_sdk, Attr::Value(Sdk::Level(24)));
    assert_eq!(manifest.target_sdk, Attr::Value(Sdk::Level(36)));
    assert!(manifest.debuggable);
    assert_eq!(manifest.permissions, vec!["android.permission.INTERNET"]);
}

#[test]
fn read_manifest_marks_the_attribute_unresolved_when_it_is_a_reference() {
    // Arrange
    let fixture = ManifestFixture {
        version_code_reference: Some("@integer/code".to_owned()),
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(
        manifest.version_code,
        Attr::Unresolved("@integer/code".to_owned())
    );
    assert_eq!(manifest.version_name, Attr::Value("1.2.3".to_owned()));
}

#[test]
fn read_manifest_marks_the_attribute_unresolved_by_id_when_the_reference_has_no_name() {
    // Arrange
    let fixture = ManifestFixture {
        version_code_reference: Some(String::new()),
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(
        manifest.version_code,
        Attr::Unresolved("0x7f010001".to_owned())
    );
}

#[test]
fn read_manifest_says_debuggable_when_the_application_sets_it() {
    // Arrange
    let debuggable = ManifestFixture {
        debuggable: true,
        ..ManifestFixture::default()
    };
    let release = ManifestFixture::default();

    // Act
    let debug = read(&debuggable);
    let plain = read(&release);

    // Assert
    assert!(debug.debuggable);
    assert!(!plain.debuggable);
}

#[test]
fn read_manifest_lists_permissions_when_the_manifest_has_them() {
    // Arrange
    let fixture = ManifestFixture {
        permissions: vec!["android.permission.INTERNET".to_owned()],
        permissions_sdk_23: vec!["android.permission.CAMERA".to_owned()],
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(
        manifest.permissions,
        vec!["android.permission.INTERNET", "android.permission.CAMERA"]
    );
}

#[test]
fn read_manifest_gives_a_preview_sdk_when_the_target_is_a_codename() {
    // Arrange
    let compiled = ManifestFixture {
        target_sdk_codename: Some("VanillaIceCream".to_owned()),
        ..ManifestFixture::default()
    };
    let text = ManifestFixture {
        encoding: ManifestEncoding::Text,
        ..compiled.clone()
    };

    // Act
    let from_item = read(&compiled);
    let from_text = read(&text);

    // Assert
    let preview = Attr::Value(Sdk::Preview("VanillaIceCream".to_owned()));
    assert_eq!(from_item.target_sdk, preview);
    assert_eq!(from_text.target_sdk, preview);
    assert_eq!(from_item.min_sdk, Attr::Value(Sdk::Level(24)));
}

#[test]
fn read_manifest_is_an_error_when_the_root_is_not_manifest() {
    // Arrange
    let fixture = ManifestFixture {
        root: "resources".to_owned(),
        ..ManifestFixture::default()
    };

    // Act
    let error = read_manifest(&fixture.bytes()).unwrap_err();

    // Assert
    assert!(error.contains("`resources`") && error.contains("not `manifest`"));
}

#[test]
fn read_manifest_is_an_error_when_the_bytes_are_not_a_message() {
    // Arrange
    let bytes = [0x0a, 0x7f, 1];

    // Act
    let error = read_manifest(&bytes);

    // Assert
    assert!(error.is_err());
}

#[test]
fn read_manifest_is_an_error_when_the_manifest_has_no_package() {
    // Arrange
    let mut element = Vec::new();
    element.extend([0x1a, 0x08]);
    element.extend(b"manifest");
    let mut bytes = vec![0x0a, element.len() as u8];
    bytes.extend(element);

    // Act
    let error = read_manifest(&bytes).unwrap_err();

    // Assert
    assert!(error.contains("package"));
}

#[test]
fn read_manifest_leaves_the_sdks_absent_when_there_is_no_uses_sdk() {
    // Arrange
    let mut element = Vec::new();
    element.extend([0x1a, 0x08]);
    element.extend(b"manifest");
    let package = [&[0x12, 0x07][..], b"package", &[0x1a, 0x01], b"p"].concat();
    element.push(0x22);
    element.push(package.len() as u8);
    element.extend(package);
    let mut bytes = vec![0x0a, element.len() as u8];
    bytes.extend(element);

    // Act
    let manifest = read_manifest(&bytes).unwrap();

    // Assert
    assert_eq!(manifest.package, "p");
    assert_eq!(manifest.min_sdk, Attr::Absent);
    assert_eq!(manifest.target_sdk, Attr::Absent);
    assert_eq!(manifest.version_code, Attr::Absent);
}

fn nested(depth: usize) -> Vec<u8> {
    // An element named `manifest` with `package`, holding `depth - 1` more elements inside it.
    let mut inner: Vec<u8> = Vec::new();
    for level in (0..depth).rev() {
        let mut element = Vec::new();
        element.extend([0x1a, 0x08]);
        element.extend(b"manifest");
        if level == 0 {
            let package = [&[0x12, 0x07][..], b"package", &[0x1a, 0x01], b"p"].concat();
            element.push(0x22);
            element.push(package.len() as u8);
            element.extend(package);
        }
        if !inner.is_empty() {
            element.push(0x2a);
            push_len(&mut element, inner.len());
            element.extend(&inner);
        }
        let mut node = vec![0x0a];
        push_len(&mut node, element.len());
        node.extend(element);
        inner = node;
    }
    inner
}

fn push_len(out: &mut Vec<u8>, mut len: usize) {
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

#[test]
fn read_manifest_is_an_error_when_the_nesting_is_deeper_than_sixty_four() {
    // Arrange
    let deep = nested(65);
    let shallow = nested(64);

    // Act
    let refused = read_manifest(&deep);
    let read = read_manifest(&shallow);

    // Assert
    assert!(refused.is_err_and(|e| e.contains("deeper")));
    assert!(read.is_ok());
}

#[test]
fn read_manifest_skips_unknown_fields_when_the_manifest_has_them() {
    // Arrange
    let mut bytes = ManifestFixture::default().bytes();
    bytes.extend([0x18, 0x07]); // field 3 (`source`) of the XmlNode: a message sent as a varint, which is ignored
    bytes.extend([0x45, 1, 2, 3, 4]); // an unknown fixed32

    // Act
    let manifest = read_manifest(&bytes).unwrap();

    // Assert
    assert_eq!(manifest.package, "com.example.app");
}

#[test]
fn read_manifest_gives_the_same_manifest_when_many_elements_and_attributes_are_ignored() {
    // Arrange
    let plain = ManifestFixture {
        permissions: vec!["android.permission.INTERNET".to_owned()],
        debuggable: true,
        ..ManifestFixture::default()
    };
    let crowded = ManifestFixture {
        ignored_elements: 5_000,
        ignored_attributes: 20,
        ..plain.clone()
    };

    // Act
    let expected = read(&plain);
    let manifest = read(&crowded);

    // Assert
    assert_eq!(manifest, expected);
    assert_eq!(manifest.permissions, vec!["android.permission.INTERNET"]);
    assert!(manifest.debuggable);
}

#[test]
fn read_manifest_keeps_the_first_attribute_when_a_second_one_has_the_same_name() {
    // Arrange
    let fixture = ManifestFixture {
        second_version_code: Some(7),
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(manifest.version_code, Attr::Value(42));
}

#[test]
fn read_manifest_walks_a_skipped_subtree_when_it_is_exactly_at_the_depth_cap() {
    // Arrange
    // root (1) > activity (2) > a chain of 62 elements: 64 deep.
    let fixture = ManifestFixture {
        ignored_depth: 62,
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(manifest.package, "com.example.app");
}

#[test]
fn read_manifest_is_an_error_when_a_skipped_subtree_is_deeper_than_sixty_four() {
    // Arrange
    let fixture = ManifestFixture {
        ignored_depth: 63,
        ..ManifestFixture::default()
    };

    // Act
    let error = read_manifest(&fixture.bytes()).unwrap_err();

    // Assert
    assert!(error.contains("deeper than 64"));
}

#[test]
fn read_manifest_is_an_error_when_a_skipped_subtree_is_not_a_message() {
    // Arrange
    let package = [&[0x12, 0x07][..], b"package", &[0x1a, 0x01], b"p"].concat();
    let mut element = vec![0x1a, 0x08];
    element.extend(b"manifest");
    element.extend([0x22, package.len() as u8]);
    element.extend(package);
    // A child (field 5) whose XmlNode holds an element whose child's length overruns it.
    let child = [0x0a, 0x03, 0x2a, 0x7f, 0x0a];
    element.extend([0x2a, child.len() as u8]);
    element.extend(child);
    let mut bytes = vec![0x0a, element.len() as u8];
    bytes.extend(element);

    // Act
    let error = read_manifest(&bytes);

    // Assert
    assert!(error.is_err_and(|e| e.contains("length")));
}

#[test]
fn read_manifest_is_an_error_when_the_manifest_has_more_than_ten_thousand_permissions() {
    // Arrange
    let permissions = |count: usize| ManifestFixture {
        permissions: (0..count).map(|n| format!("p.{n}")).collect(),
        ..ManifestFixture::default()
    };

    // Act
    let refused = read_manifest(&permissions(10_001).bytes());
    let read = read_manifest(&permissions(10_000).bytes());

    // Assert
    assert!(refused.is_err_and(|e| e.contains("more than 10000 permissions")));
    assert_eq!(read.unwrap().permissions.len(), 10_000);
}

#[test]
fn read_manifest_quotes_the_root_name_when_it_holds_a_dash_with_spaces() {
    // Arrange
    let fixture = ManifestFixture {
        root: "evil — name".to_owned(),
        ..ManifestFixture::default()
    };

    // Act
    let error = read_manifest(&fixture.bytes()).unwrap_err();

    // Assert
    assert_eq!(error.matches(" — ").count(), 0);
    assert!(error.contains("evil; name"));
}

#[test]
fn read_manifest_names_a_reference_with_an_at_sign_when_aapt2_leaves_it_out() {
    // Arrange
    let fixture = ManifestFixture {
        version_code_reference: Some("com.example.app:integer/code".to_owned()),
        ..ManifestFixture::default()
    };

    // Act
    let manifest = read(&fixture);

    // Assert
    assert_eq!(
        manifest.version_code,
        Attr::Unresolved("@com.example.app:integer/code".to_owned())
    );
}

/// The fields the decoder reads, by the message (or enum) that holds them.
const RESOURCES_PINS: &[(&str, &[&str])] = &[
    (
        "message XmlNode",
        &["XmlElement element = 1;", "string text = 2;"],
    ),
    (
        "message XmlElement",
        &[
            "string name = 3;",
            "repeated XmlAttribute attribute = 4;",
            "repeated XmlNode child = 5;",
        ],
    ),
    (
        "message XmlAttribute",
        &[
            "string namespace_uri = 1;",
            "string name = 2;",
            "string value = 3;",
            "uint32 resource_id = 5;",
            "Item compiled_item = 6;",
        ],
    ),
    (
        "message Item",
        &[
            "Reference ref = 1;",
            "String str = 2;",
            "RawString raw_str = 3;",
            "Primitive prim = 7;",
        ],
    ),
    (
        "message Primitive",
        &[
            "int32 int_decimal_value = 6;",
            "uint32 int_hexadecimal_value = 7;",
            "bool boolean_value = 8;",
        ],
    ),
    ("message Reference", &["uint32 id = 2;", "string name = 3;"]),
    ("message String", &["string value = 1;"]),
    ("message RawString", &["string value = 1;"]),
];

const CONFIG_PINS: &[(&str, &[&str])] = &[
    (
        "message BundleConfig",
        &["Optimizations optimizations = 2;"],
    ),
    (
        "message Optimizations",
        &["UncompressNativeLibraries uncompress_native_libraries = 2;"],
    ),
    (
        "message UncompressNativeLibraries",
        &["bool enabled = 1;", "PageAlignment alignment = 2;"],
    ),
    (
        "enum PageAlignment",
        &[
            "PAGE_ALIGNMENT_UNSPECIFIED = 0;",
            "PAGE_ALIGNMENT_4K = 1;",
            "PAGE_ALIGNMENT_16K = 2;",
            "PAGE_ALIGNMENT_64K = 3;",
        ],
    ),
];

/// The text of the block that `header` opens, from its `{` to the matching `}`.
fn block<'a>(text: &'a str, header: &str) -> Option<&'a str> {
    let open = text.find(&format!("{header} {{"))? + header.len() + 1;
    let mut depth = 0usize;
    for (index, byte) in text.bytes().enumerate().skip(open) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return text.get(open..=index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The pinned lines `text` lacks, each looked for inside the block of the message that holds it.
fn missing(text: &str, pins: &[(&str, &[&str])]) -> Vec<String> {
    let mut lacking = Vec::new();
    for (header, lines) in pins {
        let Some(body) = block(text, header) else {
            lacking.push(format!("{header}: the block is not there"));
            continue;
        };
        for line in *lines {
            if !body.contains(line) {
                lacking.push(format!("{header}: {line}"));
            }
        }
    }
    lacking
}

#[test]
fn vendored_protos_hold_every_field_number_when_the_decoder_reads_them() {
    // Arrange
    let resources = include_str!("../proto/Resources.proto");
    let config = include_str!("../proto/config.proto");

    // Act
    let lacking_resources = missing(resources, RESOURCES_PINS);
    let lacking_config = missing(config, CONFIG_PINS);

    // Assert
    assert_eq!(lacking_resources, Vec::<String>::new());
    assert_eq!(lacking_config, Vec::<String>::new());
}

#[test]
fn vendored_pins_name_the_field_when_its_number_changes_inside_its_message() {
    // Arrange
    let resources = include_str!("../proto/Resources.proto");
    let config = include_str!("../proto/config.proto");
    // Two other messages keep their own `string name = 2;`: only XmlAttribute's changes.
    let (before, attribute) = resources.split_once("message XmlAttribute {").unwrap();
    let renumbered_name = format!(
        "{before}message XmlAttribute {{{}",
        attribute.replacen("string name = 2;", "string name = 9;", 1)
    );
    let renumbered_enabled = config.replace("bool enabled = 1;", "bool enabled = 7;");

    // Act
    let lacking_resources = missing(&renumbered_name, RESOURCES_PINS);
    let lacking_config = missing(&renumbered_enabled, CONFIG_PINS);

    // Assert
    assert_eq!(
        lacking_resources,
        vec!["message XmlAttribute: string name = 2;".to_owned()]
    );
    assert_eq!(
        lacking_config,
        vec!["message UncompressNativeLibraries: bool enabled = 1;".to_owned()]
    );
}

#[test]
fn vendored_pins_name_the_field_when_it_moves_to_another_message() {
    // Arrange
    let resources = include_str!("../proto/Resources.proto");
    // `String.value = 1` is renumbered, while `RawString.value = 1` and the text stay.
    let renumbered = resources.replacen("string value = 1;", "string value = 4;", 1);

    // Act
    let lacking = missing(&renumbered, RESOURCES_PINS);

    // Assert
    assert_eq!(
        lacking,
        vec!["message String: string value = 1;".to_owned()]
    );
}
