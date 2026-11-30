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
