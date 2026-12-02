//! The workload identity a GitHub workflow signs in with: a pool, a provider and a grant.

use droidless_core::Result;
use droidless_http::{Method, Response, api_error};

use crate::apply::Run;
use crate::plan::{CREATE, IAM, NONE, RESOURCE_MANAGER, step, usage};
use crate::{Bootstrap, Cloud, Federation, Plan, Step, account_error};

const POOL: &str = "droidless";
const PROVIDER: &str = "github";
const ISSUER: &str = "https://token.actions.githubusercontent.com";
const ROLE: &str = "roles/iam.workloadIdentityUser";
const GRANT: &str = "grant";
const CONDITION_PREFIX: &str = "assertion.repository == \"";
const ID_CLAUSE: &str = " && assertion.repository_id == \"";

/// Refuses a repository that is not `owner/name` in the characters GitHub names have. The
/// repository goes into a condition and a member name, so no quote or space may get through.
pub(crate) fn check_repository(repository: &str) -> Result<()> {
    let part = |text: &str| {
        !text.is_empty()
            && text.chars().any(|c| c != '.')
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    match repository.split_once('/') {
        Some((owner, name)) if part(owner) && part(name) => Ok(()),
        _ => Err(usage(
            format!("{repository:?} is not a GitHub repository"),
            "use <owner>/<name>, with letters, digits, dots, underscores and hyphens",
        )),
    }
}

/// The number in a project's `name`, `projects/<number>`.
pub(crate) fn project_number(name: &str) -> Option<String> {
    name.strip_prefix("projects/")
        .filter(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

fn pool_url(project: &str) -> String {
    format!("{IAM}/projects/{project}/locations/global/workloadIdentityPools/{POOL}")
}

fn provider_url(project: &str) -> String {
    format!("{}/providers/{PROVIDER}", pool_url(project))
}

/// The condition that trusts the repository by name alone, which a provider made before the ID
/// was pinned has.
fn name_only(repository: &str) -> String {
    format!("{CONDITION_PREFIX}{repository}\"")
}

/// The condition that trusts the repository by its name and its numeric ID, which a recreated
/// repository does not get.
fn condition(repository: &str, id: u64) -> String {
    format!("{}{ID_CLAUSE}{id}\"", name_only(repository))
}

fn principal(number: &str, repository: &str) -> String {
    format!(
        "principalSet://iam.googleapis.com/projects/{number}/locations/global/workloadIdentityPools/{POOL}/attribute.repository/{repository}"
    )
}

fn account_url(project: &str, email: &str) -> String {
    format!("{IAM}/projects/{project}/serviceAccounts/{email}")
}

fn members_of<'a>(policy: &'a serde_json::Value, role: &str) -> Option<&'a Vec<serde_json::Value>> {
    policy
        .get("bindings")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .find(|binding| binding.get("role").and_then(serde_json::Value::as_str) == Some(role))?
        .get("members")
        .and_then(serde_json::Value::as_array)
}

fn has_member(policy: &serde_json::Value, member: &str) -> bool {
    members_of(policy, ROLE)
        .is_some_and(|members| members.iter().any(|m| m.as_str() == Some(member)))
}

/// Refuses a policy whose bindings are not a list: droidless would have to guess to change it.
fn check_policy(policy: &serde_json::Value) -> Result<()> {
    let listed = policy.is_object()
        && policy
            .get("bindings")
            .is_none_or(serde_json::Value::is_array);
    if listed {
        Ok(())
    } else {
        Err(account_error(
            "the service account's IAM policy is not in the shape droidless can change",
            "check its permissions in the Google Cloud console, then run the command again",
        ))
    }
}

/// `policy` with `member` in the binding of `ROLE`; the rest, the `etag` and `version` included,
/// as it was. The policy has passed `check_policy`.
fn with_member(mut policy: serde_json::Value, member: &str) -> serde_json::Value {
    let bindings = policy
        .as_object_mut()
        .map(|fields| {
            fields
                .entry("bindings")
                .or_insert_with(|| serde_json::json!([]))
        })
        .and_then(serde_json::Value::as_array_mut);
    if let Some(bindings) = bindings {
        let existing = bindings
            .iter_mut()
            .find(|b| b.get("role").and_then(serde_json::Value::as_str) == Some(ROLE));
        match existing.and_then(|b| b.get_mut("members")?.as_array_mut()) {
            Some(members) => members.push(member.into()),
            None => bindings.push(serde_json::json!({"role": ROLE, "members": [member]})),
        }
    }
    policy
}

impl Cloud {
    /// The steps for a GitHub repository, after the service account's.
    pub(crate) fn federation_steps(
        &self,
        project: &str,
        email: &str,
        (repository, id): (&str, u64),
        number: Option<&str>,
        readable: bool,
        account_there: bool,
    ) -> Result<Vec<Step>> {
        let pool = if readable {
            self.read(&pool_url(project))?
        } else {
            None
        };
        if let Some(response) = &pool {
            check_pool(response, project)?;
        }
        let pool_there = pool.is_some();
        let mut steps = vec![step(
            if pool_there { NONE } else { CREATE },
            format!("identity pool {POOL}"),
            String::new(),
            readable,
        )];

        let found = if pool_there {
            self.read(&provider_url(project))?
        } else {
            None
        };
        if let Some(response) = &found {
            check_serves(response, project, repository, id)?;
        }
        steps.push(step(
            if found.is_some() { NONE } else { CREATE },
            format!("provider {PROVIDER}"),
            String::new(),
            pool_there,
        ));

        // The member is named by the project's number, and the policy is read of an account that exists.
        let bound = match number.filter(|_| account_there) {
            Some(number) => {
                let policy = self.policy(project, email, false)?;
                Some(has_member(&policy, &principal(number, repository)))
            }
            None => None,
        };
        steps.push(step(
            if bound == Some(true) { NONE } else { GRANT },
            format!("{GRANT} {repository}"),
            String::new(),
            bound.is_some(),
        ));
        Ok(steps)
    }

    fn policy(&self, project: &str, email: &str, settling: bool) -> Result<serde_json::Value> {
        let policy = self
            .send_ok(
                &format!("{}:getIamPolicy", account_url(project, email)),
                serde_json::json!({"options": {"requestedPolicyVersion": 3}}),
                settling,
            )?
            .json()?;
        check_policy(&policy)?;
        Ok(policy)
    }

    /// A `POST` whose non-2xx answer is `api_error`; a 404 is tried again when `settling`.
    fn send_ok(&self, url: &str, body: serde_json::Value, settling: bool) -> Result<Response> {
        let (request, response) = self.attempt(Method::Post, url, Some(body), settling)?;
        if response.ok() {
            Ok(response)
        } else {
            Err(api_error(&request, &response))
        }
    }

    /// Makes the step of the identity pool, the provider or the grant; `None` for any other step.
    pub(crate) fn make_federation(
        &self,
        request: &Bootstrap,
        plan: &Plan,
        step: &Step,
        run: &mut Run,
    ) -> Option<Result<()>> {
        let crate::Wanted::Github {
            repository,
            repository_id,
        } = &request.wanted
        else {
            return None;
        };
        let project = &plan.project;
        let settling = run.changed;
        if step.subject == format!("identity pool {POOL}") {
            Some(
                self.send_ok(
                    &format!(
                        "{IAM}/projects/{project}/locations/global/workloadIdentityPools?workloadIdentityPoolId={POOL}"
                    ),
                    serde_json::json!({"displayName": POOL}),
                    settling,
                )
                .and_then(|started| self.finish(IAM, &started, &step.subject))
                .map(|_| ()),
            )
        } else if step.subject == format!("provider {PROVIDER}") {
            Some(
                self.send_ok(
                    &format!(
                        "{}/providers?workloadIdentityPoolProviderId={PROVIDER}",
                        pool_url(project)
                    ),
                    serde_json::json!({
                        "displayName": PROVIDER,
                        "oidc": {"issuerUri": ISSUER},
                        "attributeMapping": {
                            "google.subject": "assertion.sub",
                            "attribute.repository": "assertion.repository",
                        },
                        "attributeCondition": condition(repository, *repository_id),
                    }),
                    settling,
                )
                .and_then(|started| self.finish(IAM, &started, &step.subject))
                .map(|_| ()),
            )
        } else if step.subject == format!("{GRANT} {repository}") {
            Some(self.grant(plan, repository, run))
        } else {
            None
        }
    }

    /// Adds the repository's principal to the service account's policy, keeping its `etag`.
    /// A concurrent change is a plain `api_error`: the person runs the command again.
    fn grant(&self, plan: &Plan, repository: &str, run: &mut Run) -> Result<()> {
        let project = &plan.project;
        let number = self.number(project, run)?;
        let member = principal(&number, repository);
        let policy = self.policy(project, &plan.service_account, run.changed)?;
        if has_member(&policy, &member) {
            return Ok(());
        }
        self.send_ok(
            &format!(
                "{}:setIamPolicy",
                account_url(project, &plan.service_account)
            ),
            serde_json::json!({"policy": with_member(policy, &member)}),
            false,
        )
        .map(|_| ())
    }

    /// The project's number: from the plan or the create, else one read of the project.
    pub(crate) fn number(&self, project: &str, run: &mut Run) -> Result<String> {
        if let Some(number) = &run.number {
            return Ok(number.clone());
        }
        let answer = self
            .read(&format!("{RESOURCE_MANAGER}/projects/{project}"))?
            .ok_or_else(|| {
                account_error(
                    format!("Google found no project {project} to read its number"),
                    "run the command again",
                )
            })?
            .json()?;
        let number = answer
            .get("name")
            .and_then(serde_json::Value::as_str)
            .and_then(project_number)
            .ok_or_else(|| {
                account_error(
                    format!("Google's answer for project {project} holds no project number"),
                    "run the command again",
                )
            })?;
        run.number = Some(number.clone());
        Ok(number)
    }

    /// What a workflow signs in with, once every step is done.
    pub(crate) fn federation(&self, plan: &Plan, run: &mut Run) -> Result<Federation> {
        let number = self.number(&plan.project, run)?;
        Ok(Federation {
            provider: format!(
                "projects/{number}/locations/global/workloadIdentityPools/{POOL}/providers/{PROVIDER}"
            ),
            service_account: plan.service_account.clone(),
        })
    }
}

/// Refuses a pool or a provider that is deleted, with `undelete` (the `gcloud` command that brings
/// it back: Google keeps it 30 days and its name cannot be used again meanwhile), or disabled, with
/// `update` (the `gcloud` command that changes it in place, to which `--no-disabled` is added).
fn gone(thing: &str, undelete: &str, update: &str, answer: &serde_json::Value) -> Result<()> {
    let state = answer.get("state").and_then(serde_json::Value::as_str);
    if state.is_some_and(|state| state != "ACTIVE") {
        return Err(account_error(
            format!("the {thing} is deleted"),
            &format!("run {undelete}, then run this again"),
        ));
    }
    if answer.get("disabled").and_then(serde_json::Value::as_bool) == Some(true) {
        return Err(account_error(
            format!("the {thing} is disabled"),
            &format!("run {update} --no-disabled, then run this again"),
        ));
    }
    Ok(())
}

/// Refuses a pool that is deleted or disabled.
fn check_pool(response: &Response, project: &str) -> Result<()> {
    gone(
        &format!("identity pool {POOL}"),
        &format!(
            "gcloud iam workload-identity-pools undelete {POOL} --location=global \
             --project={project}"
        ),
        &format!(
            "gcloud iam workload-identity-pools update {POOL} --location=global \
             --project={project}"
        ),
        &response.json()?,
    )
}

/// The `gcloud` command that changes droidless's provider in place, before its flags. droidless
/// changes no provider it finds, so each drift's fix is this command with droidless's value.
/// Deleting the provider would not do: Google keeps a deleted provider 30 days, and its name cannot
/// be used meanwhile.
fn update_oidc(project: &str) -> String {
    format!(
        "gcloud iam workload-identity-pools providers update-oidc {PROVIDER} \
         --workload-identity-pool={POOL} --location=global --project={project}"
    )
}

/// The fix of a provider that serves this repository with another condition, or with none: set
/// the condition droidless would set.
fn update_fix(project: &str, repository: &str, id: u64) -> String {
    format!(
        "run {} --attribute-condition='{}', then run this again",
        update_oidc(project),
        condition(repository, id)
    )
}

/// Trusts an existing provider only when it is the one droidless would make: active, GitHub's
/// issuer, the two claims mapped, and the condition naming this repository and its ID. Anything
/// else is for a person to change.
fn check_serves(response: &Response, project: &str, repository: &str, id: u64) -> Result<()> {
    let answer = response.json()?;
    let thing = format!("provider {PROVIDER}");
    let update = update_oidc(project);
    gone(
        &thing,
        &format!(
            "gcloud iam workload-identity-pools providers undelete {PROVIDER} \
             --workload-identity-pool={POOL} --location=global --project={project}"
        ),
        &update,
        &answer,
    )?;
    let issuer = answer
        .pointer("/oidc/issuerUri")
        .and_then(serde_json::Value::as_str);
    if issuer != Some(ISSUER) {
        return Err(account_error(
            format!("the {thing} trusts another issuer"),
            &format!("run {update} --issuer-uri={ISSUER}, then run this again"),
        ));
    }
    let mapping = serde_json::json!({
        "google.subject": "assertion.sub",
        "attribute.repository": "assertion.repository",
    });
    if answer.get("attributeMapping") != Some(&mapping) {
        return Err(account_error(
            format!("the {thing} has another mapping of claims"),
            &format!(
                "run {update} --attribute-mapping=google.subject=assertion.sub,\
                 attribute.repository=assertion.repository, then run this again"
            ),
        ));
    }
    let found = answer
        .get("attributeCondition")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if found == condition(repository, id) {
        return Ok(());
    }
    let set_condition = update_fix(project, repository, id);
    if found.is_empty() {
        return Err(account_error(
            format!("the {thing} has no repository condition"),
            &set_condition,
        ));
    }
    if found == name_only(repository) {
        return Err(account_error(
            format!("the {thing} trusts {repository} by name only"),
            &set_condition,
        ));
    }
    let pinned = found
        .strip_prefix(name_only(repository).as_str())
        .and_then(|rest| rest.strip_prefix(ID_CLAUSE))
        .and_then(|rest| rest.strip_suffix('"'))
        .filter(|other_id| !other_id.is_empty() && other_id.chars().all(|c| c.is_ascii_digit()));
    if let Some(other_id) = pinned {
        return Err(account_error(
            format!("the {thing} trusts {repository} with repository ID {other_id}, not {id}"),
            &set_condition,
        ));
    }
    // The text between the first pair of quotes: the repository whatever follows it.
    let other = found
        .split_once('"')
        .and_then(|(_, rest)| rest.split_once('"'))
        .map_or(found, |(other, _)| other);
    if other == repository {
        return Err(account_error(
            format!("the {thing} trusts {repository} with another condition"),
            &set_condition,
        ));
    }
    Err(account_error(
        format!("the {thing} already serves {other}"),
        &format!(
            "use that repository, or move the trust to this one ({other} loses it): {set_condition}"
        ),
    ))
}

#[cfg(test)]
#[path = "federation_test.rs"]
mod tests;
