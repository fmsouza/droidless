use droidless_core::Stage;
use serde_json::json;

use super::*;
use crate::model::parse;
use crate::profile::{PUBLISHER, REPORTING};

fn document(schemas: &serde_json::Value) -> Document {
    let document = json!({
        "name": "androidpublisher",
        "rootUrl": "https://androidpublisher.googleapis.com/",
        "schemas": schemas,
        "resources": {}
    });
    parse(document.to_string().as_bytes()).unwrap()
}

fn one(properties: &serde_json::Value) -> Document {
    document(&json!({
        "Purchase": { "id": "Purchase", "type": "object", "properties": properties }
    }))
}

fn fixture() -> Document {
    document(&json!({
        "Track": {
            "id": "Track",
            "type": "object",
            "description": "A track and its releases.\n\nMore detail that is not written.",
            "properties": {
                "track": { "type": "string", "description": "The name\nof the track." },
                "count": { "type": "integer", "format": "int32" },
                "versionCode": { "type": "integer", "format": "uint32" },
                "sizeBytes": { "type": "string", "format": "int64" },
                "fraction": { "type": "number", "format": "double" },
                "managed": { "type": "boolean" },
                "releases": { "type": "array", "items": { "$ref": "TrackRelease" } },
                "labels": { "type": "object", "additionalProperties": { "type": "string" } },
                "latest": { "$ref": "TrackRelease" },
                "type": { "type": "string" }
            }
        },
        "TrackRelease": {
            "id": "TrackRelease",
            "type": "object",
            "properties": {
                "status": { "type": "string", "enum": ["draft", "inProgress", "halted"] },
                "countries": {
                    "type": "array",
                    "items": { "type": "string", "enum": ["US", "BR"] }
                },
                "name": { "type": "string", "readOnly": true, "deprecated": true }
            }
        }
    }))
}

#[test]
fn types_maps_every_json_type_to_its_rust_type_when_given_a_fixture_schema() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    for line in [
        "pub track: Option<String>,",
        "pub count: Option<i32>,",
        "pub version_code: Option<u32>,",
        "pub size_bytes: Option<String>,",
        "pub fraction: Option<f64>,",
        "pub managed: Option<bool>,",
        "pub releases: Option<Vec<TrackRelease>>,",
        "pub labels: Option<std::collections::BTreeMap<String, String>>,",
        "pub latest: Option<TrackRelease>,",
        "#[serde(rename = \"versionCode\", skip_serializing_if = \"Option::is_none\")]",
        "#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]",
        "pub struct Track {",
        "#[serde(flatten)]",
        "pub unknown_fields: std::collections::BTreeMap<String, serde_json::Value>,",
    ] {
        assert!(text.contains(line), "no `{line}` in:\n{text}");
    }
}

#[test]
fn types_writes_the_fields_in_sorted_order_then_unknown_fields_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    let at = |field: &str| text.find(field).unwrap();
    assert!(at("pub count:") < at("pub fraction:"));
    assert!(at("pub fraction:") < at("pub labels:"));
    assert!(at("pub track:") < at("pub r#type:"));
    assert!(at("pub r#type:") < at("pub version_code:"));
    assert!(at("pub version_code:") < at("pub unknown_fields:"));
}

#[test]
fn types_writes_the_first_paragraph_of_a_description_on_one_line_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(text.contains("/// A track and its releases.\n"), "{text}");
    assert!(text.contains("/// The name of the track.\n"), "{text}");
    assert!(!text.contains("More detail"), "{text}");
}

#[test]
fn types_uses_a_raw_identifier_when_a_property_is_a_keyword() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains(
            "#[serde(rename = \"type\", skip_serializing_if = \"Option::is_none\")]\n    pub r#type: Option<String>,"
        ),
        "{text}"
    );
}

#[test]
fn types_makes_a_secret_of_a_field_named_like_one_when_generated() {
    // Arrange
    let document = one(&json!({
        "purchaseToken": { "type": "string" },
        "nextPageToken": { "type": "string" }
    }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains(
            "#[serde(rename = \"purchaseToken\", skip_serializing_if = \"Option::is_none\", serialize_with = \"crate::wire::reveal\")]\n    pub purchase_token: Option<droidless_core::Secret>,"
        ),
        "{text}"
    );
    assert!(
        text.contains("pub next_page_token: Option<String>,"),
        "{text}"
    );
}

#[test]
fn types_makes_a_secret_list_of_a_field_named_like_one_when_it_is_an_array_of_strings() {
    // Arrange
    let document = one(&json!({
        "purchaseTokens": { "type": "array", "items": { "type": "string" } }
    }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains(
            "serialize_with = \"crate::wire::reveal_all\")]\n    pub purchase_tokens: Option<Vec<droidless_core::Secret>>,"
        ),
        "{text}"
    );
}

#[test]
fn types_keeps_the_plain_type_when_a_secret_named_field_is_not_a_string() {
    // Arrange
    let document = one(&json!({ "purchaseToken": { "type": "boolean" } }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(text.contains("pub purchase_token: Option<bool>,"), "{text}");
    assert!(!text.contains("Secret"), "{text}");
    assert!(!text.contains("serialize_with"), "{text}");
}

#[test]
fn types_is_an_error_naming_the_property_when_a_secret_named_field_is_an_object() {
    // Arrange
    let document = document(&json!({
        "Purchase": {
            "id": "Purchase",
            "type": "object",
            "properties": { "purchaseToken": { "$ref": "Token" } }
        },
        "Token": { "id": "Token", "type": "object", "properties": {} }
    }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    let text = error.to_string();
    assert!(text.starts_with("[run] "), "{text}");
    assert!(text.contains("Purchase.purchaseToken"), "{text}");
}

#[test]
fn types_boxes_the_reference_that_closes_a_cycle_when_schemas_refer_to_each_other() {
    // Arrange
    let document = document(&json!({
        "Alpha": {
            "id": "Alpha",
            "type": "object",
            "properties": { "beta": { "$ref": "Beta" } }
        },
        "Beta": {
            "id": "Beta",
            "type": "object",
            "properties": { "alpha": { "$ref": "Alpha" } }
        }
    }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(text.contains("pub beta: Option<Beta>,"), "{text}");
    assert!(text.contains("pub alpha: Option<Box<Alpha>>,"), "{text}");
}

#[test]
fn types_boxes_a_reference_to_its_own_schema_when_one_refers_to_itself() {
    // Arrange
    let document = document(&json!({
        "Node": {
            "id": "Node",
            "type": "object",
            "properties": {
                "next": { "$ref": "Node" },
                "children": { "type": "array", "items": { "$ref": "Node" } }
            }
        }
    }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(text.contains("pub next: Option<Box<Node>>,"), "{text}");
    assert!(text.contains("pub children: Option<Vec<Node>>,"), "{text}");
}

#[test]
fn types_names_an_inline_enum_after_its_schema_and_property_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains(
            "crate::wire_enum!(TrackReleaseStatus { Draft = \"draft\", InProgress = \"inProgress\", Halted = \"halted\" });"
        ),
        "{text}"
    );
    assert!(
        text.contains("pub status: Option<TrackReleaseStatus>,"),
        "{text}"
    );
    assert!(
        text.contains("crate::wire_enum!(TrackReleaseCountries { Us = \"US\", Br = \"BR\" });"),
        "{text}"
    );
    assert!(
        text.contains("pub countries: Option<Vec<TrackReleaseCountries>>,"),
        "{text}"
    );
}

#[test]
fn types_is_an_error_naming_the_property_when_a_format_is_unknown() {
    // Arrange
    let document = one(&json!({ "units": { "type": "integer", "format": "int128" } }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.stage(), Stage::Run);
    assert!(text.contains("Purchase.units"), "{text}");
    assert!(text.contains("int128"), "{text}");
}

#[test]
fn types_is_an_error_naming_the_property_when_it_is_an_object_without_a_schema() {
    // Arrange
    let document = one(&json!({ "inline": { "type": "object" } }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("Purchase.inline"), "{error}");
}

#[test]
fn types_is_an_error_naming_the_property_when_a_reference_names_no_schema() {
    // Arrange
    let document = one(&json!({ "missing": { "$ref": "Nowhere" } }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.contains("Purchase.missing"), "{text}");
    assert!(text.contains("Nowhere"), "{text}");
}

#[test]
fn types_is_an_error_when_two_values_give_one_variant() {
    // Arrange
    let document = one(&json!({
        "state": { "type": "string", "enum": ["FOO_BAR", "fooBar"] }
    }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.stage(), Stage::Run);
    assert!(text.contains("Purchase.state"), "{text}");
    assert!(text.contains("FooBar"), "{text}");
}

#[test]
fn types_is_an_error_when_a_value_gives_the_variant_unlisted() {
    // Arrange
    let document = one(&json!({
        "state": { "type": "string", "enum": ["listed", "UNLISTED"] }
    }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.contains("Purchase.state"), "{text}");
    assert!(text.contains("Unlisted"), "{text}");
}

#[test]
fn types_is_an_error_when_two_enums_get_one_name() {
    // Arrange
    let document = document(&json!({
        "Track": {
            "id": "Track",
            "type": "object",
            "properties": { "releaseStatus": { "type": "string", "enum": ["a"] } }
        },
        "TrackRelease": {
            "id": "TrackRelease",
            "type": "object",
            "properties": { "status": { "type": "string", "enum": ["b"] } }
        }
    }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.stage(), Stage::Run);
    assert!(text.contains("TrackReleaseStatus"), "{text}");
}

#[test]
fn types_is_an_error_when_a_property_would_be_named_unknown_fields() {
    // Arrange
    let document = one(&json!({ "unknownFields": { "type": "string" } }));
    // Act
    let error = types_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.starts_with("[run] "), "{text}");
    assert!(text.contains("Purchase.unknownFields"), "{text}");
}

#[test]
fn types_writes_a_doc_line_and_no_deprecated_attribute_when_a_field_is_deprecated() {
    // Arrange
    let document = fixture();
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains(
            "    /// Deprecated by Google.\n    /// Set by Google; not sent.\n    #[serde(rename = \"name\""
        ),
        "{text}"
    );
    assert!(!text.contains("#[deprecated"), "{text}");
}

#[test]
fn types_writes_no_empty_doc_line_when_a_description_is_empty() {
    // Arrange
    let document = one(&json!({
        "blank": { "type": "string", "description": "" },
        "spaces": { "type": "string", "description": " \n\n more" }
    }));
    // Act
    let text = types_rs(&document, &PUBLISHER).unwrap();
    // Assert
    for line in text.lines() {
        let trimmed = line.trim();
        assert!(
            !trimmed.starts_with("///") || trimmed.len() > "/// ".len(),
            "empty doc line in:\n{text}"
        );
    }
}

#[test]
fn types_gives_the_same_bytes_when_generated_twice() {
    // Arrange
    let first = fixture();
    let second = fixture();
    // Act
    let one = types_rs(&first, &PUBLISHER).unwrap();
    let two = types_rs(&second, &PUBLISHER).unwrap();
    // Assert
    assert_eq!(one, two);
}

#[test]
fn shapes_lists_each_property_kind_when_generated() {
    // Arrange
    let document = document(&json!({
        "Track": {
            "id": "Track",
            "type": "object",
            "properties": {
                "track": { "type": "string" },
                "releases": { "type": "array", "items": { "$ref": "TrackRelease" } },
                "labels": { "type": "object", "additionalProperties": { "type": "string" } },
                "codes": { "type": "array", "items": { "type": "integer", "format": "int32" } },
                "latest": { "$ref": "TrackRelease" }
            }
        },
        "TrackRelease": { "id": "TrackRelease", "type": "object", "properties": {} }
    }));
    // Act
    let text = shapes_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.contains("use crate::call::FieldShape::{self, Array, Map, Object, Value};"),
        "{text}"
    );
    assert!(
        text.contains("pub static SHAPES: &[(&str, &[(&str, FieldShape)])] = &["),
        "{text}"
    );
    assert!(
        text.contains(
            "(\"Track\", &[(\"codes\", Array(&Value)), (\"labels\", Map(&Value)), (\"latest\", Object(\"TrackRelease\")), (\"releases\", Array(&Object(\"TrackRelease\"))), (\"track\", Value)]),"
        ),
        "{text}"
    );
    assert!(text.contains("(\"TrackRelease\", &[]),"), "{text}");
    assert!(text.find("(\"Track\",").unwrap() < text.find("(\"TrackRelease\",").unwrap());
}

#[test]
fn shapes_is_an_error_naming_the_property_when_it_is_an_object_without_a_schema() {
    // Arrange
    let document = one(&json!({ "inline": { "type": "object" } }));
    // Act
    let error = shapes_rs(&document, &PUBLISHER).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("Purchase.inline"), "{error}");
}

fn reporting(schemas: &serde_json::Value) -> Document {
    let document = json!({
        "name": "playdeveloperreporting",
        "rootUrl": "https://playdeveloperreporting.googleapis.com/",
        "schemas": schemas,
        "resources": {}
    });
    parse(document.to_string().as_bytes()).unwrap()
}

#[test]
fn types_strips_the_reporting_prefix_when_the_profile_says_so() {
    // Arrange
    let document = reporting(&json!({
        "GooglePlayDeveloperReportingV1beta1ErrorIssue": {
            "id": "GooglePlayDeveloperReportingV1beta1ErrorIssue",
            "type": "object",
            "properties": {
                "lastErrorReportTime": { "$ref": "GoogleTypeDateTime" },
                "type": { "type": "string", "enum": ["CRASH", "ANR"] }
            }
        },
        "GoogleTypeDateTime": {
            "id": "GoogleTypeDateTime",
            "type": "object",
            "properties": { "year": { "type": "integer", "format": "int32" } }
        }
    }));
    // Act
    let types = types_rs(&document, &REPORTING).unwrap();
    let shapes = shapes_rs(&document, &REPORTING).unwrap();
    // Assert
    for wanted in [
        "pub struct ErrorIssue {",
        "pub struct DateTime {",
        "pub last_error_report_time: Option<DateTime>,",
        "crate::wire_enum!(ErrorIssueType { Crash = \"CRASH\", Anr = \"ANR\" });",
    ] {
        assert!(types.contains(wanted), "no `{wanted}` in:\n{types}");
    }
    assert!(
        shapes.contains("(\"ErrorIssue\", &[(\"lastErrorReportTime\", Object(\"DateTime\")), (\"type\", Value)]),"),
        "{shapes}"
    );
    assert!(
        shapes.contains("(\"DateTime\", &[(\"year\", Value)]),"),
        "{shapes}"
    );
    for text in [&types, &shapes] {
        assert!(!text.contains("GooglePlayDeveloperReporting"), "{text}");
        assert!(!text.contains("GoogleType"), "{text}");
    }
}

#[test]
fn types_is_exit_2_naming_both_when_two_schemas_strip_to_one_name() {
    // Arrange
    let document = reporting(&json!({
        "GooglePlayDeveloperReportingV1beta1DateTime": {
            "id": "GooglePlayDeveloperReportingV1beta1DateTime",
            "type": "object",
            "properties": {}
        },
        "GoogleTypeDateTime": { "id": "GoogleTypeDateTime", "type": "object", "properties": {} }
    }));
    // Act
    let error = types_rs(&document, &REPORTING).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] the schemas GooglePlayDeveloperReportingV1beta1DateTime and GoogleTypeDateTime both become DateTime — report this"
    );
}

#[test]
fn shapes_imports_only_the_shapes_it_uses_when_no_property_is_a_map() {
    // Arrange
    let document = one(&json!({
        "orderId": { "type": "string" },
        "items": { "type": "array", "items": { "type": "string" } }
    }));
    // Act
    let text = shapes_rs(&document, &PUBLISHER).unwrap();
    // Assert
    assert!(
        text.starts_with("use crate::call::FieldShape::{self, Array, Value};\n"),
        "{text}"
    );
}
