use droidless_console::{Console, ScriptedConsole, SessionFile, remove_session};
use droidless_core::{OsRandom, Stage};
use droidless_store::WebStep;

use super::ConsoleSeam;
use crate::cli::GlobalArgs;
use crate::context::tests::{Home, global, with_context_seams};

const DEV: &str = "5166846112789481355";

/// A session file reaching `DEV`, signed in before the home's clock.
fn held(home: &Home) {
    let file = SessionFile {
        developers: vec![droidless_console::DeveloperRef {
            id: DEV.to_owned(),
            name: String::new(),
        }],
        signed_in: "2023-11-01T00:00:00Z".to_owned(),
        last_worked: None,
    };
    droidless_core::fs::create_private_dir(&home.dirs.data).unwrap();
    file.write(&home.dirs.data, &OsRandom).unwrap();
}

/// The global options of a command for `DEV`.
fn for_dev() -> GlobalArgs {
    let mut global = global();
    global.developer = Some(DEV.to_owned());
    global
}

fn step() -> WebStep {
    WebStep {
        title: String::from("Fill in the data safety form"),
        steps: vec![String::from("Open App content, then Data safety")],
        console: String::from("https://play.google.com/console"),
        verify: None,
    }
}

/// The home's seams, with the console `console` answers.
fn seams_with(home: &Home, console: &ScriptedConsole) -> crate::context::Seams {
    let console = console.clone();
    let mut seams = home.seams();
    seams.console = Some(ConsoleSeam::new(move || {
        Ok(Box::new(console.clone()) as Box<dyn Console>)
    }));
    seams
}

#[test]
fn console_refuses_with_the_steps_checklist_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]);
    let seams = seams_with(&home, &ScriptedConsole::new(DEV));
    // Act
    let (error, _) = with_context_seams(&home, &for_dev(), "auth status", seams, |context| {
        context.console(&step()).map(|_| ()).unwrap_err()
    });
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(
        error.fix(),
        Some(
            "Fill in the data safety form: Open App content, then Data safety; start at \
             https://play.google.com/console"
        )
    );
}

#[test]
fn console_gives_the_seams_console_when_a_session_is_held() {
    // Arrange
    let home = Home::new(&[]);
    held(&home);
    let seams = seams_with(&home, &ScriptedConsole::new(DEV));
    // Act
    let (developer, _) = with_context_seams(&home, &for_dev(), "auth status", seams, |context| {
        context.console(&step()).unwrap().developer().to_owned()
    });
    // Assert
    assert_eq!(developer, DEV);
}

#[test]
fn finish_records_when_the_session_last_worked_when_a_command_used_the_console() {
    // Arrange
    let home = Home::new(&[]);
    held(&home);
    let seams = seams_with(&home, &ScriptedConsole::new(DEV));
    // Act
    with_context_seams(&home, &for_dev(), "auth status", seams, |context| {
        context.console(&step()).unwrap();
        context.finish(&Ok(()));
    });
    // Assert
    let file = SessionFile::read(&home.dirs.data).unwrap().unwrap();
    assert_eq!(file.last_worked.as_deref(), Some("2023-11-14T22:13:20Z"));
}

#[test]
fn finish_leaves_last_worked_when_the_command_failed() {
    // Arrange
    let home = Home::new(&[]);
    held(&home);
    let seams = seams_with(&home, &ScriptedConsole::new(DEV));
    // Act
    with_context_seams(&home, &for_dev(), "auth status", seams, |context| {
        context.console(&step()).unwrap();
        context.finish(&Err(droidless_core::Error::new(Stage::WebWrite, "no")));
    });
    // Assert
    let file = SessionFile::read(&home.dirs.data).unwrap().unwrap();
    assert_eq!(file.last_worked, None);
}

#[test]
fn finish_writes_no_session_file_when_the_session_was_removed_meanwhile() {
    // Arrange
    let home = Home::new(&[]);
    held(&home);
    let seams = seams_with(&home, &ScriptedConsole::new(DEV));
    // Act
    with_context_seams(&home, &for_dev(), "auth status", seams, |context| {
        context.console(&step()).unwrap();
        remove_session(&context.dirs.data).unwrap();
        context.finish(&Ok(()));
    });
    // Assert
    assert_eq!(SessionFile::read(&home.dirs.data).unwrap(), None);
}

#[test]
fn cdp_trace_writes_to_the_messages_when_the_command_is_verbose() {
    // Arrange
    let home = Home::new(&[]);
    let mut global = for_dev();
    global.verbose = true;
    // Act
    let (traced, messages) =
        with_context_seams(&home, &global, "auth status", home.seams(), |context| {
            context
                .cdp_trace()
                .map(|trace| trace.line("> Target.getTargets {}"))
                .is_some()
        });
    // Assert
    assert!(traced);
    assert!(messages.contains("> Target.getTargets {}"), "{messages}");
}

#[test]
fn cdp_trace_is_none_when_the_command_is_not_verbose() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let (traced, _) =
        with_context_seams(&home, &for_dev(), "auth status", home.seams(), |context| {
            context.cdp_trace().is_some()
        });
    // Assert
    assert!(!traced);
}
