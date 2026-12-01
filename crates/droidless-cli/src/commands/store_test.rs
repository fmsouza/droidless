use droidless_testkit::png;
use serde_json::json;

use crate::home::{Home, Ran};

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
fn store_validate_is_a_usage_error_when_a_config_overlay_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[TITLE]);
    // Act
    let ran = validate(&home, &project, &["--config", "x.yml"]);
    // Assert
    assert_eq!(ran.code, 64);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] overlays are not read yet — run the command in the app's project, or pass --project"
    );
    assert_eq!(ran.out, "");
    assert!(home.transport.sent().is_empty());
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
            "[config] {}/play does not exist — run droidless store pull to make it from Play",
            project.display()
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
