//! Reads Marshal's release feed and authenticates the selected artifact before an
//! installer or the session can take ownership of it.

use std::{collections::BTreeMap, fmt, time::Duration};

use reqwest::{Response, StatusCode, redirect::Policy};
use serde::Deserialize;
use url::Url;

const MAX_REDIRECTS: usize = 10;
const CHECK_WITHIN: Duration = Duration::from_secs(30);
const DOWNLOAD_WITHIN: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
enum Source {
    GitHub,
    #[cfg(any(test, feature = "rehearsal"))]
    Local(fn(&Url) -> Result<(), String>),
}

impl Source {
    fn download_allowed(&self, url: &Url) -> Result<(), String> {
        match self {
            Self::GitHub => marshal_feed::download_allowed(url).map_err(|error| error.to_string()),
            #[cfg(any(test, feature = "rehearsal"))]
            Self::Local(allowed) => allowed(url),
        }
    }

    fn redirect_allowed(&self, url: &Url, _initial: &Url, _artifact: bool) -> bool {
        match self {
            Self::GitHub => {
                marshal_feed::download_allowed(url).is_ok()
                    || (url.scheme() == "https"
                        && url.host_str() == Some("release-assets.githubusercontent.com")
                        && url.username().is_empty()
                        && url.password().is_none()
                        && url.port().is_none())
            }
            #[cfg(any(test, feature = "rehearsal"))]
            Self::Local(allowed) => {
                url.origin() == _initial.origin()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && (!_artifact || allowed(url).is_ok())
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Resource<'a> {
    Feed,
    Artifact(&'a str),
}

impl Resource<'_> {
    fn failure(self, error: reqwest::Error) -> Error {
        let unreachable = error.is_request();
        let why = if error.is_timeout() {
            "the update request timed out".to_string()
        } else {
            // A redirect to the asset service can carry a signed query string.
            error.without_url().to_string()
        };
        match self {
            Self::Feed if unreachable => Error::Unreachable(why),
            Self::Feed => Error::Other(why),
            Self::Artifact(version) => Error::Download {
                version: version.into(),
                why,
            },
        }
    }
}

/// The stage that failed determines what the update session shows and logs.
#[derive(Debug)]
pub enum Error {
    Other(String),
    Unreachable(String),
    Contents(String),
    Address(String),
    Download {
        version: String,
        why: String,
    },
    Verification {
        version: String,
        refusal: marshal_feed::Refusal,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Other(why)
            | Self::Unreachable(why)
            | Self::Contents(why)
            | Self::Address(why)
            | Self::Download { why, .. } => f.write_str(why),
            Self::Verification { refusal, .. } => refusal.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

// The installer reads the complete static manifest before comparing versions or
// selecting a platform. Keep that boundary for malformed dates and sibling URLs.
#[derive(Deserialize)]
struct Manifest {
    #[serde(alias = "name")]
    version: String,
    platforms: BTreeMap<String, PlatformEntry>,
    #[serde(
        rename = "pub_date",
        default,
        deserialize_with = "time::serde::rfc3339::option::deserialize"
    )]
    _published: Option<time::OffsetDateTime>,
    #[serde(rename = "notes")]
    _notes: Option<String>,
}

#[derive(Deserialize)]
struct PlatformEntry {
    url: Url,
    signature: String,
}

/// The feed reader for an installed copy. The packaged app supplies the install
/// location guard before it constructs this client.
#[derive(Clone)]
pub struct Client {
    endpoint: Url,
    public_key: String,
    source: Source,
}

impl Client {
    /// Loads the release endpoint and the application's verification key.
    pub fn production() -> Result<Self, String> {
        Self::new(
            Url::parse(marshal_feed::ENDPOINT).map_err(|error| error.to_string())?,
            marshal_feed::committed_public_key().map_err(|error| error.to_string())?,
            Source::GitHub,
        )
    }

    #[cfg(any(test, feature = "rehearsal"))]
    pub(crate) fn local(
        endpoint: Url,
        key: String,
        allowed: fn(&Url) -> Result<(), String>,
    ) -> Result<Self, String> {
        if !matches!(endpoint.scheme(), "http" | "https")
            || endpoint.host().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
        {
            return Err("invalid rehearsal feed address".to_string());
        }
        Self::new(endpoint, key, Source::Local(allowed))
    }

    fn new(endpoint: Url, public_key: String, source: Source) -> Result<Self, String> {
        let public_key = public_key.trim();
        if public_key.is_empty() {
            return Err("the app has no update verification key".to_string());
        }
        Ok(Self {
            endpoint,
            public_key: public_key.to_string(),
            source,
        })
    }

    /// Checks for a newer release. A caller may run platform preflight on an offer
    /// before permitting the artifact request.
    pub async fn check(&self, installed: &str, platform: &str) -> Result<Selection, Error> {
        if installed == marshal_feed::DEVELOPMENT_VERSION {
            return Ok(Selection::UpToDate);
        }
        let response = self.request(&self.endpoint, Resource::Feed).await?;
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(Selection::UpToDate);
        }
        let feed = response
            .bytes()
            .await
            .map_err(|error| Resource::Feed.failure(error))?;
        self.select(&feed, installed, platform)
    }

    /// Selects from the static release manifest used by the publisher, before fetching
    /// any artifact. A stale feed is current even if it predates this platform.
    pub fn select(&self, feed: &[u8], installed: &str, platform: &str) -> Result<Selection, Error> {
        let mut feed: Manifest = serde_json::from_slice(feed)
            .map_err(|error| Error::Contents(format!("invalid update feed: {error}")))?;
        let version = feed.version.trim_start_matches('v');
        if !marshal_feed::newer(installed, version)
            .map_err(|error| Error::Contents(error.to_string()))?
        {
            return Ok(Selection::UpToDate);
        }

        // The packaged MSI and app bundle prefer their installer-specific entry
        // when present. Published releases to date use the OS and architecture.
        let installer = match platform.split_once('-') {
            Some(("windows", _)) => Some("msi"),
            Some(("darwin", _)) => Some("app"),
            _ => None,
        };
        let selected = installer
            .map(|suffix| format!("{platform}-{suffix}"))
            .and_then(|key| feed.platforms.remove_entry(&key))
            .or_else(|| feed.platforms.remove_entry(platform));
        let Some((platform, entry)) = selected else {
            return Ok(Selection::NoEntry);
        };
        self.source
            .download_allowed(&entry.url)
            .map_err(Error::Address)?;
        Ok(Selection::Available(Offer {
            version: version.to_string(),
            platform,
            url: entry.url,
            signature: entry.signature,
        }))
    }

    /// Downloads the selected artifact and checks its signature and trusted version
    /// against this installation's key.
    pub async fn download(&self, offer: Offer) -> Result<Artifact, Error> {
        self.source
            .download_allowed(&offer.url)
            .map_err(Error::Address)?;
        let resource = Resource::Artifact(&offer.version);
        let mut response = self.request(&offer.url, resource).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| resource.failure(error))?
        {
            bytes.extend_from_slice(&chunk);
        }
        offer
            .verify(&bytes, &self.public_key)
            .map_err(|refusal| Error::Verification {
                version: offer.version.clone(),
                refusal,
            })?;
        Ok(Artifact { offer, bytes })
    }

    async fn request(&self, url: &Url, resource: Resource<'_>) -> Result<Response, Error> {
        let (accept, deadline) = match resource {
            Resource::Feed => ("application/json", CHECK_WITHIN),
            Resource::Artifact(_) => ("application/octet-stream", DOWNLOAD_WITHIN),
        };
        let source = self.source.clone();
        let artifact = matches!(resource, Resource::Artifact(_));
        let initial = url.clone();
        marshal_cli::runtime::registration::install_tls_provider()
            .map_err(|error| Error::Other(error.to_string()))?;
        let client = reqwest::Client::builder()
            .user_agent(concat!("marshal-app/", env!("CARGO_PKG_VERSION")))
            .referer(false)
            .redirect(Policy::custom(move |attempt| {
                if attempt.previous().len() > MAX_REDIRECTS {
                    attempt.error("too many update redirects")
                } else if source.redirect_allowed(attempt.url(), &initial, artifact) {
                    attempt.follow()
                } else {
                    attempt.error("update redirect outside the allowed release source")
                }
            }))
            .build()
            .map_err(|error| Error::Other(error.without_url().to_string()))?;
        let response = client
            .get(url.clone())
            .header(reqwest::header::ACCEPT, accept)
            .timeout(deadline)
            .send()
            .await
            .map_err(|error| resource.failure(error))?;
        if !response.status().is_success() {
            return Err(match resource {
                Resource::Feed => {
                    Error::Other("Could not fetch a valid release JSON from the remote".into())
                }
                Resource::Artifact(version) => Error::Download {
                    version: version.into(),
                    why: format!("update request returned HTTP {}", response.status()),
                },
            });
        }
        Ok(response)
    }
}

#[derive(Debug)]
pub enum Selection {
    UpToDate,
    NoEntry,
    Available(Offer),
}

/// The metadata selected from the feed, pending authentication of the bytes.
#[derive(Debug)]
pub struct Offer {
    platform: String,
    version: String,
    url: Url,
    signature: String,
}

impl Offer {
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Checks candidate bytes against this entry and the supplied public key.
    pub fn verify(&self, bytes: &[u8], key: &str) -> Result<(), marshal_feed::Refusal> {
        marshal_feed::verify(bytes, &self.signature, key, &self.version)
    }
}

/// The bytes and exact platform entry for the install handoff. Minisign's trusted
/// comment authenticates the version.
#[derive(Debug)]
pub struct Artifact {
    offer: Offer,
    bytes: Vec<u8>,
}

impl Artifact {
    #[must_use]
    pub fn platform(&self) -> &str {
        &self.offer.platform
    }

    #[must_use]
    pub fn version(&self) -> &str {
        self.offer.version()
    }

    #[must_use]
    pub fn url(&self) -> &Url {
        &self.offer.url
    }

    #[must_use]
    pub fn signature(&self) -> &str {
        &self.offer.signature
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[cfg(test)]
#[path = "client/tests.rs"]
mod tests;
