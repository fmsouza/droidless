//! The hidden `__agent` command: the process that holds the unlock.

use std::time::Duration;

use droidless_agent::{AgentSettings, Endpoint, serve};
use droidless_core::{Result, SystemClock, ThreadSleeper};

use crate::cli::AgentArgs;

/// How often the agent looks at what it holds.
const TICK: Duration = Duration::from_secs(5);

/// Serves the agent at the endpoint given until nothing is left to hold. It prints nothing. It runs
/// with an empty environment and takes everything it needs as arguments, so it is dispatched
/// before any context is built.
///
/// # Errors
///
/// Fails as `droidless_agent::serve` does: when the process cannot be hardened or the endpoint
/// cannot be served.
pub(crate) fn agent(args: &AgentArgs) -> Result<()> {
    let endpoint = Endpoint {
        path: args.endpoint.clone(),
        lease: args.lease,
    };
    let settings = AgentSettings {
        maximum: Duration::from_secs(args.maximum),
        lock_on_sleep: !args.no_sleep_lock,
        lock_on_screen_lock: !args.no_screen_lock,
        lease: args.lease,
    };
    serve(&endpoint, settings, &SystemClock, &ThreadSleeper, TICK)
}
