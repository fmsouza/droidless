use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use serde_json::json;

use crate::home::{Home, Ran};

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const APP: &str = "com.example.app";

/// A Console whose app's Publishing overview has changes waiting when `pending`.
fn console_with(pending: bool) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    console.answer("publishing:startupData", answers::publishing(pending));
    console
}

/// `release review <verb>` for the app and developer, then `extra`.
fn review(home: &Home, verb: &str, extra: &[&str]) -> Ran {
    let mut args = vec!["release", "review", verb, "--app", APP, "--developer", DEV];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

/// Whether the Console opened or pressed anything.
fn touched_nothing(console: &ScriptedConsole) -> bool {
    !console.actions().iter().any(|action| {
        matches!(
            action,
            ConsoleAction::Open(_) | ConsoleAction::Press(_) | ConsoleAction::WaitSaved
        )
    })
}

#[test]
fn status_prints_the_overview_when_nothing_waits() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    let home_json = Home::new(&[]).with_console(console_with(false));
    // Act
    let human = review(&home, "status", &[]);
    let json = review(&home_json, "status", &["--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        human.out,
        "Managed publishing: off\nLast published: 2023-11-14T22:13:20Z\nNothing waits to be sent for review.\n"
    );
    assert!(touched_nothing(&console), "{:?}", console.actions());
    assert_eq!(
        json.json(),
        json!({
            "packageName": APP,
            "managedPublishing": false,
            "lastPublished": "2023-11-14T22:13:20Z",
            "pending": [],
            "inReview": null,
            "lastRejection": null,
        })
    );
}

#[test]
fn status_says_changes_wait_when_the_answer_has_unknown_fields() {
    // Arrange
    let console = console_with(true);
    let home = Home::new(&[]).with_console(console.clone());
    let home_json = Home::new(&[]).with_console(console_with(true));
    // Act
    let human = review(&home, "status", &[]);
    let json = review(&home_json, "status", &["--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert!(
        human.out.ends_with(
            "Changes are waiting in the Publishing overview; droidless cannot list them yet.\n"
        ),
        "{}",
        human.out
    );
    assert!(touched_nothing(&console), "{:?}", console.actions());
    assert_eq!(json.code, 0, "{}", json.messages);
    assert_eq!(json.json()["pending"], json!(null));
    assert_eq!(json.json()["inReview"], json!(null));
}

#[test]
fn status_refuses_with_24_and_the_checklist_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = review(&home, "status", &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages.contains("needs a Play Console session")
            && ran
                .messages
                .contains("Open the app, then Publishing overview"),
        "{}",
        ran.messages
    );
}

#[test]
fn send_says_nothing_waits_when_nothing_is_pending() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    let home_json = Home::new(&[]).with_console(console_with(false));
    // Act
    let human = review(&home, "send", &["--no-input"]);
    let json = review(&home_json, "send", &["--json", "--dry-run"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(human.out, "Nothing waits to be sent for review.\n");
    assert!(touched_nothing(&console), "{:?}", console.actions());
    assert_eq!(
        json.json(),
        json!({"packageName": APP, "sent": false, "pending": [], "dryRun": true})
    );
}

#[test]
fn send_refuses_with_24_and_the_checklist_when_changes_are_pending() {
    // Arrange
    let console = console_with(true);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = review(&home, "send", &["--no-input"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[web] changes wait in the Publishing overview, and droidless cannot send them for review yet; nothing was pressed — Send the changes for review: Open the app, then Publishing overview"
        ),
        "{}",
        ran.messages
    );
    assert!(!ran.refused_to_ask(), "{}", ran.messages);
    assert!(touched_nothing(&console), "{:?}", console.actions());
}

#[test]
fn status_shows_managed_publishing_on_and_exits_0_when_its_value_is_not_1() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    console.answer(
        "publishing:startupData",
        answers::publishing_managed(2, false),
    );
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = review(&home, "status", &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.starts_with("Managed publishing: on (2)\n"),
        "{}",
        ran.out
    );
}
