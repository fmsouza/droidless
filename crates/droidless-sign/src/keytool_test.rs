use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use droidless_artifact::{Certificate, KeyAlgorithm};
use droidless_core::{Env, EnvPolicy, OsRandom, Secret, Stage, Streams, SystemProcessRunner, fs};
use droidless_testkit::{ScriptedProcessRunner, SequenceRandom, x509_certificate};

use super::*;
use crate::keystore::write_keystore;
use crate::support::{
    Effect, KEYSTORE, after, assert_key_variables_kept, assert_secret_free, java_home, ok, output,
    pem, real_java_home, secret_names, secret_value,
};

fn rsa_certificate() -> Vec<u8> {
    x509_certificate(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z")
}

/// Writes the keystore at the path after `flag`, as `keytool` would, after checking it was not
/// there yet; `existed` says whether it was.
fn writes_keystore(flag: &'static str, existed: Arc<AtomicBool>) -> Effect {
    Box::new(move |command| {
        let path = after(command, flag);
        existed.store(fs::exists(&path), Ordering::SeqCst);
        std::fs::write(path, KEYSTORE)
    })
}

#[test]
fn create_key_passes_the_password_only_by_env_when_keytool_makes_the_key() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let existed = Arc::new(AtomicBool::new(true));
    let der = rsa_certificate();
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b""), writes_keystore("-keystore", Arc::clone(&existed)))
        .then(ok(pem(&der).as_bytes()));
    // Act
    let made = create_key(
        &runner,
        java_home(),
        dir.path(),
        "DROIDLESS_UPLOAD_KEYSTORE",
        "upload",
        "CN=com.example.app",
        &SequenceRandom::new(),
    )
    .unwrap();
    // Assert
    let ran = runner.ran();
    let keystore = after(&ran[0], "-keystore");
    let keystore = keystore.to_str().unwrap();
    assert!(ran[0].program.ends_with("keytool") || ran[0].program.ends_with("keytool.exe"));
    assert_eq!(
        ran[0].args,
        [
            "-genkeypair",
            "-keystore",
            keystore,
            "-storetype",
            "PKCS12",
            "-storepass:env",
            "DROIDLESS_KEYTOOL_STOREPASS",
            "-alias",
            "upload",
            "-keyalg",
            "RSA",
            "-keysize",
            "4096",
            "-validity",
            "10000",
            "-dname",
            "CN=com.example.app",
        ]
    );
    assert_eq!(secret_names(&ran[0]), ["DROIDLESS_KEYTOOL_STOREPASS"]);
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_KEYTOOL_STOREPASS").as_bytes(),
        made.password.expose()
    );
    assert_eq!(made.password.expose().len(), 43, "32 bytes in base64url");
    assert!(
        !existed.load(Ordering::SeqCst),
        "the keystore existed before keytool ran"
    );
    assert_eq!(
        ran[1].args,
        [
            "-exportcert",
            "-rfc",
            "-keystore",
            keystore,
            "-storepass:env",
            "DROIDLESS_KEYTOOL_STOREPASS",
            "-alias",
            "upload",
        ]
    );
    for command in &ran {
        assert_eq!(command.env_policy, EnvPolicy::Tool);
        assert_eq!(command.streams, Streams::Captured);
        assert_eq!(command.timeout, Some(Duration::from_secs(120)));
        assert!(command.stdin.is_none());
    }
    assert_secret_free(&ran, &[made.password.expose(), KEYSTORE]);
    assert_eq!(made.keystore.expose(), KEYSTORE);
    assert_eq!(made.certificate, Certificate::parse(&der).unwrap());
    assert_eq!(made.alias, "upload");
    assert_eq!(
        fs::list(dir.path()).unwrap(),
        Vec::<std::path::PathBuf>::new()
    );
}

#[test]
fn create_key_removes_the_keystore_file_when_keytool_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let existed = Arc::new(AtomicBool::new(true));
    let runner = ScriptedProcessRunner::new().then_doing(
        output(
            1,
            b"keytool error: java.lang.Exception: the disk is full",
            b"",
        ),
        writes_keystore("-keystore", existed),
    );
    // Act
    let error = create_key(
        &runner,
        java_home(),
        dir.path(),
        "DROIDLESS_UPLOAD_KEYSTORE",
        "upload",
        "CN=droidless upload key",
        &SequenceRandom::new(),
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Sign);
    assert!(
        error.to_string().starts_with(
            "[sign] keytool failed with exit 1: keytool error: java.lang.Exception: the disk is full —"
        ),
        "{error}"
    );
    assert_eq!(runner.ran().len(), 1);
    assert_eq!(
        fs::list(dir.path()).unwrap(),
        Vec::<std::path::PathBuf>::new()
    );
}

#[test]
fn import_key_passes_both_passwords_by_env_when_the_key_password_differs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("upload.jks");
    std::fs::write(&source, b"jks").unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let existed = Arc::new(AtomicBool::new(true));
    let der = rsa_certificate();
    let runner = ScriptedProcessRunner::new()
        .then_doing(
            ok(b"Entry for alias release successfully imported."),
            writes_keystore("-destkeystore", Arc::clone(&existed)),
        )
        .then(ok(pem(&der).as_bytes()));
    let store_password = Secret::new(b"source-store-pass".to_vec());
    let key_password = Secret::new(b"source-key-pass".to_vec());
    // Act
    let made = import_key(
        &runner,
        java_home(),
        &work,
        "DROIDLESS_UPLOAD_KEYSTORE",
        &source,
        &store_password,
        Some(&key_password),
        Some("release"),
        &SequenceRandom::new(),
    )
    .unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(ran.len(), 2, "no -list when the alias is given");
    let destination = after(&ran[0], "-destkeystore");
    assert_eq!(
        ran[0].args,
        [
            "-importkeystore",
            "-srckeystore",
            source.to_str().unwrap(),
            "-srcstorepass:env",
            "DROIDLESS_KEYTOOL_SRCSTOREPASS",
            "-srckeypass:env",
            "DROIDLESS_KEYTOOL_SRCKEYPASS",
            "-srcalias",
            "release",
            "-destkeystore",
            destination.to_str().unwrap(),
            "-deststoretype",
            "PKCS12",
            "-deststorepass:env",
            "DROIDLESS_KEYTOOL_STOREPASS",
        ]
    );
    assert_eq!(
        secret_names(&ran[0]),
        [
            "DROIDLESS_KEYTOOL_SRCSTOREPASS",
            "DROIDLESS_KEYTOOL_SRCKEYPASS",
            "DROIDLESS_KEYTOOL_STOREPASS",
        ]
    );
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_KEYTOOL_SRCSTOREPASS"),
        "source-store-pass"
    );
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_KEYTOOL_SRCKEYPASS"),
        "source-key-pass"
    );
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_KEYTOOL_STOREPASS").as_bytes(),
        made.password.expose()
    );
    assert!(
        !existed.load(Ordering::SeqCst),
        "the keystore existed before keytool ran"
    );
    assert_secret_free(
        &ran,
        &[
            b"source-store-pass",
            b"source-key-pass",
            made.password.expose(),
            KEYSTORE,
        ],
    );
    assert_eq!(made.keystore.expose(), KEYSTORE);
    assert_eq!(made.alias, "release");
    assert_eq!(made.certificate, Certificate::parse(&der).unwrap());
    assert_eq!(fs::list(&work).unwrap(), Vec::<std::path::PathBuf>::new());
}

#[test]
fn import_key_requires_an_alias_when_the_file_holds_two() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("upload.jks");
    std::fs::write(&source, b"jks").unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let listing = "Keystore type: JKS\nYour keystore contains 2 entries\n\nAlias name: first\n\
                   Entry type: PrivateKeyEntry\n\nAlias name: second\nEntry type: PrivateKeyEntry\n";
    let runner = ScriptedProcessRunner::new().then(ok(listing.as_bytes()));
    let store_password = Secret::new(b"source-store-pass".to_vec());
    // Act
    let error = import_key(
        &runner,
        java_home(),
        &work,
        "DROIDLESS_UPLOAD_KEYSTORE",
        &source,
        &store_password,
        None,
        None,
        &SequenceRandom::new(),
    )
    .unwrap_err();
    // Assert
    let ran = runner.ran();
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        format!(
            "[sign] {} holds 2 keys (first, second) — pass --alias with the one to import",
            source.display()
        )
    );
    assert_eq!(ran.len(), 1, "nothing is imported");
    assert_eq!(
        ran[0].args,
        [
            "-J-Duser.language=en",
            "-list",
            "-rfc",
            "-keystore",
            source.to_str().unwrap(),
            "-storepass:env",
            "DROIDLESS_KEYTOOL_SRCSTOREPASS",
        ]
    );
    assert_eq!(secret_names(&ran[0]), ["DROIDLESS_KEYTOOL_SRCSTOREPASS"]);
    assert_secret_free(&ran, &[b"source-store-pass"]);
    assert_eq!(fs::list(&work).unwrap(), Vec::<std::path::PathBuf>::new());
}

#[test]
fn import_key_takes_the_only_alias_when_the_file_holds_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("upload.p12");
    std::fs::write(&source, b"p12").unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let der = rsa_certificate();
    let listing = format!(
        "Your keystore contains 1 entry\n\nAlias name: key0\n{}",
        pem(&der)
    );
    let runner = ScriptedProcessRunner::new()
        .then(ok(listing.as_bytes()))
        .then_doing(
            ok(b""),
            writes_keystore("-destkeystore", Arc::new(AtomicBool::new(false))),
        )
        .then(ok(pem(&der).as_bytes()));
    let store_password = Secret::new(b"source-store-pass".to_vec());
    // Act
    let made = import_key(
        &runner,
        java_home(),
        &work,
        "DROIDLESS_UPLOAD_KEYSTORE",
        &source,
        &store_password,
        None,
        None,
        &SequenceRandom::new(),
    )
    .unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(made.alias, "key0");
    assert_eq!(after(&ran[1], "-srcalias").to_str(), Some("key0"));
    assert!(!ran[1].args.iter().any(|a| a == "-srckeypass:env"));
    assert_secret_free(&ran, &[b"source-store-pass", made.password.expose()]);
}

#[test]
fn keytool_never_sees_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("upload.p12");
    std::fs::write(&source, b"p12").unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let der = rsa_certificate();
    let listing = format!(
        "Your keystore contains 1 entry\n\nAlias name: key0\n{}",
        pem(&der)
    );
    let runner = ScriptedProcessRunner::new()
        .then_doing(
            ok(b""),
            writes_keystore("-keystore", Arc::new(AtomicBool::new(false))),
        )
        .then(ok(pem(&der).as_bytes()))
        .then(ok(listing.as_bytes()))
        .then_doing(
            ok(b""),
            writes_keystore("-destkeystore", Arc::new(AtomicBool::new(false))),
        )
        .then(ok(pem(&der).as_bytes()))
        .then(ok(pem(&der).as_bytes()));
    let random = SequenceRandom::new();
    let store_password = Secret::new(b"source-store-pass".to_vec());
    let key = crate::UploadKey {
        entry: "MY_KEY".to_owned(),
        ..key_with(b"store-pass")
    };
    let keystore = write_keystore(dir.path(), &key.keystore, &random).unwrap();
    // Act
    let made = create_key(
        &runner,
        java_home(),
        &work,
        "MY_KEY",
        "upload",
        "CN=com.example.app",
        &random,
    );
    let imported = import_key(
        &runner,
        java_home(),
        &work,
        "MY_KEY",
        &source,
        &store_password,
        None,
        None,
        &random,
    );
    let exported = certificate(&runner, java_home(), &keystore, &key);
    // Assert
    made.unwrap();
    imported.unwrap();
    exported.unwrap();
    let ran = runner.ran();
    assert_eq!(ran.len(), 6);
    assert_key_variables_kept(&ran);
}

#[test]
fn certificate_exports_the_pem_with_the_store_password_when_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let key = crate::UploadKey {
        keystore: Secret::new(KEYSTORE.to_vec()),
        password: Secret::new(b"store-pass".to_vec()),
        key_password: Some(Secret::new(b"key-pass".to_vec())),
        alias: "upload".to_owned(),
        origin: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    };
    let keystore = write_keystore(dir.path(), &key.keystore, &SequenceRandom::new()).unwrap();
    let der = x509_certificate(droidless_testkit::KeyAlgorithm::Ec, "2052-04-17T12:00:00Z");
    let runner = ScriptedProcessRunner::new().then(ok(format!("\n{}", pem(&der)).as_bytes()));
    // Act
    let (parsed, text) = certificate(&runner, java_home(), &keystore, &key).unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(parsed.key_algorithm, KeyAlgorithm::Ec);
    assert_eq!(parsed, Certificate::parse(&der).unwrap());
    assert_eq!(text, pem(&der));
    assert_eq!(after(&ran[0], "-keystore"), keystore.path());
    assert_eq!(secret_names(&ran[0]), ["DROIDLESS_KEYTOOL_STOREPASS"]);
    assert_secret_free(&ran, &[b"store-pass", b"key-pass", KEYSTORE]);
}

/// An upload key whose store password is `password`.
fn key_with(password: &[u8]) -> crate::UploadKey {
    crate::UploadKey {
        keystore: Secret::new(KEYSTORE.to_vec()),
        password: Secret::new(password.to_vec()),
        key_password: None,
        alias: "upload".to_owned(),
        origin: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    }
}

/// The error of `certificate` for a key with `password` when `keytool` prints `printed` and
/// exits 1.
fn certificate_failing(password: &[u8], printed: &str) -> droidless_core::Error {
    let dir = tempfile::tempdir().unwrap();
    let key = key_with(password);
    let keystore = write_keystore(dir.path(), &key.keystore, &SequenceRandom::new()).unwrap();
    let runner = ScriptedProcessRunner::new().then(output(1, printed.as_bytes(), b""));
    certificate(&runner, java_home(), &keystore, &key).unwrap_err()
}

const LONG_PASSWORD: &[u8] = b"Zq3-long-generated-store-password-0123456789";
const WITHHELD: &str = "[sign] keytool failed with exit 1; droidless withholds its output, \
                        which could show the password — check signing.alias";

#[test]
fn certificate_quotes_only_the_last_20_lines_when_a_long_password_is_not_in_them() {
    // Arrange
    let mut noise = String::new();
    for n in 0..30 {
        noise.push_str(&format!("line {n}\n"));
    }
    noise.push_str("keytool error: the store was incorrect — or so");
    // Act
    let error = certificate_failing(LONG_PASSWORD, &noise);
    // Assert
    let shown = error.to_string();
    assert_eq!(error.stage(), Stage::Sign);
    assert!(shown.contains("the store was incorrect; or so"), "{shown}");
    assert!(shown.contains("line 11"), "{shown}");
    assert!(
        !shown.contains("line 10;"),
        "only the last 20 lines: {shown}"
    );
    assert_eq!(shown.matches(" — ").count(), 1, "{shown}");
}

#[test]
fn certificate_withholds_the_output_when_a_short_password_is_a_word_of_it() {
    // Arrange
    let printed = "keytool error: java.io.IOException: keystore password was incorrect";
    // Act
    let error = certificate_failing(b"password", printed);
    // Assert
    let shown = error.to_string();
    assert!(shown.starts_with(WITHHELD), "{shown}");
    assert!(!shown.contains("keystore"), "{shown}");
    assert!(!shown.contains("<password>"), "{shown}");
    assert_eq!(shown.matches(" — ").count(), 1, "{shown}");
}

#[test]
fn certificate_withholds_the_output_when_a_short_password_is_not_in_it() {
    // Arrange
    let printed = "keytool error: java.lang.Exception: the disk is full";
    // Act
    let error = certificate_failing(b"android", printed);
    // Assert
    let shown = error.to_string();
    assert!(shown.starts_with(WITHHELD), "{shown}");
    assert!(!shown.contains("disk"), "{shown}");
}

#[test]
fn certificate_withholds_the_output_when_a_long_password_is_in_it() {
    // Arrange
    let printed = format!(
        "keytool error: bad password {}",
        String::from_utf8_lossy(LONG_PASSWORD)
    );
    // Act
    let error = certificate_failing(LONG_PASSWORD, &printed);
    // Assert
    let shown = error.to_string();
    assert!(shown.starts_with(WITHHELD), "{shown}");
    assert!(!shown.contains("bad password"), "{shown}");
}

#[test]
#[ignore = "runs the real keytool; CI's real-jdk job sets DROIDLESS_TEST_REAL_JDK=1 and JAVA_HOME"]
fn import_converts_a_jks_with_its_own_key_password_when_real_tools_run() {
    // Arrange
    let home = real_java_home();
    let runner = SystemProcessRunner::new(Env::from_process());
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("ci.jks");
    let store_password = Secret::new(b"jks-store-pass".to_vec());
    let key_password = Secret::new(b"jks-key-pass".to_vec());
    let made_jks = crate::tool(&home, "keytool", &[])
        .arg("-genkeypair")
        .arg("-keystore")
        .arg(source.to_string_lossy())
        .arg("-storetype")
        .arg("JKS")
        .arg("-storepass:env")
        .arg("STORE")
        .arg("-keypass:env")
        .arg("KEY")
        .arg("-alias")
        .arg("ci")
        .arg("-keyalg")
        .arg("EC")
        .arg("-validity")
        .arg("2")
        .arg("-dname")
        .arg("CN=droidless test")
        .secret_env("STORE", &store_password)
        .secret_env("KEY", &key_password);
    let status = crate::run_tool(&runner, &made_jks, "keytool", &[], "-").map(|o| o.status);
    assert_eq!(status.unwrap(), 0);
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    // Act
    let made = import_key(
        &runner,
        &home,
        &work,
        "DROIDLESS_UPLOAD_KEYSTORE",
        &source,
        &store_password,
        Some(&key_password),
        None,
        &OsRandom,
    )
    .unwrap();
    // Assert
    let key = crate::UploadKey {
        keystore: made.keystore.clone(),
        password: made.password.clone(),
        key_password: None,
        alias: made.alias.clone(),
        origin: "test".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    };
    let keystore = write_keystore(&work, &key.keystore, &OsRandom).unwrap();
    let (again, text) = certificate(&runner, &home, &keystore, &key).unwrap();
    assert_eq!(made.alias, "ci");
    assert_eq!(made.certificate.key_algorithm, KeyAlgorithm::Ec);
    assert_eq!(again, made.certificate);
    assert!(text.starts_with("-----BEGIN CERTIFICATE-----"));
    assert_eq!(
        &made.keystore.expose()[..1],
        [0x30],
        "a PKCS #12 file is a DER SEQUENCE"
    );
}
