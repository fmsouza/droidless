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
use crate::fixture_test::{PACKAGE, play_over, script_remote, tree};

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
    put(&root, "products/a.yml", b"sku: a\n");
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
    assert_eq!(get(&root, "products/a.yml"), b"sku: a\n");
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
