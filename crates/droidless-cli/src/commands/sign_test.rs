use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
use droidless_core::{Arch, Command, Os, Output, Platform, child_env};
use droidless_secrets::system_adapter;
use droidless_testkit::{
    BundleFixture, KeyAlgorithm, ManifestFixture, ScriptedProcessRunner, fake_jdk,
    secrets_outside_stdin, sha256_hex, x509_certificate,
};
use serde_json::Value;

use crate::home::{Home, Ran};

const YML: &[u8] = b"package: com.example.app\n";
const PASSWORD: &str = "hunter2-store-password";
/// What the keystore is: PKCS #12's start, then long printable runs, so a leak of the raw bytes
/// or of their base64 is text an argument could hold.
const KEYSTORE: &[u8] =
    b"\x30\x82\x0a\x1fPKCS12-FIXTURE-KEYSTORE-bytes-0123456789-abcdefghijklmnopqrstuvwxyz-END";
const NOT_AFTER: &str = "2052-04-17T12:00:00Z";

fn der() -> Vec<u8> {
    x509_certificate(KeyAlgorithm::Rsa, NOT_AFTER)
}

fn pem() -> String {
    let body = STANDARD.encode(der());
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

fn ok(stdout: &[u8]) -> Output {
    Output {
        status: 0,
        stdout: stdout.to_vec().into(),
        stderr: Default::default(),
    }
}

fn failed() -> Output {
    Output {
        status: 1,
        stdout: Default::default(),
        stderr: b"jarsigner: unable to sign".to_vec().into(),
    }
}

fn unsigned() -> BundleFixture {
    BundleFixture::new().manifest("base", &ManifestFixture::default())
}

/// The argument after `flag`.
fn after(command: &Command, flag: &str) -> String {
    let at = command.args.iter().position(|a| a == flag).unwrap();
    command.args[at + 1].clone()
}

/// A home with a JDK 17, an upload key and its password in the environment.
fn home() -> Home {
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    home.with_env("JAVA_HOME", &jdk.display().to_string())
        .with_env("DROIDLESS_UPLOAD_KEYSTORE", &STANDARD.encode(KEYSTORE))
        .with_env("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", PASSWORD)
}

/// `keytool` prints the certificate, `jarsigner` signs, `jarsigner -verify` accepts.
fn signing() -> ScriptedProcessRunner {
    ScriptedProcessRunner::new()
        .then(ok(pem().as_bytes()))
        .then_doing(
            ok(b""),
            Box::new(|command| {
                unsigned()
                    .signed(&der())
                    .write(Path::new(&after(command, "-signedjar")))
                    .map_err(|e| std::io::Error::other(e.to_string()))
            }),
        )
        .then(ok(b"jar verified."))
}

/// The check stage of `project`, finished with the unsigned bundle.
fn checked(project: &Path) -> Vec<u8> {
    let bytes = unsigned().bytes();
    let partial = BuildDir::new(project).begin(StageName::Check).unwrap();
    let path = partial.path().join("app.aab");
    std::fs::write(&path, &bytes).unwrap();
    let output = FileRecord::of("app.aab", &path).unwrap();
    partial
        .finish(&StageRecord {
            stage: StageName::Check,
            droidless: "0.0.0".to_owned(),
            started_at: "2026-12-01T10:00:00Z".to_owned(),
            finished_at: "2026-12-01T10:00:01Z".to_owned(),
            input: None,
            output: Some(output),
        })
        .unwrap();
    bytes
}

fn sign(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["sign", "--project", &path, "--json"];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn signed_dir(project: &Path) -> PathBuf {
    project.join(".droidless/build/sign")
}

fn keystores(home: &Home) -> Vec<PathBuf> {
    let dir = droidless_sign::keystore_dir(&home.dirs).unwrap();
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn sign_signs_the_checked_bundle_and_removes_the_keystore_when_jarsigner_succeeds() {
    // Arrange
    let home = home().with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(keystores(&home).is_empty());
    let done = signed_dir(&project);
    let signed = std::fs::read(done.join("app.aab")).unwrap();
    let record = read_json(&done.join("sign.json"));
    let fingerprint = droidless_artifact::Certificate::parse(&der())
        .unwrap()
        .sha256;
    assert_eq!(record["certificateSha256"], fingerprint.as_str());
    assert_eq!(record["alias"], "upload");
    assert_eq!(record["keyOrigin"], "DROIDLESS_UPLOAD_KEYSTORE");
    let stage = read_json(&done.join("stage.json"));
    assert_eq!(stage["stage"], "sign");
    assert_eq!(stage["output"]["sha256"], sha256_hex(&signed));
    assert_eq!(ran.json()["certificateSha256"], fingerprint.as_str());
}

#[test]
fn sign_removes_the_keystore_when_jarsigner_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(ok(pem().as_bytes()))
        .then(failed());
    let home = home().with_runner(runner);
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(keystores(&home).is_empty());
    assert!(!signed_dir(&project).exists());
    assert!(!ran.messages.contains(PASSWORD), "{}", ran.messages);
}

#[test]
fn sign_puts_no_password_or_keystore_byte_in_any_argument_when_jarsigner_signs() {
    // Arrange
    let home = home().with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 3);
    let std_text = STANDARD.encode(KEYSTORE);
    let url_text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(KEYSTORE);
    let holds = |text: &str| {
        let raw = KEYSTORE
            .windows(8)
            .any(|window| text.as_bytes().windows(8).any(|run| run == window));
        let encoded = [&std_text, &url_text].into_iter().any(|encoded| {
            encoded
                .as_bytes()
                .windows(16)
                .any(|window| text.as_bytes().windows(16).any(|run| run == window))
        });
        raw || encoded
    };
    for command in &commands {
        for arg in &command.args {
            assert!(!arg.contains(PASSWORD), "{arg}");
            assert!(!holds(arg), "an argument holds the keystore: {arg}");
        }
        for (name, value) in &command.env {
            assert!(!holds(value), "{name} holds the keystore");
        }
        for (name, value) in &command.secret_env {
            assert!(!holds(value), "{name} holds the keystore");
        }
    }
}

#[test]
fn jdk_tools_never_see_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange: `java` on PATH is Apple's stub, so `java_home` finds the JDK.
    let jdk = tempfile::tempdir().unwrap();
    fake_jdk(jdk.path(), "17.0.9").unwrap();
    let home = Home::new(&[])
        .with_env("PATH", "/usr/bin")
        .with_env("MY_KEY", &STANDARD.encode(KEYSTORE))
        .with_env("MY_KEY_PASSWORD", PASSWORD)
        .with_runner(
            ScriptedProcessRunner::new()
                .then(ok(jdk.path().display().to_string().as_bytes()))
                .then(ok(pem().as_bytes()))
                .then_doing(
                    ok(b""),
                    Box::new(|command| {
                        unsigned()
                            .signed(&der())
                            .write(Path::new(&after(command, "-signedjar")))
                            .map_err(|e| std::io::Error::other(e.to_string()))
                    }),
                )
                .then(ok(b"jar verified.")),
        );
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\nsigning:\n  uploadKey: MY_KEY\n",
    )]);
    checked(&project);
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    let path = project.display().to_string();
    // Act
    let ran = home.run_seams(&["sign", "--project", &path], false, "", seams);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<&str> = commands
        .iter()
        .map(|command| Path::new(&command.program).file_stem().unwrap())
        .map(|stem| stem.to_str().unwrap())
        .collect();
    assert_eq!(programs, ["java_home", "keytool", "jarsigner", "jarsigner"]);
    for command in &commands {
        let names: Vec<String> = child_env(&home.env, command)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(
            names.iter().all(|name| !name.starts_with("MY_KEY")),
            "{}: {names:?}",
            command.program
        );
    }
}

#[test]
fn sign_is_exit_14_naming_droidless_check_when_nothing_is_checked() {
    // Arrange
    let home = home().with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    // Act
    let ran = sign(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[sign] no checked bundle in .droidless/build/check — run droidless check"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

/// A home with a JDK 17 whose upload key and its password are in a locked vault, which
/// `answers` unlock.
fn vault_home(answers: &[&str]) -> Home {
    let home = Home::new(answers);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    home.with_env("JAVA_HOME", &jdk.display().to_string())
}

#[test]
fn sign_asks_the_vault_passphrase_once_when_the_key_is_in_a_locked_vault() {
    // Arrange
    let home = vault_home(&[crate::home::PASS]).with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    let path = project.display().to_string();
    // Act
    let ran = home.run(&["sign", "--project", &path, "--json"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    assert!(
        !ran.messages.contains("report this as a bug"),
        "{}",
        ran.messages
    );
    assert!(signed_dir(&project).join("app.aab").exists());
}

#[test]
fn sign_is_exit_23_and_runs_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = vault_home(&[crate::home::PASS]).with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    let path = project.display().to_string();
    // Act
    let ran = home.run(&["--no-input", "sign", "--project", &path], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.messages.starts_with("[input] "), "{}", ran.messages);
    assert!(
        !ran.messages.contains("report this as a bug"),
        "{}",
        ran.messages
    );
    assert!(home.asker.asked().is_empty());
    assert!(home.runner.ran().is_empty());
}

#[test]
fn sign_gives_jarsigner_the_key_password_when_a_raw_stored_jks_has_its_own() {
    // Arrange: a JKS stored with `secrets import` (no fields), and its key password in CI.
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    let home = home
        .with_env("JAVA_HOME", &jdk.display().to_string())
        .with_env("DROIDLESS_UPLOAD_KEY_PASSWORD", "jks-own-key-password")
        .with_runner(signing());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let keypass: Vec<&str> = commands[1]
        .secret_env
        .iter()
        .filter(|(name, _)| name == "DROIDLESS_JARSIGNER_KEYPASS")
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(keypass, ["jks-own-key-password"]);
}

#[test]
fn sign_runs_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    let home = home.with_env("JAVA_HOME", &jdk.display().to_string());
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert_eq!(home.system.gets(), 0);
    assert!(keystores(&home).is_empty());
    assert!(!signed_dir(&project).exists());
    assert_eq!(ran.json()["dryRun"], true);
}

// `sign --docker` (M7b D11): every `docker` command is answered by the scripted runner.

/// What `docker context inspect` prints for a daemon on this machine.
const LOCAL: &str = "unix:///var/run/docker.sock\n";
/// What `docker info --format '{{.SecurityOptions}}'` prints for a daemon run as root.
const ROOTFUL: &str = "[name=seccomp,profile=builtin name=cgroupns]\n";

/// The tag of droidless's own JDK 17 image.
fn own_tag() -> String {
    let recipe = droidless_sdk::image_recipe(17, droidless_sdk::Kit::Base).unwrap();
    droidless_sdk::Docker::image_tag(
        env!("CARGO_PKG_VERSION"),
        17,
        droidless_sdk::Kit::Base,
        &recipe,
    )
}

/// The recipe label `docker image inspect` prints for droidless's own JDK 17 image.
fn recipe() -> String {
    own_tag().rsplit('-').next().unwrap().to_owned()
}

/// A home with the upload key and its password in the environment, and no JDK at all.
fn docker_home() -> Home {
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.with_env("DROIDLESS_UPLOAD_KEYSTORE", &STANDARD.encode(KEYSTORE))
        .with_env("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", PASSWORD)
}

/// What the sign container prints for the fixture's RSA certificate.
fn printed() -> String {
    format!("{}droidless-sigalg: SHA256withRSA\n", pem())
}

/// The host directory a sign container binds at `/out`.
fn bound_out(command: &Command) -> PathBuf {
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("type=bind,source="))
        .and_then(|rest| rest.strip_suffix(",target=/out"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// A runner whose daemon is local and run as root, whose own image is here, then `container`.
fn docker_ready(container: Output, effect: Option<Effect>) -> ScriptedProcessRunner {
    let runner = ScriptedProcessRunner::new()
        .then(ok(b"linux\n"))
        .then(ok(LOCAL.as_bytes()))
        .then(ok(format!("{}\n", recipe()).as_bytes()))
        .then(ok(ROOTFUL.as_bytes()));
    match effect {
        Some(effect) => runner.then_doing(container, effect),
        None => runner.then(container),
    }
}

type Effect = Box<dyn Fn(&Command) -> std::io::Result<()> + Send + Sync>;

/// A sign container that finds `unsigned` at `/out/unsigned.aab`, else fails, and writes the
/// bundle `signer` signed at `/out/app.aab`.
fn signs_copy_of(unsigned_bytes: Vec<u8>, signer: Vec<u8>) -> Effect {
    Box::new(move |command| {
        let out = bound_out(command);
        if std::fs::read(out.join("unsigned.aab"))? != unsigned_bytes {
            return Err(std::io::Error::other("the container got another bundle"));
        }
        unsigned()
            .signed(&signer)
            .write(&out.join("app.aab"))
            .map_err(|e| std::io::Error::other(e.to_string()))
    })
}

/// The first argument of each `docker` command that ran.
fn docker_steps(home: &Home) -> Vec<String> {
    home.runner
        .ran()
        .iter()
        .map(|command| command.args[0].clone())
        .collect()
}

/// The sign container among what ran.
fn sign_container(home: &Home) -> Command {
    home.runner
        .ran()
        .into_iter()
        .find(|command| command.args.first().is_some_and(|arg| arg == "run"))
        .unwrap()
}

/// Fails when the sign container holds the upload key anywhere but on its stdin: the password or
/// any 8-byte run of the keystore, raw or in base64, in an argument or the environment, or an `-e`
/// naming a password.
fn assert_no_secret_outside_stdin(container: &Command) {
    let found = secrets_outside_stdin(container, &[PASSWORD.as_bytes()], KEYSTORE);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn sign_docker_signs_a_copy_and_mounts_only_out_when_given_a_check_stage() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[("droidless.yml", YML)]);
    let bytes = checked(&project);
    let home = home.with_runner(docker_ready(
        ok(printed().as_bytes()),
        Some(signs_copy_of(bytes.clone(), der())),
    ));
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        docker_steps(&home),
        ["version", "context", "image", "info", "run"]
    );
    let container = sign_container(&home);
    let canonical = droidless_core::fs::canonicalize(&project).unwrap();
    assert_eq!(
        bound_out(&container),
        canonical.join(".droidless/build/sign.partial")
    );
    let mounts = container
        .args
        .iter()
        .filter(|arg| arg.as_str() == "--mount" || arg.as_str() == "-v")
        .count();
    assert_eq!(mounts, 1, "{:?}", container.args);
    assert!(!container.args.iter().any(|arg| arg.contains("/check")));
    assert!(container.args.contains(&own_tag()), "{:?}", container.args);
    assert!(container.stdin.is_some());
    assert_no_secret_outside_stdin(&container);
    let done = signed_dir(&project);
    assert!(done.join("app.aab").exists());
    assert!(!done.join("unsigned.aab").exists());
    let stage = read_json(&done.join("stage.json"));
    assert_eq!(stage["input"]["sha256"], sha256_hex(&bytes));
    let json = ran.json();
    assert_eq!(json["docker"]["image"], own_tag().as_str());
    let fingerprint = droidless_artifact::Certificate::parse(&der())
        .unwrap()
        .sha256;
    assert_eq!(json["certificateSha256"], fingerprint.as_str());
    assert_eq!(
        read_json(&done.join("sign.json"))["certificateSha256"],
        fingerprint.as_str()
    );
    assert!(keystores(&home).is_empty());
}

#[test]
fn sign_docker_removes_the_container_when_the_sign_fails() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    let home = home.with_runner(docker_ready(failed(), None).then(ok(b"")));
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_no_secret_outside_stdin(&sign_container(&home));
    assert_eq!(ran.code, 14, "{}", ran.messages);
    let ran_commands = home.runner.ran();
    let name = after(&sign_container(&home), "--name");
    assert!(name.starts_with("droidless-sign-"), "{name}");
    assert_eq!(
        ran_commands.last().unwrap().args,
        ["rm".to_owned(), "-f".to_owned(), name]
    );
    assert!(!signed_dir(&project).exists());
    assert!(!project.join(".droidless/build/sign.partial").exists());
    assert!(!ran.messages.contains(PASSWORD), "{}", ran.messages);
}

#[test]
fn sign_docker_is_exit_14_when_the_signer_is_not_the_printed_certificate() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[("droidless.yml", YML)]);
    let bytes = checked(&project);
    let other = x509_certificate(KeyAlgorithm::Rsa, "2049-01-01T00:00:00Z");
    let home = home.with_runner(docker_ready(
        ok(printed().as_bytes()),
        Some(signs_copy_of(bytes, other)),
    ));
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_no_secret_outside_stdin(&sign_container(&home));
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages.contains("is not the upload key's"),
        "{}",
        ran.messages
    );
    assert!(!signed_dir(&project).exists());
}

#[test]
fn sign_docker_is_exit_14_when_the_docker_daemon_is_not_on_this_machine() {
    // Arrange
    let home = docker_home().with_runner(
        ScriptedProcessRunner::new()
            .then(ok(b"linux\n"))
            .then(ok(b"ssh://me@build.example.com\n")),
    );
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[sign] the docker daemon at ssh://me@build.example.com is not on this machine; \
             droidless sends the upload key only to a local daemon — use a local docker \
             context, or sign without --docker"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version", "context"]);
    assert!(!signed_dir(&project).exists());
}

#[test]
fn sign_docker_uses_droidless_image_when_droidless_yml_names_another_image() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\nimage: example/builder:1\n",
    )]);
    let bytes = checked(&project);
    let home = home.with_runner(docker_ready(
        ok(printed().as_bytes()),
        Some(signs_copy_of(bytes, der())),
    ));
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_no_secret_outside_stdin(&sign_container(&home));
    assert_eq!(ran.code, 0, "{}", ran.messages);
    for command in home.runner.ran() {
        assert!(
            !command
                .args
                .iter()
                .any(|arg| arg.contains("example/builder")),
            "{:?}",
            command.args
        );
    }
    let inspect = &home.runner.ran()[2];
    assert_eq!(inspect.args.last(), Some(&own_tag()));
    assert!(sign_container(&home).args.contains(&own_tag()));
}

#[test]
fn sign_docker_is_refused_when_a_password_holds_a_line_break() {
    // Arrange
    let home = docker_home()
        .with_env(
            "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
            "first-half-of-it\nsecond-half-of-it",
        )
        .with_runner(ScriptedProcessRunner::new().then(ok(b"linux\n")));
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[sign] a password of the upload key holds a line break"),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("second-half"), "{}", ran.messages);
    assert_eq!(docker_steps(&home), ["version"]);
    assert!(!project.join(".droidless/build/sign.partial").exists());
}

#[test]
fn sign_docker_dry_run_needs_no_host_jdk_when_the_key_is_located() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(ok(b"linux\n"))
            .then(ok(LOCAL.as_bytes()))
            .then(Output {
                status: 1,
                stdout: Default::default(),
                stderr: b"Error: No such image".to_vec().into(),
            }),
    );
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &["--docker", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(docker_steps(&home), ["version", "context", "image"]);
    assert_eq!(home.system.gets(), 0);
    assert!(!signed_dir(&project).exists());
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["passwordHeld"], true);
    assert_eq!(json["docker"]["image"], own_tag().as_str());
    assert_eq!(json["docker"]["present"], false);
}

#[test]
fn sign_container_runs_as_the_user_when_on_linux() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[("droidless.yml", YML)]);
    let bytes = checked(&project);
    let home = home.with_runner(docker_ready(
        ok(printed().as_bytes()),
        Some(signs_copy_of(bytes, der())),
    ));
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };
    seams.user_id = 1234;
    seams.group_id = 5678;
    let path = project.display().to_string();
    // Act
    let ran = home.run_seams(&["sign", "--docker", "--project", &path], false, "", seams);
    // Assert
    assert_no_secret_outside_stdin(&sign_container(&home));
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let info = &home.runner.ran()[3];
    assert_eq!(info.args, ["info", "--format", "{{.SecurityOptions}}"]);
    let container = sign_container(&home);
    assert_eq!(after(&container, "--user"), "1234:5678");
}

#[test]
fn sign_docker_is_exit_2_naming_binfmt_before_any_image_when_amd64_cannot_exec() {
    // Arrange
    let home = docker_home();
    let project = home.project(&[("droidless.yml", YML)]);
    checked(&project);
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(ok(b"linux\n"))
            .then(Output {
                status: 255,
                stdout: Default::default(),
                stderr: b"exec /usr/bin/true: exec format error\n".to_vec().into(),
            })
            .then(ok(LOCAL.as_bytes()))
            .then(failed()),
    );
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Linux,
        arch: Arch::Aarch64,
    };
    let path = project.display().to_string();
    // Act
    let ran = home.run_seams(&["sign", "--docker", "--project", &path], false, "", seams);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] this system's docker cannot run linux/amd64 programs (exec format error) — \
             install amd64 emulation for docker with binfmt"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version", "run"]);
    assert!(!signed_dir(&project).exists());
}

#[test]
fn sign_docker_is_exit_2_naming_wsl_before_reading_anything_when_the_host_is_windows() {
    // Arrange
    let home = docker_home();
    // Not YAML: a sign that read droidless.yml would fail in the config stage.
    let project = home.project(&[("droidless.yml", b"package: [\n")]);
    let home = home.with_runner(ScriptedProcessRunner::new().then(ok(b"linux\n")));
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    let path = project.display().to_string();
    // Act
    let ran = home.run_seams(&["sign", "--docker", "--project", &path], false, "", seams);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn sign_docker_signs_with_droidless_s_jdk_21_image_when_droidless_yml_says_jdk_25() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(ok(b"linux\n"))
            .then(ok(LOCAL.as_bytes()))
            .then(failed()),
    );
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\njdk: 25\nimage: ghcr.io/me/android:25\n",
    )]);
    checked(&project);
    // Act
    let ran = sign(&home, &project, &["--docker", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let recipe = droidless_sdk::image_recipe(21, droidless_sdk::Kit::Base).unwrap();
    let tag = droidless_sdk::Docker::image_tag(
        env!("CARGO_PKG_VERSION"),
        21,
        droidless_sdk::Kit::Base,
        &recipe,
    );
    assert_eq!(ran.json()["docker"]["image"], tag.as_str());
}
