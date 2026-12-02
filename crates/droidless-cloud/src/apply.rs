//! Making what a plan says is missing.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Result, Secret, Stage};
use droidless_http::{Method, api_error};

use crate::federation::project_number;
use crate::plan::{IAM, RESOURCE_MANAGER, SERVICE_USAGE, check_email, check_key_id, validate};
use crate::{APIS, Applied, Bootstrap, Cloud, Failed, NewKey, Plan, Step, Wanted, account_error};

const FORBIDS_KEYS: &str = "your organisation forbids keys; use --github <OWNER/REPO> \
                            --github-repository-id <ID> for workload identity instead";
const POLICY: &str = "disableServiceAccountKeyCreation";

/// What `apply` carries from one step to the next.
pub(crate) struct Run {
    /// Whether a step of this run changed something, so a 404 may be IAM catching up.
    pub(crate) changed: bool,
    key: Option<NewKey>,
    /// The project's number, once it is known.
    pub(crate) number: Option<String>,
}

impl Cloud {
    /// Makes the steps of `plan` that change something, in order, and stops at the first failure.
    ///
    /// # Errors
    ///
    /// Returns what was done and what is left, and the error that stopped it.
    pub fn apply(
        &self,
        request: &Bootstrap,
        plan: &Plan,
    ) -> core::result::Result<Applied, Box<Failed>> {
        let refused = |error| {
            Box::new(Failed {
                done: Vec::new(),
                left: plan
                    .steps
                    .iter()
                    .filter(|step| step.action != "none")
                    .cloned()
                    .collect(),
                error,
            })
        };
        if let Err(error) =
            validate(request).and_then(|()| check_email(&plan.project, &plan.service_account))
        {
            return Err(refused(error));
        }
        let mut run = Run {
            changed: false,
            key: None,
            number: plan
                .steps
                .iter()
                .find(|step| step.subject.starts_with("project "))
                .and_then(|step| step.details.strip_prefix("projects/"))
                .and_then(|number| project_number(&format!("projects/{number}"))),
        };
        let mut done = Vec::new();
        for (index, step) in plan.steps.iter().enumerate() {
            if matches!(step.action, "none" | "manual") {
                continue;
            }
            if let Err(error) = self.make(request, plan, step, &mut run) {
                let left = plan
                    .steps
                    .iter()
                    .skip(index)
                    .filter(|step| step.action != "none")
                    .cloned()
                    .collect();
                return Err(Box::new(Failed { done, left, error }));
            }
            run.changed = true;
            done.push(step.clone());
        }
        let left: Vec<Step> = plan
            .steps
            .iter()
            .filter(|step| step.action == "manual")
            .cloned()
            .collect();
        let federation = if matches!(request.wanted, Wanted::Github { .. }) {
            match self.federation(plan, &mut run) {
                Ok(federation) => Some(federation),
                Err(error) => return Err(Box::new(Failed { done, left, error })),
            }
        } else {
            None
        };
        Ok(Applied {
            done,
            left,
            key: run.key,
            federation,
        })
    }

    fn make(&self, request: &Bootstrap, plan: &Plan, step: &Step, run: &mut Run) -> Result<()> {
        let project = &plan.project;
        if step.subject.starts_with("project ") {
            let mut body = serde_json::json!({"projectId": project, "displayName": "droidless"});
            if let (Some(parent), Some(fields)) = (&request.parent, body.as_object_mut()) {
                fields.insert(String::from("parent"), parent.clone().into());
            }
            let (made, started) = self.attempt(
                Method::Post,
                &format!("{RESOURCE_MANAGER}/projects"),
                Some(body),
                false,
            )?;
            if started.status == 409 {
                return Err(account_error(
                    format!("the project ID {project} is taken, or you cannot see it"),
                    "choose another with --project-id",
                ));
            }
            if !started.ok() {
                return Err(api_error(&made, &started));
            }
            let made = self.finish(RESOURCE_MANAGER, &started, &step.subject)?;
            run.number = made
                .get("name")
                .and_then(serde_json::Value::as_str)
                .and_then(project_number);
            Ok(())
        } else if step.subject == "apis" {
            let ids: Vec<&str> = step
                .details
                .split(", ")
                .filter(|api| APIS.contains(api))
                .collect();
            let started = self.call(
                Method::Post,
                &format!("{SERVICE_USAGE}/projects/{project}/services:batchEnable"),
                Some(serde_json::json!({ "serviceIds": ids })),
            )?;
            self.finish(SERVICE_USAGE, &started, &step.subject)
                .map(|_| ())
        } else if step.subject.starts_with("service account ") {
            let (request, response) = self.attempt(
                Method::Post,
                &format!("{IAM}/projects/{project}/serviceAccounts"),
                Some(serde_json::json!({
                    "accountId": request.account_id,
                    "serviceAccount": {"displayName": "droidless"},
                })),
                run.changed,
            )?;
            // 409: it was there already, and the plan could not read it.
            if response.ok() || response.status == 409 {
                Ok(())
            } else {
                Err(api_error(&request, &response))
            }
        } else if step.subject == "key" {
            run.key = Some(self.create_key(project, &plan.service_account, run.changed)?);
            Ok(())
        } else if let Some(result) = self.make_federation(request, plan, step, run) {
            result
        } else {
            Err(Error::new(
                Stage::Run,
                format!(
                    "the plan has a step droidless does not know: {}",
                    step.subject
                ),
            )
            .with_fix("report this as a bug"))
        }
    }

    fn create_key(&self, project: &str, email: &str, settling: bool) -> Result<NewKey> {
        let (request, response) = self.attempt(
            Method::Post,
            &format!("{IAM}/projects/{project}/serviceAccounts/{email}/keys"),
            Some(serde_json::json!({
                "keyAlgorithm": "KEY_ALG_RSA_2048",
                "privateKeyType": "TYPE_GOOGLE_CREDENTIALS_FILE",
            })),
            settling,
        )?;
        if !response.ok() {
            let error = api_error(&request, &response);
            return Err(if forbids_keys(&response.body) {
                Error::new(Stage::Account, error.cause()).with_fix(FORBIDS_KEYS)
            } else {
                error
            });
        }
        new_key(&response.body)
    }

    /// Deletes a key of the service account `email`; `false` when Google had no such key.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when Google refuses.
    pub fn delete_key(&self, project: &str, email: &str, key_id: &str) -> Result<bool> {
        check_email(project, email)?;
        check_key_id(key_id)?;
        let (request, response) = self.attempt(
            Method::Delete,
            &format!("{IAM}/projects/{project}/serviceAccounts/{email}/keys/{key_id}"),
            None,
            false,
        )?;
        match response.status {
            404 => Ok(false),
            _ if response.ok() => Ok(true),
            _ => Err(api_error(&request, &response)),
        }
    }
}

/// Whether Google's refusal names the organisation policy against keys, in its message or its
/// details. A bare `FAILED_PRECONDITION` is also what a full set of 10 keys answers.
fn forbids_keys(body: &[u8]) -> bool {
    String::from_utf8_lossy(body).contains(POLICY)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MadeKey {
    name: String,
    private_key_data: Secret,
}

/// The key Google made, with its file a `Secret` from the moment it is decoded. Nothing of the
/// answer is quoted when it is not the shape it should be.
fn new_key(body: &[u8]) -> Result<NewKey> {
    let bad = || {
        account_error(
            "Google's answer for the new key holds no key file droidless can read",
            "check the service account's keys in the Google Cloud console, then run the command again",
        )
    };
    let made: MadeKey = serde_json::from_slice(body).map_err(|_| bad())?;
    let file = Secret::new(
        STANDARD
            .decode(made.private_key_data.expose())
            .map_err(|_| bad())?,
    );
    let id = made.name.rsplit('/').next().unwrap_or_default();
    if id.is_empty() {
        return Err(bad());
    }
    Ok(NewKey {
        json: file,
        id: id.to_string(),
    })
}

#[cfg(test)]
#[path = "apply_test.rs"]
mod tests;
