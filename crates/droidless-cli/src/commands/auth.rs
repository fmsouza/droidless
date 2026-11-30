//! `droidless auth …`.

use droidless_core::Result;

use crate::cli::{BootstrapArgs, SaImportArgs, SaRevokeArgs};
use crate::context::Context;

/// `droidless auth service-account import`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn import(_context: &mut Context<'_>, _args: &SaImportArgs) -> Result<()> {
    super::not_built("auth service-account import")
}

/// `droidless auth service-account list`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn list(_context: &mut Context<'_>) -> Result<()> {
    super::not_built("auth service-account list")
}

/// `droidless auth service-account create`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn create(_context: &mut Context<'_>, _args: &BootstrapArgs) -> Result<()> {
    super::not_built("auth service-account create")
}

/// `droidless auth service-account revoke`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn revoke(_context: &mut Context<'_>, _args: &SaRevokeArgs) -> Result<()> {
    super::not_built("auth service-account revoke")
}

/// `droidless auth status`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn status(_context: &mut Context<'_>) -> Result<()> {
    super::not_built("auth status")
}
