use super::*;

#[test]
fn no_option_is_named_like_a_secret_when_the_whole_command_tree_is_walked() {
    // Arrange
    let forbidden = [
        "password",
        "passphrase",
        "secret",
        "token",
        "private-key",
        "credential",
        "cookie",
        "keystore",
        "api-key",
    ];
    let mut pending = vec![<Cli as clap::CommandFactory>::command()];
    let mut offenders = Vec::new();
    // Act
    while let Some(command) = pending.pop() {
        for arg in command.get_arguments() {
            let name = arg
                .get_long()
                .unwrap_or_else(|| arg.get_id().as_str())
                .to_ascii_lowercase();
            if forbidden.iter().any(|word| name.contains(word)) {
                offenders.push(format!("{} --{name}", command.get_name()));
            }
        }
        pending.extend(command.get_subcommands().cloned());
    }
    // Assert
    assert!(
        offenders.is_empty(),
        "secrets never come from argv: {offenders:?}"
    );
}
