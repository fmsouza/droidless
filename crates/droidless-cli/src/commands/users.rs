//! `droidless users …`: the people with access to the developer account.

use std::time::SystemTime;

use droidless_console::{
    APP_PERMISSIONS, Console, Invitation, InviteAccount, Operation, app_id, write_verified,
};
use droidless_core::{Error, Result, Stage, parse_date, parse_rfc3339, quoted, rfc3339};
use droidless_play::generated::grants;
use droidless_play::generated::users;
use droidless_play::generated::users::PatchParams;
use droidless_play::types::{
    Grant, GrantAppLevelPermissions, User, UserDeveloperAccountPermissions,
};
use droidless_play::{PAGE_LIMIT, Play};
use droidless_store::provision::{grant_app_checklist, invite_checklist};
use serde_json::json;

use super::address;
use crate::cli::{
    GrantsRemoveArgs, GrantsSetArgs, UserEmail, UsersInviteArgs, UsersRemoveArgs, UsersUpdateArgs,
};
use crate::context::Context;

/// How much of a typed value an error or a question shows.
const MAX_SHOWN: usize = 60;

/// The most digits of a developer ID.
const MAX_DIGITS: usize = 32;

/// What `list` and `show` print for a user without an access state.
const NO_STATE: &str = "-";

/// The developer account the command is for: its ID, which is only digits, so that it cannot move
/// the path of a call.
///
/// # Errors
///
/// Fails in the `usage` stage when no developer is given or the one given is not a number.
pub(super) fn developer_id<'a>(context: &'a Context<'_>) -> Result<&'a str> {
    let id = context.require_developer()?;
    if id.is_empty() || id.len() > MAX_DIGITS || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::new(
            Stage::Usage,
            format!("{} is not a developer ID", quoted(id, MAX_SHOWN)),
        )
        .with_fix("pass the number in your Play Console URL, after /developers/"));
    }
    Ok(id)
}

/// `given`, each checked against `values` without case, as the spelling `values` has, without
/// repeats, in the order given. A value ending `_UNSPECIFIED` is not one Google takes.
///
/// # Errors
///
/// Fails in the `usage` stage naming the first permission that is not in `values`; its fix points
/// at `help`, the command whose help lists them.
pub(super) fn permissions(given: &[String], values: &[&str], help: &str) -> Result<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    for permission in given {
        let known = values
            .iter()
            .filter(|value| !value.ends_with("_UNSPECIFIED"))
            .find(|value| value.eq_ignore_ascii_case(permission))
            .ok_or_else(|| {
                Error::new(
                    Stage::Usage,
                    format!(
                        "{} is not a permission Google knows",
                        quoted(permission, MAX_SHOWN)
                    ),
                )
                .with_fix(format!("see {help}"))
            })?;
        if !found.iter().any(|have| have == known) {
            found.push((*known).to_owned());
        }
    }
    Ok(found)
}

/// The permissions Google lists for a user of the developer account.
fn known(given: &[String]) -> Result<Vec<String>> {
    permissions(
        given,
        UserDeveloperAccountPermissions::VALUES,
        "droidless users --help",
    )
}

/// The address a user typed, or the usage error that says what an address is.
fn email(text: &str) -> Result<&str> {
    address(text, || {
        Error::new(
            Stage::Usage,
            format!("{} is not an email address", quoted(text, MAX_SHOWN)),
        )
        .with_fix("pass one address, such as a@example.com")
    })
}

/// The day the user typed as the time their access ends.
fn expiry(text: &str) -> Result<String> {
    let day: SystemTime = parse_date(text).ok_or_else(|| {
        Error::new(
            Stage::Usage,
            format!("{} is not a date", quoted(text, MAX_SHOWN)),
        )
        .with_fix("write the day as YYYY-MM-DD, such as 2027-01-31")
    })?;
    Ok(rfc3339(day))
}

/// `permissions` as the wire enum.
fn wire(permissions: &[String]) -> Vec<UserDeveloperAccountPermissions> {
    permissions
        .iter()
        .map(|permission| UserDeveloperAccountPermissions::parse(permission))
        .collect()
}

/// The name of a user: `developers/<id>/users/<email>`.
fn name(developer: &str, email: &str) -> String {
    format!("developers/{developer}/users/{email}")
}

/// The name of `user`, which `find` found by `typed`: it holds the address in the spelling Google
/// returned, as Google may compare the path's address with case.
fn found_name(developer: &str, user: &User, typed: &str) -> String {
    name(developer, user.email.as_deref().unwrap_or(typed))
}

/// Whether Google's `current` expiry and `until` name the same instant; as text when Google's value
/// does not parse (Google may write `…00.000Z` for `…00Z`).
fn same_expiry(current: Option<&str>, until: &str) -> bool {
    match (current, parse_rfc3339(until)) {
        (Some(current), Some(until_time)) => parse_rfc3339(current)
            .map_or(current == until, |current_time| current_time == until_time),
        _ => false,
    }
}

/// Every user of the developer account.
fn all(play: &Play, developer: &str) -> Result<Vec<User>> {
    let call = users::list(
        &format!("developers/{developer}"),
        &users::ListParams::default(),
    )?;
    let pages = play.all(call, PAGE_LIMIT)?;
    Ok(pages
        .into_iter()
        .flat_map(|page| page.users.unwrap_or_default())
        .collect())
}

/// The user with `email`, compared without case, if there is one.
fn find_user(play: &Play, developer: &str, email: &str) -> Result<Option<User>> {
    Ok(all(play, developer)?.into_iter().find(|user| {
        user.email
            .as_deref()
            .is_some_and(|found| found.eq_ignore_ascii_case(email))
    }))
}

/// The user with `email`, compared without case.
fn find(play: &Play, developer: &str, email: &str) -> Result<User> {
    find_user(play, developer, email)?.ok_or_else(|| {
        Error::new(
            Stage::Account,
            format!(
                "{} has no access to developer {developer}",
                quoted(email, MAX_SHOWN)
            ),
        )
        .with_fix("invite them with droidless users invite")
    })
}

/// The access state of `user`, as Google names it.
fn state(user: &User) -> &str {
    user.access_state
        .as_ref()
        .map_or(NO_STATE, |state| state.as_str())
}

/// The permissions of `user`, as Google names them.
fn held(user: &User) -> Vec<String> {
    user.developer_account_permissions
        .iter()
        .flatten()
        .map(|permission| permission.as_str().to_owned())
        .collect()
}

/// `droidless users list`: every user of the developer account, over all pages.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer, and in the `account` stage when Google
/// refuses the list.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let found = all(&context.play()?, &developer)?;
    let human = if found.is_empty() {
        "No users have access to this developer account.".to_owned()
    } else {
        found
            .iter()
            .map(|user| {
                format!(
                    "{}  {}",
                    user.email.as_deref().unwrap_or(NO_STATE),
                    state(user)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    context
        .ui
        .result(&human, &json!({ "developer": developer, "users": found }))
}

/// `droidless users show`: one user, as the list has them.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer or with something other than an address,
/// and in the `account` stage when Google refuses the list or the user has no access.
pub(crate) fn show(context: &mut Context<'_>, args: &UserEmail) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let address = email(&args.email)?;
    let user = find(&context.play()?, &developer, address)?;
    let mut lines = vec![
        user.email.clone().unwrap_or_else(|| address.to_owned()),
        format!("  access       {}", state(&user)),
    ];
    if let Some(until) = &user.expiration_time {
        lines.push(format!("  expires      {until}"));
    }
    for permission in held(&user) {
        lines.push(format!("  permission   {permission}"));
    }
    context.ui.result(&lines.join("\n"), &user)
}

/// `droidless users invite`: gives the address access, with the permissions and the expiry given;
/// under `--dry-run` it prints what it would send. With `--service-account`, it invites the API
/// account through Play Console instead (see [`invite_api_account`]).
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer, with something other than an address,
/// with a permission Google does not know or a date that is not `YYYY-MM-DD`, and in the
/// `account` stage when Google refuses the invitation; with `--service-account`, as
/// [`invite_api_account`] does.
pub(crate) fn invite(context: &mut Context<'_>, args: &UsersInviteArgs) -> Result<()> {
    let Some(typed) = &args.email else {
        return invite_api_account(context, args.dry.dry_run);
    };
    let developer = developer_id(context)?.to_owned();
    let address = email(typed)?;
    let wanted = known(&args.permissions)?;
    let body = User {
        email: Some(address.to_owned()),
        developer_account_permissions: (!wanted.is_empty()).then(|| wire(&wanted)),
        expiration_time: args.expires.as_deref().map(expiry).transpose()?,
        ..User::default()
    };
    let call = users::create(&format!("developers/{developer}"), &body)?;
    let dry_run = args.dry.dry_run;
    let report = |context: &mut Context<'_>, human: &str, changed: bool, user: &User| {
        context.ui.result(
            human,
            &json!({
                "developer": developer,
                "email": address,
                "changed": changed,
                "dryRun": dry_run,
                "user": user,
            }),
        )
    };
    if dry_run {
        return report(
            context,
            &format!("Would invite {address} to developer {developer}."),
            false,
            &body,
        );
    }
    let invited = context.play()?.call(call)?;
    report(
        context,
        &format!("Invited {address} to developer {developer}."),
        true,
        &invited,
    )
}

/// What [`invite_through_console`] found or did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WebInvite {
    /// The users read already lists the account for the app: nothing was sent.
    Already,
    /// The users read lists the account with account-wide permissions and no app permissions for
    /// the app: taken to cover it, nothing was sent ([`account_wide_note`]).
    AccountWide,
    /// The users read lists the account with no permissions for the app: the invite form only
    /// invites new users, so nothing was sent; the app is added by hand ([`without_the_app`]).
    WithoutTheApp,
    /// A dry run: the account is not listed for the app, and nothing was sent.
    Would,
    /// The invitation was sent and read back.
    Sent,
}

/// The address of the API credential's service account: the key's `client_email`, or the
/// account a workload identity acts as. Never from argv (golden rule 6).
///
/// # Errors
///
/// Fails as the credential does, and in the `account` stage when the credential acts as no
/// service account (a workload identity file without impersonation).
pub(crate) fn api_account_email(context: &Context<'_>) -> Result<String> {
    let identity = context.api()?.identity();
    address(&identity.identity, || {
        Error::new(
            Stage::Account,
            "the API credential acts as no service account, so there is no address to invite",
        )
        .with_fix(
            "import a service account key with droidless auth service-account import, or use a \
             workload identity file that impersonates a service account",
        )
    })?;
    Ok(identity.identity)
}

/// Invites `email` to the app `package` through `console`'s invite form, with the app-level
/// permissions of [`APP_PERMISSIONS`], and reads it back; nothing is sent when the Console's users
/// read already lists the account (for the app, with account-wide permissions, or without the
/// app: the form only invites new users), or under `dry_run`; the caller says which.
///
/// # Errors
///
/// Fails in the `account` stage when the developer has no app `package`; in the `web` stage on a
/// control or dialog droidless does not know (exit 25) and when the read-back does not list the
/// account for the app (exit 26).
pub(crate) fn invite_through_console(
    console: &mut dyn Console,
    email: &str,
    package: &str,
    dry_run: bool,
) -> Result<WebInvite> {
    let app = app_id(console, package)?;
    let op = InviteAccount::new(email, package);
    match op.read(console, &app)? {
        Invitation::ListedForTheApp => return Ok(WebInvite::Already),
        Invitation::ListedAccountWide => return Ok(WebInvite::AccountWide),
        Invitation::ListedWithoutTheApp => return Ok(WebInvite::WithoutTheApp),
        Invitation::NotListed => {}
    }
    if dry_run {
        return Ok(WebInvite::Would);
    }
    write_verified(&op, console, &app, &Invitation::ListedForTheApp)?;
    Ok(WebInvite::Sent)
}

/// What is said when the account is listed with account-wide permissions: nothing is sent.
pub(crate) fn account_wide_note(email: &str, package: &str) -> String {
    format!(
        "{email} is listed with account-wide permissions, taken to cover {package}; nothing was sent. \
         The API calls prove it: droidless api POST /androidpublisher/v3/applications/{package}/edits answers 200 once it works."
    )
}

/// The refusal when the account is listed without permissions for the app (exit 24): the invite
/// form only invites new users, so the fix is the checklist that adds the app by hand.
pub(crate) fn without_the_app(developer: &str, email: &str, package: &str) -> Error {
    Error::new(
        Stage::WebSession,
        format!(
            "{email} is listed without permissions for {package} on developer {developer}, and the invite form only invites new users"
        ),
    )
    .with_fix(grant_app_checklist(Some(developer), email, package).instructions())
}

/// `droidless users invite --service-account`: invites the API account, its address read from
/// the credential, to the app of `--app` through Play Console, with [`APP_PERMISSIONS`]. Nothing
/// is sent when the account is already listed for the app, or with account-wide permissions (a
/// note says so); `--dry-run` reads only.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer or app; as [`api_account_email`] does;
/// in the `web` stage with the step's checklist without a session, and when the account is
/// listed without permissions for the app (exit 24); and as [`invite_through_console`] does.
fn invite_api_account(context: &mut Context<'_>, dry_run: bool) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let package = context.require_app()?.to_owned();
    let address = api_account_email(context)?;
    let step = invite_checklist(Some(&developer));
    let mut console = context.console(&step)?;
    let found = invite_through_console(&mut *console, &address, &package, dry_run)?;
    let human = match found {
        WebInvite::Already => {
            format!("{address} already has access to {package} in Play Console; nothing was sent.")
        }
        WebInvite::AccountWide => {
            context
                .ui
                .message(&format!("Note: {}", account_wide_note(&address, &package)));
            format!("Nothing was sent to {address}.")
        }
        WebInvite::WithoutTheApp => return Err(without_the_app(&developer, &address, &package)),
        WebInvite::Would => format!(
            "Would invite {address} to {package} through Play Console, with: {}.",
            APP_PERMISSIONS.join(", ")
        ),
        WebInvite::Sent => format!("Invited {address} to {package} through Play Console."),
    };
    context.ui.result(
        &human,
        &json!({
            "developer": developer,
            "email": address,
            "packageName": package,
            "permissions": APP_PERMISSIONS,
            "changed": found == WebInvite::Sent,
            "dryRun": dry_run,
        }),
    )
}

/// `droidless users update`: sets the permissions and the expiry given, sending only what differs
/// from what the user has. It asks before it drops a permission.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer, with something other than an address, a
/// permission Google does not know, a date that is not `YYYY-MM-DD`, or nothing to change; in the
/// `input` stage when the question cannot be asked; and in the `account` stage when Google
/// refuses the list or the change, or the user has no access.
pub(crate) fn update(context: &mut Context<'_>, args: &UsersUpdateArgs) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let address = email(&args.email)?.to_owned();
    let wanted = known(&args.permissions)?;
    let until = args.expires.as_deref().map(expiry).transpose()?;
    if wanted.is_empty() && until.is_none() {
        return Err(Error::new(Stage::Usage, "there is nothing to change")
            .with_fix("pass --permission, --expires, or both"));
    }
    let play = context.play()?;
    let current = find(&play, &developer, &address)?;
    let has = held(&current);
    let set_permissions = !wanted.is_empty() && !same_set(&wanted, &has);
    let set_expiry = until
        .as_ref()
        .is_some_and(|until| !same_expiry(current.expiration_time.as_deref(), until));
    let mut mask = Vec::new();
    if set_permissions {
        mask.push("developerAccountPermissions");
    }
    if set_expiry {
        mask.push("expirationTime");
    }
    let body = User {
        developer_account_permissions: set_permissions.then(|| wire(&wanted)),
        expiration_time: if set_expiry { until } else { None },
        ..User::default()
    };
    let report = |context: &mut Context<'_>, human: &str, changed: bool, user: &User| {
        context.ui.result(
            human,
            &json!({
                "developer": developer,
                "email": address,
                "changed": changed,
                "dryRun": args.dry.dry_run,
                "user": user,
            }),
        )
    };
    if mask.is_empty() {
        return report(
            context,
            &format!("{address} already has what you asked for."),
            false,
            &current,
        );
    }
    if args.dry.dry_run {
        return report(
            context,
            &format!("Would update {address}: {}.", mask.join(", ")),
            false,
            &body,
        );
    }
    let dropped: Vec<&String> = if set_permissions {
        has.iter()
            .filter(|permission| !wanted.contains(permission))
            .collect()
    } else {
        Vec::new()
    };
    if !dropped.is_empty() {
        let list = dropped
            .iter()
            .map(|permission| permission.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let question = format!("Remove {list} from {}?", quoted(&address, MAX_SHOWN));
        if !context.confirm(&question)? {
            return report(
                context,
                &format!("Kept the access of {address}."),
                false,
                &current,
            );
        }
    }
    let params = PatchParams {
        update_mask: Some(mask.join(",")),
    };
    let user_name = found_name(&developer, &current, &address);
    let updated = play.call(users::patch(&user_name, &body, &params)?)?;
    report(context, &format!("Updated {address}."), true, &updated)
}

/// Whether `a` and `b` hold the same values, in any order.
fn same_set(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|value| b.contains(value))
}

/// `droidless users remove`: takes away the user's access, after a question. The user list is
/// read first, also under `--dry-run` or when the user declines; nothing is deleted then.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer or with something other than an address,
/// in the `input` stage when the question cannot be asked, and in the `account` stage when Google
/// refuses the read of the user list or the removal.
pub(crate) fn remove(context: &mut Context<'_>, args: &UsersRemoveArgs) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let address = email(&args.email)?.to_owned();
    // Validates the address as a path segment before anything is read.
    users::delete(&name(&developer, &address))?;
    let dry_run = args.dry.dry_run;
    let play = context.play()?;
    let Some(user) = find_user(&play, &developer, &address)? else {
        return context.ui.result(
            &format!("{address} has no access to developer {developer}; nothing to remove."),
            &json!({
                "developer": developer,
                "email": address,
                "changed": false,
                "dryRun": dry_run,
            }),
        );
    };
    let removed = if dry_run {
        false
    } else {
        let question = format!(
            "Remove {} from developer {developer}? They lose access to every app.",
            quoted(&address, MAX_SHOWN)
        );
        if context.confirm(&question)? {
            let call = users::delete(&found_name(&developer, &user, &address))?;
            play.call(call)?;
            true
        } else {
            false
        }
    };
    let human = if removed {
        format!("Removed {address} from developer {developer}.")
    } else if dry_run {
        format!("Would remove {address} from developer {developer}.")
    } else {
        format!("Kept the access of {address}.")
    };
    context.ui.result(
        &human,
        &json!({
            "developer": developer,
            "email": address,
            "changed": removed,
            "dryRun": dry_run,
        }),
    )
}

/// The grant of `user` for `package`, if it has one.
fn grant_for<'a>(user: &'a User, package: &str) -> Option<&'a Grant> {
    user.grants
        .iter()
        .flatten()
        .find(|grant| grant.package_name.as_deref() == Some(package))
}

/// The app-level permissions of `grant`, as Google names them.
fn held_for_app(grant: &Grant) -> Vec<String> {
    grant
        .app_level_permissions
        .iter()
        .flatten()
        .map(|permission| permission.as_str().to_owned())
        .collect()
}

/// `droidless users grants set`: sets the permissions a user has for the app, creating the grant
/// when there is none and sending nothing when it already matches. It asks before it drops a
/// permission; nothing is sent under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer or app, with something other than an
/// address or a permission Google does not know; in the `input` stage when the question cannot be
/// asked; and in the `account` stage when Google refuses the list or the change, or the user has
/// no access to the developer.
pub(crate) fn grants_set(context: &mut Context<'_>, args: &GrantsSetArgs) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let package = context.require_app()?.to_owned();
    let address = email(&args.email)?.to_owned();
    let wanted = permissions(
        &args.permissions,
        GrantAppLevelPermissions::VALUES,
        "droidless users grants --help",
    )?;
    let dry_run = args.dry.dry_run;
    let play = context.play()?;
    let user = find(&play, &developer, &address)?;
    let current = grant_for(&user, &package).map(held_for_app);
    let report = |context: &mut Context<'_>, human: &str, changed: bool, shown: &[String]| {
        context.ui.result(
            human,
            &json!({
                "developer": developer,
                "email": address,
                "packageName": package,
                "appLevelPermissions": shown,
                "changed": changed,
                "dryRun": dry_run,
            }),
        )
    };
    if let Some(has) = &current
        && same_set(&wanted, has)
    {
        return report(
            context,
            &format!("{address} already has what you asked for on {package}."),
            false,
            has,
        );
    }
    if dry_run {
        return report(
            context,
            &format!("Would set the permissions of {address} on {package}."),
            false,
            &wanted,
        );
    }
    let user_name = found_name(&developer, &user, &address);
    let wire: Vec<GrantAppLevelPermissions> = wanted
        .iter()
        .map(|permission| GrantAppLevelPermissions::parse(permission))
        .collect();
    let Some(has) = current else {
        let body = Grant {
            package_name: Some(package.clone()),
            app_level_permissions: Some(wire),
            ..Grant::default()
        };
        play.call(grants::create(&user_name, &body)?)?;
        return report(
            context,
            &format!("Gave {address} access to {package}."),
            true,
            &wanted,
        );
    };
    let dropped: Vec<&str> = has
        .iter()
        .filter(|permission| !wanted.contains(permission))
        .map(String::as_str)
        .collect();
    if !dropped.is_empty() {
        let question = format!(
            "Remove {} from {} for {}?",
            dropped.join(", "),
            quoted(&address, MAX_SHOWN),
            quoted(&package, MAX_SHOWN)
        );
        if !context.confirm(&question)? {
            return report(
                context,
                &format!("Kept the access of {address} to {package}."),
                false,
                &has,
            );
        }
    }
    let body = Grant {
        app_level_permissions: Some(wire),
        ..Grant::default()
    };
    let params = grants::PatchParams {
        update_mask: Some("appLevelPermissions".to_owned()),
    };
    play.call(grants::patch(
        &format!("{user_name}/grants/{package}"),
        &body,
        &params,
    )?)?;
    report(
        context,
        &format!("Updated the access of {address} to {package}."),
        true,
        &wanted,
    )
}

/// `droidless users grants remove`: takes away a user's access to the app, after a question;
/// nothing is sent under `--dry-run`, when the user declines or has no grant for the app.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid developer or app or with something other than an
/// address, in the `input` stage when the question cannot be asked, and in the `account` stage
/// when Google refuses the list or the removal, or the user has no access to the developer.
pub(crate) fn grants_remove(context: &mut Context<'_>, args: &GrantsRemoveArgs) -> Result<()> {
    let developer = developer_id(context)?.to_owned();
    let package = context.require_app()?.to_owned();
    let address = email(&args.email)?.to_owned();
    let dry_run = args.dry.dry_run;
    let play = context.play()?;
    let user = find(&play, &developer, &address)?;
    let has_grant = grant_for(&user, &package).is_some();
    let user_name = found_name(&developer, &user, &address);
    let call = grants::delete(&format!("{user_name}/grants/{package}"))?;
    let removed = if has_grant && !dry_run {
        let question = format!(
            "Remove {}'s access to {}?",
            quoted(&address, MAX_SHOWN),
            quoted(&package, MAX_SHOWN)
        );
        if context.confirm(&question)? {
            play.call(call)?;
            true
        } else {
            false
        }
    } else {
        false
    };
    let human = if removed {
        format!("Removed the access of {address} to {package}.")
    } else if !has_grant {
        format!("{address} has no access to {package}.")
    } else if dry_run {
        format!("Would remove the access of {address} to {package}.")
    } else {
        format!("Kept the access of {address} to {package}.")
    };
    context.ui.result(
        &human,
        &json!({
            "developer": developer,
            "email": address,
            "packageName": package,
            "changed": removed,
            "dryRun": dry_run,
        }),
    )
}

#[cfg(test)]
#[path = "users_test.rs"]
mod tests;
