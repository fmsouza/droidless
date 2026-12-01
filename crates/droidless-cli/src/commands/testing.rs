//! `droidless testing`: builds shared with testers outside the tracks.

use droidless_artifact::read_bundle;
use droidless_core::{Error, Result, Stage};
use droidless_http::Protocol;
use droidless_play::file_sha256;
use droidless_play::generated::internalappsharingartifacts::{uploadapk, uploadbundle};
use droidless_store::refuse_other_app;
use serde_json::{Value, json};

use crate::cli::TestingShareArgs;
use crate::context::Context;

const BUNDLE_TYPE: &str = "application/octet-stream";
const APK_TYPE: &str = "application/vnd.android.package-archive";

/// What kind of file `testing share` was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bundle,
    Apk,
}

/// `droidless testing share`: sends an .aab or an .apk through internal app sharing and prints
/// the download link. A bundle is read first and refused when it is another app's (D18); an APK
/// is not read (D4). Under `--dry-run` the file is read and nothing is sent, no token made.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, for a file that is neither an .aab nor an
/// .apk, and for a bundle of another app; in the `check` stage for a bundle it cannot read; in
/// the `config` stage when an APK cannot be read; and in the `account` stage when Google refuses
/// the upload or stored a file whose SHA-256 differs.
pub(crate) fn share(context: &mut Context<'_>, args: &TestingShareArgs) -> Result<()> {
    context.require_no_overlay()?;
    let kind = kind_of(args)?;
    let app = context.require_app()?.to_owned();
    let file = args.file.display().to_string();
    let sha256 = match kind {
        Kind::Bundle => {
            let bundle = read_bundle(&args.file)?;
            refuse_other_app(&bundle, &app)?;
            bundle.sha256
        }
        Kind::Apk => file_sha256(&args.file)?,
    };
    if args.dry.dry_run {
        return context.ui.result(
            &format!("Would share {file} for {app}."),
            &json!({"packageName": app, "file": file, "dryRun": true}),
        );
    }
    let play = context.play()?;
    let artifact = match kind {
        Kind::Bundle => {
            play.upload(uploadbundle(&app)?, &args.file, BUNDLE_TYPE, Protocol::Auto)?
        }
        Kind::Apk => play.upload(uploadapk(&app)?, &args.file, APK_TYPE, Protocol::Auto)?,
    };
    let differs = artifact
        .sha256
        .as_deref()
        .is_some_and(|stored| !stored.eq_ignore_ascii_case(&sha256));
    if differs {
        return Err(Error::new(
            Stage::Account,
            format!("Google stored a file whose SHA-256 differs from {file}"),
        )
        .with_fix("share it again"));
    }
    let mut document = serde_json::to_value(&artifact).map_err(|error| {
        Error::new(Stage::Run, error.to_string()).with_fix("report this as a bug")
    })?;
    if let Value::Object(fields) = &mut document {
        fields.insert("packageName".to_owned(), json!(app));
        fields.insert("file".to_owned(), json!(file));
        fields.insert("dryRun".to_owned(), json!(false));
    }
    let link = artifact.download_url.as_deref().unwrap_or_default();
    let human = format!(
        "{link}\nAnyone you added as an internal app sharing tester can install it from that link."
    );
    context.ui.result(&human, &document)
}

/// The kind of file named, by its extension in any case (pre-flight D3).
fn kind_of(args: &TestingShareArgs) -> Result<Kind> {
    let extension = args
        .file
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("aab") => Ok(Kind::Bundle),
        Some("apk") => Ok(Kind::Apk),
        _ => Err(
            Error::new(Stage::Usage, "testing share takes an .aab or an .apk")
                .with_fix("pass the bundle or the APK file"),
        ),
    }
}

#[cfg(test)]
#[path = "testing_test.rs"]
mod tests;
