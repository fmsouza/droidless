//! `droidless purchases …`: a buyer's purchase, found by the purchase token that comes in on
//! standard input and is held as a `Secret` (D14, D15).

use droidless_core::{Error, Result, Secret, Stage, quoted};
use droidless_play::generated::purchases::{products, productsv2, subscriptions, subscriptionsv2};
use droidless_play::redacted;
use droidless_play::types::{
    DeferSubscriptionPurchaseRequest, DeferralContext, ProductPurchasesAcknowledgeRequest,
    RevocationContext, RevocationContextFullRefund, RevocationContextProratedRefund,
    RevokeSubscriptionPurchaseRequest, SubscriptionPurchasesAcknowledgeRequest,
};
use serde_json::{Value, json};

use super::catalog::{self, Kind};
use crate::cli::{
    AcknowledgeProduct, AcknowledgeSubscription, PurchaseConsume, PurchaseDefer, PurchaseRevoke,
};
use crate::context::Context;

/// The longest purchase token droidless takes.
const MAX_TOKEN: usize = 4096;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// What a 403 of an order, a purchase or a voided purchase needs added to its fix.
const FINANCIAL: &str =
    "the service account needs View financial data in Play Console › Users and permissions";

/// `error` with the permission these calls need named in its fix when Google answered 403.
pub(super) fn financial(error: Error) -> Error {
    if error.status() != Some(403) {
        return error;
    }
    let fix = match error.fix() {
        Some(fix) => format!("{fix}; {FINANCIAL}"),
        None => FINANCIAL.to_owned(),
    };
    Error::new(error.stage(), error.cause())
        .with_fix(fix)
        .with_status(403)
}

/// The purchase token on standard input, trimmed. At most [`MAX_TOKEN`] bytes of it, and one
/// byte more is read to tell a longer input from one that fits.
///
/// # Errors
///
/// Fails in the `usage` stage when standard input is a terminal, holds no token or holds more
/// than 4096 bytes, and in the `input` stage when it cannot be read.
pub(super) fn purchase_token(context: &mut Context<'_>) -> Result<Secret> {
    if context.settings.interaction.terminal {
        return Err(Error::new(
            Stage::Usage,
            "droidless reads the purchase token from standard input, which is a terminal",
        )
        .with_fix("pipe it in: droidless purchases show product < token.txt"));
    }
    let bytes = context.read_input_up_to(MAX_TOKEN as u64 + 1)?;
    let token = bytes.trim_ascii();
    if token.is_empty() {
        return Err(
            Error::new(Stage::Usage, "there is no purchase token on standard input")
                .with_fix("pipe the token into droidless"),
        );
    }
    if token.len() > MAX_TOKEN {
        return Err(Error::new(
            Stage::Usage,
            "the purchase token on standard input is longer than 4096 bytes",
        )
        .with_fix("pipe the token alone"));
    }
    Ok(Secret::new(token.to_vec()))
}

/// What a command that changes a purchase did, in the words of its lines.
struct Act {
    verb: &'static str,
    past: &'static str,
    /// What it is done to: `the purchase of product coins`.
    subject: String,
    dry_run: bool,
}

/// The result of an [`Act`]: nothing changed under `--dry-run` or a `no`.
fn finish(
    context: &mut Context<'_>,
    app: &str,
    act: &Act,
    changed: bool,
    response: Option<Value>,
) -> Result<()> {
    let human = if changed {
        format!("{} {}.", act.past, act.subject)
    } else if act.dry_run {
        format!("Would {} {}.", act.verb, act.subject)
    } else {
        format!("Kept {}.", act.subject)
    };
    let mut document = json!({
        "packageName": app,
        "action": act.verb,
        "subject": act.subject,
        "changed": changed,
        "dryRun": act.dry_run,
    });
    if let (Some(response), Some(map)) = (response, document.as_object_mut()) {
        map.insert("response".to_owned(), redacted(response));
    }
    context.ui.result(&human, &document)
}

/// A purchase as Google sent it, tokens hidden, in human and JSON output alike.
fn show(context: &mut Context<'_>, app: &str, purchase: Value) -> Result<()> {
    let purchase = redacted(purchase);
    context.ui.result(
        &format!("{purchase:#}"),
        &json!({"packageName": app, "purchase": purchase}),
    )
}

/// `droidless purchases show product`: a one-time product purchase, by its token.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or a token on standard input, and in the
/// `account` stage when Google refuses the read.
pub(crate) fn show_product(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let call = productsv2::getproductpurchasev2(&app, &token)?;
    let purchase = context.play()?.call_value(call).map_err(financial)?;
    show(context, &app, purchase)
}

/// `droidless purchases show subscription`: a subscription purchase, by its token.
///
/// # Errors
///
/// Fails as [`show_product`] does.
pub(crate) fn show_subscription(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let call = subscriptionsv2::get(&app, &token)?;
    let purchase = context.play()?.call_value(call).map_err(financial)?;
    show(context, &app, purchase)
}

/// `droidless purchases acknowledge product`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, product ID or token, and in the
/// `account` stage when Google refuses the call.
pub(crate) fn acknowledge_product(
    context: &mut Context<'_>,
    args: &AcknowledgeProduct,
) -> Result<()> {
    let id = catalog::check(Kind::Product, &args.product)?;
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let act = Act {
        verb: "acknowledge",
        past: "Acknowledged",
        subject: format!("the purchase of product {id}"),
        dry_run: args.dry.dry_run,
    };
    let call = products::acknowledge(
        &app,
        id,
        &token,
        &ProductPurchasesAcknowledgeRequest::default(),
    )?;
    let play = context.play()?;
    if act.dry_run {
        return finish(context, &app, &act, false, None);
    }
    play.call_value(call).map_err(financial)?;
    finish(context, &app, &act, true, None)
}

/// `droidless purchases acknowledge subscription`.
///
/// # Errors
///
/// Fails as [`acknowledge_product`] does, for a subscription ID.
pub(crate) fn acknowledge_subscription(
    context: &mut Context<'_>,
    args: &AcknowledgeSubscription,
) -> Result<()> {
    let id = catalog::check(Kind::Subscription, &args.subscription)?;
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let act = Act {
        verb: "acknowledge",
        past: "Acknowledged",
        subject: format!("the purchase of subscription {id}"),
        dry_run: args.dry.dry_run,
    };
    let call = subscriptions::acknowledge(
        &app,
        id,
        &token,
        &SubscriptionPurchasesAcknowledgeRequest::default(),
    )?;
    let play = context.play()?;
    if act.dry_run {
        return finish(context, &app, &act, false, None);
    }
    play.call_value(call).map_err(financial)?;
    finish(context, &app, &act, true, None)
}

/// `droidless purchases consume`: asks first, so with the token on standard input it needs
/// `--yes`.
///
/// # Errors
///
/// Fails as [`acknowledge_product`] does, and in the `input` stage when the question cannot be
/// asked.
pub(crate) fn consume(context: &mut Context<'_>, args: &PurchaseConsume) -> Result<()> {
    let id = catalog::check(Kind::Product, &args.product)?;
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let act = Act {
        verb: "consume",
        past: "Consumed",
        subject: format!("the purchase of product {id}"),
        dry_run: args.dry.dry_run,
    };
    let call = products::consume(&app, id, &token)?;
    let play = context.play()?;
    if act.dry_run {
        return finish(context, &app, &act, false, None);
    }
    let question = format!("Consume {}? The buyer can buy it again.", act.subject);
    if !context.confirm(&question)? {
        return finish(context, &app, &act, false, None);
    }
    play.call_value(call).map_err(financial)?;
    finish(context, &app, &act, true, None)
}

/// `droidless purchases revoke`: asks first, so with the token on standard input it needs
/// `--yes`.
///
/// # Errors
///
/// Fails as [`consume`] does.
pub(crate) fn revoke(context: &mut Context<'_>, args: &PurchaseRevoke) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let full = args.refund == "full";
    let act = Act {
        verb: "revoke",
        past: "Revoked",
        subject: "the subscription purchase".to_owned(),
        dry_run: args.dry.dry_run,
    };
    let context_of_refund = if full {
        RevocationContext {
            full_refund: Some(RevocationContextFullRefund::default()),
            ..RevocationContext::default()
        }
    } else {
        RevocationContext {
            prorated_refund: Some(RevocationContextProratedRefund::default()),
            ..RevocationContext::default()
        }
    };
    let body = RevokeSubscriptionPurchaseRequest {
        revocation_context: Some(context_of_refund),
        ..RevokeSubscriptionPurchaseRequest::default()
    };
    let call = subscriptionsv2::revoke(&app, &token, &body)?;
    let play = context.play()?;
    if act.dry_run {
        return finish(context, &app, &act, false, None);
    }
    let question = format!(
        "Revoke the subscription purchase with a {} refund? The buyer loses access now.",
        if full { "full" } else { "prorated" }
    );
    if !context.confirm(&question)? {
        return finish(context, &app, &act, false, None);
    }
    let response = play.call_value(call).map_err(financial)?;
    finish(context, &app, &act, true, Some(response))
}

/// Whether `text` is an ISO 8601 duration of the forms droidless sends: `P30D`, `P2W`, `P1M`
/// or `P1Y`.
fn is_duration(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('P') else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(['D', 'W', 'M', 'Y']) else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// `droidless purchases defer`: pushes a subscription's next renewal back. Google validates the
/// request without applying it under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, duration or token, and in the `account`
/// stage when Google refuses a call or sends no etag.
pub(crate) fn defer(context: &mut Context<'_>, args: &PurchaseDefer) -> Result<()> {
    if !is_duration(&args.by) {
        return Err(Error::new(
            Stage::Usage,
            format!(
                "{} is not a duration droidless sends",
                quoted(&args.by, MAX_SHOWN)
            ),
        )
        .with_fix("write it as P30D, P2W, P1M or P1Y"));
    }
    let app = context.require_app()?.to_owned();
    let token = purchase_token(context)?;
    let play = context.play()?;
    let purchase = play
        .call(subscriptionsv2::get(&app, &token)?)
        .map_err(financial)?;
    let Some(etag) = purchase.etag else {
        return Err(Error::new(
            Stage::Account,
            "Google sent no etag with the subscription purchase",
        )
        .with_fix("run the command again"));
    };
    let act = Act {
        verb: "defer",
        past: "Deferred",
        subject: format!("the subscription by {}", args.by),
        dry_run: args.dry.dry_run,
    };
    let body = DeferSubscriptionPurchaseRequest {
        deferral_context: Some(DeferralContext {
            defer_duration: Some(args.by.clone()),
            etag: Some(etag),
            validate_only: act.dry_run.then_some(true),
            ..DeferralContext::default()
        }),
        ..DeferSubscriptionPurchaseRequest::default()
    };
    let response = play
        .call_value(subscriptionsv2::defer(&app, &token, &body)?)
        .map_err(financial)?;
    finish(context, &app, &act, !act.dry_run, Some(response))
}

#[cfg(test)]
#[path = "purchases_test.rs"]
mod tests;
