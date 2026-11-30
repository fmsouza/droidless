use super::*;

#[test]
fn run_returns_the_scripted_outputs_in_order_when_called_twice() {
    // Arrange
    let first = Output {
        status: 0,
        stdout: b"a".to_vec(),
        stderr: vec![],
    };
    let second = Output {
        status: 3,
        stdout: vec![],
        stderr: b"b".to_vec(),
    };
    let runner = ScriptedProcessRunner::new()
        .then(first.clone())
        .then(second.clone());
    // Act
    let got = [
        runner.run(&Command::new("one")).unwrap(),
        runner.run(&Command::new("two")).unwrap(),
    ];
    // Assert
    assert_eq!(got, [first, second]);
    assert_eq!(
        runner
            .ran()
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
        ["one", "two"]
    );
}
