use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use serde_json::json;

use crate::home::{Home, Ran};

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const APP: &str = "com.example.app";
const ALPHA: &str = "4700000000000000003";
const QA: &str = "5550000000000000001";
const NEW: &str = "5550000000000000003";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

/// A Console whose developer has the list `QA team`, then, read again, the lists `after`.
fn console_with(after: &[(&str, &str, &[&str])]) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer(
        "emaillists",
        answers::email_lists(DEV, &[(QA, "QA team", &["a@example.com"])]),
    );
    console.answer("emaillists", answers::email_lists(DEV, after));
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    console.answer(
        "/tracks",
        answers::tracks(&[answers::track(ALPHA, "alpha", &[], &[], false)]),
    );
    console
}

/// `testers lists create New list <addresses…>` for the app and developer, then `extra`.
fn create(home: &Home, addresses: &[&str], extra: &[&str]) -> Ran {
    let mut args = vec!["testers", "lists", "create", "New list"];
    args.extend_from_slice(addresses);
    args.extend_from_slice(&["--app", APP, "--developer", DEV]);
    args.extend_from_slice(extra);
    run(home, &args)
}

#[test]
fn lists_list_prints_each_list_and_its_count_when_the_console_answers() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    let lists = answers::email_lists(
        DEV,
        &[
            (QA, "QA team", &["a@example.com", "b@example.com"]),
            (NEW, "Friends", &["c@example.com"]),
        ],
    );
    console.answer("emaillists", lists.clone());
    console.answer("emaillists", lists);
    let home = Home::new(&[]).with_console(console);
    // Act
    let human = run(&home, &["testers", "lists", "list", "--developer", DEV]);
    let json = run(
        &home,
        &["testers", "lists", "list", "--developer", DEV, "--json"],
    );
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(human.out, "QA team  2 addresses\nFriends  1 address\n");
    assert_eq!(
        json.json(),
        json!({
            "developer": DEV,
            "lists": [
                {"id": QA, "name": "QA team", "count": 2,
                 "addresses": ["a@example.com", "b@example.com"], "googleMade": false},
                {"id": NEW, "name": "Friends", "count": 1,
                 "addresses": ["c@example.com"], "googleMade": false},
            ],
        })
    );
}

#[test]
fn lists_list_runs_under_no_input_when_it_never_asks() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("emaillists", json!({}));
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = home.run(
        &["--no-input", "testers", "lists", "list", "--developer", DEV],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "No email lists.\n");
}

#[test]
fn lists_create_fills_the_dialog_and_reads_the_list_back_when_it_is_new() {
    // Arrange
    let console = console_with(&[
        (QA, "QA team", &["a@example.com"]),
        (NEW, "New list", &["b@example.com", "a@example.com"]),
    ]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = create(&home, &["b@example.com", "A@example.com"], &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let actions = console.actions();
    let opened = format!("app/{CONSOLE_APP}/tracks/{ALPHA}?tab=testers");
    let from = actions
        .iter()
        .position(|action| *action == ConsoleAction::Open(opened.clone()))
        .unwrap();
    assert_eq!(
        actions[from..],
        [
            ConsoleAction::Open(opened.clone()),
            ConsoleAction::WaitFor("create email list button"),
            ConsoleAction::Press("create email list button"),
            ConsoleAction::WaitFor("email list name field"),
            ConsoleAction::Fill("email list name field", "New list".to_owned()),
            ConsoleAction::Enter("email addresses field", "a@example.com".to_owned()),
            ConsoleAction::Enter("email addresses field", "b@example.com".to_owned()),
            ConsoleAction::Press("Create button"),
            ConsoleAction::WaitGone("create email list dialog"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(format!("v1/developers/{DEV}/emaillists")),
        ]
    );
    assert_eq!(
        ran.json(),
        json!({
            "name": "New list",
            "addresses": ["a@example.com", "b@example.com"],
            "track": "alpha",
            "dryRun": false,
            "created": true,
        })
    );
}

#[test]
fn lists_create_refuses_with_25_when_an_unrecorded_dialog_shows() {
    // Arrange
    let console = console_with(&[(QA, "QA team", &["a@example.com"])]);
    console.dialog_after_save();
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = create(&home, &["a@example.com"], &[]);
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("the Console showed a dialog droidless does not expect"),
        "{}",
        ran.messages
    );
    assert_eq!(
        console.actions().last(),
        Some(&ConsoleAction::WaitSaved),
        "nothing is answered or read after the dialog"
    );
}

#[test]
fn lists_create_refuses_before_anything_opens_when_an_address_is_not_an_email() {
    // Arrange
    let console = console_with(&[]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = create(&home, &["a@example.com", "not an address"], &[]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("\"not an address\" is not an email address"),
        "{}",
        ran.messages
    );
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

#[test]
fn lists_create_opens_no_form_when_dry_run() {
    // Arrange
    let console = console_with(&[]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = create(&home, &["a@example.com"], &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Would create the email list New list with 1 address.\n"
    );
    assert!(
        console
            .actions()
            .iter()
            .all(|action| matches!(action, ConsoleAction::Read(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn lists_create_refuses_when_the_developer_already_has_a_list_by_that_name() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer(
        "emaillists",
        answers::email_lists(DEV, &[(NEW, "New list", &["a@example.com"])]),
    );
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = create(&home, &["a@example.com"], &[]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("developer 1111111111111111111 already has an email list named New list"),
        "{}",
        ran.messages
    );
    assert_eq!(console.actions().len(), 1, "{:?}", console.actions());
}

#[test]
fn lists_update_prints_the_checklist_and_writes_nothing_when_asked() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let human = run(
        &home,
        &[
            "testers",
            "lists",
            "update",
            "QA team",
            "--add",
            "b@example.com",
            "--remove",
            "a@example.com",
            "--developer",
            DEV,
        ],
    );
    let json = run(
        &home,
        &[
            "testers",
            "lists",
            "update",
            "QA team",
            "--add",
            "b@example.com",
            "--developer",
            DEV,
            "--json",
        ],
    );
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert!(
        human.out.starts_with(
            "droidless does not change an email list's addresses yet; do it by hand in Play Console:\n"
        ),
        "{}",
        human.out
    );
    assert!(
        human.out.contains("  Add: b@example.com\n"),
        "{}",
        human.out
    );
    assert!(
        human.out.contains("  Remove: a@example.com\n"),
        "{}",
        human.out
    );
    assert!(
        human
            .out
            .contains("Change the addresses of the email list QA team, starting at"),
        "{}",
        human.out
    );
    assert!(console.actions().is_empty(), "{:?}", console.actions());
    let document = json.json();
    assert_eq!(document["name"], "QA team");
    assert_eq!(document["add"], json!(["b@example.com"]));
    assert_eq!(document["remove"], json!([]));
    assert_eq!(document["byHand"], true);
    assert_eq!(
        document["checklist"]["title"],
        "Change the addresses of the email list QA team"
    );
}

#[test]
fn lists_update_refuses_before_anything_when_an_address_is_not_an_email() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = run(
        &home,
        &["testers", "lists", "update", "QA team", "--add", "nobody"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
}
