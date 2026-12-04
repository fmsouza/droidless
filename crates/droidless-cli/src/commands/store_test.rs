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
fn pull_refuses_with_24_when_no_session_and_no_from() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "pull", &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[web] exporting the data safety form needs a Play Console session; sign in with \
         droidless auth login, or do it by hand — Export the data safety form: Open the app, \
         then Policy and programs, App content; Open Data safety, export it as a CSV, then run \
         droidless store data-safety pull --from <file>; start at https://play.google.com/console"
    );
    assert!(home.transport.sent().is_empty());
    assert!(!project.join("play/data-safety.csv").exists());
}

/// A Console that lists the app and exports `csv` as the data safety form.
fn console_exporting(csv: &[u8]) -> droidless_console::ScriptedConsole {
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer(
        "appSummaries",
        droidless_console::answers::apps(DEV, &[(CONSOLE_APP, APP)]),
    );
    console.download_writes("data-safety.csv", csv);
    console
}

/// What is left under `<cache>/console/download`.
fn downloads_left(home: &Home) -> Vec<std::path::PathBuf> {
    let dir = home.dirs.cache.join("console/download");
    match std::fs::read_dir(&dir) {
        Ok(entries) => entries.map(|entry| entry.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn pull_writes_the_exported_csv_when_a_session_is_held() {
    // Arrange
    let console = console_exporting(FORM.as_bytes());
    let home = Home::new(&[]).with_console(console.clone());
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "pull", &["--developer", DEV, "--json"]);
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
    assert_eq!(
        console.actions(),
        [
            droidless_console::ConsoleAction::Read(format!(
                "v1/developers/{DEV}/appSummaries?pageSize=500"
            )),
            droidless_console::ConsoleAction::Open(format!(
                "app/{CONSOLE_APP}/app-content/data-privacy-security"
            )),
            droidless_console::ConsoleAction::WaitFor("data safety export button"),
            droidless_console::ConsoleAction::Download("data safety export button"),
        ]
    );
    let downloads = home.dirs.cache.join("console/download");
    assert!(downloads.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&downloads).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    assert!(
        downloads_left(&home).is_empty(),
        "{:?}",
        downloads_left(&home)
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn pull_removes_the_download_folder_when_the_exported_csv_has_an_error() {
    // Arrange
    let home = Home::new(&[]).with_console(console_exporting(b"a,b\n\"open,2\n"));
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "pull", &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains("has a quote that is not closed"));
    assert!(!project.join("play/data-safety.csv").exists());
    assert!(!project.join("play/data-safety.lock").exists());
    assert!(
        downloads_left(&home).is_empty(),
        "{:?}",
        downloads_left(&home)
    );
}

#[test]
fn pull_removes_the_download_folder_when_the_export_control_never_shows() {
    // Arrange
    let console = console_exporting(FORM.as_bytes());
    console.present("data safety export button", None);
    let home = Home::new(&[]).with_console(console);
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(&home, &project, "pull", &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    assert!(!project.join("play/data-safety.csv").exists());
    assert!(
        downloads_left(&home).is_empty(),
        "{:?}",
        downloads_left(&home)
    );
}

#[test]
fn pull_writes_nothing_when_the_export_is_pulled_with_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_console(console_exporting(FORM.as_bytes()));
    let project = home.project(&[APP_YML]);
    // Act
    let ran = data_safety(
        &home,
        &project,
        "pull",
        &["--developer", DEV, "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert!(!project.join("play/data-safety.csv").exists());
    assert!(
        downloads_left(&home).is_empty(),
        "{:?}",
        downloads_left(&home)
    );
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

const SUBSCRIPTIONS: &str = "/androidpublisher/v3/applications/com.example.app/subscriptions";
const PRODUCTS: &str = "/androidpublisher/v3/applications/com.example.app/oneTimeProducts";
const LIST_SUBSCRIPTIONS: &str =
    "GET /androidpublisher/v3/applications/com.example.app/subscriptions?pageSize=1000";
const LIST_PRO_OFFERS: &str = "GET /androidpublisher/v3/applications/com.example.app/subscriptions/pro/basePlans/-/offers?pageSize=1000";
const LIST_PRODUCTS: &str =
    "GET /androidpublisher/v3/applications/com.example.app/oneTimeProducts?pageSize=1000";
const ONLY_CATALOG: &str = "run droidless store push --only products,subscriptions";

/// `play/subscriptions/pro.yml` with the base plan's `state` and title given.
fn pro_yml(state: &str, title: &str) -> String {
    format!(
        r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: {title}
basePlans:
  - basePlanId: monthly
    state: {state}
    autoRenewingBasePlanType:
      billingPeriodDuration: P1M
    regionalConfigs:
      - regionCode: US
        newSubscriberAvailability: true
        price: 4.99 USD
    offers:
      - offerId: trial
        state: ACTIVE
        phases:
          - duration: P7D
            recurrenceCount: 1
            regionalConfigs:
              - regionCode: US
                free: {{}}
        regionalConfigs:
          - regionCode: US
            newSubscriberAvailability: true
"#
    )
}

/// What Play holds of `pro`: the file at `ACTIVE`, titled `title`, with Google's defaults.
fn held_pro(title: &str) -> serde_json::Value {
    json!({
        "packageName": APP,
        "productId": "pro",
        "listings": [{"languageCode": "en-US", "title": title}],
        "basePlans": [{
            "basePlanId": "monthly",
            "state": "ACTIVE",
            "autoRenewingBasePlanType": {
                "billingPeriodDuration": "P1M",
                "resubscribeState": "RESUBSCRIBE_STATE_ACTIVE"
            },
            "regionalConfigs": [{
                "regionCode": "US",
                "newSubscriberAvailability": true,
                "price": {"currencyCode": "USD", "units": "4", "nanos": 990_000_000}
            }]
        }]
    })
}

fn held_trial() -> serde_json::Value {
    json!({
        "packageName": APP,
        "productId": "pro",
        "basePlanId": "monthly",
        "offerId": "trial",
        "state": "ACTIVE",
        "phases": [{
            "duration": "P7D",
            "recurrenceCount": 1,
            "regionalConfigs": [{"regionCode": "US", "free": {}}]
        }],
        "regionalConfigs": [{"regionCode": "US", "newSubscriberAvailability": true}]
    })
}

/// The answers of the catalog's read when Play holds `pro` titled `title` and its offer.
fn script_held_pro(home: &Home, title: &str) {
    home.answer(200, json!({"subscriptions": [held_pro(title)]}));
    home.answer(200, json!({"subscriptionOffers": [held_trial()]}));
}

fn bodies_of(home: &Home, method: droidless_http::Method) -> Vec<serde_json::Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == method)
        .filter_map(|request| match &request.body {
            droidless_http::Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn push_creates_a_subscription_and_activates_it_when_play_has_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    for _ in 0..4 {
        home.answer(200, json!({}));
    }
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            LIST_SUBSCRIPTIONS.to_string(),
            format!("PATCH {SUBSCRIPTIONS}/pro?allowMissing=true&regionsVersion.version=2022%2F02"),
            format!(
                "PATCH {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial?allowMissing=true&regionsVersion.version=2022%2F02"
            ),
            format!("POST {SUBSCRIPTIONS}/pro/basePlans/monthly:activate"),
            format!("POST {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial:activate"),
        ]
    );
    let json = ran.json();
    assert_eq!(json["catalogSent"], 4);
    assert_eq!(json["committed"], false);
    assert_eq!(json["notes"], json!([]));
}

#[test]
fn push_sends_only_the_listing_mask_when_a_title_changed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Old");
    home.answer(200, json!({}));
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            LIST_SUBSCRIPTIONS.to_string(),
            LIST_PRO_OFFERS.to_string(),
            format!(
                "PATCH {SUBSCRIPTIONS}/pro?allowMissing=true&regionsVersion.version=2022%2F02&updateMask=listings"
            ),
        ]
    );
    let mut held_plans = held_pro("Old")["basePlans"].clone();
    held_plans[0].as_object_mut().unwrap().remove("state");
    let patched = bodies_of(&home, droidless_http::Method::Patch);
    assert_eq!(patched[0]["basePlans"], held_plans);
    assert_eq!(patched[0]["listings"][0]["title"], "Pro");
    assert_eq!(ran.json()["catalogSent"], 1);
}

#[test]
fn push_asks_before_deactivating_when_a_base_plan_goes_inactive() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Pro");
    home.answer(200, json!({}));
    let pro = pro_yml("INACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    let path = project.display().to_string();
    // Act
    let ran = home.run_typing(
        &[
            "store",
            "push",
            "--project",
            &path,
            "--only",
            "subscriptions",
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "Deactivate 1 base plan(s), offer(s) or purchase option(s), which new buyers then cannot buy?"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(&*format!(
            "POST {SUBSCRIPTIONS}/pro/basePlans/monthly:deactivate"
        ))
    );
}

#[test]
fn push_is_exit_23_when_a_deactivation_needs_an_answer_under_no_input() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Pro");
    let pro = pro_yml("INACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions", "--no-input"]);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [LIST_SUBSCRIPTIONS.to_string(), LIST_PRO_OFFERS.to_string()]
    );
    assert!(
        ran.messages.contains("basePlans[monthly].state"),
        "{}",
        ran.messages
    );
}

#[test]
fn push_dry_run_sends_nothing_when_the_catalog_differs() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "subscriptions", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls().iter().all(|call| call.starts_with("GET ")),
        "{:?}",
        home.calls()
    );
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["catalogSent"], 0);
    let subjects: Vec<&str> = json["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["subject"].as_str().unwrap())
        .collect();
    assert_eq!(
        subjects,
        ["subscriptions/pro", "subscriptions/pro/monthly/trial"]
    );
}

#[test]
fn push_names_the_commit_when_the_catalog_fails_after_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let shot = png(1080, 1920, false, 1);
    home.answer(200, json!({}));
    script_text(&home, old_listing());
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.answer(200, json!({"language": "en-US"}));
    home.answer(
        200,
        json!({"image": {"id": "n", "sha256": droidless_testkit::sha256_hex(&shot)}}),
    );
    home.answer(200, json!({"id": "e1"}));
    home.answer(
        400,
        json!({"error": {"code": 400, "message": "bad", "status": "INVALID_ARGUMENT"}}),
    );
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[
        APP_YML,
        DESCRIPTION,
        (
            "play/listings/en-US/screenshots/phoneScreenshots/01.png",
            &shot,
        ),
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = push(&home, &project, &["--only", "text,media,subscriptions"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        home.calls().iter().any(|call| call.contains(":commit")),
        "{:?}",
        home.calls()
    );
    let last = ran.messages.lines().last().unwrap();
    assert!(
        last.starts_with(&format!(
            "[account] the listing was committed, but PATCH {SUBSCRIPTIONS}/pro answered 400"
        )),
        "{last}"
    );
    assert!(
        last.ends_with(&format!(
            " — check the request's name, parameters and body, then {ONLY_CATALOG}"
        )),
        "{last}"
    );
}

#[test]
fn push_says_the_catalog_was_not_sent_when_the_form_fails_after_the_commit() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    script_text(&home, old_listing());
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    home.answer(
        403,
        json!({"error": {"code": 403, "message": "no", "status": "PERMISSION_DENIED"}}),
    );
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[
        APP_YML,
        DESCRIPTION,
        ("play/data-safety.csv", FORM.as_bytes()),
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "text,data-safety,subscriptions"],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let last = ran.messages.lines().last().unwrap();
    assert!(
        last.starts_with("[account] the listing was committed, but POST "),
        "{last}"
    );
    assert!(
        last.contains("; products and subscriptions were not sent — "),
        "{last}"
    );
    assert!(
        home.calls().iter().all(|call| !call.starts_with("PATCH")),
        "{:?}",
        home.calls()
    );
}

#[test]
fn push_counts_the_sent_changes_when_the_catalog_fails_after_some_requests() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(
        400,
        json!({"error": {"code": 400, "message": "bad", "status": "INVALID_ARGUMENT"}}),
    );
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let last = ran.messages.lines().last().unwrap();
    assert!(
        last.starts_with(&format!(
            "[account] PATCH {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial answered 400"
        )),
        "{last}"
    );
    assert!(
        last.contains(", after 1 catalog change(s) were sent — "),
        "{last}"
    );
}

#[test]
fn push_reads_no_catalog_when_play_has_no_catalog_directory() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(&home, old_listing());
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[APP_YML, DESCRIPTION]);
    // Act
    let ran = push(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("/subscriptions") && !call.contains("/oneTimeProducts")),
        "{calls:?}"
    );
    assert!(
        calls.contains(&format!("PUT {EDIT}/listings/en-US")),
        "{calls:?}"
    );
    assert_eq!(ran.json()["committed"], true);
}

#[test]
fn push_opens_no_edit_when_only_catalog_parts_are_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    for _ in 0..4 {
        home.answer(200, json!({}));
    }
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "products,subscriptions", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls.iter().all(|call| !call.contains("/edits")),
        "{calls:?}"
    );
    assert_eq!(calls[..2], [LIST_PRODUCTS, LIST_SUBSCRIPTIONS]);
    assert_eq!(ran.json()["catalogSent"], 4);
}

#[test]
fn push_refuses_a_file_before_any_edit_when_it_does_not_fit_the_schema() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let pro = pro_yml("ACTIVE", "Pro").replacen(
        "newSubscriberAvailability: true\n        price",
        "newSubscriberAvailability: \"yes\"\n        price",
        1,
    );
    let project = home.project(&[
        APP_YML,
        DESCRIPTION,
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = push(&home, &project, &["--only", "text,subscriptions"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "play/subscriptions/pro.yml  basePlans[monthly].regionalConfigs[US].newSubscriberAvailability does not fit Subscription:"
        ),
        "{}",
        ran.messages
    );
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("/edits") && !call.starts_with("PATCH")),
        "{calls:?}"
    );
    // Validation runs before the token, so nothing at all is sent.
    assert!(home.transport.sent().is_empty());
}

#[test]
fn question_gives_each_of_d8s_texts_when_a_push_deletes_or_deactivates() {
    // Arrange
    let cases = [(0, 0), (2, 0), (0, 3), (2, 3)];
    // Act
    let asked: Vec<Option<String>> = cases
        .iter()
        .map(|(deletions, deactivations)| super::question(*deletions, *deactivations))
        .collect();
    // Assert
    assert_eq!(
        asked,
        [
            None,
            Some("Delete 2 item(s) that exist only on Play?".to_owned()),
            Some(
                "Deactivate 3 base plan(s), offer(s) or purchase option(s), which new buyers then cannot buy?"
                    .to_owned()
            ),
            Some(
                "Delete 2 item(s) that exist only on Play, and deactivate 3 base plan(s), offer(s) or purchase option(s)?"
                    .to_owned()
            ),
        ]
    );
}

const PREMIUM: &str = r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Premium
purchaseOptions:
  - purchaseOptionId: buy
    state: ACTIVE
    buyOption:
      legacyCompatible: true
    regionalPricingAndAvailabilityConfigs:
      - regionCode: US
        price: 0.99 USD
        availability: AVAILABLE
"#;

#[test]
fn push_sends_purchase_option_states_when_a_product_option_is_activated() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"oneTimeProducts": [{
            "packageName": APP,
            "productId": "premium",
            "regionsVersion": {"version": "2022/02"},
            "listings": [{"languageCode": "en-US", "title": "Premium"}],
            "purchaseOptions": [{
                "purchaseOptionId": "buy",
                "state": "DRAFT",
                "buyOption": {"legacyCompatible": true},
                "regionalPricingAndAvailabilityConfigs": [{
                    "regionCode": "US",
                    "price": {"currencyCode": "USD", "units": "0", "nanos": 990_000_000},
                    "availability": "AVAILABLE"
                }]
            }]
        }]}),
    );
    home.answer(200, json!({}));
    let project = home.project(&[APP_YML, ("play/products/premium.yml", PREMIUM.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "products", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            LIST_PRODUCTS.to_string(),
            format!("POST {PRODUCTS}/premium/purchaseOptions:batchUpdateStates"),
        ]
    );
    let sent = bodies_of(&home, droidless_http::Method::Post);
    assert_eq!(
        sent.last().unwrap(),
        &json!({"requests": [{"activatePurchaseOptionRequest": {
            "packageName": APP,
            "productId": "premium",
            "purchaseOptionId": "buy"
        }}]})
    );
}

#[test]
fn store_validate_reports_catalog_findings_when_a_file_has_an_unknown_key() {
    // Arrange
    let home = Home::new(&[]);
    let pro = pro_yml("ACTIVE", "Pro").replace(
        "    regionalConfigs:\n      - regionCode: US\n        newSubscriberAvailability: true\n        price",
        "    regionalConfig:\n      - regionCode: US\n        newSubscriberAvailability: true\n        price",
    );
    let project = home.project(&[TITLE, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = validate(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "error  play/subscriptions/pro.yml  basePlans[].regionalConfig is not a field of BasePlan\n"
    );
}

#[test]
fn push_dry_run_is_exit_20_before_any_read_when_a_file_holds_a_base_plan_twice() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let pro = pro_yml("ACTIVE", "Pro");
    let twice = pro.replacen(
        "basePlans:\n",
        "basePlans:\n  - basePlanId: monthly\n    autoRenewingBasePlanType:\n      billingPeriodDuration: P1M\n",
        1,
    );
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", twice.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains("holds monthly twice"),
        "{}",
        ran.messages
    );
    assert!(ran.messages.contains("[listing] play/ has 1 problem(s)"));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn push_sends_nothing_when_play_holds_the_same_price_in_units_only() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let mut held = held_pro("Pro");
    held["basePlans"][0]["regionalConfigs"][0]["price"] =
        json!({"currencyCode": "USD", "units": "5"});
    home.answer(200, json!({"subscriptions": [held]}));
    home.answer(200, json!({"subscriptionOffers": [held_trial()]}));
    let pro = pro_yml("ACTIVE", "Pro").replace("4.99 USD", "5 USD");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(&home, &project, &["--only", "subscriptions", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [LIST_SUBSCRIPTIONS.to_string(), LIST_PRO_OFFERS.to_string()]
    );
    let json = ran.json();
    assert_eq!(json["changes"], json!([]));
    assert_eq!(json["catalogSent"], 0);
}

/// `pro_yml` whose base plan holds `offers` as given: `None` leaves the key out.
fn pro_with_offers(offers: Option<&str>) -> String {
    let pro = pro_yml("ACTIVE", "Pro");
    let at = pro.find("    offers:\n").unwrap();
    let mut text = pro[..at].to_string();
    if let Some(offers) = offers {
        text.push_str(&format!("    offers: {offers}\n"));
    }
    text
}

#[test]
fn push_keeps_plays_offers_under_prune_when_a_base_plan_has_no_offers_key() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Pro");
    let pro = pro_with_offers(None);
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "subscriptions", "--prune", "--no-input", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [LIST_SUBSCRIPTIONS.to_string(), LIST_PRO_OFFERS.to_string()]
    );
    assert_eq!(ran.json()["changes"], json!([]));
}

#[test]
fn push_deletes_plays_offer_under_prune_when_a_base_plan_has_empty_offers() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Pro");
    home.answer(200, json!({}));
    let pro = pro_with_offers(Some("[]"));
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "subscriptions", "--prune", "--yes", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(&*format!(
            "DELETE {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial"
        ))
    );
    assert!(
        ran.messages
            .contains("- subscriptions subscriptions/pro/monthly/trial"),
        "{}",
        ran.messages
    );
    assert_eq!(ran.json()["catalogSent"], 1);
}

#[test]
fn push_under_prune_deletes_nothing_and_is_exit_20_when_a_file_ends_in_capital_yml() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_held_pro(&home, "Pro");
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.YML", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "subscriptions", "--prune", "--yes", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "play/subscriptions/pro.YML  is not read: droidless reads .yml files — rename it"
        ),
        "{}",
        ran.messages
    );
    assert!(
        !home.calls().iter().any(|call| call.starts_with("DELETE")),
        "{:?}",
        home.calls()
    );
}

#[test]
fn push_asks_nothing_when_a_draft_base_plan_is_inactive_in_the_file() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let mut held = held_pro("Pro");
    held["basePlans"][0]["state"] = json!("DRAFT");
    home.answer(200, json!({"subscriptions": [held]}));
    home.answer(200, json!({"subscriptionOffers": [held_trial()]}));
    let pro = pro_yml("INACTIVE", "Pro");
    let project = home.project(&[APP_YML, ("play/subscriptions/pro.yml", pro.as_bytes())]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "subscriptions", "--no-input", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [LIST_SUBSCRIPTIONS.to_string(), LIST_PRO_OFFERS.to_string()]
    );
    assert!(!ran.messages.contains("Deactivate"), "{}", ran.messages);
    assert_eq!(ran.json()["catalogSent"], 0);
}

#[test]
fn push_reads_the_catalog_before_it_opens_the_edit_when_both_are_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    script_text(&home, old_listing());
    home.empty(204);
    let pro = pro_yml("ACTIVE", "Pro");
    let project = home.project(&[
        APP_YML,
        DESCRIPTION,
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "text,subscriptions", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert_eq!(calls[0], LIST_SUBSCRIPTIONS, "{calls:?}");
    assert_eq!(calls[1], format!("POST {}", EDIT.trim_end_matches("/e1")));
    assert_eq!(ran.json()["changes"].as_array().map(Vec::len), Some(3));
}

#[test]
fn pull_then_push_sends_nothing_when_the_catalog_was_just_pulled() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let coins = json!({
        "packageName": APP,
        "productId": "coins",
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
    });
    // The pull reads the catalog and asks one conversion; the push, another command, takes a
    // token of its own and reads the same catalog.
    home.answer(200, json!({"oneTimeProducts": [coins]}));
    script_held_pro(&home, "Pro");
    home.answer(
        200,
        json!({"regionVersion": {"version": "2022/02"}, "convertedRegionPrices": {}}),
    );
    home.transport.then_json(
        200,
        json!({"access_token": "ya29.play", "expires_in": 3599}),
    );
    home.answer(200, json!({"oneTimeProducts": [coins]}));
    script_held_pro(&home, "Pro");
    let project = home.project(&[]);
    let only = ["--app", APP, "--only", "products,subscriptions"];
    // Act
    let pulled = pull(&home, &project, &only);
    let pushed = push(&home, &project, &[&only[..], &["--json"]].concat());
    // Assert
    assert_eq!(pulled.code, 0, "{}", pulled.messages);
    assert!(project.join("play/products/coins.yml").is_file());
    assert!(project.join("play/subscriptions/pro.yml").is_file());
    assert_eq!(pushed.code, 0, "{}", pushed.messages);
    assert_eq!(pushed.json()["changes"], json!([]));
    assert_eq!(pushed.json()["catalogSent"], 0);
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| !call.starts_with("PATCH") && !call.contains(":activate")),
        "{calls:?}"
    );
    assert_eq!(
        calls.iter().filter(|call| call.starts_with("POST")).count(),
        1,
        "{calls:?}"
    );
}

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const PRIVACY: &str = "https://example.com/privacy";
const PRIVACY_READ: &str = "privacyPolicy:startupData";
const ADS_READ: &str = "adsDeclaration:startupData";
/// What the Console holds in these tests: no ads, and nothing else.
const NO_ADS: (&str, &[u8]) = (
    "play/app.yml",
    b"package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: false\n",
);

/// A Console of developer `DEV` whose app `com.example.app` holds `held`.
fn console_holding(held: &droidless_manifest::Declarations) -> droidless_console::ScriptedConsole {
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.holds(CONSOLE_APP, APP, held);
    console
}

fn no_ads_held() -> droidless_manifest::Declarations {
    droidless_manifest::Declarations {
        ads: Some(false),
        ..droidless_manifest::Declarations::default()
    }
}

/// The form steps of the Console, without its reads and waits.
fn form_steps(
    console: &droidless_console::ScriptedConsole,
) -> Vec<droidless_console::ConsoleAction> {
    use droidless_console::ConsoleAction;
    console
        .actions()
        .into_iter()
        .filter(|action| {
            matches!(
                action,
                ConsoleAction::Open(_)
                    | ConsoleAction::Fill(..)
                    | ConsoleAction::FillHidden(_)
                    | ConsoleAction::Check(..)
                    | ConsoleAction::Press(_)
            )
        })
        .collect()
}

#[test]
fn push_sends_api_parts_and_notes_web_parts_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_text(
        &home,
        json!({"listings": [{"language": "en-US", "title": "Old"}]}),
    );
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[NO_ADS, TITLE]);
    // Act
    let ran = push(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["committed"], true);
    assert_eq!(
        json["notes"],
        json!(["left out without a Play Console session: declarations — droidless auth login"])
    );
    assert_eq!(json["notChecked"][0]["part"], "declarations");
    assert_eq!(json["webChanges"], json!([]));
    assert!(home.calls().contains(&format!("PUT {EDIT}/listings/en-US")));
}

#[test]
fn push_refuses_with_24_when_only_declarations_and_no_session() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(&home, &project, &["--only", "declarations"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages.starts_with(
            "[web] the declarations part needs a Play Console session; sign in with droidless \
             auth login, or do it by hand — Answer the app-content declarations: "
        ),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
    assert_eq!(ran.out, "");
}

/// `play/app.yml` with a declaration and a store setting: both session parts are selected.
const NO_ADS_TOOLS: (&str, &[u8]) = (
    "play/app.yml",
    b"package: com.example.app\ncategory: TOOLS\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: false\n",
);

/// A home whose Play Console session turns out gone when it is opened: Google shows its sign-in.
fn gone_session() -> Home {
    Home::new(&[]).with_play().with_console_opening(DEV, || {
        Err(droidless_core::Error::new(
            droidless_core::Stage::WebSession,
            "the Play Console session has ended: Google shows its sign-in page",
        )
        .with_fix("run droidless auth login"))
    })
}

#[test]
fn push_sends_api_parts_and_notes_web_parts_when_the_session_is_gone() {
    // Arrange
    let home = gone_session();
    script_text(
        &home,
        json!({"listings": [{"language": "en-US", "title": "Old"}]}),
    );
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[NO_ADS_TOOLS, TITLE]);
    // Act
    let ran = push(&home, &project, &["--developer", DEV, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["committed"], true);
    assert_eq!(
        json["notes"],
        json!([
            "left out without a Play Console session: declarations, settings — droidless auth login"
        ])
    );
    assert_eq!(json["webChanges"], json!([]));
    assert!(home.calls().contains(&format!("PUT {EDIT}/listings/en-US")));
}

#[test]
fn pull_reads_api_parts_and_notes_web_parts_when_the_session_is_gone() {
    // Arrange
    let home = gone_session();
    script_pull(&home, "Droidless", &phone_group(0));
    let project = home.project(&[NO_ADS_TOOLS, TITLE]);
    // Act
    let ran = pull(
        &home,
        &project,
        &["--developer", DEV, "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["notes"],
        json!([
            "left out without a Play Console session: declarations, settings — droidless auth login"
        ])
    );
}

#[test]
fn push_refuses_with_24_when_only_declarations_and_the_session_is_gone() {
    // Arrange
    let home = gone_session();
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert_eq!(
        ran.messages.lines().last(),
        Some(
            "[web] the Play Console session has ended: Google shows its sign-in page — run \
             droidless auth login"
        ),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
}

/// The Console's shape changed under droidless.
fn shape_changed() -> droidless_core::Error {
    droidless_core::Error::new(
        droidless_core::Stage::ConsoleShape,
        "the Console answered in a shape droidless does not know",
    )
    .with_fix("run droidless live-check --web, and report it if it fails")
}

#[test]
fn push_names_only_in_the_fix_when_the_held_session_opens_on_a_changed_console() {
    // Arrange
    let home = Home::new(&[])
        .with_play()
        .with_console_opening(DEV, || Err(shape_changed()));
    let project = home.project(&[NO_ADS, TITLE]);
    // Act
    let ran = push(&home, &project, &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    let last = ran.messages.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("[web] the Console answered in a shape droidless does not know — "),
        "{last}"
    );
    assert!(last.contains("--only"), "{last}");
    assert!(home.calls().is_empty());
}

#[test]
fn push_names_only_in_the_fix_when_a_console_read_meets_a_changed_shape() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.fail("", shape_changed());
    let home = Home::new(&[]).with_play().with_console(console);
    let project = home.project(&[NO_ADS, TITLE]);
    // Act
    let ran = push(&home, &project, &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    let last = ran.messages.lines().last().unwrap_or_default();
    assert!(last.contains("--only"), "{last}");
    assert!(home.calls().is_empty());
}

#[test]
fn push_keeps_the_fix_when_only_names_the_declarations_and_the_console_changed() {
    // Arrange
    let home = Home::new(&[])
        .with_play()
        .with_console_opening(DEV, || Err(shape_changed()));
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    assert_eq!(
        ran.messages.lines().last(),
        Some(
            "[web] the Console answered in a shape droidless does not know — run droidless \
             live-check --web, and report it if it fails"
        )
    );
}

#[test]
fn push_sends_api_parts_and_notes_the_file_when_the_session_file_is_corrupt() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = droidless_console::session_file(&home.dirs.data);
    droidless_core::fs::create_private_dir(&home.dirs.data).unwrap();
    droidless_core::fs::write_new_private(&file, b"not json").unwrap();
    script_text(
        &home,
        json!({"listings": [{"language": "en-US", "title": "Old"}]}),
    );
    for answer in phone_group(0) {
        home.answer(200, answer);
    }
    home.answer(200, json!({"language": "en-US"}));
    home.answer(200, json!({"id": "e1"}));
    let project = home.project(&[NO_ADS, TITLE]);
    // Act
    let ran = push(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["committed"], true);
    assert!(
        ran.messages.contains(&file.display().to_string()),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("droidless auth login"),
        "{}",
        ran.messages
    );
}

#[test]
fn pull_reads_api_parts_and_notes_the_file_when_the_session_file_is_corrupt() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = droidless_console::session_file(&home.dirs.data);
    droidless_core::fs::create_private_dir(&home.dirs.data).unwrap();
    droidless_core::fs::write_new_private(&file, b"not json").unwrap();
    script_pull(&home, "Droidless", &phone_group(0));
    let project = home.project(&[NO_ADS_TOOLS, TITLE]);
    // Act
    let ran = pull(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&file.display().to_string()),
        "{}",
        ran.messages
    );
}

#[test]
fn push_refuses_with_24_when_only_declarations_and_the_session_file_is_corrupt() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = droidless_console::session_file(&home.dirs.data);
    droidless_core::fs::create_private_dir(&home.dirs.data).unwrap();
    droidless_core::fs::write_new_private(&file, b"not json").unwrap();
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(&home, &project, &["--only", "declarations"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn push_sends_web_changes_when_only_declarations_differ() {
    // Arrange
    let console = console_holding(&no_ads_held());
    console.answer(
        PRIVACY_READ,
        droidless_console::answers::privacy_policy(Some(PRIVACY)),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["webSent"], 1);
    assert_eq!(json["webChanges"][0]["subject"], "privacyPolicy");
    assert_eq!(json["webChanges"].as_array().map(Vec::len), Some(1));
    assert!(home.calls().is_empty());
    assert_eq!(
        form_steps(&console),
        [
            droidless_console::ConsoleAction::Open(format!(
                "app/{CONSOLE_APP}/app-content/privacy-policy"
            )),
            droidless_console::ConsoleAction::Fill("privacy policy field", PRIVACY.to_owned()),
            droidless_console::ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn push_names_the_changes_that_landed_when_the_second_write_meets_a_challenge() {
    // Arrange
    let console = console_holding(&droidless_manifest::Declarations::default());
    console.answer(
        PRIVACY_READ,
        droidless_console::answers::privacy_policy(Some(PRIVACY)),
    );
    console.fail(
        ADS_READ,
        droidless_core::Error::new(
            droidless_core::Stage::WebSession,
            "Google asked to confirm the sign-in, which droidless cannot answer under --no-input",
        )
        .with_fix("run droidless auth login, then push again"),
    );
    let home = Home::new(&[]).with_play().with_console(console);
    let project = home.project(&[NO_ADS]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert_eq!(
        ran.messages.lines().last(),
        Some(
            "[web] declarations privacyPolicy was saved in the Play Console and declarations ads \
             may have landed, but Google asked to confirm the sign-in, which droidless cannot \
             answer under --no-input — run droidless auth login, then push again"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(ran.out, "");
}

#[test]
fn push_lists_the_features_by_hand_when_the_console_holds_choices_droidless_cannot_name() {
    // Arrange
    let console = console_holding(&droidless_manifest::Declarations {
        privacy_policy: Some(PRIVACY.to_owned()),
        financial_features: Some(vec!["banking".to_owned()]),
        ..no_ads_held()
    });
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[(
        "play/app.yml",
        b"package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: false\n  financialFeatures: []\n",
    )]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(
        lines[..3],
        [
            "By hand in the Play Console (droidless does not write these):",
            "  declarations financialFeatures",
            "    financialFeatures: \"set in the Console (ids 1)\" -> \"none\"",
        ],
        "{}",
        ran.out
    );
    assert!(form_steps(&console).is_empty(), "{:?}", console.actions());
}

#[test]
fn push_lists_the_steps_by_hand_after_the_writes_when_a_value_is_not_written() {
    // Arrange
    let console = console_holding(&no_ads_held());
    console.answer(
        PRIVACY_READ,
        droidless_console::answers::privacy_policy(Some(PRIVACY)),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[(
        "play/app.yml",
        b"package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: true\n",
    )]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(
        lines[..4],
        [
            "Saved 1 change(s) in the Play Console.",
            "By hand in the Play Console (droidless does not write these):",
            "  declarations ads",
            "    ads: \"false\" -> \"true\"",
        ],
        "{}",
        ran.out
    );
    assert!(lines[4].starts_with("    Declare ads: "), "{}", ran.out);
    assert!(
        form_steps(&console)
            .iter()
            .all(|step| !format!("{step:?}").contains("ads")),
        "{:?}",
        console.actions()
    );
}

#[test]
fn push_writes_nothing_when_a_new_login_has_no_password() {
    // Arrange
    let console = console_holding(&droidless_manifest::Declarations::default());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    script_text(&home, old_listing());
    let project = home.project(&[
        (
            "play/app.yml",
            b"package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  appAccess:\n    restricted: true\n    logins:\n      - name: Reviewer\n        username: review@example.com\n        passwordSecret: REVIEW_PASSWORD\n        instructions: Sign in with these details.\n",
        ),
        DESCRIPTION,
    ]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "text,declarations", "--developer", DEV],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("the reviewer login Reviewer has no password"),
        "{}",
        ran.messages
    );
    assert!(form_steps(&console).is_empty(), "{:?}", console.actions());
    assert!(home.calls().is_empty(), "{:?}", home.calls());
}

#[test]
fn pull_writes_app_yml_when_only_declarations_are_asked() {
    // Arrange
    let console = console_holding(&droidless_manifest::Declarations {
        privacy_policy: Some(PRIVACY.to_owned()),
        ..no_ads_held()
    });
    let home = Home::new(&[]).with_play().with_console(console);
    let project = home.project(&[APP_YML]);
    // Act
    let ran = pull(
        &home,
        &project,
        &[
            "--only",
            "declarations",
            "--developer",
            DEV,
            "--yes",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["items"],
        json!([{"path": "play/app.yml", "action": "update", "part": "details", "web": "declarations"}])
    );
    assert_eq!(
        std::fs::read_to_string(project.join("play/app.yml")).unwrap(),
        "package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: false\n"
    );
    assert!(home.calls().is_empty());
}

#[test]
fn pull_reads_the_declarations_when_a_session_is_held_and_app_yml_declares_none() {
    // Arrange
    let console = console_holding(&no_ads_held());
    // The Console holds no category and no tags, so only the declarations change app.yml.
    console.holds_settings(CONSOLE_APP, APP, "", &SETTINGS_TAGS, &[]);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    script_pull(&home, "Droidless", &phone_group(0));
    let project = home.project(&[APP_YML, TITLE]);
    // Act
    let ran = pull(
        &home,
        &project,
        &["--developer", DEV, "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["items"],
        json!([{"path": "play/app.yml", "action": "update", "part": "details", "web": "declarations"}]),
        "{json}"
    );
    assert_eq!(json["notes"], json!([]), "{json}");
}

#[test]
fn pull_notes_the_declarations_left_out_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_play();
    script_pull(&home, "Droidless", &phone_group(0));
    let project = home.project(&[NO_ADS, TITLE]);
    // Act
    let ran = pull(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["notes"],
        json!(["left out without a Play Console session: declarations — droidless auth login"])
    );
}

/// The Console's tags in the settings tests: three, with their English names.
const SETTINGS_TAGS: [(&str, &str); 3] = [
    ("0000000000000001", "Travel guide"),
    ("0000000000000002", "Maps & Navigation"),
    ("0000000000000003", "Weather"),
];

/// A Console of developer `DEV` whose app `com.example.app` is in Travel & Local, tagged Travel
/// guide and Maps & Navigation.
fn console_with_settings() -> droidless_console::ScriptedConsole {
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.holds_settings(
        CONSOLE_APP,
        APP,
        "Travel & Local",
        &SETTINGS_TAGS,
        &["0000000000000001", "0000000000000002"],
    );
    console
}

/// The tag cache of `home`, holding `names` as a session read them.
fn cache_tags(home: &Home, names: &[&str]) {
    let tags: Vec<droidless_console::Tag> = names
        .iter()
        .enumerate()
        .map(|(index, name)| droidless_console::Tag {
            id: format!("{index:016x}"),
            name: (*name).to_owned(),
        })
        .collect();
    droidless_console::write_tag_cache(
        &home.dirs.cache,
        &tags,
        &droidless_testkit::SequenceRandom::new(),
    )
    .unwrap();
}

#[test]
fn store_validate_refuses_an_unknown_tag_naming_the_nearest_when_the_tag_cache_lists_others() {
    // Arrange
    let home = Home::new(&[]);
    cache_tags(&home, &["Travel guide", "Maps & Navigation", "Weather"]);
    let project = home.project(&[
        TITLE,
        (
            "play/app.yml",
            b"package: com.example.app\ntags: [maps-and-navigation, weathr]\n",
        ),
    ]);
    // Act
    let ran = validate(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(
        ran.json()["findings"],
        json!([{
            "severity": "error",
            "part": null,
            "path": "play/app.yml",
            "message": "tags: weathr is not a Play Console tag; the nearest are weather, travel-guide and maps-and-navigation",
        }])
    );
}

#[test]
fn store_validate_warns_that_tags_were_not_checked_when_no_tag_list_was_read() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[
        TITLE,
        (
            "play/app.yml",
            b"package: com.example.app\ntags: [weather]\n",
        ),
    ]);
    // Act
    let ran = validate(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["findings"][0]["message"],
        "tags not checked: no tag list read yet"
    );
}

#[test]
fn push_lists_changed_tags_by_hand_and_writes_nothing_when_two_differ() {
    // Arrange
    let console = console_with_settings();
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[(
        "play/app.yml",
        b"package: com.example.app\ncategory: TRAVEL_AND_LOCAL\ntags: [travel-guide, weather]\n",
    )]);
    // Act
    let ran = push(
        &home,
        &project,
        &["--only", "settings", "--developer", DEV, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["webChanges"], json!([]), "{json}");
    assert_eq!(json["webSent"], 0);
    assert_eq!(json["byHand"].as_array().map(Vec::len), Some(1), "{json}");
    assert_eq!(json["byHand"][0]["subject"], "tags");
    assert_eq!(
        json["byHand"][0]["step"]["steps"][0],
        r#"In Manage tags, tick "Weather" and untick "Maps & Navigation""#
    );
    assert_eq!(json["notChecked"], json!([]), "{json}");
    assert!(home.calls().is_empty());
    assert_eq!(
        form_steps(&console),
        [droidless_console::ConsoleAction::Open(format!(
            "app/{CONSOLE_APP}/store-settings"
        ))]
    );
}

#[test]
fn pull_writes_the_category_tags_and_tag_cache_when_only_settings_are_asked() {
    // Arrange
    let home = Home::new(&[])
        .with_play()
        .with_console(console_with_settings());
    let project = home.project(&[APP_YML]);
    // Act
    let ran = pull(
        &home,
        &project,
        &["--only", "settings", "--developer", DEV, "--yes", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["items"],
        json!([{"path": "play/app.yml", "action": "update", "part": "details", "web": "settings"}])
    );
    assert_eq!(
        std::fs::read_to_string(project.join("play/app.yml")).unwrap(),
        "package: com.example.app\ncategory: TRAVEL_AND_LOCAL\ntags:\n- maps-and-navigation\n- travel-guide\n"
    );
    assert_eq!(
        droidless_console::read_tag_cache(&home.dirs.cache).unwrap(),
        Some(
            ["maps-and-navigation", "travel-guide", "weather"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    assert!(home.calls().is_empty());
}

#[test]
fn push_writes_nothing_for_the_settings_when_dry_run() {
    // Arrange
    let console = console_with_settings();
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[(
        "play/app.yml",
        b"package: com.example.app\ncategory: MAPS_AND_NAVIGATION\n",
    )]);
    // Act
    let ran = push(
        &home,
        &project,
        &[
            "--only",
            "settings",
            "--developer",
            DEV,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["webSent"], 0, "{json}");
    assert_eq!(json["byHand"][0]["subject"], "category", "{json}");
    assert_eq!(
        json["byHand"][0]["step"]["steps"][0],
        r#"Choose the category "Maps & Navigation""#
    );
    assert!(
        console.actions().iter().all(|action| !matches!(
            action,
            droidless_console::ConsoleAction::Press(_)
                | droidless_console::ConsoleAction::Fill(..)
                | droidless_console::ConsoleAction::Check(..)
        )),
        "{:?}",
        console.actions()
    );
}
