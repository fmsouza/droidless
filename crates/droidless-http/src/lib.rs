//! Requests, responses, the hosts droidless may talk to, the `Transport` trait, paging and uploads.

mod google;
mod hosts;
mod message;
mod paging;
mod retry;
mod trace;
mod transport;
mod upload;
mod ureq_transport;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use google::api_error;
pub use hosts::{API_HOSTS, DOWNLOAD_HOST, GITHUB_SUFFIX, Hosts, IMAGE_SUFFIX, api_url};
pub use message::{Body, Method, Request, Response, Url};
pub use paging::{Paging, pages, pages_by};
pub use retry::Retrying;
pub use trace::{
    TraceSink, Traced, is_secret_field, redact_json, redact_where, shown_path, shown_url,
};
pub use transport::{Failure, Transport};
pub use upload::{CHUNK, Media, Protocol, SIMPLE_LIMIT, upload};
pub use ureq_transport::UreqTransport;
