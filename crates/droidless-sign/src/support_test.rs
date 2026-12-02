//! What the tests of this crate share: scripted outputs, PEM text and the check that no secret
//! reaches an argument.

use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Command, Env, Output};
use zeroize::Zeroizing;

/// The JDK home the scripted tests name; nothing runs from it.
pub(crate) const JAVA_HOME: &str = "/jdk";

/// The bytes a scripted `keytool` writes as the keystore: the start of a PKCS #12 file, which no
/// argument's text can hold.
pub(crate) const KEYSTORE: &[u8] = &[
    0x30, 0x82, 0x0a, 0x1f, 0x02, 0x01, 0x03, 0x30, 0x82, 0x09, 0xd8, 0x06, 0x09, 0x2a, 0x86, 0x48,
];

/// What a scripted run does before it answers, such as writing the file a tool would write.
pub(crate) type Effect = Box<dyn Fn(&Command) -> std::io::Result<()> + Send + Sync>;

pub(crate) fn java_home() -> &'static Path {
    Path::new(JAVA_HOME)
}

pub(crate) fn output(status: i32, stdout: &[u8], stderr: &[u8]) -> Output {
    Output {
        status,
        stdout: Zeroizing::new(stdout.to_vec()),
        stderr: Zeroizing::new(stderr.to_vec()),
    }
}

pub(crate) fn ok(stdout: &[u8]) -> Output {
    output(0, stdout, b"")
}

/// A certificate as `keytool -exportcert -rfc` prints it.
pub(crate) fn pem(der: &[u8]) -> String {
    let body = STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        lines.join("\n")
    )
}

/// The argument after `flag`.
pub(crate) fn after(command: &Command, flag: &str) -> PathBuf {
    let at = command.args.iter().position(|a| a == flag).unwrap();
    PathBuf::from(&command.args[at + 1])
}

/// Fails when an argument holds any of `secrets` or any 8-byte run of one.
pub(crate) fn assert_secret_free(commands: &[Command], secrets: &[&[u8]]) {
    for command in commands {
        for arg in &command.args {
            for secret in secrets {
                let width = secret.len().min(8);
                let leaked = secret
                    .windows(width)
                    .any(|run| arg.as_bytes().windows(width).any(|w| w == run));
                assert!(!leaked, "an argument of {} holds a secret", command.program);
            }
        }
    }
}

/// The names of the command's secret variables.
pub(crate) fn secret_names(command: &Command) -> Vec<&str> {
    command
        .secret_env
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

/// The value of the command's secret variable `name`.
pub(crate) fn secret_value<'c>(command: &'c Command, name: &str) -> &'c str {
    command
        .secret_env
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, value)| value.as_str())
        .unwrap()
}

/// The JDK at `JAVA_HOME`, when the real-JDK tests are asked for.
pub(crate) fn real_java_home() -> PathBuf {
    let env = Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_REAL_JDK"), Some("1"));
    PathBuf::from(env.get("JAVA_HOME").unwrap())
}

/// Fails when a command's child would see a variable of the upload key `MY_KEY` or its password,
/// or their `_FILE` twins, all of which the parent exports.
pub(crate) fn assert_key_variables_kept(commands: &[Command]) {
    let parent = Env::from_pairs([
        ("MY_KEY", "a2V5c3RvcmU="),
        ("MY_KEY_FILE", "/keys/upload.p12"),
        ("MY_KEY_PASSWORD", "hunter2-store-password"),
        ("MY_KEY_PASSWORD_FILE", "/keys/password"),
        ("PATH", "/bin"),
    ]);
    for command in commands {
        let names: Vec<String> = droidless_core::child_env(&parent, command)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(
            names.iter().all(|name| !name.starts_with("MY_KEY")),
            "{}: {names:?}",
            command.program
        );
        assert!(
            names.iter().any(|name| name == "PATH"),
            "{}",
            command.program
        );
    }
}
