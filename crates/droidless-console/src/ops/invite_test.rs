use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const OTHER_APP: &str = "3333333333333333333";
const ACCOUNT: &str = "droidless@example-project.iam.gserviceaccount.com";
const PACKAGE: &str = "com.example.app";
const READ: &str = "/users";

/// The recorded answer: the owner, the API account with permissions for two apps, and a tester
/// with permissions for the other app only.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/users.json")).unwrap()
}

fn invite(email: &str) -> InviteAccount {
    InviteAccount::new(email, PACKAGE)
}

/// The users answer once `ACCOUNT` holds permissions for `apps`.
fn listed_for(apps: &[&str]) -> Value {
    let apps: Vec<Value> = apps
        .iter()
        .map(|app| json!({"1": {"1": app}, "2": [4]}))
        .collect();
    json!({"1": [{"1": "owner@example.com", "11": 1}, {"1": ACCOUNT, "3": 1, "6": apps}]})
}

#[test]
fn read_parses_the_invitation_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let held = invite(ACCOUNT).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(held, Invitation::ListedForTheApp);
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!("v1/developers/{DEV}/users"))]
    );
}

#[test]
fn read_sends_the_users_read_to_the_platform_host_when_it_reads() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let rpc = users_rpc(&console);
    let held = invite(ACCOUNT).read(&mut console, APP);
    // Assert
    assert!(held.is_ok());
    assert_eq!(rpc.host, Host::Platform);
    assert_eq!(rpc.method, "GET");
    assert_eq!(rpc.body, None);
}

#[test]
fn read_finds_the_account_without_the_app_when_it_holds_other_apps_only() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let held = invite("tester@example.com")
        .read(&mut console, APP)
        .unwrap();
    // Assert
    assert_eq!(held, Invitation::ListedWithoutTheApp);
}

#[test]
fn read_finds_the_account_without_case_when_the_address_is_spelled_otherwise() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let held = invite(&ACCOUNT.to_uppercase())
        .read(&mut console, APP)
        .unwrap();
    // Assert
    assert_eq!(held, Invitation::ListedForTheApp);
}

#[test]
fn read_finds_no_invitation_when_the_account_is_not_listed() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    console.answer(READ, json!({}));
    // Act
    let held = invite("new@example.com").read(&mut console, APP).unwrap();
    let empty = invite(ACCOUNT).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(held, Invitation::NotListed);
    assert_eq!(empty, Invitation::NotListed);
}

#[test]
fn read_refuses_with_25_when_a_user_lacks_its_address() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"3": 1, "6": []}]}));
    // Act
    let refused = invite(ACCOUNT).read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "a user of the Console's users answer lacks its address"
    );
}

#[test]
fn read_refuses_with_25_when_an_app_permission_lacks_its_app() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"1": ACCOUNT, "6": [{"2": [4]}]}]}));
    // Act
    let refused = invite(ACCOUNT).read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        format!("an app permission of {ACCOUNT} in the Console's users answer lacks its app")
    );
}

#[test]
fn read_refuses_with_25_when_the_users_are_not_a_list() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": {"1": ACCOUNT}}));
    // Act
    let refused = invite(ACCOUNT).read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the Console's users are not a list");
}

#[test]
fn write_fills_the_address_picks_the_app_and_ticks_each_permission_when_it_invites() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    invite(ACCOUNT)
        .write(&mut console, APP, &Invitation::ListedForTheApp)
        .unwrap();
    // Assert
    let mut expected = vec![
        ConsoleAction::Open("users-and-permissions/invite".to_owned()),
        ConsoleAction::WaitFor("invite email field"),
        ConsoleAction::Enter("invite email field", ACCOUNT.to_owned()),
        ConsoleAction::Press("add app button"),
        ConsoleAction::WaitFor("app search field"),
        ConsoleAction::Pick("app option", format!(", {PACKAGE}")),
        ConsoleAction::WaitFor(PERMISSIONS[0].name),
    ];
    expected.extend(
        PERMISSIONS
            .iter()
            .map(|permission| ConsoleAction::Check(permission.name, true)),
    );
    expected.push(ConsoleAction::Press("Invite button"));
    assert_eq!(console.actions(), expected);
}

#[test]
fn write_refuses_as_a_bug_when_asked_for_anything_but_the_app_listed() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let refused = invite(ACCOUNT)
        .write(&mut console, APP, &Invitation::NotListed)
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Run);
    assert!(console.actions().is_empty());
}

#[test]
fn write_verified_passes_when_the_read_back_lists_the_account_for_the_app() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, listed_for(&[OTHER_APP, APP]));
    // Act
    let written = write_verified(
        &invite(ACCOUNT),
        &mut console,
        APP,
        &Invitation::ListedForTheApp,
    );
    // Assert
    assert!(written.is_ok(), "{written:?}");
    let actions = console.actions();
    assert_eq!(
        actions[actions.len() - 2..],
        [
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(format!("v1/developers/{DEV}/users")),
        ]
    );
}

#[test]
fn write_verified_refuses_with_26_when_the_read_back_lacks_the_app() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, listed_for(&[OTHER_APP]));
    // Act
    let refused = write_verified(
        &invite(ACCOUNT),
        &mut console,
        APP,
        &Invitation::ListedForTheApp,
    )
    .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebWrite);
    assert_eq!(refused.exit_code(), 26);
    assert!(
        refused.cause().contains("ListedWithoutTheApp"),
        "{}",
        refused.cause()
    );
    assert!(
        refused
            .fix()
            .is_some_and(|fix| fix.contains("Invite the API account")),
        "{:?}",
        refused.fix()
    );
}

#[test]
fn permission_controls_tick_the_ruled_debug_ids_when_listed_in_order() {
    // Arrange
    let ruled = [
        "view-non-financial-data",
        "view-app-quality",
        "manage-draft-apps",
        "manage-orders",
        "manage-public-apks",
        "manage-track-apks",
        "manage-track-users",
        "manage-public-listing",
        "reply-to-reviews",
        "manage-app-content",
    ];
    // Act
    let selectors: Vec<&str> = PERMISSIONS
        .iter()
        .map(|permission| permission.selectors[0])
        .collect();
    // Assert
    assert_eq!(APP_PERMISSIONS, ruled);
    let expected: Vec<String> = ruled
        .iter()
        .map(|id| format!(r#"[debug-id="app-permission-can-{id}"]"#))
        .collect();
    assert_eq!(selectors, expected);
    assert!(PERMISSIONS.iter().all(|p| p.selectors.len() == 1));
}

#[test]
fn controls_are_the_form_s_own_when_probed() {
    // Arrange
    let op = invite(ACCOUNT);
    // Act
    let names: Vec<&str> = op.controls().iter().map(|control| control.name).collect();
    // Assert
    assert_eq!(
        names,
        ["invite email field", "add app button", "Invite button"]
    );
    assert_eq!(op.page(APP), "users-and-permissions/invite");
    assert_eq!(InviteAccount::ID, "web:invite");
}

#[test]
fn read_finds_account_wide_permissions_when_the_account_holds_5_and_no_entry_for_the_app() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"1": ACCOUNT, "5": [1, 2]}]}));
    console.answer(
        READ,
        json!({"1": [{"1": ACCOUNT, "5": [1], "6": [{"1": {"1": OTHER_APP}, "2": [4]}]}]}),
    );
    // Act
    let alone = invite(ACCOUNT).read(&mut console, APP).unwrap();
    let with_other = invite(ACCOUNT).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(alone, Invitation::ListedAccountWide);
    assert_eq!(with_other, Invitation::ListedAccountWide);
}

#[test]
fn read_finds_the_account_without_the_app_when_its_account_permissions_are_empty() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"1": ACCOUNT, "5": []}]}));
    // Act
    let held = invite(ACCOUNT).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(held, Invitation::ListedWithoutTheApp);
}

#[test]
fn read_refuses_with_25_when_the_account_permissions_are_not_a_list() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"1": ACCOUNT, "5": 1}]}));
    // Act
    let refused = invite(ACCOUNT).read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        format!(
            "the account permissions of {ACCOUNT} in the Console's users answer are not a list"
        )
    );
}

#[test]
fn read_before_create_finds_the_account_without_the_app_when_it_holds_other_apps() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    console.answer(READ, recorded());
    // Act
    let listed = invite(ACCOUNT).read_before_create(&mut console).unwrap();
    let absent = invite("new@example.com")
        .read_before_create(&mut console)
        .unwrap();
    // Assert
    assert_eq!(listed, Invitation::ListedWithoutTheApp);
    assert_eq!(absent, Invitation::NotListed);
}
