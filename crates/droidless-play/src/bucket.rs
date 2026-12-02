//! The Play Console's report bucket on Cloud Storage (D12): the two reads `droidless reports`
//! makes, built by hand since Google publishes no Play discovery document for them, and sent by
//! `Play` with the read-only Cloud Storage scope.

use droidless_core::Result;
use droidless_http::Method;
use serde::{Deserialize, Serialize};

use crate::call::{Api, Call, Download, Paging, segment};

/// A report in the bucket, as `objects.list` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ReportObject {
    pub name: String,
    pub size: Option<String>,
    pub updated: Option<String>,
}

/// One page of `objects.list`; a page without objects has no `items` field.
#[derive(Debug, Default, Deserialize)]
pub struct ObjectsPage {
    #[serde(default)]
    pub items: Vec<ReportObject>,
}

/// `objects.list` of `bucket`: the objects whose names start with `prefix`, every one when it is
/// empty.
///
/// # Errors
///
/// Fails in the `usage` stage when `bucket` is empty, `.` or `..`.
pub fn list_objects(bucket: &str, prefix: &str) -> Result<Call<ObjectsPage>> {
    let call = Call::at(Api::Storage, Method::Get, &objects(bucket)?, None)?;
    let call = if prefix.is_empty() {
        call
    } else {
        call.query("prefix", prefix)
    };
    Ok(call.paged(Paging::PageToken))
}

/// `objects.get` of the object `name` in `bucket`, for its bytes: the name is one path segment,
/// its slashes encoded.
///
/// # Errors
///
/// Fails in the `usage` stage when `bucket` or `name` is empty, `.` or `..`.
pub fn get_object(bucket: &str, name: &str) -> Result<Call<Download>> {
    let path = format!("{}/{}", objects(bucket)?, segment("report name", name)?);
    Ok(Call::at(Api::Storage, Method::Get, &path, None)?.media_download())
}

/// The path of the objects of `bucket`.
fn objects(bucket: &str) -> Result<String> {
    Ok(format!(
        "storage/v1/b/{}/o",
        segment("report bucket", bucket)?
    ))
}

#[cfg(test)]
#[path = "bucket_test.rs"]
mod tests;
