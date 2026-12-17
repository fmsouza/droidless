use droidless_core::{Result, Stage};
use droidless_store::WebStep;

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const APP: &str = "2222222222222222222";

const FIELD: Control = Control {
    name: "name field",
    selectors: &["input#a", "input#b"],
};
const SAVE: Control = Control {
    name: "Save button",
    selectors: &["button#save"],
};

/// An operation whose "Console" is the text the test says it shows.
struct Name {
    shows: &'static str,
}

impl Operation for Name {
    type Value = String;
    const ID: &'static str = "web:name";

    fn name(&self) -> &'static str {
        "the name"
    }

    fn page(&self, app: &str) -> String {
        format!("app/{app}/name")
    }

    fn read(&self, _console: &mut dyn Console, _app: &str) -> Result<String> {
        Ok(self.shows.to_owned())
    }

    fn write(&self, console: &mut dyn Console, _app: &str, want: &String) -> Result<()> {
        console.fill(&FIELD, want)?;
        console.press(&SAVE)
    }

    fn checklist(&self, _developer: Option<&str>) -> WebStep {
        WebStep {
            title: "Rename the app".to_owned(),
            steps: vec!["Open Store settings".to_owned()],
            console: "https://play.google.com/console".to_owned(),
            verify: None,
        }
    }

    fn controls(&self) -> &'static [Control] {
        &[FIELD, SAVE]
    }
}

#[test]
fn write_verified_refuses_with_26_when_the_read_back_differs() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    let op = Name { shows: "Old" };
    // Act
    let error = write_verified(&op, &mut console, APP, &"New".to_owned()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebWrite);
    assert_eq!(error.stage().exit_code(), 26);
    let text = error.to_string();
    assert!(
        text.contains(r#"the name: sent "New", the Console shows "Old""#),
        "{text}"
    );
    assert!(text.contains("Rename the app"), "{text}");
}

#[test]
fn write_verified_passes_when_the_read_back_matches() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    let op = Name { shows: "New" };
    // Act
    let done = write_verified(&op, &mut console, APP, &"New".to_owned());
    // Assert
    done.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Fill("name field", "New".to_owned()),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
        ]
    );
}

#[test]
fn write_verified_passes_when_the_notice_never_shows_and_the_read_back_matches() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.notice_never_shows();
    let op = Name { shows: "New" };
    // Act
    let done = write_verified(&op, &mut console, APP, &"New".to_owned());
    // Assert
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(console.actions().last(), Some(&ConsoleAction::WaitSaved));
}

#[test]
fn write_and_verify_gives_26_as_saved_when_no_notice_shows_and_the_read_back_differs() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.notice_never_shows();
    let op = Name { shows: "Old" };
    // Act
    let failed = write_and_verify(&op, &mut console, APP, &"New".to_owned()).unwrap_err();
    // Assert
    assert!(failed.saved);
    assert_eq!(failed.error.exit_code(), 26);
    assert!(
        failed
            .error
            .cause()
            .contains(r#"sent "New", the Console shows "Old""#),
        "{}",
        failed.error
    );
}

#[test]
fn probe_lists_missing_controls_when_it_probes_without_pressing_anything() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.present("Save button", None);
    let op = Name { shows: "x" };
    // Act
    let probe = probe(&op, &mut console, APP);
    // Assert
    assert_eq!(probe.id, "web:name");
    assert!(probe.read_ok);
    assert_eq!(probe.controls_missing, ["Save button"]);
    assert!(probe.fallbacks.is_empty());
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/name")),
            ConsoleAction::WaitFor("name field"),
        ]
    );
}

#[test]
fn probe_lists_the_first_control_missing_when_the_form_never_shows() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.present("name field", None);
    let op = Name { shows: "x" };
    // Act
    let probe = probe(&op, &mut console, APP);
    // Assert
    assert_eq!(probe.controls_missing, ["name field"]);
    assert!(
        probe
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("name field"),
        "{probe:?}"
    );
}

#[test]
fn probe_names_a_fallback_when_the_first_selector_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.present("name field", Some(1));
    let op = Name { shows: "x" };
    // Act
    let probe = probe(&op, &mut console, APP);
    // Assert
    assert!(probe.controls_missing.is_empty());
    assert_eq!(probe.fallbacks, [("name field", 1)]);
}

#[test]
fn write_verified_keeps_the_error_to_one_dash_when_a_value_holds_one() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    let op = Name {
        shows: "Old — name",
    };
    // Act
    let error = write_verified(&op, &mut console, APP, &"New — name".to_owned()).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(text.matches(" — ").count(), 1, "{text}");
    assert!(
        text.contains(r#"sent "New: name", the Console shows "Old: name""#),
        "{text}"
    );
}

/// An operation whose form fails before it is saved.
struct Unsaved;

impl Operation for Unsaved {
    type Value = String;
    const ID: &'static str = "web:unsaved";

    fn name(&self) -> &'static str {
        "the unsaved name"
    }

    fn page(&self, app: &str) -> String {
        format!("app/{app}/name")
    }

    fn read(&self, _console: &mut dyn Console, _app: &str) -> Result<String> {
        Ok(String::new())
    }

    fn write(&self, _console: &mut dyn Console, _app: &str, _want: &String) -> Result<()> {
        Err(Error::new(
            Stage::ConsoleShape,
            "the name field did not show",
        ))
    }

    fn checklist(&self, _developer: Option<&str>) -> WebStep {
        Name { shows: "" }.checklist(None)
    }

    fn controls(&self) -> &'static [Control] {
        &[FIELD, SAVE]
    }
}

#[test]
fn write_and_verify_says_the_form_was_saved_when_the_read_back_differs() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    let op = Name { shows: "Old" };
    // Act
    let failed = write_and_verify(&op, &mut console, APP, &"New".to_owned()).unwrap_err();
    // Assert
    assert!(failed.saved);
    assert_eq!(failed.error.exit_code(), 26);
}

#[test]
fn write_and_verify_says_the_form_was_not_saved_when_the_write_fails() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    // Act
    let failed = write_and_verify(&Unsaved, &mut console, APP, &"New".to_owned()).unwrap_err();
    // Assert
    assert!(!failed.saved);
    assert_eq!(failed.error.cause(), "the name field did not show");
}
