use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";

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
         Email lists of testers are kept in Play Console only; droidless cannot read them.\n"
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
