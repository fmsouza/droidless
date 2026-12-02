//! The Google Play Developer API and its Reporting API: the calls the generated surface builds,
//! how a path segment is encoded, and the helpers its types are written with.

pub mod bucket;
pub mod call;
mod client;
mod edit;
// Google's descriptions hold bare URLs and bracketed words that are not links; the generator
// copies them as written, so these two lints are allowed on its output by name.
#[allow(rustdoc::bare_urls)]
#[allow(rustdoc::broken_intra_doc_links)]
pub mod generated;
mod image;
mod money;
mod reporting;
pub mod shape;
pub mod wire;

pub use client::{PAGE_LIMIT, Play, file_sha256, verify_upload};
pub use edit::{
    Change, Changed, CommitOptions, Edit, IfInReview, is_in_review_refusal, refused_status,
};
pub use generated::types;
pub use image::{MAX_IMAGE, image_address};
pub use money::{ShapeProblem, from_wire, money_text, parse_money, redacted, to_wire};
pub use reporting::ReportingApp;
pub use shape::{unknown_fields, unknown_reporting_fields};

#[cfg(test)]
#[path = "generated_test.rs"]
mod generated_tests;
