//! A bundle on its way to Play: reused when Play holds it, refused when its version code holds
//! other contents, else uploaded and compared with Google's hash (D17).

use std::path::Path;
use std::time::SystemTime;

use droidless_artifact::{Attr, BundleInfo};
use droidless_core::{Error, Result, Stage, play_floors, quoted};
use droidless_manifest::MAX_VERSION_CODE;
use droidless_play::Edit;
use droidless_play::generated::edits::bundles::{self, UploadParams};
use droidless_play::generated::edits::deobfuscationfiles::{self, DeobfuscationFileType};
use serde::Serialize;

use crate::codes::codes_on_play;
use crate::preflight::{Check, Inputs, checks};

/// How much of a name from a bundle or from Play an error shows.
const MAX_SHOWN: usize = 80;
const CONTENT_TYPE: &str = "application/octet-stream";

/// The bundle a release is for, once Play holds it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentBundle {
    pub version_code: u32,
    pub sha256: String,
    /// Play held the file already, so nothing was uploaded.
    pub reused: bool,
}

/// Whether Play holds the bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnPlay {
    /// A bundle with the file's SHA-256.
    Held,
    /// No bundle with its version code.
    Missing,
    /// A bundle with the file's version code and another SHA-256.
    Taken,
}

/// The version code of `bundle`, which must be one Play takes (D3).
///
/// # Errors
///
/// Fails in the `check` stage when the manifest sets none, sets a resource reference, or sets 0 or
/// a number above `MAX_VERSION_CODE`.
pub fn version_code(bundle: &BundleInfo) -> Result<u32> {
    let file = quoted(&bundle.path.display().to_string(), MAX_SHOWN);
    match &bundle.manifest.version_code {
        Attr::Value(code) if (1..=MAX_VERSION_CODE).contains(code) => Ok(*code),
        Attr::Value(code) => Err(Error::new(
            Stage::Check,
            format!("{file} has version code {code}, which Play does not take"),
        )
        .with_fix(format!(
            "build with a version code from 1 to {MAX_VERSION_CODE}"
        ))),
        Attr::Absent => Err(Error::new(
            Stage::Check,
            format!("{file} has no versionCode in its manifest"),
        )
        .with_fix("set versionCode in the app's build")),
        Attr::Unresolved(_) => Err(Error::new(
            Stage::Check,
            "versionCode is a resource reference droidless does not resolve",
        )
        .with_fix("set it as a literal in the manifest")),
    }
}

/// Refuses a bundle of an app other than `package` (D18).
///
/// # Errors
///
/// Fails in the `usage` stage when the manifest's package is another.
pub fn refuse_other_app(bundle: &BundleInfo, package: &str) -> Result<()> {
    if bundle.manifest.package == package {
        return Ok(());
    }
    let file = quoted(&bundle.path.display().to_string(), MAX_SHOWN);
    let (found, wanted) = (
        quoted(&bundle.manifest.package, MAX_SHOWN),
        quoted(package, MAX_SHOWN),
    );
    Err(Error::new(
        Stage::Usage,
        format!("{file} is a bundle of {found}, not {wanted}"),
    )
    .with_fix(format!(
        "pass --app {found}, or build the bundle of {wanted}"
    )))
}

/// Whether a bundle is checked before or after droidless signs it (M7 D24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// The check stage: Gradle's output, which droidless signs later.
    Unsigned,
    /// `upload`: the bundle Play receives.
    Signed,
}

/// What is wrong with `bundle` before it goes to `track` of `package`, and what only deserves a
/// warning: a bundle of another app is a `usage` error (D18); a debuggable one, a version code
/// Play does not take, or a signature that is not what `expect` says, a `check` error; a target
/// API below the floor, the 16 KB rule and a missing `arm64-v8a` are the returned warnings (D8),
/// or with `strict` a `check` error.
///
/// # Errors
///
/// As above.
pub fn check_bundle(
    bundle: &BundleInfo,
    package: &str,
    track: &str,
    now: SystemTime,
    expect: Expect,
    strict: bool,
) -> Result<Vec<String>> {
    refuse_other_app(bundle, package)?;
    let code = version_code(bundle)?;
    let floors = play_floors()?;
    let none = std::collections::BTreeSet::new();
    let found = checks(&Inputs {
        package,
        developer: None,
        track,
        findings: None,
        store_plan: None,
        remote: None,
        default_language: None,
        local: None,
        bundle: Some(bundle),
        version_code: code,
        bundle_on_play: false,
        bundle_taken: false,
        codes_on_play: &none,
        production_codes: &none,
        floors: &floors,
        now,
        strict,
    });
    let failed = |id: &str| {
        found
            .iter()
            .find(|check| check.id == id && check.ok == Some(false))
    };
    let refused: &[&str] = match expect {
        Expect::Unsigned => &["bundle-debuggable"],
        Expect::Signed => &["bundle-debuggable", "bundle-signed"],
    };
    for id in refused {
        if let Some(check) = failed(id) {
            return Err(Error::new(Stage::Check, check.message.clone())
                .with_fix(check.fix.clone().unwrap_or_default()));
        }
    }
    if expect == Expect::Unsigned && bundle.signer.is_some() {
        let file = quoted(&bundle.path.display().to_string(), MAX_SHOWN);
        return Err(
            Error::new(Stage::Check, format!("{file} is signed already"))
                .with_fix("droidless signs it in the sign stage; build it with droidless build"),
        );
    }
    let mut warned = ["bundle-target-api", "bundle-16kb", "bundle-arm64"]
        .into_iter()
        .filter_map(failed)
        .peekable();
    if strict && let Some(check) = warned.peek() {
        return Err(
            Error::new(Stage::Check, format!("{} (strict checks)", check.message))
                .with_fix(check.fix.clone().unwrap_or_default()),
        );
    }
    Ok(warned.map(warning).collect())
}

fn warning(check: &Check) -> String {
    match &check.fix {
        Some(fix) => format!("warning: {} — {fix}", check.message),
        None => format!("warning: {}", check.message),
    }
}

/// Whether Play holds `bundle`, by its SHA-256 in `edits.bundles.list`.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses the list. A version code that Play holds with
/// other contents is `OnPlay::Taken`, which the caller decides on.
pub fn bundle_on_play(edit: &Edit<'_>, bundle: &BundleInfo) -> Result<OnPlay> {
    let code = version_code(bundle)?;
    let listed = edit.call(bundles::list(edit.package(), edit.id())?)?;
    let mut taken = false;
    for held in listed.bundles.unwrap_or_default() {
        if held
            .sha256
            .as_deref()
            .is_some_and(|sha| sha.eq_ignore_ascii_case(&bundle.sha256))
        {
            return Ok(OnPlay::Held);
        }
        taken |= held
            .version_code
            .is_some_and(|held| u32::try_from(held) == Ok(code));
    }
    if taken {
        return Ok(OnPlay::Taken);
    }
    Ok(OnPlay::Missing)
}

/// The refusal of a version code that Play holds with other contents.
fn taken_error(code: u32) -> Error {
    Error::new(
        Stage::Check,
        format!("version code {code} is on Play with other contents"),
    )
    .with_fix("build it with droidless next-build's code")
}

/// What `send_bundle` would do, sending nothing: whether Play holds the file, and refusing a
/// version code that Play holds for another bundle, an APK or a release.
///
/// # Errors
///
/// As `bundle_on_play`, and in the `check` stage when Play holds the code with other contents or
/// another build or release holds it.
pub fn would_send(edit: &Edit<'_>, bundle: &BundleInfo) -> Result<OnPlay> {
    let found = bundle_on_play(edit, bundle)?;
    let code = version_code(bundle)?;
    if found == OnPlay::Taken {
        return Err(taken_error(code));
    }
    if found == OnPlay::Missing && codes_on_play(edit)?.contains(&code) {
        return Err(Error::new(
            Stage::Check,
            format!("version code {code} is on Play in another build or release"),
        )
        .with_fix("build it with droidless next-build's code"));
    }
    Ok(found)
}

/// What a file sent beside a bundle lets Play read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DebugFileKind {
    /// R8's or ProGuard's `mapping.txt`: Play's `proguard`.
    Mapping,
    /// `native-debug-symbols.zip`: Play's `nativeCode`.
    NativeSymbols,
}

impl DebugFileKind {
    /// The name the file has in the result.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mapping => "mapping",
            Self::NativeSymbols => "native-code",
        }
    }
}

/// Uploads the mapping or the native debug symbols of the bundle with `version_code`, in the
/// edit that holds the bundle.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses the upload, and in the `check` stage when the
/// version code is more than Play allows.
pub fn send_debug_file(
    edit: &Edit<'_>,
    version_code: u32,
    kind: DebugFileKind,
    file: &Path,
) -> Result<()> {
    let code = i32::try_from(version_code).map_err(|_| {
        Error::new(
            Stage::Check,
            format!("version code {version_code} is above what Play allows"),
        )
        .with_fix("build it with a smaller version code")
    })?;
    let wire = match kind {
        DebugFileKind::Mapping => DeobfuscationFileType::Proguard,
        DebugFileKind::NativeSymbols => DeobfuscationFileType::NativeCode,
    };
    let call = deobfuscationfiles::upload(edit.package(), edit.id(), code, &wire)?;
    edit.upload(call, file, CONTENT_TYPE)?;
    Ok(())
}

/// D17: reuses a bundle with the file's hash, refuses a code taken by other contents, else
/// uploads and compares Google's `Bundle.sha256` with the file's, which `bundle` already holds.
///
/// # Errors
///
/// Fails in the `check` stage when Play holds the version code with other contents, and in the
/// `account` stage when Google refuses the list or the upload, or stored a file whose SHA-256 differs.
pub fn send_bundle(edit: &Edit<'_>, bundle: &BundleInfo) -> Result<SentBundle> {
    let code = version_code(bundle)?;
    let reused = match bundle_on_play(edit, bundle)? {
        OnPlay::Held => true,
        OnPlay::Missing => false,
        OnPlay::Taken => return Err(taken_error(code)),
    };
    if !reused {
        let call = bundles::upload(edit.package(), edit.id(), &UploadParams::default())?;
        let stored = edit.upload(call, &bundle.path, CONTENT_TYPE)?;
        let differs = stored
            .sha256
            .as_deref()
            .is_some_and(|sha| !sha.eq_ignore_ascii_case(&bundle.sha256));
        if differs {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "Google stored a file whose SHA-256 differs from {}",
                    bundle.path.display()
                ),
            )
            .with_fix("discard the edit and upload it again"));
        }
    }
    Ok(SentBundle {
        version_code: code,
        sha256: bundle.sha256.clone(),
        reused,
    })
}

#[cfg(test)]
#[path = "upload_test.rs"]
mod tests;
