use std::path::PathBuf;

use serde_json::{Value, json};

use super::local_file;
use crate::home::{Home, Ran};

const BUCKET: &str = "pubsite_prod_rev_1";

const LIST: &str = "GET /storage/v1/b/pubsite_prod_rev_1/o";

fn object(name: &str) -> Value {
    json!({
        "kind": "storage#object",
        "name": name,
        "bucket": BUCKET,
        "size": "2048",
        "updated": "2026-12-01T10:00:00.000Z",
        "contentType": "text/csv",
    })
}

/// Runs `args` in a project directory with no `droidless.yml`, so no app is known but `--app`.
fn run(home: &Home, args: &[&str]) -> Ran {
    run_in(home, &[], args)
}

/// Runs `args` in a project directory holding `files`.
fn run_in(home: &Home, files: &[(&str, &[u8])], args: &[&str]) -> Ran {
    let project = home.project(files);
    let mut argv = vec!["--project", project.to_str().unwrap()];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

fn names(ran: &Ran) -> Vec<String> {
    ran.json()["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|object| object["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn reports_list_uses_the_config_bucket_when_no_option_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.config("reports:\n  bucket: pubsite_prod_rev_1\n");
    home.answer(
        200,
        json!({"items": [object("sales/salesreport_202611.zip"), {"name": "earnings/x.zip"}]}),
    );
    // Act
    let ran = run(&home, &["reports", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [LIST]);
    assert_eq!(
        ran.out,
        "sales/salesreport_202611.zip  2048  2026-12-01T10:00:00.000Z\nearnings/x.zip  -  -\n"
    );
}

#[test]
fn reports_list_strips_gs_and_a_slash_when_the_bucket_is_a_uri() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "list",
            "--kind",
            "sales",
            "--bucket",
            "gs://pubsite_prod_rev_1/",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("{LIST}?prefix=sales%2F")]);
    assert_eq!(
        ran.json(),
        json!({"bucket": BUCKET, "prefix": "sales/", "objects": []})
    );
}

#[test]
fn reports_list_follows_the_next_page_when_google_sends_a_page_token() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [object("sales/a.zip")], "nextPageToken": "p2"}),
    );
    home.answer(200, json!({"items": [object("sales/b.zip")]}));
    // Act
    let ran = run(&home, &["reports", "list", "--bucket", BUCKET, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [LIST.to_owned(), format!("{LIST}?pageToken=p2")]
    );
    assert_eq!(names(&ran), ["sales/a.zip", "sales/b.zip"]);
}

#[test]
fn reports_list_is_exit_64_when_the_bucket_is_not_a_play_bucket() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["reports", "list", "--bucket", "my-bucket"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] my-bucket is not a Play report bucket \u{2014} copy the Cloud Storage URI from Play Console \u{203a} Download reports"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_list_is_exit_64_when_the_bucket_has_upper_case_letters() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.config("reports:\n  bucket: pubsite_prod_REV_1\n");
    // Act
    let ran = run(&home, &["reports", "list"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("pubsite_prod_REV_1 is not a Play report bucket"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_list_is_exit_64_naming_config_when_no_bucket_is_known() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["reports", "list"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] droidless does not know your report bucket \u{2014} pass --bucket, or set reports.bucket in config.yml"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_list_keeps_the_apps_files_when_an_app_is_known_and_the_kind_is_per_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("stats/installs/installs_com.a_202611_country.csv"),
            object("stats/installs/installs_com.ab_202611_country.csv"),
            object("stats/installs/installs_com.b_202611_country.csv"),
        ]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports", "list", "--kind", "installs", "--app", "com.a", "--bucket", BUCKET, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("{LIST}?prefix=stats%2Finstalls%2F")]);
    assert_eq!(
        names(&ran),
        ["stats/installs/installs_com.a_202611_country.csv"]
    );
}

#[test]
fn reports_list_keeps_every_file_when_no_app_is_known() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("stats/installs/installs_com.a_202611_country.csv"),
            object("stats/installs/installs_com.b_202611_country.csv"),
        ]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports", "list", "--kind", "installs", "--bucket", BUCKET, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(names(&ran).len(), 2);
}

#[test]
fn reports_list_keeps_every_file_when_the_kind_is_for_the_whole_account() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [object("earnings/earnings_202611_1234.zip")]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports", "list", "--kind", "earnings", "--app", "com.a", "--bucket", BUCKET, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(names(&ran), ["earnings/earnings_202611_1234.zip"]);
}

#[test]
fn reports_list_names_the_permissions_when_google_answers_403() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "message": "no access", "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let ran = run(&home, &["reports", "list", "--bucket", BUCKET]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains("View app information set to Global"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("View financial data set to Global"),
        "{}",
        ran.messages
    );
}

#[test]
fn reports_download_writes_the_bytes_when_the_object_exists() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let body = b"\xff\xfeD\x00a\x00t\x00e\x00";
    home.bytes(200, body);
    let out = home.dir.path().join("report.csv");
    let shown = out.to_str().unwrap();
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "download",
            "stats/installs/installs_com.a_202611_country.csv",
            "--out",
            shown,
            "--bucket",
            BUCKET,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            "GET /storage/v1/b/pubsite_prod_rev_1/o/stats%2Finstalls%2Finstalls_com.a_202611_country.csv?alt=media"
        ]
    );
    assert_eq!(std::fs::read(&out).unwrap(), body);
    assert_eq!(
        ran.json(),
        json!({
            "bucket": BUCKET,
            "object": "stats/installs/installs_com.a_202611_country.csv",
            "path": shown,
            "bytes": 10,
        })
    );
}

#[test]
fn reports_download_is_exit_64_when_the_name_has_a_dot_dot_segment() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &["reports", "download", "stats/../x", "--bucket", BUCKET],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] stats/../x is not a report's name \u{2014} pass a name droidless reports list prints"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_download_is_exit_64_when_the_name_could_leave_the_directory() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let names = [
        "/etc/passwd",
        "sales//x.zip",
        "sales/",
        "./x",
        "sales\\..\\x",
        "..",
        "",
    ];
    let long = "a".repeat(1025);
    // Act
    let codes: Vec<u8> = names
        .iter()
        .copied()
        .chain([long.as_str()])
        .map(|name| run(&home, &["reports", "download", name, "--bucket", BUCKET]).code)
        .collect();
    // Assert
    assert_eq!(codes, [64; 8]);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_download_is_exit_10_when_the_out_file_exists() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let out = home.file("salesreport_202611.zip", "mine");
    let shown = out.to_str().unwrap();
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "download",
            "sales/salesreport_202611.zip",
            "--out",
            shown,
            "--bucket",
            BUCKET,
        ],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[config] {shown} exists \u{2014} choose another --out, or move it away"
        )),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
}

#[test]
fn reports_download_tells_to_pass_out_when_the_name_cannot_be_a_file_here() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &["reports", "download", "sales/C:x.zip", "--bucket", BUCKET],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("[usage] ") && ran.messages.contains(" \u{2014} pass --out <file>"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_list_is_exit_64_when_the_project_names_an_invalid_package() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let files: &[(&str, &[u8])] = &[("droidless.yml", b"package: Not A Package\n")];
    // Act
    let ran = run_in(
        &home,
        files,
        &["reports", "list", "--kind", "installs", "--bucket", BUCKET],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("Not A Package is not a package name"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reports_list_uses_the_projects_package_when_no_app_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("stats/ratings/ratings_com.a_202611_country.csv"),
            object("stats/ratings/ratings_com.b_202611_country.csv"),
        ]}),
    );
    let files: &[(&str, &[u8])] = &[("droidless.yml", b"package: com.a\n")];
    // Act
    let ran = run_in(
        &home,
        files,
        &[
            "reports", "list", "--kind", "ratings", "--bucket", BUCKET, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        names(&ran),
        ["stats/ratings/ratings_com.a_202611_country.csv"]
    );
}

#[test]
fn reports_list_drops_another_apps_files_when_its_package_extends_the_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("stats/installs/installs_com.a_b_202611_country.csv"),
            object("stats/installs/installs_com.a_202611_country.csv"),
            object("stats/installs/installs_com.a_x_com.a_y_202611_country.csv"),
            object("stats/installs/installs_com.b_com.a_202611_country.csv"),
        ]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports", "list", "--kind", "installs", "--app", "com.a", "--bucket", BUCKET, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        names(&ran),
        ["stats/installs/installs_com.a_202611_country.csv"]
    );
}

#[test]
fn reports_list_drops_an_underscored_package_when_the_app_is_its_start() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("stats/installs/installs_com.example.my_app_202611_overview.csv"),
            object("stats/installs/installs_com.example.my_202611_overview.csv"),
        ]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "list",
            "--kind",
            "installs",
            "--app",
            "com.example.my",
            "--bucket",
            BUCKET,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        names(&ran),
        ["stats/installs/installs_com.example.my_202611_overview.csv"]
    );
}

#[test]
fn reports_list_keeps_the_apps_subscription_files_when_a_product_follows_the_package() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"items": [
            object("financial-stats/subscriptions/subscriptions_com.a_premium_202611_country.csv"),
            object("financial-stats/subscriptions/subscriptions_com.ab_premium_202611_country.csv"),
            object("financial-stats/subscriptions/subscriptions_com.b_com.a_x_202611_country.csv"),
        ]}),
    );
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "list",
            "--kind",
            "subscriptions",
            "--app",
            "com.a",
            "--bucket",
            BUCKET,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        names(&ran),
        ["financial-stats/subscriptions/subscriptions_com.a_premium_202611_country.csv"]
    );
}

#[test]
fn local_file_is_the_last_segment_when_the_name_has_folders() {
    // Arrange
    let name = "stats/installs/installs_com.a_202611_country.csv";
    // Act
    let file = local_file(name).unwrap();
    // Assert
    assert_eq!(file, PathBuf::from("installs_com.a_202611_country.csv"));
}

#[test]
fn local_file_is_exit_64_when_the_last_segment_is_not_one_plain_file_name() {
    // Arrange
    let names = ["sales/C:x.zip", "sales/x\n.zip", "sales/x\u{0}.zip"];
    // Act
    let codes: Vec<u8> = names
        .iter()
        .map(|name| local_file(name).unwrap_err().exit_code())
        .collect();
    // Assert
    assert_eq!(codes, [64; 3]);
}

#[test]
fn reports_download_refusal_has_one_dash_when_the_out_file_name_holds_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let out = home.file("x \u{2014} y.zip", "mine");
    // Act
    let ran = run(
        &home,
        &[
            "reports",
            "download",
            "sales/salesreport_202611.zip",
            "--out",
            out.to_str().unwrap(),
            "--bucket",
            BUCKET,
        ],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(ran.messages.contains("x; y.zip exists"), "{}", ran.messages);
    assert_eq!(
        ran.messages.matches(" \u{2014} ").count(),
        1,
        "{}",
        ran.messages
    );
}
