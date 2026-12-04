use std::path::Path;

use super::*;

#[test]
fn owner_names_the_part_when_given_each_kind_of_path() {
    // Arrange
    let cases = [
        ("listings/en-US/title.txt", Some(Part::Text)),
        ("listings/en-US/video_url.txt", Some(Part::Text)),
        ("listings/en-US/icon.png", Some(Part::Media)),
        ("listings/en-US/feature_graphic.jpeg", Some(Part::Media)),
        (
            "listings/en-US/screenshots/phoneScreenshots/01-a.png",
            Some(Part::Media),
        ),
        ("app.yml", Some(Part::Details)),
        ("media.lock", Some(Part::Media)),
        ("products/x.yml", Some(Part::Products)),
        ("subscriptions/x.yml", Some(Part::Subscriptions)),
        ("products/notes.txt", None),
        ("products/x.yaml", None),
        ("products/x.YML", None),
        ("products/nested/x.yml", None),
        ("products/.x.yml", None),
        ("data-safety.csv", None),
        ("data-safety.lock", None),
        ("content-rating.yml", None),
        ("release-notes/en-US.txt", None),
        ("listings/en-US/notes.md", None),
        ("listings/en-US/screenshots/phone/01-a.png", None),
        (
            "listings/en-US/screenshots/phoneScreenshots/.DS_Store",
            None,
        ),
        ("listings/en-US/icon.gif", None),
    ];
    // Act / Assert
    for (path, part) in cases {
        assert_eq!(owner(Path::new(path)), part, "{path}");
    }
}

#[test]
fn image_name_keeps_the_rest_of_the_name_when_the_position_changes() {
    // Arrange
    let sha = "abcdef1234567890";
    let phone = ImageKind::PhoneScreenshots;
    // Act / Assert
    assert_eq!(
        image_name(phone, 3, Some("01-home.png"), sha, ImageFormat::Png),
        "03-home.png"
    );
    assert_eq!(
        image_name(phone, 2, Some("home.png"), sha, ImageFormat::Png),
        "02-home.png"
    );
    assert_eq!(
        image_name(phone, 2, None, sha, ImageFormat::Png),
        "02-abcdef12.png"
    );
    assert_eq!(
        image_name(phone, 12, Some("01-"), sha, ImageFormat::Jpeg),
        "12-abcdef12.jpg"
    );
    assert_eq!(
        image_name(ImageKind::Icon, 1, None, sha, ImageFormat::Jpeg),
        "icon.jpg"
    );
    assert_eq!(
        image_name(
            ImageKind::FeatureGraphic,
            1,
            Some("x.png"),
            sha,
            ImageFormat::Png
        ),
        "feature_graphic.png"
    );
}

#[test]
fn classify_is_the_content_rating_when_the_file_is_content_rating_yml() {
    // Arrange
    let cases: [(&[&str], Slot<'_>); 3] = [
        (&["content-rating.yml"], Slot::ContentRating),
        (&["listings", "content-rating.yml"], Slot::Kept),
        (&["content-rating.yaml"], Slot::Kept),
    ];
    // Act / Assert
    for (components, slot) in cases {
        assert_eq!(classify(components), slot, "{components:?}");
    }
}
