use super::*;
use crate::Messages;

fn ask(interaction: Interaction, typed: &str) -> (Result<bool>, String) {
    let mut input = std::io::Cursor::new(typed.as_bytes().to_vec());
    let (messages, captured) = Messages::capture();
    let outcome = interaction.confirm("Delete the track alpha?", &mut input, &messages);
    (outcome, captured.text())
}

#[test]
fn confirm_is_true_without_asking_when_yes_is_set() {
    // Arrange
    let interaction = Interaction {
        yes: true,
        no_input: true,
        terminal: false,
    };
    // Act
    let (outcome, shown) = ask(interaction, "");
    // Assert
    assert!(outcome.unwrap());
    assert_eq!(shown, "");
}

#[test]
fn confirm_is_exit_23_when_no_input_is_set_or_there_is_no_terminal() {
    // Arrange
    let cases = [
        Interaction {
            yes: false,
            no_input: true,
            terminal: true,
        },
        Interaction {
            yes: false,
            no_input: false,
            terminal: false,
        },
    ];
    // Act
    let errors: Vec<_> = cases
        .into_iter()
        .map(|i| ask(i, "y\n").0.unwrap_err())
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 23);
        assert_eq!(
            error.to_string(),
            "[input] this would ask: Delete the track alpha? — pass --yes"
        );
    }
}

#[test]
fn confirm_follows_the_answer_when_asked_on_a_terminal() {
    // Arrange
    let interaction = Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    };
    let answers = [
        ("y\n", true),
        (" YES \n", true),
        ("n\n", false),
        ("\n", false),
        ("maybe\n", false),
    ];
    // Act
    let got: Vec<_> = answers
        .iter()
        .map(|(typed, _)| ask(interaction, typed).0.unwrap())
        .collect();
    // Assert
    assert_eq!(got, answers.map(|(_, want)| want));
}

#[test]
fn confirm_is_false_when_input_ends_before_an_answer() {
    // Arrange
    let interaction = Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    };
    // Act
    let (outcome, shown) = ask(interaction, "");
    // Assert
    assert!(!outcome.unwrap());
    assert_eq!(shown, "Delete the track alpha? [y/N] ");
}

#[test]
fn confirm_is_false_when_reading_the_answer_fails() {
    // Arrange
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("closed"))
        }
    }
    let interaction = Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    };
    let mut input = std::io::BufReader::new(Broken);
    let (messages, _captured) = Messages::capture();
    // Act
    let outcome = interaction.confirm("Delete the track alpha?", &mut input, &messages);
    // Assert
    assert!(!outcome.unwrap());
}

fn licence(interaction: Interaction, accepted: bool, typed: &str) -> (Result<bool>, String) {
    let mut input = std::io::Cursor::new(typed.as_bytes().to_vec());
    let (messages, captured) = Messages::capture();
    let outcome =
        interaction.accept_licence("Accept the licences?", accepted, &mut input, &messages);
    (outcome, captured.text())
}

const LICENCE_NEEDED: &str = "[input] setup --download needs your acceptance of Google's SDK \
    licences — run it at a terminal, or pass --accept-licenses if you accept them";

#[test]
fn accept_licence_is_false_with_yes_alone_when_there_is_no_terminal() {
    // Arrange
    let interaction = Interaction {
        yes: true,
        no_input: false,
        terminal: false,
    };
    // Act
    let (outcome, shown) = licence(interaction, false, "y\n");
    // Assert
    let error = outcome.unwrap_err();
    assert_eq!(error.exit_code(), 23);
    assert_eq!(error.to_string(), LICENCE_NEEDED);
    assert_eq!(shown, "");
}

#[test]
fn accept_licence_is_exit_23_when_no_input_is_set_at_a_terminal() {
    // Arrange
    let interaction = Interaction {
        yes: true,
        no_input: true,
        terminal: true,
    };
    // Act
    let (outcome, _) = licence(interaction, false, "y\n");
    // Assert
    assert_eq!(outcome.unwrap_err().to_string(), LICENCE_NEEDED);
}

#[test]
fn accept_licence_is_true_when_the_flag_is_given_without_a_terminal() {
    // Arrange
    let interaction = Interaction {
        yes: false,
        no_input: true,
        terminal: false,
    };
    // Act
    let (outcome, shown) = licence(interaction, true, "");
    // Assert
    assert!(outcome.unwrap());
    assert_eq!(shown, "");
}

#[test]
fn accept_licence_asks_and_takes_a_typed_y_when_at_a_terminal() {
    // Arrange
    let interaction = Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    };
    // Act
    let (yes, shown) = licence(interaction, false, "y\n");
    let (no, _) = licence(interaction, false, "n\n");
    let (empty, _) = licence(interaction, false, "");
    // Assert
    assert!(yes.unwrap());
    assert_eq!(shown, "Accept the licences? [y/N] ");
    assert!(!no.unwrap());
    assert!(!empty.unwrap());
}
