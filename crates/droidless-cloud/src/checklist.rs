//! The steps a person does in a web page.

use droidless_core::Result;

use crate::plan::{account_email, validate};
use crate::{APIS, Bootstrap, Plan, Step, Wanted};

const CONSOLE: &str = "https://console.cloud.google.com";

fn manual(subject: String, details: String) -> Step {
    Step {
        area: "cloud",
        action: "manual",
        subject,
        details,
        web: true,
        checked: false,
    }
}

/// The step that invites `email` to the Play Console, which droidless cannot do.
#[must_use]
pub fn invitation(developer: &str, email: &str) -> Step {
    manual(
        format!("invite {email} to Play"),
        format!(
            "Open https://play.google.com/console/u/0/developers/{developer}/users-and-permissions, choose \"Invite new users\", enter {email}, and give it the permissions your commands need (docs/cloud.md lists them); or, with a Play Console session (droidless auth login), run droidless users invite --service-account --app <package>. \"droidless api POST /androidpublisher/v3/applications/<package>/edits\" answers 200 once it works."
        ),
    )
}

/// Every step of the bootstrap as a manual one, with its page in the Cloud console: for a person
/// with no Cloud login for droidless to use.
///
/// # Errors
///
/// Fails in the `usage` stage for a name Google would refuse.
pub fn by_hand(request: &Bootstrap) -> Result<Plan> {
    validate(request)?;
    let project = &request.project;
    let email = account_email(request);
    let apis: Vec<String> = APIS
        .iter()
        .map(|api| format!("{CONSOLE}/apis/library/{api}?project={project}"))
        .collect();
    let mut steps = vec![
        manual(
            format!("project {project}"),
            format!("{CONSOLE}/projectcreate"),
        ),
        manual(String::from("apis"), apis.join(" ")),
        manual(
            format!("service account {email}"),
            format!("{CONSOLE}/iam-admin/serviceaccounts/create?project={project}"),
        ),
    ];
    if request.wanted == Wanted::Key {
        steps.push(manual(
            String::from("key"),
            format!(
                "{CONSOLE}/iam-admin/serviceaccounts?project={project} \u{2192} Keys \u{2192} Add key \u{2192} JSON"
            ),
        ));
    }
    steps.push(invitation(&request.developer, &email));
    Ok(Plan {
        developer: request.developer.clone(),
        project: project.clone(),
        service_account: email,
        steps,
    })
}

#[cfg(test)]
#[path = "checklist_test.rs"]
mod tests;
