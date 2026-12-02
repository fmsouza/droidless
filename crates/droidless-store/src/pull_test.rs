use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_http::Response;
use droidless_http::testing::ScriptedTransport;
use droidless_manifest::{ImageKind, MediaLock, Parts, load};
use droidless_play::Play;
use droidless_play::types::{AppDetails, Image, Listing};
use droidless_testkit::{SequenceRandom, png, sha256_hex};
use serde_json::{Value, json};

use super::*;
use crate::fixture_test::{PACKAGE, held_offer, held_pro, play_over, script_remote, tree};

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
        ..Remote::default()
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

const HOST_ADDRESS: &str = "https://play-lh.googleusercontent.com/abc";

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    (dir, root)
}

fn put(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn get(root: &Path, name: &str) -> Vec<u8> {
    std::fs::read(root.join(name)).unwrap()
}

fn beside(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The eight image lists of one locale; `phone` and `icon` hold the given images.
fn image_lists(phone: &[Value], icon: &[Value]) -> Vec<Value> {
    let mut lists = vec![json!({"images": phone})];
    lists.extend((0..4).map(|_| json!({})));
    lists.push(json!({"images": icon}));
    lists.extend((0..2).map(|_| json!({})));
    lists
}

fn script(transport: &ScriptedTransport, title: &str, images: &[Value]) {
    script_remote(
        transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US", "title": title}]}),
        images,
    );
}

fn served(transport: &ScriptedTransport, status: u16, body: Vec<u8>) {
    transport.then(Response {
        status,
        headers: Vec::new(),
        body,
    });
}

fn options(only: &[&str], dry_run: bool) -> PullOptions {
    PullOptions {
        parts: if only.is_empty() {
            Parts::all()
        } else {
            parts(only)
        },
        dry_run,
        workers: 1,
    }
}

fn pulled(
    play: &Play,
    root: &Path,
    options: &PullOptions,
    approve: &mut dyn FnMut(&[&PullItem]) -> Result<bool>,
) -> Result<Pulled> {
    pull(
        play,
        PACKAGE,
        root,
        options,
        approve,
        &SequenceRandom::new(),
    )
}

fn yes(_lost: &[&PullItem]) -> Result<bool> {
    Ok(true)
}

fn icon_on_play(bytes: &[u8], address: &str) -> Value {
    json!({"id": "i", "sha256": sha256_hex(bytes), "url": address})
}

#[test]
fn pull_writes_the_tree_when_there_is_no_play_dir() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let icon = png(512, 512, false, 1);
    script(
        &transport,
        "Title",
        &image_lists(&[], &[icon_on_play(&icon, HOST_ADDRESS)]),
    );
    served(&transport, 200, icon.clone());
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"Title\n");
    assert_eq!(get(&root, "listings/en-US/icon.png"), icon);
    assert!(root.join("app.yml").is_file());
    assert_eq!(beside(&root), vec!["play"]);
}

#[test]
fn pull_keeps_unknown_files_when_it_replaces_play() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "README.md", b"read me");
    put(&root, "notes/a.yml", b"sku: a\n");
    put(&root, "data-safety.csv", b"\xef\xbb\xbfa,b\r\n");
    put(&root, "listings/en-US/notes.md", b"notes");
    put(&root, "listings/en-US/title.txt", b"Old\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(get(&root, "README.md"), b"read me");
    assert_eq!(get(&root, "notes/a.yml"), b"sku: a\n");
    assert_eq!(get(&root, "data-safety.csv"), b"\xef\xbb\xbfa,b\r\n");
    assert_eq!(get(&root, "listings/en-US/notes.md"), b"notes");
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"New\n");
}

#[test]
fn pull_keeps_media_and_app_yml_byte_for_byte_when_only_text_is_asked() {
    // Arrange
    let (_dir, root) = scratch();
    let icon = png(512, 512, false, 1);
    let mut lock = MediaLock::default();
    lock.insert(sha256_hex(&icon), "d".repeat(64));
    put(&root, "listings/en-US/title.txt", b"Old\n");
    put(&root, "listings/en-US/icon.png", &icon);
    put(&root, "media.lock", lock.render().as_bytes());
    put(&root, "app.yml", b"# mine\ndefaultLanguage: fr-FR\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &[]);
    // Act
    let result = pulled(&play, &root, &options(&["text"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"New\n");
    assert_eq!(get(&root, "listings/en-US/icon.png"), icon);
    assert_eq!(get(&root, "media.lock"), lock.render().as_bytes());
    assert_eq!(get(&root, "app.yml"), b"# mine\ndefaultLanguage: fr-FR\n");
}

#[test]
fn pull_fetches_nothing_when_an_image_is_unchanged() {
    // Arrange
    let (_dir, root) = scratch();
    let icon = png(512, 512, false, 1);
    put(&root, "listings/en-US/title.txt", b"Title\n");
    put(&root, "listings/en-US/icon.png", &icon);
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        "Title",
        &image_lists(&[], &[icon_on_play(&icon, HOST_ADDRESS)]),
    );
    // Act
    let result = pulled(&play, &root, &options(&["text", "media"], false), &mut yes).unwrap();
    // Assert
    assert!(!result.changed);
    assert!(result.plan.items.is_empty());
    let sent = transport.sent();
    assert!(sent.len() >= 3);
    assert!(
        sent.iter()
            .all(|request| !request.url.host().ends_with("googleusercontent.com"))
    );
    assert_eq!(beside(&root), vec!["play"]);
}

#[test]
fn pull_fetches_with_s0_and_no_token_when_an_image_is_new() {
    // Arrange
    let (_dir, root) = scratch();
    let icon = png(512, 512, false, 1);
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        "Title",
        &image_lists(&[], &[icon_on_play(&icon, HOST_ADDRESS)]),
    );
    served(&transport, 200, icon.clone());
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    let sent = transport.sent();
    let fetch = sent.last().unwrap();
    assert_eq!(fetch.url.host(), "play-lh.googleusercontent.com");
    assert!(fetch.url.path().ends_with("=s0"));
    assert!(fetch.bearer.is_none());
}

#[test]
fn pull_records_a_lock_entry_when_the_served_bytes_hash_differently() {
    // Arrange
    let (_dir, root) = scratch();
    let served_bytes = png(512, 512, false, 1);
    let theirs = "c".repeat(64);
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let on_play = json!({"id": "i", "sha256": theirs, "url": HOST_ADDRESS});
    script(&transport, "Title", &image_lists(&[], &[on_play]));
    served(&transport, 200, served_bytes.clone());
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    let lock = String::from_utf8(get(&root, "media.lock")).unwrap();
    assert!(lock.contains(&format!("{} {theirs}", sha256_hex(&served_bytes))));
    let old = load(&root).unwrap().unwrap();
    let remote = remote(
        "Title",
        vec![(
            ("en-US".to_string(), ImageKind::Icon),
            vec![image(Some(&theirs), HOST_ADDRESS)],
        )],
    );
    let plan = pull_plan(PACKAGE, Some(&old), &remote, &parts(&["media"])).unwrap();
    assert!(plan.items.is_empty());
}

#[test]
fn pull_writes_no_media_lock_when_the_served_bytes_hash_the_same() {
    // Arrange
    let (_dir, root) = scratch();
    let icon = png(512, 512, false, 1);
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        "Title",
        &image_lists(&[], &[icon_on_play(&icon, HOST_ADDRESS)]),
    );
    served(&transport, 200, icon);
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(root.join("listings/en-US/icon.png").is_file());
    assert!(!root.join("media.lock").exists());
}

#[test]
fn pull_names_images_by_position_when_one_was_skipped() {
    // Arrange
    let (_dir, root) = scratch();
    let (first, third) = (png(320, 640, false, 1), png(320, 640, false, 3));
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let phone = [
        icon_on_play(&first, HOST_ADDRESS),
        json!({"id": "b", "sha256": "bb", "url": "https://example.com/x"}),
        icon_on_play(&third, HOST_ADDRESS),
    ];
    script(&transport, "Title", &image_lists(&phone, &[]));
    served(&transport, 200, first.clone());
    served(&transport, 200, third.clone());
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    let dir = "listings/en-US/screenshots/phoneScreenshots";
    let sha8 = |bytes: &[u8]| sha256_hex(bytes)[..8].to_string();
    assert_eq!(get(&root, &format!("{dir}/01-{}.png", sha8(&first))), first);
    assert_eq!(get(&root, &format!("{dir}/03-{}.png", sha8(&third))), third);
    assert_eq!(std::fs::read_dir(root.join(dir)).unwrap().count(), 2);
}

#[test]
fn pull_skips_a_download_and_warns_when_the_format_is_not_png_or_jpeg() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec();
    let on_play = json!({"id": "i", "sha256": sha256_hex(&webp), "url": HOST_ADDRESS});
    script(&transport, "Title", &image_lists(&[on_play], &[]));
    served(&transport, 200, webp);
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(result.plan.warnings.contains(&"Play sent an image for play/listings/en-US/screenshots/phoneScreenshots (position 1) in a format droidless does not read; it was not pulled".to_string()));
    assert!(!root.join("listings/en-US/screenshots").exists());
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"Title\n");
}

#[test]
fn pull_leaves_play_untouched_and_no_partial_when_a_fetch_fails() {
    // Arrange
    let (_dir, root) = scratch();
    let icon = png(512, 512, false, 1);
    put(&root, "listings/en-US/title.txt", b"Title\n");
    put(&root, "README.md", b"read me");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        "Title",
        &image_lists(&[], &[icon_on_play(&icon, HOST_ADDRESS)]),
    );
    served(&transport, 404, Vec::new());
    // Act
    let error = pulled(&play, &root, &options(&[], false), &mut yes).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"Title\n");
    assert_eq!(get(&root, "README.md"), b"read me");
    assert!(!root.join("listings/en-US/icon.png").exists());
    assert_eq!(beside(&root), vec!["play"]);
    assert!(
        transport
            .sent()
            .iter()
            .any(|request| request.url.host().ends_with("googleusercontent.com"))
    );
}

#[test]
fn pull_refuses_to_start_when_a_half_done_pull_left_a_directory() {
    // Arrange
    let (dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Title\n");
    let old = dir.path().join("play.0a0b0c0d.old");
    std::fs::create_dir(&old).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    // Act
    let error = pulled(&play, &root, &options(&[], false), &mut yes).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.cause().contains("play.0a0b0c0d.old"));
    assert!(error.fix().unwrap_or_default().contains("store pull"));
    assert!(transport.sent().is_empty());
    assert!(old.is_dir());
}

#[test]
fn pull_removes_a_partial_tree_and_goes_on_when_play_is_intact() {
    // Arrange
    let (dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    let partial = dir.path().join("play.0a0b0c0d.partial");
    std::fs::create_dir(&partial).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert_eq!(result.removed, vec!["play.0a0b0c0d.partial".to_string()]);
    assert!(result.changed);
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"New\n");
    assert_eq!(beside(&root), vec!["play"]);
}

#[test]
fn pull_asks_and_writes_nothing_when_declined() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    let mut seen: Vec<String> = Vec::new();
    let mut no = |lost: &[&PullItem]| {
        seen.extend(lost.iter().map(|item| item.path.clone()));
        Ok(false)
    };
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut no).unwrap();
    // Assert
    assert_eq!(seen, vec!["play/listings/en-US/title.txt".to_string()]);
    assert!(result.declined);
    assert!(!result.changed);
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"Old\n");
    assert_eq!(beside(&root), vec!["play"]);
}

#[test]
fn pull_writes_nothing_when_dry_run() {
    // Arrange
    let (dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    std::fs::create_dir(dir.path().join("play.0a0b0c0d.partial")).unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    let mut asked = false;
    let mut no = |_lost: &[&PullItem]| {
        asked = true;
        Ok(true)
    };
    // Act
    let result = pulled(&play, &root, &options(&[], true), &mut no).unwrap();
    // Assert
    assert!(!asked);
    assert!(!result.changed);
    assert!(result.removed.is_empty());
    assert!(
        result
            .plan
            .items
            .iter()
            .any(|item| item.path == "play/listings/en-US/title.txt")
    );
    assert_eq!(get(&root, "listings/en-US/title.txt"), b"Old\n");
    assert_eq!(beside(&root), vec!["play", "play.0a0b0c0d.partial"]);
}

const CONVERTED: &str =
    "Post /androidpublisher/v3/applications/com.example.app/pricing:convertRegionPrices";
const LIST_SUBSCRIPTIONS: &str =
    "Get /androidpublisher/v3/applications/com.example.app/subscriptions";
const LIST_PRODUCTS: &str = "Get /androidpublisher/v3/applications/com.example.app/oneTimeProducts";

/// Every request to the Play API so far, as `<Method> <path>`.
fn api_calls(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.url.path().starts_with("/androidpublisher"))
        .map(|request| format!("{:?} {}", request.method, request.url.path()))
        .collect()
}

/// The answers of the catalog's read: the subscriptions, then each one's offers.
fn script_subscriptions(transport: &ScriptedTransport, held: &[(Value, Vec<Value>)]) {
    let subscriptions: Vec<Value> = held.iter().map(|(sub, _)| sub.clone()).collect();
    transport.then_json(200, json!({"subscriptions": subscriptions}));
    for (_, offers) in held {
        transport.then_json(200, json!({"subscriptionOffers": offers}));
    }
}

fn script_products(transport: &ScriptedTransport, products: &[Value]) {
    transport.then_json(200, json!({"oneTimeProducts": products}));
}

fn script_conversion(transport: &ScriptedTransport) {
    transport.then_json(
        200,
        json!({"regionVersion": {"version": "2022/02"}, "convertedRegionPrices": {}}),
    );
}

fn held_product(id: &str) -> Value {
    json!({
        "packageName": PACKAGE,
        "productId": id,
        "listings": [{"languageCode": "en-US", "title": "Coins"}],
        "regionsVersion": {"version": "2021/11"},
        "purchaseOptions": [{
            "purchaseOptionId": "buy",
            "state": "ACTIVE",
            "buyOption": {"legacyCompatible": true},
            "regionalPricingAndAvailabilityConfigs": [{
                "regionCode": "US",
                "availability": "AVAILABLE",
                "price": {"currencyCode": "USD", "nanos": 990_000_000}
            }]
        }]
    })
}

fn text(root: &Path, name: &str) -> String {
    String::from_utf8(get(root, name)).unwrap()
}

#[test]
fn pull_writes_a_subscription_file_with_nested_offers_when_play_has_one() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), vec![held_offer("trial")])]);
    script_conversion(&transport);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(
        paths(&result.plan),
        vec![("play/subscriptions/pro.yml", Action::Create)]
    );
    let file = text(&root, "subscriptions/pro.yml");
    assert!(file.starts_with("regionsVersion: 2022/02\n"), "{file}");
    assert!(file.contains("price: 4.99 USD"), "{file}");
    assert!(file.contains("offers:"), "{file}");
    assert!(file.contains("offerId: trial"), "{file}");
    assert!(!file.contains("packageName"), "{file}");
    assert!(!file.contains("productId"), "{file}");
    let local = droidless_manifest::load_for(&root, &parts(&["subscriptions"]))
        .unwrap()
        .unwrap();
    let read = &local.subscriptions["pro"];
    assert_eq!(read.offers["monthly"].len(), 1);
    assert_eq!(read.regions_version.as_deref(), Some("2022/02"));
}

#[test]
fn pull_asks_one_conversion_when_a_subscription_file_needs_a_regions_version() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut second = held_pro();
    second["productId"] = json!("team");
    script_subscriptions(
        &transport,
        &[
            (held_pro(), vec![held_offer("trial")]),
            (second, Vec::new()),
        ],
    );
    script_conversion(&transport);
    // Act
    pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    let calls = api_calls(&transport);
    assert_eq!(calls.iter().filter(|call| *call == CONVERTED).count(), 1);
    assert!(text(&root, "subscriptions/pro.yml").contains("regionsVersion: 2022/02"));
    assert!(text(&root, "subscriptions/team.yml").contains("regionsVersion: 2022/02"));
    let sent = transport
        .sent()
        .into_iter()
        .find(|request| request.url.path().ends_with(":convertRegionPrices"))
        .unwrap();
    let droidless_http::Body::Json(body) = sent.body else {
        panic!("no JSON body");
    };
    assert_eq!(body["price"], json!({"currencyCode": "USD", "units": "1"}));
}

#[test]
fn pull_keeps_the_old_regions_version_when_the_file_has_one() {
    // Arrange
    let (_dir, root) = scratch();
    put(
        &root,
        "subscriptions/pro.yml",
        b"regionsVersion: \"2020/01\"\nlistings: []\n",
    );
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), vec![held_offer("trial")])]);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        paths(&result.plan),
        vec![("play/subscriptions/pro.yml", Action::Update)]
    );
    assert!(text(&root, "subscriptions/pro.yml").starts_with("regionsVersion: 2020/01\n"));
    assert!(!api_calls(&transport).contains(&CONVERTED.to_string()));
}

#[test]
fn pull_takes_the_regions_version_of_a_product_from_play_when_the_file_has_none() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    let file = text(&root, "products/coins.yml");
    assert!(file.starts_with("regionsVersion: 2021/11\n"), "{file}");
    assert!(file.contains("price: 0.99 USD"), "{file}");
    assert!(!file.contains("packageName"), "{file}");
    assert_eq!(api_calls(&transport), vec![LIST_PRODUCTS.to_string()]);
}

#[test]
fn pull_carries_the_old_file_when_play_matches_it() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let mine = format!("# mine\n{}", text(&root, "products/coins.yml"));
    put(&root, "products/coins.yml", mine.as_bytes());
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.plan.items.is_empty());
    assert!(!result.changed);
    assert_eq!(get(&root, "products/coins.yml"), mine.as_bytes());
}

#[test]
fn pull_carries_the_old_file_byte_for_byte_when_another_file_changes() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins"), held_product("gems")]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let mine = format!("# mine\n{}", text(&root, "products/coins.yml"));
    put(&root, "products/coins.yml", mine.as_bytes());
    let mut changed = held_product("gems");
    changed["listings"][0]["title"] = json!("Gems");
    script_products(&transport, &[held_product("coins"), changed]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/gems.yml", Action::Update)]
    );
    assert_eq!(get(&root, "products/coins.yml"), mine.as_bytes());
    assert!(text(&root, "products/gems.yml").contains("title: Gems"));
}

#[test]
fn pull_deletes_a_product_file_when_play_no_longer_has_it() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/gone.yml", b"regionsVersion: \"2021/11\"\n");
    put(&root, "products/README.md", b"mine");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[]);
    let mut seen: Vec<String> = Vec::new();
    let mut approve = |lost: &[&PullItem]| {
        seen.extend(lost.iter().map(|item| item.path.clone()));
        Ok(true)
    };
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut approve).unwrap();
    // Assert
    assert_eq!(seen, vec!["play/products/gone.yml".to_string()]);
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/gone.yml", Action::Delete)]
    );
    assert!(!root.join("products").join("gone.yml").exists());
    assert_eq!(get(&root, "products/README.md"), b"mine");
}

#[test]
fn pull_keeps_a_product_file_when_the_deletion_is_declined() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/gone.yml", b"regionsVersion: \"2021/11\"\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[]);
    let mut no = |_lost: &[&PullItem]| Ok(false);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut no).unwrap();
    // Assert
    assert!(result.declined);
    assert_eq!(
        get(&root, "products/gone.yml"),
        b"regionsVersion: \"2021/11\"\n"
    );
}

#[test]
fn pull_skips_an_id_that_cannot_name_a_file_when_play_sends_one() {
    // Arrange
    let (dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("../x"), held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        result.plan.warnings,
        vec![
            "Play holds the one-time product ../x, which droidless cannot name a file after; it was not pulled"
                .to_string()
        ]
    );
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/coins.yml", Action::Create)]
    );
    assert!(!dir.path().join("x.yml").exists());
    assert!(!root.join("x.yml").exists());
    let written: Vec<_> = std::fs::read_dir(root.join("products"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(written, vec!["coins.yml"]);
}

#[test]
fn pull_skips_a_subscription_id_longer_than_forty_characters_when_play_sends_one() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut long = held_pro();
    long["productId"] = json!("a".repeat(41));
    script_subscriptions(&transport, &[(long, Vec::new())]);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(result.plan.warnings.len(), 1);
    assert!(result.plan.warnings[0].starts_with("Play holds the subscription aaaa"));
    assert!(result.plan.items.is_empty());
    assert!(!root.join("subscriptions").exists());
    assert!(!api_calls(&transport).contains(&CONVERTED.to_string()));
}

#[test]
fn pull_reads_no_catalog_when_neither_named_nor_present() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    let calls = api_calls(&transport);
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("subscriptions") && !call.contains("oneTimeProducts")),
        "{calls:?}"
    );
    assert!(!root.join("products").exists());
    assert!(!root.join("subscriptions").exists());
}

#[test]
fn pull_reads_the_catalog_when_its_directory_exists_and_nothing_is_named() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/README.md", b"mine");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(api_calls(&transport).contains(&LIST_PRODUCTS.to_string()));
    assert!(!api_calls(&transport).contains(&LIST_SUBSCRIPTIONS.to_string()));
    assert!(root.join("products").join("coins.yml").is_file());
}

#[test]
fn pull_leaves_the_catalog_files_as_they_were_when_only_text_is_asked() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    put(&root, "products/gone.yml", b"not: [valid yaml");
    put(&root, "subscriptions/pro.yml", b"# mine\nlistings: []\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &[]);
    // Act
    let result = pulled(&play, &root, &options(&["text"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(get(&root, "products/gone.yml"), b"not: [valid yaml");
    assert_eq!(
        get(&root, "subscriptions/pro.yml"),
        b"# mine\nlistings: []\n"
    );
    assert_eq!(api_calls(&transport).len(), 4);
}

#[test]
fn pull_leaves_the_other_catalog_part_alone_when_only_one_is_asked() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "subscriptions/pro.yml", b"# mine\nlistings: []\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        get(&root, "subscriptions/pro.yml"),
        b"# mine\nlistings: []\n"
    );
    assert!(root.join("products").join("coins.yml").is_file());
}

#[test]
fn pull_writes_an_empty_offers_list_when_a_base_plan_holds_none() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), Vec::new())]);
    script_conversion(&transport);
    // Act
    pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert!(text(&root, "subscriptions/pro.yml").contains("offers: []"));
    let local = droidless_manifest::load_for(&root, &parts(&["subscriptions"]))
        .unwrap()
        .unwrap();
    assert_eq!(
        local.subscriptions["pro"].offers["monthly"],
        Vec::<Value>::new()
    );
}

#[test]
fn pull_skips_an_item_whose_file_would_be_over_one_mib_when_play_sends_it() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut big = held_product("coins");
    big["listings"][0]["title"] = json!("x".repeat(1_100_000));
    script_products(&transport, &[big]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(result.plan.warnings.len(), 1);
    assert!(
        result.plan.warnings[0].contains("coins"),
        "{:?}",
        result.plan.warnings
    );
    assert!(result.plan.items.is_empty());
}

#[test]
fn pull_then_plan_sends_nothing_when_a_pulled_catalog_meets_the_same_play_answer() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut cheap = held_pro();
    cheap["productId"] = json!("cheap");
    cheap["basePlans"][0]["regionalConfigs"][0]["price"] =
        json!({"currencyCode": "USD", "nanos": 990_000_000});
    cheap["basePlans"][0]["regionalConfigs"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "regionCode": "JP",
            "newSubscriberAvailability": true,
            "price": {"currencyCode": "JPY", "units": "500"}
        }));
    // Play lists the offers of the subscriptions in the order of their IDs.
    let subscriptions = vec![(cheap, Vec::new()), (held_pro(), vec![held_offer("trial")])];
    let products = vec![held_product("coins")];
    script_products(&transport, &products);
    script_subscriptions(&transport, &subscriptions);
    script_conversion(&transport);
    pulled(
        &play,
        &root,
        &options(&["products", "subscriptions"], false),
        &mut yes,
    )
    .unwrap();
    let local = droidless_manifest::load_for(&root, &parts(&["products", "subscriptions"]))
        .unwrap()
        .unwrap();
    let mut catalog = crate::Catalog::default();
    for product in &products {
        catalog.products.insert(
            product["productId"].as_str().unwrap().to_string(),
            product.clone(),
        );
    }
    for (sub, offers) in &subscriptions {
        let id = sub["productId"].as_str().unwrap().to_string();
        catalog.subscriptions.insert(id.clone(), sub.clone());
        if !offers.is_empty() {
            catalog
                .offers
                .insert((id, "monthly".to_string()), offers.clone());
        }
    }
    let mut planned = crate::StorePlan::new(PACKAGE);
    // Act
    crate::catalog::plan_catalog(
        &local,
        &catalog,
        &crate::PlanOptions {
            parts: parts(&["products", "subscriptions"]),
            prune: true,
        },
        &mut planned,
    )
    .unwrap();
    // Assert
    assert!(planned.steps.is_empty(), "{:?}", planned.steps);
    assert!(planned.changes.is_empty(), "{:?}", planned.changes);
    assert!(text(&root, "subscriptions/cheap.yml").contains("price: 0.99 USD"));
}

#[test]
fn pull_leaves_out_a_field_the_pin_lacks_when_play_sends_one_and_push_then_sends_nothing() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut pro = held_pro();
    pro["newTopField"] = json!({"a": 1});
    pro["basePlans"][0]["newPlanField"] = json!("x");
    let mut coins = held_product("coins");
    coins["purchaseOptions"][0]["newOptionField"] = json!(true);
    script_products(&transport, &[coins.clone()]);
    script_subscriptions(&transport, &[(pro.clone(), vec![held_offer("trial")])]);
    script_conversion(&transport);
    let both = parts(&["products", "subscriptions"]);
    // Act
    let result = pulled(
        &play,
        &root,
        &options(&["products", "subscriptions"], false),
        &mut yes,
    )
    .unwrap();
    // Assert
    let file = text(&root, "subscriptions/pro.yml");
    assert!(
        !file.contains("newTopField") && !file.contains("newPlanField"),
        "{file}"
    );
    assert!(!text(&root, "products/coins.yml").contains("newOptionField"));
    assert_eq!(
        result.plan.warnings,
        vec![
            "Play's one-time product coins has fields droidless does not know (purchaseOptions[].newOptionField); they were not pulled — run droidless live-check".to_string(),
            "Play's subscription pro has fields droidless does not know (basePlans[].newPlanField, newTopField); they were not pulled — run droidless live-check".to_string(),
        ]
    );
    let local = droidless_manifest::load_for(&root, &both).unwrap().unwrap();
    assert!(crate::catalog_findings(&local, &both).is_empty());
    let mut catalog = crate::Catalog::default();
    catalog.products.insert("coins".to_string(), coins);
    catalog.subscriptions.insert("pro".to_string(), pro);
    catalog.offers.insert(
        ("pro".to_string(), "monthly".to_string()),
        vec![held_offer("trial")],
    );
    let mut planned = crate::StorePlan::new(PACKAGE);
    crate::catalog::plan_catalog(
        &local,
        &catalog,
        &crate::PlanOptions {
            parts: both,
            prune: true,
        },
        &mut planned,
    )
    .unwrap();
    assert!(planned.steps.is_empty(), "{:?}", planned.steps);
}

#[test]
fn pull_carries_the_old_file_when_play_differs_only_in_array_order() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut two = held_product("coins");
    two["listings"] = json!([
        {"languageCode": "en-US", "title": "Coins"},
        {"languageCode": "fr-FR", "title": "Pieces"}
    ]);
    script_products(&transport, &[two.clone()]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let before = get(&root, "products/coins.yml");
    two["listings"].as_array_mut().unwrap().reverse();
    script_products(&transport, &[two]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.plan.items.is_empty());
    assert!(!result.changed);
    assert_eq!(get(&root, "products/coins.yml"), before);
}

#[test]
fn pull_keeps_a_yaml_file_and_a_nested_file_when_the_part_is_read() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/a.yaml", b"mine: 1\n");
    put(&root, "products/sub/x.yml", b"mine: 2\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(root.join("products").join("coins.yml").is_file());
    assert_eq!(get(&root, "products/a.yaml"), b"mine: 1\n");
    assert_eq!(get(&root, "products/sub/x.yml"), b"mine: 2\n");
}
