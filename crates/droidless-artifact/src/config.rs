//! `BundleConfig.pb`: whether the bundle asks for uncompressed native libraries, and how aligned.

use crate::bundle::ZipAlignment;
use crate::wire::{Value, fields};

/// `BundleConfig.optimizations`, `Optimizations.uncompress_native_libraries`,
/// `UncompressNativeLibraries.enabled` and `.alignment`.
const OPTIMIZATIONS: u32 = 2;
const UNCOMPRESS_NATIVE_LIBRARIES: u32 = 2;
const ENABLED: u32 = 1;
const ALIGNMENT: u32 = 2;

/// What `BundleConfig.pb` says of the zip alignment of native libraries: `Compressed` when it does
/// not ask for them uncompressed.
pub(crate) fn read_alignment(bytes: &[u8]) -> Result<ZipAlignment, String> {
    let mut enabled = false;
    let mut alignment = 0;
    for optimizations in messages(bytes, OPTIMIZATIONS) {
        for uncompress in messages(optimizations?, UNCOMPRESS_NATIVE_LIBRARIES) {
            for field in fields(uncompress?) {
                match field? {
                    (ENABLED, Value::Varint(value)) => enabled = value != 0,
                    (ALIGNMENT, Value::Varint(value)) => alignment = value,
                    (ENABLED | ALIGNMENT, _) => {
                        return Err(
                            "uncompress_native_libraries holds a field of the wrong type"
                                .to_owned(),
                        );
                    }
                    _ => {}
                }
            }
        }
    }
    if !enabled {
        return Ok(ZipAlignment::Compressed);
    }
    match alignment {
        0 => Ok(ZipAlignment::Unspecified),
        1 => Ok(ZipAlignment::Aligned4K),
        2 => Ok(ZipAlignment::Aligned16K),
        3 => Ok(ZipAlignment::Aligned64K),
        other => Err(format!(
            "uncompress_native_libraries asks for page alignment {other}, which droidless does not know"
        )),
    }
}

/// The values of the message-typed field `number` of the message in `bytes`, one at a time.
fn messages(bytes: &[u8], number: u32) -> impl Iterator<Item = Result<&[u8], String>> {
    fields(bytes).filter_map(move |field| match field {
        Err(reason) => Some(Err(reason)),
        Ok((field, Value::Bytes(inner))) if field == number => Some(Ok(inner)),
        Ok((field, _)) if field == number => Some(Err(format!("field {number} is not a message"))),
        Ok(_) => None,
    })
}

#[cfg(test)]
#[path = "config_test.rs"]
mod tests;
