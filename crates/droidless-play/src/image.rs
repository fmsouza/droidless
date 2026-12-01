//! Play's images on the wire: the address pull fetches, and the fetch itself, which carries no
//! Google token.

use std::io::{self, Write};

use droidless_core::{Error, Result, Stage};
use droidless_http::{IMAGE_SUFFIX, Method, Request, Url};

use crate::Play;

/// The most bytes Play stores for one image: the pin's `maxSize` for `edits.images.upload`.
pub const MAX_IMAGE: u64 = 15_728_640;

/// The address pull fetches for Play's `Image.url`: https, a host ending `IMAGE_SUFFIX`, with `=s0`
/// (the original size) appended when the URL has no query and its last path segment holds no `=`;
/// `None` otherwise.
#[must_use]
pub fn image_address(url: &str) -> Option<Url> {
    let url = Url::parse(url).ok()?;
    if !url.host().ends_with(IMAGE_SUFFIX) {
        return None;
    }
    let sized = url.query().is_some() || url.path().rsplit('/').next()?.contains('=');
    if sized {
        Some(url)
    } else {
        Url::parse(&format!("{}=s0", url.as_str())).ok()
    }
}

impl Play {
    /// The bytes at `address` (from [`image_address`]), fetched without a token, at most
    /// [`MAX_IMAGE`]. The request is built here and sent through the bare transport: the client
    /// that adds the bearer is never involved, so no token can follow the request to an image host.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage, sending nothing, when the host is not an image host; in the
    /// `account` stage when the answer is not 2xx or holds more than `MAX_IMAGE` bytes; and as the
    /// transport does when no answer comes back. No error quotes the address's path.
    pub fn fetch_image(&self, address: &Url) -> Result<Vec<u8>> {
        let host = address.host();
        if !host.ends_with(IMAGE_SUFFIX) {
            return Err(Error::new(
                Stage::Run,
                format!("{host} is not a host Play serves images from"),
            )
            .with_fix("report this as a bug"));
        }
        let request = Request::new(Method::Get, address.clone());
        let mut sink = Limited {
            bytes: Vec::new(),
            exceeded: false,
        };
        let answered = self.client.transport().stream(&request, &mut sink);
        if sink.exceeded {
            return Err(Error::new(
                Stage::Account,
                format!("GET {host} sent more than {MAX_IMAGE} bytes for one image"),
            )
            .with_fix("report it; Play stores images of at most 15 MiB"));
        }
        let response = answered?;
        if !response.ok() {
            return Err(Error::new(
                Stage::Account,
                format!("GET {host} answered {}", response.status),
            )
            .with_fix("run droidless store pull again; report it if it repeats"));
        }
        Ok(sink.bytes)
    }
}

/// A buffer that refuses more than `MAX_IMAGE` bytes and remembers that it did: a transport turns
/// a sink's failure into its own error, so the flag is what says why.
struct Limited {
    bytes: Vec<u8>,
    exceeded: bool,
}

impl Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let total = u64::try_from(self.bytes.len())
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        if total > MAX_IMAGE {
            self.exceeded = true;
            return Err(io::Error::other("more than the most Play stores"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "image_test.rs"]
mod tests;
