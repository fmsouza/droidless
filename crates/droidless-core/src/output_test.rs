use super::*;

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
    let (mut out, mut err) = (Vec::new(), Vec::new());
    // Act
    {
        let mut ui = Ui::new(&mut out, &mut err, OutputMode::Json);
        ui.message("reading");
        ui.result("done", &serde_json::json!({"ok": true})).unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "{\n  \"ok\": true\n}\n");
    assert_eq!(String::from_utf8(err).unwrap(), "reading\n");
}

#[test]
fn result_is_ok_when_stdout_is_a_closed_pipe() {
    // Arrange
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (mut out, mut err) = (Closed, Vec::new());
    let mut ui = Ui::new(&mut out, &mut err, OutputMode::Human);
    // Act
    let outcome = ui.result("droidless 0.0.0", &"0.0.0");
    // Assert
    assert!(outcome.is_ok());
}

#[test]
fn result_writes_the_human_text_and_a_newline_when_in_human_mode() {
    // Arrange
    let (mut out, mut err) = (Vec::new(), Vec::new());
    // Act
    {
        let mut ui = Ui::new(&mut out, &mut err, OutputMode::Human);
        ui.result("done", &serde_json::json!({"ok": true})).unwrap();
    }
    // Assert
    assert_eq!(String::from_utf8(out).unwrap(), "done\n");
    assert!(err.is_empty());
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
    let (mut out, mut err) = (Full, Vec::new());
    let mut ui = Ui::new(&mut out, &mut err, OutputMode::Human);
    // Act
    let outcome = ui.result("x", &"x");
    // Assert
    assert_eq!(outcome.unwrap_err().stage(), Stage::Run);
}

#[test]
fn error_writes_the_display_form_to_stderr_when_given_an_error() {
    // Arrange
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let error = Error::new(Stage::Run, "boom").with_fix("retry");
    // Act
    {
        let mut ui = Ui::new(&mut out, &mut err, OutputMode::Human);
        ui.error(&error);
    }
    // Assert
    assert_eq!(String::from_utf8(err).unwrap(), format!("{error}\n"));
    assert!(out.is_empty());
}
