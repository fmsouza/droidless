//! The pinned document's one byte form: keys sorted at every depth, two-space indent, one
//! trailing newline, so a diff of a new pin shows only what Google changed.

use std::path::Path;

use droidless_core::{Error, Random, Result, Stage, fs, render_json};
use serde_json::Value;

/// Reads the discovery document at `input` and writes it to `output` in canonical form.
///
/// The keys come out sorted only while `serde_json`'s `preserve_order` feature is off;
/// `canonical_sorts_keys_and_ends_with_a_newline_when_written` fails the day it is switched on.
pub(crate) fn canonical(input: &Path, output: &Path, random: &dyn Random) -> Result<()> {
    let value: Value = serde_json::from_slice(&fs::read(input)?).map_err(|error| {
        Error::new(
            Stage::Run,
            format!(
                "the discovery document is not JSON (line {}, column {})",
                error.line(),
                error.column()
            ),
        )
        .with_fix("fetch it again with just pin-api")
    })?;
    fs::write_atomic(output, render_json(&value)?.as_bytes(), random)
}

#[cfg(test)]
#[path = "canonical_test.rs"]
mod tests;
