use std::collections::BTreeMap;

use droidless_manifest::{ImageKind, Parts};
use droidless_play::types::{AppDetails, Image, Listing};
use droidless_testkit::{png, sha256_hex};

use super::*;
use crate::fixture_test::{PACKAGE, tree};

const ADDRESS: &str = "https://lh3.googleusercontent.com/abc";

fn parts(only: &[&str]) -> Parts {
    let names: Vec<String> = only.iter().map(|name| (*name).to_string()).collect();
    Parts::only(&names).unwrap()
}

fn image(sha256: Option<&str>, url: &str) -> Image {
    Image {
        sha256: sha256.map(str::to_string),
        url: Some(url.to_string()),
        ..Image::default()
    }
}

fn remote(title: &str, images: Vec<((String, ImageKind), Vec<Image>)>) -> Remote {
    let listing = Listing {
        language: Some("en-US".to_string()),
        title: Some(title.to_string()),
        ..Listing::default()
    };
    Remote {
        details: AppDetails {
            default_language: Some("en-US".to_string()),
            contact_email: Some("hi@example.com".to_string()),
            ..AppDetails::default()
        },
        listings: BTreeMap::from([("en-US".to_string(), listing)]),
        images: images.into_iter().collect(),
    }
}

fn phone(images: Vec<Image>) -> ((String, ImageKind), Vec<Image>) {
    (("en-US".to_string(), ImageKind::PhoneScreenshots), images)
}

fn paths(plan: &PullPlan) -> Vec<(&str, Action)> {
    plan.items
        .iter()
        .map(|item| (item.path.as_str(), item.action))
        .collect()
}

#[test]
fn pull_plan_creates_every_file_when_there_is_no_play_dir() {
    // Arrange
    let remote = remote(
        "Title",
        vec![
            phone(vec![image(Some("aa"), ADDRESS)]),
            (
                ("en-US".to_string(), ImageKind::Icon),
                vec![image(Some("bb"), ADDRESS)],
            ),
        ],
    );
    // Act
    let plan = pull_plan(PACKAGE, None, &remote, &Parts::all()).unwrap();
    // Assert
    assert_eq!(
        paths(&plan),
        vec![
            ("play/app.yml", Action::Create),
            ("play/listings/en-US/icon", Action::Create),
            (
                "play/listings/en-US/screenshots/phoneScreenshots",
                Action::Create
            ),
            ("play/listings/en-US/title.txt", Action::Create),
        ]
    );
    assert!(plan.lost().is_empty());
    assert!(plan.warnings.is_empty());
}

#[test]
fn pull_plan_leaves_a_group_alone_when_play_gives_no_sha256() {
    // Arrange
    let shot = png(320, 640, false, 1);
    let (_dir, old) = tree(&[(
        "listings/en-US/screenshots/phoneScreenshots/01-home.png",
        &shot,
    )]);
    let remote = remote("Title", vec![phone(vec![image(None, ADDRESS)])]);
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["media"])).unwrap();
    // Assert
    assert!(plan.items.is_empty());
    assert_eq!(plan.not_checked.len(), 1);
    assert_eq!(plan.not_checked[0].part, "media");
    assert_eq!(
        plan.not_checked[0].reason,
        "Play gave no SHA-256 for listings/en-US/screenshots/phoneScreenshots"
    );
    assert_eq!(plan.target.images.len(), 1);
    assert!(matches!(
        &plan.target.images[0].source,
        ImageSource::Carry { name, .. } if name == "01-home.png"
    ));
}

#[test]
fn pull_plan_carries_a_text_file_whose_value_matches_when_only_its_newline_differs() {
    // Arrange
    let (_dir, old) = tree(&[("listings/en-US/title.txt", b"\xef\xbb\xbfTitle\r\n\r\n")]);
    let remote = remote("Title\n", Vec::new());
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["text"])).unwrap();
    // Assert
    assert!(plan.items.is_empty());
    assert_eq!(plan.target.texts.len(), 1);
    assert!(matches!(plan.target.texts[0].content, Content::Carry(_)));
}

#[test]
fn pull_plan_lists_a_changed_local_text_as_lost_when_play_holds_another_value() {
    // Arrange
    let (_dir, old) = tree(&[("listings/en-US/title.txt", b"Mine\n")]);
    let remote = remote("Theirs", Vec::new());
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["text"])).unwrap();
    // Assert
    let lost = plan.lost();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].path, "play/listings/en-US/title.txt");
    assert_eq!(
        plan.target.texts[0].content,
        Content::Bytes(b"Theirs\n".to_vec())
    );
}

#[test]
fn pull_plan_carries_an_image_through_the_media_lock_when_play_re_encoded_it() {
    // Arrange
    let shot = png(320, 640, false, 1);
    let local = sha256_hex(&shot);
    let play = "c".repeat(64);
    let lock = format!("{local} {play}\n");
    let (_dir, old) = tree(&[
        (
            "listings/en-US/screenshots/phoneScreenshots/01-home.png",
            &shot,
        ),
        ("media.lock", lock.as_bytes()),
    ]);
    let remote = remote("Title", vec![phone(vec![image(Some(&play), ADDRESS)])]);
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["media"])).unwrap();
    // Assert
    assert!(plan.items.is_empty());
    assert_eq!(plan.target.images[0].sha256, play);
    assert!(!plan.target.media_lock.is_empty());
}

#[test]
fn pull_plan_renames_screenshots_by_position_when_play_reordered_them() {
    // Arrange
    let home = png(320, 640, false, 1);
    let menu = png(320, 640, false, 2);
    let (home_sha, menu_sha) = (sha256_hex(&home), sha256_hex(&menu));
    let (_dir, old) = tree(&[
        (
            "listings/en-US/screenshots/phoneScreenshots/01-home.png",
            &home,
        ),
        (
            "listings/en-US/screenshots/phoneScreenshots/02-menu.png",
            &menu,
        ),
    ]);
    let remote = remote(
        "Title",
        vec![phone(vec![
            image(Some(&menu_sha), ADDRESS),
            image(Some(&home_sha), ADDRESS),
        ])],
    );
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["media"])).unwrap();
    // Assert
    let names: Vec<&str> = plan
        .target
        .images
        .iter()
        .map(|image| match &image.source {
            ImageSource::Carry { name, .. } => name.as_str(),
            ImageSource::Download(_) => "download",
        })
        .collect();
    assert_eq!(names, vec!["01-menu.png", "02-home.png"]);
    assert_eq!(
        paths(&plan),
        vec![(
            "play/listings/en-US/screenshots/phoneScreenshots",
            Action::Update
        )]
    );
}

#[test]
fn pull_plan_touches_only_the_asked_parts_when_only_is_given() {
    // Arrange
    let shot = png(320, 640, false, 1);
    let (_dir, old) = tree(&[
        ("listings/en-US/title.txt", b"Old\n"),
        (
            "listings/en-US/screenshots/phoneScreenshots/01-home.png",
            &shot,
        ),
    ]);
    let remote = remote("New", vec![phone(Vec::new())]);
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["text"])).unwrap();
    // Assert
    assert_eq!(
        paths(&plan),
        vec![("play/listings/en-US/title.txt", Action::Update)]
    );
    assert_eq!(plan.target.images.len(), 1);
    assert!(plan.target.app.is_none());
}

#[test]
fn pull_plan_keeps_app_yml_web_keys_when_the_contact_changed() {
    // Arrange
    let (_dir, old) = tree(&[(
        "app.yml",
        b"package: com.example.app\ndefaultLanguage: en-US\ncategory: TOOLS\ncontact:\n  email: old@example.com\n",
    )]);
    let remote = remote("Title", Vec::new());
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["details"])).unwrap();
    // Assert
    assert_eq!(paths(&plan), vec![("play/app.yml", Action::Update)]);
    let Some(Content::Bytes(bytes)) = &plan.target.app else {
        panic!("app.yml was not rewritten");
    };
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("category: TOOLS"), "{text}");
    assert!(text.contains("hi@example.com"), "{text}");
    assert!(!text.contains("old@example.com"), "{text}");
}

#[test]
fn pull_plan_warns_and_downloads_nothing_when_an_address_is_not_googleusercontent() {
    // Arrange
    let remote = remote(
        "Title",
        vec![phone(vec![
            image(Some("aa"), "https://example.com/a"),
            image(Some("bb"), ADDRESS),
        ])],
    );
    // Act
    let plan = pull_plan(PACKAGE, None, &remote, &parts(&["media"])).unwrap();
    // Assert
    assert_eq!(
        plan.warnings,
        vec![
            "Play's address for an image of listings/en-US/screenshots/phoneScreenshots is not one droidless fetches; it was not pulled"
        ]
    );
    assert_eq!(plan.target.images.len(), 1);
    assert_eq!(plan.target.images[0].position, 2);
    assert_eq!(plan.items.len(), 1);
}

#[test]
fn pull_plan_lists_parts_as_not_checked_when_the_api_cannot_read_them() {
    // Arrange
    let (_dir, old) = tree(&[("app.yml", b"package: com.example.app\ncategory: TOOLS\n")]);
    let remote = remote("Title", Vec::new());
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &Parts::all()).unwrap();
    // Assert
    let named: Vec<&str> = plan
        .not_checked
        .iter()
        .map(|note| note.part.as_str())
        .collect();
    assert_eq!(named, vec!["data-safety", "settings"]);
    assert_eq!(
        plan.not_checked[0].reason,
        "the Play API cannot read the data safety form"
    );
    assert_eq!(
        plan.not_checked[0].console,
        "Play Console \u{203a} Policy and programs \u{203a} App content \u{203a} Data safety"
    );
}

#[test]
fn pull_plan_leaves_package_out_of_an_old_app_yml_when_it_had_none() {
    // Arrange
    let (_dir, old) = tree(&[(
        "app.yml",
        b"defaultLanguage: en-US\ncontact:\n  email: hi@example.com\n",
    )]);
    let remote = remote("Title", Vec::new());
    // Act
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["details"])).unwrap();
    // Assert
    assert!(plan.items.is_empty());
    assert!(matches!(plan.target.app, Some(Content::Carry(_))));
}

#[test]
fn pull_plan_marks_a_group_update_when_every_image_was_skipped_and_none_was_local() {
    // Arrange
    let remote = remote(
        "Title",
        vec![phone(vec![image(Some("aa"), "https://example.com/a")])],
    );
    // Act
    let plan = pull_plan(PACKAGE, None, &remote, &parts(&["media"])).unwrap();
    // Assert
    assert_eq!(plan.warnings.len(), 1);
    assert!(plan.target.images.is_empty());
    assert_eq!(
        paths(&plan),
        vec![(
            "play/listings/en-US/screenshots/phoneScreenshots",
            Action::Update
        )]
    );
}
