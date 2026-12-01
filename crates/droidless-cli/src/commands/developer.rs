//! `droidless developer …`.

use droidless_core::{Error, Result, Stage, UserConfig};
use serde_json::json;

use crate::cli::DeveloperUseArgs;
use crate::context::Context;

const MAX_DIGITS: usize = 32;

/// Makes a developer account the default, in the user's config.
///
/// # Errors
///
/// Fails in the `usage` stage when the ID is not 1 to 32 digits; in the `config` stage when the
/// config file cannot take the line.
pub(crate) fn use_developer(context: &mut Context<'_>, args: &DeveloperUseArgs) -> Result<()> {
    let id = args.id.as_str();
    if id.is_empty() || id.len() > MAX_DIGITS || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::new(
            Stage::Usage,
            "a developer ID is the number in your Play Console URL",
        )
        .with_fix("copy it from the URL of the Play Console, after /developers/"));
    }
    if !args.dry.dry_run {
        UserConfig::set_developer(&context.dirs, id, &*context.seams.random)?;
    }
    let human = if args.dry.dry_run {
        format!("Would make {id} the default developer.")
    } else {
        format!("The developer is now {id}.")
    };
    context.ui.result(
        &human,
        &json!({ "developer": id, "dryRun": args.dry.dry_run }),
    )
}

#[cfg(test)]
#[path = "developer_test.rs"]
mod tests;
