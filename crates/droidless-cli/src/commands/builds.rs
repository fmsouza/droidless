//! `droidless builds …`: the bundles and APKs on Play.

use droidless_core::{Error, Result, Stage, fs, parse_duration, quoted};
use droidless_play::generated::edits::deobfuscationfiles::{self, DeobfuscationFileType};
use droidless_play::generated::{edits::apks, edits::bundles, generatedapks};
use droidless_play::types::{Apk, Bundle, GeneratedApksPerSigningKey};
use droidless_play::{Change, Play, refused_status};
use serde_json::{Value, json};

use crate::cli::{BuildArgs, BuildsDownloadArgs, BuildsWaitArgs, SymbolsUploadArgs};
use crate::context::Context;

/// How much of a typed duration an error shows.
const MAX_SHOWN: usize = 20;

/// How many characters of a hash a line shows.
const HASH_SHOWN: usize = 12;

/// The bundles and APKs of an app, highest version code first.
struct Builds {
    bundles: Vec<Bundle>,
    apks: Vec<Apk>,
}

/// `droidless builds list`: every bundle and APK on Play, read in an edit that is then deleted.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the edit or a read.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let builds = read(&context.play()?, &app)?;
    let mut lines: Vec<String> = builds
        .bundles
        .iter()
        .map(|bundle| line("bundle", bundle.version_code, bundle.sha256.as_deref()))
        .collect();
    lines.extend(builds.apks.iter().map(|apk| {
        let sha = apk
            .binary
            .as_ref()
            .and_then(|binary| binary.sha256.as_deref());
        line("apk", apk.version_code, sha)
    }));
    let human = if lines.is_empty() {
        "No builds found.".to_owned()
    } else {
        lines.join("\n")
    };
    context.ui.result(
        &human,
        &json!({"packageName": app, "bundles": builds.bundles, "apks": builds.apks}),
    )
}

/// `droidless builds show`: the bundle and APK with a version code, and the APKs Play generated
/// from the bundle. Play having none yet is not an error.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the edit, a read or the list of generated APKs, or has no build with that version
/// code.
pub(crate) fn show(context: &mut Context<'_>, args: &BuildArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let code = args.version_code;
    let play = context.play()?;
    let (bundle, apk) = find(read(&play, &app)?, code);
    if bundle.is_none() && apk.is_none() {
        return Err(not_on_play(&app, code));
    }
    let generated = generated(&play, &app, code)?;
    document(context, &app, code, bundle, apk, &generated)
}

/// `droidless builds wait`: polls for the APKs Play generates from a bundle until it has them,
/// then prints what `show` prints.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a duration that is not one, or with
/// `--every` longer than `--timeout`; in the `account` stage when Play has no build with that
/// version code, when Google refuses a poll other than with a 404, a read, or when the timeout
/// passes first.
pub(crate) fn wait(context: &mut Context<'_>, args: &BuildsWaitArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let code = args.version_code;
    let timeout = duration("--timeout", &args.timeout)?;
    let every = duration("--every", &args.every)?;
    if every > timeout {
        return Err(Error::new(
            Stage::Usage,
            format!(
                "--every {} is longer than --timeout {}",
                quoted(&args.every, MAX_SHOWN),
                quoted(&args.timeout, MAX_SHOWN)
            ),
        )
        .with_fix("pass an --every that is not longer than the --timeout"));
    }
    let play = context.play()?;
    let (bundle, apk) = find(read(&play, &app)?, code);
    if bundle.is_none() && apk.is_none() {
        return Err(not_on_play(&app, code));
    }
    let polls = timeout.as_secs() / every.as_secs() + 1;
    context.ui.message(&format!(
        "Waiting for Play to process version code {code}\u{2026}"
    ));
    for poll in 0..polls {
        if poll > 0 {
            play.sleeper().sleep(every);
        }
        let generated = generated(&play, &app, code)?;
        if !generated.is_empty() {
            let (bundle, apk) = find(read(&play, &app)?, code);
            return document(context, &app, code, bundle, apk, &generated);
        }
    }
    Err(Error::new(
        Stage::Account,
        format!(
            "Play has not finished processing version code {code} after {}",
            args.timeout
        ),
    )
    .with_fix("run droidless builds wait again later"))
}

/// How much of a typed path an error shows.
const MAX_PATH_SHOWN: usize = 200;

/// `droidless builds download`: the universal APK Play generated from a bundle, written to a file
/// that does not exist yet. It changes nothing on Play.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, when `--out` exists, or when the APKs are
/// for several signing keys and no `--download-id` is given; in the `account` stage when Google
/// refuses a request or Play has no universal APK yet; in the `config` stage when `--out` cannot
/// be written.
pub(crate) fn download(context: &mut Context<'_>, args: &BuildsDownloadArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let code = args.version_code;
    let out = args.out.display().to_string();
    if fs::exists(&args.out) {
        return Err(Error::new(
            Stage::Usage,
            format!("{} exists", quoted(&out, MAX_PATH_SHOWN)),
        )
        .with_fix("choose another path"));
    }
    let play = context.play()?;
    let download_id = match &args.download_id {
        Some(id) => id.clone(),
        None => universal_apk(&generated(&play, &app, code)?, code)?,
    };
    let call = generatedapks::download(&app, code, &download_id)?;
    context.ui.message(&format!("Downloading to {out}\u{2026}"));
    let bytes = play.download(call, &args.out, &*context.seams.random)?;
    context.ui.result(
        &format!("Downloaded {bytes} bytes to {out}."),
        &json!({
            "packageName": app,
            "versionCode": code,
            "downloadId": download_id,
            "out": out,
            "bytes": bytes,
        }),
    )
}

/// The download ID of the universal APK of the only signing key that has one.
fn universal_apk(generated: &[GeneratedApksPerSigningKey], code: i32) -> Result<String> {
    let mut ids: Vec<&str> = generated
        .iter()
        .filter_map(|key| key.generated_universal_apk.as_ref())
        .filter_map(|apk| apk.download_id.as_deref())
        .collect();
    match (ids.pop(), ids.len()) {
        (None, _) => Err(Error::new(
            Stage::Account,
            format!("version code {code} has no universal APK yet"),
        )
        .with_fix(format!("run droidless builds wait {code}"))),
        (Some(id), 0) => Ok(id.to_owned()),
        (Some(_), others) => Err(Error::new(
            Stage::Usage,
            format!(
                "version code {code} has APKs for {} signing keys",
                others + 1
            ),
        )
        .with_fix(format!(
            "pass --download-id (see droidless builds show {code})"
        ))),
    }
}

/// `droidless builds symbols upload`: a ProGuard or R8 mapping, or native code symbols, for a
/// build, uploaded and committed in one edit. Under `--dry-run` no edit is opened.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, in the `config` stage when the file cannot
/// be read, and in the `account` stage when Google refuses the edit, the upload or the commit.
pub(crate) fn upload_symbols(context: &mut Context<'_>, args: &SymbolsUploadArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let code = args.version_code;
    let file = args.file.display().to_string();
    let bytes = fs::open(&args.file)?.len();
    let wire = if args.kind == "native-code" {
        DeobfuscationFileType::NativeCode
    } else {
        DeobfuscationFileType::Proguard
    };
    let dry_run = args.dry.dry_run;
    let mut committed = false;
    if !dry_run {
        let play = context.play()?;
        let changed = play.change(&app, args.commit.options(), |edit| {
            let call = deobfuscationfiles::upload(edit.package(), edit.id(), code, &wire)?;
            edit.upload(call, &args.file, "application/octet-stream")?;
            Ok(Change::Commit(()))
        })?;
        committed = changed.committed.is_some();
    }
    let human = if committed {
        format!("Uploaded {file} as the {} of {code}.", args.kind)
    } else {
        format!("Would upload {file} as the {} of {code}.", args.kind)
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "versionCode": code,
            "type": args.kind,
            "file": file,
            "bytes": bytes,
            "dryRun": dry_run,
            "committed": committed,
        }),
    )
}

/// `text` as a duration `flag` takes.
fn duration(flag: &str, text: &str) -> Result<std::time::Duration> {
    parse_duration(text).ok_or_else(|| {
        Error::new(
            Stage::Usage,
            format!("{flag} {} is not a duration", quoted(text, MAX_SHOWN)),
        )
        .with_fix("pass seconds, minutes, hours or days, such as 30s, 30m, 8h or 2d")
    })
}

/// The APKs Play generated from the bundle with `code`; none when Play answers 404, as it does
/// while it processes the bundle and for a build that is an APK.
fn generated(play: &Play, app: &str, code: i32) -> Result<Vec<GeneratedApksPerSigningKey>> {
    let call = generatedapks::list(app, code)?;
    let shown = call.request.clone();
    match play.call(call) {
        Ok(found) => Ok(found.generated_apks.unwrap_or_default()),
        Err(error) if refused_status(&error, &shown) == Some(404) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The error for a version code that is neither a bundle nor an APK of `app` on Play.
fn not_on_play(app: &str, code: i32) -> Error {
    Error::new(
        Stage::Account,
        format!("version code {code} is not on Play for {app}"),
    )
    .with_fix("list them with droidless builds list")
}

/// The bundles and APKs of `app`, read in an edit that is then deleted.
fn read(play: &Play, app: &str) -> Result<Builds> {
    let (bundles, apks) = play.read(app, |edit| {
        let bundles = edit.call(bundles::list(edit.package(), edit.id())?)?;
        let apks = edit.call(apks::list(edit.package(), edit.id())?)?;
        Ok((
            bundles.bundles.unwrap_or_default(),
            apks.apks.unwrap_or_default(),
        ))
    })?;
    let (mut bundles, mut apks) = (bundles, apks);
    bundles.sort_by_key(|bundle| std::cmp::Reverse(bundle.version_code));
    apks.sort_by_key(|apk| std::cmp::Reverse(apk.version_code));
    Ok(Builds { bundles, apks })
}

/// The bundle and the APK with `code`.
fn find(builds: Builds, code: i32) -> (Option<Bundle>, Option<Apk>) {
    let bundle = builds
        .bundles
        .into_iter()
        .find(|bundle| bundle.version_code == Some(code));
    let apk = builds
        .apks
        .into_iter()
        .find(|apk| apk.version_code == Some(code));
    (bundle, apk)
}

/// `show`'s document, printed.
fn document(
    context: &mut Context<'_>,
    app: &str,
    code: i32,
    bundle: Option<Bundle>,
    apk: Option<Apk>,
    generated: &[GeneratedApksPerSigningKey],
) -> Result<()> {
    let mut lines = vec![format!("version code {code}")];
    if let Some(bundle) = &bundle {
        lines.push(line(
            "bundle",
            bundle.version_code,
            bundle.sha256.as_deref(),
        ));
    }
    if let Some(apk) = &apk {
        let sha = apk
            .binary
            .as_ref()
            .and_then(|binary| binary.sha256.as_deref());
        lines.push(line("apk", apk.version_code, sha));
    }
    lines.push(format!(
        "generated apks  {} signing key(s)",
        generated.len()
    ));
    let value: Value = json!({
        "packageName": app,
        "versionCode": code,
        "bundle": bundle,
        "apk": apk,
        "generatedApks": generated,
    });
    context.ui.result(&lines.join("\n"), &value)
}

/// `<kind> <code>  sha256 <first characters of the hash>`; `-` for what Google left out.
fn line(kind: &str, code: Option<i32>, sha256: Option<&str>) -> String {
    let code = code.map_or_else(|| "-".to_owned(), |code| code.to_string());
    let sha: String = sha256.map_or_else(
        || "-".to_owned(),
        |sha| sha.chars().take(HASH_SHOWN).collect(),
    );
    format!("{kind} {code}  sha256 {sha}")
}

#[cfg(test)]
#[path = "builds_test.rs"]
mod tests;
