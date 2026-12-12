//! Network access for user sources, under the fetch rules of SDS §6.3.
//!
//! Every URL, and every redirect, is checked: only `https`, or `http` to a
//! private address; private addresses only for a source that is itself on one;
//! addresses checked after DNS resolution, which is the address connected to;
//! and credentials only to the source's own origin.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use md5::{Digest, Md5};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, Response, StatusCode, redirect};
use tokio::runtime::Runtime;
use url::{Host, Url};

use crate::error::AppError;
use crate::model::{SourceAuth, SourceKind};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a response may stall before it counts as lost.
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECTS: usize = 5;
/// The Subsonic API version spoken.
const SUBSONIC_VERSION: &str = "1.16.1";

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("melody-net")
        .enable_all()
        .build()
        .expect("the network runtime could not be started")
});

/// The runtime every refresh, stream and download runs on.
pub(crate) fn runtime() -> &'static Runtime {
    &RUNTIME
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FetchError {
    /// No answer.
    Unreachable,
    /// The credentials were refused.
    Auth,
    /// The fetch rules forbid the request.
    Blocked,
    Status(u16),
    TooLarge,
}

impl FetchError {
    pub fn message(&self) -> String {
        match self {
            FetchError::Unreachable => "The source can't be reached.".into(),
            FetchError::Auth => "The source refused the sign-in.".into(),
            FetchError::Blocked => "That address is not allowed.".into(),
            FetchError::Status(status) => format!("The source answered with error {status}."),
            FetchError::TooLarge => "The source sent more than Melody accepts.".into(),
        }
    }

    /// Whether the same request may work later.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            FetchError::Unreachable | FetchError::Status(500..=599 | 408 | 429)
        )
    }
}

impl From<FetchError> for AppError {
    fn from(error: FetchError) -> Self {
        let code = match error {
            FetchError::Auth => "SRC_AUTH_FAILED",
            FetchError::Blocked => "SRC_URL_NOT_ALLOWED",
            _ => "SRC_UNREACHABLE",
        };
        let app = AppError::new(code, error.message());
        if error.is_transient() {
            app.retryable()
        } else {
            app
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddressClass {
    Public,
    /// RFC 1918, link-local, loopback or the IPv6 equivalents.
    Private,
    /// Never connected to.
    Invalid,
}

fn classify(address: IpAddr) -> AddressClass {
    use AddressClass::{Invalid, Private, Public};
    match address {
        IpAddr::V4(v4) => {
            if v4.is_unspecified() || v4.is_multicast() || v4.is_broadcast() {
                Invalid
            } else if v4.is_private() || v4.is_loopback() || v4.is_link_local() {
                Private
            } else {
                Public
            }
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                classify(IpAddr::V4(v4))
            } else if v6.is_unspecified() || v6.is_multicast() {
                Invalid
            } else if v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local() {
                Private
            } else {
                Public
            }
        }
    }
}

/// Which addresses a request may connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Public,
    Private,
    Any,
}

impl Reach {
    fn allows(self, address: IpAddr) -> bool {
        match (self, classify(address)) {
            (_, AddressClass::Invalid) => false,
            (Reach::Any, _) => true,
            (Reach::Public, class) => class == AddressClass::Public,
            (Reach::Private, class) => class == AddressClass::Private,
        }
    }
}

struct Guard(Reach);

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let reach = self.0;
        Box::pin(async move {
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|address| reach.allows(address.ip()))
                .collect();
            if addresses.is_empty() {
                return Err("no allowed address".into());
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn client(reach: Reach) -> Client {
    Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // Redirects are followed here, one checked hop at a time.
        .redirect(redirect::Policy::none())
        // A proxy would resolve names itself, past the address checks.
        .no_proxy()
        .dns_resolver(Arc::new(Guard(reach)))
        .user_agent(concat!("Melody/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("the HTTP client could not be set up")
}

static PUBLIC: LazyLock<Client> = LazyLock::new(|| client(Reach::Public));
static PRIVATE: LazyLock<Client> = LazyLock::new(|| client(Reach::Private));
static ANY: LazyLock<Client> = LazyLock::new(|| client(Reach::Any));

fn literal(url: &Url) -> Option<IpAddr> {
    match url.host()? {
        Host::Ipv4(address) => Some(address.into()),
        Host::Ipv6(address) => Some(address.into()),
        Host::Domain(_) => None,
    }
}

/// What can be said of a URL without resolving it: its scheme, and its address
/// when it names one.
pub(crate) fn check_url(url: &Url, private_source: bool) -> Result<(), FetchError> {
    let reach = match url.scheme() {
        "https" if private_source => Reach::Any,
        "https" => Reach::Public,
        "http" if private_source => Reach::Private,
        _ => return Err(FetchError::Blocked),
    };
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err(FetchError::Blocked);
    }
    match literal(url) {
        Some(address) if !reach.allows(address) => Err(FetchError::Blocked),
        _ => Ok(()),
    }
}

/// A configured source: where it is and how it is signed in to.
#[derive(Debug, Clone)]
pub(crate) struct Site {
    pub url: Url,
    pub kind: SourceKind,
    auth: SourceAuth,
    /// Whether the configured address is on a private network.
    pub private: bool,
}

impl Site {
    /// Resolves the source's address to learn whether it is a private one.
    pub async fn new(url: Url, kind: SourceKind, auth: SourceAuth) -> Result<Self, FetchError> {
        let private = match literal(&url) {
            Some(address) => classify(address) == AddressClass::Private,
            None => {
                let host = url.host_str().ok_or(FetchError::Blocked)?;
                let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host, 0))
                    .await
                    .map_err(|_| FetchError::Unreachable)?
                    .collect();
                !addresses.is_empty()
                    && addresses
                        .iter()
                        .all(|address| classify(address.ip()) == AddressClass::Private)
            }
        };
        let site = Self {
            url,
            kind,
            auth,
            private,
        };
        check_url(&site.url, site.private)?;
        Ok(site)
    }

    /// Adds the credentials, which only the source's own origin receives.
    fn authorise(&self, url: &mut Url, headers: &mut HeaderMap) {
        if url.origin() != self.url.origin() {
            return;
        }
        if self.kind == SourceKind::Subsonic {
            return self.authorise_subsonic(url);
        }
        let mut add = |name: HeaderName, value: &str| {
            if let Ok(mut value) = HeaderValue::from_str(value) {
                value.set_sensitive(true);
                headers.insert(name, value);
            }
        };
        match &self.auth {
            SourceAuth::Basic { username, password } => {
                let encoded = STANDARD.encode(format!("{username}:{password}"));
                add(header::AUTHORIZATION, &format!("Basic {encoded}"));
            }
            SourceAuth::Bearer { token } => {
                add(header::AUTHORIZATION, &format!("Bearer {token}"));
            }
            SourceAuth::Headers { headers: custom } => {
                for (name, value) in custom {
                    if let Ok(name) = HeaderName::from_bytes(name.as_bytes()) {
                        add(name, value);
                    }
                }
            }
            SourceAuth::None | SourceAuth::ApiKey { .. } => {}
        }
    }

    /// Subsonic signs in through the query string.
    fn authorise_subsonic(&self, url: &mut Url) {
        let mut query = url.query_pairs_mut();
        match &self.auth {
            SourceAuth::Basic { username, password } => {
                let salt = uuid::Uuid::new_v4().simple().to_string();
                let token: String = Md5::digest(format!("{password}{salt}").as_bytes())
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                query
                    .append_pair("u", username)
                    .append_pair("t", &token)
                    .append_pair("s", &salt);
            }
            SourceAuth::ApiKey { key } => {
                query.append_pair("apiKey", key);
            }
            _ => {}
        }
        query
            .append_pair("v", SUBSONIC_VERSION)
            .append_pair("c", "Melody")
            .append_pair("f", "json");
    }

    /// A GET following the fetch rules. A successful or `304` answer is
    /// returned; everything else is an error. URLs are never logged, since a
    /// Subsonic one carries the sign-in.
    pub async fn get(&self, url: &Url, extra: HeaderMap) -> Result<Response, FetchError> {
        let mut url = url.clone();
        for _ in 0..=MAX_REDIRECTS {
            check_url(&url, self.private)?;
            let client = match (url.scheme(), self.private) {
                ("http", _) => &*PRIVATE,
                (_, true) => &*ANY,
                (_, false) => &*PUBLIC,
            };
            let mut signed = url.clone();
            let mut headers = extra.clone();
            self.authorise(&mut signed, &mut headers);
            let response = client
                .get(signed)
                .headers(headers)
                .send()
                .await
                .map_err(|error| {
                    // A refused address surfaces as a connection error.
                    tracing::debug!(error = %error.without_url(), "request failed");
                    FetchError::Unreachable
                })?;
            let status = response.status();
            if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
                let location = response
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| url.join(value).ok())
                    .ok_or(FetchError::Status(status.as_u16()))?;
                url = location;
                continue;
            }
            return match status {
                status if status.is_success() || status == StatusCode::NOT_MODIFIED => Ok(response),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(FetchError::Auth),
                status => Err(FetchError::Status(status.as_u16())),
            };
        }
        Err(FetchError::Blocked)
    }
}

/// The body, refused past `limit` bytes.
pub(crate) async fn read_limited(
    mut response: Response,
    limit: usize,
) -> Result<Vec<u8>, FetchError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(FetchError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| FetchError::Unreachable)?
    {
        if body.len() + chunk.len() > limit {
            return Err(FetchError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn site(address: &str, kind: SourceKind, auth: SourceAuth) -> Site {
        runtime()
            .block_on(Site::new(url(address), kind, auth))
            .unwrap()
    }

    #[test]
    fn only_https_reaches_public_addresses_and_only_private_sources_reach_private_ones() {
        for (address, private_source, allowed) in [
            ("https://music.example/a", false, true),
            ("http://music.example/a", false, false),
            ("http://192.168.1.2/a", true, true),
            ("http://8.8.8.8/a", true, false),
            ("https://8.8.8.8/a", true, true),
            ("https://192.168.1.2/a", false, false),
            ("https://127.0.0.1/a", false, false),
            ("https://[::1]/a", false, false),
            ("https://[::ffff:10.0.0.1]/a", false, false),
            ("https://[fd00::1]/a", false, false),
            ("https://169.254.1.1/a", false, false),
            ("https://0.0.0.0/a", true, false),
            ("ftp://192.168.1.2/a", true, false),
            ("file:///c:/a", true, false),
            ("https://user:secret@music.example/a", false, false),
        ] {
            assert_eq!(
                check_url(&url(address), private_source).is_ok(),
                allowed,
                "{address}"
            );
        }
    }

    #[test]
    fn credentials_go_only_to_the_sources_own_origin() {
        let auth = SourceAuth::Bearer {
            token: "secret".into(),
        };
        let site = site("http://127.0.0.1:4000/music/", SourceKind::Manifest, auth);
        assert!(site.private);
        for (address, sent) in [
            ("http://127.0.0.1:4000/other", true),
            ("http://127.0.0.1:4001/music/", false),
            ("http://localhost:4000/music/", false),
        ] {
            let mut headers = HeaderMap::new();
            site.authorise(&mut url(address), &mut headers);
            assert_eq!(
                headers.contains_key(header::AUTHORIZATION),
                sent,
                "{address}"
            );
        }
    }

    #[test]
    fn subsonic_signs_in_with_a_salted_token() {
        let auth = SourceAuth::Basic {
            username: "ann".into(),
            password: "hunter2".into(),
        };
        let site = site("http://127.0.0.1:4000/", SourceKind::Subsonic, auth);
        let mut signed = url("http://127.0.0.1:4000/rest/ping");
        site.authorise(&mut signed, &mut HeaderMap::new());
        let pairs: BTreeMap<String, String> = signed.query_pairs().into_owned().collect();
        let expected: String = Md5::digest(format!("hunter2{}", pairs["s"]).as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            (pairs["u"].as_str(), pairs["t"].as_str()),
            ("ann", &*expected)
        );
        assert!(!signed.as_str().contains("hunter2"));
    }
}
