//! `droidless recovery …`: the app recovery actions of an app (D17).

use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::MAX_VERSION_CODE;
use droidless_play::generated::apprecovery;
use droidless_play::types::{
    AllUsers, AndroidSdks, AppVersionList, AppVersionRange, CancelAppRecoveryRequest,
    CreateDraftAppRecoveryRequest, DeployAppRecoveryRequest, Regions, RemoteInAppUpdate, Targeting,
};
use serde_json::{Value, json};

use crate::cli::{RecoveryChange, RecoveryCreate, RecoveryList};
use crate::context::Context;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// The most digits of a recovery action ID.
const MAX_ID_DIGITS: usize = 20;

/// The highest Android API level a recovery action can target.
const MAX_SDK_LEVEL: u32 = 100;

/// `text` as a whole number of at most `digits` digits with no leading zero, as a number.
fn whole(text: &str, digits: usize) -> Option<u64> {
    let fits = !text.is_empty()
        && text.len() <= digits
        && !text.starts_with('0')
        && text.bytes().all(|byte| byte.is_ascii_digit());
    if fits { text.parse().ok() } else { None }
}

/// `text` when it is a version code Play can have, so nothing else reaches a query.
fn version_code(text: &str) -> Result<u64> {
    whole(text, 10)
        .filter(|code| *code <= u64::from(MAX_VERSION_CODE))
        .ok_or_else(|| {
            Error::new(
                Stage::Usage,
                format!("{} is not a version code", quoted(text, MAX_SHOWN)),
            )
            .with_fix("use a whole number such as 12")
        })
}

/// The start and end of a `<start>-<end>` range of version codes.
fn range(text: &str) -> Result<(u64, u64)> {
    let refused = || {
        Error::new(
            Stage::Usage,
            format!(
                "{} is not a range of version codes",
                quoted(text, MAX_SHOWN)
            ),
        )
        .with_fix("write it as 10-14")
    };
    let (start, end) = text.split_once('-').ok_or_else(refused)?;
    match (version_code(start), version_code(end)) {
        (Ok(start), Ok(end)) if start <= end => Ok((start, end)),
        _ => Err(refused()),
    }
}

/// `code` when it is a two-letter upper-case region code.
fn region(code: &str) -> Result<&str> {
    if code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Ok(code);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not a region code", quoted(code, MAX_SHOWN)),
    )
    .with_fix("use two upper-case letters such as US"))
}

/// `level` when it is an Android API level from 1 to 100.
fn sdk_level(level: &str) -> Result<&str> {
    if whole(level, 3).is_some_and(|number| number <= u64::from(MAX_SDK_LEVEL)) {
        return Ok(level);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not an Android API level", quoted(level, MAX_SHOWN)),
    )
    .with_fix("use a number from 1 to 100, such as 30"))
}

/// `id` when it can be a recovery action ID, so no path of a call is built from anything else.
fn check(id: &str) -> Result<&str> {
    if whole(id, MAX_ID_DIGITS).is_some() {
        return Ok(id);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not a recovery action ID", quoted(id, MAX_SHOWN)),
    )
    .with_fix("pass the ID that droidless recovery list prints"))
}

/// One line of a list: the action, its status and when it was made.
fn line(action: &Value) -> String {
    let text = |key: &str| action.get(key).and_then(Value::as_str).unwrap_or(NONE);
    format!(
        "{}  {}  {}",
        text("appRecoveryId"),
        text("status"),
        text("createTime")
    )
}

/// `droidless recovery list`: the recovery actions that target a version code.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or version code, and in the `account`
/// stage when Google refuses the read.
pub(crate) fn list(context: &mut Context<'_>, args: &RecoveryList) -> Result<()> {
    let code = version_code(&args.version_code)?.to_string();
    let app = context.require_app()?.to_owned();
    let params = apprecovery::ListParams {
        version_code: Some(code),
    };
    let answer = context
        .play()?
        .call_value(apprecovery::list(&app, &params)?)?;
    let found = match answer.get("recoveryActions") {
        Some(Value::Array(actions)) => actions.clone(),
        _ => Vec::new(),
    };
    let human = if found.is_empty() {
        "No recovery actions found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context.ui.result(
        &human,
        &json!({"packageName": app, "recoveryActions": found}),
    )
}

/// The targeting of `args`, which names the versions one way.
fn targeting(args: &RecoveryCreate) -> Result<Targeting> {
    let mut targeting = Targeting::default();
    if let Some(text) = &args.range {
        let (start, end) = range(text)?;
        targeting.version_range = Some(AppVersionRange {
            version_code_start: Some(start.to_string()),
            version_code_end: Some(end.to_string()),
            ..AppVersionRange::default()
        });
    } else {
        let codes = args
            .versions
            .iter()
            .map(|code| version_code(code).map(|code| code.to_string()))
            .collect::<Result<Vec<_>>>()?;
        targeting.version_list = Some(AppVersionList {
            version_codes: Some(codes),
            ..AppVersionList::default()
        });
    }
    if !args.regions.is_empty() {
        let codes = args
            .regions
            .iter()
            .map(|code| region(code).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?;
        targeting.regions = Some(Regions {
            region_code: Some(codes),
            ..Regions::default()
        });
    }
    if !args.sdks.is_empty() {
        let levels = args
            .sdks
            .iter()
            .map(|level| sdk_level(level).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?;
        targeting.android_sdks = Some(AndroidSdks {
            sdk_levels: Some(levels),
            ..AndroidSdks::default()
        });
    }
    if args.all_users {
        targeting.all_users = Some(AllUsers {
            is_all_users_requested: Some(true),
            ..AllUsers::default()
        });
    }
    Ok(targeting)
}

/// `droidless recovery create`: drafts a remote in-app update for the versions given. The draft
/// reaches no user until it is deployed. Under `--dry-run` it prints the request and sends
/// nothing.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or for a version, range, region or API
/// level that does not fit, and in the `account` stage when Google refuses the draft.
pub(crate) fn create(context: &mut Context<'_>, args: &RecoveryCreate) -> Result<()> {
    let targeting = targeting(args)?;
    let app = context.require_app()?.to_owned();
    let body = CreateDraftAppRecoveryRequest {
        remote_in_app_update: Some(RemoteInAppUpdate {
            is_remote_in_app_update_requested: Some(true),
            ..RemoteInAppUpdate::default()
        }),
        targeting: Some(targeting),
        ..CreateDraftAppRecoveryRequest::default()
    };
    let call = apprecovery::create(&app, &body)?;
    if args.dry.dry_run {
        let shown = serde_json::to_value(&body).map_err(|_| unreadable())?;
        return context.ui.result(
            &format!("Would create a recovery action:\n{shown:#}"),
            &json!({
                "packageName": app,
                "action": "create",
                "changed": false,
                "dryRun": true,
                "body": shown,
            }),
        );
    }
    let made = context.play()?.call_value(call)?;
    let id = made
        .get("appRecoveryId")
        .and_then(Value::as_str)
        .unwrap_or(NONE);
    let status = made.get("status").and_then(Value::as_str).unwrap_or(NONE);
    context.ui.result(
        &format!("Created recovery action {id} ({status})."),
        &json!({
            "packageName": app,
            "action": "create",
            "changed": true,
            "dryRun": false,
            "recoveryAction": made,
        }),
    )
}

/// The error for a request that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "the recovery request could not be written as JSON",
    )
    .with_fix("report this as a bug")
}

/// What a command does to a recovery action.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    Deploy,
    Cancel,
}

impl Verb {
    fn name(self) -> &'static str {
        match self {
            Self::Deploy => "deploy",
            Self::Cancel => "cancel",
        }
    }

    fn done(self) -> &'static str {
        match self {
            Self::Deploy => "Deployed",
            Self::Cancel => "Canceled",
        }
    }
}

/// `droidless recovery deploy` and `cancel`: asks first. Under `--dry-run` it sends nothing.
fn change(context: &mut Context<'_>, args: &RecoveryChange, verb: Verb) -> Result<()> {
    let id = check(&args.id)?;
    let app = context.require_app()?.to_owned();
    let name = verb.name();
    let mut done = false;
    if !args.dry.dry_run {
        let question = match verb {
            Verb::Deploy => {
                format!("Deploy recovery action {id} to the users it targets? It cannot be undone.")
            }
            Verb::Cancel => format!("Cancel recovery action {id}?"),
        };
        if context.confirm(&question)? {
            let play = context.play()?;
            match verb {
                Verb::Deploy => {
                    play.call_value(apprecovery::deploy(
                        &app,
                        id,
                        &DeployAppRecoveryRequest::default(),
                    )?)?;
                }
                Verb::Cancel => {
                    play.call_value(apprecovery::cancel(
                        &app,
                        id,
                        &CancelAppRecoveryRequest::default(),
                    )?)?;
                }
            }
            done = true;
        }
    }
    let human = if done {
        format!("{} recovery action {id}.", verb.done())
    } else if args.dry.dry_run {
        format!("Would {name} recovery action {id} (not checked: Play has no read of one action).")
    } else {
        format!("Kept recovery action {id}.")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "recoveryActionId": id,
            "action": name,
            "changed": done,
            "dryRun": args.dry.dry_run,
        }),
    )
}

/// `droidless recovery deploy`: starts a drafted recovery action for the users it targets, after
/// a question.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or action ID, in the `input` stage when the
/// question cannot be asked, and in the `account` stage when Google refuses the deployment.
pub(crate) fn deploy(context: &mut Context<'_>, args: &RecoveryChange) -> Result<()> {
    change(context, args, Verb::Deploy)
}

/// `droidless recovery cancel`: cancels a recovery action, after a question.
///
/// # Errors
///
/// Fails as `deploy` does.
pub(crate) fn cancel(context: &mut Context<'_>, args: &RecoveryChange) -> Result<()> {
    change(context, args, Verb::Cancel)
}

#[cfg(test)]
#[path = "recovery_test.rs"]
mod tests;
