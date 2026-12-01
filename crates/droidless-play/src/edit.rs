//! The edit lifecycle: every change to an app goes through an edit that droidless opens, works
//! in, then commits or deletes. The work runs in a closure, so the edit is closed on every path
//! with an error that can be reported, never from a `Drop`.

use std::path::Path;

use droidless_core::{Error, Result, Stage};
use droidless_http::{Protocol, shown_path};
use serde::de::DeserializeOwned;

use crate::call::Call;
use crate::client::{Play, named};
use crate::generated::edits::{self, ChangesInReviewBehavior, CommitParams};
use crate::types::AppEdit;

/// What a commit does when changes of the app are in review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IfInReview {
    /// Refuse to commit (`ERROR_IF_IN_REVIEW`).
    #[default]
    Error,
    /// Cancel that review and send everything for review (`CANCEL_IN_REVIEW_AND_SUBMIT`).
    Cancel,
}

/// How a change is committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommitOptions {
    /// Keep the changes from review until they are sent from Play Console.
    pub hold_review: bool,
    pub if_in_review: IfInReview,
}

/// An open edit of one app.
#[derive(Debug)]
pub struct Edit<'a> {
    play: &'a Play,
    package: &'a str,
    id: String,
}

impl Edit<'_> {
    /// The edit's ID, as Google gave it.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The package of the app the edit changes.
    #[must_use]
    pub fn package(&self) -> &str {
        self.package
    }

    /// Sends `call`, which works in this edit, and reads its answer as `R`.
    ///
    /// # Errors
    ///
    /// As [`Play::call`].
    pub fn call<R: DeserializeOwned>(&self, call: Call<R>) -> Result<R> {
        self.play.call(call)
    }

    /// Sends `call`, which works in this edit, and returns its answer as Google sent it.
    ///
    /// # Errors
    ///
    /// As [`Play::call_value`].
    pub fn call_value<R>(&self, call: Call<R>) -> Result<serde_json::Value> {
        self.play.call_value(call)
    }

    /// Uploads `file` as `content_type` to the upload `call`, in one request or a resumable
    /// session by its size.
    ///
    /// # Errors
    ///
    /// As [`Play::upload`].
    pub fn upload<R: DeserializeOwned>(
        &self,
        call: Call<R>,
        file: &Path,
        content_type: &str,
    ) -> Result<R> {
        self.play.upload(call, file, content_type, Protocol::Auto)
    }

    /// Asks Google whether the edit could be committed as it stands.
    ///
    /// # Errors
    ///
    /// As [`Play::call`]: Google's refusal names what it would not commit.
    pub fn validate(&self) -> Result<AppEdit> {
        self.play.call(edits::validate(self.package, &self.id)?)
    }
}

/// What the work in an edit asks for.
#[derive(Debug)]
pub enum Change<T> {
    /// Commit the edit.
    Commit(T),
    /// Delete the edit: there is nothing to send, or it is a dry run.
    Discard(T),
}

/// What a change returned, and the edit Google committed (none when it was discarded).
#[derive(Debug)]
pub struct Changed<T> {
    pub value: T,
    pub committed: Option<AppEdit>,
}

impl Play {
    /// Opens an edit of `package`, runs `work` in it, and deletes it whatever `work` returns.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when the edit cannot be opened, and with `work`'s error.
    pub fn read<T>(&self, package: &str, work: impl FnOnce(&Edit<'_>) -> Result<T>) -> Result<T> {
        let edit = self.open(package)?;
        let result = work(&edit);
        self.close(&edit);
        result
    }

    /// Opens an edit of `package` and runs `work` in it, then commits it with `options` when
    /// `work` returns [`Change::Commit`], and deletes it when `work` returns [`Change::Discard`]
    /// or anything fails. After a failure the edit is read back: when Google answers that it no
    /// longer has it, another change closed it, and the error says so. A commit that got no
    /// answer droidless could read, or a failure on Google's side (5xx), is not read back, as
    /// Google may have committed it; nor is a refusal whose reason droidless names in its fix.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when the edit cannot be opened or committed, was closed by
    /// another change, or the commit's outcome is unknown; otherwise with `work`'s error.
    pub fn change<T>(
        &self,
        package: &str,
        options: CommitOptions,
        work: impl FnOnce(&Edit<'_>) -> Result<Change<T>>,
    ) -> Result<Changed<T>> {
        let edit = self.open(package)?;
        let change = match work(&edit) {
            Ok(change) => change,
            Err(error) => return Err(self.fail(&edit, error)),
        };
        match change {
            Change::Discard(value) => {
                self.close(&edit);
                Ok(Changed {
                    value,
                    committed: None,
                })
            }
            Change::Commit(value) => match self.commit(&edit, options) {
                Ok(committed) => Ok(Changed {
                    value,
                    committed: Some(committed),
                }),
                Err(Commit::Refused(error)) => Err(self.fail(&edit, error)),
                Err(Commit::Unknown(error) | Commit::Explained(error)) => {
                    self.close(&edit);
                    Err(error)
                }
            },
        }
    }

    fn open<'a>(&'a self, package: &'a str) -> Result<Edit<'a>> {
        let call = edits::insert(package, &AppEdit::default())?;
        let shown = named(&call.request);
        let opened = self.call(call)?;
        let Some(id) = opened.id.filter(|id| !id.is_empty()) else {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "{} {} answered without an edit ID",
                    shown.method.as_str(),
                    shown_path(shown.url.path())
                ),
            )
            .with_fix("run droidless live-check, and report it"));
        };
        Ok(Edit {
            play: self,
            package,
            id,
        })
    }

    fn commit(
        &self,
        edit: &Edit<'_>,
        options: CommitOptions,
    ) -> core::result::Result<AppEdit, Commit> {
        let behavior = match options.if_in_review {
            IfInReview::Error => ChangesInReviewBehavior::ErrorIfInReview,
            IfInReview::Cancel => ChangesInReviewBehavior::CancelInReviewAndSubmit,
        };
        let params = CommitParams {
            changes_in_review_behavior: Some(behavior),
            changes_not_sent_for_review: options.hold_review.then_some(true),
        };
        let call = edits::commit(edit.package, &edit.id, &params).map_err(Commit::Refused)?;
        let shown = named(&call.request);
        self.call(call).map_err(|error| {
            let request = format!("{} {}", shown.method.as_str(), shown_path(shown.url.path()));
            match answered(&error, &shown) {
                // A failure on Google's side: Google may have committed before it failed.
                Some((status @ 500..=599, _)) => Commit::Unknown(unknown(format!(
                    "{request} answered {status}, so the commit's outcome is unknown"
                ))),
                Some(_) => commit_fix(error, &shown, options),
                // Sent, but no status came back that droidless could read: Google may have
                // committed.
                None => Commit::Unknown(unknown(format!(
                    "{request} got no answer droidless could read, so the commit's outcome is \
                     unknown"
                ))),
            }
        })
    }

    /// The error of a failure inside the edit, after reading the edit back; then the edit is
    /// deleted.
    fn fail(&self, edit: &Edit<'_>, error: Error) -> Error {
        let error = self.read_back(edit, error);
        self.close(edit);
        error
    }

    /// `error`, or the invalidated error when Google answers that it no longer has the edit (400,
    /// 404 or 410); any other failure of the read-back, a quota or an outage, leaves `error`.
    fn read_back(&self, edit: &Edit<'_>, error: Error) -> Error {
        let Ok(call) = edits::get(edit.package, &edit.id) else {
            return error;
        };
        let shown = named(&call.request);
        let Err(refused) = self.call_value(call) else {
            return error;
        };
        if !matches!(answered(&refused, &shown), Some((400 | 404 | 410, _))) {
            return error;
        }
        Error::new(
            Stage::Account,
            format!(
                "the edit of {} was closed by another change (Play Console, another tool or \
                 another droidless run) before it was committed",
                edit.package
            ),
        )
        .with_fix("run the command again")
    }

    /// Deletes the edit; a failure is ignored, as Google expires edits on its own.
    fn close(&self, edit: &Edit<'_>) {
        if let Ok(call) = edits::delete(edit.package, &edit.id) {
            let _ignored = self.call(call);
        }
    }
}

/// How a commit failed.
enum Commit {
    /// Google refused it, or it was never sent: the edit is not committed.
    Refused(Error),
    /// Google refused it for a reason of `options` that the error's fix names: the edit is not
    /// committed, and reading it back would only replace that fix.
    Explained(Error),
    /// Sent, with no status droidless could read or a failure on Google's side: the edit may be
    /// committed.
    Unknown(Error),
}

/// The error of a commit whose outcome is unknown, with `cause`.
fn unknown(cause: String) -> Error {
    Error::new(Stage::Account, cause)
        .with_fix("check the app in Play Console before running the command again")
}

/// The refusal `error` of the commit `shown`, explained with the fix for Google's refusal of
/// `options` when its text names it.
fn commit_fix(error: Error, shown: &droidless_http::Request, options: CommitOptions) -> Commit {
    let Some((status, text)) = answered(&error, shown) else {
        return Commit::Refused(error);
    };
    if !matches!(status, 400 | 409) {
        return Commit::Refused(error);
    }
    if options.hold_review && text.to_lowercase().contains("changesnotsentforreview") {
        return Commit::Explained(error.with_fix(
            "this app sends changes for review on its own; run it again without --hold-review",
        ));
    }
    if options.if_in_review == IfInReview::Error && is_in_review_refusal(&error) {
        return Commit::Explained(error.with_fix(
            "changes are in review; run it again with --if-in-review cancel to cancel that \
             review, or wait for it to end",
        ));
    }
    Commit::Refused(error)
}

/// Whether `error` is Google's refusal of a commit because changes of the app are in review: the
/// commit's answer is 400 or 409, and Google's text names the review or `changesInReviewBehavior`.
/// A refusal of any other call of the edit is not.
#[must_use]
pub fn is_in_review_refusal(error: &Error) -> bool {
    if !matches!(error.status(), Some(400 | 409)) {
        return false;
    }
    let cause = error.cause().to_lowercase();
    cause.contains(":commit answered")
        && (cause.contains("in review") || cause.contains("changesinreviewbehavior"))
}

/// The HTTP status Google answered when `error` is the refusal of the call that sent `shown`;
/// `None` for any other error, or another call's refusal.
#[must_use]
pub fn refused_status(error: &Error, shown: &droidless_http::Request) -> Option<u16> {
    answered(error, shown).map(|(status, _)| status)
}

/// The status and Google's own text (status name, reason and message) of `error`, when it is
/// `api_error`'s for a non-2xx answer to `shown`; `None` for any other error.
fn answered(error: &Error, shown: &droidless_http::Request) -> Option<(u16, String)> {
    let prefix = format!(
        "{} {} answered ",
        shown.method.as_str(),
        shown_path(shown.url.path())
    );
    let rest = error.cause().strip_prefix(&prefix)?;
    let status = error.status()?;
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    Some((status, rest.get(digits..)?.to_string()))
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod tests;
