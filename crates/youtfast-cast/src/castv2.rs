//! Google Cast's own channel (Cast v2): length-prefixed protobuf messages over
//! TLS on port 8009. It only opens YouTube on the TV and learns its screen,
//! closes it, and sets the TV's volume; [`super::lounge`] plays the videos.
//! Protocol references: Chromium's `cast_channel.proto` and pychromecast.
//!
//! A Cast device's certificate is self-signed, so the channel is encrypted but
//! does not prove which device answers, as with DIAL's plain HTTP. Nothing
//! secret is sent over it: no account, cookie or Lounge token.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::{Error, local_address};

pub(super) const PORT: u16 = 8009;
/// YouTube's receiver application.
const YOUTUBE: &str = "233637DE";
const SENDER: &str = "sender-0";
const RECEIVER: &str = "receiver-0";
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const CONTROL: &str = "urn:x-cast:com.google.cast.receiver";
const MDX: &str = "urn:x-cast:com.google.youtube.mdx";
/// The protocol's own limit for one message.
const LIMIT: usize = 64 * 1024;
const CONNECT_WAIT: Duration = Duration::from_secs(3);
const ANSWER_WAIT: Duration = Duration::from_secs(4);
/// YouTube is asked for its screen again until its page listens.
const ASK_AGAIN: Duration = Duration::from_millis(500);
/// An app that was open already answers at once, or is gone although listed.
const JOIN_WAIT: Duration = Duration::from_secs(3);
/// An app just opened has to load its page first.
const LOAD_WAIT: Duration = Duration::from_secs(20);
/// How often the TV is asked whether a launch is done, in case it does not say.
const LOOK_AGAIN: Duration = Duration::from_secs(2);
/// A TV that restarts its app may drop the connection.
const CONNECTIONS: usize = 3;

/// Opens YouTube on the TV, or joins it when it is already open, and returns
/// the screen the Lounge service knows it by. `renew` opens it in any case;
/// `opening` is told when it does.
pub(super) async fn open_youtube(
    host: IpAddr,
    renew: bool,
    opening: &dyn Fn(),
) -> Result<String, Error> {
    let mut result = Err(Error::NotReachable);
    for _ in 0..CONNECTIONS {
        result = dial(host).await?.open_youtube(renew, opening).await;
        if result != Err(Error::Failed) {
            break;
        }
        tokio::time::sleep(ASK_AGAIN).await;
    }
    // Dropped each time.
    result.map_err(|error| match error {
        Error::Failed => Error::AppSilent,
        error => error,
    })
}

/// The screen of the YouTube app that is open, if there is one. Opens nothing.
pub(super) async fn open_screen(host: IpAddr) -> Result<Option<String>, Error> {
    let mut channel = dial(host).await?;
    let app = channel.running().await.map_err(|error| match error {
        Error::TimedOut => Error::NotReachable,
        error => error,
    })?;
    let Some(app) = app else {
        return Ok(None);
    };
    let screen = channel.screen_of(&app, JOIN_WAIT).await?;
    screen.map(Some).ok_or(Error::AppSilent)
}

/// Closes YouTube if that is what the TV shows.
pub(super) async fn close_youtube(host: IpAddr) -> Result<(), Error> {
    dial(host).await?.close_youtube().await
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Volume {
    /// 0 to 100.
    To(u8),
    By(i8),
}

/// Returns the new volume, 0 to 100.
pub(super) async fn set_volume(host: IpAddr, volume: Volume) -> Result<u8, Error> {
    dial(host).await?.set_volume(volume).await
}

/// Whether a Cast device is at this address.
pub(super) async fn answers(host: IpAddr) -> bool {
    let Ok(mut channel) = dial(host).await else {
        return false;
    };
    channel.receiver().await.is_ok()
}

async fn dial(
    host: IpAddr,
) -> Result<Channel<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>, Error> {
    if !local_address(host) {
        return Err(Error::InvalidRequest);
    }
    let config = TLS.clone().ok_or(Error::Unavailable)?;
    tokio::time::timeout(CONNECT_WAIT, async {
        let stream =
            tokio::net::TcpStream::connect(SocketAddr::new(host, super::place::cast_port()))
                .await
                .map_err(|_| Error::NotReachable)?;
        let _ = stream.set_nodelay(true);
        let stream = tokio_rustls::TlsConnector::from(config)
            .connect(ServerName::from(host), stream)
            .await
            .map_err(|_| Error::NotReachable)?;
        Channel::open(stream).await
    })
    .await
    .unwrap_or(Err(Error::NotReachable))
}

static TLS: LazyLock<Option<Arc<rustls::ClientConfig>>> = LazyLock::new(|| {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let schemes = provider
        .signature_verification_algorithms
        .supported_schemes();
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(SelfSigned(schemes)))
        .with_no_client_auth();
    Some(Arc::new(config))
});

/// Takes the certificate a Cast device made for itself. Only this module's
/// connections to a local address use it, never a request to YouTube.
#[derive(Debug)]
struct SelfSigned(Vec<SignatureScheme>);

impl ServerCertVerifier for SelfSigned {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.clone()
    }
}

struct Channel<S> {
    stream: S,
    request: u64,
    /// What was read of the next message. It stays here when a wait for that
    /// message is given up, so the next one does not start in its middle.
    unread: Vec<u8>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Channel<S> {
    async fn open(stream: S) -> Result<Self, Error> {
        let mut channel = Self {
            stream,
            request: 0,
            unread: Vec::new(),
        };
        channel
            .send(RECEIVER, CONNECTION, &json!({"type": "CONNECT"}))
            .await?;
        Ok(channel)
    }

    async fn send(&mut self, to: &str, namespace: &str, payload: &Value) -> Result<(), Error> {
        let message = Message {
            source: SENDER.into(),
            destination: to.into(),
            namespace: namespace.into(),
            payload: payload.to_string(),
        }
        .encode();
        let mut frame = (message.len() as u32).to_be_bytes().to_vec();
        frame.extend(message);
        self.stream
            .write_all(&frame)
            .await
            .map_err(|_| Error::Failed)?;
        self.stream.flush().await.map_err(|_| Error::Failed)
    }

    /// Asks the receiver itself; the answer carries the returned number.
    async fn ask(&mut self, mut payload: Value) -> Result<u64, Error> {
        self.request += 1;
        payload["requestId"] = self.request.into();
        self.send(RECEIVER, CONTROL, &payload).await?;
        Ok(self.request)
    }

    /// The next message with JSON in it. A ping is answered on the way.
    async fn next(&mut self) -> Result<(String, Value), Error> {
        loop {
            while let Some(length) = self
                .unread
                .first_chunk::<4>()
                .map(|length| u32::from_be_bytes(*length) as usize)
            {
                if length > LIMIT {
                    return Err(Error::InvalidResponse);
                }
                if self.unread.len() < 4 + length {
                    break;
                }
                let message = Message::decode(&self.unread[4..4 + length])?;
                self.unread.drain(..4 + length);
                let Ok(value) = serde_json::from_str::<Value>(&message.payload) else {
                    continue;
                };
                if message.namespace == HEARTBEAT {
                    if value["type"] == "PING" {
                        self.send(&message.source, HEARTBEAT, &json!({"type": "PONG"}))
                            .await?;
                    }
                    continue;
                }
                return Ok((message.namespace, value));
            }
            let read = self
                .stream
                .read_buf(&mut self.unread)
                .await
                .map_err(|_| Error::Failed)?;
            if read == 0 {
                return Err(Error::Failed);
            }
        }
    }

    /// The receiver's status in answer to `request`.
    async fn status(&mut self, request: u64) -> Result<Value, Error> {
        loop {
            let (namespace, value) = self.next().await?;
            if namespace != CONTROL || value["requestId"].as_u64() != Some(request) {
                continue;
            }
            match value["type"].as_str() {
                Some("RECEIVER_STATUS") => return Ok(value),
                Some("LAUNCH_ERROR") => return Err(Error::NoYouTube),
                Some("INVALID_REQUEST") => return Err(Error::Unsupported),
                // For example a launch the TV first asks its owner about.
                _ => {}
            }
        }
    }

    async fn receiver(&mut self) -> Result<Value, Error> {
        let request = self.ask(json!({"type": "GET_STATUS"})).await?;
        tokio::time::timeout(ANSWER_WAIT, self.status(request))
            .await
            .unwrap_or(Err(Error::TimedOut))
    }

    async fn running(&mut self) -> Result<Option<App>, Error> {
        Ok(App::youtube(&self.receiver().await?))
    }

    async fn open_youtube(&mut self, renew: bool, opening: &dyn Fn()) -> Result<String, Error> {
        let listed = self.running().await.map_err(|error| match error {
            // It took the connection and says nothing.
            Error::TimedOut => Error::NotReachable,
            error => error,
        })?;
        if let Some(app) = listed.as_ref().filter(|_| !renew)
            && let Some(screen) = self.screen_of(app, JOIN_WAIT).await?
        {
            return Ok(screen);
        }
        // Not open, or listed and gone: closed with the TV's remote, restarted.
        opening();
        let mut app = self.launch(None).await?;
        if listed.is_some_and(|listed| listed.session == app.session) {
            if let Some(screen) = self.screen_of(&app, JOIN_WAIT).await? {
                return Ok(screen);
            }
            // The launch only brought back what does not answer.
            self.stop(&app).await?;
            app = self.launch(Some(&app.session)).await?;
        }
        if let Some(screen) = self.screen_of(&app, LOAD_WAIT).await? {
            return Ok(screen);
        }
        // Closed while it loaded, or the TV replaced it by itself.
        app = self.launch(Some(&app.session)).await?;
        self.screen_of(&app, LOAD_WAIT)
            .await?
            .ok_or(Error::AppSilent)
    }

    /// Starts YouTube and waits until it can be talked to. The app of the
    /// session `not` is on its way out.
    async fn launch(&mut self, not: Option<&str>) -> Result<App, Error> {
        let request = self
            .ask(json!({"type": "LAUNCH", "appId": YOUTUBE}))
            .await?;
        loop {
            let Ok(next) = tokio::time::timeout(LOOK_AGAIN, self.next()).await else {
                // Not every TV tells when the app is there.
                self.ask(json!({"type": "GET_STATUS"})).await?;
                continue;
            };
            let (namespace, value) = next?;
            if namespace != CONTROL {
                continue;
            }
            match value["type"].as_str() {
                // The answer, or news for everybody. The first can come before
                // the app has a transport.
                Some("RECEIVER_STATUS") => {
                    if let Some(app) =
                        App::youtube(&value).filter(|app| Some(app.session.as_str()) != not)
                    {
                        return Ok(app);
                    }
                }
                Some("LAUNCH_ERROR" | "INVALID_REQUEST")
                    if value["requestId"].as_u64() == Some(request) =>
                {
                    return Err(Error::NoYouTube);
                }
                // For example a launch the TV first asks its owner about.
                _ => {}
            }
        }
    }

    /// The screen of this app, or nothing if it closes or does not answer.
    async fn screen_of(&mut self, app: &App, wait: Duration) -> Result<Option<String>, Error> {
        self.send(&app.transport, CONNECTION, &json!({"type": "CONNECT"}))
            .await?;
        tokio::time::timeout(wait, async {
            loop {
                self.send(&app.transport, MDX, &json!({"type": "getMdxSessionStatus"}))
                    .await?;
                if let Ok(screen) = tokio::time::timeout(ASK_AGAIN, self.screen()).await {
                    return screen;
                }
            }
        })
        .await
        .unwrap_or(Ok(None))
    }

    async fn screen(&mut self) -> Result<Option<String>, Error> {
        loop {
            let (namespace, value) = self.next().await?;
            if namespace == CONNECTION && value["type"] == "CLOSE" {
                return Ok(None);
            }
            if namespace == MDX
                && value["type"] == "mdxSessionStatus"
                && let Some(screen) = value["data"]["screenId"]
                    .as_str()
                    .filter(|screen| !screen.is_empty() && screen.len() <= 1024)
            {
                return Ok(Some(screen.to_owned()));
            }
        }
    }

    async fn stop(&mut self, app: &App) -> Result<(), Error> {
        let request = self
            .ask(json!({"type": "STOP", "sessionId": app.session}))
            .await?;
        tokio::time::timeout(ANSWER_WAIT, self.status(request))
            .await
            .unwrap_or(Err(Error::TimedOut))
            .map(|_| ())
    }

    async fn close_youtube(&mut self) -> Result<(), Error> {
        let Some(app) = self.running().await? else {
            return Ok(());
        };
        self.stop(&app).await
    }

    async fn set_volume(&mut self, volume: Volume) -> Result<u8, Error> {
        let percent = match volume {
            Volume::To(percent) => percent.min(100),
            Volume::By(step) => {
                let level = self.receiver().await?["status"]["volume"]["level"]
                    .as_f64()
                    .ok_or(Error::VolumeUnavailable)?;
                (level * 100.0 + f64::from(step)).round().clamp(0.0, 100.0) as u8
            }
        };
        let level = f64::from(percent) / 100.0;
        // Turning the volume up from silence is meant to be heard.
        for volume in [json!({"level": level}), json!({"muted": percent == 0})] {
            let request = self
                .ask(json!({"type": "SET_VOLUME", "volume": volume}))
                .await?;
            tokio::time::timeout(ANSWER_WAIT, self.status(request))
                .await
                .unwrap_or(Err(Error::TimedOut))?;
        }
        Ok(percent)
    }
}

#[derive(Debug, PartialEq)]
struct App {
    transport: String,
    session: String,
}

impl App {
    /// YouTube among the applications of a receiver status.
    fn youtube(status: &Value) -> Option<Self> {
        status["status"]["applications"]
            .as_array()?
            .iter()
            .find(|app| {
                app["appId"] == YOUTUBE
                    || app["namespaces"].as_array().is_some_and(|namespaces| {
                        namespaces.iter().any(|namespace| namespace["name"] == MDX)
                    })
            })
            .and_then(|app| {
                let field = |name: &str| {
                    app[name]
                        .as_str()
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                };
                Some(Self {
                    transport: field("transportId")?,
                    session: field("sessionId")?,
                })
            })
    }
}

/// `CastMessage`: the only protobuf message used here, so it is written out by
/// hand instead of with a code generator.
#[derive(Debug, Default, PartialEq)]
struct Message {
    source: String,
    destination: String,
    namespace: String,
    /// Empty for a binary payload, which only device authentication uses.
    payload: String,
}

impl Message {
    fn encode(&self) -> Vec<u8> {
        // Field 1, the protocol version, and 5, the kind of payload, are 0.
        let mut bytes = vec![1 << 3, 0];
        for (field, text) in [
            (2, &self.source),
            (3, &self.destination),
            (4, &self.namespace),
        ] {
            write_text(&mut bytes, field, text);
        }
        bytes.extend([5 << 3, 0]);
        write_text(&mut bytes, 6, &self.payload);
        bytes
    }

    fn decode(mut bytes: &[u8]) -> Result<Self, Error> {
        let mut message = Self::default();
        while !bytes.is_empty() {
            let key = read_varint(&mut bytes)?;
            match key & 7 {
                0 => {
                    read_varint(&mut bytes)?;
                }
                1 => {
                    take(&mut bytes, 8)?;
                }
                2 => {
                    let length = usize::try_from(read_varint(&mut bytes)?)
                        .map_err(|_| Error::InvalidResponse)?;
                    let value = take(&mut bytes, length)?;
                    let field = match key >> 3 {
                        2 => &mut message.source,
                        3 => &mut message.destination,
                        4 => &mut message.namespace,
                        6 => &mut message.payload,
                        _ => continue,
                    };
                    *field = std::str::from_utf8(value)
                        .map_err(|_| Error::InvalidResponse)?
                        .to_owned();
                }
                5 => {
                    take(&mut bytes, 4)?;
                }
                _ => return Err(Error::InvalidResponse),
            }
        }
        Ok(message)
    }
}

fn write_text(bytes: &mut Vec<u8>, field: u8, text: &str) {
    bytes.push(field << 3 | 2);
    let mut length = text.len();
    while length >= 0x80 {
        bytes.push(length as u8 | 0x80);
        length >>= 7;
    }
    bytes.push(length as u8);
    bytes.extend_from_slice(text.as_bytes());
}

fn read_varint(bytes: &mut &[u8]) -> Result<u64, Error> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = take(bytes, 1)?[0];
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::InvalidResponse)
}

fn take<'a>(bytes: &mut &'a [u8], length: usize) -> Result<&'a [u8], Error> {
    let (taken, rest) = bytes
        .split_at_checked(length)
        .ok_or(Error::InvalidResponse)?;
    *bytes = rest;
    Ok(taken)
}

#[cfg(test)]
pub(crate) mod stand_in;
#[cfg(test)]
mod tests;
