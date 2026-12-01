use droidless_core::Error;
use droidless_testkit::{
    BundleFixture, ManifestFixture, elf_with_alignments, fake_certificate, sha256_hex,
};
use tempfile::TempDir;

use crate::manifest::{Attr, Sdk};
use crate::zip::MAX_ENTRY;

use super::*;

const BASE_MANIFEST: &str = "base/manifest/AndroidManifest.xml";

fn read(fixture: &BundleFixture) -> (TempDir, Result<BundleInfo>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.aab");
    std::fs::write(&path, fixture.bytes()).unwrap();
    let info = read_bundle(&path);
    (dir, info)
}

fn base() -> BundleFixture {
    BundleFixture::new().manifest("base", &ManifestFixture::default())
}

fn lib(fixture: BundleFixture, abi: &str, alignments: &[u64]) -> BundleFixture {
    fixture.native_lib("base", abi, "libapp.so", &elf_with_alignments(alignments))
}

fn page_size(fixture: &BundleFixture) -> PageSize {
    read(fixture).1.unwrap().page_size
}

#[test]
fn read_bundle_reads_every_part_when_the_bundle_is_complete() {
    // Arrange
    let certificate = fake_certificate(b"upload key");
    let fixture = base()
        .manifest("feature", &ManifestFixture::default())
        .native_lib(
            "base",
            "arm64-v8a",
            "libapp.so",
            &elf_with_alignments(&[16384]),
        )
        .native_lib(
            "feature",
            "armeabi-v7a",
            "libold.so",
            &elf_with_alignments(&[4096]),
        )
        .config(true, 2)
        .signed(&certificate);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.aab");
    std::fs::write(&path, fixture.bytes()).unwrap();
    let hex = sha256_hex(&certificate).to_uppercase();
    let fingerprint: Vec<&str> = (0..hex.len())
        .step_by(2)
        .map(|at| &hex[at..at + 2])
        .collect();

    // Act
    let info = read_bundle(&path).unwrap();

    // Assert
    assert_eq!(
        info,
        BundleInfo {
            path: path.clone(),
            sha256: sha256_hex(&fixture.bytes()),
            modules: vec!["base".to_owned(), "feature".to_owned()],
            manifest: Manifest {
                package: "com.example.app".to_owned(),
                version_code: Attr::Value(42),
                version_name: Attr::Value("1.2.3".to_owned()),
                min_sdk: Attr::Value(Sdk::Level(24)),
                target_sdk: Attr::Value(Sdk::Level(36)),
                debuggable: false,
                permissions: Vec::new(),
            },
            abis: vec!["arm64-v8a".to_owned(), "armeabi-v7a".to_owned()],
            page_size: PageSize {
                libraries: vec![LibraryAlignment {
                    path: "base/lib/arm64-v8a/libapp.so".to_owned(),
                    smallest_align: 16384,
                    ok: true,
                }],
                zip: ZipAlignment::Aligned16K,
            },
            signer: Some(Signer {
                certificate_sha256: fingerprint.join(":"),
                files: vec![
                    "META-INF/CERT.SF".to_owned(),
                    "META-INF/CERT.RSA".to_owned()
                ],
            }),
        }
    );
}

#[test]
fn read_bundle_gives_no_signer_and_no_abis_when_the_bundle_is_bare() {
    // Arrange
    let fixture = base();

    // Act
    let info = read(&fixture).1.unwrap();

    // Assert
    assert_eq!(info.signer, None);
    assert!(info.abis.is_empty());
    assert_eq!(info.modules, ["base"]);
}

#[test]
fn page_size_passes_when_a_bundle_has_no_native_code() {
    // Arrange
    let fixture = base().config(true, 1);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert!(!page.has_64_bit_code());
    assert!(page.passes());
    assert!(page.problems().is_empty());
}

#[test]
fn page_size_fails_when_uncompressed_libraries_are_4k_aligned() {
    // Arrange
    let fixture = lib(base(), "x86_64", &[16384]).config(true, 1);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert!(page.has_64_bit_code());
    assert!(!page.passes());
    let problems = page.problems();
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("PAGE_ALIGNMENT_4K"), "{problems:?}");
}

#[test]
fn page_size_fails_when_uncompressed_libraries_have_no_stated_alignment() {
    // Arrange
    let fixture = lib(base(), "arm64-v8a", &[16384]).config(true, 0);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert!(!page.passes());
    assert!(page.problems()[0].contains("PAGE_ALIGNMENT_UNSPECIFIED"));
}

#[test]
fn read_bundle_reads_an_unknown_page_alignment_as_failing_when_config_has_7() {
    // Arrange
    let fixture = lib(base(), "arm64-v8a", &[16384]).config(true, 7);

    // Act
    let (_dir, info) = read(&fixture);

    // Assert
    let page = info.unwrap().page_size;
    assert_eq!(page.zip, ZipAlignment::Unknown(7));
    assert!(!page.passes());
}

#[test]
fn problems_names_the_unknown_alignment_when_it_is_unknown() {
    // Arrange
    let page = PageSize {
        libraries: vec![LibraryAlignment {
            path: "base/lib/arm64-v8a/libapp.so".to_owned(),
            smallest_align: 16384,
            ok: true,
        }],
        zip: ZipAlignment::Unknown(7),
    };

    // Act
    let problems = page.problems();

    // Assert
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains(
            "page alignment 7, which droidless does not know — update droidless, or build with PAGE_ALIGNMENT_16K"
        ),
        "{problems:?}"
    );
}

#[test]
fn page_size_passes_when_uncompressed_libraries_are_16k_aligned() {
    // Arrange
    let fixture = lib(base(), "arm64-v8a", &[16384, 65536]).config(true, 2);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert!(page.has_64_bit_code());
    assert!(page.passes());
    assert!(page.problems().is_empty());
}

#[test]
fn page_size_passes_when_libraries_are_stored_compressed() {
    // Arrange
    let fixture = lib(base(), "arm64-v8a", &[16384]);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert_eq!(page.zip, ZipAlignment::Compressed);
    assert!(page.passes());
}

#[test]
fn page_size_fails_when_a_library_has_a_4k_segment() {
    // Arrange
    let fixture = lib(base(), "arm64-v8a", &[16384, 4096]);

    // Act
    let page = page_size(&fixture);

    // Assert
    assert!(!page.passes());
    assert_eq!(page.libraries.len(), 1);
    assert_eq!(page.libraries[0].smallest_align, 4096);
    assert!(!page.libraries[0].ok);
    let problems = page.problems();
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains("base/lib/arm64-v8a/libapp.so"),
        "{problems:?}"
    );
    assert!(problems[0].contains("4096"), "{problems:?}");
}

#[test]
fn page_size_ignores_32_bit_libraries_when_judging() {
    // Arrange
    let fixture = lib(base(), "armeabi-v7a", &[4096]).config(true, 1);

    // Act
    let info = read(&fixture).1.unwrap();

    // Assert
    assert_eq!(info.abis, ["armeabi-v7a"]);
    assert!(info.page_size.libraries.is_empty());
    assert!(!info.page_size.has_64_bit_code());
    assert!(info.page_size.passes());
}

#[test]
fn page_size_reads_the_libraries_of_every_module_when_the_bundle_has_several() {
    // Arrange
    let fixture = base()
        .manifest("feature", &ManifestFixture::default())
        .native_lib(
            "feature",
            "x86_64",
            "libf.so",
            &elf_with_alignments(&[4096]),
        )
        .native_lib("base", "x86_64", "libb.so", &elf_with_alignments(&[16384]))
        .entry("base/lib/x86_64/notes.txt", b"not a library");

    // Act
    let page = page_size(&fixture);

    // Assert
    let paths: Vec<_> = page.libraries.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(
        paths,
        ["base/lib/x86_64/libb.so", "feature/lib/x86_64/libf.so"]
    );
    assert!(!page.passes());
}

#[test]
fn read_bundle_is_exit_13_when_the_base_manifest_is_missing() {
    // Arrange
    let fixture = BundleFixture::new().manifest("feature", &ManifestFixture::default());

    // Act
    let (dir, info) = read(&fixture);
    let error: Error = info.unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.cause(),
        format!(
            "{} has no base module manifest",
            dir.path().join("app.aab").display()
        )
    );
    assert_eq!(error.fix(), Some("is it an .aab?"));
}

#[test]
fn read_bundle_is_exit_13_when_the_base_manifest_is_over_16_mib() {
    // Arrange
    let fixture = BundleFixture::new()
        .entry(BASE_MANIFEST, b"small")
        .declared_size(MAX_ENTRY + 1);

    // Act
    let error = read(&fixture).1.unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("byte limit"), "{}", error.cause());
    assert_eq!(error.cause().matches(" — ").count(), 0);
}

#[test]
fn read_bundle_is_exit_13_when_the_base_manifest_is_not_a_manifest() {
    // Arrange
    let fixture = BundleFixture::new().entry(BASE_MANIFEST, &[0x0a, 0xff, 0xff]);

    // Act
    let error = read(&fixture).1.unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().contains("AndroidManifest.xml"),
        "{}",
        error.cause()
    );
    assert_eq!(error.cause().matches(" — ").count(), 0);
    assert_eq!(error.fix(), Some("build it again, or pass the .aab file"));
}

#[test]
fn read_bundle_is_exit_13_when_a_64_bit_library_is_not_an_elf() {
    // Arrange
    let fixture = base().native_lib("base", "arm64-v8a", "libbad.so", b"not elf");

    // Act
    let error = read(&fixture).1.unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("base/lib/arm64-v8a/libbad.so"));
}

#[test]
fn read_bundle_is_exit_13_when_the_config_is_not_a_protocol_buffer() {
    // Arrange
    let fixture = base().entry("BundleConfig.pb", &[0x12, 0x7f]);

    // Act
    let error = read(&fixture).1.unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().contains("BundleConfig.pb"),
        "{}",
        error.cause()
    );
}
