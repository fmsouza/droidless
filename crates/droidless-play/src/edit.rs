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
    /// or anything fails. After a failure the edit is read back: when Google no longer has it,
    /// another change closed it, and the error says so.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when the edit cannot be opened or committed, or was closed by
    /// another change; otherwise with `work`'s error.
    pub fn change<T>(
        &self,
        package: &str,
        options: CommitOptions,
        work: impl FnOnce(&Edit<'_>) -> Result<Change<T>>,
    ) -> Result<Changed<T>> {
        let edit = self.open(package)?;
        let result = work(&edit).and_then(|change| match change {
            Change::Commit(value) => self.commit(&edit, options).map(|committed| Changed {
                value,
                committed: Some(committed),
            }),
            Change::Discard(value) => {
                self.close(&edit);
                Ok(Changed {
                    value,
                    committed: None,
                })
            }
        });
        result.map_err(|error| {
            let error = self.read_back(&edit, error);
            self.close(&edit);
            error
        })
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

    fn commit(&self, edit: &Edit<'_>, options: CommitOptions) -> Result<AppEdit> {
        let behavior = match options.if_in_review {
            IfInReview::Error => ChangesInReviewBehavior::ErrorIfInReview,
            IfInReview::Cancel => ChangesInReviewBehavior::CancelInReviewAndSubmit,
        };
        let params = CommitParams {
            changes_in_review_behavior: Some(behavior),
            changes_not_sent_for_review: options.hold_review.then_some(true),
        };
        let call = edits::commit(edit.package, &edit.id, &params)?;
        let shown = named(&call.request);
        self.call(call)
            .map_err(|error| commit_fix(error, &shown, options))
    }

    /// `error`, or the invalidated error when Google no longer has the edit.
    fn read_back(&self, edit: &Edit<'_>, error: Error) -> Error {
        let Ok(call) = edits::get(edit.package, &edit.id) else {
            return error;
        };
        let shown = named(&call.request);
        match self.call_value(call) {
            Err(refused) if answered(&refused, &shown).is_some() => Error::new(
                Stage::Account,
                format!(
                    "the edit of {} was closed by another change (Play Console, another tool or \
                     another droidless run) before it was committed",
                    edit.package
                ),
            )
            .with_fix("run the command again"),
            _ => error,
        }
    }

    /// Deletes the edit; a failure is ignored, as Google expires edits on its own.
    fn close(&self, edit: &Edit<'_>) {
        if let Ok(call) = edits::delete(edit.package, &edit.id) {
            let _ignored = self.call(call);
        }
    }
}

/// `error` of the commit `shown`, with the fix for Google's refusal of `options` when its text
/// names it.
fn commit_fix(error: Error, shown: &droidless_http::Request, options: CommitOptions) -> Error {
    let Some((status, text)) = answered(&error, shown) else {
        return error;
    };
    if !matches!(status, 400 | 409) {
        return error;
    }
    let text = text.to_lowercase();
    if options.hold_review && text.contains("changesnotsentforreview") {
        return error.with_fix(
            "this app sends changes for review on its own; run it again without --hold-review",
        );
    }
    if options.if_in_review == IfInReview::Error
        && (text.contains("in review") || text.contains("changesinreviewbehavior"))
    {
        return error.with_fix(
            "changes are in review; run it again with --if-in-review cancel to cancel that \
             review, or wait for it to end",
        );
    }
    error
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
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let status = rest.get(..digits)?.parse().ok()?;
    Some((status, rest.get(digits..)?.to_string()))
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod tests;
