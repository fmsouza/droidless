//! The hosts droidless talks to, and the targets `droidless api` accepts.

use droidless_core::{Env, Error, Result, Stage};

use crate::message::{Request, Url};

/// The hosts `droidless api` accepts, each with the scope its token is minted for.
pub const API_HOSTS: &[(&str, &str)] = &[
    (
        "androidpublisher.googleapis.com",
        "https://www.googleapis.com/auth/androidpublisher",
    ),
    (
        "www.googleapis.com",
        "https://www.googleapis.com/auth/androidpublisher",
    ),
    (
        "playdeveloperreporting.googleapis.com",
        "https://www.googleapis.com/auth/playdeveloperreporting",
    ),
    (
        "storage.googleapis.com",
        "https://www.googleapis.com/auth/devstorage.read_only",
    ),
];

/// The other hosts droidless talks to: sign-in, token exchange, bootstrap and the Pub/Sub topic of
/// real-time developer notifications. `droidless api` reaches none of them.
const OTHER_HOSTS: &[&str] = &[
    "oauth2.googleapis.com",
    "sts.googleapis.com",
    "iamcredentials.googleapis.com",
    "iam.googleapis.com",
    "cloudresourcemanager.googleapis.com",
    "serviceusage.googleapis.com",
    "pubsub.googleapis.com",
    DOWNLOAD_HOST,
];

/// Google's download host, where the Android command-line tools come from. It never gets a token.
pub const DOWNLOAD_HOST: &str = "dl.google.com";

/// GitHub's identity token host is any host under this suffix.
pub const GITHUB_SUFFIX: &str = ".actions.githubusercontent.com";

/// Play's image host is any host under this suffix. Only a request with no token goes there.
pub const IMAGE_SUFFIX: &str = ".googleusercontent.com";

const PUBLISHER_HOST: &str = "androidpublisher.googleapis.com";
const PUBLISHER_PREFIXES: [&str; 2] = ["/androidpublisher/", "/upload/androidpublisher/"];

/// The hosts a transport may reach, and where a request really goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    #[cfg(feature = "test-endpoint")]
    endpoint: Option<String>,
}

impl Hosts {
    #[must_use]
    pub fn google() -> Self {
        Self {
            #[cfg(feature = "test-endpoint")]
            endpoint: None,
        }
    }

    /// Google's hosts. With the `test-endpoint` feature, `DROIDLESS_TEST_ENDPOINT` can send every
    /// request to a loopback server instead.
    #[cfg_attr(not(feature = "test-endpoint"), allow(unused_variables))]
    pub fn from_env(env: &Env) -> Result<Self> {
        #[cfg(feature = "test-endpoint")]
        {
            let endpoint = env
                .get("DROIDLESS_TEST_ENDPOINT")
                .map(loopback_endpoint)
                .transpose()?;
            Ok(Self { endpoint })
        }
        #[cfg(not(feature = "test-endpoint"))]
        Ok(Self::google())
    }

    /// Refuses a URL whose host droidless does not talk to.
    pub fn check(&self, url: &Url) -> Result<()> {
        let host = url.host();
        let listed = API_HOSTS.iter().any(|(name, _)| *name == host)
            || OTHER_HOSTS.contains(&host)
            || host.ends_with(GITHUB_SUFFIX)
            || host.ends_with(IMAGE_SUFFIX);
        if listed {
            Ok(())
        } else {
            Err(
                Error::new(Stage::Account, format!("droidless does not talk to {host}"))
                    .with_fix("use a Google API host, GitHub's token host or Play's image host"),
            )
        }
    }

    /// Like [`check`](Self::check), and refuses a request that carries a token to an image host or
    /// the download host:
    /// `check` admits those hosts for every request, and some of them are servers other people run.
    pub fn check_request(&self, request: &Request) -> Result<()> {
        self.check(&request.url)?;
        let host = request.url.host();
        if request.bearer.is_some() && (host.ends_with(IMAGE_SUFFIX) || host == DOWNLOAD_HOST) {
            return Err(
                Error::new(Stage::Run, format!("droidless sends no token to {host}"))
                    .with_fix("report this as a bug"),
            );
        }
        Ok(())
    }

    /// The URL really asked for.
    #[must_use]
    pub fn route(&self, url: &Url) -> String {
        #[cfg(feature = "test-endpoint")]
        if let Some(endpoint) = &self.endpoint {
            let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
            return format!("{endpoint}/{}{}{query}", url.host(), url.path());
        }
        url.as_str().to_string()
    }
}

#[cfg(feature = "test-endpoint")]
fn loopback_endpoint(text: &str) -> Result<String> {
    let refuse = || {
        Error::new(
            Stage::Config,
            "DROIDLESS_TEST_ENDPOINT must be a loopback address with a port",
        )
        .with_fix("set it to http://127.0.0.1:<port> or http://[::1]:<port>, or unset it")
    };
    let parsed = url::Url::parse(text).map_err(|_| refuse())?;
    let port = parsed.port().ok_or_else(refuse)?;
    let plain = parsed.scheme() == "http"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.path() == "/"
        && parsed.query().is_none()
        && parsed.fragment().is_none();
    match parsed.host() {
        Some(url::Host::Ipv4(address)) if plain && address.is_loopback() => {
            Ok(format!("http://{address}:{port}"))
        }
        Some(url::Host::Ipv6(address)) if plain && address.is_loopback() => {
            Ok(format!("http://[{address}]:{port}"))
        }
        _ => Err(refuse()),
    }
}

/// The URL a `droidless api` target means, and the scope its token is minted for.
pub fn api_url(target: &str) -> Result<(Url, &'static str)> {
    let hosts = API_HOSTS
        .iter()
        .map(|(host, _)| *host)
        .collect::<Vec<_>>()
        .join(", ");
    let refused = || {
        Error::new(
            Stage::Usage,
            format!("droidless api accepts only Google Play's API hosts ({hosts})"),
        )
        .with_fix("use a URL under https://androidpublisher.googleapis.com/androidpublisher/")
    };
    let bare = PUBLISHER_PREFIXES
        .iter()
        .any(|prefix| target.starts_with(prefix));
    let full = if bare {
        format!("https://{PUBLISHER_HOST}{target}")
    } else if target.contains("://") {
        target.to_string()
    } else {
        return Err(Error::new(
            Stage::Usage,
            "give the full https URL for another Google API",
        )
        .with_fix("or start the target with /androidpublisher/ for the Play API"));
    };
    let url = Url::parse(&full)?;
    let scope = API_HOSTS
        .iter()
        .find(|(host, _)| *host == url.host())
        .map(|(_, scope)| *scope)
        .ok_or_else(refused)?;
    let publisher_path = PUBLISHER_PREFIXES
        .iter()
        .any(|prefix| url.path().starts_with(prefix));
    if (bare || url.host() == "www.googleapis.com") && !publisher_path {
        return Err(refused());
    }
    Ok((url, scope))
}

#[cfg(test)]
#[path = "hosts_test.rs"]
mod tests;
