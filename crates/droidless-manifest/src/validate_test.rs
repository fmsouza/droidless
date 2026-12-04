use std::path::Path;

use droidless_testkit::{jpeg, png};

use super::*;
use crate::{PlayDir, ProjectFile, load};

const CSV: &[u8] = b"Question,Answer\nCollects data,No\n";

fn put(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A tree with every text, the three single images, two screenshots and a CSV.
fn complete(root: &Path) {
    put(root, "app.yml", b"defaultLanguage: en-US\n");
    put(root, "listings/en-US/title.txt", b"Droidless\n");
    put(root, "listings/en-US/short_description.txt", b"Short\n");
    put(root, "listings/en-US/full_description.txt", b"Full\n");
    put(
        root,
        "listings/en-US/video_url.txt",
        b"https://www.youtube.com/watch?v=abc\n",
    );
    put(root, "listings/en-US/icon.png", &png(512, 512, false, 1));
    put(
        root,
        "listings/en-US/feature_graphic.jpg",
        &jpeg(1024, 500, 2),
    );
    let shots = "listings/en-US/screenshots/phoneScreenshots";
    put(root, &format!("{shots}/01.png"), &png(1080, 1920, false, 3));
    put(root, &format!("{shots}/02.png"), &png(1080, 1920, false, 4));
    put(root, "release-notes/en-US.txt", b"Fixes\n");
    put(root, "data-safety.csv", CSV);
}

fn load_dir(root: &Path) -> PlayDir {
    load(root).unwrap().unwrap()
}

fn check(root: &Path) -> Vec<Finding> {
    validate(&load_dir(root), None, &Parts::all())
}

fn tree() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    complete(&root);
    (dir, root)
}

fn one(findings: &[Finding]) -> &Finding {
    assert_eq!(findings.len(), 1, "{findings:?}");
    &findings[0]
}

#[test]
fn validate_is_clean_when_play_is_complete_and_within_limits() {
    // Arrange
    let (_dir, root) = tree();
    // Act
    let findings = check(&root);
    // Assert
    assert_eq!(findings, vec![]);
}

#[test]
fn validate_names_the_field_and_count_when_a_title_is_31_characters() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/title.txt", "x".repeat(31).as_bytes());
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, Some(Part::Text));
    assert_eq!(finding.path, "play/listings/en-US/title.txt");
    assert_eq!(finding.message, "title is 31 characters; Play allows 30");
}

#[test]
fn validate_accepts_thirty_accented_characters_when_a_title_holds_them() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/title.txt", "é".repeat(30).as_bytes());
    // Act
    let findings = check(&root);
    // Assert
    assert_eq!(findings, vec![]);
}

#[test]
fn validate_is_an_error_when_the_title_is_empty() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/title.txt", b"\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.message, "the title is empty");
}

#[test]
fn validate_is_an_error_when_a_text_file_is_not_utf8() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "listings/en-US/short_description.txt",
        &[0xff, 0xfe, 0x41],
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.path, "play/listings/en-US/short_description.txt");
    assert_eq!(finding.message, "is not UTF-8 text; save it as UTF-8");
}

#[test]
fn validate_is_an_error_when_release_notes_pass_500_characters() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "release-notes/en-US.txt", "n".repeat(501).as_bytes());
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.part, None);
    assert_eq!(finding.path, "play/release-notes/en-US.txt");
    assert_eq!(
        finding.message,
        "release notes are 501 characters; Play allows 500"
    );
}

#[test]
fn validate_finds_an_error_when_a_release_notes_file_is_empty() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "release-notes/en-US.txt", b"\r\n\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.path, "play/release-notes/en-US.txt");
    assert_eq!(
        finding.message,
        "release notes are empty; write them or remove the file"
    );
}

#[test]
fn validate_finds_an_error_when_a_release_notes_file_holds_only_spaces() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "release-notes/en-US.txt", b"  \t \n  \n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(
        finding.message,
        "release notes are empty; write them or remove the file"
    );
}

#[test]
fn validate_is_an_error_when_an_image_is_not_png_or_jpeg() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/icon.png", b"GIF89a\x01\x00\x01\x00");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, Some(Part::Media));
    assert_eq!(finding.path, "play/listings/en-US/icon.png");
    assert_eq!(finding.message, "is not a PNG or JPEG image");
}

#[test]
fn validate_is_an_error_when_a_png_has_a_zero_width() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/icon.png", &png(0, 512, false, 1));
    // Act
    let findings = check(&root);
    // Assert
    assert_eq!(one(&findings).message, "is not a PNG or JPEG image");
}

#[test]
fn validate_warns_without_error_when_the_icon_is_not_512_square() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/icon.png", &png(500, 500, false, 1));
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.message, "is 500×500; Play asks for a 512×512 icon");
    assert_eq!(errors(&findings), 0);
}

#[test]
fn validate_warns_when_a_screenshot_type_has_nine() {
    // Arrange
    let (_dir, root) = tree();
    for n in 1..=9u8 {
        put(
            &root,
            &format!("listings/en-US/screenshots/tenInchScreenshots/{n:02}.png"),
            &png(1080, 1920, false, n),
        );
    }
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(
        finding.path,
        "play/listings/en-US/screenshots/tenInchScreenshots"
    );
    assert_eq!(finding.message, "holds 9 screenshots; Play shows at most 8");
}

#[test]
fn validate_warns_when_a_screenshot_has_alpha_or_a_side_outside_the_range() {
    // Arrange
    let (_dir, root) = tree();
    let shots = "listings/en-US/screenshots/phoneScreenshots";
    put(&root, &format!("{shots}/03.png"), &png(1080, 1920, true, 5));
    put(&root, &format!("{shots}/04.png"), &png(300, 600, false, 6));
    put(
        &root,
        &format!("{shots}/05.png"),
        &png(1000, 2500, false, 7),
    );
    // Act
    let findings = check(&root);
    // Assert
    let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        vec![
            "has transparency; Play asks for a screenshot without it",
            "is 300×600; Play asks for sides of 320 to 3840 pixels",
            "is 1000×2500; Play asks for a long side of at most twice the short side",
        ]
    );
    assert!(findings.iter().all(|f| f.severity == Severity::Warning));
}

#[test]
fn validate_warns_when_a_wear_screenshot_is_not_square() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "listings/en-US/screenshots/wearScreenshots/01.png",
        &png(400, 500, false, 5),
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(
        finding.message,
        "is 400×500; Play asks for a square wear screenshot"
    );
}

#[test]
fn validate_is_an_error_when_an_image_passes_the_upload_size_limit() {
    // Arrange
    let (_dir, root) = tree();
    let mut bytes = png(1080, 1920, false, 1);
    bytes.resize(15_728_641, 0);
    put(
        &root,
        "listings/en-US/screenshots/phoneScreenshots/03.png",
        &bytes,
    );
    // Act
    let findings = check(&root);
    // Assert
    let errors: Vec<&Finding> = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].message,
        "is 15728641 bytes; Play takes images of at most 15728640"
    );
}

#[test]
fn validate_is_an_error_when_a_locale_has_two_icon_files() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/icon.jpg", &jpeg(512, 512, 9));
    // Act
    let findings = check(&root);
    // Assert
    let duplicate: Vec<&Finding> = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .collect();
    assert_eq!(duplicate.len(), 1);
    assert_eq!(duplicate[0].part, Some(Part::Media));
    assert_eq!(duplicate[0].path, "play/listings/en-US/");
    assert_eq!(duplicate[0].message, "holds two icon files; keep one");
}

#[test]
fn validate_is_an_error_when_a_listing_directory_is_not_a_language() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/english/title.txt", b"Hi\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, None);
    assert_eq!(finding.path, "play/listings/english");
    assert_eq!(
        finding.message,
        "english is not a language code Play uses, such as en-US or es-419"
    );
}

#[test]
fn validate_is_an_error_when_a_screenshot_directory_is_not_a_type() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "listings/en-US/screenshots/phone/01.png",
        &png(1080, 1920, false, 1),
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, Some(Part::Media));
    assert_eq!(finding.path, "play/listings/en-US/screenshots/phone");
    assert_eq!(
        finding.message,
        "phone is not an image type; use phoneScreenshots, sevenInchScreenshots, tenInchScreenshots, tvScreenshots or wearScreenshots"
    );
}

#[test]
fn validate_warns_when_the_video_is_not_a_youtube_address() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "listings/en-US/video_url.txt",
        b"https://vimeo.com/1\n",
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(
        finding.message,
        "is not a YouTube address; Play shows only YouTube videos"
    );
}

#[test]
fn validate_warns_when_the_default_language_has_no_listing_directory() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "app.yml", b"defaultLanguage: de-DE\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.part, Some(Part::Details));
    assert_eq!(finding.path, "play/app.yml");
    assert_eq!(
        finding.message,
        "defaultLanguage is de-DE, but play/listings/de-DE does not exist"
    );
}

#[test]
fn validate_is_an_error_when_app_yml_declares_an_unknown_health_feature() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "app.yml",
        b"defaultLanguage: en-US\ndeclarations:\n  healthFeatures: [sleep]\n",
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, None);
    assert_eq!(finding.path, "play/app.yml");
    assert!(
        finding
            .message
            .starts_with("declarations.healthFeatures names sleep"),
        "{}",
        finding.message
    );
}

#[test]
fn validate_warns_when_a_file_in_a_locale_is_not_read() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/notes.md", b"mine\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.part, None);
    assert_eq!(finding.path, "play/listings/en-US/notes.md");
    assert_eq!(
        finding.message,
        "droidless does not read this file; it is kept as it is"
    );
}

#[test]
fn validate_is_an_error_when_csv_rows_differ_in_fields() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "data-safety.csv", b"a,b\nc,d,e\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, Some(Part::DataSafety));
    assert_eq!(finding.path, "play/data-safety.csv");
    assert_eq!(finding.message, "row 2 has 3 fields; the first row has 2");
}

#[test]
fn validate_is_an_error_when_the_csv_has_an_open_quote() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "data-safety.csv", b"a,b\nc,\"d\n");
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.message, "has a quote that is not closed (line 2)");
}

#[test]
fn validate_is_an_error_when_the_csv_is_empty_or_not_utf8() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "data-safety.csv", b"");
    let empty = check(&root);
    put(&root, "data-safety.csv", &[0xff, 0xfe]);
    // Act
    let bad = check(&root);
    // Assert
    assert_eq!(one(&empty).message, "is empty");
    assert_eq!(one(&bad).message, "is not UTF-8 text; save it as UTF-8");
}

#[test]
fn data_safety_findings_checks_bytes_outside_play_when_given_a_path() {
    // Arrange
    let bytes = b"a,\"b\n";
    // Act
    let findings = data_safety_findings(bytes, "play/data-safety.csv");
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, Some(Part::DataSafety));
    assert_eq!(finding.path, "play/data-safety.csv");
    assert_eq!(finding.message, "has a quote that is not closed (line 1)");
}

#[test]
fn validate_is_an_error_when_the_two_files_name_two_packages() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "app.yml",
        b"package: com.b\ndefaultLanguage: en-US\n",
    );
    let project = ProjectFile {
        package: Some("com.a".to_string()),
        ..ProjectFile::default()
    };
    // Act
    let findings = validate(&load_dir(&root), Some(&project), &Parts::all());
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, None);
    assert_eq!(
        finding.message,
        "droidless.yml is for com.a but play/app.yml is for com.b"
    );
}

#[test]
fn validate_keeps_only_the_asked_parts_findings_when_only_is_given() {
    // Arrange
    let (_dir, root) = tree();
    put(
        &root,
        "app.yml",
        b"package: com.b\ndefaultLanguage: en-US\n",
    );
    put(&root, "listings/en-US/icon.png", b"GIF89a\x01\x00\x01\x00");
    put(&root, "listings/en-US/title.txt", "x".repeat(31).as_bytes());
    let project = ProjectFile {
        package: Some("com.a".to_string()),
        ..ProjectFile::default()
    };
    let parts = Parts::only(&["text".to_string()]).unwrap();
    // Act
    let findings = validate(&load_dir(&root), Some(&project), &parts);
    // Assert
    let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        vec![
            "droidless.yml is for com.a but play/app.yml is for com.b",
            "title is 31 characters; Play allows 30",
        ]
    );
}

#[test]
fn validate_sorts_findings_by_path_when_several_files_have_findings() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/en-US/title.txt", "x".repeat(31).as_bytes());
    put(&root, "listings/en-US/icon.png", &png(500, 500, false, 1));
    put(&root, "data-safety.csv", b"a\nb,c\n");
    // Act
    let findings = check(&root);
    // Assert
    let paths: Vec<&str> = findings.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "play/data-safety.csv",
            "play/listings/en-US/icon.png",
            "play/listings/en-US/title.txt",
        ]
    );
}

#[test]
fn validate_keeps_the_language_error_when_only_media_is_asked() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "listings/english/title.txt", b"Hi\n");
    let media = Parts::only(&["media".to_string()]).unwrap();
    // Act
    let findings = validate(&load_dir(&root), None, &media);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.path, "play/listings/english");
}

/// `app.yml` declaring a content rating whose answers are in `content-rating.yml`.
const RATED: &[u8] = b"defaultLanguage: en-US\ndeclarations:\n  contentRating:\n    email: rating@example.com\n    category: utility\n    answers: content-rating.yml\n";

#[test]
fn validate_is_an_error_when_the_content_rating_answers_do_not_parse() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "app.yml", RATED);
    put(
        &root,
        "content-rating.yml",
        b"questionnaire: \"10.0\"\nanswers:\n  violence: [1]\n",
    );
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.part, None);
    assert_eq!(finding.path, "play/content-rating.yml");
    assert!(!finding.message.starts_with("play/"), "{}", finding.message);
}

#[test]
fn validate_is_an_error_when_the_content_rating_answers_are_missing() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "app.yml", RATED);
    // Act
    let findings = check(&root);
    // Assert
    let finding = one(&findings);
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.path, "play/content-rating.yml");
    assert!(
        finding.message.contains("does not exist"),
        "{}",
        finding.message
    );
}

#[test]
fn validate_finds_nothing_when_the_content_rating_answers_parse() {
    // Arrange
    let (_dir, root) = tree();
    put(&root, "app.yml", RATED);
    put(
        &root,
        "content-rating.yml",
        b"questionnaire: \"10.0\"\nanswers:\n  1: [2]\n",
    );
    // Act
    let findings = check(&root);
    // Assert
    assert!(findings.is_empty(), "{findings:?}");
}
