//! `release submit`: the pre-flight, then the only way to the production track (D11, D22).

use std::collections::BTreeSet;
use std::time::SystemTime;

use droidless_artifact::BundleInfo;
use droidless_core::{Error, Result, Stage, play_floors, quoted};
use droidless_manifest::{Parts, PlayDir, ProjectFile, validate};
use droidless_play::generated::applications::tracks::releases;
use droidless_play::generated::edits::tracks;
use droidless_play::types::{ReleaseSummary, TrackRelease};
use droidless_play::{Change, CommitOptions, Edit, IfInReview, Play, is_in_review_refusal};
use serde::Serialize;

use crate::build::{PlanOptions, plan};
use crate::codes::codes_on_play;
use crate::notes::release_notes;
use crate::preflight::{Check, Inputs, checks, failed};
use crate::release::{Wanted, is_production, new_release, write_release};
use crate::remote::read_remote;
use crate::upload::{OnPlay, SentBundle, bundle_on_play, send_bundle};
use crate::web::{ConsolePage, WebStep, console_url};

/// How much of a track name an error shows.
const MAX_SHOWN: usize = 40;
const IN_REVIEW: &str = "RELEASE_LIFECYCLE_STATE_IN_REVIEW";
const DRAFT: &str = "RELEASE_LIFECYCLE_STATE_DRAFT";
const NOT_APPROVED: &str = "RELEASE_LIFECYCLE_STATE_NOT_APPROVED";
const NOT_SENT: &str = "RELEASE_LIFECYCLE_STATE_NOT_SENT_FOR_REVIEW";

/// How a submit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// The release went to review.
    Submitted,
    /// Nothing was sent: a dry run, or the user declined (`declined`).
    DryRun,
    /// A check failed.
    PreflightFailed,
    /// A release of the track is in review, and the commit was not asked to cancel it.
    AlreadyInReview,
}

/// What to submit, and how.
#[derive(Debug)]
pub struct SubmitOptions<'a> {
    pub track: &'a str,
    /// The file to send; `None` when the bundle is on Play already.
    pub bundle: Option<&'a BundleInfo>,
    pub version_code: u32,
    pub wanted: Wanted,
    pub name: Option<&'a str>,
    pub commit: CommitOptions,
    pub dry_run: bool,
    pub developer: Option<&'a str>,
    pub now: SystemTime,
    pub workers: usize,
    /// A warning of a bundle check fails the pre-flight (`checks.strict`).
    pub strict: bool,
}

/// What a submit found and did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submitted {
    pub outcome: Outcome,
    pub checks: Vec<Check>,
    /// What was sent: `"bundle"` and `"release"`.
    pub sent: Vec<String>,
    pub bundle: Option<SentBundle>,
    pub committed: bool,
    /// The user refused the question; nothing was sent.
    pub declined: bool,
}

impl Submitted {
    fn without_sending(outcome: Outcome, checks: Vec<Check>, declined: bool) -> Self {
        Self {
            outcome,
            checks,
            sent: Vec::new(),
            bundle: None,
            committed: false,
            declined,
        }
    }
}

/// Runs the pre-flight on `package`'s `options.track` and, when no check fails and `approve`
/// agrees, sends the bundle (when given), writes the release and commits, which sends it to
/// review. Nothing is read when a release is in review and the commit would not cancel it.
///
/// `local` is `play/`, read once by the caller; without it the checks of `play/` are not checked.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a request or the version code is not on Play
/// and no bundle is given; in the `check` stage as `send_bundle` does; in the `listing` stage for
/// release notes `store validate` refuses; in the `web` stage when the release is on the track
/// but not sent for review, which only the Play Console does; and in the `release` stage (22)
/// when Google refuses the commit because changes are in review. `approve`'s error is returned.
pub fn submit(
    play: &Play,
    package: &str,
    local: Option<&PlayDir>,
    project: Option<&ProjectFile>,
    options: &SubmitOptions<'_>,
    approve: &mut dyn FnMut(&[Check]) -> Result<bool>,
) -> Result<Submitted> {
    let parent = format!("applications/{package}/tracks/{}", options.track);
    let summaries = play
        .call(releases::list(&parent)?)?
        .releases
        .unwrap_or_default();
    let cancels = options.commit.if_in_review == IfInReview::Cancel;
    if !cancels && summaries.iter().any(|summary| state_is(summary, IN_REVIEW)) {
        return Ok(Submitted::without_sending(
            Outcome::AlreadyInReview,
            Vec::new(),
            false,
        ));
    }
    let changed = play
        .change(package, options.commit, |edit| {
            in_edit(edit, local, project, options, &summaries, approve)
        })
        .map_err(|error| {
            if is_in_review_refusal(&error) {
                error.restaged(Stage::Account, Stage::InReview)
            } else {
                error
            }
        })?;
    let mut submitted = changed.value;
    submitted.committed = changed.committed.is_some();
    Ok(submitted)
}

fn state_is(summary: &ReleaseSummary, state: &str) -> bool {
    summary
        .release_lifecycle_state
        .as_ref()
        .is_some_and(|found| found.as_str() == state)
}

/// The version codes of `release`; one Google lists that is not a number is left out.
fn codes_of(release: &TrackRelease) -> BTreeSet<u32> {
    release
        .version_codes
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter_map(|code| code.parse().ok())
        .collect()
}

fn in_edit(
    edit: &Edit<'_>,
    local: Option<&PlayDir>,
    project: Option<&ProjectFile>,
    options: &SubmitOptions<'_>,
    summaries: &[ReleaseSummary],
    approve: &mut dyn FnMut(&[Check]) -> Result<bool>,
) -> Result<Change<Submitted>> {
    let package = edit.package();
    let code = options.version_code;
    // The checks' own findings are `store validate`'s, not Google's `edits.validate` (N12).
    let findings = local.map(|dir| validate(dir, project, &Parts::listing()));
    let parts = Parts::only(&["text", "media", "details"].map(String::from))?;
    let languages: BTreeSet<String> = local
        .map(|dir| dir.listings.keys().cloned().collect())
        .unwrap_or_default();
    let remote = read_remote(edit, &parts, Some(&languages), options.workers)?;
    let store_plan = local
        .map(|dir| {
            plan(
                package,
                dir,
                &remote,
                &PlanOptions {
                    parts: parts.clone(),
                    prune: false,
                },
            )
        })
        .transpose()?;
    let on_play = codes_on_play(edit)?;
    let on_track = edit.call(tracks::get(package, edit.id(), options.track)?)?;
    let held = on_track.releases.unwrap_or_default();
    // A release of this code that still waits (a Console draft, or not yet sent for review)
    // does not count against its own code, so a half-done run resumes; one that is published, in
    // review or approved does, and fails the version-code check.
    let waiting = waits_for_review(summaries, code);
    let production_codes: BTreeSet<u32> = held
        .iter()
        .flat_map(codes_of)
        .filter(|held| !(*held == code && waiting))
        .collect();
    let bundle_state = options
        .bundle
        .map(|bundle| bundle_on_play(edit, bundle))
        .transpose()?;
    if options.bundle.is_none() && !on_play.contains(&code) {
        return Err(Error::new(
            Stage::Account,
            format!("version code {code} is not on Play for {package}"),
        )
        .with_fix("pass --bundle <file> to send it"));
    }
    let floors = play_floors()?;
    let found = checks(&Inputs {
        package,
        developer: options.developer,
        track: options.track,
        findings: findings.as_deref(),
        store_plan: store_plan.as_ref(),
        remote: Some(&remote),
        default_language: remote.details.default_language.as_deref(),
        local,
        bundle: options.bundle,
        version_code: code,
        bundle_on_play: bundle_state == Some(OnPlay::Held),
        bundle_taken: bundle_state == Some(OnPlay::Taken),
        codes_on_play: &on_play,
        production_codes: &production_codes,
        floors: &floors,
        now: options.now,
        strict: options.strict,
    });
    if failed(&found) {
        return Ok(Change::Discard(Submitted::without_sending(
            Outcome::PreflightFailed,
            found,
            false,
        )));
    }
    if options.dry_run {
        return Ok(Change::Discard(Submitted::without_sending(
            Outcome::DryRun,
            found,
            false,
        )));
    }
    let on_the_track = held
        .iter()
        .any(|release| codes_of(release) == BTreeSet::from([code]));
    // A Console draft or a rejected release is written again with the wanted status.
    let release_is_there = on_the_track && !is_rewritten(summaries, code);
    let uploads = bundle_state == Some(OnPlay::Missing);
    if !uploads && on_the_track && has_state(summaries, code, NOT_SENT) {
        return Err(waits(options, package));
    }
    if !approve(&found)? {
        return Ok(Change::Discard(Submitted::without_sending(
            Outcome::DryRun,
            found,
            true,
        )));
    }
    let mut sent = Vec::new();
    let mut sent_bundle = None;
    if let Some(bundle) = options.bundle {
        let done = send_bundle(edit, bundle)?;
        if !done.reused {
            sent.push(String::from("bundle"));
        }
        sent_bundle = Some(done);
    }
    if !release_is_there {
        let notes = match local {
            Some(dir) => release_notes(dir)?,
            None => Vec::new(),
        };
        let release = new_release(&[code], &options.wanted, options.name, notes);
        write_release(edit, options.track, release)?;
        sent.push(String::from("release"));
    }
    Ok(Change::Commit(Submitted {
        outcome: Outcome::Submitted,
        checks: found,
        sent,
        bundle: sent_bundle,
        committed: false,
        declined: false,
    }))
}

/// Whether a release holding `code` is in `state`.
fn has_state(summaries: &[ReleaseSummary], code: u32, state: &str) -> bool {
    summaries.iter().any(|summary| {
        state_is(summary, state)
            && summary
                .active_artifacts
                .as_deref()
                .unwrap_or_default()
                .iter()
                .any(|artifact| {
                    artifact
                        .version_code
                        .and_then(|held| u32::try_from(held).ok())
                        == Some(code)
                })
    })
}

/// Refuses `release` on the production track `track` when Google has not been through it: its
/// lifecycle state is "not sent for review" or "not approved" (D11). Anything but a production
/// track is left alone, and `releases.list` is not read for it. Only `release submit` sends such a
/// release to review, after the pre-flight.
///
/// # Errors
///
/// Fails in the `usage` stage when a code of `release` is in one of those states, and in the
/// `account` stage when Google refuses the list.
pub fn refuse_unreviewed_release(
    edit: &Edit<'_>,
    track: &str,
    release: &TrackRelease,
) -> Result<()> {
    if !is_production(track) {
        return Ok(());
    }
    let parent = format!("applications/{}/tracks/{track}", edit.package());
    let summaries = edit
        .call(releases::list(&parent)?)?
        .releases
        .unwrap_or_default();
    let Some(code) = codes_of(release).into_iter().find(|code| {
        has_state(&summaries, *code, NOT_SENT) || has_state(&summaries, *code, NOT_APPROVED)
    }) else {
        return Ok(());
    };
    let shown = quoted(track, MAX_SHOWN);
    let codes = quoted(
        &release
            .version_codes
            .as_deref()
            .unwrap_or_default()
            .join(", "),
        MAX_SHOWN,
    );
    Err(Error::new(
        Stage::Usage,
        format!("{codes} on {shown} has not been through Google's review"),
    )
    .with_fix(format!(
        "send it with droidless release submit --track {shown} --version-code {code}"
    )))
}

/// Whether the release holding `code` is a draft, was never sent for review, or was rejected:
/// the code may be submitted again.
fn waits_for_review(summaries: &[ReleaseSummary], code: u32) -> bool {
    [DRAFT, NOT_SENT, NOT_APPROVED]
        .into_iter()
        .any(|state| has_state(summaries, code, state))
}

/// Whether the release holding `code` is one `submit` writes again: a draft or a rejected one.
fn is_rewritten(summaries: &[ReleaseSummary], code: u32) -> bool {
    has_state(summaries, code, DRAFT) || has_state(summaries, code, NOT_APPROVED)
}

/// The error of a release that waits for the Console's "send for review", with its checklist
/// (M6's `release review send` will do it).
fn waits(options: &SubmitOptions<'_>, package: &str) -> Error {
    let step = WebStep {
        title: String::from("Send the changes for review"),
        steps: vec![
            String::from("Open Play Console › Publishing overview"),
            String::from("Choose \"Send changes for review\""),
        ],
        console: console_url(options.developer, ConsolePage::AppList),
        verify: Some(String::from(
            "droidless release status shows the release in review",
        )),
    };
    Error::new(
        Stage::WebSession,
        format!(
            "version {} of {package} waits on {} to be sent for review",
            options.version_code,
            quoted(options.track, MAX_SHOWN)
        ),
    )
    .with_fix(format!(
        "{}: {}; start at {}",
        step.title,
        step.steps.join("; "),
        step.console
    ))
}

#[cfg(test)]
#[path = "submit_test.rs"]
mod tests;
