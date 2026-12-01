//! `droidless next-build`: the version code to build the next bundle with.

use droidless_core::{Result, rfc3339};
use droidless_manifest::BuildNumber;
use droidless_store::{codes_on_play, next_code};
use serde_json::json;

use crate::context::Context;

/// `droidless next-build`: reads the version codes Play holds in an edit that is then deleted,
/// and applies `droidless.yml`'s `build` (`next` when absent) to them (D16). The human result is
/// the code alone on one line, for scripts.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, in the `account` stage when Google
/// refuses the edit or a read, and in the `check` stage when `build` gives no code above Play's
/// highest.
pub(crate) fn next_build(context: &mut Context<'_>) -> Result<()> {
    context.require_no_overlay()?;
    let app = context.require_app()?.to_owned();
    let build = context
        .project_file()?
        .and_then(|file| file.build)
        .unwrap_or(BuildNumber::Next);
    let today = today(&rfc3339(context.seams.clock.now()));
    let on_play = context.play()?.read(&app, codes_on_play)?;
    let code = next_code(&build, &on_play, today)?;
    let scheme = match build {
        BuildNumber::Next => "next",
        BuildNumber::Dated => "dated",
        BuildNumber::Code(_) => "fixed",
    };
    context.ui.result(
        &code.to_string(),
        &json!({
            "packageName": app,
            "versionCode": code,
            "highestOnPlay": on_play.last(),
            "scheme": scheme,
        }),
    )
}

/// The (year, month, day) of an RFC 3339 time: its first ten characters.
pub(super) fn today(stamp: &str) -> (u32, u32, u32) {
    let part = |range: std::ops::Range<usize>| {
        stamp
            .get(range)
            .and_then(|text| text.parse().ok())
            .unwrap_or(0)
    };
    (part(0..4), part(5..7), part(8..10))
}

#[cfg(test)]
#[path = "next_build_test.rs"]
mod tests;
