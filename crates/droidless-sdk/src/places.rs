use std::path::Path;

use droidless_core::{Dirs, Env, Platform, UserConfig};

/// Everything the search for an SDK or a JDK reads besides its own flag.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    pub env: &'a Env,
    pub dirs: &'a Dirs,
    pub config: &'a UserConfig,
    pub platform: Platform,
    /// The project whose `local.properties` may name an SDK.
    pub project: Option<&'a Path>,
    /// Variables that hold a secret under a name the user chose, such as the upload key
    /// `signing.uploadKey` names: kept, with their `_FILE` twins, from every tool the search runs.
    pub scrub: &'a [String],
}
