//! A stand-in TV on loopback: a Cast receiver over TLS and the Lounge service
//! behind it. It can be asleep, silent, list an app that no longer answers,
//! restart its app, refuse a screen, lose the network and come back. Its
//! certificate and key are synthetic and used nowhere else.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

use super::{CONNECTION, CONTROL, HEARTBEAT, LIMIT, MDX, Message, SENDER, YOUTUBE};

/// The YouTube app as the receiver lists it.
#[derive(Clone)]
pub struct App {
    pub session: String,
    /// When its page answers. `None`: an app that is listed but gone.
    pub answers: Option<Instant>,
}

/// How a launch is announced.
#[derive(Clone, Copy, PartialEq)]
pub enum Announce {
    Answer,
    /// Only to everybody, not as the answer to the request.
    Broadcast,
    /// Not at all; the status shows it when asked.
    Never,
}

pub struct Tv {
    pub app: Option<App>,
    /// Takes connections and says nothing.
    pub silent: bool,
    pub announce: Announce,
    pub opens_in: Duration,
    pub answers_in: Duration,
    /// Whether a launch replaces an app that no longer answers.
    pub launch_replaces: bool,
    /// The app is closed while it is asked for its screen.
    pub closes_when_asked: bool,
    /// The Lounge service does not know the screen this many times.
    pub refuse_screen: u32,
    /// Requests to the Lounge service that are never answered.
    pub hang: u32,
    /// The TV's app is in its Lounge session.
    pub present: bool,
    pub video: Option<(String, f64)>,
    /// What else the TV says about the video, over what [`Tv::now_playing`] has.
    pub extra: Value,
    /// Goes on when told to stop.
    pub ignores_stop: bool,
    /// Another remote control is connected.
    pub company: bool,
    /// What the TV was told, in order.
    pub log: Vec<String>,
    apps: u32,
    channels: HashMap<String, Vec<Value>>,
}

impl Tv {
    pub fn open_app(&mut self, answers: Option<Instant>) {
        self.apps += 1;
        self.app = Some(App {
            session: format!("app-{}", self.apps),
            answers,
        });
    }

    fn say(&mut self, event: &Value) {
        for events in self.channels.values_mut() {
            events.push(event.clone());
        }
    }

    fn devices(&self) -> Value {
        let mut devices = vec![json!({"type": "REMOTE_CONTROL", "name": "YouTFast"})];
        if self.company {
            devices.push(json!({"type": "REMOTE_CONTROL", "name": "Phone", "id": "other"}));
        }
        if self.present {
            devices.push(json!({"type": "LOUNGE_SCREEN", "name": "TV"}));
        }
        json!(["loungeStatus", {"devices": Value::from(devices).to_string()}])
    }

    /// The TV's app joins or leaves the Lounge session.
    pub fn set_present(&mut self, present: bool) {
        self.present = present;
        if !present {
            self.say(&json!(["loungeScreenDisconnected", {}]));
        }
        let devices = self.devices();
        self.say(&devices);
    }

    /// The Lounge service forgets every channel.
    pub fn forget_channels(&mut self) {
        self.channels.clear();
    }

    fn now_playing(&self) -> Value {
        match &self.video {
            Some((video, at)) => {
                let mut event = json!(["nowPlaying", {"videoId": video, "state": "1",
                    "currentTime": at.to_string(), "duration": "600"}]);
                for (key, value) in self.extra.as_object().into_iter().flatten() {
                    event[1][key] = value.clone();
                }
                event
            }
            None => json!(["nowPlaying", {}]),
        }
    }

    fn command(&mut self, name: &str, request: &crate::fake_http::Request) {
        let field = |name: &str| request.field(name).unwrap_or_default();
        self.log.push(match name {
            "setPlaylist" => format!(
                "setPlaylist {} {}",
                field("req0_videoId"),
                field("req0_currentTime")
            ),
            name => name.to_owned(),
        });
        // Nobody passes it on later.
        if !self.present {
            return;
        }
        match name {
            "setPlaylist" => {
                self.video = Some((
                    field("req0_videoId"),
                    field("req0_currentTime").parse().unwrap_or(0.0),
                ));
                let playing = self.now_playing();
                self.say(&playing);
            }
            "getNowPlaying" => {
                let playing = self.now_playing();
                self.say(&playing);
            }
            "stopVideo" if !self.ignores_stop => {
                self.video = None;
                let playing = self.now_playing();
                self.say(&playing);
            }
            "getVolume" => self.say(&json!(["onVolumeChanged", {"volume": "40"}])),
            _ => {}
        }
    }
}

pub struct StandIn {
    tv: Arc<Mutex<Tv>>,
    news: Arc<Notify>,
    pub port: u16,
    pub lounge: String,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl StandIn {
    /// `asleep` is how long the Cast port stays closed.
    pub async fn start(asleep: Duration) -> Self {
        let _ = youtfast_youtube::innertube::Client::new(youtfast_youtube::innertube::http());
        let tv = Arc::new(Mutex::new(Tv {
            app: None,
            silent: false,
            announce: Announce::Answer,
            opens_in: Duration::from_millis(300),
            answers_in: Duration::from_millis(300),
            launch_replaces: true,
            closes_when_asked: false,
            refuse_screen: 0,
            hang: 0,
            present: true,
            video: None,
            extra: Value::Null,
            ignores_stop: false,
            company: false,
            log: Vec::new(),
            apps: 0,
            channels: HashMap::new(),
        }));
        let news = Arc::new(Notify::new());
        let cast = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = cast.local_addr().unwrap().port();
        let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let lounge = format!("http://{}", http.local_addr().unwrap());
        let (cast_tv, cast_news) = (tv.clone(), news.clone());
        let receiver = tokio::spawn(async move {
            let cast = if asleep.is_zero() {
                cast
            } else {
                drop(cast);
                tokio::time::sleep(asleep).await;
                TcpListener::bind(("127.0.0.1", port)).await.unwrap()
            };
            while let Ok((stream, _)) = cast.accept().await {
                tokio::spawn(receiver(stream, cast_tv.clone(), cast_news.clone()));
            }
        });
        let (http_tv, http_news) = (tv.clone(), news.clone());
        let service = tokio::spawn(async move {
            while let Ok((stream, _)) = http.accept().await {
                tokio::spawn(service(stream, http_tv.clone(), http_news.clone()));
            }
        });
        Self {
            tv,
            news,
            port,
            lounge,
            tasks: vec![receiver, service],
        }
    }

    pub fn tv(&self) -> MutexGuard<'_, Tv> {
        self.news.notify_waiters();
        self.tv.lock().unwrap()
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn tls() -> tokio_rustls::TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![include_bytes!("stand_in/cert.der").to_vec().into()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(
                include_bytes!("stand_in/key.der").to_vec().into(),
            ),
        )
        .unwrap();
    Arc::new(config).into()
}

type Tls = tokio_rustls::server::TlsStream<TcpStream>;

async fn say(stream: &mut Tls, from: &str, namespace: &str, value: Value) -> Option<()> {
    let message = Message {
        source: from.into(),
        destination: SENDER.into(),
        namespace: namespace.into(),
        payload: value.to_string(),
    }
    .encode();
    stream
        .write_all(&(message.len() as u32).to_be_bytes())
        .await
        .ok()?;
    stream.write_all(&message).await.ok()?;
    stream.flush().await.ok()
}

fn status(tv: &Tv, request: &Value) -> Value {
    let applications: Vec<Value> = tv
        .app
        .iter()
        .map(|app| {
            json!({"appId": YOUTUBE, "transportId": app.session, "sessionId": app.session,
                "namespaces": [{"name": MDX}]})
        })
        .collect();
    json!({"type": "RECEIVER_STATUS", "requestId": request,
        "status": {"applications": applications, "volume": {"level": 0.4}}})
}

async fn receiver(stream: TcpStream, tv: Arc<Mutex<Tv>>, news: Arc<Notify>) -> Option<()> {
    let mut stream = tls().accept(stream).await.ok()?;
    let mut unread = Vec::new();
    // A launch under way: when the app is open, and the request to answer.
    let mut launch: Option<(Instant, Value)> = None;
    loop {
        if let Some((at, request)) = &launch
            && Instant::now() >= *at
        {
            let (announce, answer) = {
                let mut tv = tv.lock().unwrap();
                let answers = Some(Instant::now() + tv.answers_in);
                tv.open_app(answers);
                tv.present = true;
                let request = match tv.announce {
                    Announce::Answer => request.clone(),
                    _ => json!(0),
                };
                (tv.announce, status(&tv, &request))
            };
            launch = None;
            if announce != Announce::Never {
                say(&mut stream, "receiver-0", CONTROL, answer).await?;
            }
        }
        while unread.len() >= 4 {
            let length = u32::from_be_bytes(unread[..4].try_into().unwrap()) as usize;
            assert!(length <= LIMIT);
            if unread.len() < 4 + length {
                break;
            }
            let message = Message::decode(&unread[4..4 + length]).unwrap();
            unread.drain(..4 + length);
            if tv.lock().unwrap().silent {
                continue;
            }
            let value: Value = serde_json::from_str(&message.payload).unwrap();
            let request = &value["requestId"];
            match (message.namespace.as_str(), value["type"].as_str()?) {
                (CONTROL, "GET_STATUS" | "SET_VOLUME") => {
                    let answer = status(&tv.lock().unwrap(), request);
                    say(&mut stream, "receiver-0", CONTROL, answer).await?;
                }
                (CONTROL, "LAUNCH") => {
                    let running = {
                        let mut tv = tv.lock().unwrap();
                        tv.log.push("LAUNCH".into());
                        let stays = tv
                            .app
                            .as_ref()
                            .is_some_and(|app| app.answers.is_some() || !tv.launch_replaces);
                        if !stays {
                            tv.app = None;
                            launch = Some((Instant::now() + tv.opens_in, request.clone()));
                        }
                        stays.then(|| status(&tv, request))
                    };
                    if let Some(running) = running {
                        say(&mut stream, "receiver-0", CONTROL, running).await?;
                    }
                }
                (CONTROL, "STOP") => {
                    let answer = {
                        let mut tv = tv.lock().unwrap();
                        tv.log.push("STOP".into());
                        tv.app = None;
                        tv.video = None;
                        tv.set_present(false);
                        status(&tv, request)
                    };
                    news.notify_waiters();
                    say(&mut stream, "receiver-0", CONTROL, answer).await?;
                }
                (MDX, "getMdxSessionStatus") => {
                    let answers = {
                        let mut tv = tv.lock().unwrap();
                        if tv.closes_when_asked {
                            tv.closes_when_asked = false;
                            tv.app = None;
                            None
                        } else {
                            Some(tv.app.as_ref().is_some_and(|app| {
                                app.session == message.destination
                                    && app.answers.is_some_and(|at| Instant::now() >= at)
                            }))
                        }
                    };
                    let from = message.destination.clone();
                    match answers {
                        None => {
                            say(&mut stream, &from, CONNECTION, json!({"type": "CLOSE"})).await?;
                        }
                        Some(true) => {
                            let screen = json!({"type": "mdxSessionStatus",
                                "data": {"screenId": "synthetic-screen"}});
                            say(&mut stream, &from, MDX, screen).await?;
                        }
                        Some(false) => {}
                    }
                }
                (HEARTBEAT | CONNECTION, _) => {}
                (namespace, kind) => panic!("unknown message {namespace} {kind}"),
            }
        }
        let wait = Duration::from_millis(50);
        match tokio::time::timeout(wait, stream.read_buf(&mut unread)).await {
            Ok(Ok(0) | Err(_)) => return None,
            Ok(Ok(_)) | Err(_) => {}
        }
    }
}

async fn service(mut stream: TcpStream, tv: Arc<Mutex<Tv>>, news: Arc<Notify>) -> Option<()> {
    let request = crate::fake_http::read(&mut stream).await?;
    let hangs = {
        let mut tv = tv.lock().unwrap();
        let hangs = tv.hang > 0;
        tv.hang = tv.hang.saturating_sub(1);
        hangs
    };
    if hangs {
        // The caller gives up, or the test ends.
        let _ = stream.read(&mut [0]).await;
        return None;
    }
    let (status, body) = answer(&request, &tv, &news).await;
    let head = format!(
        "HTTP/1.1 {status} Stand-in\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.ok()?;
    stream.write_all(body.as_bytes()).await.ok()?;
    stream.shutdown().await.ok()
}

async fn answer(
    request: &crate::fake_http::Request,
    tv: &Mutex<Tv>,
    news: &Notify,
) -> (u16, String) {
    if request.path.ends_with("/get_lounge_token_batch") {
        let mut tv = tv.lock().unwrap();
        if tv.refuse_screen > 0 {
            tv.refuse_screen -= 1;
            return (200, json!({"screens": []}).to_string());
        }
        return (200, json!({"screens": [{"loungeToken": "t"}]}).to_string());
    }
    let Some(sid) = request.param("SID").map(str::to_owned) else {
        let mut tv = tv.lock().unwrap();
        let sid = format!("sid-{}", rand::random::<u64>());
        let devices = tv.devices();
        let first = vec![json!(["c", sid]), json!(["S", "g"]), devices];
        tv.channels.insert(sid, first.clone());
        return (200, rows(&first, 0));
    };
    if !tv.lock().unwrap().channels.contains_key(&sid) {
        return (410, String::new());
    }
    if let Some(command) = request.field("req0__sc") {
        tv.lock().unwrap().command(&command, request);
        news.notify_waiters();
        return (200, String::new());
    }
    if request.field("TYPE").as_deref() == Some("terminate") {
        tv.lock().unwrap().channels.remove(&sid);
        return (200, String::new());
    }
    let from = request.param("AID").unwrap().parse::<usize>().unwrap() + 1;
    let end = Instant::now() + Duration::from_secs(25);
    loop {
        {
            let mut tv = tv.lock().unwrap();
            let Some(events) = tv.channels.get_mut(&sid) else {
                return (410, String::new());
            };
            if Instant::now() >= end {
                events.push(json!(["noop"]));
            }
            if events.len() > from {
                return (200, rows(&events[from..], from));
            }
        }
        let _ = tokio::time::timeout(Duration::from_millis(50), news.notified()).await;
    }
}

/// Events as the service numbers them.
fn rows(events: &[Value], from: usize) -> String {
    let rows: Vec<Value> = events
        .iter()
        .enumerate()
        .map(|(index, event)| json!([from + index, event]))
        .collect();
    let rows = Value::from(rows).to_string();
    format!("{}\n{rows}", rows.len())
}
