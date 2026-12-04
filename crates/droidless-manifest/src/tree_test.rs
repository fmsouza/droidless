use std::path::Path;

use droidless_testkit::{jpeg, png, sha256_hex};

use super::*;
use crate::ImageFormat;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn put(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn names(files: &[ImageFile]) -> Vec<String> {
    files
        .iter()
        .map(|file| {
            file.path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn load_is_none_when_there_is_no_play_dir() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let play = load(&dir.path().join("play")).unwrap();
    // Assert
    assert!(play.is_none());
}

#[test]
fn load_reads_texts_and_screenshots_in_name_order_when_a_locale_has_them() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let first = png(1080, 1920, false, 1);
    let second = jpeg(1080, 1920, 2);
    put(
        &root,
        "listings/en-US/title.txt",
        "\u{FEFF}Hello\r\n".as_bytes(),
    );
    put(&root, "listings/en-US/video_url.txt", b"");
    put(
        &root,
        "listings/en-US/screenshots/phoneScreenshots/02-b.jpg",
        &second,
    );
    put(
        &root,
        "listings/en-US/screenshots/phoneScreenshots/01-a.png",
        &first,
    );
    put(&root, "listings/en-US/icon.png", &png(512, 512, true, 3));
    put(&root, "release-notes/en-US.txt", b"Fixes\r\n");
    put(&root, "app.yml", b"package: com.example.app\n");
    put(&root, "data-safety.csv", b"a,b\n");
    put(&root, "data-safety.lock", format!("{A}\n").as_bytes());
    put(&root, "media.lock", format!("{A} {B}\n").as_bytes());
    put(&root, "other/x.yml", b"not read: [");
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    let locale = play.listings.get("en-US").unwrap();
    assert_eq!(locale.locale, "en-US");
    assert_eq!(
        locale.texts[&TextField::Title].text.as_deref(),
        Some("Hello")
    );
    assert_eq!(locale.texts[&TextField::VideoUrl].text.as_deref(), Some(""));
    let shots = &locale.images[&ImageKind::PhoneScreenshots];
    assert_eq!(names(shots), ["01-a.png", "02-b.jpg"]);
    let shot = shots.first().unwrap();
    assert_eq!(
        shot.path,
        root.join("listings/en-US/screenshots/phoneScreenshots/01-a.png")
    );
    assert_eq!(shot.size, first.len() as u64);
    assert_eq!(shot.sha256, sha256_hex(&first));
    assert_eq!(shot.info.unwrap().format, ImageFormat::Png);
    assert_eq!(names(&locale.images[&ImageKind::Icon]), ["icon.png"]);
    assert_eq!(play.release_notes["en-US"].text.as_deref(), Some("Fixes"));
    assert_eq!(
        play.app.unwrap().package.as_deref(),
        Some("com.example.app")
    );
    let safety = play.data_safety.unwrap();
    assert_eq!(safety.bytes, b"a,b\n");
    assert_eq!(safety.sha256, sha256_hex(b"a,b\n"));
    assert_eq!(play.data_safety_lock.as_deref(), Some(A));
    assert_eq!(play.media_lock.play_hash(A), B);
    assert!(play.unread.is_empty());
    assert_eq!(play.root, root);
}

#[test]
fn load_records_unread_entries_when_a_locale_holds_unknown_files() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "listings/en-US/title.txt", b"T\n");
    put(&root, "listings/en-US/notes.md", b"x");
    put(&root, "listings/en-US/.DS_Store", b"x");
    put(
        &root,
        "listings/en-US/screenshots/phone/01-a.png",
        &png(400, 400, false, 1),
    );
    put(
        &root,
        "listings/en-US/screenshots/phone/02-b.png",
        &png(400, 400, false, 2),
    );
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    let found: Vec<_> = play
        .unread
        .iter()
        .map(|u| (u.path.clone(), u.why))
        .collect();
    assert_eq!(
        found,
        vec![
            (root.join("listings/en-US/notes.md"), UnreadWhy::File),
            (
                root.join("listings/en-US/screenshots/phone"),
                UnreadWhy::ImageType
            ),
        ]
    );
    assert_eq!(play.listings["en-US"].texts.len(), 1);
}

#[test]
fn load_keeps_a_text_without_its_value_when_the_file_is_not_utf8() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "listings/en-US/title.txt", &[0xff, 0xfe, b'a']);
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    let file = &play.listings["en-US"].texts[&TextField::Title];
    assert_eq!(file.text, None);
    assert_eq!(file.path, root.join("listings/en-US/title.txt"));
}

#[test]
fn load_keeps_an_image_without_its_info_when_the_file_is_not_a_png_or_jpeg() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "listings/en-US/icon.png", b"GIF89a....");
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    let icon = &play.listings["en-US"].images[&ImageKind::Icon];
    assert_eq!(icon.len(), 1);
    assert_eq!(icon.first().unwrap().info, None);
    assert_eq!(icon.first().unwrap().size, 10);
}

#[test]
fn load_is_a_config_error_when_a_directory_stands_where_a_file_is_expected() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "listings/en-US/title.txt/inner.txt", b"x");
    // Act
    let error = load(&root).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] {} is a directory — make it a file",
            root.join("listings")
                .join("en-US")
                .join("title.txt")
                .display()
        )
    );
}

#[test]
fn load_is_a_config_error_naming_the_file_when_a_lock_or_app_file_is_bad() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "media.lock", b"junk\n");
    // Act
    let error = load(&root).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/media.lock line 1 ")
    );
}

#[cfg(unix)]
#[test]
fn load_is_a_config_error_naming_the_link_when_play_holds_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "listings/en-US/title.txt", b"T\n");
    let link = root.join("listings/en-US/short_description.txt");
    std::os::unix::fs::symlink(root.join("listings/en-US/title.txt"), &link).unwrap();
    // Act
    let error = load(&root).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains(&link.display().to_string()));
}

#[test]
fn load_keeps_the_content_rating_bytes_and_hash_when_the_file_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let bytes = b"questionnaire: \"10.0\"\nanswers:\n  1: [2]\n";
    put(&root, "content-rating.yml", bytes);
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    let rating = play.content_rating.unwrap();
    assert_eq!(rating.path, root.join("content-rating.yml"));
    assert_eq!(rating.bytes, bytes);
    assert_eq!(rating.sha256, sha256_hex(bytes));
    assert!(play.unread.is_empty());
}

#[test]
fn load_has_no_content_rating_when_the_file_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    put(&root, "app.yml", b"package: com.example.app\n");
    // Act
    let play = load(&root).unwrap().unwrap();
    // Assert
    assert!(play.content_rating.is_none());
}
