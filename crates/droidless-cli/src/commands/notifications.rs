//! `droidless notifications setup`: the Pub/Sub topic of real-time developer notifications, with
//! the person's Cloud login, and the Console step that has no API (D19).

use std::sync::Arc;

use droidless_cloud::{Cloud, Notifications, Step, notifications_by_hand};
use droidless_core::Result;
use droidless_store::{ConsolePage, WebStep, console_url};
use serde_json::json;

use super::cloud::LOGIN_HELP;
use crate::cli::NotificationsSetup;
use crate::context::Context;

/// `droidless notifications setup`: enables Pub/Sub, creates the topic and lets Play publish to
/// it, then lists the Console step. Without a Cloud login it prints the `gcloud` commands
/// instead; `--dry-run` reads and sends nothing. Either way it ends with exit 0 and the Console
/// step left.
///
/// # Errors
///
/// Fails in the `usage` stage for a project ID or topic name Google would refuse, before any
/// request; in the `config` stage when the Cloud login or `droidless.yml` cannot be read; and in
/// the `account` stage when Google refuses a step or the topic's policy changed meanwhile.
pub(crate) fn setup(context: &mut Context<'_>, args: &NotificationsSetup) -> Result<()> {
    let request = Notifications {
        project: args.cloud_project.clone(),
        topic: args.topic.clone(),
    };
    request.check()?;
    let left = [console_step(context, &request)?];
    let dry_run = args.dry.dry_run;
    let Some(client) = context.cloud_login()? else {
        let steps = notifications_by_hand(&request);
        let human = format!(
            "The steps for the topic {}, by hand:\n{}\n{LOGIN_HELP}\n{}",
            request.topic_name(),
            lines(&steps),
            console_lines(&left)
        );
        return context
            .ui
            .result(&human, &document(&request, &steps, &left, dry_run));
    };
    let cloud = Cloud::new(client, Arc::clone(&context.seams.sleeper));
    let (steps, heading) = if dry_run {
        (
            cloud.notifications_plan(&request)?,
            "The plan for the topic",
        )
    } else {
        (cloud.notifications_apply(&request)?, "The topic")
    };
    let human = format!(
        "{heading} {}:\n{}\n{}",
        request.topic_name(),
        lines(&steps),
        console_lines(&left)
    );
    context
        .ui
        .result(&human, &document(&request, &steps, &left, dry_run))
}

/// The Console half: turning notifications on for the topic, which has no API.
fn console_step(context: &Context<'_>, request: &Notifications) -> Result<WebStep> {
    Ok(WebStep {
        title: String::from("Turn on real-time developer notifications"),
        steps: vec![
            String::from(
                "Open the app in Play Console, then Monetize › Monetization setup › Real-time \
                 developer notifications",
            ),
            String::from("Turn on real-time notifications"),
            format!("Enter the topic name {}", request.topic_name()),
            String::from("Choose Send Test Message"),
            String::from("Choose the notification types to send, then save"),
        ],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: Some(String::from(
            "Play Console shows the topic and Send Test Message succeeds",
        )),
    })
}

/// One line per step: `=` for what is there, `+` for a change, `!` for a command to run.
fn lines(steps: &[Step]) -> String {
    steps
        .iter()
        .map(|step| match step.action {
            "none" => format!("  = {} ({})", step.subject, step.details),
            "manual" => format!("  ! {}\n      {}", step.subject, step.details),
            action => format!("  + {action} {}", step.subject),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Console steps left to the person, and how to see them done.
fn console_lines(left: &[WebStep]) -> String {
    let mut text = String::from("Left to do in Play Console:");
    for step in left {
        text.push_str(&format!(
            "\n  {}, starting at {}:",
            step.title, step.console
        ));
        for (number, line) in step.steps.iter().enumerate() {
            text.push_str(&format!("\n    {}. {line}", number + 1));
        }
        if let Some(verify) = &step.verify {
            text.push_str(&format!("\n  Done when {verify}."));
        }
    }
    text
}

/// The JSON document: `{project, topic, steps, left, dryRun}`.
fn document(
    request: &Notifications,
    steps: &[Step],
    left: &[WebStep],
    dry_run: bool,
) -> serde_json::Value {
    json!({
        "project": request.project,
        "topic": request.topic_name(),
        "steps": steps,
        "left": left,
        "dryRun": dry_run,
    })
}

#[cfg(test)]
#[path = "notifications_test.rs"]
mod tests;
