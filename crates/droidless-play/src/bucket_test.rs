use super::*;

#[test]
fn list_objects_builds_the_storage_url_when_given_a_prefix() {
    // Arrange
    let prefix = "stats/installs/";
    // Act
    let call = list_objects("pubsite_prod_rev_1", prefix).unwrap();
    // Assert
    assert_eq!(call.api, Api::Storage);
    assert_eq!(call.request.method, Method::Get);
    assert_eq!(call.paging, Some(Paging::PageToken));
    assert_eq!(
        call.request.url.as_str(),
        "https://storage.googleapis.com/storage/v1/b/pubsite_prod_rev_1/o?prefix=stats%2Finstalls%2F"
    );
}

#[test]
fn list_objects_sends_no_prefix_when_the_prefix_is_empty() {
    // Arrange
    let prefix = "";
    // Act
    let call = list_objects("pubsite_prod_rev_1", prefix).unwrap();
    // Assert
    assert_eq!(
        call.request.url.as_str(),
        "https://storage.googleapis.com/storage/v1/b/pubsite_prod_rev_1/o"
    );
}

#[test]
fn get_object_encodes_slashes_when_the_name_has_folders() {
    // Arrange
    let name = "stats/installs/installs_a_202611_country.csv";
    // Act
    let call = get_object("pubsite_prod_rev_1", name).unwrap();
    // Assert
    assert_eq!(call.api, Api::Storage);
    assert_eq!(call.request.method, Method::Get);
    assert_eq!(
        call.request.url.as_str(),
        "https://storage.googleapis.com/storage/v1/b/pubsite_prod_rev_1/o/stats%2Finstalls%2Finstalls_a_202611_country.csv?alt=media"
    );
}

#[test]
fn objects_page_is_empty_when_items_is_absent() {
    // Arrange
    let body = r#"{"kind": "storage#objects"}"#;
    // Act
    let page: ObjectsPage = serde_json::from_str(body).unwrap();
    // Assert
    assert!(page.items.is_empty());
}

#[test]
fn report_object_reads_name_size_and_updated_when_google_sends_more() {
    // Arrange
    let body = r#"{"name": "sales/salesreport_202611.zip", "size": "1024",
        "updated": "2026-12-01T10:00:00.000Z", "contentType": "application/zip"}"#;
    // Act
    let object: ReportObject = serde_json::from_str(body).unwrap();
    // Assert
    assert_eq!(
        object,
        ReportObject {
            name: "sales/salesreport_202611.zip".to_owned(),
            size: Some("1024".to_owned()),
            updated: Some("2026-12-01T10:00:00.000Z".to_owned()),
        }
    );
}
