use droidless_testkit::png;
use serde_json::json;

use crate::home::{Home, PASS, Ran};

const TITLE: (&str, &[u8]) = ("play/listings/en-US/title.txt", b"Droidless\n");
const LONG_TITLE: (&str, &[u8]) = (
    "play/listings/en-US/title.txt",
    b"0123456789012345678901234567890\n",
);

fn validate(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let project = project.display().to_string();
    let mut args = vec!["store", "validate", "--project", &project];
    args.extend(extra);
    home.run(&args, false)
}

#[test]
fn store_validate_says_play_is_valid_when_nothing_is_wrong() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "play/ is valid.\n");
}

#[test]
fn store_validate_is_exit_20_listing_each_problem_when_a_title_is_too_long() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[LONG_TITLE]);
    // Act
    let ran = validate(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 20);
    assert_eq!(
        ran.json(),
        json!({
            "ok": false,
            "findings": [{
                "severity": "error",
                "part": "text",
                "path": "play/listings/en-US/title.txt",
                "message": "title is 31 characters; Play allows 30",
            }],
        })
    );
    assert_eq!(
        ran.messages.trim_end(),
        "[listing] play/ has 1 problem(s) — fix them, then run droidless store validate again"
    );
}

#[test]
fn store_validate_prints_each_finding_then_the_error_when_run_for_a_person() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[LONG_TITLE]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 20);
    assert_eq!(
        ran.out,
        "error  play/listings/en-US/title.txt  title is 31 characters; Play allows 30\n"
    );
}

#[test]
fn store_validate_exits_0_with_warnings_when_only_the_icon_size_is_off() {
    // Arrange
    let home = Home::new(&[]);
    let icon = png(500, 500, false, 1);
    let project = home.project(&[TITLE, ("play/listings/en-US/icon.png", &icon)]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "warning  play/listings/en-US/icon.png  is 500×500; Play asks for a 512×512 icon\n\
         play/ is valid.\n"
    );
}

#[test]
fn store_validate_sends_nothing_and_reads_no_credential_when_play_is_valid() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "play/ is valid.\n");
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_validate_reads_play_beside_the_overlay_when_config_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[]);
    let overlay = home.overlay(
        "app",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[TITLE],
    );
    // Act
    let ran = home.run(
        &[
            "store",
            "validate",
            "--config",
            &overlay.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "play/ is valid.\n");
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_validate_takes_the_package_from_the_overlay_when_the_source_has_droidless_yml() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[("droidless.yml", b"package: com.example.other\n")]);
    let overlay = home.overlay(
        "app",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[TITLE, ("play/app.yml", b"package: com.example.app\n")],
    );
    // Act
    let ran = home.run(
        &[
            "store",
            "validate",
            "--config",
            &overlay.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "play/ is valid.\n");
}

#[test]
fn store_validate_is_a_config_error_when_there_is_no_play_dir() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"package: com.example.app\n")]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 10);
    assert_eq!(
        ran.messages.trim_end(),
        format!(
            "[config] {} does not exist — run droidless store pull to make it from Play",
            project.join("play").display()
        )
    );
}

#[test]
fn store_validate_is_a_usage_error_when_a_part_is_not_one() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE]);
    // Act
    let ran = validate(&home, &project, &["--only", "nothing"]);
    // Assert
    assert_eq!(ran.code, 64);
    assert!(ran.messages.starts_with("[usage] nothing is not a part"));
}

const APP: &str = "com.example.app";
const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const DESCRIPTION: (&str, &[u8]) = ("play/listings/en-US/full_description.txt", b"New\n");
const APP_YML: (&str, &[u8]) = ("play/app.yml", b"package: com.example.app\n");

fn push(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let project = project.display().to_string();
    let mut args = vec!["store", "push", "--project", &project];
    args.extend(extra);
    home.run(&args, false)
}

/// The answers of an edit opened and read for text: `edits.insert`, `details.get`, and
/// `listings.list` holding `listings`.
fn script_text(home: &Home, listings: serde_json::Value) {
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, listings);
}

fn old_listing() -> serde_json::Value {
    json!({"listings": [{"language": "en-US", "title": "T", "fullDescription": "Old"}]})
}

fn two_listings() -> serde_json::Value {
    json!({"listings": [
        {"language": "en-US", "title": "Droidless"},
        {"language": "fr-FR", "title": "F"},
    ]})
}

#[test]
fn store_push_prints_the_plan_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, old_listing());
    home.empty(204);
    let project = home.project(&[APP_YML, DESCRIPTION]);
    // Act
    let ran = push(&home, &project, &["--only", "text", "--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["committed"], false);
    assert_eq!(json["changes"].as_array().map(Vec::len), Some(1));
    assert_eq!(json["changes"][0]["fields"][0]["name"], "fullDescription");
    let calls = home.calls();
    assert!(calls.iter().all(|call| !call.starts_with("PUT")));
    assert!(calls.iter().all(|call| !call.contains(":commit")));
}

#[test]
fn store_push_sends_nothing_before_any_token_when_app_yml_names_another_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[APP_YML, DESCRIPTION]);
    // Act
    let ran = push(&home, &project, &["--app", "com.example.other"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.contains("play/app.yml is for"));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_push_is_exit_20_and_sends_nothing_when_play_is_invalid() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[LONG_TITLE]);
    // Act
    let ran = push(&home, &project, &["--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("title is 31 characters; Play allows 30")
    );
    assert!(ran.messages.contains("[listing] play/ has 1 problem(s)"));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_push_is_exit_23_and_deletes_nothing_when_prune_would_ask_under_no_input() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, two_listings());
    home.empty(204);
    let project = home.project(&[APP_YML, TITLE]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "text", "--prune", "--no-input"],
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    let calls = home.calls();
    assert!(calls.iter().all(|call| !call.contains("listings/fr-FR")));
    assert_eq!(
        calls.last().map(String::as_str),
        Some(&*format!("DELETE {EDIT}"))
    );
    assert!(
        ran.messages
            .contains("Delete 1 item(s) that exist only on Play?")
    );
}

#[test]
fn store_push_deletes_the_remote_only_locale_when_prune_is_confirmed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, two_listings());
    home.empty(204);
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[APP_YML, TITLE]);
    // Act
    let ran = push(&home, &project, &["--only", "text", "--prune", "--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(calls.contains(&format!("DELETE {EDIT}/listings/fr-FR")));
    assert!(calls.last().is_some_and(|call| call.contains(":commit")));
}

fn phone_group(count: usize) -> Vec<serde_json::Value> {
    let phone: Vec<serde_json::Value> = (0..count)
        .map(|index| json!({"id": format!("p{index}"), "sha256": format!("{index:064x}")}))
        .collect();
    let mut answers = vec![json!({"images": phone})];
    answers.extend((0..7).map(|_| json!({})));
    answers
}

fn script_screenshots(home: &Home) {
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(
        200,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
    );
    for answer in phone_group(3) {
        home.answer(200, answer);
    }
}

fn two_screenshots() -> (Vec<u8>, Vec<u8>) {
    (png(1080, 1920, false, 1), png(1080, 1920, false, 2))
}

#[test]
fn store_push_asks_before_dropping_a_screenshot_when_the_local_group_is_shorter() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_screenshots(&home);
    home.empty(204);
    let (one, two) = two_screenshots();
    let project = home.project(&[
        APP_YML,
        (
            "play/listings/en-US/screenshots/phoneScreenshots/01.png",
            &one,
        ),
        (
            "play/listings/en-US/screenshots/phoneScreenshots/02.png",
            &two,
        ),
    ]);
    // Act
    let ran = push(&home, &project, &["--only", "media", "--no-input"]);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("phoneScreenshots") || call.starts_with("GET"))
    );
    assert_eq!(
        calls.last().map(String::as_str),
        Some(&*format!("DELETE {EDIT}"))
    );
}

#[test]
fn store_push_replaces_the_group_when_a_shorter_local_one_is_confirmed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_screenshots(&home);
    home.answer(200, json!({}));
    home.answer(200, json!({"image": {"id": "n", "sha256": droidless_testkit::sha256_hex(&png(1080, 1920, false, 1))}}));
    home.answer(200, json!({"image": {"id": "m", "sha256": droidless_testkit::sha256_hex(&png(1080, 1920, false, 2))}}));
    home.answer(200, json!({"id": "e1"}));
    let (one, two) = two_screenshots();
    let project = home.project(&[
        APP_YML,
        (
            "play/listings/en-US/screenshots/phoneScreenshots/01.png",
            &one,
        ),
        (
            "play/listings/en-US/screenshots/phoneScreenshots/02.png",
            &two,
        ),
    ]);
    // Act
    let ran = push(&home, &project, &["--only", "media", "--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(calls.contains(&format!("DELETE {EDIT}/listings/en-US/phoneScreenshots")));
    assert!(ran.out.contains("Uploaded 2 image(s)."), "{}", ran.out);
}

#[test]
fn store_push_lists_what_is_only_on_play_when_nothing_changes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, two_listings());
    home.empty(204);
    let project = home.project(&[APP_YML, TITLE]);
    // Act
    let ran = push(&home, &project, &["--only", "text"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("On Play only"), "{}", ran.out);
    assert!(ran.out.contains("listings/fr-FR"), "{}", ran.out);
    assert!(!ran.out.contains("Committed"), "{}", ran.out);
}

#[test]
fn store_push_puts_the_validation_warnings_in_the_json_when_it_sends_nothing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(
        &home,
        json!({"listings": [{"language": "en-US", "title": "Droidless"}]}),
    );
    home.empty(204);
    let project = home.project(&[APP_YML, TITLE, ("play/listings/en-US/notes.md", b"mine\n")]);
    // Act
    let ran = push(&home, &project, &["--only", "text", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["warnings"],
        json!([
            "warning  play/listings/en-US/notes.md  droidless does not read this file; it is kept as it is"
        ])
    );
    assert_eq!(json["findings"][0]["severity"], "warning");
    assert_eq!(json["findings"][0]["path"], "play/listings/en-US/notes.md");
}

#[test]
fn store_push_says_the_changes_go_to_review_when_it_commits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, old_listing());
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[APP_YML, DESCRIPTION]);
    // Act
    let ran = push(&home, &project, &["--only", "text"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Committed 1 change(s) to com.example.app; they go to review.\n"
    );
    assert!(ran.messages.contains("Changes to com.example.app:"));
}

#[test]
fn store_push_holds_review_when_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, old_listing());
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[APP_YML, DESCRIPTION]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "text", "--hold-review", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["committed"], true);
    assert_eq!(ran.json()["sentForReview"], false);
    assert!(
        home.calls()
            .iter()
            .any(|call| call.contains(":commit") && call.contains("changesNotSentForReview=true"))
    );
}

#[test]
fn store_push_lists_web_parts_as_not_checked_when_app_yml_has_them() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(
        &home,
        json!({"listings": [{"language": "en-US", "title": "Droidless"}]}),
    );
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.empty(204);
    let project = home.project(&[
        (
            "play/app.yml",
            b"package: com.example.app\ncategory: TOOLS\n",
        ),
        TITLE,
    ]);
    // Act
    let ran = push(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["notChecked"][0]["part"], "settings");
}

const ICON_ADDRESS: &str = "https://play-lh.googleusercontent.com/abc";

fn pull(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let project = project.display().to_string();
    let mut args = vec!["store", "pull", "--project", &project];
    args.extend(extra);
    home.run(&args, false)
}

/// The answers of a read edit: details, listings with `title`, then one image answer per entry
/// of `images`, then the edit's deletion.
fn script_pull(home: &Home, title: &str, images: &[serde_json::Value]) {
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(
        200,
        json!({"listings": [{"language": "en-US", "title": title}]}),
    );
    for answer in images {
        home.answer(200, answer.clone());
    }
    home.empty(204);
}

/// The eight image lists of `en-US`, `icon` being the sixth.
fn icon_lists(icon: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut lists: Vec<serde_json::Value> = (0..5).map(|_| json!({})).collect();
    lists.push(json!({"images": [icon]}));
    lists.extend((0..2).map(|_| json!({})));
    lists
}

#[test]
fn store_pull_writes_play_and_lists_the_files_when_play_dir_is_new() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_pull(&home, "Droidless", &[]);
    let project = home.project(&[]);
    // Act
    let ran = pull(&home, &project, &["--app", APP, "--only", "text"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let title = project.join("play/listings/en-US/title.txt");
    assert_eq!(std::fs::read(title).unwrap(), b"Droidless\n");
    assert!(
        ran.out.contains("+ play/listings/en-US/title.txt\n"),
        "{}",
        ran.out
    );
    assert!(ran.out.ends_with("into play/.\n"), "{}", ran.out);
}

#[test]
fn store_pull_then_push_sends_nothing_when_play_is_unchanged() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let icon = png(512, 512, false, 1);
    let listed =
        json!({"id": "i", "sha256": droidless_testkit::sha256_hex(&icon), "url": ICON_ADDRESS});
    script_pull(&home, "Droidless", &icon_lists(&listed));
    home.bytes(200, &icon);
    home.transport.then_json(
        200,
        json!({"access_token": "ya29.play", "expires_in": 3599}),
    );
    script_pull(&home, "Droidless", &icon_lists(&listed));
    let project = home.project(&[]);
    let only = ["--app", APP, "--only", "text,media"];
    // Act
    let pulled = pull(&home, &project, &only);
    let pushed = push(&home, &project, &[&only[..], &["--json"]].concat());
    // Assert
    assert_eq!(pulled.code, 0, "{}", pulled.messages);
    assert!(project.join("play/listings/en-US/icon.png").is_file());
    assert_eq!(pushed.code, 0, "{}", pushed.messages);
    assert_eq!(pushed.json()["changes"], json!([]));
    assert_eq!(pushed.json()["committed"], false);
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .any(|call| call.starts_with("GET /androidpublisher"))
    );
    assert!(calls.iter().all(|call| {
        !call.starts_with("PUT") && !call.contains("upload") && !call.contains(":commit")
    }));
}

#[test]
fn store_pull_is_exit_23_writing_nothing_when_a_local_change_meets_no_input() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_pull(&home, "New", &[]);
    let project = home.project(&[("play/listings/en-US/title.txt", b"Old\n")]);
    // Act
    let ran = pull(
        &home,
        &project,
        &["--app", APP, "--only", "text", "--no-input"],
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    let title = project.join("play/listings/en-US/title.txt");
    assert_eq!(std::fs::read(title).unwrap(), b"Old\n");
    assert!(ran.messages.contains("  ~ play/listings/en-US/title.txt"));
    assert!(
        ran.messages
            .contains("Replace or remove 1 local file(s) that differ from Play?")
    );
}

#[test]
fn store_pull_writes_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_pull(&home, "New", &[]);
    let project = home.project(&[("play/listings/en-US/title.txt", b"Old\n")]);
    // Act
    let ran = pull(
        &home,
        &project,
        &["--app", APP, "--only", "text", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(json["items"][0]["path"], "play/listings/en-US/title.txt");
    assert_eq!(json["items"][0]["action"], "update");
    let title = project.join("play/listings/en-US/title.txt");
    assert_eq!(std::fs::read(title).unwrap(), b"Old\n");
}

#[test]
fn store_pull_needs_an_app_when_there_is_no_app_yml() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[]);
    // Act
    let ran = pull(&home, &project, &["--only", "text"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.starts_with("[usage]"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

const FORM: &str = "Question ID,Response\nQ1,yes\n";
const DATA_SAFETY_URL: &str = "/androidpublisher/v3/applications/com.example.app/dataSafety";

fn data_safety(home: &Home, project: &std::path::Path, sub: &str, extra: &[&str]) -> Ran {
    let project = project.display().to_string();
    let mut args = vec!["store", "data-safety", sub, "--project", &project];
    args.extend(extra);
    home.run(&args, false)
}

#[test]
fn store_data_safety_pull_is_exit_24_pointing_at_play_console_when_no_file_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "pull", &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[web] the Play API cannot read the data safety form — export it in Play Console \
         (Policy and programs › App content › Data safety), then run droidless store \
         data-safety pull --from <file>"
    );
    assert!(home.transport.sent().is_empty());
    assert!(!project.join("play/data-safety.csv").exists());
}

#[test]
fn store_data_safety_pull_copies_the_export_and_records_its_hash_when_from_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let export = home.file("export.csv", FORM);
    let project = home.project(&[APP_YML]);
    let from = export.display().to_string();
    // Act
    let ran = data_safety(&home, &project, "pull", &["--from", &from, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let copied = std::fs::read(project.join("play/data-safety.csv")).unwrap();
    assert_eq!(copied, FORM.as_bytes());
    let hash = droidless_manifest::sha256_hex(FORM.as_bytes());
    let lock = std::fs::read_to_string(project.join("play/data-safety.lock")).unwrap();
    assert_eq!(lock, format!("{hash}\n"));
    assert_eq!(
        ran.json(),
        json!({
            "file": "play/data-safety.csv",
            "sha256": hash,
            "bytes": FORM.len(),
            "dryRun": false,
            "changed": true,
        })
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_data_safety_pull_is_exit_20_when_the_csv_has_an_open_quote() {
    // Arrange
    let home = Home::new(&[]);
    let export = home.file("export.csv", "a,b\n\"open,2\n");
    let project = home.project(&[APP_YML]);
    let from = export.display().to_string();
    // Act
    let ran = data_safety(&home, &project, "pull", &["--from", &from]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains("has a quote that is not closed"));
    assert!(ran.messages.contains("[listing]"));
    assert!(!project.join("play/data-safety.csv").exists());
    assert!(!project.join("play/data-safety.lock").exists());
}

#[test]
fn store_data_safety_pull_is_exit_64_when_the_export_is_over_1_mib() {
    // Arrange
    let home = Home::new(&[]);
    let export = home.file("export.csv", &"a,b\n".repeat(300_000));
    let project = home.project(&[APP_YML]);
    let from = export.display().to_string();
    // Act
    let ran = data_safety(&home, &project, "pull", &["--from", &from]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is larger than 1 MiB — pass the CSV Play Console exported")
    );
    assert!(!project.join("play/data-safety.csv").exists());
}

#[test]
fn store_data_safety_push_sends_the_bytes_as_they_are_when_a_bom_leads() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    let csv = format!("\u{feff}{FORM}");
    let project = home.project(&[APP_YML, ("play/data-safety.csv", csv.as_bytes())]);
    // Act
    let ran = data_safety(&home, &project, "push", &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {DATA_SAFETY_URL}")]);
    let sent = home.transport.sent();
    let body = match &sent[sent.len() - 1].body {
        droidless_http::Body::Json(value) => value.clone(),
        other => panic!("not JSON: {other:?}"),
    };
    assert!(
        body["safetyLabels"]
            .as_str()
            .unwrap()
            .starts_with('\u{feff}')
    );
    let json = ran.json();
    assert_eq!(json["sent"], true);
    assert_eq!(json["dryRun"], false);
    assert_eq!(json["packageName"], APP);
    let lock = std::fs::read_to_string(project.join("play/data-safety.lock")).unwrap();
    assert_eq!(
        lock,
        format!("{}\n", droidless_manifest::sha256_hex(csv.as_bytes()))
    );
}

#[test]
fn store_data_safety_pull_says_it_replaced_the_file_when_a_csv_exists() {
    // Arrange
    let home = Home::new(&[]);
    let export = home.file("export.csv", FORM);
    let project = home.project(&[APP_YML, ("play/data-safety.csv", b"old,csv\n")]);
    let from = export.display().to_string();
    // Act
    let ran = data_safety(&home, &project, "pull", &["--from", &from, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], true);
    assert!(ran.messages.contains("Replaced play/data-safety.csv."));
    let copied = std::fs::read(project.join("play/data-safety.csv")).unwrap();
    assert_eq!(copied, FORM.as_bytes());
}

#[test]
fn store_data_safety_push_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[APP_YML, ("play/data-safety.csv", FORM.as_bytes())]);
    // Act
    let ran = data_safety(&home, &project, "push", &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["sent"], false);
    assert_eq!(
        json["sha256"],
        droidless_manifest::sha256_hex(FORM.as_bytes())
    );
    assert!(home.calls().iter().all(|call| !call.starts_with("POST")));
    assert!(!project.join("play/data-safety.lock").exists());
}

#[test]
fn store_data_safety_push_is_exit_10_when_there_is_no_csv() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "push", &[]);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[config] play/data-safety.csv does not exist — export the form from Play Console and \
         run droidless store data-safety pull --from <file>"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn store_data_safety_push_is_exit_23_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let project = home.project(&[APP_YML, ("play/data-safety.csv", FORM.as_bytes())]);
    let path = project.display().to_string();
    let commands: [&[&str]; 1] = [&["store", "data-safety", "push", "--project", &path]];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

const BROKEN: (&str, &[u8]) = ("play/products/coins.yml", b"listings: [unclosed\n");

#[test]
fn store_validate_ignores_a_broken_catalog_file_when_only_text_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE, BROKEN]);
    // Act
    let ran = validate(&home, &project, &["--only", "text"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "play/ is valid.\n");
}

#[test]
fn store_validate_is_exit_10_naming_the_file_when_the_catalog_folder_holds_a_broken_one() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE, BROKEN]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 10);
    assert!(
        ran.messages.contains("play/products/coins.yml"),
        "{}",
        ran.messages
    );
}

#[test]
fn store_push_only_text_ignores_a_broken_catalog_file_when_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, old_listing());
    home.empty(204);
    let project = home.project(&[APP_YML, DESCRIPTION, BROKEN]);
    // Act
    let ran = push(&home, &project, &["--only", "text", "--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changes"].as_array().map(Vec::len), Some(1));
}

#[test]
fn store_pull_only_text_ignores_a_broken_catalog_file_when_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_pull(&home, "Droidless", &[]);
    let project = home.project(&[BROKEN]);
    // Act
    let ran = pull(&home, &project, &["--app", APP, "--only", "text"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let title = project.join("play/listings/en-US/title.txt");
    assert_eq!(std::fs::read(title).unwrap(), b"Droidless\n");
    assert_eq!(
        std::fs::read(project.join("play/products/coins.yml")).unwrap(),
        BROKEN.1
    );
}
