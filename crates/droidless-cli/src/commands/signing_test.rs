use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Arch, Command, Os, Output, Platform, child_env};
use droidless_http::Body;
use droidless_http::Method;
use droidless_secrets::{EntryName, Kind, SecretStore, system_adapter};
use droidless_testkit::{KeyAlgorithm, ScriptedProcessRunner, fake_jdk, x509_certificate};
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const ENTRY: &str = "DROIDLESS_UPLOAD_KEYSTORE";
const PASSWORD: &str = "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD";
/// What a scripted `keytool` writes as the keystore.
const KEYSTORE: &[u8] = &[
    0x30, 0x82, 0x0a, 0x1f, 0x02, 0x01, 0x03, 0x30, 0x82, 0x09, 0xd8, 0x06, 0x09, 0x2a, 0x86, 0x48,
];
const NOT_AFTER: &str = "2052-04-17T12:00:00Z";

/// A home whose store is the system's, with a JDK 17 in `JAVA_HOME`.
fn home(answers: &[&str]) -> Home {
    let home = Home::new(answers);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    home.with_env("JAVA_HOME", &jdk.display().to_string())
}

fn ok(stdout: &[u8]) -> Output {
    Output {
        status: 0,
        stdout: stdout.to_vec().into(),
        stderr: Default::default(),
    }
}

fn pem() -> String {
    let der = x509_certificate(KeyAlgorithm::Rsa, NOT_AFTER);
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
fn after(command: &Command, flag: &str) -> String {
    let at = command.args.iter().position(|a| a == flag).unwrap();
    command.args[at + 1].clone()
}

/// A `keytool` that makes the keystore at `-keystore` or `-destkeystore`, then prints the PEM.
fn making(flag: &'static str) -> ScriptedProcessRunner {
    ScriptedProcessRunner::new()
        .then_doing(
            ok(b""),
            Box::new(move |command| std::fs::write(after(command, flag), KEYSTORE)),
        )
        .then(ok(pem().as_bytes()))
}

fn run(home: &Home, args: &[&str], terminal: bool) -> Ran {
    let project = home.project(&[]).display().to_string();
    let mut argv = vec!["--json", "--project", &project];
    argv.extend_from_slice(args);
    home.run(&argv, terminal)
}

fn held(home: &Home, name: &str) -> Option<(droidless_secrets::Entry, Vec<u8>)> {
    home.system
        .get(&EntryName::parse(name).unwrap())
        .unwrap()
        .map(|(entry, secret)| (entry, secret.expose().to_vec()))
}

fn create(home: &Home, extra: &[&str]) -> Ran {
    let mut args = vec!["signing", "upload-key", "create", "--dname", "CN=test"];
    args.extend_from_slice(extra);
    run(home, &args, false)
}

#[test]
fn create_stores_the_keystore_and_its_password_when_keytool_succeeds() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    // Act
    let ran = create(&home, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let (entry, bytes) = held(&home, ENTRY).unwrap();
    assert_eq!(bytes, KEYSTORE);
    assert_eq!(entry.metadata.kind, Kind::UploadKey);
    assert_eq!(entry.metadata.fields["alias"], "upload");
    assert_eq!(entry.metadata.fields["keyAlgorithm"], "rsa");
    assert_eq!(entry.metadata.fields["notAfter"], NOT_AFTER);
    assert!(entry.metadata.fields["certificateSha256"].contains(':'));
    let (password, secret) = held(&home, PASSWORD).unwrap();
    assert_eq!(password.metadata.kind, Kind::Password);
    assert!(!secret.is_empty());
    let json = ran.json();
    assert_eq!(json["entry"], ENTRY);
    assert_eq!(json["alias"], "upload");
    assert_eq!(
        json["certificateSha256"],
        entry.metadata.fields["certificateSha256"].as_str()
    );
    assert_eq!(json["keyAlgorithm"], "rsa");
    assert_eq!(json["notAfter"], NOT_AFTER);
    assert_eq!(json["dryRun"], false);
}

#[test]
fn create_stores_both_entries_under_the_developer_when_one_is_set() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    // Act
    let ran = create(&home, &["--developer", "123", "--alias", "mine"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let (entry, _) = held(&home, &format!("{ENTRY}@123")).unwrap();
    assert_eq!(entry.metadata.developer.as_deref(), Some("123"));
    assert_eq!(entry.metadata.fields["alias"], "mine");
    assert!(held(&home, &format!("{PASSWORD}@123")).is_some());
}

#[test]
fn create_runs_no_keytool_when_the_store_already_holds_the_entry() {
    // Arrange
    let home = home(&[]);
    home.system_with(&[ENTRY]);
    // Act
    let ran = create(&home, &[]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages.starts_with(&format!(
            "[sign] the store already holds {ENTRY} — remove it with droidless secrets rm \
             {ENTRY}, or pass --entry <other>"
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn create_prints_no_password_when_run_with_json() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    // Act
    let ran = create(&home, &[]);
    // Assert
    let (_, password) = held(&home, PASSWORD).unwrap();
    let password = String::from_utf8(password).unwrap();
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.out.contains(&password), "{}", ran.out);
    assert!(!ran.messages.contains(&password), "{}", ran.messages);
    assert!(!ran.out.contains("BEGIN CERTIFICATE"));
    assert!(!ran.out.contains(&STANDARD.encode(KEYSTORE)));
}

#[test]
fn create_says_where_to_register_the_certificate_when_it_succeeds() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    let project = home.project(&[]).display().to_string();
    // Act
    let ran = home.run(
        &[
            "--project",
            &project,
            "signing",
            "upload-key",
            "create",
            "--dname",
            "CN=test",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.starts_with(
            "Made upload key upload in DROIDLESS_UPLOAD_KEYSTORE (certificate SHA-256 "
        ),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("Register it in Play Console: "),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("BEGIN CERTIFICATE"));
}

#[test]
fn create_runs_nothing_when_dry_run() {
    // Arrange
    let home = home(&[]);
    // Act
    let ran = create(&home, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert!(home.system.list().unwrap().is_empty());
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["entry"], ENTRY);
    assert_eq!(json["alias"], "upload");
}

#[test]
fn create_names_the_distinguished_name_given_when_dname_is_passed() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    // Act
    let ran = create(&home, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran = home.runner.ran();
    assert_eq!(after(&ran[0], "-dname"), "CN=test");
    assert_eq!(after(&ran[0], "-alias"), "upload");
}

fn import(home: &Home, terminal: bool, extra: &[&str]) -> Ran {
    let file = home.file("old.jks", "jks").display().to_string();
    let mut args = vec!["signing", "upload-key", "import", &file, "--alias", "old"];
    args.extend_from_slice(extra);
    run(home, &args, terminal)
}

#[test]
fn import_reads_the_password_without_echo_when_at_a_terminal() {
    // Arrange
    let home = home(&["store-pw", "key-pw"]).with_runner(making("-destkeystore"));
    // Act
    let ran = import(&home, true, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.asker.asked(),
        [
            "Keystore password",
            "Key password (press Enter if it is the store's)"
        ]
    );
    let keytool = &home.runner.ran()[0];
    let names: Vec<&str> = keytool.secret_env.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"DROIDLESS_KEYTOOL_SRCSTOREPASS"));
    assert!(names.contains(&"DROIDLESS_KEYTOOL_SRCKEYPASS"));
    assert!(
        keytool
            .args
            .iter()
            .all(|a| !a.contains("store-pw") && !a.contains("key-pw"))
    );
    let (entry, bytes) = held(&home, ENTRY).unwrap();
    assert_eq!(bytes, KEYSTORE);
    assert_eq!(entry.metadata.fields["alias"], "old");
    assert!(held(&home, PASSWORD).is_some());
}

#[test]
fn import_leaves_the_key_password_out_when_the_answer_is_empty() {
    // Arrange
    let home = home(&["store-pw", ""]).with_runner(making("-destkeystore"));
    // Act
    let ran = import(&home, true, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let keytool = &home.runner.ran()[0];
    assert!(!keytool.args.contains(&"-srckeypass:env".to_owned()));
}

#[test]
fn import_takes_the_password_from_the_environment_when_set() {
    // Arrange
    let home = home(&[])
        .with_env("DROIDLESS_IMPORT_STORE_PASSWORD", "env-pw")
        .with_env("DROIDLESS_IMPORT_KEY_PASSWORD", "env-key-pw")
        .with_runner(making("-destkeystore"));
    // Act
    let ran = import(&home, false, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    let keytool = &home.runner.ran()[0];
    let value = keytool
        .secret_env
        .iter()
        .find(|(n, _)| n == "DROIDLESS_KEYTOOL_SRCSTOREPASS")
        .map(|(_, v)| v.as_str());
    assert_eq!(value, Some("env-pw"));
    let key = keytool
        .secret_env
        .iter()
        .find(|(n, _)| n == "DROIDLESS_KEYTOOL_SRCKEYPASS")
        .map(|(_, v)| v.as_str());
    assert_eq!(key, Some("env-key-pw"));
    assert!(held(&home, ENTRY).is_some());
}

#[test]
fn import_refuses_and_runs_nothing_when_the_stored_names_are_set_in_the_environment() {
    // Arrange
    let variables = [
        ENTRY,
        "DROIDLESS_UPLOAD_KEYSTORE_FILE",
        PASSWORD,
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD_FILE",
    ];
    // Act
    let ran: Vec<(Home, Ran)> = variables
        .iter()
        .map(|variable| {
            let home = home(&[]).with_env(variable, "x");
            let ran = import(&home, false, &[]);
            (home, ran)
        })
        .collect();
    // Assert
    for (variable, (home, ran)) in variables.iter().zip(&ran) {
        assert_eq!(ran.code, 14, "{variable}: {}", ran.messages);
        assert!(
            ran.messages.starts_with(&format!(
                "[sign] {variable} is set and would hide the upload key droidless stores — unset it"
            )),
            "{}",
            ran.messages
        );
        assert!(home.runner.ran().is_empty());
        assert!(home.system.list().unwrap().is_empty());
    }
}

#[test]
fn create_refuses_and_runs_nothing_when_the_password_is_set_in_the_environment() {
    // Arrange
    let home = home(&[]).with_env(PASSWORD, "old");
    // Act
    let ran = create(&home, &[]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages.starts_with(&format!(
            "[sign] {PASSWORD} is set and would hide the upload key droidless stores — unset it"
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn create_makes_the_developers_entry_when_only_the_bare_one_is_stored() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    home.system_with(&[ENTRY]);
    // Act
    let ran = create(&home, &["--developer", "123"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(held(&home, &format!("{ENTRY}@123")).is_some());
    assert_eq!(
        held(&home, ENTRY).unwrap().1,
        crate::home::stored_value(ENTRY).expose()
    );
}

#[test]
fn import_asks_nothing_and_fails_when_there_is_no_password_and_no_terminal() {
    // Arrange
    let home = home(&["unused"]);
    // Act
    let ran = import(&home, false, &[]);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert!(home.system.list().unwrap().is_empty());
}

fn show(home: &Home) -> Ran {
    run(home, &["signing", "upload-key", "show"], false)
}

#[test]
fn show_prints_metadata_without_opening_the_value_when_asked() {
    // Arrange
    let home = home(&[]).with_runner(making("-keystore"));
    assert_eq!(create(&home, &[]).code, 0);
    let before = home.system.gets();
    // Act
    let ran = show(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.system.gets(), before);
    let json = ran.json();
    assert_eq!(json["entry"], ENTRY);
    assert_eq!(json["source"], "store");
    assert_eq!(json["alias"], "upload");
    assert_eq!(json["keyAlgorithm"], "rsa");
    assert_eq!(json["notAfter"], NOT_AFTER);
    assert_eq!(json["passwordHeld"], true);
    assert!(json["certificateSha256"].as_str().unwrap().contains(':'));
}

#[test]
fn show_names_the_variable_when_the_environment_holds_the_key() {
    // Arrange
    let home = home(&[]).with_env(ENTRY, "AAAA");
    // Act
    let ran = show(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["source"], "environment");
    assert_eq!(ran.json()["passwordHeld"], false);
}

#[test]
fn show_is_an_error_when_nothing_holds_the_key() {
    // Arrange
    let home = home(&[]);
    // Act
    let ran = show(&home);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    assert!(
        ran.messages.starts_with("[sign] no upload key: "),
        "{}",
        ran.messages
    );
}

/// A home holding an upload key made by the scripted `create`, and a runner for `export`: the
/// certificate it prints.
fn holding_key() -> Home {
    let home = home(&[]).with_runner(making("-keystore"));
    assert_eq!(create(&home, &[]).code, 0);
    let runner = ScriptedProcessRunner::new().then(ok(pem().as_bytes()));
    home.with_runner(runner)
}

#[test]
fn export_writes_the_pem_when_out_is_given() {
    // Arrange
    let home = holding_key();
    let out = home.dir.path().join("upload.pem");
    // Act
    let ran = run(
        &home,
        &[
            "signing",
            "upload-key",
            "export",
            "--out",
            &out.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), pem());
    let json = ran.json();
    assert_eq!(json["certificate"], pem().as_str());
    assert_eq!(json["alias"], "upload");
    let keytool = &home.runner.ran()[0];
    assert!(keytool.args.contains(&"-exportcert".to_owned()));
    assert!(keytool.args.contains(&"-rfc".to_owned()));
    // The keystore file is gone once the command ends.
    assert!(!std::path::Path::new(&after(keytool, "-keystore")).exists());
}

#[test]
fn export_prints_the_pem_when_no_out_is_given() {
    // Arrange
    let home = holding_key();
    let project = home.project(&[]).display().to_string();
    // Act
    let ran = home.run(
        &["--project", &project, "signing", "upload-key", "export"],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, pem());
}

#[test]
fn export_is_an_error_when_the_out_file_exists() {
    // Arrange
    let home = holding_key();
    let out = home.file("upload.pem", "old");
    // Act
    let ran = run(
        &home,
        &[
            "signing",
            "upload-key",
            "export",
            "--out",
            &out.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_ne!(ran.code, 0);
    assert!(
        ran.messages.contains("upload.pem exists"),
        "{}",
        ran.messages
    );
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "old");
    assert!(home.runner.ran().is_empty());
}

const KMS: &str = "projects/p/locations/global/keyRings/r/cryptoKeys/k/cryptoKeyVersions/1";
const ENROLL: &str = "/androidpublisher/v3/applications/com.example.app/appSigning:enrollApp";
const ROTATE: &str =
    "/androidpublisher/v3/applications/com.example.app/appSigning:rotateAppSigningKey";

/// The JSON bodies sent with POST, but the token requests'.
fn posted(home: &Home) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Post)
        .filter_map(|request| match &request.body {
            Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn hashes(sha256: &str) -> Value {
    json!({"certificateHashSha256": sha256})
}

fn sign(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", "com.example.app", "signing"];
    argv.extend_from_slice(args);
    run(home, &argv, false)
}

#[test]
fn enroll_sends_enroll_existing_app_when_no_certificate_is_given() {
    // Arrange
    let home = holding_key().with_play();
    home.answer(
        200,
        json!({"signingCertificate": hashes("AA:BB"), "uploadCertificate": hashes("CC:DD")}),
    );
    // Act
    let project = home.project(&[]).display().to_string();
    let ran = home.run(
        &[
            "--project",
            &project,
            "--app",
            "com.example.app",
            "--yes",
            "signing",
            "enroll",
            "--kms-key",
            KMS,
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {ENROLL}")]);
    assert_eq!(
        posted(&home)[0],
        json!({
            "enrollExistingApp": {"cloudKmsKey": {"cryptoKeyVersionResource": KMS}},
            "pemUploadCertificate": STANDARD.encode(pem()),
        })
    );
    let shown = format!("{}{}", ran.out, ran.messages);
    assert!(shown.contains("AA:BB"), "{shown}");
    assert!(shown.contains("CC:DD"), "{shown}");
}

#[test]
fn enroll_sends_enroll_new_app_with_the_pem_when_a_certificate_is_given() {
    // Arrange
    let home = home(&[]).with_play();
    home.answer(200, json!({"signingCertificate": hashes("AA:BB")}));
    let cert = home.file("app.pem", "APP PEM");
    let upload = home.file("upload.pem", "UPLOAD PEM");
    // Act
    let ran = sign(
        &home,
        &[
            "--yes",
            "enroll",
            "--kms-key",
            KMS,
            "--certificate",
            &cert.display().to_string(),
            "--upload-certificate",
            &upload.display().to_string(),
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        posted(&home)[0],
        json!({
            "enrollNewApp": {"cloudKmsKeyAndCert": {
                "cloudKmsKey": {"cryptoKeyVersionResource": KMS},
                "pemCertificate": STANDARD.encode("APP PEM"),
            }},
            "pemUploadCertificate": STANDARD.encode("UPLOAD PEM"),
        })
    );
}

#[test]
fn enroll_is_exit_23_without_sending_when_no_input_and_no_yes() {
    // Arrange
    let home = home(&[]).with_play();
    let upload = home.file("upload.pem", "UPLOAD PEM");
    // Act
    let ran = sign(
        &home,
        &[
            "enroll",
            "--kms-key",
            KMS,
            "--upload-certificate",
            &upload.display().to_string(),
        ],
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Enroll com.example.app in Play App Signing with {KMS}? This cannot be undone."
        )),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
}

#[test]
fn enroll_prints_the_body_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = home(&[]).with_play();
    let upload = home.file("upload.pem", "UPLOAD PEM");
    // Act
    let ran = sign(
        &home,
        &[
            "enroll",
            "--kms-key",
            KMS,
            "--upload-certificate",
            &upload.display().to_string(),
            "--dry-run",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(
        json["request"]["enrollExistingApp"]["cloudKmsKey"]["cryptoKeyVersionResource"],
        KMS
    );
}

#[test]
fn rotate_sends_the_reason_and_lineage_when_confirmed() {
    // Arrange
    let home = home(&[]).with_play();
    home.answer(200, json!({"rotatedKeyCertificate": hashes("EE:FF")}));
    let cert = home.file("new.pem", "NEW PEM");
    let lineage = home.file("lineage", "LINEAGE");
    // Act
    let ran = sign(
        &home,
        &[
            "--yes",
            "rotate",
            "--kms-key",
            KMS,
            "--certificate",
            &cert.display().to_string(),
            "--lineage",
            &lineage.display().to_string(),
            "--reason",
            "stronger",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {ROTATE}")]);
    assert_eq!(
        posted(&home)[0],
        json!({
            "keyRotationReason": "USE_STRONGER_KEY",
            "rotatedCloudKmsKey": {
                "cloudKmsKeyAndCert": {
                    "cloudKmsKey": {"cryptoKeyVersionResource": KMS},
                    "pemCertificate": STANDARD.encode("NEW PEM"),
                },
                "signingCertificateLineage": STANDARD.encode("LINEAGE"),
            },
        })
    );
    assert_eq!(ran.json()["rotatedKeyCertificate"], hashes("EE:FF"));
}

#[test]
fn rotate_is_exit_64_when_the_reason_is_unknown() {
    // Arrange
    let home = home(&[]).with_play();
    let file = home.file("f", "x");
    let file = file.display().to_string();
    // Act
    let ran = sign(
        &home,
        &[
            "rotate",
            "--kms-key",
            KMS,
            "--certificate",
            &file,
            "--lineage",
            &file,
            "--reason",
            "because",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn enroll_asks_with_the_whole_kms_key_when_it_is_long() {
    // Arrange
    let home = home(&[]).with_play();
    let key = format!(
        "projects/{}/locations/europe-west1/keyRings/{}/cryptoKeys/{}/cryptoKeyVersions/12",
        "p".repeat(40),
        "r".repeat(40),
        "k".repeat(40)
    );
    assert!(key.len() > 120);
    // Act
    let ran = sign(&home, &["enroll", "--kms-key", &key]);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("with {key}? This cannot be undone.")),
        "{}",
        ran.messages
    );
}

#[test]
fn jdk_tools_never_see_the_project_upload_key_name_when_entry_names_another() {
    // Arrange: droidless.yml names MY_KEY, which is exported; `java` on PATH is Apple's stub.
    let jdk = tempfile::tempdir().unwrap();
    fake_jdk(jdk.path(), "17.0.9").unwrap();
    let java_home = || ok(jdk.path().display().to_string().as_bytes());
    let runner = ScriptedProcessRunner::new()
        .then(java_home())
        .then_doing(
            ok(b""),
            Box::new(|command| std::fs::write(after(command, "-keystore"), KEYSTORE)),
        )
        .then(ok(pem().as_bytes()))
        .then(java_home())
        .then_doing(
            ok(b""),
            Box::new(|command| std::fs::write(after(command, "-destkeystore"), KEYSTORE)),
        )
        .then(ok(pem().as_bytes()))
        .then(java_home())
        .then(ok(pem().as_bytes()));
    let home = Home::new(&[])
        .with_env("PATH", "/usr/bin")
        .with_env("MY_KEY", &STANDARD.encode(KEYSTORE))
        .with_env("MY_KEY_PASSWORD", "hunter2-store-password")
        .with_env("DROIDLESS_IMPORT_STORE_PASSWORD", "source-pw")
        .with_runner(runner);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let project = home
        .project(&[("droidless.yml", b"signing:\n  uploadKey: MY_KEY\n")])
        .display()
        .to_string();
    let source = home.file("old.p12", "p12").display().to_string();
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    let at = ["--project", project.as_str()];
    let commands: [&[&str]; 3] = [
        &[
            "signing",
            "upload-key",
            "create",
            "--entry",
            "OTHER",
            "--dname",
            "CN=t",
        ],
        &[
            "signing",
            "upload-key",
            "import",
            &source,
            "--entry",
            "THIRD",
            "--alias",
            "upload",
        ],
        &["signing", "upload-key", "export", "--entry", "OTHER"],
    ];
    // Act
    let codes: Vec<(u8, String)> = commands
        .iter()
        .map(|args| {
            let ran = home.run_seams(&[&at[..], args].concat(), false, "", seams.clone());
            (ran.code, ran.messages)
        })
        .collect();
    // Assert
    assert!(codes.iter().all(|(code, _)| *code == 0), "{codes:?}");
    let ran = home.runner.ran();
    assert_eq!(ran.len(), 8);
    for command in &ran {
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
