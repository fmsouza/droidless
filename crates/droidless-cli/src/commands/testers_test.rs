use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";
const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const BETA: &str = "4700000000000000002";
const QA: &str = "5550000000000000001";
const LICENSE: &str = "5550000000000000002";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

/// A home whose edit `e1` reads the testers `groups`.
fn testing(groups: &[&str]) -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, json!({"googleGroups": groups}));
    home
}

/// The calls of a run that reads the testers of `beta` and sends nothing: the edit's own insert,
/// the read and the edit's delete.
fn read_only() -> Vec<String> {
    vec![
        format!("POST {EDITS}"),
        format!("GET {EDITS}/e1/testers/beta"),
        format!("DELETE {EDITS}/e1"),
    ]
}

/// The JSON bodies of the `PUT`s sent.
fn replaced(home: &Home) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Put)
        .map(|request| match &request.body {
            Body::Json(value) => value.clone(),
            other => panic!("not a JSON body: {other:?}"),
        })
        .collect()
}

#[test]
fn testers_list_reads_the_groups_and_says_email_lists_are_not_checked_when_asked() {
    // Arrange
    let home = testing(&["a@x.example", "b@x.example"]);
    home.empty(204);
    // Act
    let human = run(&home, &["testers", "list", "--track", "beta", "--app", APP]);
    let home_json = testing(&["a@x.example"]);
    home_json.empty(204);
    let json = run(
        &home_json,
        &["testers", "list", "--track", "beta", "--app", APP, "--json"],
    );
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        human.out,
        "a@x.example\nb@x.example\n\
         Email lists are not in the API; droidless testers lists list reads them with a Play Console session.\n"
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/testers/beta"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    assert_eq!(
        json.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "googleGroups": ["a@x.example"],
            "notChecked": ["emailLists"],
        })
    );
}

#[test]
fn testers_add_replaces_the_groups_with_the_union_and_commits_when_a_group_is_new() {
    // Arrange
    let home = testing(&["a@x.example"]);
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "testers",
            "add",
            "--track",
            "beta",
            "A@X.example",
            "c@x.example",
            "d@x.example",
            "c@x.example",
            "--app",
            APP,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        replaced(&home),
        [json!({"googleGroups": ["a@x.example", "c@x.example", "d@x.example"]})]
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/testers/beta"),
            format!("PUT {EDITS}/e1/testers/beta"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "added": ["c@x.example", "d@x.example"],
            "googleGroups": ["a@x.example", "c@x.example", "d@x.example"],
            "dryRun": false,
            "committed": true,
        })
    );
}

#[test]
fn testers_add_commits_nothing_when_every_group_is_already_there() {
    // Arrange
    let home = testing(&["a@x.example"]);
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "testers",
            "add",
            "--track",
            "beta",
            "A@x.example",
            "--app",
            APP,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(replaced(&home).is_empty());
    assert_eq!(home.calls(), read_only());
    assert_eq!(ran.json()["added"], json!([]));
    assert_eq!(ran.json()["committed"], json!(false));
}

#[test]
fn testers_add_is_a_usage_error_when_a_group_is_not_an_address() {
    // Arrange
    let typed = [
        "plain",
        "a@b@x.example",
        "a b@x.example",
        "a/b@x.example",
        "a — b",
    ];
    // Act
    let ran: Vec<(u8, String, usize)> = typed
        .iter()
        .map(|group| {
            let home = Home::new(&[]).with_play();
            let ran = run(
                &home,
                &["testers", "add", "--track", "beta", group, "--app", APP],
            );
            (
                ran.code,
                ran.messages.trim_end().to_owned(),
                home.transport.sent().len(),
            )
        })
        .collect();
    // Assert
    let fix = "pass the group's email address, such as testers@example.com";
    let expected: Vec<(u8, String, usize)> = [
        "plain",
        "a@b@x.example",
        "a b@x.example",
        "a/b@x.example",
        "a; b",
    ]
    .iter()
    .map(|shown| {
        (
            64,
            format!("[usage] {shown} is not a Google Group's address — {fix}"),
            0,
        )
    })
    .collect();
    assert_eq!(ran, expected);
}

#[test]
fn testers_remove_asks_then_replaces_the_groups_without_the_group_when_confirmed() {
    // Arrange
    let home = testing(&["a@x.example", "b@x.example", "c@x.example"]);
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "testers",
            "remove",
            "--track",
            "beta",
            "B@x.example",
            "z@x.example",
            "--app",
            APP,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        replaced(&home),
        [json!({"googleGroups": ["a@x.example", "c@x.example"]})]
    );
    assert!(
        ran.messages.contains("z@x.example"),
        "the skipped group is reported: {}",
        ran.messages
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "removed": ["b@x.example"],
            "googleGroups": ["a@x.example", "c@x.example"],
            "dryRun": false,
            "committed": true,
        })
    );
}

#[test]
fn testers_remove_is_exit_23_and_sends_no_put_when_it_would_ask_under_no_input() {
    // Arrange
    let home = testing(&["a@x.example"]);
    home.empty(204);
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "testers",
            "remove",
            "--track",
            "beta",
            "a@x.example",
            "--app",
            APP,
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Remove 1 Google Group from the testers of beta?"),
        "{}",
        ran.messages
    );
    assert!(replaced(&home).is_empty());
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/testers/beta"),
            format!("GET {EDITS}/e1"),
            format!("DELETE {EDITS}/e1"),
        ],
        "the failed edit is read back, then deleted"
    );
}

#[test]
fn testers_remove_sends_no_put_when_dry_run() {
    // Arrange
    let home = testing(&["a@x.example", "b@x.example"]);
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "testers",
            "remove",
            "--track",
            "beta",
            "a@x.example",
            "b@x.example",
            "--app",
            APP,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), read_only());
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "removed": ["a@x.example", "b@x.example"],
            "googleGroups": [],
            "dryRun": true,
            "committed": false,
        })
    );
}

#[test]
fn testers_remove_sends_no_put_and_exits_0_when_the_user_declines() {
    // Arrange
    let home = testing(&["a@x.example"]);
    home.empty(204);
    // Act
    let ran = home.run_typing(
        &[
            "testers",
            "remove",
            "--track",
            "beta",
            "a@x.example",
            "--app",
            APP,
            "--json",
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), read_only());
    assert_eq!(ran.json()["committed"], json!(false));
    assert_eq!(ran.json()["removed"], json!(["a@x.example"]));
}

#[test]
fn testers_remove_replaces_the_groups_with_none_when_removing_the_last_one() {
    // Arrange
    let home = testing(&["a@x.example"]);
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "testers",
            "remove",
            "--track",
            "beta",
            "a@x.example",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(replaced(&home), [json!({"googleGroups": []})]);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/testers/beta"),
            format!("PUT {EDITS}/e1/testers/beta"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
}

#[test]
fn testers_add_and_remove_send_back_the_fields_the_pin_does_not_list_when_google_has_them() {
    // Arrange
    let read = json!({
        "googleGroups": ["a@x.example", "b@x.example"],
        "newThing": {"kept": true},
    });
    let homes = [Home::new(&[]).with_play(), Home::new(&[]).with_play()];
    for home in &homes {
        home.edit("e1");
        home.answer(200, read.clone());
        home.answer(200, json!({}));
        home.answer(200, json!({"id": "e1"}));
    }
    // Act
    let added = run(
        &homes[0],
        &[
            "testers",
            "add",
            "--track",
            "beta",
            "c@x.example",
            "--app",
            APP,
        ],
    );
    let removed = run(
        &homes[1],
        &[
            "--yes",
            "testers",
            "remove",
            "--track",
            "beta",
            "a@x.example",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(added.code, 0, "{}", added.messages);
    assert_eq!(removed.code, 0, "{}", removed.messages);
    assert_eq!(
        replaced(&homes[0]),
        [json!({
            "googleGroups": ["a@x.example", "b@x.example", "c@x.example"],
            "newThing": {"kept": true},
        })]
    );
    assert_eq!(
        replaced(&homes[1]),
        [json!({"googleGroups": ["b@x.example"], "newThing": {"kept": true}})]
    );
}

#[test]
fn testers_commands_are_a_usage_error_and_send_nothing_when_the_track_would_move_the_path() {
    // Arrange
    let commands: [&[&str]; 3] = [
        &["testers", "list", "--track", ".."],
        &["testers", "add", "--track", ".", "a@x.example"],
        &["--yes", "testers", "remove", "--track", "", "a@x.example"],
    ];
    // Act
    let ran: Vec<(u8, String, usize)> = commands
        .iter()
        .map(|command| {
            let home = Home::new(&[]).with_play();
            let mut args = command.to_vec();
            args.extend(["--app", APP]);
            let ran = run(&home, &args);
            (
                ran.code,
                ran.messages.trim_end().to_owned(),
                home.transport.sent().len(),
            )
        })
        .collect();
    // Assert
    let refusal = (
        64,
        "[usage] the track given is empty, \".\" or \"..\" — give the real track".to_owned(),
        0,
    );
    assert_eq!(ran, [refusal.clone(), refusal.clone(), refusal]);
}

#[test]
fn testers_list_and_add_are_exit_23_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 2] = [
        &["testers", "list", "--track", "internal", "--app", APP],
        &[
            "testers",
            "add",
            "--track",
            "internal",
            "g@x.example",
            "--app",
            APP,
        ],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

/// A Console whose app `com.example.app` has the track beta tested by the lists `on_beta`, and
/// whose developer has the lists `QA team` and `License testers`; the tracks read answers
/// `after` the second time, as the read-back.
fn console_with(on_beta: &[&str], after: &[&str]) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    for lists in [on_beta, after] {
        console.answer(
            "/tracks",
            answers::tracks(&[answers::track(BETA, "beta", lists, &["BR"], false)]),
        );
    }
    console.answer(
        "emaillists",
        answers::email_lists(
            DEV,
            &[
                (QA, "QA team", &["a@example.com"]),
                (LICENSE, "License testers", &["c@example.com"]),
            ],
        ),
    );
    console
}

/// `testers <verb> --track beta`, then `extra`, for the app and developer.
fn change(home: &Home, verb: &str, extra: &[&str]) -> Ran {
    let mut args = vec![
        "testers",
        verb,
        "--track",
        "beta",
        "--app",
        APP,
        "--developer",
        DEV,
    ];
    args.extend_from_slice(extra);
    run(home, &args)
}

#[test]
fn add_reads_back_the_list_on_the_track_when_a_list_is_added() {
    // Arrange
    let console = console_with(&[QA], &[QA, LICENSE]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = change(&home, "add", &["--list", "License testers", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Read(format!("v1/developers/{DEV}/appSummaries?pageSize=500")),
            ConsoleAction::Read(format!("v1/developers/{DEV}/apps/{CONSOLE_APP}/tracks")),
            ConsoleAction::Read(format!("v1/developers/{DEV}/emaillists")),
            ConsoleAction::Open(format!("app/{CONSOLE_APP}/tracks/{BETA}?tab=testers")),
            ConsoleAction::WaitFor("email list table"),
            ConsoleAction::CheckLabelled("email list checkbox", "License testers".to_owned(), true),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(format!("v1/developers/{DEV}/apps/{CONSOLE_APP}/tracks")),
        ]
    );
    assert!(home.calls().is_empty(), "no API call: {:?}", home.calls());
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "dryRun": false,
            "emailLists": {
                "added": ["License testers"],
                "lists": ["QA team", "License testers"],
                "saved": true,
            },
        })
    );
}

#[test]
fn add_refuses_with_26_when_the_track_does_not_show_the_list_after_the_save() {
    // Arrange
    let console = console_with(&[QA], &[QA]);
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = change(&home, "add", &["--list", "License testers"]);
    // Assert
    assert_eq!(ran.code, 26, "{}", ran.messages);
    assert!(
        ran.messages.contains("Set the email lists that test beta"),
        "{}",
        ran.messages
    );
}

#[test]
fn add_mixes_lists_and_groups_when_both_are_given() {
    // Arrange
    let console = console_with(&[], &[LICENSE]);
    let home = testing(&["a@x.example"]).with_console(console.clone());
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = change(
        &home,
        "add",
        &["c@x.example", "--list", "License testers", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        replaced(&home),
        [json!({"googleGroups": ["a@x.example", "c@x.example"]})]
    );
    assert!(
        console.actions().contains(&ConsoleAction::CheckLabelled(
            "email list checkbox",
            "License testers".to_owned(),
            true
        )),
        "{:?}",
        console.actions()
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "added": ["c@x.example"],
            "googleGroups": ["a@x.example", "c@x.example"],
            "dryRun": false,
            "committed": true,
            "emailLists": {
                "added": ["License testers"],
                "lists": ["License testers"],
                "saved": true,
            },
        })
    );
}

#[test]
fn add_with_a_list_opens_no_form_when_dry_run() {
    // Arrange
    let console = console_with(&[QA], &[QA]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = change(&home, "add", &["--list", "License testers", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Would add 1 email list to the testers of beta.\n");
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
fn add_refuses_naming_the_list_when_the_developer_has_no_list_by_that_name() {
    // Arrange
    let console = console_with(&[], &[]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = change(&home, "add", &["--list", "Nobody"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("developer 1111111111111111111 has no email list named Nobody"),
        "{}",
        ran.messages
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn remove_unticks_the_list_after_confirming_when_a_list_is_removed() {
    // Arrange
    let console = console_with(&[QA, LICENSE], &[LICENSE]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = change(&home, "remove", &["--list", "QA team", "--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console.actions().contains(&ConsoleAction::CheckLabelled(
            "email list checkbox",
            "QA team".to_owned(),
            false
        )),
        "{:?}",
        console.actions()
    );
    assert_eq!(ran.out, "Removed 1 email list from the testers of beta.\n");
}

#[test]
fn remove_is_exit_23_and_opens_no_form_when_it_would_ask_under_no_input() {
    // Arrange
    let console = console_with(&[QA], &[]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "testers",
            "remove",
            "--track",
            "beta",
            "--list",
            "QA team",
            "--app",
            APP,
            "--developer",
            DEV,
        ],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn add_refuses_with_usage_when_neither_a_group_nor_a_list_is_given() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = change(&home, "add", &[]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
}

#[test]
fn add_commits_no_group_when_a_list_given_with_it_is_unknown() {
    // Arrange
    let console = console_with(&[], &[]);
    let home = testing(&["a@x.example"]).with_console(console);
    // Act
    let ran = change(&home, "add", &["c@x.example", "--list", "QA tem"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.calls().is_empty(), "no API call: {:?}", home.calls());
}

#[test]
fn add_commits_no_group_when_lists_are_given_without_a_session() {
    // Arrange
    let home = testing(&["a@x.example"]);
    // Act
    let ran = change(&home, "add", &["c@x.example", "--list", "QA team"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(home.calls().is_empty(), "no API call: {:?}", home.calls());
}

#[test]
fn add_names_the_groups_that_landed_when_the_list_write_fails_after_them() {
    // Arrange
    let console = console_with(&[], &[]);
    let home = testing(&["a@x.example"]).with_console(console);
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = change(
        &home,
        "add",
        &["c@x.example", "--list", "License testers", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 26, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[web] the Google Group c@x.example was added to the testers of beta, but the email lists of the track: sent"
        ),
        "{}",
        ran.messages
    );
    let document = ran.json();
    assert_eq!(document["added"], json!(["c@x.example"]));
    assert_eq!(document["committed"], true);
    assert_eq!(document["emailLists"]["saved"], false);
    assert_eq!(document["emailLists"]["failed"], true);
}

const UPGRADED: &str = "The alpha track has been upgraded to use open or closed testing; switch back to communities-based testing before using the API for this track.";

/// The text a run printed when Google refuses the `testers.update` of an upgraded track.
fn refused(args: &[&str]) -> Ran {
    // Arrange
    let home = testing(&["old@example.com"]);
    home.answer(
        403,
        json!({"error": {"code": 403, "message": UPGRADED, "status": "PERMISSION_DENIED"}}),
    );
    home.empty(204);
    // Act
    run(&home, args)
}

#[test]
fn testers_add_names_the_closed_testing_refusal_when_google_refuses_an_upgraded_track() {
    // Arrange
    let args = [
        "testers",
        "add",
        "--track",
        "beta",
        "new@example.com",
        "--app",
        APP,
    ];
    // Act
    let ran = refused(&args);
    // Assert
    assert_eq!(ran.code, 20);
    assert_eq!(
        ran.messages.trim_end(),
        "[testers] beta uses Play Console's closed testing, whose testers the API cannot change \
         \u{2014} add the group in Play Console under Test and release \u{2192} Closed testing \u{2192} beta \u{2192} Testers"
    );
}

#[test]
fn testers_remove_names_the_closed_testing_refusal_when_google_refuses_an_upgraded_track() {
    // Arrange
    let args = [
        "testers",
        "remove",
        "--track",
        "beta",
        "old@example.com",
        "--app",
        APP,
        "--yes",
    ];
    // Act
    let ran = refused(&args);
    // Assert
    assert_eq!(ran.code, 20);
    assert!(
        ran.messages
            .starts_with("[testers] beta uses Play Console's closed testing")
    );
}

#[test]
fn testers_list_names_the_closed_testing_refusal_when_google_refuses_the_read() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        403,
        json!({"error": {"code": 403, "message": UPGRADED, "status": "PERMISSION_DENIED"}}),
    );
    home.empty(204);
    // Act
    let ran = run(&home, &["testers", "list", "--track", "beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20);
    assert!(
        ran.messages
            .starts_with("[testers] beta uses Play Console's closed testing")
    );
}

#[test]
fn testers_list_warns_the_api_may_not_see_the_testers_when_no_group_is_found() {
    // Arrange
    let home = testing(&[]);
    home.empty(204);
    // Act
    let ran = run(&home, &["testers", "list", "--track", "beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0);
    assert!(
        ran.out.contains("closed testing in Play Console"),
        "{}",
        ran.out
    );
}
