//! The checks a release goes through before it is sent to production review (D20).

use std::collections::BTreeSet;
use std::time::SystemTime;

use droidless_artifact::{Attr, BundleInfo, PageSize, Sdk, ZipAlignment};
use droidless_core::{PlayFloors, quoted};
use droidless_manifest::{Finding, ImageKind, Part, PlayDir, Severity as FindingSeverity, WebPart};
use serde::Serialize;

use crate::notes::release_notes;
use crate::plan::StorePlan;
use crate::release::{FormFactor, form_factor};
use crate::remote::Remote;
use crate::web::{ConsolePage, WebStep, console_url};

/// How much of a name or a value from a file, Play or a bundle a message shows.
const MAX_SHOWN: usize = 80;
const NO_BUNDLE: &str = "no bundle file given; checked by Play";
const NO_PLAY: &str = "no play/ directory";
const APP_INTEGRITY: &str = "Play Console › Test and release › App integrity › Play app signing";
/// The screenshots Play wants across the device types.
const SCREENSHOTS: [ImageKind; 5] = [
    ImageKind::PhoneScreenshots,
    ImageKind::SevenInchScreenshots,
    ImageKind::TenInchScreenshots,
    ImageKind::TvScreenshots,
    ImageKind::WearScreenshots,
];
const MIN_SCREENSHOTS: usize = 2;

/// Whether a check that is not ok stops a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Error,
    Warning,
}

/// One check and what it found: `ok` is `None` when it was not checked (a step in the Console, or
/// an input that was not there); that never counts as passing and never fails the pre-flight.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub ok: Option<bool>,
    pub severity: Severity,
    pub message: String,
    pub fix: Option<String>,
    pub web: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<WebStep>,
}

/// Everything the checks read, gathered before they run.
#[derive(Debug)]
pub struct Inputs<'a> {
    pub package: &'a str,
    pub developer: Option<&'a str>,
    pub track: &'a str,
    /// `store validate`'s findings; `None` without a `play/` directory.
    pub findings: Option<&'a [Finding]>,
    /// The plan of a push of the text, media and details; `None` without a `play/` directory.
    pub store_plan: Option<&'a StorePlan>,
    pub remote: Option<&'a Remote>,
    pub default_language: Option<&'a str>,
    pub local: Option<&'a PlayDir>,
    pub bundle: Option<&'a BundleInfo>,
    /// The version code the release is for.
    pub version_code: u32,
    pub bundle_on_play: bool,
    /// Play holds the version code with other contents than the bundle's.
    pub bundle_taken: bool,
    pub codes_on_play: &'a BTreeSet<u32>,
    pub production_codes: &'a BTreeSet<u32>,
    pub floors: &'a PlayFloors,
    pub now: SystemTime,
    /// Every check that fails is an error, whatever its usual severity (`checks.strict`).
    pub strict: bool,
}

impl Check {
    fn new(id: &'static str, ok: Option<bool>, message: impl Into<String>) -> Self {
        Self {
            id,
            ok,
            severity: Severity::Error,
            message: message.into(),
            fix: None,
            web: false,
            checklist: None,
        }
    }

    fn pass(id: &'static str, message: impl Into<String>) -> Self {
        Self::new(id, Some(true), message)
    }

    fn fail(id: &'static str, message: impl Into<String>, fix: impl Into<String>) -> Self {
        let mut check = Self::new(id, Some(false), message);
        check.fix = Some(fix.into());
        check
    }

    fn skipped(id: &'static str, message: impl Into<String>) -> Self {
        Self::new(id, None, message)
    }

    /// A step only a person can do in the Console.
    fn web(id: &'static str, message: &str, checklist: WebStep) -> Self {
        let mut check = Self::new(id, None, message);
        check.web = true;
        check.checklist = Some(checklist);
        check
    }
}

/// Runs every check, in the order of the table, whatever the others say.
#[must_use]
pub fn checks(inputs: &Inputs<'_>) -> Vec<Check> {
    let mut found = vec![
        manifest_valid(inputs),
        listing_pushed(inputs),
        listing_complete(inputs),
        data_safety(inputs),
        declarations(inputs),
        bundle_check(inputs, "bundle-package", bundle_package),
        bundle_check(inputs, "bundle-debuggable", bundle_debuggable),
        version_code_check(inputs),
        bundle_check(inputs, "bundle-target-api", bundle_target_api),
        bundle_check(inputs, "bundle-16kb", bundle_16kb),
        bundle_check(inputs, "bundle-arm64", bundle_arm64),
        bundle_check(inputs, "bundle-signed", bundle_signed),
        upload_key(inputs),
        release_notes_check(inputs),
        production_access(inputs),
    ];
    if inputs.strict {
        for check in &mut found {
            check.severity = Severity::Error;
        }
    }
    found
}

/// Whether the pre-flight fails: a check with severity `error` that is not ok (D20).
#[must_use]
pub fn failed(checks: &[Check]) -> bool {
    checks
        .iter()
        .any(|check| check.ok == Some(false) && check.severity == Severity::Error)
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

fn manifest_valid(inputs: &Inputs<'_>) -> Check {
    const ID: &str = "manifest-valid";
    let Some(findings) = inputs.findings else {
        return Check::skipped(ID, NO_PLAY);
    };
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == FindingSeverity::Error)
        .count();
    if errors == 0 {
        return Check::pass(ID, "play/ has no error");
    }
    Check::fail(
        ID,
        format!("play/ has {}", plural(errors, "error")),
        "droidless store validate",
    )
}

fn listing_pushed(inputs: &Inputs<'_>) -> Check {
    const ID: &str = "listing-pushed";
    let Some(plan) = inputs.store_plan else {
        return Check::skipped(ID, NO_PLAY);
    };
    // Data safety is its own check.
    let left = plan
        .changes
        .iter()
        .filter(|change| matches!(change.part, Part::Text | Part::Media | Part::Details))
        .count();
    if left == 0 {
        return Check::pass(ID, "Play's listing matches play/");
    }
    Check::fail(
        ID,
        format!("{} of play/ are not on Play", plural(left, "change")),
        "droidless store push",
    )
}

fn listing_complete(inputs: &Inputs<'_>) -> Check {
    const ID: &str = "listing-complete";
    let Some(remote) = inputs.remote else {
        return Check::skipped(ID, "Play's listing was not read");
    };
    let Some(language) = inputs.default_language else {
        return Check::fail(
            ID,
            "Play has no default language",
            "set the default language of the app in the Play Console",
        );
    };
    let shown = quoted(language, MAX_SHOWN);
    let Some(listing) = remote.listings.get(language) else {
        return Check::fail(
            ID,
            format!("Play has no listing in {shown}, the default language"),
            "droidless store push",
        );
    };
    let filled = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    let held = |kind: ImageKind| {
        remote
            .images
            .get(&(language.to_string(), kind))
            .map_or(0, Vec::len)
    };
    let mut missing = Vec::new();
    for (name, text) in [
        ("title", &listing.title),
        ("short description", &listing.short_description),
        ("full description", &listing.full_description),
    ] {
        if !filled(text) {
            missing.push(name.to_string());
        }
    }
    for (name, kind) in [
        ("icon", ImageKind::Icon),
        ("feature graphic", ImageKind::FeatureGraphic),
    ] {
        if held(kind) == 0 {
            missing.push(name.to_string());
        }
    }
    let screenshots: usize = SCREENSHOTS.into_iter().map(held).sum();
    if screenshots < MIN_SCREENSHOTS {
        missing.push(format!("at least two screenshots ({screenshots} found)"));
    }
    if missing.is_empty() {
        return Check::pass(ID, format!("Play's listing in {shown} is complete"));
    }
    Check::fail(
        ID,
        format!("Play's listing in {shown} lacks: {}", missing.join(", ")),
        "droidless store push",
    )
}

fn data_safety(inputs: &Inputs<'_>) -> Check {
    const ID: &str = "data-safety";
    const FIX: &str = "droidless store data-safety push";
    let Some(local) = inputs.local else {
        return Check::skipped(ID, NO_PLAY);
    };
    let Some(file) = &local.data_safety else {
        return Check::fail(
            ID,
            "play/data-safety.csv is missing",
            "add play/data-safety.csv, then run droidless store data-safety push",
        );
    };
    match local.data_safety_lock.as_deref() {
        None => Check::fail(
            ID,
            "play/data-safety.csv has not been sent from this project",
            FIX,
        ),
        Some(lock) if lock != file.sha256 => {
            Check::fail(ID, "play/data-safety.csv changed since it was sent", FIX)
        }
        Some(_) => Check::pass(
            ID,
            "sent from this project (play/data-safety.lock matches play/data-safety.csv); \
             Play's form is not read",
        ),
    }
}

/// The checklist of the `declarations` check: every declaration of App content done.
#[must_use]
pub fn declarations_done_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: String::from("Declarations"),
        steps: vec![
            format!("Open {}", WebPart::Declarations.console()),
            String::from("Complete every declaration listed there, until each shows as done"),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

fn declarations(inputs: &Inputs<'_>) -> Check {
    Check::web(
        "declarations",
        "an app's declarations are only in the Play Console; droidless cannot check them",
        declarations_done_checklist(inputs.developer),
    )
}

/// A check of the bundle, or the check that says there is none.
fn bundle_check(
    inputs: &Inputs<'_>,
    id: &'static str,
    run: fn(&Inputs<'_>, &BundleInfo) -> Check,
) -> Check {
    inputs.bundle.map_or_else(
        || Check::skipped(id, NO_BUNDLE),
        |bundle| run(inputs, bundle),
    )
}

fn bundle_package(inputs: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-package";
    let package = &bundle.manifest.package;
    if package == inputs.package {
        return Check::pass(
            ID,
            format!("the bundle is of {}", quoted(package, MAX_SHOWN)),
        );
    }
    Check::fail(
        ID,
        format!(
            "the bundle is of {}, not {}",
            quoted(package, MAX_SHOWN),
            quoted(inputs.package, MAX_SHOWN)
        ),
        format!(
            "pass --app {}, or build the bundle of {}",
            quoted(package, MAX_SHOWN),
            quoted(inputs.package, MAX_SHOWN)
        ),
    )
}

fn bundle_debuggable(_: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-debuggable";
    if bundle.manifest.debuggable {
        return Check::fail(
            ID,
            "the bundle is debuggable, which Play refuses",
            "build the release variant, which is not debuggable",
        );
    }
    Check::pass(ID, "the bundle is not debuggable")
}

const REFERENCE_FIX: &str = "set it as a literal in the manifest";

/// The version code check: of the bundle's code when there is a file, else of the code given,
/// which is on Play and must be above every other code in production.
fn version_code_check(inputs: &Inputs<'_>) -> Check {
    match inputs.bundle {
        Some(bundle) => bundle_version_code(inputs, bundle),
        None => above_production(inputs, "bundle-version-code", inputs.version_code),
    }
}

fn above_production(inputs: &Inputs<'_>, id: &'static str, code: u32) -> Check {
    match inputs.production_codes.last() {
        Some(highest) if *highest >= code => Check::fail(
            id,
            format!("version code {code} is not above {highest}, the highest in production"),
            "build the bundle with a higher version code (build: next)",
        ),
        _ => Check::pass(
            id,
            format!("version code {code} is above every code in production"),
        ),
    }
}

fn bundle_version_code(inputs: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-version-code";
    let code = match &bundle.manifest.version_code {
        Attr::Value(code) => *code,
        Attr::Absent => {
            return Check::fail(
                ID,
                "the manifest sets no versionCode",
                "set android:versionCode in the manifest",
            );
        }
        Attr::Unresolved(_) => {
            let mut check = Check::skipped(
                ID,
                "versionCode is a resource reference droidless does not resolve",
            );
            check.fix = Some(REFERENCE_FIX.to_string());
            return check;
        }
    };
    if code != inputs.version_code {
        return Check::fail(
            ID,
            format!(
                "the bundle's version code is {code}, not {}",
                inputs.version_code
            ),
            "pass the file whose version code the release is for",
        );
    }
    if inputs.bundle_taken {
        return Check::fail(
            ID,
            format!("version code {code} is on Play with other contents"),
            "build it with droidless next-build's code",
        );
    }
    let (highest, whose) = if inputs.bundle_on_play {
        (inputs.production_codes.last(), "in production")
    } else {
        (inputs.codes_on_play.last(), "on Play")
    };
    match highest {
        Some(highest) if *highest >= code => Check::fail(
            ID,
            format!("version code {code} is not above {highest}, the highest {whose}"),
            "build the bundle with a higher version code (build: next)",
        ),
        _ => Check::pass(
            ID,
            format!("version code {code} is above every code {whose}"),
        ),
    }
}

fn bundle_target_api(inputs: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-target-api";
    let floors = inputs.floors;
    let floor = match form_factor(inputs.track) {
        Ok(FormFactor::Phone) => floors.phone,
        Ok(FormFactor::Wear) => floors.wear,
        Ok(FormFactor::Automotive) => floors.automotive,
        Ok(FormFactor::Tv) => floors.tv,
        Ok(FormFactor::Xr) => floors.xr,
        Err(error) => {
            return Check::fail(ID, error.cause(), error.fix().unwrap_or_default());
        }
    };
    let raise = format!("set targetSdkVersion to {floor} or higher, and build again");
    match &bundle.manifest.target_sdk {
        Attr::Value(Sdk::Level(level)) if *level >= floor => Check::pass(
            ID,
            format!("the bundle targets API {level}; Play requires {floor} for this track"),
        ),
        Attr::Value(Sdk::Level(level)) => Check::fail(
            ID,
            format!("the bundle targets API {level}; Play requires {floor} for this track"),
            raise,
        ),
        Attr::Value(Sdk::Preview(name)) => Check::fail(
            ID,
            format!(
                "the bundle targets the preview {}, which Play refuses",
                quoted(name, MAX_SHOWN)
            ),
            raise,
        ),
        Attr::Absent => Check::fail(ID, "the manifest sets no targetSdkVersion", raise),
        Attr::Unresolved(_) => {
            let mut check = Check::skipped(
                ID,
                "targetSdkVersion is a resource reference droidless does not resolve",
            );
            check.fix = Some(REFERENCE_FIX.to_string());
            check
        }
    }
}

fn bundle_16kb(inputs: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-16kb";
    let (floors, size) = (inputs.floors, &bundle.page_size);
    // Before the date a failure is a warning, from that day an error (D6).
    let severity = if inputs.now < floors.page_size_from {
        Severity::Warning
    } else {
        Severity::Error
    };
    if size.passes() {
        let message = if size.has_64_bit_code() {
            "the native code is aligned for 16 KB pages"
        } else {
            "the bundle has no 64-bit native code"
        };
        return Check::pass(ID, message);
    }
    let level = match &bundle.manifest.target_sdk {
        Attr::Value(Sdk::Level(level)) => Some(*level),
        Attr::Value(Sdk::Preview(_)) => Some(u32::MAX),
        Attr::Absent | Attr::Unresolved(_) => None,
    };
    match level {
        None => Check::skipped(
            ID,
            "the target API is not a literal, so droidless cannot tell if the 16 KB rule binds",
        ),
        Some(level) if level < floors.page_size_target => Check::pass(
            ID,
            format!(
                "the bundle targets API {level}, below {}, so the 16 KB rule does not bind",
                floors.page_size_target
            ),
        ),
        Some(_) => {
            let mut check = Check::fail(ID, size.problems().join("; "), fix_16kb(size));
            check.severity = severity;
            check
        }
    }
}

/// A bundle with native code and none of it for `arm64-v8a` reaches no current phone, and Play
/// wants 64-bit code beside 32-bit code.
fn bundle_arm64(_: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-arm64";
    const ARM64: &str = "arm64-v8a";
    let abis = &bundle.abis;
    if abis.is_empty() {
        return Check::pass(ID, "the bundle has no native code");
    }
    if abis.iter().any(|abi| abi == ARM64) {
        return Check::pass(ID, "the native code is built for arm64-v8a");
    }
    let list = abis
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let message = if abis.iter().any(|abi| abi == "armeabi-v7a") {
        format!(
            "the bundle's native code is built for {list} without arm64-v8a; Play requires 64-bit code beside 32-bit code"
        )
    } else {
        format!(
            "the bundle's native code is built only for {list}, which no phone runs; it needs arm64-v8a"
        )
    };
    Check::fail(
        ID,
        message,
        "build the native code for arm64-v8a too (cargo ndk -t arm64-v8a, or dx bundle --target aarch64-linux-android)",
    )
}

/// The fix for the half of the 16 KB rule that failed: the segments need a newer NDK, the zip
/// alignment a newer Gradle plugin (D5).
fn fix_16kb(size: &PageSize) -> String {
    let mut fixes = Vec::new();
    if size.libraries.iter().any(|library| !library.ok) {
        fixes.push(
            "for the library segments, build native code with NDK r28 or later, or link it with \
             -Wl,-z,max-page-size=16384, or update prebuilt libraries",
        );
    }
    if matches!(
        size.zip,
        ZipAlignment::Aligned4K | ZipAlignment::Unspecified | ZipAlignment::Unknown(_)
    ) {
        fixes.push(
            "for the zip alignment, build with Android Gradle Plugin 8.5.1 or later, or set \
             useLegacyPackaging",
        );
    }
    fixes.join("; ")
}

fn bundle_signed(_: &Inputs<'_>, bundle: &BundleInfo) -> Check {
    const ID: &str = "bundle-signed";
    match &bundle.signer {
        Some(signer) => Check::pass(
            ID,
            format!(
                "signed by {}; the signature is not verified",
                signer.certificate_sha256
            ),
        ),
        None => Check::fail(
            ID,
            "the bundle has no signature in META-INF",
            "sign the bundle with the upload key",
        ),
    }
}

/// The checklist of the `upload-key` check: the registered upload key compared with the one the
/// bundle is signed with, whose certificate's SHA-256 is `certificate` when known.
#[must_use]
pub fn upload_key_checklist(developer: Option<&str>, certificate: Option<&str>) -> WebStep {
    let compare = match certificate {
        Some(sha256) => format!(
            "Compare the upload key certificate's SHA-256 shown there with the bundle's: {sha256}"
        ),
        None => String::from(
            "Compare the upload key certificate's SHA-256 shown there with the one the \
             bundle is signed with",
        ),
    };
    WebStep {
        title: String::from("Upload key"),
        steps: vec![format!("Open {APP_INTEGRITY}"), compare],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

fn upload_key(inputs: &Inputs<'_>) -> Check {
    let certificate = inputs
        .bundle
        .and_then(|bundle| bundle.signer.as_ref())
        .map(|signer| signer.certificate_sha256.as_str());
    Check::web(
        "upload-key",
        "the registered upload key is only in the Play Console; droidless cannot check it",
        upload_key_checklist(inputs.developer, certificate),
    )
}

fn release_notes_check(inputs: &Inputs<'_>) -> Check {
    const ID: &str = "release-notes";
    let Some(local) = inputs.local else {
        return Check::skipped(ID, NO_PLAY);
    };
    let Some(language) = inputs.default_language else {
        return Check::skipped(ID, "Play's default language is not known");
    };
    let notes = match release_notes(local) {
        Ok(notes) => notes,
        Err(error) => {
            return Check::fail(ID, error.cause(), error.fix().unwrap_or_default());
        }
    };
    if notes
        .iter()
        .any(|note| note.language.as_deref() == Some(language))
    {
        return Check::pass(
            ID,
            format!(
                "play/release-notes/ has {} for {}, the default language",
                plural(notes.len(), "file"),
                quoted(language, MAX_SHOWN)
            ),
        );
    }
    let path = format!("play/release-notes/{}.txt", quoted(language, MAX_SHOWN));
    Check::fail(
        ID,
        format!("{path} is missing, the file of the default language"),
        format!("write {path}"),
    )
}

/// The checklist of the `production-access` check: applying for production.
#[must_use]
pub fn production_access_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: String::from("Production access"),
        steps: vec![
            String::from("Open Play Console › Test and release › Production"),
            String::from(
                "Choose \"Apply for production\" and answer its questions; a new personal \
                 account must first run a closed test with 12 testers for 14 days",
            ),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

fn production_access(inputs: &Inputs<'_>) -> Check {
    Check::web(
        "production-access",
        "access to production is only in the Play Console; droidless cannot check it",
        production_access_checklist(inputs.developer),
    )
}

#[cfg(test)]
#[path = "preflight_test.rs"]
mod tests;
