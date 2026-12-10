use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use droidless_artifact::{
    Attr, BundleInfo, LibraryAlignment, Manifest, PageSize, Sdk, Signer, ZipAlignment,
};
use droidless_core::{parse_date, play_floors};
use droidless_manifest::{Finding, ImageKind, Part, PlayDir, Severity as FindingSeverity};
use droidless_play::types::{Image, Listing};
use droidless_testkit::sha256_hex;
use tempfile::TempDir;

use super::*;
use crate::fixture_test::tree;
use crate::plan::{Action, StoreChange};

const CSV: &[u8] = b"question,answer\n";
const FINGERPRINT: &str = "AA:BB:CC";

/// Everything the checks read, right, so a test breaks one thing.
struct World {
    _dir: TempDir,
    findings: Vec<Finding>,
    store_plan: StorePlan,
    remote: Remote,
    local: PlayDir,
    bundle: BundleInfo,
    track: String,
    default_language: Option<String>,
    version_code: u32,
    bundle_on_play: bool,
    bundle_taken: bool,
    codes_on_play: BTreeSet<u32>,
    production_codes: BTreeSet<u32>,
    floors: PlayFloors,
    now: SystemTime,
    strict: bool,
}

fn local_files(extra: &[(&str, &[u8])]) -> (TempDir, PlayDir) {
    let lock = format!("{}\n", sha256_hex(CSV));
    let mut files: Vec<(&str, &[u8])> = vec![
        ("data-safety.csv", CSV),
        ("data-safety.lock", lock.as_bytes()),
        ("release-notes/en-US.txt", b"Fixes"),
    ];
    files.extend_from_slice(extra);
    tree(&files)
}

fn remote() -> Remote {
    let mut remote = Remote::default();
    remote.details.default_language = Some(String::from("en-US"));
    remote.listings.insert(
        String::from("en-US"),
        Listing {
            title: Some(String::from("Title")),
            short_description: Some(String::from("Short")),
            full_description: Some(String::from("Full")),
            ..Listing::default()
        },
    );
    for (kind, count) in [
        (ImageKind::Icon, 1),
        (ImageKind::FeatureGraphic, 1),
        (ImageKind::PhoneScreenshots, 2),
    ] {
        remote
            .images
            .insert((String::from("en-US"), kind), vec![Image::default(); count]);
    }
    remote
}

fn bundle() -> BundleInfo {
    BundleInfo {
        path: PathBuf::from("app.aab"),
        sha256: sha256_hex(b"bundle"),
        modules: vec![String::from("base")],
        manifest: Manifest {
            package: String::from("com.example.app"),
            version_code: Attr::Value(42),
            version_name: Attr::Absent,
            min_sdk: Attr::Value(Sdk::Level(24)),
            target_sdk: Attr::Value(Sdk::Level(36)),
            debuggable: false,
            permissions: Vec::new(),
        },
        abis: vec![String::from("arm64-v8a")],
        page_size: PageSize {
            libraries: vec![LibraryAlignment {
                path: String::from("base/lib/arm64-v8a/libx.so"),
                smallest_align: 16384,
                ok: true,
            }],
            zip: ZipAlignment::Aligned16K,
        },
        signer: Some(Signer {
            certificate_sha256: String::from(FINGERPRINT),
            files: vec![String::from("META-INF/UPLOAD.SF")],
        }),
    }
}

impl World {
    fn new() -> Self {
        let (dir, local) = local_files(&[]);
        Self {
            _dir: dir,
            findings: Vec::new(),
            store_plan: StorePlan::new("com.example.app"),
            remote: remote(),
            local,
            bundle: bundle(),
            track: String::from("production"),
            default_language: Some(String::from("en-US")),
            version_code: 42,
            bundle_on_play: false,
            bundle_taken: false,
            codes_on_play: BTreeSet::from([10, 41]),
            production_codes: BTreeSet::from([10]),
            floors: play_floors().unwrap(),
            now: parse_date("2026-12-01").unwrap(),
            strict: false,
        }
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            package: "com.example.app",
            developer: Some("123"),
            track: &self.track,
            findings: Some(&self.findings),
            store_plan: Some(&self.store_plan),
            remote: Some(&self.remote),
            default_language: self.default_language.as_deref(),
            local: Some(&self.local),
            bundle: Some(&self.bundle),
            version_code: self.version_code,
            bundle_on_play: self.bundle_on_play,
            bundle_taken: self.bundle_taken,
            codes_on_play: &self.codes_on_play,
            production_codes: &self.production_codes,
            floors: &self.floors,
            now: self.now,
            strict: self.strict,
        }
    }

    fn checks(&self) -> Vec<Check> {
        checks(&self.inputs())
    }

    fn check(&self, id: &str) -> Check {
        pick(&self.checks(), id)
    }
}

fn pick(all: &[Check], id: &str) -> Check {
    all.iter().find(|check| check.id == id).unwrap().clone()
}

fn change(part: Part) -> StoreChange {
    StoreChange {
        action: Action::Update,
        part,
        subject: String::from("en-US title"),
        fields: Vec::new(),
    }
}

fn finding(severity: FindingSeverity) -> Finding {
    Finding {
        severity,
        part: None,
        path: String::from("play/app.yml"),
        message: String::from("is wrong"),
    }
}

fn target(world: &mut World, sdk: Attr<Sdk>) {
    world.bundle.manifest.target_sdk = sdk;
}

fn misaligned(world: &mut World) {
    world.bundle.page_size.libraries[0].smallest_align = 4096;
    world.bundle.page_size.libraries[0].ok = false;
}

#[test]
fn checks_run_in_the_order_of_the_table_when_every_input_is_given() {
    // Arrange
    let world = World::new();
    // Act
    let ids: Vec<&str> = world.checks().iter().map(|check| check.id).collect();
    // Assert
    assert_eq!(
        ids,
        [
            "manifest-valid",
            "listing-pushed",
            "listing-complete",
            "data-safety",
            "declarations",
            "bundle-package",
            "bundle-debuggable",
            "bundle-version-code",
            "bundle-target-api",
            "bundle-16kb",
            "bundle-arm64",
            "bundle-signed",
            "upload-key",
            "release-notes",
            "production-access",
        ]
    );
}

#[test]
fn checks_pass_and_the_web_ones_are_not_checked_when_everything_is_right() {
    // Arrange
    let world = World::new();
    // Act
    let all = world.checks();
    // Assert
    for check in &all {
        let expected = if check.web { None } else { Some(true) };
        assert_eq!(check.ok, expected, "{}: {}", check.id, check.message);
    }
    assert!(!failed(&all));
    assert_eq!(all.iter().filter(|check| check.web).count(), 3);
}

#[test]
fn check_manifest_valid_passes_when_findings_hold_only_a_warning() {
    // Arrange
    let mut world = World::new();
    world.findings = vec![finding(FindingSeverity::Warning)];
    // Act
    let check = world.check("manifest-valid");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_manifest_valid_fails_when_a_finding_is_an_error() {
    // Arrange
    let mut world = World::new();
    world.findings = vec![
        finding(FindingSeverity::Error),
        finding(FindingSeverity::Error),
    ];
    // Act
    let check = world.check("manifest-valid");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert_eq!(check.severity, Severity::Error);
    assert!(check.message.contains("2 errors"), "{}", check.message);
    assert_eq!(check.fix.as_deref(), Some("droidless store validate"));
}

#[test]
fn check_manifest_valid_is_not_checked_when_there_is_no_play_directory() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.findings = None;
    // Act
    let check = pick(&checks(&inputs), "manifest-valid");
    // Assert
    assert_eq!(
        (check.ok, check.message.as_str()),
        (None, "no play/ directory")
    );
}

#[test]
fn check_listing_pushed_passes_when_only_data_safety_would_change() {
    // Arrange
    let mut world = World::new();
    world.store_plan.changes.push(change(Part::DataSafety));
    // Act
    let check = world.check("listing-pushed");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_listing_pushed_fails_when_a_text_media_or_details_change_is_left() {
    // Arrange
    let mut world = World::new();
    for part in [Part::Text, Part::Media, Part::Details] {
        world.store_plan.changes.push(change(part));
    }
    // Act
    let check = world.check("listing-pushed");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("3 changes"), "{}", check.message);
    assert_eq!(check.fix.as_deref(), Some("droidless store push"));
}

#[test]
fn check_listing_pushed_is_not_checked_when_there_is_no_play_directory() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.store_plan = None;
    // Act
    let check = pick(&checks(&inputs), "listing-pushed");
    // Assert
    assert_eq!(
        (check.ok, check.message.as_str()),
        (None, "no play/ directory")
    );
}

#[test]
fn check_listing_complete_passes_when_screenshots_come_from_two_device_types() {
    // Arrange
    let mut world = World::new();
    world.remote.images.insert(
        (String::from("en-US"), ImageKind::PhoneScreenshots),
        vec![Image::default()],
    );
    world.remote.images.insert(
        (String::from("en-US"), ImageKind::TvScreenshots),
        vec![Image::default()],
    );
    // Act
    let check = world.check("listing-complete");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_listing_complete_fails_and_lists_everything_missing_when_the_listing_is_bare() {
    // Arrange
    let mut world = World::new();
    world.remote.images.clear();
    world
        .remote
        .listings
        .get_mut("en-US")
        .unwrap()
        .short_description = Some(String::from("  "));
    world.remote.listings.get_mut("en-US").unwrap().title = None;
    // Act
    let check = world.check("listing-complete");
    // Assert
    assert_eq!(check.ok, Some(false));
    for missing in [
        "title",
        "short description",
        "icon",
        "feature graphic",
        "at least two screenshots (0 found)",
    ] {
        assert!(
            check.message.contains(missing),
            "{missing}: {}",
            check.message
        );
    }
    assert!(
        !check.message.contains("full description"),
        "{}",
        check.message
    );
}

#[test]
fn check_listing_complete_fails_when_play_has_one_screenshot() {
    // Arrange
    let mut world = World::new();
    world.remote.images.insert(
        (String::from("en-US"), ImageKind::PhoneScreenshots),
        vec![Image::default()],
    );
    // Act
    let check = world.check("listing-complete");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("(1 found)"), "{}", check.message);
}

#[test]
fn check_listing_complete_fails_when_the_default_language_has_no_listing() {
    // Arrange
    let mut world = World::new();
    world.default_language = Some(String::from("de-DE"));
    // Act
    let check = world.check("listing-complete");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("de-DE"), "{}", check.message);
}

#[test]
fn check_listing_complete_is_not_checked_when_play_was_not_read() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.remote = None;
    // Act
    let check = pick(&checks(&inputs), "listing-complete");
    // Assert
    assert_eq!(check.ok, None);
}

#[test]
fn check_data_safety_passes_and_names_its_evidence_when_the_lock_matches_the_csv() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("data-safety");
    // Assert
    assert_eq!(check.ok, Some(true));
    assert_eq!(
        check.message,
        "sent from this project (play/data-safety.lock matches play/data-safety.csv); \
         Play's form is not read"
    );
}

#[test]
fn check_data_safety_fails_when_the_csv_changed_after_it_was_sent() {
    // Arrange
    let mut world = World::new();
    world.local.data_safety_lock = Some(sha256_hex(b"older"));
    // Act
    let check = world.check("data-safety");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert_eq!(
        check.fix.as_deref(),
        Some("droidless store data-safety push")
    );
}

#[test]
fn check_data_safety_fails_when_the_csv_was_never_sent() {
    // Arrange
    let mut world = World::new();
    world.local.data_safety_lock = None;
    // Act
    let check = world.check("data-safety");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("not been sent"), "{}", check.message);
}

#[test]
fn check_data_safety_fails_when_the_play_directory_has_no_csv() {
    // Arrange
    let mut world = World::new();
    world.local.data_safety = None;
    // Act
    let check = world.check("data-safety");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(
        check.message.contains("data-safety.csv"),
        "{}",
        check.message
    );
}

#[test]
fn check_data_safety_is_not_checked_when_there_is_no_play_directory() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.local = None;
    // Act
    let check = pick(&checks(&inputs), "data-safety");
    // Assert
    assert_eq!(
        (check.ok, check.message.as_str()),
        (None, "no play/ directory")
    );
}

#[test]
fn check_declarations_points_to_app_content_when_it_is_asked_for() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("declarations");
    // Assert
    let step = check.checklist.unwrap();
    assert_eq!(
        (check.ok, check.web, check.severity),
        (None, true, Severity::Error)
    );
    assert!(step.steps.iter().any(|text| text.contains("App content")));
    assert_eq!(
        step.console,
        "https://play.google.com/console/u/0/developers/123/app-list"
    );
}

#[test]
fn check_bundle_package_passes_when_the_manifest_names_the_app() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("bundle-package");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_bundle_package_fails_when_the_manifest_names_another_app() {
    // Arrange
    let mut world = World::new();
    world.bundle.manifest.package = String::from("com.other");
    // Act
    let check = world.check("bundle-package");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("com.other"), "{}", check.message);
    assert!(
        check.message.contains("com.example.app"),
        "{}",
        check.message
    );
}

#[test]
fn check_bundle_debuggable_fails_when_the_manifest_is_debuggable() {
    // Arrange
    let mut world = World::new();
    let passes = world.check("bundle-debuggable");
    world.bundle.manifest.debuggable = true;
    // Act
    let fails = world.check("bundle-debuggable");
    // Assert
    assert_eq!(passes.ok, Some(true));
    assert_eq!(fails.ok, Some(false));
}

#[test]
fn check_bundle_version_code_passes_when_a_new_bundle_is_above_every_code_on_play() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_bundle_version_code_fails_when_it_is_not_the_code_asked_for() {
    // Arrange
    let mut world = World::new();
    world.version_code = 43;
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("42"), "{}", check.message);
    assert!(check.message.contains("43"), "{}", check.message);
}

#[test]
fn check_bundle_version_code_fails_when_a_new_bundle_is_not_above_play() {
    // Arrange
    let mut world = World::new();
    world.codes_on_play.insert(42);
    world.codes_on_play.remove(&41);
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("42"), "{}", check.message);
}

#[test]
fn check_bundle_version_code_passes_when_a_bundle_on_play_is_above_production() {
    // Arrange
    let mut world = World::new();
    world.bundle_on_play = true;
    world.codes_on_play.insert(42);
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_bundle_version_code_fails_when_a_bundle_on_play_is_not_above_production() {
    // Arrange
    let mut world = World::new();
    world.bundle_on_play = true;
    world.codes_on_play.insert(42);
    world.production_codes.insert(42);
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("production"), "{}", check.message);
}

#[test]
fn check_bundle_version_code_fails_when_play_holds_the_code_with_other_contents() {
    // Arrange
    let mut world = World::new();
    world.bundle_taken = true;
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert_eq!(
        check.message,
        "version code 42 is on Play with other contents"
    );
    assert_eq!(
        check.fix.as_deref(),
        Some("build it with droidless next-build's code")
    );
}

#[test]
fn check_bundle_version_code_is_not_checked_when_the_code_is_a_resource_reference() {
    // Arrange
    let mut world = World::new();
    world.bundle.manifest.version_code = Attr::Unresolved(String::from("@integer/version"));
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, None);
    assert!(
        check.message.contains("resource reference"),
        "{}",
        check.message
    );
}

#[test]
fn check_bundle_version_code_fails_when_the_manifest_sets_no_code() {
    // Arrange
    let mut world = World::new();
    world.bundle.manifest.version_code = Attr::Absent;
    // Act
    let check = world.check("bundle-version-code");
    // Assert
    assert_eq!(check.ok, Some(false));
}

#[test]
fn check_bundle_target_api_passes_when_the_target_is_the_phone_floor() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_bundle_target_api_fails_when_the_target_is_below_the_phone_floor() {
    // Arrange
    let mut world = World::new();
    target(&mut world, Attr::Value(Sdk::Level(35)));
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("35"), "{}", check.message);
    assert!(check.message.contains("36"), "{}", check.message);
}

#[test]
fn check_bundle_target_api_uses_the_tracks_floor_when_the_track_has_a_prefix() {
    // Arrange
    let mut world = World::new();
    target(&mut world, Attr::Value(Sdk::Level(34)));
    let mut results = Vec::new();
    // Act
    for track in [
        "wear:production",
        "automotive:production",
        "tv:production",
        "android_xr:production",
    ] {
        world.track = track.to_string();
        results.push(world.check("bundle-target-api").ok);
    }
    // Assert
    assert_eq!(results, [Some(false), Some(false), Some(true), Some(true)]);
}

#[test]
fn check_bundle_target_api_fails_when_the_target_is_a_preview() {
    // Arrange
    let mut world = World::new();
    target(
        &mut world,
        Attr::Value(Sdk::Preview(String::from("Baklava"))),
    );
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("Baklava"), "{}", check.message);
}

#[test]
fn check_bundle_target_api_is_not_checked_when_the_target_is_a_resource_reference() {
    // Arrange
    let mut world = World::new();
    target(
        &mut world,
        Attr::Unresolved(String::from("@integer/target")),
    );
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, None);
}

#[test]
fn check_bundle_target_api_fails_when_the_manifest_sets_no_target() {
    // Arrange
    let mut world = World::new();
    target(&mut world, Attr::Absent);
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, Some(false));
}

#[test]
fn check_bundle_target_api_fails_when_the_track_prefix_is_not_a_form_factor() {
    // Arrange
    let mut world = World::new();
    world.track = String::from("fridge:production");
    // Act
    let check = world.check("bundle-target-api");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("fridge"), "{}", check.message);
}

#[test]
fn check_bundle_16kb_passes_when_the_bundle_has_no_64_bit_code() {
    // Arrange
    let mut world = World::new();
    world.bundle.page_size.libraries.clear();
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!(check.ok, Some(true));
    assert!(
        check.message.contains("no 64-bit native code"),
        "{}",
        check.message
    );
}

#[test]
fn check_bundle_16kb_fails_when_a_library_is_not_aligned_and_the_target_is_35_or_more() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    world.now = parse_date("2027-02-01").unwrap();
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("libx.so"), "{}", check.message);
    let fix = check.fix.unwrap();
    assert!(fix.contains("NDK r28 or later"), "{fix}");
    assert!(fix.contains("-Wl,-z,max-page-size=16384"), "{fix}");
    assert!(!fix.contains("8.5.1"), "{fix}");
}

#[test]
fn check_bundle_16kb_names_the_gradle_fix_when_only_the_zip_alignment_fails() {
    // Arrange
    let mut world = World::new();
    world.bundle.page_size.zip = ZipAlignment::Aligned4K;
    world.now = parse_date("2027-02-01").unwrap();
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!(check.ok, Some(false));
    let fix = check.fix.unwrap();
    assert!(
        fix.contains("Android Gradle Plugin 8.5.1 or later"),
        "{fix}"
    );
    assert!(fix.contains("useLegacyPackaging"), "{fix}");
    assert!(!fix.contains("NDK"), "{fix}");
}

#[test]
fn check_bundle_16kb_passes_when_a_library_is_not_aligned_and_the_target_is_below_35() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    target(&mut world, Attr::Value(Sdk::Level(34)));
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!(check.ok, Some(true));
    assert!(check.message.contains("34"), "{}", check.message);
}

#[test]
fn check_16kb_is_a_warning_then_an_error_when_the_date_passes() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    world.now = parse_date("2027-01-31").unwrap() + Duration::from_secs(86_399);
    let before = world.check("bundle-16kb");
    world.now = parse_date("2027-02-01").unwrap();
    // Act
    let from = world.check("bundle-16kb");
    // Assert
    assert_eq!(
        (before.ok, before.severity),
        (Some(false), Severity::Warning)
    );
    assert_eq!((from.ok, from.severity), (Some(false), Severity::Error));
}

fn with_abis(world: &mut World, abis: &[&str]) {
    world.bundle.abis = abis.iter().map(|abi| (*abi).to_owned()).collect();
}

#[test]
fn check_arm64_passes_when_the_bundle_has_arm64_v8a() {
    // Arrange
    let mut world = World::new();
    with_abis(&mut world, &["arm64-v8a", "x86_64"]);
    // Act
    let check = world.check("bundle-arm64");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_arm64_passes_when_the_bundle_has_no_native_code() {
    // Arrange
    let mut world = World::new();
    with_abis(&mut world, &[]);
    // Act
    let check = world.check("bundle-arm64");
    // Assert
    assert_eq!(check.ok, Some(true));
    assert!(
        check.message.contains("no native code"),
        "{}",
        check.message
    );
}

#[test]
fn check_arm64_is_an_error_naming_the_abis_when_the_native_code_is_x86_64_only() {
    // Arrange
    let mut world = World::new();
    with_abis(&mut world, &["x86_64"]);
    // Act
    let all = world.checks();
    let check = pick(&all, "bundle-arm64");
    // Assert
    assert_eq!((check.ok, check.severity), (Some(false), Severity::Error));
    assert!(
        check.message.contains("only for x86_64"),
        "{}",
        check.message
    );
    assert!(
        check
            .fix
            .as_deref()
            .unwrap()
            .contains("cargo ndk -t arm64-v8a"),
        "{:?}",
        check.fix
    );
    assert!(failed(&all));
}

#[test]
fn check_arm64_says_play_wants_64_bit_code_when_only_armeabi_v7a_is_there() {
    // Arrange
    let mut world = World::new();
    with_abis(&mut world, &["armeabi-v7a"]);
    // Act
    let check = world.check("bundle-arm64");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("armeabi-v7a"), "{}", check.message);
    assert!(check.message.contains("64-bit"), "{}", check.message);
}

#[test]
fn check_16kb_is_an_error_before_the_date_when_strict() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    world.now = parse_date("2027-01-31").unwrap();
    world.strict = true;
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!((check.ok, check.severity), (Some(false), Severity::Error));
    assert!(failed(&world.checks()));
}

#[test]
fn check_16kb_stays_a_warning_before_the_date_when_not_strict() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    world.now = parse_date("2027-01-31").unwrap();
    // Act
    let all = world.checks();
    // Assert
    assert!(!failed(&all));
}

#[test]
fn check_bundle_16kb_is_not_checked_when_the_target_is_a_resource_reference() {
    // Arrange
    let mut world = World::new();
    misaligned(&mut world);
    target(
        &mut world,
        Attr::Unresolved(String::from("@integer/target")),
    );
    // Act
    let check = world.check("bundle-16kb");
    // Assert
    assert_eq!(check.ok, None);
}

#[test]
fn check_bundle_signed_passes_and_says_the_signature_is_not_verified_when_signed() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("bundle-signed");
    // Assert
    assert_eq!(check.ok, Some(true));
    assert_eq!(
        check.message,
        "signed by AA:BB:CC; the signature is not verified"
    );
}

#[test]
fn check_bundle_signed_fails_when_the_bundle_has_no_signer() {
    // Arrange
    let mut world = World::new();
    world.bundle.signer = None;
    // Act
    let check = world.check("bundle-signed");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.fix.is_some());
}

#[test]
fn check_upload_key_shows_the_fingerprint_when_the_bundle_is_signed() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("upload-key");
    // Assert
    let step = check.checklist.unwrap();
    assert_eq!((check.ok, check.web), (None, true));
    assert!(
        step.steps
            .iter()
            .any(|text| text.contains("Play app signing"))
    );
    assert!(step.steps.iter().any(|text| text.contains(FINGERPRINT)));
}

#[test]
fn check_upload_key_has_no_fingerprint_step_when_there_is_no_bundle() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.bundle = None;
    // Act
    let check = pick(&checks(&inputs), "upload-key");
    // Assert
    let step = check.checklist.unwrap();
    assert_eq!(check.ok, None);
    assert!(!step.steps.iter().any(|text| text.contains(FINGERPRINT)));
}

#[test]
fn check_release_notes_passes_when_the_default_language_has_a_file_that_fits() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("release-notes");
    // Assert
    assert_eq!(check.ok, Some(true));
}

#[test]
fn check_release_notes_fails_when_the_default_language_has_no_file() {
    // Arrange
    let mut world = World::new();
    world.default_language = Some(String::from("de-DE"));
    // Act
    let check = world.check("release-notes");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("de-DE"), "{}", check.message);
}

#[test]
fn check_release_notes_fails_when_a_file_is_over_the_limit() {
    // Arrange
    let long = "n".repeat(501);
    let (dir, local) = local_files(&[("release-notes/de-DE.txt", long.as_bytes())]);
    let mut world = World::new();
    (world._dir, world.local) = (dir, local);
    // Act
    let check = world.check("release-notes");
    // Assert
    assert_eq!(check.ok, Some(false));
    assert!(check.message.contains("de-DE.txt"), "{}", check.message);
}

#[test]
fn check_release_notes_is_not_checked_when_there_is_no_play_directory() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.local = None;
    // Act
    let check = pick(&checks(&inputs), "release-notes");
    // Assert
    assert_eq!(
        (check.ok, check.message.as_str()),
        (None, "no play/ directory")
    );
}

#[test]
fn check_release_notes_is_not_checked_when_the_default_language_is_unknown() {
    // Arrange
    let mut world = World::new();
    world.default_language = None;
    // Act
    let check = world.check("release-notes");
    // Assert
    assert_eq!(check.ok, None);
}

#[test]
fn check_production_access_points_to_apply_for_production_when_asked_for() {
    // Arrange
    let world = World::new();
    // Act
    let check = world.check("production-access");
    // Assert
    let step = check.checklist.unwrap();
    assert_eq!((check.ok, check.web), (None, true));
    let text = step.steps.join(" ");
    assert!(text.contains("Apply for production"), "{text}");
    assert!(text.contains("12 testers for 14 days"), "{text}");
}

#[test]
fn bundle_checks_are_not_checked_when_no_bundle_file_is_given() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.bundle = None;
    // Act
    let all = checks(&inputs);
    // Assert
    for id in [
        "bundle-package",
        "bundle-debuggable",
        "bundle-target-api",
        "bundle-16kb",
        "bundle-arm64",
        "bundle-signed",
    ] {
        let check = pick(&all, id);
        assert_eq!(check.ok, None, "{id}");
        assert_eq!(
            check.message, "no bundle file given; checked by Play",
            "{id}"
        );
    }
    assert!(!failed(&all));
}

#[test]
fn checks_lists_every_failure_when_several_fail() {
    // Arrange
    let mut world = World::new();
    world.findings = vec![finding(FindingSeverity::Error)];
    world.bundle.manifest.debuggable = true;
    world.bundle.signer = None;
    // Act
    let all = world.checks();
    // Assert
    let failing: Vec<&str> = all
        .iter()
        .filter(|check| check.ok == Some(false))
        .map(|check| check.id)
        .collect();
    assert_eq!(
        failing,
        ["manifest-valid", "bundle-debuggable", "bundle-signed"]
    );
    assert!(failed(&all));
}

fn bare(ok: Option<bool>, severity: Severity, web: bool) -> Check {
    Check {
        id: "x",
        ok,
        severity,
        message: String::new(),
        fix: None,
        web,
        checklist: None,
    }
}

#[test]
fn failed_is_false_when_only_web_and_warning_checks_are_not_ok() {
    // Arrange
    let all = [
        bare(None, Severity::Error, true),
        bare(Some(false), Severity::Warning, false),
        bare(None, Severity::Error, false),
        bare(Some(true), Severity::Error, false),
    ];
    // Act
    let result = failed(&all);
    // Assert
    assert!(!result);
}

#[test]
fn failed_is_true_when_a_check_with_severity_error_is_false() {
    // Arrange
    let all = [
        bare(Some(true), Severity::Error, false),
        bare(Some(false), Severity::Error, false),
    ];
    // Act
    let result = failed(&all);
    // Assert
    assert!(result);
}

#[test]
fn check_serializes_without_a_checklist_when_it_has_none() {
    // Arrange
    let check = bare(None, Severity::Warning, true);
    // Act
    let json = serde_json::to_value(&check).unwrap();
    // Assert
    assert_eq!(json["severity"], "warning");
    assert_eq!(json["ok"], serde_json::Value::Null);
    assert!(json.get("checklist").is_none());
}

/// A real SHA-256 fingerprint: 32 upper-case hex bytes joined by colons, 95 characters.
fn full_fingerprint() -> String {
    vec!["AB"; 32].join(":")
}

#[test]
fn check_bundle_signed_shows_the_whole_fingerprint_when_it_is_95_characters_long() {
    // Arrange
    let mut world = World::new();
    let fingerprint = full_fingerprint();
    world.bundle.signer.as_mut().unwrap().certificate_sha256 = fingerprint.clone();
    // Act
    let check = world.check("bundle-signed");
    // Assert
    assert_eq!(fingerprint.len(), 95);
    assert_eq!(
        check.message,
        format!("signed by {fingerprint}; the signature is not verified")
    );
}

#[test]
fn check_upload_key_shows_the_whole_fingerprint_when_it_is_95_characters_long() {
    // Arrange
    let mut world = World::new();
    let fingerprint = full_fingerprint();
    world.bundle.signer.as_mut().unwrap().certificate_sha256 = fingerprint.clone();
    // Act
    let check = world.check("upload-key");
    // Assert
    let steps = check.checklist.unwrap().steps;
    assert!(
        steps.iter().any(|text| text.ends_with(&fingerprint)),
        "{steps:?}"
    );
}

#[test]
fn check_version_code_compares_with_production_when_no_bundle_file_is_given() {
    // Arrange
    let mut world = World::new();
    world.production_codes = BTreeSet::from([10, 42]);
    let mut inputs = world.inputs();
    inputs.bundle = None;
    // Act
    let all = checks(&inputs);
    // Assert
    let check = pick(&all, "bundle-version-code");
    assert_eq!(check.ok, Some(false));
    assert_eq!(
        check.message,
        "version code 42 is not above 42, the highest in production"
    );
    assert!(failed(&all));
}

#[test]
fn check_version_code_passes_when_no_bundle_file_is_given_and_production_is_below() {
    // Arrange
    let world = World::new();
    let mut inputs = world.inputs();
    inputs.bundle = None;
    // Act
    let all = checks(&inputs);
    // Assert
    assert_eq!(pick(&all, "bundle-version-code").ok, Some(true));
    assert!(!failed(&all));
}

#[test]
fn checks_keep_each_checklist_json_when_its_text_is_a_function() {
    // Arrange
    let world = World::new();
    let app_list = "https://play.google.com/console/u/0/developers/123/app-list";
    let certificate = world
        .bundle
        .signer
        .as_ref()
        .map(|signer| signer.certificate_sha256.clone())
        .unwrap();
    // Act
    let all = world.checks();
    // Assert
    let checklist_json =
        |id: &str| serde_json::to_value(pick(&all, id).checklist.unwrap()).unwrap();
    assert_eq!(
        checklist_json("declarations"),
        serde_json::json!({
            "title": "Declarations",
            "steps": [
                "Open Play Console › Policy and programs › App content",
                "Complete every declaration listed there, until each shows as done",
            ],
            "console": app_list,
        })
    );
    assert_eq!(
        checklist_json("upload-key"),
        serde_json::json!({
            "title": "Upload key",
            "steps": [
                "Open Play Console › Test and release › App integrity › Play app signing",
                format!(
                    "Compare the upload key certificate's SHA-256 shown there with the bundle's: {certificate}"
                ),
            ],
            "console": app_list,
        })
    );
    assert_eq!(
        checklist_json("production-access"),
        serde_json::json!({
            "title": "Production access",
            "steps": [
                "Open Play Console › Test and release › Production",
                "Choose \"Apply for production\" and answer its questions; a new personal account must first run a closed test with 12 testers for 14 days",
            ],
            "console": app_list,
        })
    );
    let developer = Some("123");
    assert_eq!(
        pick(&all, "declarations").checklist,
        Some(declarations_done_checklist(developer))
    );
    assert_eq!(
        pick(&all, "upload-key").checklist,
        Some(upload_key_checklist(developer, Some(&certificate)))
    );
    assert_eq!(
        pick(&all, "production-access").checklist,
        Some(production_access_checklist(developer))
    );
}
