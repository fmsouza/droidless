//! The `Transport` trait: how a request becomes a response.

use std::fmt;
use std::io::Write;
use std::sync::Arc;

use droidless_core::Error;

use crate::message::{Request, Response};

/// Why no answer came back.
#[derive(Debug)]
pub enum Failure {
    /// droidless or the shape of the answer said no. It is never retried.
    Refused(Error),
    /// The network failed. A caller may retry.
    Network(Error),
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Refused(error) | Failure::Network(error) => error,
        }
    }
}

/// Sends requests. It never follows a redirect.
pub trait Transport: Send + Sync + fmt::Debug {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure>;

    /// Writes a 2xx body to `sink` as it arrives (the returned body is then empty); any other
    /// status comes back whole.
    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure>;
}

impl Transport for Arc<dyn Transport> {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure> {
        (**self).send(request)
    }

    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        (**self).stream(request, sink)
    }
}
