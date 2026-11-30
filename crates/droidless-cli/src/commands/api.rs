//! `droidless api`.

use droidless_core::Result;

use crate::cli::ApiArgs;
use crate::context::Context;

/// `droidless api`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn api(_context: &mut Context<'_>, _args: &ApiArgs) -> Result<()> {
    super::not_built("api")
}
