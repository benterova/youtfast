//! The InnerTube HTTP client, session authentication (`SAPISIDHASH`), and
//! wire helpers (protobuf and base64).
//!
//! Session cookies live only in memory (`Client::cookie`) and are never
//! written to disk or logs.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use url::Url;

use super::edit::Lookup as _;
use crate::backoff::{RequestGate, RequestIntent, RequestPermit, retry_after};
use youtfast_core::{privacy::YOUTUBE_RATE_LIMITED, util};

/// The web client's version, pinned in the source: there is no client-version
/// discovery and no disk cache, so `visitorData` is fetched once per run.
/// When YouTube starts refusing requests, refresh this and `USER_AGENT`
/// together (the web client's `/youtubei/v1/guide` answers the current one).
const WEB_CLIENT_VERSION: &str = "2.20261015.01.00";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ORIGIN: &str = "https://www.youtube.com";
const REFERER: &str = "https://www.youtube.com/";
/// Upper bound for one InnerTube HTTP request.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
/// How long an answer may take to begin before a question is asked again. YouTube begins within a second.
/// A kept connection can be dead without either end knowing, after sleep or a change of network for example:
/// what is sent on it is lost, and waiting longer does not help.
const FIRST_TRY: Duration = Duration::from_secs(6);
/// Upper bound of the second try, on a connection of its own.
const SECOND_TRY: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthError {
    NoLogin,
    Other(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLogin => f.write_str("not signed in"),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Auth(AuthError),
    RateLimited,
    HttpStatus(u16, Box<str>),
    Http(String),
    Extraction(Box<str>),
    Other(Box<str>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auth(err) => write!(f, "authentication error: {err}"),
            Self::RateLimited => f.write_str(YOUTUBE_RATE_LIMITED),
            Self::HttpStatus(code, msg) => write!(f, "http status {code}: {msg}"),
            Self::Http(msg) => write!(f, "http error: {msg}"),
            Self::Extraction(msg) => write!(f, "extraction error: {msg}"),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        let mut text = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            text.push_str(": ");
            text.push_str(&cause.to_string());
            source = cause.source();
        }
        Self::Http(text)
    }
}

/// Which InnerTube endpoint a continuation token belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContinuationEndpoint {
    Browse,
    Search,
    Next,
}

impl ContinuationEndpoint {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Browse => "browse",
            Self::Search => "search",
            Self::Next => "next",
        }
    }
}

/// The InnerTube client. Cheap to clone (`Arc` inside).
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    /// Opens a connection for each request. Asks again what got no answer.
    anew: Option<reqwest::Client>,
    no_redirect: reqwest::Client,
    gate: RequestGate,
    user_authorization: Option<Arc<AtomicBool>>,
    cookie: Arc<RwLock<Option<String>>>,
    visitor_data: Arc<RwLock<Option<String>>>,
}

impl Client {
    pub fn new(builder: reqwest::ClientBuilder) -> Result<Self, Error> {
        Self::with_gate(builder, RequestGate::default())
    }

    pub fn with_gate(builder: reqwest::ClientBuilder, gate: RequestGate) -> Result<Self, Error> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = builder.timeout(REQUEST_TIMEOUT).build()?;
        let no_redirect = super::http()
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            anew: None,
            no_redirect,
            gate,
            user_authorization: None,
            cookie: Arc::new(RwLock::new(None)),
            visitor_data: Arc::new(RwLock::new(None)),
        })
    }

    pub fn default_client() -> Result<Self, Error> {
        Self::live(RequestGate::default())
    }

    fn live(gate: RequestGate) -> Result<Self, Error> {
        Self::with_gate(super::http(), gate)?.asking_again(super::http())
    }

    fn asking_again(mut self, builder: reqwest::ClientBuilder) -> Result<Self, Error> {
        self.anew = Some(
            builder
                .pool_max_idle_per_host(0)
                .timeout(SECOND_TRY)
                .build()?,
        );
        Ok(self)
    }

    /// Sends a request that changes nothing at YouTube, and once more on a new connection if no answer begins.
    async fn ask(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response, Error> {
        let Some(anew) = &self.anew else {
            return Ok(request.send().await?);
        };
        let request = request.build()?;
        let Some(again) = request.try_clone() else {
            return Ok(self.http.execute(request).await?);
        };
        match tokio::time::timeout(FIRST_TRY, self.http.execute(request)).await {
            Ok(Ok(response)) => return Ok(response),
            Ok(Err(error)) if !(error.is_connect() || error.is_request()) => {
                return Err(error.into());
            }
            Ok(Err(_)) => log::warn!("a request to YouTube failed; trying a new connection"),
            Err(_) => log::warn!("YouTube did not answer; trying a new connection"),
        }
        Ok(anew.execute(again).await?)
    }

    pub fn gate(&self) -> &RequestGate {
        &self.gate
    }

    pub fn for_user_request(&self) -> Self {
        Self {
            user_authorization: Some(Arc::new(AtomicBool::new(true))),
            ..self.clone()
        }
    }

    /// A new account session permanently shares this client's request gate.
    pub fn fresh_session(&self) -> Result<Self, Error> {
        Self::live(self.gate.clone())
    }

    /// A signed-out client for the same load, sharing admission but no identity.
    pub fn public_client(&self) -> Self {
        Self {
            cookie: Arc::new(RwLock::new(None)),
            visitor_data: Arc::new(RwLock::new(None)),
            ..self.clone()
        }
    }

    fn intent(&self, consume: bool) -> RequestIntent {
        let authorized = self.user_authorization.as_ref().is_some_and(|available| {
            if consume {
                available.swap(false, Ordering::Relaxed)
            } else {
                available.load(Ordering::Relaxed)
            }
        });
        if authorized {
            RequestIntent::UserInitiated
        } else {
            RequestIntent::Background
        }
    }

    fn begin_request(&self) -> Result<RequestPermit, Error> {
        self.gate
            .begin(self.intent(true))
            .map_err(|_| Error::RateLimited)
    }

    pub fn check_paused(&self) -> Result<(), Error> {
        self.gate
            .status()
            .allows(self.intent(false), std::time::Instant::now())
            .then_some(())
            .ok_or(Error::RateLimited)
    }

    /// Sets the session cookie after checking it with YouTube's account menu.
    pub async fn user_auth_set_cookie(&self, cookie: String) -> Result<(), Error> {
        if extract_sapisid(&cookie).is_none() {
            return Err(Error::Auth(AuthError::NoLogin));
        }
        *self
            .cookie
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cookie);
        let check = self
            .post_raw(
                "account/account_menu",
                &json!({
                    "deviceTheme": "DEVICE_THEME_SUPPORTED",
                    "userInterfaceTheme": "USER_INTERFACE_THEME_DARK"
                }),
                true,
                None,
            )
            .await;
        match check {
            Ok(resp) => {
                let logged_in = resp
                    .at("/responseContext/mainAppWebResponseContext/loggedOut")
                    .and_then(Value::as_bool)
                    != Some(true)
                    && resp.get("actions").is_some();
                if logged_in {
                    Ok(())
                } else {
                    self.user_auth_remove_cookie().await;
                    Err(Error::Auth(AuthError::NoLogin))
                }
            }
            Err(err) => {
                self.user_auth_remove_cookie().await;
                Err(err)
            }
        }
    }

    pub async fn user_auth_remove_cookie(&self) {
        *self
            .cookie
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    pub fn has_cookie(&self) -> bool {
        self.cookie
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }

    /// Fetches a fresh `visitorData` token from YouTube when needed.
    pub async fn get_visitor_data(&self) -> Result<String, Error> {
        let resp = self.post_raw("guide", &json!({}), false, None).await?;
        resp.at("/responseContext/visitorData")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Error::Extraction("missing visitorData".into()))
    }

    /// Sends a JSON POST request to `/youtubei/v1/{endpoint}`.
    pub async fn post_raw(
        &self,
        endpoint: &str,
        body: &impl Serialize,
        authenticated: bool,
        visitor_data: Option<&str>,
    ) -> Result<Value, Error> {
        let permit = self.begin_request()?;
        let mut payload = serde_json::to_value(body)
            .map_err(|err| Error::Other(format!("invalid request body: {err}").into()))?;
        let stored_visitor = self
            .visitor_data
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let visitor = visitor_data.or(if authenticated {
            None
        } else {
            stored_visitor.as_deref()
        });
        let mut client_ctx = json!({
            "clientName": "WEB",
            "clientVersion": WEB_CLIENT_VERSION,
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = visitor {
            client_ctx["visitorData"] = Value::String(v.to_owned());
        }
        if let Value::Object(map) = &mut payload {
            map.insert("context".to_owned(), json!({ "client": client_ctx }));
        }

        let url = format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false");
        let mut req = self
            .http
            .post(&url)
            .header("User-Agent", USER_AGENT)
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Origin", ORIGIN)
            .header("Referer", REFERER)
            .header("X-Origin", ORIGIN)
            .header("X-Youtube-Client-Name", "1")
            .header("X-Youtube-Client-Version", WEB_CLIENT_VERSION);
        if let Some(v) = visitor {
            req = req.header("X-Goog-Visitor-Id", v);
        }
        if authenticated {
            let cookie = self
                .cookie
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
                .ok_or(Error::Auth(AuthError::NoLogin))?;
            let sapisid = extract_sapisid(&cookie).ok_or(Error::Auth(AuthError::NoLogin))?;
            let auth = sapisid_authorization(&sapisid, util::now());
            req = req
                .header("Cookie", cookie)
                .header("Authorization", auth)
                .header("X-Goog-AuthUser", "0");
        }

        let req = req.json(&payload);
        let response = if matches!(endpoint, "search" | "browse" | "next" | "guide" | "live_chat/get_live_chat") {
            self.ask(req).await?
        } else {
            req.send().await?
        };
        let value = read_json(response, permit).await?;
        if !authenticated
            && let Some(v) = value
                .at("/responseContext/visitorData")
                .and_then(Value::as_str)
        {
            *self
                .visitor_data
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(v.to_owned());
        }
        Ok(value)
    }

    /// Fetches an unauthenticated `player` response using the Android client
    /// context to retrieve public storyboard and timedtext caption metadata.
    pub async fn post_player_unauthenticated(&self, video_id: &str) -> Result<Value, Error> {
        const ANDROID_VERSION: &str = "20.10.38";
        const ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip";
        let payload = json!({
            "videoId": video_id,
            "racyCheckOk": true,
            "contentCheckOk": true,
            "context": {
                "client": {
                    "clientName": "ANDROID",
                    "clientVersion": ANDROID_VERSION,
                    "androidSdkVersion": 34,
                    "hl": "en",
                    "gl": "US"
                }
            }
        });
        let permit = self.begin_request()?;
        let url = format!("{ORIGIN}/youtubei/v1/player?prettyPrint=false");
        let response = self
            .http
            .post(&url)
            .header("User-Agent", ANDROID_UA)
            .header("X-Youtube-Client-Name", "3")
            .header("X-Youtube-Client-Version", ANDROID_VERSION)
            .json(&payload)
            .send()
            .await?;
        read_json(response, permit).await
    }

    /// Fetches a plain GET text response (for channel RSS and search suggestions).
    pub async fn get_text(&self, url: &str) -> Result<String, Error> {
        let (response, permit) = self.get(url).await?;
        let text = response.text().await?;
        permit.success();
        Ok(text)
    }

    pub(crate) async fn get(&self, url: &str) -> Result<(reqwest::Response, RequestPermit), Error> {
        let permit = self.begin_request()?;
        let request = self
            .http
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept-Language", "en-US,en;q=0.9");
        let response = self.ask(request).await?;
        check_get(response, permit).await
    }

    /// Checks that a playback tracking URL targets an HTTPS `youtube.com` host
    /// with no credentials, custom port, or fragment.
    pub fn history_tracking_url_allowed(raw: &str) -> bool {
        let Ok(url) = Url::parse(raw) else {
            return false;
        };
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
        {
            return false;
        }
        let Some(host) = url.host_str() else {
            return false;
        };
        host == "youtube.com" || host.ends_with(".youtube.com")
    }

    /// Sends an authenticated GET request to a playback tracking URL without
    /// following redirects.
    pub async fn history_tracking_get(&self, url: &str) -> Result<(), Error> {
        if !Self::history_tracking_url_allowed(url) {
            return Err(Error::Other("disallowed tracking url".into()));
        }
        let permit = self.begin_request()?;
        let cookie = self
            .cookie
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .ok_or(Error::Auth(AuthError::NoLogin))?;
        let sapisid = extract_sapisid(&cookie).ok_or(Error::Auth(AuthError::NoLogin))?;
        let auth = sapisid_authorization(&sapisid, util::now());
        let response = self
            .no_redirect
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Origin", ORIGIN)
            .header("Referer", REFERER)
            .header("Cookie", cookie)
            .header("Authorization", auth)
            .header("X-Goog-AuthUser", "0")
            .send()
            .await?;
        let (_, permit) = check_get(response, permit).await?;
        permit.success();
        Ok(())
    }
}

pub(super) fn is_sorry(url: &Url) -> bool {
    matches!(url.host_str(), Some("www.google.com" | "google.com"))
        && (url.path() == "/sorry" || url.path().starts_with("/sorry/"))
}

pub(super) fn limiting_status(code: u16, message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    code == 429
        || message.contains("confirm you're not a bot")
        || message.contains("unusual traffic")
        || (code == 403 && (message.contains("rate limit") || message.contains("quota")))
}

/// InnerTube can describe a bot check inside an otherwise successful HTTP response.
pub fn response_reports_limit(code: u16, value: &Value) -> bool {
    ["/error/message", "/playabilityStatus/reason"]
        .into_iter()
        .any(|field| {
            value
                .at(field)
                .and_then(Value::as_str)
                .is_some_and(|text| limiting_status(code, text))
        })
}

fn retry_delay(response: &reqwest::Response) -> Option<Duration> {
    retry_after(
        response.headers().get("retry-after")?.to_str().ok()?,
        jiff::Timestamp::now(),
    )
}

fn limited(permit: RequestPermit, retry_after: Option<Duration>) -> Error {
    permit.limited(retry_after);
    Error::RateLimited
}

fn check_response(
    response: reqwest::Response,
    permit: RequestPermit,
) -> Result<(reqwest::Response, RequestPermit), Error> {
    let status = response.status();
    let sorry_redirect = status.is_redirection()
        && response
            .headers()
            .get("location")
            .and_then(|location| location.to_str().ok())
            .and_then(|url| response.url().join(url).ok())
            .is_some_and(|url| is_sorry(&url));
    if limiting_status(status.as_u16(), "") || sorry_redirect || is_sorry(response.url()) {
        return Err(limited(permit, retry_delay(&response)));
    }
    Ok((response, permit))
}

async fn check_get(
    response: reqwest::Response,
    permit: RequestPermit,
) -> Result<(reqwest::Response, RequestPermit), Error> {
    let (mut response, permit) = check_response(response, permit)?;
    let status = response.status();
    if status.is_success() {
        return Ok((response, permit));
    }
    // RSS and timed text can get a plain refusal rather than an API error.
    if status == reqwest::StatusCode::FORBIDDEN {
        let delay = retry_delay(&response);
        if let Ok(Some(chunk)) = response.chunk().await
            && limiting_status(status.as_u16(), &String::from_utf8_lossy(&chunk))
        {
            return Err(limited(permit, delay));
        }
    }
    Err(Error::HttpStatus(
        status.as_u16(),
        status.canonical_reason().unwrap_or("HTTP error").into(),
    ))
}

async fn read_json(response: reqwest::Response, permit: RequestPermit) -> Result<Value, Error> {
    let (response, permit) = check_response(response, permit)?;
    let status = response.status();
    let delay = retry_delay(&response);
    let bytes = response.bytes().await?;
    let json = serde_json::from_slice::<Value>(&bytes);
    let message = json
        .as_ref()
        .ok()
        .and_then(|v| v.at("/error/message"))
        .and_then(Value::as_str);
    if json
        .as_ref()
        .is_ok_and(|value| response_reports_limit(status.as_u16(), value))
        || (!status.is_success()
            && limiting_status(status.as_u16(), &String::from_utf8_lossy(&bytes)))
    {
        return Err(limited(permit, delay));
    }
    if !status.is_success() {
        return Err(Error::HttpStatus(
            status.as_u16(),
            message
                .unwrap_or_else(|| status.canonical_reason().unwrap_or("HTTP error"))
                .into(),
        ));
    }
    let value = json.map_err(|err| Error::Extraction(format!("invalid JSON: {err}").into()))?;
    permit.success();
    Ok(value)
}

/// Extracts `SAPISID` or `__Secure-3PAPISID` from a `Cookie` header.
fn extract_sapisid(cookie: &str) -> Option<String> {
    let mut fallback = None;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(val) = part.strip_prefix("SAPISID=")
            && !val.is_empty()
        {
            return Some(val.to_owned());
        }
        if let Some(val) = part.strip_prefix("__Secure-3PAPISID=")
            && !val.is_empty()
        {
            fallback = Some(val.to_owned());
        }
    }
    fallback
}

/// Builds the `SAPISIDHASH` Authorization header for YouTube web requests.
fn sapisid_authorization(sapisid: &str, timestamp: i64) -> String {
    use sha1::Digest as _;
    use std::fmt::Write as _;

    let input = format!("{timestamp} {sapisid} {ORIGIN}");
    let digest = sha1::Sha1::digest(input.as_bytes());
    let mut header = format!("SAPISIDHASH {timestamp}_");
    header.reserve(digest.len() * 2);
    for byte in digest {
        write!(header, "{byte:02x}").expect("writing to a String cannot fail");
    }
    header
}

// ---------------------------------------------------------------------------
// Wire helpers: Protobuf and Base64
// ---------------------------------------------------------------------------

pub fn push_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

pub fn proto_varint(field: u32, value: u64, out: &mut Vec<u8>) {
    push_varint(u64::from(field) << 3, out);
    push_varint(value, out);
}

pub fn proto_bytes(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    push_varint((u64::from(field) << 3) | 2, out);
    push_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

pub fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Standard base64 with `=`, `+`, `/` percent-encoded (`%3D`, `%2B`, `%2F`)
/// as YouTube's continuation tokens and `params` expect.
pub fn base64_urlencoded(bytes: &[u8]) -> String {
    let b64 = base64_encode(bytes);
    let mut out = String::with_capacity(b64.len() + 6);
    for ch in b64.chars() {
        match ch {
            '=' => out.push_str("%3D"),
            '+' => out.push_str("%2B"),
            '/' => out.push_str("%2F"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn urlencoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

#[cfg(test)]
mod tests;
