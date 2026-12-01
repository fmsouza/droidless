//! A track's releases: which one a command acts on, and the change it makes.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::ReleaseStatus;
use droidless_play::Edit;
use droidless_play::generated::edits::tracks;
use droidless_play::types::{LocalizedText, Track, TrackRelease, TrackReleaseStatus};

/// How much of a track name or of Play's version codes an error shows.
const MAX_SHOWN: usize = 40;

/// A change of a release's rollout (D13).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rollout {
    /// Roll out to this fraction of users: `0 < f < 1`.
    Set(f64),
    /// Stop updates reaching users; the fraction is kept.
    Halt,
    /// Start again at the kept fraction.
    Resume,
    /// Roll out to everyone.
    Complete,
}

/// The status and fraction a new release is written with (D14).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub status: ReleaseStatus,
    pub user_fraction: Option<f64>,
}

impl Wanted {
    /// A status with the fraction that goes with it: `0 < f < 1`, and only with `inProgress` or
    /// `halted`; `inProgress` needs one.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when the fraction does not fit the status.
    pub fn new(status: ReleaseStatus, user_fraction: Option<f64>) -> Result<Self> {
        let counts = matches!(status, ReleaseStatus::InProgress | ReleaseStatus::Halted);
        match user_fraction {
            Some(fraction) => {
                check_fraction(fraction)?;
                if !counts {
                    return Err(Error::new(
                        Stage::Usage,
                        format!(
                            "a fraction of {fraction} comes with the status {}",
                            status_word(status)
                        ),
                    )
                    .with_fix("give a fraction only with --status inProgress or halted"));
                }
            }
            None if status == ReleaseStatus::InProgress => {
                return Err(Error::new(
                    Stage::Usage,
                    "the status inProgress needs a fraction of users",
                )
                .with_fix("pass --fraction, such as 0.1"));
            }
            None => {}
        }
        Ok(Self {
            status,
            user_fraction,
        })
    }
}

/// `0 < fraction < 1`, as Google takes it.
fn check_fraction(fraction: f64) -> Result<()> {
    if fraction.is_finite() && fraction > 0.0 && fraction < 1.0 {
        return Ok(());
    }
    Err(Error::new(
        Stage::Usage,
        format!("the fraction {fraction} is not above 0 and below 1"),
    )
    .with_fix("pass a fraction such as 0.1"))
}

/// A status in the words of `--status` and Google.
const fn status_word(status: ReleaseStatus) -> &'static str {
    match status {
        ReleaseStatus::Draft => "draft",
        ReleaseStatus::InProgress => "inProgress",
        ReleaseStatus::Halted => "halted",
        ReleaseStatus::Completed => "completed",
    }
}

/// The wire status of a status, one to one.
fn wire_status(status: ReleaseStatus) -> TrackReleaseStatus {
    match status {
        ReleaseStatus::Draft => TrackReleaseStatus::Draft,
        ReleaseStatus::InProgress => TrackReleaseStatus::InProgress,
        ReleaseStatus::Halted => TrackReleaseStatus::Halted,
        ReleaseStatus::Completed => TrackReleaseStatus::Completed,
    }
}

/// The status a `--status` word names (D14).
///
/// # Errors
///
/// Fails in the `usage` stage for another word.
pub fn parse_status(text: &str) -> Result<ReleaseStatus> {
    [
        ReleaseStatus::Draft,
        ReleaseStatus::InProgress,
        ReleaseStatus::Halted,
        ReleaseStatus::Completed,
    ]
    .into_iter()
    .find(|status| status_word(*status) == text)
    .ok_or_else(|| {
        Error::new(
            Stage::Usage,
            "--status takes draft, inProgress, halted or completed",
        )
        .with_fix("pass one of them")
    })
}

/// Whether `track` is the production track of the default form factor or of another (D11).
#[must_use]
pub fn is_production(track: &str) -> bool {
    track == PRODUCTION
        || track
            .split_once(':')
            .is_some_and(|(_, name)| name == PRODUCTION)
}

const PRODUCTION: &str = "production";

/// Refuses `track` when it is a production track: only `release submit` writes there (D11).
///
/// # Errors
///
/// Fails in the `usage` stage when `track` is a production track; `command` is the command that
/// was asked to write to it.
pub fn refuse_production(track: &str, command: &str) -> Result<()> {
    if !is_production(track) {
        return Ok(());
    }
    let track = quoted(track, MAX_SHOWN);
    Err(Error::new(
        Stage::Usage,
        "a production release goes through the pre-flight",
    )
    .with_fix(format!(
        "run droidless release submit --track {track}, not droidless {command}"
    )))
}

/// What a track's name prefix says about the devices it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFactor {
    /// No prefix.
    Phone,
    Wear,
    Automotive,
    Tv,
    /// `android_xr:`.
    Xr,
}

/// The form factor of a track name: its prefix, or phone without one.
///
/// # Errors
///
/// Fails in the `usage` stage when the prefix is not a form factor.
pub fn form_factor(track: &str) -> Result<FormFactor> {
    let Some((prefix, _)) = track.split_once(':') else {
        return Ok(FormFactor::Phone);
    };
    match prefix {
        "wear" => Ok(FormFactor::Wear),
        "automotive" => Ok(FormFactor::Automotive),
        "tv" => Ok(FormFactor::Tv),
        "android_xr" => Ok(FormFactor::Xr),
        _ => Err(Error::new(
            Stage::Usage,
            format!(
                "the track name starts with \"{}\", which is not a form factor prefix",
                quoted(prefix, MAX_SHOWN)
            ),
        )
        .with_fix("use the prefix wear:, automotive:, tv: or android_xr:, or no prefix")),
    }
}

/// The release of `track` a command acts on (D12): the one holding `version_code`, else the only
/// one `can` accepts. `purpose` finishes "has no release that …" and "holds 2 releases that …".
///
/// # Errors
///
/// Fails in the `usage` stage when none or several qualify.
pub fn choose_release(
    track: &Track,
    version_code: Option<u32>,
    can: &dyn Fn(&TrackRelease) -> bool,
    purpose: &str,
) -> Result<TrackRelease> {
    let name = quoted(track.track.as_deref().unwrap_or("the track"), MAX_SHOWN);
    let releases = track.releases.as_deref().unwrap_or_default();
    let status = format!("run droidless release status --track {name}");
    if let Some(code) = version_code {
        let text = code.to_string();
        let mut held = releases.iter().filter(|release| {
            release
                .version_codes
                .as_deref()
                .is_some_and(|codes| codes.contains(&text))
        });
        return match (held.next(), held.next()) {
            (Some(only), None) => Ok(only.clone()),
            (None, _) => Err(Error::new(
                Stage::Usage,
                format!("{name} has no release holding version code {code}"),
            )
            .with_fix(status)),
            _ => Err(Error::new(
                Stage::Usage,
                format!("{name} holds several releases holding version code {code}"),
            )
            .with_fix(status)),
        };
    }
    let found: Vec<&TrackRelease> = releases.iter().filter(|release| can(release)).collect();
    match found.as_slice() {
        [only] => Ok((*only).clone()),
        [] => Err(Error::new(
            Stage::Usage,
            format!("{name} has no release that {purpose}"),
        )
        .with_fix(format!("pass --version-code, or {status}"))),
        many => Err(Error::new(
            Stage::Usage,
            format!("{name} holds {} releases that {purpose}", many.len()),
        )
        .with_fix("pass --version-code")),
    }
}

/// The release after `change` (D13): `release` with only the changed fields replaced, so what
/// Google added stays; `None` when it is already so.
///
/// # Errors
///
/// Fails in the `usage` stage for a fraction out of range, for a release whose status D12 does
/// not list for the change (a draft is not rolled out, a completed one is not set), and for a
/// resume of a release that keeps no fraction. `track` names the release in the errors.
pub fn rolled_out(
    release: &TrackRelease,
    change: Rollout,
    track: &str,
) -> Result<Option<TrackRelease>> {
    let status = release.status.as_ref();
    let codes = quoted(
        &release
            .version_codes
            .as_deref()
            .unwrap_or_default()
            .join(","),
        MAX_SHOWN,
    );
    let track = quoted(track, MAX_SHOWN);
    refuse_unlisted(release, change, &codes, &track)?;
    let mut next = release.clone();
    match change {
        Rollout::Set(fraction) => {
            check_fraction(fraction)?;
            if status == Some(&TrackReleaseStatus::InProgress)
                && release.user_fraction == Some(fraction)
            {
                return Ok(None);
            }
            next.status = Some(TrackReleaseStatus::InProgress);
            next.user_fraction = Some(fraction);
        }
        Rollout::Halt => {
            if status == Some(&TrackReleaseStatus::Halted) {
                return Ok(None);
            }
            next.status = Some(TrackReleaseStatus::Halted);
        }
        Rollout::Resume => {
            if status == Some(&TrackReleaseStatus::InProgress) {
                return Ok(None);
            }
            if release.user_fraction.is_none() {
                return Err(Error::new(
                    Stage::Usage,
                    format!("{codes} on {track} has no fraction to resume to"),
                )
                .with_fix(format!(
                    "run droidless release rollout complete --track {track}"
                )));
            }
            next.status = Some(TrackReleaseStatus::InProgress);
        }
        Rollout::Complete => {
            if status == Some(&TrackReleaseStatus::Completed) && release.user_fraction.is_none() {
                return Ok(None);
            }
            next.status = Some(TrackReleaseStatus::Completed);
            next.user_fraction = None;
        }
    }
    Ok(Some(next))
}

/// Refuses a release whose status the change does not act on (D12); a release already in the
/// state the change leads to is left to the caller's "already so".
fn refuse_unlisted(
    release: &TrackRelease,
    change: Rollout,
    codes: &str,
    track: &str,
) -> Result<()> {
    use TrackReleaseStatus::{Completed, Halted, InProgress};
    let (verb, listed, already, words) = match change {
        Rollout::Set(_) => (
            "set",
            [InProgress, Halted],
            InProgress,
            "inProgress or halted",
        ),
        Rollout::Resume => (
            "resume",
            [InProgress, Halted],
            InProgress,
            "inProgress or halted",
        ),
        Rollout::Halt => (
            "halt",
            [InProgress, Completed],
            Halted,
            "inProgress or completed",
        ),
        Rollout::Complete => (
            "complete",
            [InProgress, Halted],
            Completed,
            "inProgress or halted",
        ),
    };
    let Some(status) = release.status.as_ref() else {
        return Err(unlisted(codes, track, "without a status", verb, words));
    };
    if listed.contains(status) || *status == already {
        return Ok(());
    }
    Err(unlisted(
        codes,
        track,
        &format!("is {}", quoted(status.as_str(), MAX_SHOWN)),
        verb,
        words,
    ))
}

fn unlisted(codes: &str, track: &str, state: &str, verb: &str, words: &str) -> Error {
    Error::new(
        Stage::Usage,
        format!(
            "{codes} on {track} {state}, and rollout {verb} changes only a release that is {words}"
        ),
    )
    .with_fix(format!("run droidless release status --track {track}"))
}

/// A release of `codes` with the status and fraction of `wanted`; the name and the notes only
/// when there are any.
#[must_use]
pub fn new_release(
    codes: &[u32],
    wanted: &Wanted,
    name: Option<&str>,
    notes: Vec<LocalizedText>,
) -> TrackRelease {
    TrackRelease {
        name: name.map(str::to_owned),
        release_notes: (!notes.is_empty()).then_some(notes),
        status: Some(wire_status(wanted.status)),
        user_fraction: wanted.user_fraction,
        version_codes: Some(codes.iter().map(u32::to_string).collect()),
        ..TrackRelease::default()
    }
}

/// Writes `release` to `track` as the only release of the update (D10) and returns the track as
/// Google answers.
///
/// # Errors
///
/// Fails in the `usage` stage, before anything is sent, for a release without version codes, and
/// in the `account` stage when Google refuses.
pub fn write_release(edit: &Edit<'_>, track: &str, release: TrackRelease) -> Result<Track> {
    if release
        .version_codes
        .as_deref()
        .is_none_or(<[String]>::is_empty)
    {
        let name = quoted(track, MAX_SHOWN);
        return Err(Error::new(
            Stage::Usage,
            format!("the release for {name} holds no version codes"),
        )
        .with_fix(format!("run droidless release status --track {name}")));
    }
    let body = Track {
        releases: Some(vec![release]),
        track: Some(track.to_owned()),
        ..Track::default()
    };
    edit.call(tracks::update(edit.package(), edit.id(), track, &body)?)
}

#[cfg(test)]
#[path = "release_test.rs"]
mod tests;
