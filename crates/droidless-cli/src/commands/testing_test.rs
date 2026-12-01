use std::path::PathBuf;

use droidless_http::Body;
use droidless_testkit::{BundleFixture, ManifestFixture, sha256_hex};
use serde_json::json;

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const SHARE: &str =
    "/upload/androidpublisher/v3/applications/internalappsharing/com.example.app/artifacts";
const LINK: &str = "https://play.google.com/apps/test/com.example.app/42";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

fn path(file: &std::path::Path) -> String {
    file.display().to_string()
}

/// An `.aab` of `package` in the home, and its SHA-256.
fn aab(home: &Home, package: &str) -> (PathBuf, String) {
    let manifest = ManifestFixture {
        package: package.to_owned(),
        ..ManifestFixture::default()
    };
    let path = home.dir.path().join("app.aab");
    std::fs::write(
        &path,
        BundleFixture::new().manifest("base", &manifest).bytes(),
    )
    .unwrap();
    let sha = sha256_hex(&std::fs::read(&path).unwrap());
    (path, sha)
}

/// A file named `name` in the home that is no bundle at all, and its SHA-256.
fn plain(home: &Home, name: &str) -> (PathBuf, String) {
    let path = home.dir.path().join(name);
    std::fs::write(&path, b"not read as a bundle").unwrap();
    (path, sha256_hex(b"not read as a bundle"))
}

fn artifact(sha: &str) -> serde_json::Value {
    json!({"downloadUrl": LINK, "certificateFingerprint": "AB:CD", "sha256": sha})
}

#[test]
fn testing_share_prints_the_link_when_google_answers() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, APP);
    home.answer(200, artifact(&sha));
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {SHARE}/bundle?uploadType=media")]
    );
    let mut lines = ran.out.lines();
    assert_eq!(lines.next(), Some(LINK));
    assert_eq!(
        lines.next(),
        Some("Anyone you added as an internal app sharing tester can install it from that link.")
    );
}

#[test]
fn testing_share_gives_google_s_fields_and_the_file_in_json_when_json_is_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, APP);
    home.answer(200, artifact(&sha));
    // Act
    let ran = run(
        &home,
        &["testing", "share", &path(&file), "--app", APP, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "downloadUrl": LINK, "certificateFingerprint": "AB:CD", "sha256": sha,
            "packageName": APP, "file": path(&file), "dryRun": false,
        })
    );
}

#[test]
fn testing_share_uploads_an_apk_unread_when_the_file_is_an_apk() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = plain(&home, "app.APK");
    home.answer(200, artifact(&sha));
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {SHARE}/apk?uploadType=media")]);
    let sent = home.transport.sent();
    let body = &sent.last().unwrap().body;
    assert!(matches!(body, Body::Bytes { content_type, .. }
        if content_type == "application/vnd.android.package-archive"));
    assert!(ran.out.starts_with(LINK), "{}", ran.out);
}

#[test]
fn testing_share_is_exit_64_when_the_file_is_a_zip() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = plain(&home, "app.zip");
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] testing share takes an .aab or an .apk — pass the bundle or the APK file"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn testing_share_is_exit_64_before_any_token_when_the_bundle_names_another_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, "com.other.app");
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is a bundle of com.other.app, not com.example.app"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn testing_share_sends_nothing_when_dry_run_and_names_the_file() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, APP);
    // Act
    let human = run(
        &home,
        &["testing", "share", &path(&file), "--app", APP, "--dry-run"],
    );
    let json = run(
        &home,
        &[
            "testing",
            "share",
            &path(&file),
            "--app",
            APP,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        human.out,
        format!("Would share {} for {APP}.\n", path(&file))
    );
    assert_eq!(
        json.json(),
        json!({"packageName": APP, "file": path(&file), "dryRun": true})
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn testing_share_is_an_account_error_when_google_stored_another_file() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, APP);
    home.answer(200, artifact(&"0".repeat(64)));
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Google stored a file whose SHA-256 differs from"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls().len(), 1);
}

#[test]
fn testing_share_accepts_an_upper_case_sha256_when_google_answers_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, APP);
    home.answer(200, artifact(&sha.to_uppercase()));
    // Act
    let ran = run(&home, &["testing", "share", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.starts_with(LINK), "{}", ran.out);
}

#[test]
fn testing_share_is_exit_23_and_sends_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let (file, _) = aab(&home, APP);
    let file = path(&file);
    let commands: [&[&str]; 1] = [&["testing", "share", &file, "--app", APP]];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
