//! `droidless reviews …`: the reviews of an app, and the replies to them.

use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Error, Result, Stage, fs, quoted, rfc3339};
use droidless_play::generated::reviews::{self, GetParams, ListParams};
use droidless_play::types::{Review, ReviewReplyResult, ReviewsReplyRequest, Timestamp};
use droidless_play::{PAGE_LIMIT, Play};
use serde_json::json;

use crate::cli::{ReviewReplyArgs, ReviewShowArgs, ReviewsListArgs};
use crate::context::Context;

/// The most characters Google takes in a reply.
const MAX_REPLY: usize = 350;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// How much of a review's text a line of the list shows.
const MAX_LINE: usize = 60;

/// The review ID a user typed, refused when it could move the path of a call.
fn review_id(text: &str) -> Result<&str> {
    if text.contains('/') || text.contains("..") {
        return Err(Error::new(
            Stage::Usage,
            format!("{} is not a review ID", quoted(text, MAX_SHOWN)),
        )
        .with_fix("pass the ID that droidless reviews list prints"));
    }
    Ok(text)
}

/// The stars and the text of the review's first user comment.
fn user_comment(review: &Review) -> (String, String) {
    let comment = review
        .comments
        .iter()
        .flatten()
        .find_map(|comment| comment.user_comment.as_ref());
    let stars = comment
        .and_then(|comment| comment.star_rating)
        .map_or_else(|| "-".to_owned(), |stars| stars.to_string());
    let text = comment
        .and_then(|comment| comment.text.as_deref())
        .unwrap_or_default();
    // One line: whitespace folds into single spaces; Ui replaces any other control character.
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (stars, line.chars().take(MAX_LINE).collect())
}

/// When the developer last wrote their reply to `review`, if they have one.
fn developer_reply(review: &Review) -> Option<String> {
    let comment = review
        .comments
        .iter()
        .flatten()
        .find_map(|comment| comment.developer_comment.as_ref())?;
    let when = comment
        .last_modified
        .as_ref()
        .and_then(|stamp: &Timestamp| stamp.seconds.as_deref())
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .map(|seconds| rfc3339(UNIX_EPOCH + Duration::from_secs(seconds)));
    Some(when.unwrap_or_else(|| "an unknown time".to_owned()))
}

/// The text of the reply: `--text` or the content of `--file`, trimmed.
fn reply_text(args: &ReviewReplyArgs) -> Result<String> {
    let text = match (&args.text, &args.file) {
        (Some(text), _) => text.clone(),
        (None, Some(path)) => String::from_utf8(fs::read(path)?).map_err(|_| {
            Error::new(
                Stage::Usage,
                format!(
                    "{} is not UTF-8 text",
                    quoted(&path.display().to_string(), MAX_SHOWN)
                ),
            )
            .with_fix("save it as UTF-8")
        })?,
        (None, None) => {
            return Err(Error::new(Stage::Usage, "there is no reply to send")
                .with_fix("pass --text or --file"));
        }
    };
    let text = text.trim().to_owned();
    let count = text.chars().count();
    if count == 0 {
        return Err(Error::new(Stage::Usage, "the reply is empty")
            .with_fix("write the reply in --text or in the file"));
    }
    if count > MAX_REPLY {
        return Err(Error::new(
            Stage::Usage,
            format!("the reply has {count} characters and Google takes {MAX_REPLY}"),
        )
        .with_fix(format!("shorten the reply to {MAX_REPLY} characters")));
    }
    Ok(text)
}

/// `droidless reviews list`: the reviews Google returns, which are the last week's, over all pages.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the list.
pub(crate) fn list(context: &mut Context<'_>, args: &ReviewsListArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let params = ListParams {
        translation_language: args.translate.clone(),
        ..ListParams::default()
    };
    let call = reviews::list(&app, &params)?;
    let play: Play = context.play()?;
    let found: Vec<Review> = play
        .all(call, PAGE_LIMIT)?
        .into_iter()
        .flat_map(|page| page.reviews.unwrap_or_default())
        .collect();
    let human = if found.is_empty() {
        "Google returned no reviews from the last week.".to_owned()
    } else {
        found
            .iter()
            .map(|review| {
                let (stars, text) = user_comment(review);
                format!(
                    "{}  {stars}★  {text}",
                    review.review_id.as_deref().unwrap_or("-")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    context
        .ui
        .result(&human, &json!({ "packageName": app, "reviews": found }))
}

/// `droidless reviews show`: one review.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or review ID, and in the `account` stage
/// when Google refuses the read.
pub(crate) fn show(context: &mut Context<'_>, args: &ReviewShowArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let id = review_id(&args.review_id)?;
    let params = GetParams {
        translation_language: args.translate.clone(),
    };
    let call = reviews::get(&app, id, &params)?;
    let review = context.play()?.call(call)?;
    let (stars, text) = user_comment(&review);
    let mut lines = vec![format!("{id}  {stars}★  {text}")];
    if let Some(when) = developer_reply(&review) {
        lines.push(format!("  your reply of {when}"));
    }
    context.ui.result(&lines.join("\n"), &review)
}

/// `droidless reviews reply`: replies to the review, asking first when it would replace your
/// reply; nothing is sent under `--dry-run` or when the user declines.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or review ID, without a reply, with one that
/// is empty or over 350 characters, or with a file that is not UTF-8; in the `config` stage when
/// the file cannot be read; in the `input` stage when the question cannot be asked; and in the
/// `account` stage when Google refuses the read or the reply.
pub(crate) fn reply(context: &mut Context<'_>, args: &ReviewReplyArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let id = review_id(&args.review_id)?.to_owned();
    let text = reply_text(args)?;
    let body = ReviewsReplyRequest {
        reply_text: Some(text.clone()),
        ..ReviewsReplyRequest::default()
    };
    let read = reviews::get(&app, &id, &GetParams::default())?;
    let send = reviews::reply(&app, &id, &body)?;
    let play = context.play()?;
    let existing = developer_reply(&play.call(read)?);
    let replaces = existing.is_some();
    let dry_run = args.dry.dry_run;
    let report = |context: &mut Context<'_>, human: &str, result: Option<ReviewReplyResult>| {
        context.ui.result(
            human,
            &json!({
                "reviewId": id,
                "replyText": text,
                "replaces": replaces,
                "changed": result.is_some(),
                "dryRun": dry_run,
                "result": result,
            }),
        )
    };
    if dry_run {
        let human = if replaces {
            format!("Would replace your reply to {id}.")
        } else {
            format!("Would reply to {id}.")
        };
        return report(context, &human, None);
    }
    if let Some(when) = existing
        && !context.confirm(&format!("Replace your reply of {when}?"))?
    {
        return report(context, &format!("Kept your reply to {id}."), None);
    }
    let answer = play.call(send)?;
    // Google's answer holds only the result; one Google sends without it is still a reply sent.
    let result = answer.result.unwrap_or_default();
    report(context, &format!("Replied to {id}."), Some(result))
}

#[cfg(test)]
#[path = "reviews_test.rs"]
mod tests;
