use std::path::PathBuf;

use droidless_artifact::{Certificate, KeyAlgorithm, read_bundle};
use droidless_core::{Env, OsRandom, Secret, Stage, SystemProcessRunner, fs};
use droidless_testkit::{
    BundleFixture, ManifestFixture, ScriptedProcessRunner, SequenceRandom, x509_certificate,
};

use super::*;
use crate::keystore::{TempKeystore, write_keystore};
use crate::support::{
    Effect, KEYSTORE, after, assert_key_variables_kept, assert_secret_free, java_home, ok, output,
    secret_names, secret_value,
};
use crate::{DAMAGED_KEYSTORE_FIX, UploadKey, certificate, create_key};

fn der(key: droidless_testkit::KeyAlgorithm, not_after: &str) -> Vec<u8> {
    x509_certificate(key, not_after)
}

fn unsigned() -> BundleFixture {
    BundleFixture::new().manifest("base", &ManifestFixture::default())
}

fn upload_key(key_password: Option<&[u8]>) -> UploadKey {
    UploadKey {
        keystore: Secret::new(KEYSTORE.to_vec()),
        password: Secret::new(b"store-pass".to_vec()),
        key_password: key_password.map(|p| Secret::new(p.to_vec())),
        alias: "upload".to_owned(),
        origin: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    }
}

/// A scratch directory with an unsigned bundle at `in.aab` and the key's keystore file.
struct World {
    _dir: tempfile::TempDir,
    input: PathBuf,
    output: PathBuf,
    key_file: TempKeystore,
}

fn world(key: &UploadKey, input: &BundleFixture) -> World {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.aab");
    input.write(&path).unwrap();
    let keystore = write_keystore(dir.path(), &key.keystore, &SequenceRandom::new()).unwrap();
    World {
        input: path,
        output: dir.path().join("out.aab"),
        key_file: keystore,
        _dir: dir,
    }
}

/// Writes the bundle signed by `signer` at `-signedjar`'s path, as `jarsigner` would.
fn writes_signed(signer: Vec<u8>) -> Effect {
    Box::new(move |command| {
        let out = after(command, "-signedjar");
        unsigned()
            .signed(&signer)
            .write(&out)
            .map_err(|e| std::io::Error::other(e.to_string()))
    })
}

#[test]
fn sign_bundle_runs_no_jarsigner_when_the_input_is_signed_already() {
    // Arrange
    let key = upload_key(None);
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let world = world(&key, &unsigned().signed(&signer));
    let runner = ScriptedProcessRunner::new();
    let cert = Certificate::parse(&signer).unwrap();
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[sign] {} is signed already — sign the unsigned bundle droidless check kept, with \
             droidless run --from check",
            world.input.display()
        )
    );
    assert_eq!(error.exit_code(), 14);
    assert!(runner.ran().is_empty());
    assert!(!fs::exists(&world.output));
}

#[test]
fn sign_bundle_is_exit_14_and_runs_nothing_when_the_input_is_not_a_bundle() {
    // Arrange
    let key = upload_key(None);
    let world = world(&key, &unsigned());
    std::fs::write(&world.input, b"not a zip").unwrap();
    let runner = ScriptedProcessRunner::new();
    let cert = Certificate::parse(&der(
        droidless_testkit::KeyAlgorithm::Rsa,
        "2052-04-17T12:00:00Z",
    ))
    .unwrap();
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert!(
        error
            .to_string()
            .contains(&world.input.display().to_string()),
        "{error}"
    );
    assert!(runner.ran().is_empty());
}

#[test]
fn sign_bundle_picks_sha256_with_ecdsa_when_the_key_is_ec() {
    // Arrange
    let key = upload_key(None);
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Ec, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b"jar signed."), writes_signed(signer))
        .then(ok(b"jar verified."));
    // Act
    let signed = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap();
    // Assert
    let ran = runner.ran();
    assert!(ran[0].program.ends_with("jarsigner") || ran[0].program.ends_with("jarsigner.exe"));
    assert_eq!(
        ran[0].args,
        [
            "-keystore",
            world.key_file.path().to_str().unwrap(),
            "-storepass:env",
            "DROIDLESS_JARSIGNER_STOREPASS",
            "-digestalg",
            "SHA-256",
            "-sigalg",
            "SHA256withECDSA",
            "-signedjar",
            world.output.to_str().unwrap(),
            world.input.to_str().unwrap(),
            "upload",
        ]
    );
    assert_eq!(secret_names(&ran[0]), ["DROIDLESS_JARSIGNER_STOREPASS"]);
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_JARSIGNER_STOREPASS"),
        "store-pass"
    );
    assert_eq!(ran[1].args, ["-verify", world.output.to_str().unwrap()]);
    assert!(ran[1].secret_env.is_empty());
    assert_secret_free(&ran, &[b"store-pass", KEYSTORE]);
    assert_eq!(signed.signer_sha256, cert.sha256);
    assert_eq!(signed.sha256, read_bundle(&world.output).unwrap().sha256);
}

#[test]
fn jarsigner_never_sees_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange
    let key = UploadKey {
        entry: "MY_KEY".to_owned(),
        ..upload_key(Some(b"key-pass"))
    };
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b"jar signed."), writes_signed(signer))
        .then(ok(b"jar verified."));
    // Act
    let signed = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    );
    // Assert
    signed.unwrap();
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    assert_key_variables_kept(&ran);
}

#[test]
fn sign_bundle_passes_the_key_password_by_env_when_the_key_has_its_own() {
    // Arrange
    let key = upload_key(Some(b"key-pass"));
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b""), writes_signed(signer))
        .then(ok(b""));
    // Act
    sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(
        &ran[0].args[..8],
        [
            "-keystore",
            world.key_file.path().to_str().unwrap(),
            "-storepass:env",
            "DROIDLESS_JARSIGNER_STOREPASS",
            "-keypass:env",
            "DROIDLESS_JARSIGNER_KEYPASS",
            "-digestalg",
            "SHA-256",
        ]
    );
    assert_eq!(after(&ran[0], "-sigalg").to_str(), Some("SHA256withRSA"));
    assert_eq!(
        secret_names(&ran[0]),
        [
            "DROIDLESS_JARSIGNER_STOREPASS",
            "DROIDLESS_JARSIGNER_KEYPASS"
        ]
    );
    assert_eq!(
        secret_value(&ran[0], "DROIDLESS_JARSIGNER_KEYPASS"),
        "key-pass"
    );
    assert_secret_free(&ran, &[b"store-pass", b"key-pass", KEYSTORE]);
}

#[test]
fn sign_bundle_is_exit_14_and_deletes_the_output_when_the_fingerprint_differs() {
    // Arrange
    let key = upload_key(None);
    let world = world(&key, &unsigned());
    let expected = Certificate::parse(&der(
        droidless_testkit::KeyAlgorithm::Rsa,
        "2052-04-17T12:00:00Z",
    ))
    .unwrap();
    let other = der(droidless_testkit::KeyAlgorithm::Rsa, "2049-01-01T00:00:00Z");
    let other_sha256 = Certificate::parse(&other).unwrap().sha256;
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b""), writes_signed(other))
        .then(ok(b"jar verified."));
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &expected,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        format!(
            "[sign] the signed bundle's certificate {other_sha256} is not the upload key's {} — \
             check signing.alias",
            expected.sha256
        )
    );
    assert_eq!(runner.ran().len(), 2);
    assert!(!fs::exists(&world.output));
    assert!(fs::exists(&world.input));
}

#[test]
fn check_signed_is_exit_14_and_deletes_the_output_when_another_key_signed_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("app.aab");
    let other = der(droidless_testkit::KeyAlgorithm::Rsa, "2049-01-01T00:00:00Z");
    unsigned().signed(&other).write(&output).unwrap();
    let expected = Certificate::parse(&der(
        droidless_testkit::KeyAlgorithm::Rsa,
        "2052-04-17T12:00:00Z",
    ))
    .unwrap();
    // Act
    let error = check_signed(&output, &expected).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert!(
        error
            .cause()
            .ends_with(&format!("is not the upload key's {}", expected.sha256)),
        "{error}"
    );
    assert!(!fs::exists(&output));
}

#[test]
fn check_signed_gives_the_bundle_and_signer_hashes_when_the_key_signed_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("app.aab");
    let mine = der(droidless_testkit::KeyAlgorithm::Ec, "2052-04-17T12:00:00Z");
    unsigned().signed(&mine).write(&output).unwrap();
    let expected = Certificate::parse(&mine).unwrap();
    // Act
    let signed = check_signed(&output, &expected).unwrap();
    // Assert
    assert_eq!(signed.signer_sha256, expected.sha256);
    assert_eq!(signed.sha256, read_bundle(&output).unwrap().sha256);
    assert!(fs::exists(&output));
}

#[test]
fn sign_bundle_deletes_the_output_when_jarsigner_verify_fails() {
    // Arrange: a password long enough that jarsigner's output is quoted.
    let key = UploadKey {
        password: Secret::new(b"a-long-generated-store-password-0123".to_vec()),
        ..upload_key(None)
    };
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then_doing(ok(b""), writes_signed(signer))
        .then(output(
            1,
            b"jarsigner: java.lang.SecurityException: digest mismatch",
            b"",
        ));
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Sign);
    assert!(
        error
            .to_string()
            .contains("jarsigner failed with exit 1: jarsigner: java.lang.SecurityException"),
        "{error}"
    );
    assert!(!fs::exists(&world.output));
}

#[test]
fn sign_bundle_names_upload_key_import_in_its_one_fix_when_jarsigner_refuses_the_key() {
    // Arrange: a stored JKS whose key password differs, and none given.
    let key = upload_key(None);
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new().then(output(
        1,
        b"jarsigner: java.security.UnrecoverableKeyException: Cannot recover key",
        b"",
    ));
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    let shown = error.to_string();
    assert_eq!(error.stage(), Stage::Sign);
    assert!(
        shown.contains("droidless signing upload-key import"),
        "{shown}"
    );
    assert_eq!(shown.matches(" — ").count(), 1, "{shown}");
}

#[test]
fn sign_bundle_says_the_keystore_is_damaged_in_its_fix_when_jarsigner_cannot_read_its_format() {
    // Arrange: a keystore damaged past its first bytes, which only the tool can tell (#22).
    let key = upload_key(None);
    let world = world(&key, &unsigned());
    let signer = der(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let cert = Certificate::parse(&signer).unwrap();
    let runner = ScriptedProcessRunner::new().then(output(
        1,
        b"jarsigner error: java.lang.RuntimeException: keystore load: Unrecognized keystore \
          format. Please load it with a specified type",
        b"",
    ));
    // Act
    let error = sign_bundle(
        &runner,
        java_home(),
        &key,
        &world.key_file,
        &cert,
        &world.input,
        &world.output,
    )
    .unwrap_err();
    // Assert
    let shown = error.to_string();
    let fix = shown.split(" — ").nth(1).unwrap_or_default();
    assert_eq!(error.exit_code(), 14);
    assert_eq!(fix, DAMAGED_KEYSTORE_FIX, "{shown}");
}

#[test]
fn sigalg_is_a_sign_error_naming_the_algorithm_when_the_key_is_neither_rsa_nor_ec() {
    // Arrange
    let other = KeyAlgorithm::Other("1.3.101.112".to_owned());
    // Act
    let refused = sigalg(&other).unwrap_err();
    let rsa = sigalg(&KeyAlgorithm::Rsa).unwrap();
    // Assert
    assert_eq!(
        refused.to_string(),
        "[sign] the upload key is a 1.3.101.112 key — Play needs an RSA or EC upload key; make \
         one with droidless signing upload-key create"
    );
    assert_eq!(refused.exit_code(), 14);
    assert_eq!(rsa, "SHA256withRSA");
}

#[test]
#[ignore = "runs the real keytool and jarsigner; CI's real-jdk job sets DROIDLESS_TEST_REAL_JDK=1 and JAVA_HOME"]
fn create_then_sign_gives_a_bundle_whose_signer_is_the_new_key_when_real_tools_run() {
    // Arrange
    let home = crate::support::real_java_home();
    let runner = SystemProcessRunner::new(Env::from_process());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("app.aab");
    unsigned().write(&input).unwrap();
    let output = dir.path().join("app-signed.aab");
    let made = create_key(
        &runner,
        &home,
        dir.path(),
        &[],
        "upload",
        "CN=droidless test",
        &OsRandom,
    )
    .unwrap();
    let key = UploadKey {
        keystore: made.keystore.clone(),
        password: made.password.clone(),
        key_password: None,
        alias: made.alias.clone(),
        origin: "test".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    };
    let keystore = write_keystore(dir.path(), &key.keystore, &OsRandom).unwrap();
    let (exported, _) = certificate(&runner, &home, &keystore, &key, &[]).unwrap();
    // Act
    let signed = sign_bundle(&runner, &home, &key, &keystore, &exported, &input, &output).unwrap();
    // Assert
    let signer = read_bundle(&output).unwrap().signer.unwrap();
    assert_eq!(exported, made.certificate);
    assert_eq!(made.certificate.key_algorithm, KeyAlgorithm::Rsa);
    assert_eq!(signer.certificate_sha256, made.certificate.sha256);
    assert_eq!(signed.signer_sha256, made.certificate.sha256);
    assert!(fs::exists(&output));
}
