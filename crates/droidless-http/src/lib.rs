//! Requests, responses, the hosts droidless may talk to and the `Transport` trait.

mod hosts;
mod message;
mod transport;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use hosts::{API_HOSTS, Hosts, api_url};
pub use message::{Body, Method, Request, Response, Url};
pub use transport::{Failure, Transport};
