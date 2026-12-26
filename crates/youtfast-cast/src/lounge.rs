//! YouTube on TV's Lounge transport. This is independent of the InnerTube
//! account session: pairing identifiers and tokens live only in this worker.
//! Protocol references: ytcast/youtube/remote.go and casttube/YouTubeSession.py.
//! No browser data, cookies, response bodies or transport errors are exported.

use std::time::{Duration, Instant};

use serde_json::Value;
use youtfast_youtube::backoff::{RequestGate, RequestIntent};

use super::{Control, Error, Playback, Sponsor};

pub(super) const BASE: &str = "https://www.youtube.com/api/lounge";
const LIMIT: usize = 256 * 1024;
/// How long one request waits for the TV to say something.
const LISTEN: Duration = Duration::from_secs(50);
/// Failures in a row, up to [`PAUSE`] apart, before the TV counts as gone: some
/// minutes, since it plays on while this device is out of reach.
const FAILURES: u32 = 30;
const PAUSE: Duration = Duration::from_secs(8);
/// How long a TV that left the session may take to come back.
const AWAY: Duration = Duration::from_secs(8);
/// One request, and how often it is made before YouTube counts as out of reach.
/// A connection can be dead without saying so, after a sleep or on another
/// access point; the next try uses a new one.
const REQUEST: Duration = Duration::from_secs(4);
const TRIES: usize = 3;
/// For the TV to join its session, and for news of the video sent to it.
const JOIN: Duration = Duration::from_secs(3);
const NEWS: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Status {
    video: Option<String>,
    state: Option<i64>,
    seconds: Option<f64>,
    duration: Option<f64>,
    volume: Option<f64>,
    ad: bool,
    /// Something to report came since the last [`Session::report`].
    news: bool,
    /// And `seconds` came with it.
    moved: bool,
    /// Whether the TV is in the session, as far as it is known.
    screen: Option<bool>,
    /// The TV left the session, and when.
    left: Option<Instant>,
    /// It came back and has not said yet what it plays.
    returned: bool,
    /// It came back with nothing to play: its app was started anew.
    empty: bool,
    /// The TV said that no video is open.
    nothing: bool,
    /// The other remote controls in the session, by their identifiers.
    others: Vec<String>,
    /// What the TV plays in order, as far as it says.
    list: Vec<String>,
}

impl Status {
    fn sponsor_target(
        &self,
        video: &str,
        segments: &[youtfast_core::model::Segment],
        categories: &youtfast_core::model::SponsorCategories,
    ) -> Option<f64> {
        if self.video.as_deref() != Some(video) || self.state != Some(1) || self.ad {
            return None;
        }
        super::sponsor_target(self.seconds?, segments, categories)
    }
}

/// Videos the TV has not said anything about yet.
struct Sent {
    videos: Vec<String>,
    seconds: u32,
    asked: u8,
}

pub struct Session {
    /// [`BASE`]; tests point it at a local server.
    base: String,
    gate: RequestGate,
    client: reqwest::Client,
    screen: String,
    token: String,
    id: String,
    sid: String,
    gsid: String,
    rid: u64,
    offset: u64,
    aid: u64,
    status: Status,
    failures: u32,
    /// What was heard is old; ask the TV before listening on.
    ask_first: bool,
    sent: Option<Sent>,
    /// The TV joined after the videos were sent, so it never got them.
    send_again: bool,
    /// [`AWAY`]; tests shorten it.
    away: Duration,
    /// The user was told that the connection is lost.
    lost: bool,
}

fn client() -> Result<reqwest::Client, Error> {
    youtfast_youtube::innertube::http()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(REQUEST)
        .build()
        .map_err(|_| Error::Unavailable)
}

impl Session {
    pub async fn connect(screen: &str, gate: &RequestGate) -> Result<Self, Error> {
        let client = client()?;
        let mut session = Self {
            base: super::place::lounge(),
            gate: gate.clone(),
            client,
            screen: screen.to_owned(),
            token: String::new(),
            id: format!("youtfast-{:016x}", rand::random::<u64>()),
            sid: String::new(),
            gsid: String::new(),
            rid: 1,
            offset: 0,
            aid: 0,
            status: Status::default(),
            failures: 0,
            ask_first: false,
            sent: None,
            send_again: false,
            away: AWAY,
            lost: false,
        };
        session.bind().await?;
        Ok(session)
    }

    /// Whether the next video can use this connection.
    pub(super) fn healthy(&self) -> bool {
        self.failures == 0 && self.status.left.is_none() && self.status.screen != Some(false)
    }

    fn renew_client(&mut self) {
        if let Ok(client) = client() {
            self.client = client;
        }
    }

    /// Waits a moment for a TV that is known not to be there yet. One that does
    /// not come is sent the video all the same, and again if it joins later.
    pub(super) async fn await_screen(&mut self) -> Result<(), Error> {
        let end = Instant::now() + JOIN;
        while self.status.screen == Some(false) && Instant::now() < end {
            let left = end.saturating_duration_since(Instant::now());
            match self.poll_once(left).await {
                Ok(()) | Err(Error::TimedOut) => {}
                Err(Error::YouTubePaused) => return Err(Error::YouTubePaused),
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// [`Self::listen`] asks what the TV plays and how loud.
    pub(super) fn ask_soon(&mut self) {
        self.ask_first = true;
    }

    /// A fresh token and channel for the same screen. An idle channel expires
    /// on YouTube's side; the TV keeps playing meanwhile.
    async fn bind(&mut self) -> Result<(), Error> {
        for _ in 0..TRIES {
            match self.bind_once().await {
                Err(Error::Offline | Error::TimedOut) => self.renew_client(),
                result => return result,
            }
        }
        Err(Error::Offline)
    }

    async fn bind_once(&mut self) -> Result<(), Error> {
        let data = fetch(
            &self.gate,
            self.client
                .post(format!("{}/pairing/get_lounge_token_batch", self.base))
                .form(&[("screen_ids", self.screen.as_str())]),
        )
        .await?;
        let value: Value = serde_json::from_slice(&data).map_err(|_| Error::InvalidResponse)?;
        self.token = value["screens"][0]["loungeToken"]
            .as_str()
            .filter(|token| !token.is_empty() && token.len() < 8192)
            .ok_or(Error::ConnectionExpired)?
            .to_owned();
        self.sid.clear();
        self.gsid.clear();
        self.rid = 1;
        self.offset = 0;
        self.aid = 0;
        let query = vec![
            ("CVER", "1".into()),
            ("RID", "1".into()),
            ("VER", "8".into()),
            ("app", "youtube-desktop".into()),
            ("device", "REMOTE_CONTROL".into()),
            ("id", self.id.clone()),
            ("name", "YouTFast".into()),
            ("loungeIdToken", self.token.clone()),
        ];
        let data = fetch(
            &self.gate,
            self.client
                .post(format!("{}/bc/bind", self.base))
                .query(&query)
                .header("Content-Length", "0"),
        )
        .await?;
        self.read(&data)?;
        if self.sid.is_empty() || self.gsid.is_empty() {
            return Err(Error::InvalidResponse);
        }
        Ok(())
    }

    fn query(&self) -> Vec<(&'static str, String)> {
        vec![
            ("app", "youtube-desktop".into()),
            ("device", "REMOTE_CONTROL".into()),
            ("id", self.id.clone()),
            ("name", "YouTFast".into()),
            ("CVER", "1".into()),
            ("RID", self.rid.to_string()),
            ("SID", self.sid.clone()),
            ("VER", "8".into()),
            ("gsessionid", self.gsid.clone()),
            ("loungeIdToken", self.token.clone()),
        ]
    }

    async fn command(&mut self, command: &str, values: &[(&str, String)]) -> Result<(), Error> {
        match self.send(command, values).await {
            // It may have arrived, and twice would queue the video twice.
            Err(Error::TimedOut) if matches!(command, "addVideo" | "insertVideo") => {
                Err(Error::TimedOut)
            }
            Err(error @ (Error::ConnectionExpired | Error::Offline | Error::TimedOut)) => {
                if error != Error::ConnectionExpired {
                    self.renew_client();
                }
                self.bind().await?;
                // The new channel only tells what changes from now on.
                self.ask_first = true;
                self.send(command, values).await
            }
            result => result,
        }
    }

    async fn send(&mut self, command: &str, values: &[(&str, String)]) -> Result<(), Error> {
        self.rid += 1;
        // Reserve the offset before awaiting: cancellation must not reuse it.
        self.offset += 1;
        let mut form = vec![
            ("count".into(), "1".into()),
            ("ofs".into(), self.offset.to_string()),
            ("req0__sc".into(), command.into()),
        ];
        form.extend(
            values
                .iter()
                .map(|(key, value)| (format!("req0_{key}"), value.clone())),
        );
        let data = fetch(
            &self.gate,
            self.client
                .post(format!("{}/bc/bind", self.base))
                .query(&self.query())
                .form(&form),
        )
        .await?;
        self.read(&data)
    }

    /// A long poll that ends without events is not an error.
    async fn poll(&mut self) -> Result<(), Error> {
        match self.poll_once(Duration::from_secs(6)).await {
            Err(Error::TimedOut) => Ok(()),
            Err(Error::ConnectionExpired) => self.bind().await,
            result => result,
        }
    }

    async fn poll_once(&mut self, wait: Duration) -> Result<(), Error> {
        let mut query = self.query();
        query.retain(|(key, _)| *key != "RID");
        query.extend([
            ("RID", "rpc".into()),
            ("AID", self.aid.to_string()),
            ("CI", "1".into()),
            ("TYPE", "xmlhttp".into()),
            ("t", "1".into()),
            ("v", "2".into()),
        ]);
        let data = fetch(
            &self.gate,
            self.client
                .post(format!("{}/bc/bind", self.base))
                .query(&query)
                .header("Content-Length", "0")
                .timeout(wait),
        )
        .await?;
        self.read(&data)
    }

    /// Polls until `ready` holds or `tries` polls pass.
    async fn wait(&mut self, tries: usize, ready: impl Fn(&Status) -> bool) -> Result<(), Error> {
        for _ in 0..tries {
            if ready(&self.status) {
                break;
            }
            self.poll().await?;
        }
        Ok(())
    }

    /// Plays the first video, then the others by itself. It may take a while
    /// to show: an ad or the TV's "Who's watching?" screen can come first.
    pub async fn play(&mut self, videos: &[String], seconds: u32) -> Result<(), Error> {
        let first = videos.first().ok_or(Error::InvalidRequest)?;
        self.status = Status {
            volume: self.status.volume,
            screen: self.status.screen,
            left: self.status.left,
            others: std::mem::take(&mut self.status.others),
            ..Status::default()
        };
        self.send_again = false;
        self.sent = Some(Sent {
            videos: videos.to_vec(),
            seconds,
            asked: 0,
        });
        self.command(
            "setPlaylist",
            &[
                ("videoId", first.clone()),
                ("videoIds", videos.join(",")),
                ("currentTime", seconds.to_string()),
                ("currentIndex", "0".into()),
            ],
        )
        .await
    }

    /// Adds a video right after the one playing, or last.
    pub async fn queue(&mut self, video: &str, next: bool) -> Result<(), Error> {
        let command = if next { "insertVideo" } else { "addVideo" };
        self.command(command, &[("videoId", video.into())]).await
    }

    /// Asks what the TV plays and how loud; [`Self::listen`] hears the answer.
    pub async fn ask(&mut self) -> Result<(), Error> {
        self.command("getNowPlaying", &[]).await?;
        self.ask_volume().await
    }

    pub async fn ask_volume(&mut self) -> Result<(), Error> {
        self.command("getVolume", &[]).await
    }

    /// Asks what the TV shows after joining it, and tells it in any case: a TV
    /// that is not there does not answer.
    pub(super) async fn look(&mut self) -> Result<(), Error> {
        self.ask().await?;
        self.status.news = true;
        Ok(())
    }

    /// Stops the TV if it plays one of `videos`; anything else is somebody
    /// else's by now. Returns whether the TV was heard to have stopped.
    pub(super) async fn finish(&mut self, videos: &[String]) -> Result<bool, Error> {
        let ours = |status: &Status| {
            let playing = status.video.as_ref();
            playing.is_some_and(|video| videos.contains(video))
        };
        let just_sent = self.sent.take().is_some();
        let known = just_sent || self.healthy() && ours(&self.status);
        // At once on the connection there is. If that is dead, what the TV
        // plays may be old, so it is asked first on the new one.
        let told = known
            && match self.send("stopVideo", &[]).await {
                Err(Error::YouTubePaused) => return Err(Error::YouTubePaused),
                result => result.is_ok(),
            };
        if !told {
            self.renew_client();
            self.hear_anew(Duration::from_secs(5)).await?;
            if !ours(&self.status) && !just_sent {
                return Ok(true);
            }
            self.command("stopVideo", &[]).await?;
        }
        for _ in 0..4 {
            self.hear_anew(Duration::from_secs(1)).await?;
            let plays = matches!(self.status.state, Some(1 | 3 | 1081));
            if self.status.nothing || self.status.video.is_some() && !plays {
                return Ok(true);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Ok(false)
    }

    /// What the TV shows now, not what it said before.
    async fn hear_anew(&mut self, wait: Duration) -> Result<(), Error> {
        self.status.video = None;
        self.status.state = None;
        self.status.nothing = false;
        self.command("getNowPlaying", &[]).await?;
        let heard = |status: &Status| status.nothing || status.video.is_some();
        tokio::time::timeout(wait, self.wait(3, heard))
            .await
            .unwrap_or(Ok(()))
    }

    /// Ends this device's part in the session. The TV plays on.
    pub async fn leave(&mut self) -> Result<(), Error> {
        self.rid += 1;
        fetch(
            &self.gate,
            self.client
                .post(format!("{}/bc/bind", self.base))
                .query(&self.query())
                .form(&[
                    ("ui", ""),
                    ("TYPE", "terminate"),
                    (
                        "clientDisconnectReason",
                        "MDX_SESSION_DISCONNECT_REASON_DISCONNECTED_BY_USER",
                    ),
                ]),
        )
        .await
        .map(|_| ())
    }

    pub(super) fn heard_volume(&mut self, percent: u8) {
        self.status.volume = Some(f64::from(percent));
        self.status.news = true;
    }

    /// After a sleep: connections made before it may be dead without saying
    /// so, and the TV went on. [`Self::listen`] then asks what it plays now.
    pub(super) fn refresh(&mut self) {
        self.renew_client();
        self.failures = 0;
        // It may have come and gone meanwhile.
        self.status.left = None;
        self.ask_first = true;
    }

    /// Waits until the TV says something new, or `None` once it left. Safe to
    /// drop at any point: events not acknowledged come again.
    pub async fn listen(&mut self) -> Option<Playback> {
        loop {
            let away = self.status.left.map(|left| left.elapsed());
            if self.status.empty || away.is_some_and(|away| away >= self.away) {
                return None;
            }
            if let Some(playback) = self.report() {
                return Some(playback);
            }
            if self.failures > 0 {
                let pause = Duration::from_secs(1 << self.failures.min(5));
                tokio::time::sleep(pause.min(PAUSE)).await;
            }
            // How long silence is no reason to do something.
            let wait = match (away, &self.sent) {
                (Some(away), _) => self.away.saturating_sub(away),
                (None, Some(sent)) if sent.asked < 3 => NEWS,
                (None, _) => LISTEN,
            };
            let asking = self.ask_first;
            let heard = if self.send_again
                && let Some(sent) = self.sent.take()
            {
                self.play(&sent.videos, sent.seconds).await
            } else if self.ask_first {
                // The network can take a moment to come back, so an answer
                // that does not come counts as a failure here.
                let asked = self.ask().await;
                self.ask_first = asked.is_err();
                asked
            } else {
                match self.poll_once(wait).await {
                    // Nothing happened, or the connection is dead: the answer
                    // to a question on a new one tells.
                    Err(Error::TimedOut) if wait == LISTEN => {
                        self.renew_client();
                        self.ask_first = true;
                        Ok(())
                    }
                    Err(Error::TimedOut) => {
                        if let Some(sent) = &mut self.sent {
                            sent.asked = sent.asked.saturating_add(1);
                            self.ask_first = true;
                        }
                        Ok(())
                    }
                    result => result,
                }
            };
            let heard = match heard {
                Err(Error::ConnectionExpired) => match self.bind().await {
                    // The new channel only tells what changes from now on.
                    Ok(()) => self.ask().await,
                    error => error,
                },
                result => result,
            };
            match heard {
                Ok(()) => {
                    // The TV went on meanwhile.
                    if self.failures > 0 && !asking {
                        self.ask_first = true;
                    }
                    self.failures = 0;
                    if std::mem::take(&mut self.lost) {
                        super::connect::note("connection back", Instant::now());
                        self.status.news = true;
                    }
                }
                Err(Error::YouTubePaused) => {
                    // YouTube asked for a pause; the TV is still there.
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
                Err(error) => {
                    self.failures += 1;
                    self.renew_client();
                    if self.failures >= FAILURES {
                        return None;
                    }
                    // One refused request says little; `Offline` comes after
                    // several tries.
                    let lost = error == Error::Offline || self.failures > 1;
                    if lost && !std::mem::replace(&mut self.lost, true) {
                        super::connect::note("connection lost", Instant::now());
                        self.status.news = true;
                    }
                }
            }
        }
    }

    fn report(&mut self) -> Option<Playback> {
        if !std::mem::take(&mut self.status.news) {
            return None;
        }
        let moved = std::mem::take(&mut self.status.moved);
        let status = &self.status;
        Some(Playback {
            video: status.video.clone(),
            playing: matches!(status.state, Some(1 | 1081)),
            waiting: matches!(status.state, Some(3 | 5)),
            position: status.seconds.filter(|_| moved),
            duration: status.duration,
            volume: status.volume,
            ad: status.ad || status.state == Some(1081),
            lost: self.lost,
            nothing: status.nothing,
            closed: status.screen == Some(false) && status.left.is_none(),
            others: !status.others.is_empty(),
            list: status.list.clone(),
        })
    }

    /// Always request fresh telemetry; a cached position must never trigger a seek.
    pub async fn skip_sponsor(
        &mut self,
        video: &str,
        segments: &[youtfast_core::model::Segment],
        categories: &youtfast_core::model::SponsorCategories,
        enabled: &std::sync::atomic::AtomicBool,
    ) -> Result<Sponsor, Error> {
        self.status.video = None;
        self.status.state = None;
        self.status.seconds = None;
        self.command("getNowPlaying", &[]).await?;
        self.wait(3, |status| {
            status.video.is_some() && status.state.is_some() && status.seconds.is_some()
        })
        .await?;
        let next_in = self
            .status
            .seconds
            .filter(|_| self.status.video.as_deref() == Some(video))
            .and_then(|at| super::next_segment_in(at, segments, categories));
        let Some(end) = self.status.sponsor_target(video, segments, categories) else {
            return Ok(Sponsor {
                skipped: None,
                next_in,
            });
        };
        if !enabled.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(Sponsor::default());
        }
        self.command("seekTo", &[("newTime", end.to_string())])
            .await?;
        // Do not reuse the pre-seek position while waiting for a TV event.
        self.status.seconds = None;
        Ok(Sponsor {
            skipped: Some(end),
            next_in: super::next_segment_in(end, segments, categories),
        })
    }

    pub async fn control(&mut self, control: Control) -> Result<(), Error> {
        match control {
            Control::Play => self.command("play", &[]).await,
            Control::Pause => self.command("pause", &[]).await,
            Control::Forward | Control::Rewind => {
                self.status.seconds = None;
                self.command("getNowPlaying", &[]).await?;
                self.wait(3, |status| status.seconds.is_some()).await?;
                let at = self.status.seconds.ok_or(Error::Unconfirmed)?;
                let target = (at
                    + if control == Control::Forward {
                        10.0
                    } else {
                        -10.0
                    })
                .max(0.0);
                self.command("seekTo", &[("newTime", target.to_string())])
                    .await
            }
            Control::SeekTo(seconds) => {
                self.command("seekTo", &[("newTime", seconds.to_string())])
                    .await
            }
            Control::Volume(percent) => {
                self.command(
                    "setVolume",
                    &[("volume", percent.to_string()), ("muted", "false".into())],
                )
                .await?;
                self.status.volume = Some(f64::from(percent));
                Ok(())
            }
            Control::VolumeUp | Control::VolumeDown => {
                // A TV whose sound goes to a receiver may not answer; the last
                // volume it reported is then the base.
                let known = self.status.volume.take();
                self.command("getVolume", &[]).await?;
                self.wait(3, |status| status.volume.is_some()).await?;
                let volume = self
                    .status
                    .volume
                    .or(known)
                    .ok_or(Error::VolumeUnavailable)?;
                let target = (volume
                    + if control == Control::VolumeUp {
                        10.0
                    } else {
                        -10.0
                    })
                .clamp(0.0, 100.0);
                self.command(
                    "setVolume",
                    &[("volume", target.to_string()), ("muted", "false".into())],
                )
                .await?;
                self.status.volume = Some(target);
                Ok(())
            }
            Control::Stop => self.command("stopVideo", &[]).await,
        }
    }

    fn read(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for packet in packets(bytes)? {
            let rows = packet.as_array().ok_or(Error::InvalidResponse)?;
            for row in rows {
                if let Some(sequence) = row[0].as_u64() {
                    self.aid = self.aid.max(sequence);
                }
                let event = &row[1];
                let name = event[0].as_str().unwrap_or_default();
                let data = &event[1];
                #[cfg(test)]
                eprintln!(
                    "Lounge event: {}",
                    match name {
                        "c" | "S" => "session",
                        "nowPlaying" => "now-playing",
                        "onStateChange" => "state",
                        "onVolumeChanged" => "volume",
                        "noop" => "keepalive",
                        "loungeStatus" => "screen-list",
                        "playlistModified" => "playlist-updated",
                        "onAutoplayModeChanged" => "autoplay-setting",
                        "gracefulReconnect" => "reconnect",
                        "onPlaybackQualityChanged" => "quality",
                        "onAdStateChange" => "advertisement",
                        "onError" => "player-error",
                        _ => "other",
                    }
                );
                match name {
                    "c" => self.sid = data.as_str().unwrap_or_default().to_owned(),
                    "S" => self.gsid = data.as_str().unwrap_or_default().to_owned(),
                    "nowPlaying" | "onStateChange" => {
                        self.status.news = true;
                        let video = data["videoId"].as_str().filter(|video| !video.is_empty());
                        if name == "nowPlaying" {
                            self.status.empty = self.status.returned && video.is_none();
                            self.status.returned = false;
                            self.status.nothing = video.is_none();
                            if video.is_none() {
                                self.status.video = None;
                                self.status.state = None;
                            }
                        }
                        if let Some(video) = video {
                            self.present(true);
                            self.status.nothing = false;
                            if self
                                .sent
                                .as_ref()
                                .is_some_and(|sent| sent.videos.iter().any(|sent| sent == video))
                            {
                                self.sent = None;
                            }
                            if self.status.video.as_deref() != Some(video) {
                                self.status.seconds = None;
                                self.status.state = None;
                                self.status.duration = None;
                                self.status.ad = false;
                            }
                            self.status.video = Some(video.into());
                        }
                        if let Some(state) = number(&data["state"]) {
                            self.status.state = Some(state as i64);
                        }
                        if let Some(time) = number(&data["currentTime"]).filter(|v| *v >= 0.0) {
                            self.status.seconds = Some(time);
                            self.status.moved = true;
                        }
                        if let Some(duration) = number(&data["duration"]).filter(|v| *v > 0.0) {
                            self.status.duration = Some(duration);
                        }
                        self.heard_list(data);
                    }
                    "playlistModified" => {
                        self.heard_list(data);
                        self.status.news = true;
                    }
                    "adPlaying" | "onAdStateChange" => {
                        self.status.news = true;
                        // Only an explicit end/skip event clears an observed ad.
                        self.status.ad =
                            !matches!(number(&data["adState"]), Some(-1.0 | 0.0 | 1082.0));
                    }
                    "onVolumeChanged" => {
                        if let Some(volume) =
                            number(&data["volume"]).filter(|v| (0.0..=100.0).contains(v))
                        {
                            self.status.volume = Some(volume);
                            self.status.news = true;
                        }
                    }
                    "loungeStatus" => {
                        if let Some(present) = screen_listed(&data["devices"]) {
                            self.present(present);
                        }
                        let others = others(&data["devices"], &self.id);
                        self.status.news |= others != self.status.others;
                        self.status.others = others;
                    }
                    "remoteConnected" => {
                        if let Some(id) = other(data, &self.id)
                            && !self.status.others.contains(&id)
                        {
                            self.status.others.push(id);
                            self.status.news = true;
                        }
                    }
                    "remoteDisconnected" => {
                        let gone = data["id"].as_str().unwrap_or_default();
                        self.status.others.retain(|id| id != gone);
                        self.status.news = true;
                    }
                    "loungeScreenConnected" => self.present(true),
                    "loungeScreenDisconnected" => {
                        self.present(false);
                        self.status.left.get_or_insert_with(Instant::now);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// The TV's list, if it is told whole.
    fn heard_list(&mut self, data: &Value) {
        let Some(list) = data["videoIds"].as_str() else {
            return;
        };
        let list = list.split(',').filter(|id| super::video_id(id));
        self.status.list = list.take(200).map(str::to_owned).collect();
    }

    fn present(&mut self, present: bool) {
        let joined = present && self.status.screen.replace(present) == Some(false);
        if !present {
            self.status.screen = Some(false);
            return;
        }
        if joined && self.sent.is_some() {
            self.send_again = true;
        } else if self.status.left.is_some() {
            self.status.returned = true;
            self.ask_first = true;
        } else if joined {
            // YouTube was opened on a TV that is only watched.
            self.ask_first = true;
        }
        self.status.left = None;
    }
}

/// Whether a TV is among the devices of a session, which come as JSON in a
/// text. Nothing if they cannot be read.
fn screen_listed(devices: &Value) -> Option<bool> {
    let parsed: Value = serde_json::from_str(devices.as_str()?).ok()?;
    let devices = parsed.as_array()?;
    Some(
        devices
            .iter()
            .any(|device| device["type"] == "LOUNGE_SCREEN"),
    )
}

/// The other remote controls among the devices of a session. A remote of this
/// app counts as this one: an earlier run that was killed stays listed.
fn others(devices: &Value, own: &str) -> Vec<String> {
    let parsed: Option<Value> = devices
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok());
    let devices = parsed.as_ref().and_then(Value::as_array);
    let devices = devices.into_iter().flatten();
    devices.filter_map(|device| other(device, own)).collect()
}

fn other(device: &Value, own: &str) -> Option<String> {
    let id = device["id"].as_str().filter(|id| *id != own)?;
    (device["type"] == "REMOTE_CONTROL" && device["name"] != "YouTFast").then(|| id.to_owned())
}

/// Exchanges the code shown under the TV's "Link with TV code" for its screen
/// and name. The code itself is used once and not kept.
pub async fn link(code: &str, gate: &RequestGate) -> Result<(String, String), Error> {
    let code: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if code.len() != 12 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::InvalidCode);
    }
    let client = client()?;
    let data = fetch(
        gate,
        client
            .post(format!("{BASE}/pairing/get_screen"))
            .form(&[("pairing_code", code.as_str())]),
    )
    .await
    .map_err(|error| match error {
        Error::ConnectionExpired => Error::InvalidCode,
        error => error,
    })?;
    screen(&data)
}

fn screen(data: &[u8]) -> Result<(String, String), Error> {
    let value: Value = serde_json::from_slice(data).map_err(|_| Error::InvalidResponse)?;
    let screen = value["screen"]["screenId"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 1024)
        .ok_or(Error::InvalidCode)?
        .to_owned();
    let name: String = value["screen"]["name"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let name = name.trim();
    Ok((
        screen,
        if name.is_empty() {
            "YouTube on TV".into()
        } else {
            name.into()
        },
    ))
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}

fn packets(mut bytes: &[u8]) -> Result<Vec<Value>, Error> {
    let mut packets = Vec::new();
    while !bytes.is_empty() {
        // BrowserChannel may return more than one length-prefixed JSON packet.
        let start = bytes.iter().position(|c| *c == b'[');
        let Some(start) = start else {
            if bytes.iter().all(u8::is_ascii_whitespace) {
                break;
            }
            return Err(Error::InvalidResponse);
        };
        if !bytes[..start]
            .iter()
            .all(|c| c.is_ascii_digit() || c.is_ascii_whitespace())
        {
            return Err(Error::InvalidResponse);
        }
        let mut values = serde_json::Deserializer::from_slice(&bytes[start..]).into_iter::<Value>();
        let value = values
            .next()
            .ok_or(Error::InvalidResponse)?
            .map_err(|_| Error::InvalidResponse)?;
        bytes = &bytes[start + values.byte_offset()..];
        packets.push(value);
        if packets.len() > 128 {
            return Err(Error::InvalidResponse);
        }
    }
    Ok(packets)
}

async fn fetch(gate: &RequestGate, request: reqwest::RequestBuilder) -> Result<Vec<u8>, Error> {
    let permit = gate
        .begin(RequestIntent::Background)
        .map_err(|_| Error::YouTubePaused)?;
    let mut response = request
        .header("Origin", "https://www.youtube.com")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/132.0.0.0 Safari/537.36")
        .send()
        .await
        .map_err(|error| {
            #[cfg(test)]
            eprintln!(
                "Lounge transport failure: connect={}, timeout={}, body={}",
                error.is_connect(),
                error.is_timeout(),
                error.is_body()
            );
            if error.is_timeout() { Error::TimedOut } else { Error::Offline }
        })?;
    #[cfg(test)]
    eprintln!("Lounge response status: {}", response.status().as_u16());
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        permit.limited_from_header(
            response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok()),
        );
        return Err(Error::YouTubePaused);
    }
    if matches!(response.status().as_u16(), 400 | 401 | 403 | 404 | 410) {
        return Err(Error::ConnectionExpired);
    }
    if !response.status().is_success() {
        return Err(Error::Failed);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            Error::TimedOut
        } else {
            Error::Offline
        }
    })? {
        if bytes.len() + chunk.len() > LIMIT {
            return Err(Error::InvalidResponse);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
