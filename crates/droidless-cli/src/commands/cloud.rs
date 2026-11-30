//! `droidless cloud …`.

use droidless_core::Result;

use crate::cli::BootstrapArgs;
use crate::context::Context;

/// `droidless cloud bootstrap`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn bootstrap(_context: &mut Context<'_>, _args: &BootstrapArgs) -> Result<()> {
    super::not_built("cloud bootstrap")
}
