use std::sync::Mutex;

use super::*;

#[derive(Debug)]
struct Scripted {
    answers: Mutex<Vec<String>>,
    asked: Mutex<Vec<String>>,
}

impl Scripted {
    fn new(answers: &[&str]) -> Self {
        Self {
            answers: Mutex::new(answers.iter().rev().map(ToString::to_string).collect()),
            asked: Mutex::new(Vec::new()),
        }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl PassphraseSource for Scripted {
    fn read(&self, prompt: &str) -> Result<Secret> {
        self.asked.lock().unwrap().push(prompt.to_string());
        let answer = self.answers.lock().unwrap().pop().unwrap_or_default();
        Ok(Secret::from(answer))
    }
}

fn allowed() -> Interaction {
    Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    }
}

#[test]
fn passphrase_is_exit_23_and_reads_nothing_when_it_may_not_ask() {
    // Arrange
    let cases = [
        Interaction {
            yes: true,
            no_input: true,
            terminal: true,
        },
        Interaction {
            yes: true,
            no_input: false,
            terminal: false,
        },
    ];
    let sources = [
        Scripted::new(&["secret-passphrase"]),
        Scripted::new(&["secret-passphrase"]),
    ];
    // Act
    let errors: Vec<_> = cases
        .iter()
        .zip(&sources)
        .map(|(i, source)| i.passphrase("Secret store passphrase", source).unwrap_err())
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 23);
        assert!(
            error
                .to_string()
                .starts_with("[input] this would ask: Secret store passphrase — "),
            "{error}"
        );
    }
    for source in &sources {
        assert!(source.asked().is_empty());
    }
}

#[test]
fn passphrase_is_the_answer_when_it_may_ask() {
    // Arrange
    let source = Scripted::new(&["hunter2hunter2"]);
    // Act
    let secret = allowed()
        .passphrase("Secret store passphrase", &source)
        .unwrap();
    // Assert
    assert_eq!(secret.expose(), b"hunter2hunter2");
    assert_eq!(source.asked(), ["Secret store passphrase"]);
}

#[test]
fn new_passphrase_is_the_answer_when_both_entries_match() {
    // Arrange
    let source = Scripted::new(&["correct horse", "correct horse"]);
    // Act
    let secret = allowed().new_passphrase(&source).unwrap();
    // Assert
    assert_eq!(secret.expose(), b"correct horse");
    assert_eq!(
        source.asked(),
        ["New secret store passphrase", "Repeat the passphrase"]
    );
}

#[test]
fn new_passphrase_is_an_input_error_when_the_entries_differ() {
    // Arrange
    let source = Scripted::new(&["correct horse", "correct horsf"]);
    // Act
    let error = allowed().new_passphrase(&source).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert_eq!(
        error.to_string(),
        "[input] the two passphrases differ — run the command again"
    );
}

#[test]
fn new_passphrase_is_an_input_error_when_it_is_shorter_than_8_characters() {
    // Arrange
    let source = Scripted::new(&["short", "short"]);
    // Act
    let error = allowed().new_passphrase(&source).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert_eq!(
        error.to_string(),
        "[input] the passphrase is shorter than 8 characters — choose a longer one"
    );
}

#[test]
fn new_passphrase_is_exit_23_and_reads_nothing_when_it_may_not_ask() {
    // Arrange
    let interaction = Interaction {
        yes: false,
        no_input: true,
        terminal: true,
    };
    let source = Scripted::new(&["correct horse", "correct horse"]);
    // Act
    let error = interaction.new_passphrase(&source).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert!(source.asked().is_empty());
}
