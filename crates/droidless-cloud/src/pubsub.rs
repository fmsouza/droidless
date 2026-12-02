//! Real-time developer notifications: the Pub/Sub topic Play publishes to, and Play's right to
//! publish there (D19). The Console half has no API; the command prints it.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_http::{Method, api_error};
use serde_json::{Map, Value, json};

use crate::plan::{CREATE, NONE, SERVICE_USAGE, check_project};
use crate::{Cloud, Step, account_error};

/// The account Play sends real-time developer notifications as.
pub const PLAY_NOTIFIER: &str =
    "serviceAccount:google-play-developer-notifications@system.gserviceaccount.com";
/// The role that lets Play publish to the topic.
pub const PUBLISHER_ROLE: &str = "roles/pubsub.publisher";

const PUBSUB: &str = "https://pubsub.googleapis.com/v1";
const PUBSUB_API: &str = "pubsub.googleapis.com";
const AREA: &str = "notifications";
const ENABLE: &str = "enable";
const GRANT: &str = "grant";
const MANUAL: &str = "manual";
const CONFLICT: u16 = 409;
/// How much of a typed topic name an error shows.
const MAX_SHOWN: usize = 60;

/// The topic to set up: `projects/<project>/topics/<topic>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notifications {
    pub project: String,
    pub topic: String,
}

impl Notifications {
    /// The topic's full name, as Play Console asks for it.
    #[must_use]
    pub fn topic_name(&self) -> String {
        format!("projects/{}/topics/{}", self.project, self.topic)
    }

    /// Refuses a project ID or a topic name that Google would refuse, or that could change a
    /// request's path or a shell command: Pub/Sub's rule, `^[A-Za-z][A-Za-z0-9._~+%-]{2,254}$`
    /// and not starting `goog`.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage.
    pub fn check(&self) -> Result<()> {
        check_project(&self.project)?;
        let topic = &self.topic;
        let length = topic.chars().count();
        let starts_with_letter = topic
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        let allowed = topic
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._~+%-".contains(c));
        if !starts_with_letter
            || !(3..=255).contains(&length)
            || !allowed
            || topic.starts_with("goog")
        {
            return Err(Error::new(
                Stage::Usage,
                format!("{} is not a Pub/Sub topic name", quoted(topic, MAX_SHOWN)),
            )
            .with_fix(
                "start with a letter, 3 to 255 characters, not goog at the start, and only \
                 letters, digits and . _ ~ + % -",
            ));
        }
        Ok(())
    }

    fn api_step(&self) -> String {
        format!("API {PUBSUB_API} in {}", self.project)
    }

    fn topic_step(&self) -> String {
        format!("topic {}", self.topic_name())
    }

    fn url(&self) -> String {
        format!("{PUBSUB}/{}", self.topic_name())
    }

    fn service_url(&self) -> String {
        format!(
            "{SERVICE_USAGE}/projects/{}/services/{PUBSUB_API}",
            self.project
        )
    }
}

fn grant_subject() -> String {
    format!("{PUBLISHER_ROLE} on the topic for {PLAY_NOTIFIER}")
}

fn step(action: &'static str, subject: String, details: &str, checked: bool) -> Step {
    Step {
        area: AREA,
        action,
        subject,
        details: details.to_string(),
        web: false,
        checked,
    }
}

/// Whether `policy` already lets Play publish: an unconditional publisher binding names it.
fn grants_play(policy: &Value) -> bool {
    bindings(policy).iter().any(|binding| {
        is_publisher(binding)
            && binding
                .get("members")
                .and_then(Value::as_array)
                .is_some_and(|members| members.iter().any(|member| member == PLAY_NOTIFIER))
    })
}

fn bindings(policy: &Value) -> &[Value] {
    policy
        .get("bindings")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

/// A binding of the publisher role with no condition.
fn is_publisher(binding: &Value) -> bool {
    binding.get("role").and_then(Value::as_str) == Some(PUBLISHER_ROLE)
        && binding.get("condition").is_none()
}

/// `policy` with Play added: to the publisher binding when there is one, else in a new one. The
/// rest, its `etag` among it, is kept as Google sent it.
fn with_play(policy: Value) -> Value {
    let mut fields = match policy {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    let bindings = fields.entry("bindings").or_insert_with(|| json!([]));
    if !bindings.is_array() {
        *bindings = json!([]);
    }
    if let Some(list) = bindings.as_array_mut() {
        match list
            .iter_mut()
            .find(|binding| is_publisher(binding))
            .and_then(Value::as_object_mut)
        {
            Some(publisher) => {
                let members = publisher.entry("members").or_insert_with(|| json!([]));
                if !members.is_array() {
                    *members = json!([]);
                }
                if let Some(members) = members.as_array_mut() {
                    members.push(PLAY_NOTIFIER.into());
                }
            }
            None => list.push(json!({"role": PUBLISHER_ROLE, "members": [PLAY_NOTIFIER]})),
        }
    }
    Value::Object(fields)
}

impl Cloud {
    /// What `notifications setup` would change. It only reads: the API, then the topic, then its
    /// policy, each only when the one before lets it be read.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage for a name Google would refuse, and in the `account` stage when
    /// Google refuses a read.
    pub fn notifications_plan(&self, request: &Notifications) -> Result<Vec<Step>> {
        request.check()?;
        let on = self.pubsub_on(request)?;
        let mut steps = vec![step(
            if on { NONE } else { ENABLE },
            request.api_step(),
            if on { "enabled already" } else { "" },
            true,
        )];
        let topic_there = on && self.read(&request.url())?.is_some();
        steps.push(step(
            if topic_there { NONE } else { CREATE },
            request.topic_step(),
            if topic_there { "exists already" } else { "" },
            on,
        ));
        let granted = topic_there && grants_play(&self.topic_policy(request, false)?);
        steps.push(step(
            if granted { NONE } else { GRANT },
            grant_subject(),
            if granted { "granted already" } else { "" },
            topic_there,
        ));
        Ok(steps)
    }

    /// Sets the topic up: enables Pub/Sub, creates the topic (409, there already, is fine) and
    /// grants Play the publisher role with the policy's `etag`. It returns every step as it
    /// went: `none` for what was there.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage for a name Google would refuse, and in the `account` stage when
    /// Google refuses a step or the topic's policy changed while droidless edited it.
    pub fn notifications_apply(&self, request: &Notifications) -> Result<Vec<Step>> {
        request.check()?;
        let mut steps = Vec::new();
        if self.pubsub_on(request)? {
            steps.push(step(NONE, request.api_step(), "enabled already", true));
        } else {
            let started = self.call(
                Method::Post,
                &format!("{}:enable", request.service_url()),
                Some(json!({})),
            )?;
            self.finish(SERVICE_USAGE, &started, &request.api_step())?;
            steps.push(step(ENABLE, request.api_step(), "", true));
        }

        let (sent, answer) = self.attempt(Method::Put, &request.url(), Some(json!({})), false)?;
        let created = answer.ok();
        if created {
            steps.push(step(CREATE, request.topic_step(), "", true));
        } else if answer.status == CONFLICT {
            steps.push(step(NONE, request.topic_step(), "exists already", true));
        } else {
            return Err(api_error(&sent, &answer));
        }

        // A topic just made may not be seen by IAM at once.
        let policy = self.topic_policy(request, created)?;
        if grants_play(&policy) {
            steps.push(step(NONE, grant_subject(), "granted already", true));
            return Ok(steps);
        }
        let (sent, answer) = self.attempt(
            Method::Post,
            &format!("{}:setIamPolicy", request.url()),
            Some(json!({ "policy": with_play(policy) })),
            false,
        )?;
        if answer.status == CONFLICT {
            return Err(account_error(
                "the topic's policy changed while droidless edited it",
                "run droidless notifications setup again",
            ));
        }
        if !answer.ok() {
            return Err(api_error(&sent, &answer));
        }
        steps.push(step(GRANT, grant_subject(), "", true));
        Ok(steps)
    }

    /// Whether the project has Pub/Sub on.
    fn pubsub_on(&self, request: &Notifications) -> Result<bool> {
        Ok(self
            .read(&request.service_url())?
            .map(|answer| answer.json())
            .transpose()?
            .is_some_and(|service| service.get("state").and_then(Value::as_str) == Some("ENABLED")))
    }

    /// The topic's IAM policy. Pub/Sub reads it with a `GET`.
    fn topic_policy(&self, request: &Notifications, settling: bool) -> Result<Value> {
        let (sent, answer) = self.attempt(
            Method::Get,
            &format!("{}:getIamPolicy", request.url()),
            None,
            settling,
        )?;
        if !answer.ok() {
            return Err(api_error(&sent, &answer));
        }
        answer.json()
    }
}

/// Every step as a `gcloud` command, for a person with no Cloud login for droidless to use. The
/// names are not checked here: `Notifications::check` comes first.
#[must_use]
pub fn notifications_by_hand(request: &Notifications) -> Vec<Step> {
    let (project, topic) = (&request.project, &request.topic);
    vec![
        step(
            MANUAL,
            request.api_step(),
            &format!("gcloud services enable {PUBSUB_API} --project {project}"),
            false,
        ),
        step(
            MANUAL,
            request.topic_step(),
            &format!("gcloud pubsub topics create {topic} --project {project}"),
            false,
        ),
        step(
            MANUAL,
            grant_subject(),
            &format!(
                "gcloud pubsub topics add-iam-policy-binding {topic} --project {project} \
                 --member {PLAY_NOTIFIER} --role {PUBLISHER_ROLE}"
            ),
            false,
        ),
    ]
}

#[cfg(test)]
#[path = "pubsub_test.rs"]
mod tests;
