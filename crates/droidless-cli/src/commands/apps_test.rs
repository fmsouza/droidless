use droidless_console::ScriptedConsole;
use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const SEARCH: &str = "/v1beta1/apps:search?pageSize=1000";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

/// A home whose edit `e1` holds the details `current`.
fn details(current: Value) -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, current);
    home
}

/// The JSON body of the one `PATCH` sent, if any.
fn patched(home: &Home) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Patch)
        .map(|request| match &request.body {
            Body::Json(value) => value.clone(),
            other => panic!("not a JSON body: {other:?}"),
        })
        .collect()
}

#[test]
fn apps_list_lists_every_app_when_reporting_answers_two_pages() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({
            "apps": [{"name": "apps/com.example.b", "packageName": "com.example.b", "displayName": "B"}],
            "nextPageToken": "n2",
        }),
    );
    home.answer(200, json!({"apps": [{"packageName": "com.example.a"}]}));
    // Act
    let ran = run(&home, &["apps", "list", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"apps": [
            {"packageName": "com.example.a", "displayName": null},
            {"packageName": "com.example.b", "displayName": "B"},
        ]})
    );
    assert_eq!(
        home.calls(),
        [SEARCH.to_owned(), format!("{SEARCH}&pageToken=n2")].map(|path| format!("GET {path}"))
    );
}

#[test]
fn apps_list_prints_a_line_an_app_when_the_output_is_for_a_person() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"apps": [
            {"packageName": "com.example.b", "displayName": "B"},
            {"packageName": "com.example.a"},
        ]}),
    );
    // Act
    let ran = run(&home, &["apps", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "com.example.a\ncom.example.b  B\n");
}

#[test]
fn apps_list_says_no_apps_were_found_when_the_account_sees_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["apps", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "No apps found.\n");
}

#[test]
fn apps_list_points_at_the_cloud_bootstrap_when_the_reporting_api_is_disabled() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {
            "code": 403,
            "status": "PERMISSION_DENIED",
            "message": "Google Play Developer Reporting API has not been used in project 1",
            "details": [{
                "@type": "type.googleapis.com/google.rpc.ErrorInfo",
                "reason": "SERVICE_DISABLED",
            }],
        }}),
    );
    // Act
    let ran = run(&home, &["apps", "list"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.trim_end().ends_with(
            " — the API is not enabled in the Cloud project; run droidless cloud bootstrap"
        ),
        "{}",
        ran.messages
    );
    assert!(ran.out.is_empty());
}

#[test]
fn apps_show_reads_the_details_and_deletes_the_edit_when_asked() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example", "defaultLanguage": "en-US"}));
    home.empty(204);
    // Act
    let ran = run(&home, &["apps", "show", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "details": {"contactEmail": "a@x.example", "defaultLanguage": "en-US"},
        })
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/details"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
}

#[test]
fn apps_show_prints_each_detail_on_a_line_when_the_output_is_for_a_person() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example", "defaultLanguage": "en-US"}));
    home.empty(204);
    // Act
    let ran = run(&home, &["apps", "show", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "com.example.app\n\
         \x20 email             a@x.example\n\
         \x20 website           (not set)\n\
         \x20 phone             (not set)\n\
         \x20 default language  en-US\n"
    );
}

#[test]
fn apps_update_patches_only_the_changed_detail_and_commits_when_the_email_changes() {
    // Arrange
    let home =
        details(json!({"contactEmail": "a@x.example", "contactWebsite": "https://x.example"}));
    home.answer(
        200,
        json!({"contactEmail": "b@x.example", "contactWebsite": "https://x.example"}),
    );
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "b@x.example",
            "--website",
            "https://x.example",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/details"),
            format!("PATCH {EDITS}/e1/details"),
            format!("POST {EDITS}/e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW"),
        ]
    );
    assert_eq!(patched(&home), [json!({"contactEmail": "b@x.example"})]);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "changes": [{"field": "contactEmail", "from": "a@x.example", "to": "b@x.example"}],
            "dryRun": false,
            "committed": true,
        })
    );
}

#[test]
fn apps_update_names_each_change_when_the_output_is_for_a_person() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "b@x.example",
            "--phone",
            "+1 555 0100",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Changed com.example.app:\n\
         \x20 email: a@x.example -> b@x.example\n\
         \x20 phone: (not set) -> +1 555 0100\n"
    );
}

#[test]
fn apps_update_commits_nothing_when_the_details_already_match() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "a@x.example",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/details"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "changes": [], "dryRun": false, "committed": false})
    );
}

#[test]
fn apps_update_says_nothing_to_change_when_the_details_already_match() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &["apps", "update", "--app", APP, "--email", "a@x.example"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Nothing to change.\n");
}

#[test]
fn apps_update_sends_no_change_when_dry_run() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "b@x.example",
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/details"),
            format!("DELETE {EDITS}/e1"),
        ],
        "only reads, and the edit's own insert and delete"
    );
    assert!(patched(&home).is_empty());
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "changes": [{"field": "contactEmail", "from": "a@x.example", "to": "b@x.example"}],
            "dryRun": true,
            "committed": false,
        })
    );
}

#[test]
fn apps_update_says_what_it_would_change_when_dry_run() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "b@x.example",
            "--dry-run",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Would change com.example.app:\n\x20 email: a@x.example -> b@x.example\n"
    );
    assert!(patched(&home).is_empty());
}

#[test]
fn apps_update_holds_review_and_cancels_when_both_options_are_given() {
    // Arrange
    let home = details(json!({"contactEmail": "a@x.example"}));
    home.answer(200, json!({"contactEmail": "b@x.example"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "update",
            "--app",
            APP,
            "--email",
            "b@x.example",
            "--hold-review",
            "--if-in-review",
            "cancel",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(
            format!(
                "POST {EDITS}/e1:commit?changesInReviewBehavior=CANCEL_IN_REVIEW_AND_SUBMIT&\
                 changesNotSentForReview=true"
            )
            .as_str()
        )
    );
}

#[test]
fn apps_update_is_a_usage_error_when_no_detail_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["apps", "update", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] give at least one of --email, --website, --phone, --default-language — name the \
         detail to change"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn apps_commands_send_nothing_when_the_package_name_is_not_one() {
    // Arrange
    let commands: [&[&str]; 2] = [
        &["apps", "show", "--app", ".."],
        &["apps", "update", "--app", "..", "--email", "b@x.example"],
    ];
    // Act
    let ran: Vec<(u8, usize)> = commands
        .iter()
        .map(|args| {
            let home = Home::new(&[]).with_play();
            let ran = run(&home, args);
            (ran.code, home.transport.sent().len())
        })
        .collect();
    // Assert
    assert_eq!(ran, [(64, 0), (64, 0)]);
}

#[test]
fn apps_commands_are_exit_23_and_send_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 3] = [
        &["apps", "list"],
        &["apps", "show", "--app", APP],
        &["apps", "update", "--app", APP, "--email", "a@x.example"],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

#[test]
fn apps_list_shows_console_ids_when_web_is_given() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    let answer = json!({"1": [
        {"1": {"1": {"1": DEV}, "2": {"1": "3333333333333333333"}}, "2": "B", "5": "com.example.b"},
        {"1": {"1": {"1": DEV}, "2": {"1": CONSOLE_APP}}, "2": "A", "5": "com.example.a"},
    ]});
    console.answer("appSummaries", answer.clone());
    console.answer("appSummaries", answer);
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = run(&home, &["apps", "list", "--web", "--developer", DEV]);
    let json = run(
        &home,
        &["apps", "list", "--web", "--developer", DEV, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!("com.example.a  {CONSOLE_APP}  A\ncom.example.b  3333333333333333333  B\n")
    );
    assert_eq!(json.code, 0, "{}", json.messages);
    assert_eq!(
        json.json()["apps"][0],
        json!({"packageName": "com.example.a", "appId": CONSOLE_APP, "name": "A"})
    );
}

/// The Console's app summary of the new app, `A`.
fn created() -> Value {
    json!({"1": [
        {"1": {"1": {"1": DEV}, "2": {"1": CONSOLE_APP}}, "2": "A", "5": APP, "16": "en-US"},
    ]})
}

/// `apps create` for `A` with every declaration accepted, and `extra` after it.
fn create(home: &Home, extra: &[&str]) -> Ran {
    let mut args = vec![
        "apps",
        "create",
        "--developer",
        DEV,
        "--name",
        "A",
        "--package",
        APP,
        "--language",
        "pt-BR",
        "--accept",
        "developer-policies,play-app-signing,export-laws",
    ];
    args.extend_from_slice(extra);
    run(home, &args)
}

/// `create`'s arguments, without `--yes`, at a terminal where the user types `typed`.
fn create_typing(home: &Home, extra: &[&str], typed: &str) -> Ran {
    let mut args = vec![
        "apps",
        "create",
        "--developer",
        DEV,
        "--name",
        "A",
        "--package",
        APP,
        "--language",
        "pt-BR",
        "--accept",
        "developer-policies",
        "--accept",
        "export-laws",
    ];
    args.extend_from_slice(extra);
    home.run_typing(&args, true, typed)
}

/// Whether the Console was asked to press the Create app button.
fn pressed_create(console: &ScriptedConsole) -> bool {
    console
        .actions()
        .contains(&droidless_console::ConsoleAction::Press(
            "Create app button",
        ))
}

#[test]
fn create_sets_the_language_through_the_api_when_the_form_cannot() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", created());
    console.answer("appSummaries", created());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"defaultLanguage": "pt-BR"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = create(&home, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console
            .actions()
            .iter()
            .all(|action| !format!("{action:?}").contains("language")),
        "{:?}",
        console.actions()
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/details"),
            format!("PATCH {EDITS}/e1/details"),
            format!("POST {EDITS}/e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW"),
        ]
    );
    assert_eq!(patched(&home), [json!({"defaultLanguage": "pt-BR"})]);
    let document = ran.json();
    assert_eq!(document["appId"], CONSOLE_APP);
    assert_eq!(document["packageName"], APP);
    assert_eq!(document["defaultLanguage"], "pt-BR");
    assert_eq!(document["notAsked"], json!(["play-app-signing"]));
    assert_eq!(document["dryRun"], false);
}

#[test]
fn apps_create_prints_the_console_app_id_when_the_app_is_created() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", created());
    console.answer("appSummaries", created());
    let home = Home::new(&[]).with_play().with_console(console);
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "pt-BR"}));
    home.empty(204);
    // Act
    let ran = create(&home, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("Created {APP} as Console app {CONSOLE_APP}")),
        "{}",
        ran.out
    );
    assert!(
        ran.messages
            .contains("--accept play-app-signing: not asked by the Console"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("https://play.google/developer-content-policy/"),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PATCH ")));
}

#[test]
fn write_does_nothing_when_dry_run() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    // Act
    let ran = create(&home, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console.actions().iter().all(|action| matches!(
            action,
            droidless_console::ConsoleAction::Read(_) | droidless_console::ConsoleAction::Open(_)
        )),
        "{:?}",
        console.actions()
    );
    assert!(home.calls().is_empty(), "{:?}", home.calls());
    assert_eq!(ran.json()["dryRun"], true);
}

#[test]
fn apps_create_names_the_new_app_when_the_language_cannot_be_set() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", created());
    console.answer("appSummaries", created());
    let home = Home::new(&[]).with_play().with_console(console);
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    // Act
    let ran = create(&home, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "created {APP} as Console app {CONSOLE_APP}, but its default language was not set"
        )),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains(&format!(
            "droidless apps update --app {APP} --default-language pt-BR"
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn apps_create_is_exit_24_with_the_checklist_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = create(&home, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(ran.messages.contains("Create the app"), "{}", ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn apps_create_is_a_usage_error_when_the_package_is_not_one() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = run(
        &home,
        &[
            "apps",
            "create",
            "--developer",
            DEV,
            "--name",
            "A",
            "--package",
            "app",
            "--language",
            "en-US",
            "--accept",
            "developer-policies,export-laws",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(console.actions().is_empty());
}

#[test]
fn apps_create_asks_and_creates_when_the_answer_is_yes() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", created());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "pt-BR"}));
    home.empty(204);
    // Act
    let ran = create_typing(&home, &[], "y\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Create app A ({APP}) on developer {DEV}? Play Console apps cannot be deleted."
        )),
        "{}",
        ran.messages
    );
    let link = ran
        .messages
        .find("https://play.google/developer-content-policy/")
        .unwrap();
    let question = ran.messages.find("Create app A").unwrap();
    assert!(link < question, "{}", ran.messages);
    assert!(pressed_create(&console));
}

#[test]
fn apps_create_creates_nothing_when_the_answer_is_no() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    // Act
    let ran = create_typing(&home, &[], "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("Nothing was created."), "{}", ran.out);
    assert!(!pressed_create(&console), "{:?}", console.actions());
    assert!(home.calls().is_empty(), "{:?}", home.calls());
}

#[test]
fn apps_create_is_a_usage_error_when_no_input_is_set_without_yes() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    // Act
    let ran = create_typing(&home, &["--no-input"], "");
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.contains("--yes"), "{}", ran.messages);
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}
