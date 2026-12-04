use std::sync::Arc;

use droidless_manifest::{AgeGroup, AppAccess as DeclaredAccess, Login};
use droidless_store::declarations::{
    ads_checklist, app_access_checklist, content_rating_checklist,
};
use droidless_store::{Settings, Unnamed, diff};
use droidless_testkit::SequenceRandom;

use super::*;
use crate::{ConsoleAction, ScriptedConsole, answers, read_tag_cache};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const PACKAGE: &str = "com.example.app";
const POLICY: &str = "https://example.com/privacy";

fn login(name: &str, username: &str, entry: Option<&str>) -> Login {
    Login {
        name: name.to_owned(),
        username: username.to_owned(),
        password_entry: entry.map(str::to_owned),
        instructions: String::new(),
    }
}

/// What the Console holds in the tests: a privacy policy, no ads, an 18+ audience, one reviewer
/// login and a submitted rating.
fn held() -> Declarations {
    Declarations {
        privacy_policy: Some(POLICY.to_owned()),
        ads: Some(false),
        app_access: Some(DeclaredAccess {
            restricted: true,
            logins: vec![login("Reviewer", "review@example.com", None)],
        }),
        target_audience: Some(DeclaredAudience {
            ages: vec![AgeGroup::EighteenPlus],
            appeals_to_children: false,
        }),
        advertising_id: Some(false),
        government_app: Some(false),
        financial_features: Some(Vec::new()),
        health_features: Some(Vec::new()),
        content_rating: Some(DeclaredRating {
            email: "rating@example.com".to_owned(),
            category: "GAME".to_owned(),
            answers: CONTENT_RATING.to_owned(),
        }),
        news: None,
    }
}

/// A session over a console that holds `held`, with `options`; the test keeps the console.
fn session(held: &Declarations, options: WebOptions) -> (ScriptedConsole, ConsoleWebParts) {
    let console = ScriptedConsole::new(DEV);
    console.holds(APP, PACKAGE, held);
    let parts = ConsoleWebParts::new(Box::new(console.clone()), options);
    (console, parts)
}

/// The sorted changes of `want` against what `parts` read.
fn sorted(parts: &mut ConsoleWebParts, want: &Declarations) -> Sorted {
    let held = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let want = WebState::declarations(want.clone());
    let changes = diff(&held, &want);
    parts.sort(&held, &want, changes)
}

fn subjects(changes: &[WebChange]) -> Vec<&str> {
    changes
        .iter()
        .map(|change| change.subject.as_str())
        .collect()
}

fn by_hand_subjects(sorted: &Sorted) -> Vec<&str> {
    sorted
        .by_hand
        .iter()
        .map(|item| item.change.subject.as_str())
        .collect()
}

#[test]
fn read_maps_each_declaration_when_the_console_holds_them() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    // Act
    let state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    // Assert
    let mut expected = held();
    expected.content_rating = Some(DeclaredRating {
        email: "rating@example.com".to_owned(),
        category: String::new(),
        answers: CONTENT_RATING.to_owned(),
    });
    assert_eq!(state, WebState::declarations(expected));
}

#[test]
fn read_reads_the_console_once_when_asked_twice() {
    // Arrange
    let (console, mut parts) = session(&held(), WebOptions::default());
    // Act
    let first = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let second = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    // Assert
    assert_eq!(first, second);
    let reads = console
        .actions()
        .iter()
        .filter(|action| matches!(action, ConsoleAction::Read(_)))
        .count();
    assert_eq!(reads, 10);
}

#[test]
fn sort_writes_what_the_operations_read_back_when_declared_values_differ() {
    // Arrange
    let (_console, mut parts) = session(&Declarations::default(), WebOptions::default());
    let want = Declarations {
        content_rating: None,
        ..held()
    };
    // Act
    let sorted = sorted(&mut parts, &want);
    // Assert
    assert_eq!(
        subjects(&sorted.writes),
        [
            "privacyPolicy",
            "ads",
            "appAccess",
            "targetAudience",
            "advertisingId",
            "governmentApp",
            "financialFeatures",
            "healthFeatures",
        ]
    );
    assert!(sorted.by_hand.is_empty());
}

#[test]
fn sort_hands_over_ads_when_the_app_declares_them() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    let want = Declarations {
        ads: Some(true),
        ..held()
    };
    // Act
    let sorted = sorted(&mut parts, &want);
    // Assert
    assert!(sorted.writes.is_empty());
    assert_eq!(
        sorted.by_hand,
        [ByHand {
            change: WebChange {
                part: WebPart::Declarations,
                subject: "ads".to_owned(),
                fields: vec![FieldChange {
                    name: "ads".to_owned(),
                    from: Some("false".to_owned()),
                    to: Some("true".to_owned()),
                }],
            },
            step: ads_checklist(Some(DEV)),
        }]
    );
}

#[test]
fn sort_hands_over_app_access_when_a_held_login_is_removed() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    let want = Declarations {
        app_access: Some(DeclaredAccess {
            restricted: true,
            logins: vec![login("Other", "other@example.com", None)],
        }),
        ..held()
    };
    // Act
    let sorted = sorted(&mut parts, &want);
    // Assert
    assert!(sorted.writes.is_empty());
    assert_eq!(by_hand_subjects(&sorted), ["appAccess"]);
    assert_eq!(sorted.by_hand[0].step, app_access_checklist(Some(DEV)));
}

#[test]
fn plan_lists_the_rating_step_when_no_rating_is_submitted() {
    // Arrange
    let console_held = Declarations {
        content_rating: None,
        ..held()
    };
    let (_console, mut parts) = session(&console_held, WebOptions::default());
    // Act
    let sorted = sorted(&mut parts, &held());
    // Assert
    assert!(sorted.writes.is_empty());
    assert_eq!(by_hand_subjects(&sorted), ["contentRating"]);
    assert_eq!(sorted.by_hand[0].step, content_rating_checklist(Some(DEV)));
}

#[test]
fn plan_lists_nothing_for_the_rating_when_one_is_submitted() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    // Act
    let sorted = sorted(&mut parts, &held());
    // Assert
    assert_eq!(sorted, Sorted::default());
}

#[test]
fn sort_lists_the_rating_step_when_resend_rating_is_given() {
    // Arrange
    let options = WebOptions {
        resend_rating: true,
        ..WebOptions::default()
    };
    let (_console, mut parts) = session(&held(), options);
    // Act
    let sorted = sorted(&mut parts, &held());
    // Assert
    assert_eq!(by_hand_subjects(&sorted), ["contentRating"]);
    assert_eq!(
        sorted.by_hand[0].change.fields[0].from.as_deref(),
        Some("submitted")
    );
}

#[test]
fn sort_lists_each_held_login_when_resend_logins_is_given() {
    // Arrange
    let options = WebOptions {
        resend_logins: true,
        ..WebOptions::default()
    };
    let (_console, mut parts) = session(&held(), options);
    // Act
    let sorted = sorted(&mut parts, &held());
    // Assert
    assert!(sorted.writes.is_empty());
    assert_eq!(by_hand_subjects(&sorted), ["appAccess"]);
    assert_eq!(
        sorted.by_hand[0].change.fields,
        [FieldChange {
            name: "logins.review@example.com.password".to_owned(),
            from: None,
            to: Some("the password in DROIDLESS_DEMO_PASSWORD".to_owned()),
        }]
    );
}

#[test]
fn write_writes_only_the_named_declaration_when_one_differs() {
    // Arrange
    let (console, mut parts) = session(&Declarations::default(), WebOptions::default());
    console.answer(
        "privacyPolicy:startupData",
        answers::privacy_policy(Some(POLICY)),
    );
    let want = WebState::declarations(held());
    let held_state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let change = diff(&held_state, &want).remove(0);
    let before = console.actions().len();
    // Act
    parts.write(PACKAGE, &change, &want).unwrap();
    // Assert
    assert_eq!(change.subject, "privacyPolicy");
    assert_eq!(
        console.actions()[before..],
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/privacy-policy")),
            ConsoleAction::WaitFor("privacy policy field"),
            ConsoleAction::Fill("privacy policy field", POLICY.to_owned()),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(
                "v1/developers/apps/appContent/privacyPolicy:startupData".to_owned()
            ),
        ]
    );
}

/// `declared`'s app access is the held reviewer and a new login whose password is in `SECOND`.
fn with_new_login() -> Declarations {
    Declarations {
        app_access: Some(DeclaredAccess {
            restricted: true,
            logins: vec![
                login("Reviewer", "review@example.com", None),
                login("Second", "second@example.com", Some("SECOND")),
            ],
        }),
        ..held()
    }
}

#[test]
fn resolve_logins_looks_up_only_the_new_login_when_one_is_held() {
    // Arrange
    let (console, mut parts) = session(&held(), WebOptions::default());
    let mut asked = Vec::new();
    let declared = with_new_login();
    // Act
    parts
        .resolve_logins(PACKAGE, &declared, &mut |entry| {
            asked.push(entry.to_owned());
            Ok(Some(Secret::new(b"placeholder-password".to_vec())))
        })
        .unwrap();
    console.answer(
        "testingCredentials:startupData",
        answers::app_access(Some(&Access::declared(
            declared.app_access.as_ref().unwrap(),
        ))),
    );
    let want = WebState::declarations(declared);
    let held_state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let change = diff(&held_state, &want).remove(0);
    parts.write(PACKAGE, &change, &want).unwrap();
    // Assert
    assert_eq!(asked, ["SECOND"]);
    let hidden: Vec<ConsoleAction> = console
        .actions()
        .into_iter()
        .filter(|action| matches!(action, ConsoleAction::FillHidden(_)))
        .collect();
    assert_eq!(hidden, [ConsoleAction::FillHidden("login password field")]);
}

#[test]
fn resolve_logins_looks_up_nothing_when_the_change_stays_by_hand() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    let declared = Declarations {
        app_access: Some(DeclaredAccess {
            restricted: true,
            logins: vec![login("Second", "second@example.com", Some("SECOND"))],
        }),
        ..held()
    };
    let mut asked = Vec::new();
    // Act
    let resolved = parts.resolve_logins(PACKAGE, &declared, &mut |entry| {
        asked.push(entry.to_owned());
        Ok(None)
    });
    // Assert
    assert!(resolved.is_ok());
    assert!(asked.is_empty());
}

#[test]
fn resolve_logins_refuses_with_a_config_error_when_a_new_login_has_no_password() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    // Act
    let error = parts
        .resolve_logins(PACKAGE, &with_new_login(), &mut |_entry| Ok(None))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("Second"), "{error}");
}

#[test]
fn write_refuses_a_new_login_when_its_password_was_not_looked_up() {
    // Arrange
    let (_console, mut parts) = session(&held(), WebOptions::default());
    let want = WebState::declarations(with_new_login());
    let held_state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let change = diff(&held_state, &want).remove(0);
    // Act
    let failed = parts.write(PACKAGE, &change, &want).unwrap_err();
    // Assert
    assert_eq!(failed.error.stage(), Stage::Run);
    assert!(!failed.saved);
}

#[test]
fn sort_adds_the_held_logins_to_the_app_access_step_when_a_login_also_differs() {
    // Arrange
    let options = WebOptions {
        resend_logins: true,
        ..WebOptions::default()
    };
    let (_console, mut parts) = session(&held(), options);
    let want = Declarations {
        app_access: Some(DeclaredAccess {
            restricted: true,
            logins: vec![
                login("Reviewer", "review@example.com", None),
                login("Second", "second@example.com", Some("SECOND")),
            ],
        }),
        ..held()
    };
    // Act
    let sorted = sorted(&mut parts, &want);
    // Assert
    assert!(sorted.writes.is_empty());
    assert_eq!(by_hand_subjects(&sorted), ["appAccess"]);
    let names: Vec<&str> = sorted.by_hand[0]
        .change
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "logins.second@example.com",
            "logins.review@example.com.password"
        ]
    );
}

/// What the Console holds when its financial features are ones droidless cannot name.
fn named_features_held() -> Declarations {
    Declarations {
        financial_features: Some(vec!["banking".to_owned()]),
        ..held()
    }
}

#[test]
fn read_lists_the_features_droidless_cannot_name_when_the_console_holds_them() {
    // Arrange
    let (_console, mut parts) = session(&named_features_held(), WebOptions::default());
    // Act
    let state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    // Assert
    let WebState::Declarations(read, unnamed) = state else {
        panic!("expected the declarations");
    };
    assert_eq!(read.financial_features, None);
    assert_eq!(
        unnamed,
        Unnamed::from([("financialFeatures".to_owned(), "ids 1".to_owned())])
    );
}

#[test]
fn sort_hands_over_the_features_when_the_console_holds_choices_droidless_cannot_name() {
    // Arrange
    let (_console, mut parts) = session(&named_features_held(), WebOptions::default());
    // Act
    let sorted = sorted(&mut parts, &held());
    // Assert
    assert!(sorted.writes.is_empty(), "{:?}", sorted.writes);
    assert_eq!(by_hand_subjects(&sorted), ["financialFeatures"]);
    assert_eq!(
        sorted.by_hand[0].step.steps[0],
        "The Console holds choices droidless cannot name; set financialFeatures there"
    );
}

#[test]
fn write_refuses_the_features_when_the_console_holds_choices_droidless_cannot_name() {
    // Arrange
    let (console, mut parts) = session(&named_features_held(), WebOptions::default());
    let want = WebState::declarations(held());
    let held_state = parts.read(PACKAGE, WebPart::Declarations).unwrap();
    let change = diff(&held_state, &want).remove(0);
    // Act
    let failed = parts.write(PACKAGE, &change, &want).unwrap_err();
    // Assert
    assert_eq!(failed.error.stage(), Stage::Run);
    assert!(!failed.saved);
    assert!(
        console
            .actions()
            .iter()
            .all(|action| matches!(action, ConsoleAction::Read(_))),
        "{:?}",
        console.actions()
    );
}

/// The Console's tags in the settings tests: four, with their English names.
const TAGS: [(&str, &str); 4] = [
    ("0000000000000001", "Travel guide"),
    ("0000000000000002", "Maps & Navigation"),
    ("0000000000000003", "Weather"),
    ("0000000000000004", "Agenda"),
];

/// A session over a console whose store settings hold Travel & Local and the tags Travel guide
/// and Maps & Navigation; the test keeps the console.
fn settings_session() -> (ScriptedConsole, ConsoleWebParts) {
    let console = ScriptedConsole::new(DEV);
    console.holds_settings(
        APP,
        PACKAGE,
        "Travel & Local",
        &TAGS,
        &["0000000000000001", "0000000000000002"],
    );
    let parts = ConsoleWebParts::new(Box::new(console.clone()), WebOptions::default());
    (console, parts)
}

fn settings(category: &str, tags: &[&str]) -> Settings {
    Settings {
        category: Some(category.to_owned()),
        tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
    }
}

/// The sorted changes of `want` against the settings `parts` read.
fn sorted_settings(parts: &mut ConsoleWebParts, want: Settings) -> Sorted {
    let held = parts.read(PACKAGE, WebPart::Settings).unwrap();
    let want = WebState::Settings(want);
    let changes = diff(&held, &want);
    parts.sort(&held, &want, changes)
}

#[test]
fn covers_the_settings_when_a_session_is_held() {
    // Arrange
    let (_console, parts) = settings_session();
    // Act
    let covered =
        [WebPart::Declarations, WebPart::Settings, WebPart::Pricing].map(|part| parts.covers(part));
    // Assert
    assert_eq!(covered, [true, true, false]);
}

#[test]
fn read_gives_the_category_id_and_tag_slugs_when_settings_are_asked() {
    // Arrange
    let (console, mut parts) = settings_session();
    // Act
    let state = parts.read(PACKAGE, WebPart::Settings).unwrap();
    // Assert
    assert_eq!(
        state,
        WebState::Settings(settings(
            "TRAVEL_AND_LOCAL",
            &["maps-and-navigation", "travel-guide"]
        ))
    );
    assert!(
        console
            .actions()
            .contains(&ConsoleAction::Open(format!("app/{APP}/store-settings"))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn web_parts_writes_the_tag_cache_when_the_list_is_read() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let (_console, parts) = settings_session();
    let mut parts =
        parts.with_tag_cache(cache.path().to_path_buf(), Arc::new(SequenceRandom::new()));
    // Act
    parts.read(PACKAGE, WebPart::Settings).unwrap();
    // Assert
    assert_eq!(
        read_tag_cache(cache.path()).unwrap(),
        Some(
            ["agenda", "maps-and-navigation", "travel-guide", "weather"]
                .map(str::to_owned)
                .to_vec()
        )
    );
}

#[test]
fn sort_lists_changed_tags_by_hand_naming_their_english_names_when_two_differ() {
    // Arrange
    let (_console, mut parts) = settings_session();
    let want = settings("TRAVEL_AND_LOCAL", &["travel-guide", "weather"]);
    // Act
    let sorted = sorted_settings(&mut parts, want);
    // Assert
    assert!(sorted.writes.is_empty(), "{:?}", sorted.writes);
    assert_eq!(by_hand_subjects(&sorted), ["tags"]);
    assert_eq!(
        sorted.by_hand[0].step.steps[0],
        r#"In Manage tags, tick "Weather" and untick "Maps & Navigation""#
    );
    assert_eq!(sorted.by_hand[0].step.title, "Set the category and tags");
}

#[test]
fn sort_lists_the_category_by_hand_naming_its_english_name_when_it_differs() {
    // Arrange
    let (_console, mut parts) = settings_session();
    let want = settings(
        "MAPS_AND_NAVIGATION",
        &["maps-and-navigation", "travel-guide"],
    );
    // Act
    let sorted = sorted_settings(&mut parts, want);
    // Assert
    assert!(sorted.writes.is_empty(), "{:?}", sorted.writes);
    assert_eq!(by_hand_subjects(&sorted), ["category"]);
    assert_eq!(
        sorted.by_hand[0].step.steps[0],
        r#"Choose the category "Maps & Navigation""#
    );
}

#[test]
fn write_refuses_the_settings_with_24_and_presses_nothing_when_reached() {
    // Arrange
    let (console, mut parts) = settings_session();
    let want = WebState::Settings(settings("TOOLS", &["agenda"]));
    let held_state = parts.read(PACKAGE, WebPart::Settings).unwrap();
    let changes = diff(&held_state, &want);
    let before = console.actions().len();
    // Act
    let failed: Vec<WriteFailed> = changes
        .iter()
        .map(|change| parts.write(PACKAGE, change, &want).unwrap_err())
        .collect();
    // Assert
    assert_eq!(failed.len(), 2);
    assert!(
        failed
            .iter()
            .all(|failed| failed.error.exit_code() == 24 && !failed.saved)
    );
    assert_eq!(console.actions().len(), before, "{:?}", console.actions());
}

#[test]
fn read_opens_no_page_when_the_console_holds_no_category() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.holds_settings(APP, PACKAGE, "", &TAGS, &["0000000000000003"]);
    let mut parts = ConsoleWebParts::new(Box::new(console.clone()), WebOptions::default());
    // Act
    let state = parts.read(PACKAGE, WebPart::Settings).unwrap();
    // Assert
    assert_eq!(
        state,
        WebState::Settings(Settings {
            category: None,
            tags: Some(vec!["weather".to_owned()]),
        })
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
