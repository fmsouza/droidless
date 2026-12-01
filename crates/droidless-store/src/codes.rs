//! The version codes Play holds, and the next one.

use std::collections::BTreeSet;

use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::{BuildNumber, MAX_VERSION_CODE};
use droidless_play::Edit;
use droidless_play::generated::edits::{apks, bundles, tracks};

/// The most droidless shows of a version code Play listed.
const MAX_SHOWN: usize = 40;

/// Every version code Play holds for the app: bundles, APKs, and every track's releases.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a read or lists a version code that is not a
/// number.
pub fn codes_on_play(edit: &Edit<'_>) -> Result<BTreeSet<u32>> {
    let (package, id) = (edit.package(), edit.id());
    let mut codes = BTreeSet::new();
    for bundle in edit
        .call(bundles::list(package, id)?)?
        .bundles
        .unwrap_or_default()
    {
        codes.extend(bundle.version_code.map(listed).transpose()?);
    }
    for apk in edit
        .call(apks::list(package, id)?)?
        .apks
        .unwrap_or_default()
    {
        codes.extend(apk.version_code.map(listed).transpose()?);
    }
    for track in edit
        .call(tracks::list(package, id)?)?
        .tracks
        .unwrap_or_default()
    {
        for release in track.releases.unwrap_or_default() {
            for text in release.version_codes.unwrap_or_default() {
                codes.insert(text.parse::<u32>().map_err(|_| unreadable(&text))?);
            }
        }
    }
    Ok(codes)
}

fn listed(code: i32) -> Result<u32> {
    u32::try_from(code).map_err(|_| unreadable(&code.to_string()))
}

fn unreadable(text: &str) -> Error {
    Error::new(
        Stage::Account,
        format!(
            "Play listed version code {}, which droidless cannot read",
            quoted(text, MAX_SHOWN)
        ),
    )
    .with_fix("run droidless live-check, and report it")
}

/// The version code a build gets (D16); `today` is the UTC date as (year, month, day).
///
/// `next` is Play's highest plus one (1 when Play holds none); `dated` is `YYMMDDNN`, the next
/// after the highest of today's; an integer must be above Play's highest.
///
/// # Errors
///
/// Fails in the `check` stage when the code asked for is not above Play's highest, when a day
/// holds 100 dated builds, or when the code would pass `MAX_VERSION_CODE`.
pub fn next_code(
    build: &BuildNumber,
    on_play: &BTreeSet<u32>,
    today: (u32, u32, u32),
) -> Result<u32> {
    let highest = on_play.last().copied();
    let code = match build {
        BuildNumber::Next => highest.map_or(Some(1), |code| code.checked_add(1)),
        BuildNumber::Code(code) => {
            if let Some(held) = highest.filter(|held| code <= held) {
                return Err(Error::new(
                    Stage::Check,
                    format!("build: {code} is not above {held}, the highest version code on Play"),
                )
                .with_fix("use a higher number, or build: next"));
            }
            Some(*code)
        }
        BuildNumber::Dated => Some(dated(on_play, today, highest)?),
    };
    code.filter(|code| *code <= MAX_VERSION_CODE)
        .ok_or_else(|| {
            Error::new(
                Stage::Check,
                format!("Play holds version code {MAX_VERSION_CODE}, the most it allows"),
            )
            .with_fix("build with a version code Play does not hold")
        })
}

/// `YYMMDDNN` for the next build of `today`.
fn dated(on_play: &BTreeSet<u32>, today: (u32, u32, u32), highest: Option<u32>) -> Result<u32> {
    let (year, month, day) = today;
    let first = (year % 100) * 1_000_000 + month * 10_000 + day * 100;
    let code = on_play
        .range(first + 1..=first + 99)
        .next_back()
        .map_or(first + 1, |last| last + 1);
    if code > first + 99 {
        return Err(Error::new(
            Stage::Check,
            format!(
                "Play holds the last dated version code of {year}-{month:02}-{day:02}, {}",
                first + 99
            ),
        )
        .with_fix("use build: next"));
    }
    if let Some(held) = highest.filter(|held| code <= *held) {
        return Err(Error::new(
            Stage::Check,
            format!("the dated version code {code} is not above {held}, which Play holds"),
        )
        .with_fix("use build: next"));
    }
    Ok(code)
}

#[cfg(test)]
#[path = "codes_test.rs"]
mod tests;
