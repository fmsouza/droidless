use serde_json::json;

use super::*;

fn parsed(document: &serde_json::Value) -> Result<Document> {
    parse(document.to_string().as_bytes())
}

fn fixture() -> serde_json::Value {
    json!({
        "name": "androidpublisher",
        "rootUrl": "https://androidpublisher.googleapis.com/",
        "schemas": {
            "Track": {
                "id": "Track",
                "type": "object",
                "description": "A track.",
                "deprecated": true,
                "properties": {
                    "releases": {
                        "type": "array",
                        "description": "The releases.",
                        "items": { "$ref": "TrackRelease" }
                    },
                    "status": {
                        "type": "string",
                        "enum": ["draft", "inProgress"],
                        "readOnly": true,
                        "deprecated": true
                    },
                    "labels": {
                        "type": "object",
                        "additionalProperties": { "type": "string", "format": "int64" }
                    }
                }
            },
            "Empty": { "id": "Empty", "type": "object" }
        },
        "resources": {
            "edits": {
                "methods": {
                    "get": {
                        "id": "androidpublisher.edits.get",
                        "httpMethod": "GET",
                        "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}",
                        "description": "Gets an edit.",
                        "deprecated": true,
                        "parameterOrder": ["packageName", "editId"],
                        "parameters": {
                            "packageName": {
                                "type": "string",
                                "location": "path",
                                "required": true,
                                "description": "Package name of the app."
                            },
                            "editId": { "type": "string", "location": "path", "required": true },
                            "productIds": {
                                "type": "string",
                                "location": "query",
                                "repeated": true
                            }
                        },
                        "response": { "$ref": "AppEdit" },
                        "supportsMediaDownload": true
                    }
                },
                "resources": {
                    "bundles": {
                        "methods": {
                            "upload": {
                                "id": "androidpublisher.edits.bundles.upload",
                                "httpMethod": "POST",
                                "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/bundles",
                                "parameterOrder": [],
                                "request": { "$ref": "Bundle" },
                                "mediaUpload": {
                                    "maxSize": "53687091200",
                                    "accept": ["application/octet-stream"],
                                    "protocols": {
                                        "simple": {
                                            "multipart": true,
                                            "path": "/upload/androidpublisher/v3/applications/{packageName}/edits/{editId}/bundles"
                                        }
                                    }
                                },
                                "supportsMediaUpload": true
                            }
                        }
                    }
                }
            }
        }
    })
}

#[test]
fn parse_reads_the_root_schemas_and_properties_when_given_a_document() {
    // Arrange
    let document = fixture();
    // Act
    let document = parsed(&document).unwrap();
    // Assert
    assert_eq!(document.name, "androidpublisher");
    assert_eq!(
        document.root_url,
        "https://androidpublisher.googleapis.com/"
    );
    assert_eq!(
        document.schemas.keys().collect::<Vec<_>>(),
        ["Empty", "Track"]
    );
    let empty = &document.schemas["Empty"];
    assert!(empty.properties.is_empty());
    assert_eq!(empty.description, "");
    assert!(!empty.deprecated);
    let track = &document.schemas["Track"];
    assert_eq!(track.description, "A track.");
    assert!(track.deprecated);
    let releases = &track.properties["releases"];
    assert_eq!(releases.description, "The releases.");
    assert!(!releases.read_only);
    assert!(!releases.deprecated);
    let Kind::Array(items) = &releases.kind else {
        panic!("releases is not an array: {releases:?}");
    };
    assert!(matches!(&items.kind, Kind::Reference(target) if target == "TrackRelease"));
    let status = &track.properties["status"];
    assert!(status.read_only);
    assert!(status.deprecated);
    let Kind::Plain {
        json_type,
        format,
        values,
    } = &status.kind
    else {
        panic!("status is not plain: {status:?}");
    };
    assert_eq!(json_type, "string");
    assert_eq!(format, &None);
    assert_eq!(values, &["draft", "inProgress"]);
    let Kind::Map(values) = &track.properties["labels"].kind else {
        panic!("labels is not a map");
    };
    assert!(matches!(
        &values.kind,
        Kind::Plain { json_type, format: Some(format), .. } if json_type == "string" && format == "int64"
    ));
}

#[test]
fn parse_reads_resources_methods_and_parameters_when_given_a_document() {
    // Arrange
    let document = fixture();
    // Act
    let document = parsed(&document).unwrap();
    // Assert
    let edits = &document.resources["edits"];
    let get = &edits.methods["get"];
    assert_eq!(get.id, "androidpublisher.edits.get");
    assert_eq!(get.http_method, "GET");
    assert_eq!(
        get.path,
        "androidpublisher/v3/applications/{packageName}/edits/{editId}"
    );
    assert_eq!(get.description, "Gets an edit.");
    assert!(get.deprecated);
    assert_eq!(get.parameter_order, ["packageName", "editId"]);
    assert_eq!(get.request, None);
    assert_eq!(get.response.as_deref(), Some("AppEdit"));
    assert!(get.supports_media_download);
    assert!(!get.use_media_download_service);
    assert!(get.media_upload.is_none());
    let package = &get.parameters["packageName"];
    assert_eq!(package.location, "path");
    assert!(package.required);
    assert!(!package.repeated);
    assert_eq!(package.value.description, "Package name of the app.");
    let products = &get.parameters["productIds"];
    assert_eq!(products.location, "query");
    assert!(!products.required);
    assert!(products.repeated);
    let upload = &edits.resources["bundles"].methods["upload"];
    assert_eq!(upload.request.as_deref(), Some("Bundle"));
    assert_eq!(upload.response, None);
    assert!(!upload.supports_media_download);
    let media = upload.media_upload.as_ref().unwrap();
    assert_eq!(media.max_size, 53_687_091_200);
    assert_eq!(media.accept, ["application/octet-stream"]);
    assert_eq!(
        media.path,
        "/upload/androidpublisher/v3/applications/{packageName}/edits/{editId}/bundles"
    );
    assert!(edits.resources["bundles"].resources.is_empty());
}

#[test]
fn parse_is_an_error_naming_where_when_a_needed_key_is_missing() {
    // Arrange
    let mut document = fixture();
    document["schemas"]["Track"]["properties"]["labels"]
        .as_object_mut()
        .unwrap()
        .remove("type");
    // Act
    let error = parsed(&document).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(
        error
            .to_string()
            .contains("schemas.Track.properties.labels.type"),
        "{error}"
    );
}

#[test]
fn parse_is_an_error_naming_where_when_a_key_has_another_type() {
    // Arrange
    let mut document = fixture();
    document["resources"]["edits"]["methods"]["get"]["httpMethod"] = json!(3);
    // Act
    let error = parsed(&document).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(
        error
            .to_string()
            .contains("resources.edits.methods.get.httpMethod"),
        "{error}"
    );
}

#[test]
fn parse_is_an_error_when_a_maximum_size_is_not_a_number() {
    // Arrange
    let mut document = fixture();
    document["resources"]["edits"]["resources"]["bundles"]["methods"]["upload"]["mediaUpload"]["maxSize"] =
        json!("50GB");
    // Act
    let error = parsed(&document).unwrap_err();
    // Assert
    assert!(error.to_string().contains("mediaUpload.maxSize"), "{error}");
}

#[test]
fn parse_is_an_error_when_the_document_is_not_json() {
    // Arrange
    let text = b"{ not json";
    // Act
    let error = parse(text).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("not JSON"), "{error}");
}
