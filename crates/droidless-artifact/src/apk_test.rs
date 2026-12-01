use droidless_core::Error;
use droidless_testkit::{
    ApkFixture, AxmlFault, BundleFixture, ManifestFixture, elf_with_alignments, fake_certificate,
    sha256_hex,
};
use tempfile::TempDir;

use crate::manifest::{Attr, Sdk};

use super::*;

fn write(name: &str, bytes: &[u8]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn read(fixture: &ApkFixture) -> Result<ApkInfo> {
    let (_dir, path) = write("app.apk", &fixture.bytes());
    read_apk(&path)
}

fn fingerprint(certificate: &[u8]) -> String {
    let hex = sha256_hex(certificate).to_uppercase();
    let pairs: Vec<&str> = (0..hex.len())
        .step_by(2)
        .map(|at| &hex[at..at + 2])
        .collect();
    pairs.join(":")
}

fn refused(error: &Error) {
    assert_eq!(error.exit_code(), 13);
    assert_eq!(error.cause().matches(" — ").count(), 0, "{}", error.cause());
    assert!(
        error.cause().contains("is not a readable APK"),
        "{}",
        error.cause()
    );
    assert_eq!(error.fix(), Some("build it again, or pass the .apk file"));
}

fn manifest() -> ManifestFixture {
    ManifestFixture {
        package: "io.github.example.apk".to_owned(),
        version_code: 7,
        version_name: "2.0.1".to_owned(),
        min_sdk: 24,
        target_sdk: 36,
        permissions: vec!["android.permission.INTERNET".to_owned()],
        ..ManifestFixture::default()
    }
}

fn assert_manifest(manifest: &Manifest) {
    assert_eq!(manifest.package, "io.github.example.apk");
    assert_eq!(manifest.version_code, Attr::Value(7));
    assert_eq!(manifest.version_name, Attr::Value("2.0.1".to_owned()));
    assert_eq!(manifest.min_sdk, Attr::Value(Sdk::Level(24)));
    assert_eq!(manifest.target_sdk, Attr::Value(Sdk::Level(36)));
    assert!(!manifest.debuggable);
    assert_eq!(manifest.permissions, ["android.permission.INTERNET"]);
}

#[test]
fn read_apk_reads_package_versions_and_sdks_when_the_manifest_is_utf16() {
    // Arrange
    let fixture = ApkFixture::new().manifest(manifest());

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_manifest(&info.manifest);
}

#[test]
fn read_apk_reads_package_versions_and_sdks_when_the_manifest_is_utf8() {
    // Arrange
    let fixture = ApkFixture::new().manifest(manifest()).utf8();

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_manifest(&info.manifest);
}

#[test]
fn read_apk_reads_a_reference_as_unresolved_when_version_code_is_a_resource() {
    // Arrange
    let fixture = ApkFixture::new().manifest(ManifestFixture {
        version_code_reference: Some(String::new()),
        ..manifest()
    });

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_eq!(
        info.manifest.version_code,
        Attr::Unresolved("0x7f010001".to_owned())
    );
}

#[test]
fn read_apk_reads_debuggable_and_a_codename_when_the_manifest_sets_them() {
    // Arrange
    let fixture = ApkFixture::new().manifest(ManifestFixture {
        debuggable: true,
        target_sdk_codename: Some("Baklava".to_owned()),
        ..manifest()
    });

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert!(info.manifest.debuggable);
    assert_eq!(
        info.manifest.target_sdk,
        Attr::Value(Sdk::Preview("Baklava".to_owned()))
    );
}

#[test]
fn read_apk_finds_the_v2_signer_when_the_signing_block_has_one() {
    // Arrange
    let certificate = fake_certificate(b"the v2 certificate");
    let fixture = ApkFixture::new().v2_signed(&certificate);

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    let signer = info.signer.unwrap();
    assert_eq!(signer.certificate_sha256, fingerprint(&certificate));
    assert!(signer.files.is_empty());
    assert_eq!(info.schemes, [2]);
}

#[test]
fn read_apk_takes_the_v3_signer_when_the_block_has_v2_and_v3() {
    // Arrange
    let old = fake_certificate(b"the v2 certificate");
    let new = fake_certificate(b"the rotated v3 certificate");
    let fixture = ApkFixture::new()
        .v1_signed(&old)
        .v2_signed(&old)
        .v3_signed(&new);

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_eq!(info.signer.unwrap().certificate_sha256, fingerprint(&new));
    assert_eq!(info.schemes, [1, 2, 3]);
}

#[test]
fn read_apk_finds_the_v1_signer_when_only_meta_inf_signs() {
    // Arrange
    let certificate = fake_certificate(b"the v1 certificate");
    let fixture = ApkFixture::new().v1_signed(&certificate);

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    let signer = info.signer.unwrap();
    assert_eq!(signer.certificate_sha256, fingerprint(&certificate));
    assert_eq!(signer.files, ["META-INF/CERT.SF", "META-INF/CERT.RSA"]);
    assert_eq!(info.schemes, [1]);
}

#[test]
fn read_apk_is_unsigned_when_there_is_neither() {
    // Arrange
    let fixture = ApkFixture::new();

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_eq!(info.signer, None);
    assert!(info.schemes.is_empty());
}

#[test]
fn read_apk_is_an_error_when_a_string_offset_points_past_the_pool() {
    // Arrange
    let fixture = ApkFixture::new().fault(AxmlFault::StringOffsetPastPool);

    // Act
    let error = read(&fixture).unwrap_err();

    // Assert
    refused(&error);
    assert!(
        error.cause().contains("AndroidManifest.xml"),
        "{}",
        error.cause()
    );
    assert!(error.cause().contains("past"), "{}", error.cause());
}

#[test]
fn read_apk_is_an_error_when_a_chunk_claims_more_than_its_parent() {
    // Arrange
    let fixture = ApkFixture::new().fault(AxmlFault::ChunkPastParent);

    // Act
    let error = read(&fixture).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("chunk"), "{}", error.cause());
}

#[test]
fn read_apk_is_an_error_when_the_zip_has_no_manifest_at_its_root() {
    // Arrange
    let bytes = BundleFixture::new().entry("classes.dex", b"dex").bytes();
    let (_dir, path) = write("app.apk", &bytes);

    // Act
    let error = read_apk(&path).unwrap_err();

    // Assert
    refused(&error);
    assert!(
        error.cause().contains("AndroidManifest.xml"),
        "{}",
        error.cause()
    );
}

#[test]
fn read_apk_reads_abis_and_hash_when_libraries_are_present() {
    // Arrange
    let elf = elf_with_alignments(&[16384]);
    let fixture = ApkFixture::new()
        .stored_lib("arm64-v8a", "libapp.so", &elf, 0)
        .deflated_lib("armeabi-v7a", "libapp.so", b"32-bit code")
        .deflated_lib("x86_64", "libapp.so", &elf);
    let (_dir, path) = write("app.apk", &fixture.bytes());

    // Act
    let info = read_apk(&path).unwrap();

    // Assert
    assert_eq!(info.path, path);
    assert_eq!(info.sha256, sha256_hex(&fixture.bytes()));
    assert_eq!(info.abis, ["arm64-v8a", "armeabi-v7a", "x86_64"]);
    let libraries: Vec<&str> = info
        .page_size
        .libraries
        .iter()
        .map(|library| library.path.as_str())
        .collect();
    assert_eq!(
        libraries,
        ["lib/arm64-v8a/libapp.so", "lib/x86_64/libapp.so"]
    );
    assert!(info.misaligned_libraries.is_empty());
    assert_eq!(info.page_size.zip, ZipAlignment::Aligned16K);
    assert!(info.page_size.passes());
}

#[test]
fn read_apk_lists_a_stored_library_when_its_data_is_off_a_16k_boundary() {
    // Arrange
    let elf = elf_with_alignments(&[16384]);
    let fixture = ApkFixture::new()
        .stored_lib("arm64-v8a", "libgood.so", &elf, 0)
        .stored_lib("arm64-v8a", "libbad.so", &elf, 4096)
        .stored_lib("armeabi-v7a", "libbad.so", b"32-bit code", 4096);

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_eq!(info.misaligned_libraries, ["lib/arm64-v8a/libbad.so"]);
    assert_eq!(info.page_size.zip, ZipAlignment::Unspecified);
    assert!(!info.page_size.passes());
}

#[test]
fn read_apk_passes_a_compressed_library_when_it_is_deflated() {
    // Arrange
    let fixture =
        ApkFixture::new().deflated_lib("arm64-v8a", "libapp.so", &elf_with_alignments(&[16384]));

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert!(info.misaligned_libraries.is_empty());
    assert_eq!(info.page_size.zip, ZipAlignment::Compressed);
    assert!(info.page_size.passes());
}

#[test]
fn read_apk_fails_the_16k_rule_when_a_segment_is_aligned_to_4k() {
    // Arrange
    let fixture =
        ApkFixture::new().deflated_lib("arm64-v8a", "libapp.so", &elf_with_alignments(&[4096]));

    // Act
    let info = read(&fixture).unwrap();

    // Assert
    assert_eq!(info.page_size.libraries.len(), 1);
    assert!(!info.page_size.libraries[0].ok);
    assert!(!info.page_size.passes());
}

#[test]
fn read_artifact_tells_a_bundle_from_an_apk_when_reading_each() {
    // Arrange
    let bundle = BundleFixture::new()
        .manifest("base", &ManifestFixture::default())
        .config(false, 0)
        .bytes();
    let apk = ApkFixture::new().manifest(manifest()).bytes();
    let (_bundle_dir, bundle_path) = write("app.aab", &bundle);
    let (_apk_dir, apk_path) = write("app.apk", &apk);

    // Act
    let from_bundle = read_artifact(&bundle_path).unwrap();
    let from_apk = read_artifact(&apk_path).unwrap();

    // Assert
    assert!(
        matches!(&from_bundle, Artifact::Bundle(info) if info.modules == ["base"]),
        "{from_bundle:?}"
    );
    assert!(
        matches!(&from_apk, Artifact::Apk(info) if info.manifest.package == "io.github.example.apk"),
        "{from_apk:?}"
    );
}

#[test]
fn read_artifact_is_an_error_when_the_zip_is_neither() {
    // Arrange
    let bytes = BundleFixture::new().entry("readme.txt", b"hello").bytes();
    let (_dir, path) = write("thing.zip", &bytes);

    // Act
    let error = read_artifact(&path).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("neither"), "{}", error.cause());
    assert_eq!(error.fix(), Some("pass an .aab or an .apk file"));
}
