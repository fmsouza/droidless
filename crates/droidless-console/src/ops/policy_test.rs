use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "policyDeclarations:startupData";
const READ_PATH: &str = "v1/developers/apps/appContent/policyDeclarations:startupData";

fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(value & 0x7F).unwrap();
        value >>= 7;
        if value == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

fn number(field: u64, value: u64) -> Vec<u8> {
    let mut out = varint(field << 3);
    out.extend(varint(value));
    out
}

fn bytes(field: u64, inner: &[u8]) -> Vec<u8> {
    let mut out = varint((field << 3) | 2);
    out.extend(varint(u64::try_from(inner.len()).unwrap()));
    out.extend_from_slice(inner);
    out
}

/// An answer as the read records it: the question, a timestamp, then `value`.
fn given(question: u64, value: &[u8]) -> Vec<u8> {
    [
        number(1, question),
        bytes(2, &number(1, 1_700_000_000)),
        value.to_vec(),
    ]
    .concat()
}

/// A yes-or-no answer: field 9, `{}` for no, `{1: 1}` for yes.
fn yes_or_no(question: u64, yes: bool) -> Vec<u8> {
    let inner = if yes { number(1, 1) } else { Vec::new() };
    given(question, &bytes(9, &inner))
}

/// An options answer: field 6.1, the packed option ids.
fn options(question: u64, ids: &[u64]) -> Vec<u8> {
    let packed: Vec<u8> = ids.iter().flat_map(|id| varint(*id)).collect();
    given(question, &bytes(6, &bytes(1, &packed)))
}

/// The page data: this type's own answer in field 1, every answer in field 3, and a questionnaire
/// in field 6 that lists the question with one option.
fn page_data(kind: u64, own: Option<&[u8]>, every: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(own) = own {
        out.extend(bytes(1, own));
    }
    for answer in every {
        out.extend(bytes(3, answer));
    }
    let question = bytes(
        2,
        &[
            number(1, 1),
            bytes(5, &[number(1, 1), number(2, 9)].concat()),
        ]
        .concat(),
    );
    out.extend(bytes(6, &[number(1, kind), question].concat()));
    out
}

fn answer(payload: &[u8]) -> Value {
    json!({"1": {"1": format!("type.googleapis.com/{STARTUP_TYPE}"), "2": STANDARD.encode(payload)}})
}

fn read(id: PolicyId, payload: &[u8]) -> droidless_core::Result<PolicyAnswer> {
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(payload));
    Policy { id }.read(&mut console, APP)
}

#[test]
fn read_parses_no_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let no = yes_or_no(66, false);
    let payload = page_data(6, Some(&no), &[&no]);
    // Act
    let got = read(PolicyId::AdvertisingId, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Answer(false));
}

#[test]
fn read_parses_yes_when_the_answer_holds_1() {
    // Arrange
    let yes = yes_or_no(78, true);
    let payload = page_data(10, Some(&yes), &[]);
    // Act
    let got = read(PolicyId::GovernmentApps, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Answer(true));
}

#[test]
fn read_parses_none_when_the_financial_features_hold_only_130() {
    // Arrange
    let none = options(87, &[130]);
    let payload = page_data(20, Some(&none), &[&none]);
    // Act
    let got = read(PolicyId::FinancialFeatures, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Features(Vec::new()));
}

#[test]
fn read_parses_none_when_the_health_features_hold_only_330() {
    // Arrange
    let none = options(185, &[330]);
    let payload = page_data(26, Some(&none), &[]);
    // Act
    let got = read(PolicyId::Health, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Features(Vec::new()));
}

#[test]
fn read_reports_ids_as_set_in_the_console_when_droidless_cannot_name_them() {
    // Arrange
    let chosen = options(87, &[131, 140]);
    let payload = page_data(20, Some(&chosen), &[]);
    // Act
    let got = read(PolicyId::FinancialFeatures, &payload);
    // Assert
    let got = got.unwrap();
    assert_eq!(got, PolicyAnswer::SetInConsole(vec![131, 140]));
    assert_ne!(got, PolicyAnswer::Features(vec!["banking".to_owned()]));
}

#[test]
fn read_finds_the_answer_among_every_answer_when_field_1_answers_another_question() {
    // Arrange
    let other = yes_or_no(1, true);
    let no = yes_or_no(66, false);
    let payload = page_data(6, Some(&other), &[&other, &no]);
    // Act
    let got = read(PolicyId::AdvertisingId, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Answer(false));
}

#[test]
fn read_is_unanswered_when_no_answer_holds_the_question() {
    // Arrange
    let payload = page_data(6, None, &[]);
    // Act
    let got = read(PolicyId::AdvertisingId, &payload);
    // Assert
    assert_eq!(got.unwrap(), PolicyAnswer::Unanswered);
}

#[test]
fn read_refuses_with_25_when_the_answer_is_missing_its_value() {
    // Arrange: question 66 with options, not a yes-or-no.
    let odd = options(66, &[1]);
    let payload = page_data(6, Some(&odd), &[]);
    // Act
    let error = read(PolicyId::AdvertisingId, &payload).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_asks_for_the_declaration_type_when_it_reads_a_policy() {
    // Arrange
    let id = PolicyId::Health;
    // Act
    let rpc = rpc(id, DEV, APP);
    // Assert
    assert_eq!(rpc.path, READ_PATH);
    assert_eq!(
        rpc.body,
        Some(json!({"13": {"1": {"1": {"1": DEV}, "2": {"1": APP}}, "2": 26}}))
    );
}

#[test]
fn write_answers_the_recorded_question_when_advertising_id_is_false() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let no = yes_or_no(66, false);
    console.answer(READ, answer(&page_data(6, Some(&no), &[])));
    let op = Policy {
        id: PolicyId::AdvertisingId,
    };
    // Act
    let written = write_verified(&op, &mut console, APP, &PolicyAnswer::Answer(false));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/ad-id-declaration")),
            ConsoleAction::WaitFor("No radio"),
            ConsoleAction::Check("No radio", true),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(READ_PATH.to_owned()),
        ]
    );
}

#[test]
fn write_fills_the_no_radio_and_saves_when_government_app_changes_to_false() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let op = Policy {
        id: PolicyId::GovernmentApps,
    };
    // Act
    let written = op.write(&mut console, APP, &PolicyAnswer::Answer(false));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/government-apps")),
            ConsoleAction::WaitFor("No radio"),
            ConsoleAction::Check("No radio", true),
            ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn write_runs_validate_questions_first_when_the_declaration_has_steps() {
    // Arrange: on the stepper's last step, Next checks the questions and saves.
    let mut console = ScriptedConsole::new(DEV);
    let none = options(185, &[330]);
    console.answer(READ, answer(&page_data(26, Some(&none), &[])));
    let op = Policy {
        id: PolicyId::Health,
    };
    // Act
    let written = write_verified(&op, &mut console, APP, &PolicyAnswer::Features(Vec::new()));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/health")),
            ConsoleAction::WaitFor("not a health app checkbox"),
            ConsoleAction::Check("not a health app checkbox", true),
            ConsoleAction::Press("Next button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(READ_PATH.to_owned()),
        ]
    );
}

#[test]
fn write_ticks_none_when_financial_features_change_to_none() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let op = Policy {
        id: PolicyId::FinancialFeatures,
    };
    // Act
    let written = op.write(&mut console, APP, &PolicyAnswer::Features(Vec::new()));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/finance")),
            ConsoleAction::WaitFor("no financial features checkbox"),
            ConsoleAction::Check("no financial features checkbox", true),
            ConsoleAction::Press("Next button"),
        ]
    );
}

#[test]
fn write_refuses_with_the_checklist_when_advertising_id_is_true() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let op = Policy {
        id: PolicyId::AdvertisingId,
    };
    // Act
    let error = op
        .write(&mut console, APP, &PolicyAnswer::Answer(true))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(error.cause().contains("Yes"), "{error}");
    assert!(
        error
            .fix()
            .unwrap()
            .starts_with("Declare the advertising ID:"),
        "{error}"
    );
    assert!(console.actions().is_empty());
}

#[test]
fn write_refuses_naming_what_to_tick_when_financial_features_are_named() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let op = Policy {
        id: PolicyId::FinancialFeatures,
    };
    let want = PolicyAnswer::Features(vec!["banking".to_owned(), "other".to_owned()]);
    // Act
    let error = op.write(&mut console, APP, &want).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(error.cause().contains("banking and other"), "{error}");
    assert!(console.actions().is_empty());
}

#[test]
fn writes_is_true_only_for_no_and_none_when_asked() {
    // Arrange
    let ad_id = Policy {
        id: PolicyId::AdvertisingId,
    };
    let health = Policy {
        id: PolicyId::Health,
    };
    // Act
    let answers = [
        ad_id.writes(&PolicyAnswer::Answer(false)),
        ad_id.writes(&PolicyAnswer::Answer(true)),
        ad_id.writes(&PolicyAnswer::Features(Vec::new())),
        health.writes(&PolicyAnswer::Features(Vec::new())),
        health.writes(&PolicyAnswer::Features(vec![
            "activity_tracking".to_owned(),
        ])),
        health.writes(&PolicyAnswer::Answer(false)),
    ];
    // Assert
    assert_eq!(answers, [true, false, false, true, false, false]);
}

#[test]
fn controls_hold_no_save_button_when_the_declaration_has_steps() {
    // Arrange
    let ids = [PolicyId::FinancialFeatures, PolicyId::Health];
    // Act
    let names: Vec<Vec<&str>> = ids
        .iter()
        .map(|id| {
            Policy { id: *id }
                .controls()
                .iter()
                .map(|c| c.name)
                .collect()
        })
        .collect();
    // Assert
    assert_eq!(
        names,
        [
            vec!["no financial features checkbox", "Next button"],
            vec!["not a health app checkbox", "Next button"],
        ]
    );
}
