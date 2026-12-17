use super::*;
use crate::cli::Cli;

#[test]
fn every_command_is_in_the_registry_and_nothing_else_when_the_tree_is_walked() {
    // Arrange
    let mut pending = vec![(String::new(), <Cli as clap::CommandFactory>::command())];
    let mut leaves = std::collections::BTreeSet::new();
    // Act
    while let Some((prefix, command)) = pending.pop() {
        let mut children = command
            .get_subcommands()
            .filter(|c| c.get_name() != "help")
            .peekable();
        if children.peek().is_none() && !prefix.is_empty() {
            leaves.insert(prefix.clone());
        }
        for child in children {
            let path = if prefix.is_empty() {
                child.get_name().to_string()
            } else {
                format!("{prefix} {}", child.get_name())
            };
            pending.push((path, child.clone()));
        }
    }
    // Assert
    let registered: std::collections::BTreeSet<_> = REGISTRY
        .iter()
        .map(|(path, _)| (*path).to_string())
        .collect();
    assert_eq!(
        registered, leaves,
        "register every command as prompting or not in registry.rs"
    );
    assert_eq!(
        registered.len(),
        REGISTRY.len(),
        "a command is registered twice"
    );
}

#[test]
fn path_of_names_the_registered_path_when_given_each_parsed_command() {
    // Arrange
    let paths: Vec<&str> = REGISTRY.iter().map(|(path, _)| *path).collect();
    // Act
    let parsed: Vec<&str> = paths
        .iter()
        .map(|path| {
            let mut args = vec!["droidless"];
            args.extend(path.split(' '));
            // The arguments a command cannot be parsed without.
            args.extend(match *path {
                "secrets import" => vec!["NAME", "--file", "f"],
                "secrets export" => vec!["NAME", "--out", "f"],
                "secrets rm" => vec!["NAME"],
                "secrets migrate" => vec!["--to", "vault"],
                "session" => vec!["--", "true"],
                "developer use" => vec!["123"],
                "auth service-account import" => vec!["--file", "f"],
                "auth service-account create" | "cloud bootstrap" => vec!["--project-id", "p"],
                "apps create" => vec!["--name", "n", "--package", "p", "--language", "en-US"],
                "tracks show" => vec!["internal"],
                "tracks create" => vec!["beta"],
                "products show"
                | "products delete"
                | "subscriptions show"
                | "subscriptions delete" => vec!["p"],
                "products activate" | "products deactivate" => vec!["p", "--option", "o"],
                "subscriptions activate" | "subscriptions deactivate" => {
                    vec!["s", "--base-plan", "b"]
                }
                "offers list" => vec!["--subscription", "s"],
                "offers show" | "offers activate" | "offers deactivate" | "offers delete" => {
                    vec!["o", "--subscription", "s", "--base-plan", "b"]
                }
                "pricing convert" => vec!["1", "USD"],
                "orders show" | "orders refund" => vec!["GPA.1"],
                "purchases acknowledge product" | "purchases consume" => vec!["--product", "p"],
                "purchases acknowledge subscription" => vec!["--subscription", "s"],
                "purchases revoke" => vec!["--refund", "full"],
                "purchases defer" => vec!["--by", "P1D"],
                "recovery list" => vec!["--version-code", "1"],
                "recovery create" => vec!["--versions", "1"],
                "recovery deploy" | "recovery cancel" | "device-tiers show" => vec!["1"],
                "device-tiers create" => vec!["--file", "f"],
                "notifications setup" => vec!["--cloud-project", "p"],
                "inbox show" => vec!["m1"],
                "vitals query" | "vitals freshness" => vec!["crash"],
                "reports download" => vec!["sales/salesreport_202611.zip"],
                "builds show" | "builds wait" => vec!["1"],
                "builds download" => vec!["1", "--out", "f"],
                "builds symbols upload" => vec!["1", "--file", "f"],
                "testers list" => vec!["--track", "t"],
                "testers add" | "testers remove" => vec!["--track", "t", "g@x.example"],
                "testers lists create" => vec!["QA", "a@example.com"],
                "testers lists update" => vec!["QA", "--add", "a@example.com"],
                "tracks countries show" => vec!["--track", "t"],
                "tracks countries set" => vec!["--track", "t", "BR"],
                "users show" | "users invite" | "users update" | "users remove" => {
                    vec!["a@x.example"]
                }
                "users grants set" => vec!["a@x.example", "--permission", "p"],
                "users grants remove" => vec!["a@x.example"],
                "reviews show" | "reviews reply" => vec!["r1"],
                "upload" => vec!["app.aab"],
                "signing upload-key import" => vec!["old.jks"],
                "signing enroll" => vec!["--kms-key", "k"],
                "signing rotate" => vec![
                    "--kms-key",
                    "k",
                    "--certificate",
                    "c",
                    "--lineage",
                    "l",
                    "--reason",
                    "other",
                ],
                "testing share" => vec!["app.aab"],
                "release create" => vec!["--version-code", "1"],
                "release promote" => vec!["--from", "a", "--to", "b"],
                "release notes" => vec!["--track", "t"],
                "release submit" => vec!["--version-code", "1"],
                "release rollout set" => vec!["0.5", "--track", "t"],
                "release rollout halt" | "release rollout resume" | "release rollout complete" => {
                    vec!["--track", "t"]
                }
                "api" => vec!["GET", "/androidpublisher/v3/x"],
                "__agent" => vec!["--endpoint", "e", "--maximum", "1"],
                _ => Vec::new(),
            });
            let cli = <Cli as clap::Parser>::try_parse_from(args).unwrap();
            path_of(&cli.command)
        })
        .collect();
    // Assert
    assert_eq!(parsed, paths);
}

#[test]
fn prompts_of_is_never_when_given_a_stage_that_reads_no_stored_secret() {
    // Arrange
    let stages = ["prepare", "check"];
    // Act
    let prompts: Vec<Prompts> = stages
        .iter()
        .map(|stage| {
            let cli = <Cli as clap::Parser>::try_parse_from(["droidless", stage]).unwrap();
            prompts_of(&cli.command)
        })
        .collect();
    // Assert
    assert_eq!(prompts, [Prompts::Never; 2]);
}

#[test]
fn prompts_of_may_ask_when_given_a_stage_that_reads_a_stored_secret() {
    // Arrange: a locked vault asks its passphrase for the key or the API credential.
    let stages = ["build", "sign", "run"];
    // Act
    let prompts: Vec<Prompts> = stages
        .iter()
        .map(|stage| {
            let cli = <Cli as clap::Parser>::try_parse_from(["droidless", stage]).unwrap();
            prompts_of(&cli.command)
        })
        .collect();
    // Assert
    assert_eq!(prompts, [Prompts::MayAsk; 3]);
}

#[test]
fn prompts_of_is_never_for_inspect_and_may_ask_for_clean_when_both_are_parsed() {
    // Arrange
    let commands = ["inspect", "clean"];
    // Act
    let prompts: Vec<Prompts> = commands
        .iter()
        .map(|command| {
            let cli = <Cli as clap::Parser>::try_parse_from(["droidless", command]).unwrap();
            prompts_of(&cli.command)
        })
        .collect();
    // Assert
    assert_eq!(prompts, [Prompts::Never, Prompts::MayAsk]);
}

/// Every command that can read a stored secret's value, and so meet a locked vault: the API
/// credential of a Play call, or the upload key and its password.
const READS_THE_STORE: &[&str] = &[
    "api",
    "apps list",
    "apps show",
    "apps update",
    "tracks list",
    "tracks show",
    "tracks create",
    "testers list",
    "testers add",
    "testers remove",
    "users list",
    "users show",
    "users invite",
    "users update",
    "users remove",
    "users grants set",
    "users grants remove",
    "reviews list",
    "reviews show",
    "reviews reply",
    "reports list",
    "reports download",
    "builds list",
    "builds show",
    "builds wait",
    "builds download",
    "builds symbols upload",
    "provision plan",
    "provision apply",
    "store push",
    "store pull",
    "store data-safety push",
    "build",
    "sign",
    "upload",
    "run",
    "testing share",
    "release create",
    "release promote",
    "release notes",
    "release status",
    "release submit",
    "release rollout set",
    "release rollout halt",
    "release rollout resume",
    "release rollout complete",
    "next-build",
    "live-check",
];

#[test]
fn commands_that_read_the_store_are_may_ask_when_the_registry_is_read() {
    // Arrange
    let registered: Vec<&str> = REGISTRY.iter().map(|(path, _)| *path).collect();
    // Act
    let never: Vec<&str> = READS_THE_STORE
        .iter()
        .copied()
        .filter(|path| prompts_at(path) == Prompts::Never)
        .collect();
    // Assert
    assert!(
        READS_THE_STORE.iter().all(|path| registered.contains(path)),
        "a command of the list is not registered"
    );
    assert!(never.is_empty(), "registered as never prompting: {never:?}");
}
