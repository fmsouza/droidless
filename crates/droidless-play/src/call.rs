//! A call to a Google API droidless reads Play through, as data: the API, the request, what it
//! sends and answers, and how its path segments are encoded. Building one does no I/O; `Play`
//! sends it.

use std::marker::PhantomData;

use droidless_core::{Error, Result, Stage};
use droidless_http::{Body, Method, Request, Url};
use serde::de::{Deserialize, Deserializer, IgnoredAny};

pub use droidless_http::Paging;

/// A Google API a call goes to: its host and the scope its token is minted for, as
/// `droidless_http::API_HOSTS` lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    /// The Play Developer API.
    Publisher,
    /// The Play Developer Reporting API.
    Reporting,
    /// Cloud Storage, read only: the Play Console's report bucket.
    Storage,
}

impl Api {
    /// The URL every request of the API starts with.
    #[must_use]
    pub const fn root(self) -> &'static str {
        match self {
            Self::Publisher => "https://androidpublisher.googleapis.com/",
            Self::Reporting => "https://playdeveloperreporting.googleapis.com/",
            Self::Storage => "https://storage.googleapis.com/",
        }
    }

    /// The OAuth scope of the API.
    #[must_use]
    pub const fn scope(self) -> &'static str {
        match self {
            Self::Publisher => "https://www.googleapis.com/auth/androidpublisher",
            Self::Reporting => "https://www.googleapis.com/auth/playdeveloperreporting",
            Self::Storage => "https://www.googleapis.com/auth/devstorage.read_only",
        }
    }
}

/// What a method that takes a media upload accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaSpec {
    pub max_size: u64,
    pub accept: &'static [&'static str],
    pub has_metadata: bool,
}

/// A request to build and what is known about its answer; `R` is the answer's type.
#[derive(Debug)]
pub struct Call<R> {
    /// The API the request goes to, which picks its token's scope.
    pub api: Api,
    pub request: Request,
    pub media: Option<MediaSpec>,
    pub paging: Option<Paging>,
    /// The name of the answer's schema, when it has one, as the generated code names it.
    pub answer: Option<&'static str>,
    marker: PhantomData<fn() -> R>,
}

impl<R> Call<R> {
    /// A call to `path`, which has no leading slash, on the publisher host.
    pub fn new(method: Method, path: &str, answer: Option<&'static str>) -> Result<Self> {
        Self::at(Api::Publisher, method, path, answer)
    }

    /// A call to `path`, which has no leading slash, on the host of `api`.
    pub fn at(api: Api, method: Method, path: &str, answer: Option<&'static str>) -> Result<Self> {
        Ok(Self {
            api,
            request: Request::new(method, on_root(api, path)?),
            media: None,
            paging: None,
            answer,
            marker: PhantomData,
        })
    }

    /// A media upload: a POST to `path`, which starts with `/upload/`.
    pub fn upload(path: &str, media: MediaSpec, answer: Option<&'static str>) -> Result<Self> {
        let mut call = Self::new(Method::Post, path, answer)?;
        call.media = Some(media);
        Ok(call)
    }

    /// A call to a method that downloads media from Google's download service: a GET to `path`
    /// under `/download/`, as Google's own generated clients send it.
    pub fn download_service(path: &str, answer: Option<&'static str>) -> Result<Self> {
        Self::new(
            Method::Get,
            &format!("download/{}", path.trim_start_matches('/')),
            answer,
        )
    }

    #[must_use]
    pub fn query(mut self, name: &str, value: &str) -> Self {
        self.request.url = self.request.url.append_query(name, value);
        self
    }

    /// Sends `body` as JSON.
    pub fn json<B: serde::Serialize>(mut self, body: &B) -> Result<Self> {
        let value = serde_json::to_value(body).map_err(|_| {
            Error::new(Stage::Run, "a request body could not be written as JSON")
                .with_fix("report this as a bug")
        })?;
        self.request.body = Body::Json(value);
        Ok(self)
    }

    #[must_use]
    pub fn paged(mut self, paging: Paging) -> Self {
        self.paging = Some(paging);
        self
    }

    /// Asks for the bytes of the resource, not its metadata.
    #[must_use]
    pub fn media_download(self) -> Self {
        self.query("alt", "media")
    }
}

fn on_root(api: Api, path: &str) -> Result<Url> {
    Url::parse(&format!("{}{}", api.root(), path.trim_start_matches('/')))
}

/// The answer of a call that has none, or that is not read: any body is accepted and ignored.
#[derive(Debug, Default)]
pub struct Empty;

impl<'de> Deserialize<'de> for Empty {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        IgnoredAny::deserialize(deserializer).map(|_| Self)
    }
}

/// The marker of a call whose answer is the bytes of a media download.
#[derive(Debug)]
pub struct Download;

/// The kind of each generated field, for the live check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldShape {
    Value,
    Object(&'static str),
    Array(&'static FieldShape),
    Map(&'static FieldShape),
}

fn refused(name: &str) -> Error {
    Error::new(
        Stage::Usage,
        format!("the {name} given is empty, \".\" or \"..\""),
    )
    .with_fix(format!("give the real {name}"))
}

/// `error` named for what it is when Google refused a testers call because `track` uses Play
/// Console's closed testing, whose testers the API cannot change; any other error is returned as
/// it is.
#[must_use]
pub fn closed_testing_refusal(error: Error, track: &str) -> Error {
    let cause = error.cause().to_lowercase();
    let refused = error.status() == Some(403)
        && (cause.contains("communities-based testing")
            || cause.contains("upgraded to use open or closed testing"));
    if !refused {
        return error;
    }
    Error::new(
        Stage::Testers,
        format!("{track} uses Play Console's closed testing, whose testers the API cannot change"),
    )
    .with_fix(format!(
        "add the group in Play Console under Test and release \u{2192} Closed testing \u{2192} {track} \u{2192} Testers"
    ))
    .with_status(403)
}

/// `value` as one path segment: every byte outside `A-Z a-z 0-9 - . _ ~` is percent-encoded, and an
/// empty value, `.` and `..` are refused, since `Url::parse` would resolve them. The refusal does
/// not quote the value.
pub fn segment(name: &str, value: &str) -> Result<String> {
    if matches!(value, "" | "." | "..") {
        return Err(refused(name));
    }
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(encoded)
}

/// `value` for a `{+name}` parameter: the slashes stay, and each piece goes through `segment`.
pub fn reserved(name: &str, value: &str) -> Result<String> {
    let pieces: Result<Vec<String>> = value.split('/').map(|piece| segment(name, piece)).collect();
    Ok(pieces?.join("/"))
}

#[cfg(test)]
#[path = "call_test.rs"]
mod tests;
