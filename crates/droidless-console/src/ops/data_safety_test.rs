use std::path::Path;

use droidless_core::Stage;

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";

#[test]
fn export_downloads_the_csv_when_the_export_control_shows() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut console = ScriptedConsole::new(DEV);
    console.download_writes("data-safety.csv", b"Question ID,Response\n");
    // Act
    let file = export_data_safety(&mut console, APP, dir.path()).unwrap();
    // Assert
    assert_eq!(file, dir.path().join("data-safety.csv"));
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/data-privacy-security")),
            ConsoleAction::WaitFor("data safety export button"),
            ConsoleAction::Download("data safety export button"),
        ]
    );
}

#[test]
fn export_refuses_with_25_when_the_export_control_never_shows() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.present("data safety export button", None);
    // Act
    let error = export_data_safety(&mut console, APP, Path::new("/nowhere")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert!(
        !console
            .actions()
            .contains(&ConsoleAction::Download("data safety export button"))
    );
}

#[test]
fn export_control_selects_only_its_debug_id_when_matching_the_page() {
    // Arrange
    let control = EXPORT;
    // Act
    let selectors = control.selectors;
    // Assert
    assert_eq!(selectors, [r#"[debug-id="button-export-csv"]"#]);
}
