use super::*;

struct Closed;

impl std::io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn render_json_sorts_keys_and_indents_by_two_when_given_a_nested_value() {
    // Arrange
    let value = serde_json::json!({"b": 1, "a": {"url": "https://x/y", "k": [true]}});
    // Act
    let text = render_json(&value).unwrap();
    // Assert
    assert_eq!(
        text,
        "{\n  \"a\": {\n    \"k\": [\n      true\n    ],\n    \"url\": \"https://x/y\"\n  },\n  \"b\": 1\n}\n"
    );
}

#[test]
fn result_goes_to_stdout_and_message_to_stderr_when_in_json_mode() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Json);
        ui.message("reading");
        ui.result("done", &serde_json::json!({"ok": true})).unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "{\n  \"ok\": true\n}\n");
    assert_eq!(captured.text(), "reading\n");
}

#[test]
fn result_is_ok_when_stdout_is_a_closed_pipe() {
    // Arrange
    let mut out = Closed;
    let (messages, _captured) = Messages::capture();
    let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
    // Act
    let outcome = ui.result("droidless 0.0.0", &"0.0.0");
    // Assert
    assert!(outcome.is_ok());
}

#[test]
fn result_writes_the_human_text_and_a_newline_when_in_human_mode() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.result("done", &serde_json::json!({"ok": true})).unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "done\n");
    assert_eq!(captured.text(), "");
}

#[test]
fn result_fails_in_the_run_stage_when_stdout_write_fails_otherwise() {
    // Arrange
    struct Full;
    impl std::io::Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut out = Full;
    let (messages, _captured) = Messages::capture();
    let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
    // Act
    let outcome = ui.result("x", &"x");
    // Assert
    assert_eq!(outcome.unwrap_err().stage(), Stage::Run);
}

#[test]
fn error_writes_the_display_form_to_stderr_when_given_an_error() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    let error = Error::new(Stage::Run, "boom").with_fix("retry");
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.error(&error);
    }
    // Assert
    assert_eq!(captured.text(), format!("{error}\n"));
    assert!(out.is_empty());
}

#[test]
fn text_writes_the_text_unchanged_to_stdout_when_in_json_mode() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Json);
        ui.text("Usage: droidless\n").unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "Usage: droidless\n");
    assert_eq!(captured.text(), "");
}

#[test]
fn text_is_ok_when_stdout_is_a_closed_pipe() {
    // Arrange
    let mut out = Closed;
    let (messages, captured) = Messages::capture();
    let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
    // Act
    let outcome = ui.text("Usage: droidless\n");
    // Assert
    assert!(outcome.is_ok());
    assert_eq!(captured.text(), "");
}

#[test]
fn messages_reach_the_same_stream_when_the_handle_is_cloned() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
    // Act
    ui.messages().line("from a clone");
    ui.message("from the ui");
    // Assert
    assert_eq!(captured.text(), "from a clone\nfrom the ui\n");
}

#[test]
fn confirm_writes_the_question_to_the_messages_when_asked_on_a_terminal() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
    let interaction = Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    };
    let mut input = std::io::Cursor::new(b"y\n".to_vec());
    // Act
    let answer = ui.confirm(&interaction, "Delete it?", &mut input).unwrap();
    // Assert
    assert!(answer);
    assert_eq!(captured.text(), "Delete it? [y/N] ");
    assert!(out.is_empty());
}

#[test]
fn bytes_writes_the_bytes_unchanged_to_stdout_when_they_are_not_utf8() {
    // Arrange
    let mut out = Vec::new();
    let (messages, _) = Messages::capture();
    let raw = [0xff, 0x00, 0x89, b'P'];
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.bytes(&raw).unwrap();
    }
    // Assert
    assert_eq!(out, raw);
}

#[test]
fn result_replaces_control_characters_when_the_human_text_holds_an_escape() {
    // Arrange
    let mut out = Vec::new();
    let (messages, _captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.result("a\u{1b}[31mb\u{9b}c\u{7f}d", &"x").unwrap();
    }
    // Assert
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "a\u{fffd}[31mb\u{fffd}c\u{fffd}d\n"
    );
}

#[test]
fn result_replaces_bidi_and_direction_marks_when_text_holds_them() {
    // Arrange
    let mut out = Vec::new();
    let (messages, _captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.result("a\u{202E}b\u{2066}c\u{200F}d\u{061C}e\u{200D}f", &"x")
            .unwrap();
    }
    // Assert
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "a\u{FFFD}b\u{FFFD}c\u{FFFD}d\u{FFFD}e\u{200D}f\n"
    );
}

#[test]
fn result_keeps_newline_and_tab_when_the_human_text_holds_them() {
    // Arrange
    let mut out = Vec::new();
    let (messages, _captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.result("a\tb\nc", &"x").unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "a\tb\nc\n");
}

#[test]
fn result_keeps_the_escaped_control_character_when_in_json_mode() {
    // Arrange
    let mut out = Vec::new();
    let (messages, _captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Json);
        ui.result("human", &"a\u{1b}b").unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "\"a\\u001bb\"\n");
}

#[test]
fn message_replaces_control_characters_when_the_text_holds_an_escape() {
    // Arrange
    let mut out = Vec::new();
    let (messages, captured) = Messages::capture();
    // Act
    {
        let mut ui = Ui::new(&mut out, messages, OutputMode::Human);
        ui.message("a\u{1b}]0;title\u{7}b");
    }
    // Assert
    assert_eq!(captured.text(), "a\u{fffd}]0;title\u{fffd}b\n");
}

#[test]
fn prompt_replaces_control_characters_when_the_question_holds_an_escape() {
    // Arrange
    let (messages, captured) = Messages::capture();
    // Act
    messages.prompt("Delete a\u{1b}[2Jb? ");
    // Assert
    assert_eq!(captured.text(), "Delete a\u{fffd}[2Jb? ");
}

#[test]
fn line_keeps_a_carriage_return_when_a_line_feed_follows_it() {
    // Arrange
    let (messages, captured) = Messages::capture();
    // Act
    messages.line("a\r\nb");
    // Assert
    assert_eq!(captured.text(), "a\r\nb\n");
}

#[test]
fn line_replaces_a_carriage_return_when_no_line_feed_follows_it() {
    // Arrange
    let (messages, captured) = Messages::capture();
    // Act
    messages.line("a\rb\r");
    // Assert
    assert_eq!(captured.text(), "a\u{fffd}b\u{fffd}\n");
}
