//! DAV client: the one implementation of WebDAV, CalDAV and Nextcloud specifics.

use std::time::Duration;

use base64::Engine as _;

pub mod caldav;
pub mod carddav;
pub mod nextcloud;
pub mod opencloud;
pub mod push;
pub mod webdav;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network: {0}")]
    Http(#[from] reqwest::Error),
    #[error("server returned {status} for {method} {url}")]
    Status { status: u16, method: String, url: String },
    #[error("precondition failed: {0}")]
    PreconditionFailed(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("xml: {0}")]
    Xml(String),
    #[error("url: {0}")]
    Url(#[from] url::ParseError),
    #[error("push channel: {0}")]
    Push(String),
}

impl Error {
    /// HTTP status of a failed request, for callers that treat some statuses as outcomes (404, 405, 409).
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Status { status, .. } => Some(*status),
            Error::PreconditionFailed(_) => Some(412),
            Error::Unauthorized => Some(401),
            _ => None,
        }
    }
}

// The UI only shows the message, so the error crosses IPC as its display string.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: reqwest::header::HeaderMap,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: url::Url,
    auth: String,
}

impl Client {
    /// `base` is the server root, e.g. `https://cloud.example.com`.
    pub fn new(base: &str, user: &str, password: &str) -> Result<Self> {
        let mut base = url::Url::parse(base)?;
        if !base.path().ends_with('/') {
            let p = format!("{}/", base.path());
            base.set_path(&p);
        }
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .build()?;
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        Ok(Self { http, base, auth: format!("Basic {token}") })
    }

    pub fn base(&self) -> &url::Url {
        &self.base
    }

    /// Absolute URL for a server path (`/remote.php/...`) or an absolute URL.
    pub fn url(&self, path: &str) -> Result<url::Url> {
        Ok(self.base.join(path)?)
    }

    /// Sends one request. Non-2xx/207 statuses become errors, `412` maps to `PreconditionFailed`.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Vec<u8>>,
    ) -> Result<Response> {
        let url = self.url(path)?;
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| Error::Xml(e.to_string()))?;
        let mut req = self.http.request(m, url.clone()).header("Authorization", &self.auth);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        if let Some(b) = body {
            req = req.body(b);
        }
        let res = req.send().await?;
        let status = res.status().as_u16();
        let headers = res.headers().clone();
        let body = res.bytes().await?.to_vec();
        match status {
            200..=299 => Ok(Response { status, headers, body }),
            401 => Err(Error::Unauthorized),
            412 => Err(Error::PreconditionFailed(url.to_string())),
            _ => Err(Error::Status { status, method: method.to_owned(), url: url.to_string() }),
        }
    }

    /// Opens a long-lived `GET` whose body the caller reads chunk by chunk (event streams). The
    /// client's whole-request timeout does not apply; callers bound idle time between chunks.
    pub async fn open_stream(&self, path: &str, headers: &[(&str, &str)]) -> Result<reqwest::Response> {
        let url = self.url(path)?;
        let mut req = self.http.get(url.clone()).header("Authorization", &self.auth).timeout(STREAM_LIFETIME);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.send().await?;
        match res.status().as_u16() {
            200..=299 => Ok(res),
            401 => Err(Error::Unauthorized),
            status => Err(Error::Status { status, method: "GET".into(), url: url.to_string() }),
        }
    }
}

/// Longest a stream stays open before the caller reconnects.
const STREAM_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);
