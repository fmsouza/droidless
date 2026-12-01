//! `droidless clean`: the build directory removed, and with `--all` droidless's cache too
//! (D29). It never removes an SDK, a JDK or a secret; the keystore files a killed droidless left
//! are swept (D18).

use std::path::{Path, PathBuf};

use droidless_build::BuildDir;
use droidless_core::{Result, fs};
use droidless_sign::{keystore_dir, sweep_stale};
use serde_json::json;

use crate::cli::CleanArgs;
use crate::context::Context;

/// `droidless clean [--all]`.
///
/// # Errors
///
/// Fails in the `input` stage (exit 23) when `--all` must ask and asking is not allowed; in the
/// `config` stage when `.droidless` or `.droidless/build` is a symlink, before anything is removed,
/// or when something cannot be removed; in the `sign` stage when the keystore
/// directory is not private.
pub(crate) fn clean(context: &mut Context<'_>, args: &CleanArgs) -> Result<()> {
    let build = BuildDir::new(&context.project_dir()).root()?.to_path_buf();
    let cache = context.dirs.cache.clone();
    let mut targets = vec![build];
    if args.all {
        targets.push(cache.clone());
    }
    targets.retain(|target| fs::exists(target));

    if args.dry.dry_run {
        let listed = shown(&targets);
        let human = if listed.is_empty() {
            "Nothing to remove.".to_owned()
        } else {
            format!("Would remove {}.", listed.join(" and "))
        };
        return context.ui.result(
            &human,
            &json!({
                "removed": Vec::<String>::new(),
                "wouldRemove": listed,
                "staleKeystores": 0,
                "all": args.all,
                "dryRun": true,
            }),
        );
    }

    // The question comes before anything is removed: a refusal or a no leaves everything.
    if args.all && targets.contains(&cache) {
        let question = format!(
            "Remove droidless's cache ({}) at {}?",
            size_of(&cache),
            cache.display()
        );
        if !context.confirm(&question)? {
            return context.ui.result(
                "Removed nothing.",
                &json!({
                    "removed": Vec::<String>::new(),
                    "wouldRemove": Vec::<String>::new(),
                    "staleKeystores": 0,
                    "all": args.all,
                    "dryRun": false,
                }),
            );
        }
    }
    let mut removed = Vec::new();
    for target in &targets {
        if fs::remove_tree(target)? {
            removed.push(target.clone());
        }
    }
    let stale = sweep_stale(&keystore_dir(&context.dirs)?)?;
    let listed = shown(&removed);
    let human = if listed.is_empty() && stale == 0 {
        "Nothing to remove.".to_owned()
    } else if listed.is_empty() {
        format!("Removed {stale} stale keystore file(s).")
    } else {
        format!("Removed {}.", listed.join(" and "))
    };
    context.ui.result(
        &human,
        &json!({
            "removed": listed,
            "wouldRemove": Vec::<String>::new(),
            "staleKeystores": stale,
            "all": args.all,
            "dryRun": false,
        }),
    )
}

fn shown(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect()
}

/// The total size of the files under `dir`, in a human unit; `an unknown size` when they cannot
/// all be measured.
fn size_of(dir: &Path) -> String {
    let total = fs::walk(dir).and_then(|files| {
        files.iter().try_fold(0u64, |sum, file| {
            let len = fs::open(&dir.join(file))?.len();
            Ok(sum.saturating_add(len))
        })
    });
    total.map_or_else(|_| "an unknown size".to_owned(), human_size)
}

/// `bytes` as `512 B`, `2.0 KiB`, `1.5 MiB`, up to GiB, one decimal.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["KiB", "MiB", "GiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut unit = 0;
    let mut scale = 1024u128;
    while unit + 1 < UNITS.len() && u128::from(bytes) >= scale * 1024 {
        scale *= 1024;
        unit += 1;
    }
    let tenths = u128::from(bytes) * 10 / scale;
    format!(
        "{}.{} {}",
        tenths / 10,
        tenths % 10,
        UNITS.get(unit).copied().unwrap_or("GiB")
    )
}

#[cfg(test)]
#[path = "clean_test.rs"]
mod tests;
