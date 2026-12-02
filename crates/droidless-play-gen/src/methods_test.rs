use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::model::parse;
use crate::profile::{PUBLISHER, REPORTING};

fn path(name: &str) -> Value {
    json!({ "type": "string", "location": "path", "required": true, "description": format!("The {name}.") })
}

fn schemas() -> Value {
    json!({
        "AppEdit": { "id": "AppEdit", "type": "object", "properties": { "id": { "type": "string" } } },
        "Track": { "id": "Track", "type": "object", "properties": { "track": { "type": "string" } } },
        "Bundle": { "id": "Bundle", "type": "object", "properties": { "sha256": { "type": "string" } } },
        "ImagesListResponse": { "id": "ImagesListResponse", "type": "object", "properties": {} },
        "ImagesUploadResponse": { "id": "ImagesUploadResponse", "type": "object", "properties": {} },
        "User": { "id": "User", "type": "object", "properties": { "name": { "type": "string" } } },
        "ListUsersResponse": {
            "id": "ListUsersResponse",
            "type": "object",
            "properties": { "nextPageToken": { "type": "string" } }
        },
        "ReviewsListResponse": {
            "id": "ReviewsListResponse",
            "type": "object",
            "properties": { "tokenPagination": { "$ref": "TokenPagination" } }
        },
        "TokenPagination": {
            "id": "TokenPagination",
            "type": "object",
            "properties": { "nextPageToken": { "type": "string" } }
        },
        "ProductPurchase": { "id": "ProductPurchase", "type": "object", "properties": {} }
    })
}

fn image_type() -> Value {
    json!({
        "type": "string",
        "location": "path",
        "required": true,
        "enum": ["appImageTypeUnspecified", "phoneScreenshots", "icon"]
    })
}

fn resources() -> Value {
    json!({
        "edits": {
            "methods": {
                "get": {
                    "id": "androidpublisher.edits.get",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}",
                    "description": "Gets an edit.\n\nMore that is not written.",
                    "parameterOrder": ["packageName", "editId"],
                    "parameters": { "packageName": path("package"), "editId": path("edit") },
                    "response": { "$ref": "AppEdit" }
                },
                "insert": {
                    "id": "androidpublisher.edits.insert",
                    "httpMethod": "POST",
                    "path": "androidpublisher/v3/applications/{packageName}/edits",
                    "parameterOrder": ["packageName"],
                    "parameters": { "packageName": path("package") },
                    "request": { "$ref": "AppEdit" },
                    "response": { "$ref": "AppEdit" }
                },
                "delete": {
                    "id": "androidpublisher.edits.delete",
                    "httpMethod": "DELETE",
                    "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}",
                    "parameterOrder": ["packageName", "editId"],
                    "parameters": { "packageName": path("package"), "editId": path("edit") }
                },
                "commit": {
                    "id": "androidpublisher.edits.commit",
                    "httpMethod": "POST",
                    "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}:commit",
                    "parameterOrder": ["packageName", "editId"],
                    "parameters": {
                        "packageName": path("package"),
                        "editId": path("edit"),
                        "changesNotSentForReview": { "type": "boolean", "location": "query" },
                        "changesInReviewBehavior": {
                            "type": "string",
                            "location": "query",
                            "enum": ["CHANGES_IN_REVIEW_BEHAVIOR_TYPE_UNSPECIFIED", "CANCEL_IN_REVIEW_AND_SUBMIT", "ERROR_IF_IN_REVIEW"]
                        }
                    },
                    "response": { "$ref": "AppEdit" }
                }
            },
            "resources": {
                "tracks": {
                    "methods": {
                        "create": {
                            "id": "androidpublisher.edits.tracks.create",
                            "httpMethod": "POST",
                            "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/tracks",
                            "parameterOrder": ["packageName", "editId"],
                            "parameters": { "packageName": path("package"), "editId": path("edit") },
                            "request": { "$ref": "Track" },
                            "response": { "$ref": "Track" }
                        }
                    }
                },
                "images": {
                    "methods": {
                        "delete": {
                            "id": "androidpublisher.edits.images.delete",
                            "httpMethod": "DELETE",
                            "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/listings/{language}/{imageType}/{imageId}",
                            "parameterOrder": ["packageName", "editId", "language", "imageType", "imageId"],
                            "parameters": {
                                "packageName": path("package"),
                                "editId": path("edit"),
                                "language": path("language"),
                                "imageType": image_type(),
                                "imageId": path("image")
                            }
                        },
                        "list": {
                            "id": "androidpublisher.edits.images.list",
                            "httpMethod": "GET",
                            "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/listings/{language}/{imageType}",
                            "parameterOrder": ["packageName", "editId", "language", "imageType"],
                            "parameters": {
                                "packageName": path("package"),
                                "editId": path("edit"),
                                "language": path("language"),
                                "imageType": image_type()
                            },
                            "response": { "$ref": "ImagesListResponse" }
                        },
                        "upload": {
                            "id": "androidpublisher.edits.images.upload",
                            "httpMethod": "POST",
                            "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/listings/{language}/{imageType}",
                            "parameterOrder": ["packageName", "editId", "language", "imageType"],
                            "parameters": {
                                "packageName": path("package"),
                                "editId": path("edit"),
                                "language": path("language"),
                                "imageType": image_type()
                            },
                            "mediaUpload": {
                                "maxSize": "15728640",
                                "accept": ["image/*"],
                                "protocols": { "simple": {
                                    "multipart": true,
                                    "path": "/upload/androidpublisher/v3/applications/{packageName}/edits/{editId}/listings/{language}/{imageType}"
                                } }
                            },
                            "supportsMediaUpload": true,
                            "response": { "$ref": "ImagesUploadResponse" }
                        }
                    }
                },
                "bundles": {
                    "methods": {
                        "upload": {
                            "id": "androidpublisher.edits.bundles.upload",
                            "httpMethod": "POST",
                            "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}/bundles",
                            "parameterOrder": ["packageName", "editId"],
                            "parameters": { "packageName": path("package"), "editId": path("edit") },
                            "mediaUpload": {
                                "maxSize": "53687091200",
                                "accept": ["application/octet-stream"],
                                "protocols": { "simple": {
                                    "multipart": true,
                                    "path": "/upload/androidpublisher/v3/applications/{packageName}/edits/{editId}/bundles"
                                } }
                            },
                            "supportsMediaUpload": true,
                            "response": { "$ref": "Bundle" }
                        }
                    }
                }
            }
        },
        "users": {
            "methods": {
                "patch": {
                    "id": "androidpublisher.users.patch",
                    "httpMethod": "PATCH",
                    "path": "androidpublisher/v3/{+name}",
                    "parameterOrder": ["name"],
                    "parameters": {
                        "name": path("name"),
                        "updateMask": { "type": "string", "location": "query", "format": "google-fieldmask" }
                    },
                    "request": { "$ref": "User" },
                    "response": { "$ref": "User" }
                },
                "list": {
                    "id": "androidpublisher.users.list",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/{+parent}/users",
                    "parameterOrder": ["parent"],
                    "parameters": {
                        "parent": path("parent"),
                        "pageSize": { "type": "integer", "format": "int32", "location": "query" },
                        "pageToken": { "type": "string", "location": "query" }
                    },
                    "response": { "$ref": "ListUsersResponse" }
                }
            }
        },
        "reviews": {
            "methods": {
                "list": {
                    "id": "androidpublisher.reviews.list",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/applications/{packageName}/reviews",
                    "parameterOrder": ["packageName"],
                    "parameters": {
                        "packageName": path("package"),
                        "token": { "type": "string", "location": "query" },
                        "maxResults": { "type": "integer", "format": "uint32", "location": "query" }
                    },
                    "response": { "$ref": "ReviewsListResponse" }
                }
            }
        },
        "generatedapks": {
            "methods": {
                "download": {
                    "id": "androidpublisher.generatedapks.download",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/applications/{packageName}/generatedApks/{versionCode}/downloads/{downloadId}:download",
                    "parameterOrder": ["packageName", "versionCode", "downloadId"],
                    "parameters": {
                        "packageName": path("package"),
                        "versionCode": { "type": "integer", "format": "int32", "location": "path", "required": true },
                        "downloadId": path("download")
                    },
                    "supportsMediaDownload": true,
                    "useMediaDownloadService": true
                }
            }
        },
        "purchases": {
            "resources": {
                "products": {
                    "methods": {
                        "get": {
                            "id": "androidpublisher.purchases.products.get",
                            "httpMethod": "GET",
                            "path": "androidpublisher/v3/applications/{packageName}/purchases/products/{productId}/tokens/{token}",
                            "parameterOrder": ["packageName", "productId", "token"],
                            "parameters": {
                                "packageName": path("package"),
                                "productId": path("product"),
                                "token": path("token")
                            },
                            "response": { "$ref": "ProductPurchase" }
                        }
                    }
                }
            }
        },
        "orders": {
            "methods": {
                "batchget": {
                    "id": "androidpublisher.orders.batchget",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/applications/{packageName}/orders:batchGet",
                    "parameterOrder": ["packageName"],
                    "parameters": {
                        "packageName": path("package"),
                        "orderIds": { "type": "string", "location": "query", "repeated": true }
                    },
                    "response": { "$ref": "AppEdit" }
                }
            }
        }
    })
}

fn document_with(resources: &Value) -> Document {
    let document = json!({
        "name": "androidpublisher",
        "rootUrl": "https://androidpublisher.googleapis.com/",
        "schemas": schemas(),
        "resources": resources
    });
    parse(document.to_string().as_bytes()).unwrap()
}

fn fixture() -> Document {
    document_with(&resources())
}

/// One method `m` in the resource `things`, with `parameters`.
fn one_method(parameters: &Value) -> Document {
    document_with(&json!({
        "things": {
            "methods": {
                "m": {
                    "id": "androidpublisher.things.m",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/things",
                    "parameterOrder": [],
                    "parameters": parameters
                }
            }
        }
    }))
}

/// The text between `start` and the end of the `pub mod` it opens.
fn module<'a>(text: &'a str, start: &str) -> &'a str {
    let from = text.find(start).unwrap();
    let rest = &text[from..];
    let mut depth = 0;
    for (at, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[..=at];
                }
            }
            _ => {}
        }
    }
    rest
}

#[test]
fn methods_builds_the_path_from_its_parameters_in_order_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    assert!(
        text.contains("pub fn get(package_name: &str, edit_id: &str) -> Result<Call<AppEdit>> {"),
        "{text}"
    );
    assert!(
        text.contains(
            "Call::new(Method::Get, &format!(\"androidpublisher/v3/applications/{}/edits/{}\", segment(\"packageName\", package_name)?, segment(\"editId\", edit_id)?), Some(\"AppEdit\"))"
        ),
        "{text}"
    );
    assert!(text.contains("/// Gets an edit.\n"), "{text}");
    assert!(!text.contains("More that is not written"), "{text}");
}

#[test]
fn methods_sends_the_body_as_json_when_the_method_takes_one() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    assert!(
        text.contains(
            "pub fn insert(package_name: &str, body: &AppEdit) -> Result<Call<AppEdit>> {"
        ),
        "{text}"
    );
    assert!(text.contains(".json(body)"), "{text}");
}

#[test]
fn methods_uses_reserved_expansion_when_the_path_has_a_plus_parameter() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "users").unwrap();
    // Assert
    assert!(
        text.contains("&format!(\"androidpublisher/v3/{}\", reserved(\"name\", name)?)"),
        "{text}"
    );
    assert!(text.contains("reserved(\"parent\", parent)?"), "{text}");
}

#[test]
fn methods_puts_optional_query_parameters_in_a_params_struct_when_the_method_has_them() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    for line in [
        "#[derive(Debug, Clone, Default)]\npub struct CommitParams {",
        "pub changes_in_review_behavior: Option<ChangesInReviewBehavior>,",
        "pub changes_not_sent_for_review: Option<bool>,",
        "crate::wire_enum!(ChangesInReviewBehavior { ChangesInReviewBehaviorTypeUnspecified = \"CHANGES_IN_REVIEW_BEHAVIOR_TYPE_UNSPECIFIED\", CancelInReviewAndSubmit = \"CANCEL_IN_REVIEW_AND_SUBMIT\", ErrorIfInReview = \"ERROR_IF_IN_REVIEW\" });",
        "pub fn commit(package_name: &str, edit_id: &str, params: &CommitParams) -> Result<Call<AppEdit>> {",
        "call = call.query(\"changesInReviewBehavior\", value.as_str());",
        "call = call.query(\"changesNotSentForReview\", &value.to_string());",
    ] {
        assert!(text.contains(line), "no `{line}` in:\n{text}");
    }
    assert!(!text.contains("CommitChangesInReviewBehavior"), "{text}");
}

#[test]
fn methods_appends_optional_query_parameters_in_sorted_order_when_given_them() {
    // Arrange
    let document = one_method(&json!({
        "zeta": { "type": "string", "location": "query" },
        "alpha": { "type": "string", "location": "query" }
    }));
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    let at = |needle: &str| text.find(needle).unwrap();
    assert!(
        at("call.query(\"alpha\", value)") < at("call.query(\"zeta\", value)"),
        "{text}"
    );
    assert!(
        at("pub alpha: Option<String>") < at("pub zeta: Option<String>"),
        "{text}"
    );
}

#[test]
fn methods_dedupes_a_parameter_enum_when_two_methods_share_its_values() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    let images = module(&text, "pub mod images {");
    assert_eq!(images.matches("crate::wire_enum!(").count(), 1, "{images}");
    assert!(
        images.contains("crate::wire_enum!(ImageType { AppImageTypeUnspecified = \"appImageTypeUnspecified\", PhoneScreenshots = \"phoneScreenshots\", Icon = \"icon\" });"),
        "{images}"
    );
    assert_eq!(
        images.matches("image_type: &ImageType").count(),
        3,
        "{images}"
    );
    assert!(
        images.contains("segment(\"imageType\", image_type.as_str())?"),
        "{images}"
    );
}

#[test]
fn methods_names_a_parameter_enum_after_its_method_when_two_methods_give_it_other_values() {
    // Arrange
    let kind = |values: Value| json!({ "type": "string", "location": "query", "enum": values });
    let document = document_with(&json!({
        "things": {
            "methods": {
                "first": {
                    "id": "androidpublisher.things.first",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/first",
                    "parameters": { "kind": kind(json!(["a", "b"])) }
                },
                "second": {
                    "id": "androidpublisher.things.second",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/second",
                    "parameters": { "kind": kind(json!(["a", "c"])) }
                }
            }
        }
    }));
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    assert!(
        text.contains("crate::wire_enum!(FirstKind { A = \"a\", B = \"b\" });"),
        "{text}"
    );
    assert!(
        text.contains("crate::wire_enum!(SecondKind { A = \"a\", C = \"c\" });"),
        "{text}"
    );
    assert!(text.contains("pub kind: Option<FirstKind>,"), "{text}");
}

#[test]
fn methods_marks_a_media_upload_with_its_path_limit_and_types_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    let bundles = module(&text, "pub mod bundles {");
    assert!(
        bundles.contains(
            "Call::upload(&format!(\"/upload/androidpublisher/v3/applications/{}/edits/{}/bundles\", segment(\"packageName\", package_name)?, segment(\"editId\", edit_id)?), MediaSpec { max_size: 53687091200, accept: &[\"application/octet-stream\"], has_metadata: false }, Some(\"Bundle\"))"
        ),
        "{bundles}"
    );
    assert!(
        bundles.contains("use crate::call::{Call, MediaSpec, segment};"),
        "{bundles}"
    );
    assert!(!bundles.contains("Method"), "{bundles}");
}

#[test]
fn methods_marks_paging_when_the_method_takes_a_page_token() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "users").unwrap();
    // Assert
    assert!(text.contains(".paged(Paging::PageToken)"), "{text}");
    assert!(text.contains("pub page_token: Option<String>,"), "{text}");
    assert!(
        text.contains("call = call.query(\"pageSize\", &value.to_string());"),
        "{text}"
    );
}

#[test]
fn methods_marks_token_pagination_when_the_answer_nests_it() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "reviews").unwrap();
    // Assert
    assert!(text.contains(".paged(Paging::TokenPagination)"), "{text}");
    assert!(!text.contains("Paging::PageToken"), "{text}");
}

/// One method `m` in the resource `things`, at `path`, with `parameters` and the answer
/// `response`.
fn one_list(path: &str, parameters: &Value, response: &str) -> Document {
    let order: Vec<&String> = parameters
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, parameter)| parameter["location"] == "path")
        .map(|(wire, _)| wire)
        .collect();
    document_with(&json!({
        "things": {
            "methods": {
                "m": {
                    "id": "androidpublisher.things.m",
                    "httpMethod": "GET",
                    "path": path,
                    "parameterOrder": order,
                    "parameters": parameters,
                    "response": { "$ref": response }
                }
            }
        }
    }))
}

#[test]
fn methods_does_not_mark_paging_when_the_token_is_a_path_parameter() {
    // Arrange
    let document = one_list(
        "androidpublisher/v3/things/{token}",
        &json!({ "token": path("token") }),
        "ReviewsListResponse",
    );
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    assert!(!text.contains(".paged("), "{text}");
}

#[test]
fn methods_does_not_mark_paging_when_the_answer_has_no_next_page_token() {
    // Arrange
    let document = one_list(
        "androidpublisher/v3/things",
        &json!({ "pageToken": { "type": "string", "location": "query" } }),
        "AppEdit",
    );
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    assert!(!text.contains(".paged("), "{text}");
}

#[test]
fn methods_takes_a_secret_when_a_parameter_is_named_like_one() {
    // Arrange
    let document = fixture();
    // Act
    let products = resource_rs(&document, &PUBLISHER, "purchases").unwrap();
    let reviews = resource_rs(&document, &PUBLISHER, "reviews").unwrap();
    // Assert
    assert!(
        products.contains("pub fn get(package_name: &str, product_id: &str, token: &Secret)"),
        "{products}"
    );
    assert!(
        products.contains("segment(\"token\", &String::from_utf8_lossy(token.expose()))?"),
        "{products}"
    );
    assert!(
        products.contains("use droidless_core::{Result, Secret};"),
        "{products}"
    );
    assert!(reviews.contains("pub token: Option<Secret>,"), "{reviews}");
    assert!(
        reviews.contains("call = call.query(\"token\", &String::from_utf8_lossy(value.expose()));"),
        "{reviews}"
    );
}

#[test]
fn methods_appends_each_value_when_a_query_parameter_is_repeated() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "orders").unwrap();
    // Assert
    assert!(
        text.contains("pub order_ids: Option<Vec<String>>,"),
        "{text}"
    );
    assert!(
        text.contains("for value in values {\ncall = call.query(\"orderIds\", value);"),
        "{text}"
    );
}

#[test]
fn methods_returns_a_download_call_when_the_method_supports_media_download() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "generatedapks").unwrap();
    // Assert
    assert!(
        text.contains("pub fn download(package_name: &str, version_code: i32, download_id: &str) -> Result<Call<Download>> {"),
        "{text}"
    );
    assert!(text.contains(".media_download()"), "{text}");
    assert!(
        text.contains(
            "Call::download_service(&format!(\"androidpublisher/v3/applications/{}/generatedApks/"
        ),
        "{text}"
    );
    assert!(
        text.contains("segment(\"versionCode\", &version_code.to_string())?"),
        "{text}"
    );
}

#[test]
fn methods_answers_empty_when_the_method_has_no_response() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    assert!(
        text.contains("pub fn delete(package_name: &str, edit_id: &str) -> Result<Call<Empty>> {"),
        "{text}"
    );
    assert!(
        text.contains(
            "Call::new(Method::Delete, &format!(\"androidpublisher/v3/applications/{}/edits/{}\", segment(\"packageName\", package_name)?, segment(\"editId\", edit_id)?), None)"
        ),
        "{text}"
    );
}

#[test]
fn methods_nests_sub_resources_as_modules_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    assert!(text.contains("pub mod tracks {"), "{text}");
    assert!(!text.contains("pub mod edits {"), "{text}");
    let insert = text.find("pub fn insert").unwrap();
    let first_module = text.find("pub mod ").unwrap();
    assert!(insert < first_module, "{text}");
    let tracks = module(&text, "pub mod tracks {");
    assert!(tracks.contains("pub fn create("), "{tracks}");
    assert!(
        tracks.contains("use crate::generated::types::Track;"),
        "{tracks}"
    );
}

#[test]
fn methods_imports_only_what_a_module_uses_in_sorted_order_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    let top = &text[..text.find("pub mod ").unwrap()];
    assert!(top.contains("use droidless_core::Result;\n"), "{top}");
    assert!(top.contains("use droidless_http::Method;\n"), "{top}");
    assert!(
        top.contains("use crate::call::{Call, Empty, segment};\n"),
        "{top}"
    );
    assert!(
        top.contains("use crate::generated::types::AppEdit;\n"),
        "{top}"
    );
    assert!(!top.contains("Paging"), "{top}");
}

#[test]
fn methods_allows_many_arguments_when_a_function_takes_more_than_seven() {
    // Arrange
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let parameters: serde_json::Map<String, Value> = names
        .iter()
        .map(|name| ((*name).to_string(), path(name)))
        .collect();
    let document = document_with(&json!({
        "things": {
            "methods": {
                "m": {
                    "id": "androidpublisher.things.m",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/{a}/{b}/{c}/{d}/{e}/{f}/{g}/{h}",
                    "parameterOrder": names,
                    "parameters": parameters
                }
            }
        }
    }));
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    assert!(
        text.contains("#[allow(clippy::too_many_arguments)]\npub fn m("),
        "{text}"
    );
}

#[test]
fn methods_is_an_error_naming_the_parameter_when_its_format_is_unknown() {
    // Arrange
    let document = one_method(&json!({
        "size": { "type": "integer", "format": "int128", "location": "query" }
    }));
    // Act
    let error = resource_rs(&document, &PUBLISHER, "things").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    let text = error.to_string();
    assert!(text.contains("androidpublisher.things.m.size"), "{text}");
}

#[test]
fn methods_is_an_error_when_the_download_service_is_used_with_a_method_other_than_get() {
    // Arrange
    let mut resources = resources();
    resources["generatedapks"]["methods"]["download"]["httpMethod"] = json!("POST");
    let document = document_with(&resources);
    // Act
    let error = resource_rs(&document, &PUBLISHER, "generatedapks").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    let text = error.to_string();
    assert!(
        text.contains("androidpublisher.generatedapks.download"),
        "{text}"
    );
    assert!(text.contains("download service"), "{text}");
}

#[test]
fn methods_is_an_error_when_the_resource_does_not_exist() {
    // Arrange
    let document = fixture();
    // Act
    let error = resource_rs(&document, &PUBLISHER, "nothing").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("nothing"), "{error}");
}

#[test]
fn methods_gives_the_same_bytes_when_generated_twice() {
    // Arrange
    let document = fixture();
    // Act
    let first = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    let second = resource_rs(&document, &PUBLISHER, "edits").unwrap();
    // Assert
    assert_eq!(first, second);
}

fn reporting() -> Document {
    let document = json!({
        "name": "playdeveloperreporting",
        "rootUrl": "https://playdeveloperreporting.googleapis.com/",
        "schemas": {
            "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetRequest": {
                "id": "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetRequest",
                "type": "object",
                "properties": { "pageToken": { "type": "string" } }
            },
            "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetResponse": {
                "id": "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetResponse",
                "type": "object",
                "properties": { "nextPageToken": { "type": "string" } }
            }
        },
        "resources": {
            "vitals": {
                "resources": {
                    "crashrate": {
                        "methods": {
                            "query": {
                                "id": "playdeveloperreporting.vitals.crashrate.query",
                                "httpMethod": "POST",
                                "path": "v1beta1/{+name}:query",
                                "parameterOrder": ["name"],
                                "parameters": {
                                    "name": {
                                        "type": "string",
                                        "location": "path",
                                        "required": true,
                                        "pattern": "^apps/[^/]+/crashRateMetricSet$"
                                    }
                                },
                                "request": { "$ref": "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetRequest" },
                                "response": { "$ref": "GooglePlayDeveloperReportingV1beta1QueryCrashRateMetricSetResponse" }
                            }
                        }
                    }
                }
            }
        }
    });
    parse(document.to_string().as_bytes()).unwrap()
}

#[test]
fn methods_builds_call_at_reporting_when_the_profile_is_reporting() {
    // Arrange
    let document = reporting();
    // Act
    let text = resource_rs(&document, &REPORTING, "vitals").unwrap();
    // Assert
    for wanted in [
        "use crate::call::{Api, Call, reserved};",
        "use crate::generated::reporting::types::{QueryCrashRateMetricSetRequest, QueryCrashRateMetricSetResponse};",
        "pub fn query(name: &str, body: &QueryCrashRateMetricSetRequest) -> Result<Call<QueryCrashRateMetricSetResponse>> {",
        "Call::at(Api::Reporting, Method::Post, ",
        "reserved(\"name\", name)?",
        "Some(\"QueryCrashRateMetricSetResponse\")",
    ] {
        assert!(text.contains(wanted), "no `{wanted}` in:\n{text}");
    }
    assert!(!text.contains("Call::new("), "{text}");
}

#[test]
fn methods_keeps_call_new_when_the_profile_is_publisher() {
    // Arrange
    let document = document_with(&json!({
        "things": {
            "methods": {
                "get": {
                    "id": "androidpublisher.things.get",
                    "httpMethod": "GET",
                    "path": "androidpublisher/v3/things/{packageName}",
                    "parameterOrder": ["packageName"],
                    "parameters": { "packageName": path("package") },
                    "response": { "$ref": "AppEdit" }
                }
            }
        }
    }));
    // Act
    let text = resource_rs(&document, &PUBLISHER, "things").unwrap();
    // Assert
    assert_eq!(
        text,
        "//! The calls of the `things` resource.\n\n\
         use droidless_core::Result;\n\
         use droidless_http::Method;\n\n\
         use crate::call::{Call, segment};\n\
         use crate::generated::types::AppEdit;\n\n\
         pub fn get(package_name: &str) -> Result<Call<AppEdit>> {\n\
         Call::new(Method::Get, &format!(\"androidpublisher/v3/things/{}\", segment(\"packageName\", package_name)?), Some(\"AppEdit\"))\n\
         }\n"
    );
}

#[test]
fn methods_is_an_error_when_a_reporting_method_takes_an_upload() {
    // Arrange
    let mut document = reporting();
    let method = document
        .resources
        .get_mut("vitals")
        .and_then(|vitals| vitals.resources.get_mut("crashrate"))
        .and_then(|crashrate| crashrate.methods.get_mut("query"))
        .unwrap();
    method.media_upload = Some(crate::model::MediaUpload {
        max_size: 10,
        accept: vec!["*/*".to_string()],
        path: "/upload/v1beta1/{+name}:query".to_string(),
    });
    // Act
    let error = resource_rs(&document, &REPORTING, "vitals").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert!(
        error
            .to_string()
            .contains("playdeveloperreporting.vitals.crashrate.query"),
        "{error}"
    );
}
