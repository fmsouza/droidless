use std::collections::BTreeMap;

use droidless_manifest::{ImageKind, Part, Parts, WebPart};
use droidless_play::generated::edits::images::ImageType;
use droidless_play::types::{AppDetails, Image, Listing};
use droidless_testkit::{png, sha256_hex};
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, tree};

fn options(only: &[&str], prune: bool) -> PlanOptions {
    let names: Vec<String> = only.iter().map(|name| (*name).to_string()).collect();
    PlanOptions {
        parts: Parts::only(&names).unwrap(),
        prune,
    }
}

fn listing(language: &str, title: &str) -> Listing {
    Listing {
        language: Some(language.to_string()),
        title: Some(title.to_string()),
        ..Listing::default()
    }
}

fn remote(default_language: &str, listings: Vec<Listing>) -> Remote {
    Remote {
        details: AppDetails {
            default_language: Some(default_language.to_string()),
            ..AppDetails::default()
        },
        listings: listings
            .into_iter()
            .map(|listing| (listing.language.clone().unwrap(), listing))
            .collect::<BTreeMap<_, _>>(),
        images: BTreeMap::new(),
        ..Remote::default()
    }
}

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_string(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

#[test]
fn plan_is_empty_when_texts_and_details_match_after_normalisation() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/en-US/title.txt", b"Title\r\n"),
        ("app.yml", b"defaultLanguage: en-US\n"),
    ]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&[], false), None).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert!(plan.steps.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_puts_only_the_changed_field_keeping_what_it_read_when_a_description_differs() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/en-US/title.txt", b"Title\n"),
        ("listings/en-US/full_description.txt", b"New text\n"),
    ]);
    let mut on_play = listing("en-US", "Title");
    on_play.full_description = Some("Old text".to_string());
    on_play.video = Some("https://youtu.be/x".to_string());
    on_play
        .unknown_fields
        .insert("newThing".to_string(), json!(1));
    let remote = remote("en-US", vec![on_play]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false), None).unwrap();
    // Assert
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Update,
            part: Part::Text,
            subject: "listings/en-US".to_string(),
            fields: vec![field("fullDescription", Some("Old text"), Some("New text"))],
        }]
    );
    let [Step::PutListing { locale, body }] = plan.steps.as_slice() else {
        panic!("expected one PutListing, got {:?}", plan.steps);
    };
    assert_eq!(locale, "en-US");
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({
            "language": "en-US",
            "title": "Title",
            "fullDescription": "New text",
            "video": "https://youtu.be/x",
            "newThing": 1,
        })
    );
}

#[test]
fn plan_creates_a_listing_when_the_locale_is_new_on_play() {
    // Arrange
    let (_dir, local) = tree(&[("listings/de-DE/title.txt", b"Heading\n")]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false), None).unwrap();
    // Assert
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, Action::Create);
    assert_eq!(plan.changes[0].subject, "listings/de-DE");
    assert_eq!(
        plan.changes[0].fields,
        [field("title", None, Some("Heading"))]
    );
    let [Step::PutListing { body, .. }] = plan.steps.as_slice() else {
        panic!("expected one PutListing, got {:?}", plan.steps);
    };
    assert_eq!(body.language.as_deref(), Some("de-DE"));
    assert_eq!(body.title.as_deref(), Some("Heading"));
}

#[test]
fn plan_leaves_a_field_alone_when_its_file_is_absent() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/short_description.txt", b"Short\n")]);
    let mut on_play = listing("en-US", "Title");
    on_play.short_description = Some("Short".to_string());
    let remote = remote("en-US", vec![on_play]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false), None).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_reports_a_remote_only_locale_and_deletes_nothing_when_prune_is_off() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"New\n")]);
    let remote = remote(
        "en-US",
        vec![listing("en-US", "Old"), listing("fr-FR", "Titre")],
    );
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false), None).unwrap();
    // Assert
    assert_eq!(
        plan.remote_only,
        [RemoteOnly {
            part: Part::Text,
            subject: "listings/fr-FR".to_string()
        }]
    );
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, Action::Update);
    assert_eq!(plan.deletions(), 0);
}

#[test]
fn plan_deletes_a_remote_only_locale_when_prune_is_on() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"Title\n")]);
    let remote = remote(
        "en-US",
        vec![listing("en-US", "Title"), listing("fr-FR", "Titre")],
    );
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], true), None).unwrap();
    // Assert
    assert!(plan.remote_only.is_empty());
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Delete,
            part: Part::Text,
            subject: "listings/fr-FR".to_string(),
            fields: Vec::new(),
        }]
    );
    assert!(matches!(
        plan.steps.as_slice(),
        [Step::DeleteListing { locale }] if locale == "fr-FR"
    ));
}

#[test]
fn plan_is_a_listing_error_when_prune_would_delete_the_default_language() {
    // Arrange
    let (_dir, local) = tree(&[("listings/de-DE/title.txt", b"Heading\n")]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let error = plan(PACKAGE, &local, &remote, &options(&["text"], true), None).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[listing] --prune would delete the listing of en-US, the app's default language — change defaultLanguage in play/app.yml to another language (push sends it first unless --only leaves details out), or keep play/listings/en-US"
    );
}

#[test]
fn plan_deletes_the_old_default_language_when_app_yml_moves_the_default_and_prune_is_on() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/de-DE/title.txt", b"Heading\n"),
        ("app.yml", b"defaultLanguage: de-DE\n"),
    ]);
    let remote = remote(
        "en-US",
        vec![listing("de-DE", "Heading"), listing("en-US", "Title")],
    );
    // Act
    let moved = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["text", "details"], true),
        None,
    )
    .unwrap();
    let text_only = plan(PACKAGE, &local, &remote, &options(&["text"], true), None);
    // Assert
    let subjects: Vec<_> = moved
        .changes
        .iter()
        .map(|change| (change.action, change.subject.as_str()))
        .collect();
    assert_eq!(
        subjects,
        [
            (Action::Update, "app.yml"),
            (Action::Delete, "listings/en-US")
        ]
    );
    assert_eq!(text_only.unwrap_err().exit_code(), 20);
}

#[test]
fn plan_patches_only_the_changed_contact_detail_when_app_yml_differs() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"defaultLanguage: en-US\ncontact:\n  email: new@b.example\n  website: https://b.example\n",
    )]);
    let mut remote = remote("en-US", Vec::new());
    remote.details.contact_email = Some("old@b.example".to_string());
    remote.details.contact_website = Some("https://b.example".to_string());
    // Act
    let plan = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["details"], false),
        None,
    )
    .unwrap();
    // Assert
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Update,
            part: Part::Details,
            subject: "app.yml".to_string(),
            fields: vec![field(
                "contactEmail",
                Some("old@b.example"),
                Some("new@b.example")
            )],
        }]
    );
    let [Step::PatchDetails { body }] = plan.steps.as_slice() else {
        panic!("expected one PatchDetails, got {:?}", plan.steps);
    };
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({"contactEmail": "new@b.example"})
    );
}

#[test]
fn plan_lists_web_parts_as_not_checked_when_app_yml_holds_them() {
    // Arrange
    let (_dir, local) = tree(&[("app.yml", b"category: TOOLS\nmanagedPublishing: true\n")]);
    let remote = remote("en-US", Vec::new());
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&[], false), None).unwrap();
    // Assert
    assert_eq!(
        plan.not_checked,
        [
            NotChecked {
                part: "settings".to_string(),
                reason: "needs a Play Console session (droidless auth login)".to_string(),
                console: WebPart::Settings.console().to_string(),
            },
            NotChecked {
                part: "settings".to_string(),
                reason: "droidless does not manage managedPublishing yet (M6b)".to_string(),
                console: WebPart::Settings.console().to_string(),
            }
        ]
    );
    assert_eq!(
        plan.notes,
        ["left out without a Play Console session: settings — droidless auth login"]
    );
    assert!(plan.is_empty());
}

const PHONE: &str = "listings/en-US/screenshots/phoneScreenshots";

fn shot(seed: u8) -> Vec<u8> {
    png(1080, 1920, false, seed)
}

fn hash(seed: u8) -> String {
    sha256_hex(&shot(seed))
}

fn phone_files(seeds: &[u8]) -> Vec<(String, Vec<u8>)> {
    seeds
        .iter()
        .enumerate()
        .map(|(index, seed)| (format!("{PHONE}/{:02}-s.png", index + 1), shot(*seed)))
        .collect()
}

fn local_with(files: &[(String, Vec<u8>)]) -> (tempfile::TempDir, droidless_manifest::PlayDir) {
    let borrowed: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    tree(&borrowed)
}

fn images_of(hashes: &[String]) -> Vec<Image> {
    hashes
        .iter()
        .enumerate()
        .map(|(index, hash)| Image {
            id: Some(format!("id{index}")),
            sha256: Some(hash.clone()),
            ..Image::default()
        })
        .collect()
}

fn with_phone(remote: &mut Remote, locale: &str, hashes: &[String]) {
    remote.images.insert(
        (locale.to_string(), ImageKind::PhoneScreenshots),
        images_of(hashes),
    );
}

fn media_only(prune: bool) -> PlanOptions {
    options(&["media"], prune)
}

#[test]
fn image_kinds_equal_the_image_types_when_read_from_the_pin() {
    // Arrange
    let kinds: Vec<&str> = ImageKind::ALL.iter().map(|kind| kind.wire()).collect();
    // Act
    let pinned: Vec<&str> = ImageType::VALUES
        .iter()
        .copied()
        .filter(|name| *name != "appImageTypeUnspecified")
        .collect();
    // Assert
    assert_eq!(kinds, pinned);
}

#[test]
fn plan_sends_no_media_when_every_hash_matches() {
    // Arrange
    let (_dir, local) = local_with(&phone_files(&[1, 2]));
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    with_phone(&mut remote, "en-US", &[hash(1), hash(2)]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(true), None).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert!(plan.steps.is_empty());
    assert!(plan.remote_only.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_maps_a_local_hash_through_the_media_lock_when_play_re_encoded() {
    // Arrange
    let mut files = phone_files(&[1]);
    files.push((
        "media.lock".to_string(),
        format!("{} {}\n", hash(1), "a".repeat(64)).into_bytes(),
    ));
    let (_dir, local) = local_with(&files);
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    with_phone(&mut remote, "en-US", &["a".repeat(64)]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(false), None).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert!(plan.steps.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_names_only_the_changed_positions_but_replaces_the_group_when_two_screenshots_changed() {
    // Arrange
    let (_dir, local) = local_with(&phone_files(&[1, 12, 13, 4]));
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    with_phone(&mut remote, "en-US", &[hash(1), hash(2), hash(3), hash(4)]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(false), None).unwrap();
    // Assert
    let [change] = plan.changes.as_slice() else {
        panic!("expected one change, got {:?}", plan.changes);
    };
    assert_eq!(change.action, Action::Update);
    assert_eq!(change.part, Part::Media);
    assert_eq!(change.subject, PHONE);
    assert_eq!(
        change.fields,
        [
            field(
                "2",
                Some(&format!("sha256:{}", hash(2))),
                Some("play/listings/en-US/screenshots/phoneScreenshots/02-s.png")
            ),
            field(
                "3",
                Some(&format!("sha256:{}", hash(3))),
                Some("play/listings/en-US/screenshots/phoneScreenshots/03-s.png")
            ),
        ]
    );
    let [
        Step::ReplaceImages {
            locale,
            kind,
            files,
            clear,
        },
    ] = plan.steps.as_slice()
    else {
        panic!("expected one ReplaceImages, got {:?}", plan.steps);
    };
    assert_eq!(locale, "en-US");
    assert_eq!(*kind, ImageKind::PhoneScreenshots);
    assert_eq!(files.len(), 4);
    assert!(files[0].path.ends_with("01-s.png"));
    assert!(files[3].path.ends_with("04-s.png"));
    assert!(*clear);
    assert_eq!(plan.deletions(), 0);
}

#[test]
fn plan_creates_a_group_when_play_has_none_of_that_type() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/icon.png", &png(512, 512, true, 1))]);
    let remote = remote("en-US", vec![listing("en-US", "T")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(false), None).unwrap();
    // Assert
    let [change] = plan.changes.as_slice() else {
        panic!("expected one change, got {:?}", plan.changes);
    };
    assert_eq!(change.action, Action::Create);
    assert_eq!(change.subject, "listings/en-US/icon");
    assert_eq!(
        change.fields,
        [field("1", None, Some("play/listings/en-US/icon.png"))]
    );
    let [
        Step::ReplaceImages {
            kind, files, clear, ..
        },
    ] = plan.steps.as_slice()
    else {
        panic!("expected one ReplaceImages, got {:?}", plan.steps);
    };
    assert_eq!(*kind, ImageKind::Icon);
    assert_eq!(files.len(), 1);
    assert!(!*clear);
}

#[test]
fn plan_deletes_a_remote_only_image_type_only_when_prune_is_on() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"T\n")]);
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    with_phone(&mut remote, "en-US", &[hash(1), hash(2)]);
    remote.images.insert(
        ("fr-FR".to_string(), ImageKind::PhoneScreenshots),
        images_of(&[hash(3)]),
    );
    // Act
    let kept = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["text", "media"], false),
        None,
    )
    .unwrap();
    let pruned = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["text", "media"], true),
        None,
    )
    .unwrap();
    // Assert
    assert!(kept.changes.is_empty());
    assert!(kept.steps.is_empty());
    assert_eq!(
        kept.remote_only,
        [RemoteOnly {
            part: Part::Media,
            subject: PHONE.to_string()
        }]
    );
    let [change] = pruned.changes.as_slice() else {
        panic!("expected one change, got {:?}", pruned.changes);
    };
    assert_eq!(change.action, Action::Delete);
    assert_eq!(change.subject, PHONE);
    assert_eq!(change.fields.len(), 2);
    assert_eq!(pruned.deletions(), 2);
    assert!(matches!(
        pruned.steps.as_slice(),
        [Step::DeleteImages { locale, kind: ImageKind::PhoneScreenshots }] if locale == "en-US"
    ));
    assert!(pruned.remote_only.is_empty());
}

#[test]
fn plan_counts_a_dropped_screenshot_as_a_deletion_when_the_local_group_is_shorter() {
    // Arrange
    let (_dir, local) = local_with(&phone_files(&[1, 2]));
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    with_phone(&mut remote, "en-US", &[hash(1), hash(2), hash(3), hash(4)]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(false), None).unwrap();
    // Assert
    let [change] = plan.changes.as_slice() else {
        panic!("expected one change, got {:?}", plan.changes);
    };
    assert_eq!(change.action, Action::Update);
    assert_eq!(
        change.fields,
        [
            field("3", Some(&format!("sha256:{}", hash(3))), None),
            field("4", Some(&format!("sha256:{}", hash(4))), None),
        ]
    );
    assert_eq!(plan.deletions(), 2);
    assert!(matches!(
        plan.steps.as_slice(),
        [Step::ReplaceImages { clear: true, files, .. }] if files.len() == 2
    ));
}

#[test]
fn plan_leaves_a_group_alone_and_says_why_when_play_gives_no_sha256() {
    // Arrange
    let (_dir, local) = local_with(&phone_files(&[1, 2]));
    let mut remote = remote("en-US", vec![listing("en-US", "T")]);
    remote.images.insert(
        ("en-US".to_string(), ImageKind::PhoneScreenshots),
        vec![
            Image {
                sha256: Some(hash(1)),
                ..Image::default()
            },
            Image::default(),
        ],
    );
    // Act
    let plan = plan(PACKAGE, &local, &remote, &media_only(true), None).unwrap();
    // Assert
    assert!(plan.changes.is_empty());
    assert!(plan.steps.is_empty());
    assert_eq!(
        plan.not_checked,
        [NotChecked {
            part: "media".to_string(),
            reason: format!("Play gave no SHA-256 for {PHONE}"),
            console: "Play Console \u{203a} Grow users \u{203a} Store presence \u{203a} Main store listing"
                .to_string(),
        }]
    );
}

fn csv_tree(lock: Option<&str>) -> (tempfile::TempDir, droidless_manifest::PlayDir) {
    let mut files: Vec<(&str, &[u8])> = vec![("data-safety.csv", b"a,b\n1,2\n")];
    if let Some(lock) = lock {
        files.push(("data-safety.lock", lock.as_bytes()));
    }
    tree(&files)
}

#[test]
fn plan_sends_data_safety_when_the_csv_differs_from_its_lock() {
    // Arrange
    let old = "b".repeat(64);
    let (_dir, local) = csv_tree(Some(&format!("{old}\n")));
    let remote = remote("en-US", Vec::new());
    // Act
    let plan = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["data-safety"], false),
        None,
    )
    .unwrap();
    // Assert
    let new = sha256_hex(b"a,b\n1,2\n");
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Update,
            part: Part::DataSafety,
            subject: "data-safety.csv".to_string(),
            fields: vec![field(
                "sha256",
                Some(&format!("sha256:{old}")),
                Some(&format!("sha256:{new}"))
            )],
        }]
    );
    assert!(matches!(plan.steps.as_slice(), [Step::SendDataSafety]));
}

#[test]
fn plan_sends_no_data_safety_when_the_csv_matches_its_lock() {
    // Arrange
    let (_dir, local) = csv_tree(Some(&format!("{}\n", sha256_hex(b"a,b\n1,2\n"))));
    let remote = remote("en-US", Vec::new());
    // Act
    let plan = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["data-safety"], false),
        None,
    )
    .unwrap();
    // Assert
    assert!(plan.is_empty());
    assert!(plan.steps.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_creates_data_safety_when_there_is_no_lock() {
    // Arrange
    let (_dir, local) = csv_tree(None);
    let remote = remote("en-US", Vec::new());
    // Act
    let plan = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["data-safety"], false),
        None,
    )
    .unwrap();
    // Assert
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, Action::Create);
    assert_eq!(plan.changes[0].fields[0].from, None);
    assert!(matches!(plan.steps.as_slice(), [Step::SendDataSafety]));
}

#[test]
fn plan_orders_media_after_text_and_data_safety_last_when_all_parts_change() {
    // Arrange
    let mut files = phone_files(&[1]);
    files.push(("listings/en-US/title.txt".to_string(), b"New\n".to_vec()));
    files.push(("data-safety.csv".to_string(), b"a\n".to_vec()));
    let (_dir, local) = local_with(&files);
    let remote = remote("en-US", vec![listing("en-US", "Old")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&[], false), None).unwrap();
    // Assert
    let parts: Vec<Part> = plan.changes.iter().map(|change| change.part).collect();
    assert_eq!(parts, [Part::Text, Part::Media, Part::DataSafety]);
    assert!(matches!(
        plan.steps.as_slice(),
        [
            Step::PutListing { .. },
            Step::ReplaceImages { .. },
            Step::SendDataSafety
        ]
    ));
}
