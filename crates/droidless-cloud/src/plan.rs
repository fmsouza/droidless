//! What the bootstrap would change: every step is read from Google first.

use droidless_core::{Error, Result, Stage};

use crate::{APIS, Bootstrap, Cloud, Plan, Step, Wanted, account_error, invitation};

pub(crate) const RESOURCE_MANAGER: &str = "https://cloudresourcemanager.googleapis.com/v3";
pub(crate) const SERVICE_USAGE: &str = "https://serviceusage.googleapis.com/v1";
pub(crate) const IAM: &str = "https://iam.googleapis.com/v1";
const IAM_API: &str = "iam.googleapis.com";

const NONE: &str = "none";
const CREATE: &str = "create";
const ENABLE: &str = "enable";

/// The service account's address.
pub(crate) fn account_email(request: &Bootstrap) -> String {
    format!(
        "{}@{}.iam.gserviceaccount.com",
        request.account_id, request.project
    )
}

fn usage(cause: String, fix: &str) -> Error {
    Error::new(Stage::Usage, cause).with_fix(fix)
}

fn plain(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Refuses a name that Google would, before anything is asked of it.
fn validate(request: &Bootstrap) -> Result<()> {
    if request.project.is_empty() || !plain(&request.project) {
        return Err(usage(
            format!("{:?} is not a Cloud project ID", request.project),
            "use lower-case letters, digits and hyphens",
        ));
    }
    let length = request.account_id.chars().count();
    if !(6..=30).contains(&length) || !plain(&request.account_id) {
        return Err(usage(
            format!("{:?} is not a service account ID", request.account_id),
            "use 6 to 30 lower-case letters, digits and hyphens",
        ));
    }
    Ok(())
}

fn step(action: &'static str, subject: String, details: String, checked: bool) -> Step {
    Step {
        area: "cloud",
        action,
        subject,
        details,
        web: false,
        checked,
    }
}

impl Cloud {
    /// What the bootstrap would change. It only reads.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage for a name Google would refuse, and in the `account` stage when
    /// Google refuses a read.
    pub fn plan(&self, request: &Bootstrap) -> Result<Plan> {
        validate(request)?;
        let project = &request.project;
        let email = account_email(request);

        let project_there = self
            .read(&format!("{RESOURCE_MANAGER}/projects/{project}"))?
            .is_some();
        let (action, details) = if project_there {
            (NONE, String::new())
        } else {
            (
                CREATE,
                request
                    .parent
                    .as_ref()
                    .map(|parent| format!("in {parent}"))
                    .unwrap_or_default(),
            )
        };
        let mut steps = vec![step(action, format!("project {project}"), details, true)];

        // What lives in a project can only be read once the project is there.
        let missing = if project_there {
            self.missing_apis(project)?
        } else {
            APIS.iter().map(|api| (*api).to_string()).collect()
        };
        steps.push(step(
            if missing.is_empty() { NONE } else { ENABLE },
            String::from("apis"),
            missing.join(", "),
            project_there,
        ));

        // Nor can an account be read before the IAM API is on.
        let readable = project_there && !missing.iter().any(|api| api == IAM_API);
        let account_there = readable
            && self
                .read(&format!("{IAM}/projects/{project}/serviceAccounts/{email}"))?
                .is_some();
        steps.push(step(
            if account_there { NONE } else { CREATE },
            format!("service account {email}"),
            String::new(),
            readable,
        ));

        if request.wanted == Wanted::Key {
            steps.push(step(
                CREATE,
                String::from("key"),
                String::from("a JSON key file"),
                false,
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

    /// The APIs of `APIS` that the project has not enabled.
    fn missing_apis(&self, project: &str) -> Result<Vec<String>> {
        let names: Vec<String> = APIS
            .iter()
            .map(|api| format!("names=projects/{project}/services/{api}"))
            .collect();
        let url = format!(
            "{SERVICE_USAGE}/projects/{project}/services:batchGet?{}",
            names.join("&")
        );
        let answer = self
            .read(&url)?
            .ok_or_else(|| {
                account_error(
                    format!("Google found no project {project} to read its APIs"),
                    "run the command again",
                )
            })?
            .json()?;
        let on: Vec<&str> = answer
            .get("services")
            .and_then(serde_json::Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|service| {
                service.get("state").and_then(serde_json::Value::as_str) == Some("ENABLED")
            })
            .filter_map(|service| service.get("name").and_then(serde_json::Value::as_str))
            .filter_map(|name| name.rsplit_once("/services/").map(|(_, api)| api))
            .collect();
        Ok(APIS
            .iter()
            .filter(|api| !on.contains(api))
            .map(|api| (*api).to_string())
            .collect())
    }
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod tests;
