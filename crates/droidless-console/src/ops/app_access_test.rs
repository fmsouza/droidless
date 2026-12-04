use droidless_core::{Error, Secret, Stage};
use droidless_manifest::Login;

use super::*;
use crate::ops::encode::{answer, bytes, number, text};
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "testingCredentials:startupData";
const READ_PATH: &str = "v1/developers/apps/appContent/testingCredentials:startupData";
/// A stand-in for the password the Console holds in plain text; no real one is ever written.
const HELD_PASSWORD: &str = "placeholder-held-password";

/// A login as the page data holds it: `2` username, `3` the password, `4` instructions, `5`
/// name, `6` 1.
fn login_bytes(name: &str, username: &str, instructions: &str) -> Vec<u8> {
    [
        text(2, username),
        text(3, HELD_PASSWORD),
        text(4, instructions),
        text(5, name),
        number(6, 1),
    ]
    .concat()
}

/// The page data: field 1 holding `1.1` restricted, `1.2` each login, `1.3` 1.
fn page_data(restricted: bool, logins: &[Vec<u8>]) -> Vec<u8> {
    let mut inner = if restricted { number(1, 1) } else { Vec::new() };
    for login in logins {
        inner.extend(bytes(2, login));
    }
    inner.extend(number(3, 1));
    bytes(1, &inner)
}

fn reviewer() -> Vec<u8> {
    login_bytes(
        "Reviewer",
        "review@example.com",
        "Sign in with these details.",
    )
}

fn login(name: &str, username: &str, instructions: &str) -> ReviewerLogin {
    ReviewerLogin {
        name: name.to_owned(),
        username: username.to_owned(),
        instructions: instructions.to_owned(),
        password: None,
    }
}

fn held_reviewer() -> ReviewerLogin {
    login(
        "Reviewer",
        "review@example.com",
        "Sign in with these details.",
    )
}

fn new_tester() -> ReviewerLogin {
    ReviewerLogin {
        password: Some(Secret::from(String::from("placeholder-new-password"))),
        ..login("Tester", "tester@example.com", "Use the demo account.")
    }
}

fn read(payload: &[u8]) -> droidless_core::Result<Option<Access>> {
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(STARTUP_TYPE, payload));
    AppAccess.read(&mut console, APP)
}

fn declared(logins: &[(&str, &str, Option<&str>)]) -> droidless_manifest::AppAccess {
    droidless_manifest::AppAccess {
        restricted: true,
        logins: logins
            .iter()
            .map(|(name, username, entry)| Login {
                name: (*name).to_owned(),
                username: (*username).to_owned(),
                password_entry: entry.map(str::to_owned),
                instructions: String::from("Sign in with these details."),
            })
            .collect(),
    }
}

#[test]
fn read_parses_the_logins_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let payload = page_data(true, &[reviewer()]);
    // Act
    let access = read(&payload);
    // Assert
    let access = access.unwrap().unwrap();
    assert!(access.restricted);
    assert_eq!(access.logins, [held_reviewer()]);
    assert_eq!(access.logins[0].name, "Reviewer");
    assert_eq!(access.logins[0].instructions, "Sign in with these details.");
}

#[test]
fn read_leaves_the_password_out_when_the_console_holds_one() {
    // Arrange
    let payload = page_data(true, &[reviewer()]);
    // Act
    let access = read(&payload).unwrap().unwrap();
    // Assert
    assert!(access.logins[0].password.is_none());
    assert!(!format!("{access:?}").contains(HELD_PASSWORD), "{access:?}");
}

#[test]
fn read_is_not_restricted_when_field_1_1_is_absent() {
    // Arrange
    let payload = page_data(false, &[]);
    // Act
    let access = read(&payload);
    // Assert
    let access = access.unwrap().unwrap();
    assert!(!access.restricted);
    assert!(access.logins.is_empty());
}

#[test]
fn read_is_unanswered_when_the_page_data_holds_no_access() {
    // Arrange
    let payload = Vec::new();
    // Act
    let access = read(&payload);
    // Assert
    assert_eq!(access.unwrap(), None);
}

#[test]
fn read_refuses_with_25_when_a_login_lacks_its_username() {
    // Arrange
    let nameless = [text(3, HELD_PASSWORD), text(5, "Reviewer")].concat();
    let payload = page_data(true, &[nameless]);
    // Act
    let error = read(&payload).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
    assert!(error.cause().contains("username"), "{}", error.cause());
    assert!(!error.to_string().contains(HELD_PASSWORD), "{error}");
}

#[test]
fn read_refuses_with_25_when_restricted_is_neither_0_nor_1() {
    // Arrange
    let payload = bytes(1, &number(1, 2));
    // Act
    let error = read(&payload).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
}

#[test]
fn write_picks_restricted_and_saves_when_only_the_restriction_changes() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: true,
        logins: vec![held_reviewer()],
    });
    console.answer(READ, answer(STARTUP_TYPE, &page_data(true, &[reviewer()])));
    // Act
    let written = write_verified(&AppAccess, &mut console, APP, &want);
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/testing-credentials")),
            ConsoleAction::WaitFor("restricted access radio"),
            ConsoleAction::Check("restricted access radio", true),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(READ_PATH.to_owned()),
        ]
    );
}

#[test]
fn write_fills_the_password_as_a_secret_when_a_login_is_new() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: true,
        logins: vec![new_tester()],
    });
    // Act
    AppAccess.write(&mut console, APP, &want).unwrap();
    // Assert
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/testing-credentials")),
            ConsoleAction::WaitFor("restricted access radio"),
            ConsoleAction::Check("restricted access radio", true),
            ConsoleAction::WaitFor("add login button"),
            ConsoleAction::Press("add login button"),
            ConsoleAction::WaitFor("login name field"),
            ConsoleAction::Fill("login name field", "Tester".into()),
            ConsoleAction::Fill("login username field", "tester@example.com".into()),
            ConsoleAction::FillHidden("login password field"),
            ConsoleAction::Fill("login instructions field", "Use the demo account.".into()),
            ConsoleAction::Press("login apply button"),
            ConsoleAction::WaitGone("login name field"),
            ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn write_waits_for_add_and_for_the_overlay_to_go_when_two_logins_are_new() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let second = ReviewerLogin {
        password: Some(Secret::from(String::from("placeholder-other-password"))),
        ..login("Other", "other@example.com", "Use the second account.")
    };
    let want = Some(Access {
        restricted: true,
        logins: vec![new_tester(), second],
    });
    // Act
    AppAccess.write(&mut console, APP, &want).unwrap();
    // Assert
    let waits: Vec<ConsoleAction> = console
        .actions()
        .into_iter()
        .filter(|action| {
            matches!(
                action,
                ConsoleAction::WaitFor("add login button")
                    | ConsoleAction::Press(
                        "add login button" | "login apply button" | "Save button"
                    )
                    | ConsoleAction::WaitGone(_)
            )
        })
        .collect();
    assert_eq!(
        waits,
        [
            ConsoleAction::WaitFor("add login button"),
            ConsoleAction::Press("add login button"),
            ConsoleAction::Press("login apply button"),
            ConsoleAction::WaitGone("login name field"),
            ConsoleAction::WaitFor("add login button"),
            ConsoleAction::Press("add login button"),
            ConsoleAction::Press("login apply button"),
            ConsoleAction::WaitGone("login name field"),
            ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn write_skips_the_password_when_the_login_is_unchanged() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: true,
        logins: vec![held_reviewer(), new_tester()],
    });
    // Act
    AppAccess.write(&mut console, APP, &want).unwrap();
    // Assert
    let actions = console.actions();
    let hidden = actions
        .iter()
        .filter(|action| matches!(action, ConsoleAction::FillHidden(_)))
        .count();
    assert_eq!(hidden, 1, "{actions:?}");
    assert!(
        !actions.contains(&ConsoleAction::Fill(
            "login username field",
            "review@example.com".into()
        )),
        "{actions:?}"
    );
}

#[test]
fn write_ticks_no_instructions_when_a_new_login_has_none() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: true,
        logins: vec![ReviewerLogin {
            instructions: String::new(),
            ..new_tester()
        }],
    });
    // Act
    AppAccess.write(&mut console, APP, &want).unwrap();
    // Assert
    let actions = console.actions();
    assert!(
        actions.contains(&ConsoleAction::Check(
            "no instructions needed checkbox",
            true
        )),
        "{actions:?}"
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, ConsoleAction::Fill("login instructions field", _))),
        "{actions:?}"
    );
}

#[test]
fn write_picks_unrestricted_when_access_is_open() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: false,
        logins: Vec::new(),
    });
    // Act
    AppAccess.write(&mut console, APP, &want).unwrap();
    // Assert
    assert_eq!(
        console.actions()[1..],
        [
            ConsoleAction::WaitFor("unrestricted access radio"),
            ConsoleAction::Check("unrestricted access radio", true),
            ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn write_refuses_with_the_checklist_when_new_logins_come_without_restriction() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Some(Access {
        restricted: false,
        logins: vec![new_tester()],
    });
    // Act
    let error = AppAccess.write(&mut console, APP, &want).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(
        error
            .fix()
            .unwrap()
            .starts_with("Give the reviewers access:"),
        "{error}"
    );
    assert!(console.actions().is_empty());
}

#[test]
fn resolve_refuses_when_a_new_login_has_no_password() {
    // Arrange
    let declared = declared(&[("Tester", "tester@example.com", Some("TESTER_PASSWORD"))]);
    let mut asked = Vec::new();
    let mut lookup = |entry: &str| -> droidless_core::Result<Option<Secret>> {
        asked.push(entry.to_owned());
        Ok(None)
    };
    // Act
    let error = AppAccess.resolve(&declared, None, &mut lookup).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(error.cause(), "the reviewer login Tester has no password");
    assert_eq!(
        error.fix(),
        Some("droidless secrets import TESTER_PASSWORD, or set it in the environment")
    );
    assert_eq!(asked, ["TESTER_PASSWORD"]);
}

#[test]
fn resolve_asks_only_for_the_new_logins_when_some_are_held() {
    // Arrange
    let declared = declared(&[
        ("Reviewer", "review@example.com", None),
        ("Tester", "tester@example.com", None),
    ]);
    let held = Access {
        restricted: true,
        logins: vec![held_reviewer()],
    };
    let mut asked = Vec::new();
    let mut lookup = |entry: &str| -> droidless_core::Result<Option<Secret>> {
        asked.push(entry.to_owned());
        Ok(Some(Secret::from(String::from("placeholder-new-password"))))
    };
    // Act
    let want = AppAccess
        .resolve(&declared, Some(&held), &mut lookup)
        .unwrap();
    // Assert
    assert_eq!(asked, ["DROIDLESS_DEMO_PASSWORD"]);
    assert!(want.logins[0].password.is_none());
    assert!(want.logins[1].password.is_some());
    assert!(want.restricted);
}

#[test]
fn resolve_passes_the_lookup_error_on_when_the_store_fails() {
    // Arrange
    let declared = declared(&[("Tester", "tester@example.com", None)]);
    let mut lookup = |_: &str| -> droidless_core::Result<Option<Secret>> {
        Err(Error::new(Stage::Config, "the store is locked").with_fix("unlock it"))
    };
    // Act
    let error = AppAccess.resolve(&declared, None, &mut lookup).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the store is locked");
}

#[test]
fn writes_is_true_only_when_no_held_login_changes_or_goes_when_asked() {
    // Arrange
    let held = Access {
        restricted: true,
        logins: vec![held_reviewer()],
    };
    let with = |logins: Vec<ReviewerLogin>, restricted: bool| Access { restricted, logins };
    let changed = login("Reviewer", "review@example.com", "Other words.");
    let cases = [
        (with(vec![held_reviewer(), new_tester()], true), false, true),
        (with(vec![held_reviewer()], false), false, false),
        (with(Vec::new(), true), false, false),
        (with(vec![changed], true), false, false),
        (with(vec![held_reviewer(), new_tester()], true), true, false),
    ];
    // Act / Assert
    for (want, resend, expected) in cases {
        assert_eq!(
            AppAccess.writes(Some(&held), &want, resend),
            expected,
            "{want:?} resend {resend}"
        );
    }
}

#[test]
fn writes_is_true_when_nothing_is_held_and_access_is_open() {
    // Arrange
    let want = Access {
        restricted: false,
        logins: Vec::new(),
    };
    // Act
    let writes = AppAccess.writes(None, &want, true);
    // Assert
    assert!(writes);
}

#[test]
fn debug_redacts_the_password_when_a_login_holds_one() {
    // Arrange
    let tester = new_tester();
    // Act
    let shown = format!("{tester:?}");
    // Assert
    assert!(!shown.contains("placeholder-new-password"), "{shown}");
    assert!(shown.contains("<redacted>"), "{shown}");
}

#[test]
fn eq_ignores_the_password_and_the_order_when_the_logins_match() {
    // Arrange
    let sent = Access {
        restricted: true,
        logins: vec![new_tester(), held_reviewer()],
    };
    let read_back = Access {
        restricted: true,
        logins: vec![
            held_reviewer(),
            login("Tester", "tester@example.com", "Use the demo account."),
        ],
    };
    // Act
    let equal = sent == read_back;
    // Assert
    assert!(equal);
}

#[test]
fn access_declared_has_no_passwords_when_built_from_app_yml() {
    // Arrange
    let declared = declared(&[("Reviewer", "review@example.com", None)]);
    // Act
    let access = Access::declared(&declared);
    // Assert
    assert_eq!(access.logins, [held_reviewer()]);
    assert!(access.logins[0].password.is_none());
}
