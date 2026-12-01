use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_testkit::{KeyAlgorithm as FixtureKey, sha256_hex, x509_certificate};

use super::*;

fn pem(der: &[u8]) -> String {
    let body = STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        lines.join("\n")
    )
}

fn colon_hex(bytes: &[u8]) -> String {
    let hex = sha256_hex(bytes).to_uppercase();
    let pairs: Vec<&str> = (0..hex.len())
        .step_by(2)
        .map(|at| &hex[at..at + 2])
        .collect();
    pairs.join(":")
}

fn unreadable(error: &Error) {
    assert_eq!(error.exit_code(), 14);
    assert_eq!(error.cause().matches(" — ").count(), 0, "{}", error.cause());
    assert!(
        error.cause().contains("is not an X.509 certificate"),
        "{}",
        error.cause()
    );
}

#[test]
fn certificate_parse_reads_rsa_and_not_after_when_given_a_fixture() {
    // Arrange
    let der = x509_certificate(FixtureKey::Rsa, "2049-12-31T23:59:59Z");

    // Act
    let certificate = Certificate::parse(&der).unwrap();

    // Assert
    assert_eq!(
        certificate,
        Certificate {
            sha256: colon_hex(&der),
            key_algorithm: KeyAlgorithm::Rsa,
            not_after: "2049-12-31T23:59:59Z".to_owned(),
        }
    );
}

#[test]
fn certificate_parse_reads_ec_and_a_generalized_time_when_not_after_is_past_2049() {
    // Arrange
    let der = x509_certificate(FixtureKey::Ec, "2052-04-17T12:00:00Z");

    // Act
    let certificate = Certificate::parse(&der).unwrap();

    // Assert
    assert_eq!(certificate.key_algorithm, KeyAlgorithm::Ec);
    assert_eq!(certificate.not_after, "2052-04-17T12:00:00Z");
}

#[test]
fn certificate_parse_reads_the_last_century_when_a_utc_time_year_is_50_or_more() {
    // Arrange
    let der = x509_certificate(FixtureKey::Rsa, "1999-06-30T08:15:00Z");

    // Act
    let certificate = Certificate::parse(&der).unwrap();

    // Assert
    assert_eq!(certificate.not_after, "1999-06-30T08:15:00Z");
}

#[test]
fn certificate_parse_names_the_oid_when_the_key_is_neither_rsa_nor_ec() {
    // Arrange
    let der = x509_certificate(
        FixtureKey::Other(vec![0x2b, 0x65, 0x70]),
        "2040-01-01T00:00:00Z",
    );

    // Act
    let certificate = Certificate::parse(&der).unwrap();

    // Assert
    assert_eq!(
        certificate.key_algorithm,
        KeyAlgorithm::Other("1.3.101.112".to_owned())
    );
}

#[test]
fn certificate_parse_gives_the_signer_format_when_hashing() {
    // Arrange
    let der = x509_certificate(FixtureKey::Rsa, "2049-12-31T23:59:59Z");

    // Act
    let certificate = Certificate::parse(&der).unwrap();

    // Assert
    assert_eq!(certificate.sha256, fingerprint(&der));
    assert_eq!(certificate.sha256.len(), 32 * 3 - 1);
    assert!(
        certificate
            .sha256
            .chars()
            .all(|c| c == ':' || c.is_ascii_digit() || c.is_ascii_uppercase())
    );
}

#[test]
fn certificate_parse_is_an_error_when_the_der_is_cut_short() {
    // Arrange
    let mut der = x509_certificate(FixtureKey::Rsa, "2049-12-31T23:59:59Z");
    der.truncate(der.len() - 3);

    // Act
    let error = Certificate::parse(&der).unwrap_err();

    // Assert
    unreadable(&error);
    assert!(error.cause().contains("runs past"), "{}", error.cause());
}

#[test]
fn certificate_parse_is_an_error_when_bytes_follow_the_certificate() {
    // Arrange
    let mut der = x509_certificate(FixtureKey::Rsa, "2049-12-31T23:59:59Z");
    der.push(0);

    // Act
    let error = Certificate::parse(&der).unwrap_err();

    // Assert
    unreadable(&error);
    assert!(error.cause().contains("bytes follow"), "{}", error.cause());
}

#[test]
fn certificate_parse_is_an_error_when_not_after_is_not_a_time() {
    // Arrange
    let der = x509_certificate(FixtureKey::Rsa, "2049-13-31T23:59:59Z");

    // Act
    let error = Certificate::parse(&der).unwrap_err();

    // Assert
    unreadable(&error);
    assert!(error.cause().contains("notAfter"), "{}", error.cause());
}

#[test]
fn certificate_from_pem_reads_the_certificate_when_keytool_wrote_it() {
    // Arrange
    let der = x509_certificate(FixtureKey::Ec, "2052-04-17T12:00:00Z");
    let text = format!("Owner: CN=x\r\n{}", pem(&der).replace('\n', "\r\n"));

    // Act
    let certificate = Certificate::from_pem(&text).unwrap();

    // Assert
    assert_eq!(certificate, Certificate::parse(&der).unwrap());
}

#[test]
fn certificate_from_pem_is_an_error_when_the_base64_is_broken() {
    // Arrange
    let der = x509_certificate(FixtureKey::Rsa, "2049-12-31T23:59:59Z");
    let text = pem(&der).replacen('M', "!", 1);

    // Act
    let error = Certificate::from_pem(&text).unwrap_err();

    // Assert
    unreadable(&error);
    assert!(error.cause().contains("base64"), "{}", error.cause());
}

#[test]
fn certificate_from_pem_is_an_error_when_there_is_no_certificate_block() {
    // Arrange
    let text = "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n";

    // Act
    let error = Certificate::from_pem(text).unwrap_err();

    // Assert
    unreadable(&error);
    assert!(
        error.cause().contains("BEGIN CERTIFICATE"),
        "{}",
        error.cause()
    );
}
