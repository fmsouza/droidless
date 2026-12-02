use serde_json::json;

use super::*;

#[test]
fn unknown_fields_walks_arrays_and_maps_when_the_schema_nests_them() {
    // Arrange
    let tracks = json!({
        "kind": "k",
        "extra": 1,
        "tracks": [
            {"track": "internal", "releases": [{"name": "r", "newThing": true}]},
            {"track": "beta", "releases": [{"name": "r", "newThing": 2, "other": 3}], "added": 1},
        ],
    });
    let product = json!({
        "sku": "s",
        "listings": {"en-US": {"title": "t", "badge": 1}, "de-DE": {"title": "t"}},
        "prices": {"US": {"currency": "USD", "bonus": 1}},
    });
    // Act
    let from_arrays = unknown_fields("TracksListResponse", &tracks);
    let from_maps = unknown_fields("InAppProduct", &product);
    // Assert
    assert_eq!(
        from_arrays,
        [
            "extra",
            "tracks[].added",
            "tracks[].releases[].newThing",
            "tracks[].releases[].other",
        ]
    );
    assert_eq!(from_maps, ["listings{}.badge", "prices{}.bonus"]);
}

#[test]
fn unknown_fields_is_empty_when_every_key_is_known() {
    // Arrange
    let tracks = json!({
        "tracks": [{"track": "internal", "releases": [{"name": "r", "status": "completed"}]}],
    });
    // Act
    let known = unknown_fields("TracksListResponse", &tracks);
    let no_schema = unknown_fields("NoSuchSchema", &json!({"anything": 1}));
    let free_form = unknown_fields("Track", &json!({"track": {"any": {"thing": 1}}}));
    // Assert
    assert!(known.is_empty(), "{known:?}");
    assert!(no_schema.is_empty(), "{no_schema:?}");
    assert!(free_form.is_empty(), "{free_form:?}");
}

#[test]
fn unknown_reporting_fields_names_a_new_field_when_google_adds_one() {
    // Arrange
    let set = json!({
        "name": "apps/com.example/crashRateMetricSet",
        "freshnessInfo": {"freshnesses": [{"aggregationPeriod": "DAILY"}]},
        "newThing": 1,
    });
    // Act
    let found = unknown_reporting_fields("CrashRateMetricSet", &set);
    let publisher = unknown_fields("CrashRateMetricSet", &set);
    // Assert
    assert_eq!(found, ["newThing"]);
    assert!(publisher.is_empty());
}
