//! Casting to TVs: Google Cast and DIAL open YouTube on the TV, and the Lounge
//! service plays the videos there. No account cookies or TV addresses are saved.
//! A lazy worker runs the commands outside the UI and YouTube session runtime,
//! and between commands listens to what the TV plays.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::mpsc;
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(75);
/// Opening the TV's YouTube app from standby and joining it.
const START_DEADLINE: Duration = Duration::from_secs(120);
/// More commands than fingers can queue while one is on its way.
const QUEUE: usize = 32;

use youtfast_youtube::backoff::RequestGate;

mod castv2;
mod dial;
#[cfg(test)]
mod fake_http;
pub mod lounge;
mod place;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Protocol {
    GoogleCast,
    YouTube {
        endpoint: url::Url,
    },
    /// Linked with the code the TV's YouTube app shows. Reached through
    /// YouTube's servers, so it works across networks; `host` is unused.
    Linked {
        screen: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub host: IpAddr,
    pub name: String,
    pub protocol: Protocol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Scan,
    FindYouTube(String),
    Link(String),
    /// Forgets a TV linked with a code.
    Forget(Device),
    Start(Device),
    Control(Control),
    Disconnect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Play,
    Pause,
    Rewind,
    Forward,
    VolumeDown,
    VolumeUp,
    /// Seconds from the start.
    SeekTo(u32),
    /// 0 to 100.
    Volume(u8),
    Stop,
}

impl Control {
    /// A newer one of the same kind makes this one pointless: a dragged
    /// slider sends many.
    fn replaced_by(self, newer: Self) -> bool {
        matches!(
            (self, newer),
            (Self::SeekTo(_), Self::SeekTo(_)) | (Self::Volume(_), Self::Volume(_))
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Failed,
    TimedOut,
    InvalidResponse,
    Unconfirmed,
    InvalidRequest,
    NoYouTube,
    ConnectionExpired,
    Unsupported,
    InvalidCode,
    VolumeUnavailable,
    YouTubePaused,
}

impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::YouTubePaused => youtfast_core::privacy::YOUTUBE_RATE_LIMITED,
            Self::Unavailable => "Could not start the TV connection. Try again.",
            Self::Failed => "The TV command failed. Check the TV and your network, then retry.",
            Self::TimedOut => "The TV did not respond in time. Check the TV before retrying.",
            Self::InvalidResponse => "Could not read the TV response. Try again.",
            Self::Unconfirmed => "Playback on TV was not confirmed. Check the TV before retrying.",
            Self::InvalidRequest => "This video or device cannot be sent to the TV.",
            Self::NoYouTube => "No compatible YouTube app was found at this TV address.",
            Self::ConnectionExpired => {
                "The TV connection expired. Disconnect and send the video again."
            }
            Self::Unsupported => "This TV does not accept that command. Use the TV remote.",
            Self::InvalidCode => {
                "That TV code was not accepted. Check the code shown on the TV and try again."
            }
            Self::VolumeUnavailable => {
                "This TV does not report its volume. Use the TV remote for volume."
            }
        }
    }
}

pub enum Request {
    CheckSponsor {
        enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
        device: Device,
        video: String,
        segments: Vec<youtfast_core::model::Segment>,
        categories: youtfast_core::model::SponsorCategories,
    },
    Scan,
    Disconnect,
    FindYouTube(IpAddr),
    Link(String),
    Start {
        device: Device,
        /// The video to play and the ones after it, which the TV plays by
        /// itself. Empty joins the TV and leaves what it shows.
        videos: Vec<String>,
        seconds: u32,
    },
    Control {
        device: Device,
        control: Control,
    },
    /// Adds a video to what the TV plays: right after this one, or last.
    Queue {
        device: Device,
        video: String,
        next: bool,
    },
    /// This device slept: the connection may be dead and the news old. Asks
    /// the TV anew and changes nothing on it.
    Refresh,
}

pub enum Reply {
    /// The segment end skipped to, and seconds until the next segment starts.
    SponsorChecked(Result<Sponsor, Error>),
    Disconnected,
    /// The TVs at one address, or the one a code links.
    Devices(Result<Vec<Device>, Error>),
    /// A search found this TV and goes on.
    Found(Device),
    /// A search ended.
    Scanned(Result<(), Error>),
    /// The TV took the video; [`Reply::Playback`] says when it plays.
    Started {
        device: Device,
        video: Option<String>,
        result: Result<(), Error>,
    },
    Playback(Playback),
    /// The TV left: turned off, or its YouTube app closed.
    Ended,
    Controlled {
        control: Control,
        result: Result<(), Error>,
    },
    Queued(Result<(), Error>),
    /// [`Reply::Playback`] follows once the TV answers.
    Refreshed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sponsor {
    pub skipped: Option<f64>,
    pub next_in: Option<f64>,
}

/// What the TV last said about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playback {
    pub video: Option<String>,
    pub playing: bool,
    /// Loading or buffering.
    pub waiting: bool,
    /// Only when the TV just said it: an older one is behind by now.
    pub position: Option<f64>,
    pub duration: Option<f64>,
    /// 0 to 100.
    pub volume: Option<f64>,
    pub ad: bool,
}

pub struct Worker {
    commands: tokio::sync::mpsc::Sender<Request>,
    replies: mpsc::Receiver<Reply>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    pub fn start(ctx: egui::Context, gate: RequestGate) -> Result<Self, Error> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::Unavailable)?;
        let (commands, incoming) = tokio::sync::mpsc::channel(QUEUE);
        let (outgoing, replies) = mpsc::channel();
        let (shutdown, stopping) = tokio::sync::oneshot::channel();
        let outgoing = Outgoing { ctx, outgoing };
        let thread = std::thread::Builder::new()
            .name("youtfast-cast".into())
            .spawn(move || {
                runtime.block_on(async move {
                    tokio::select! {
                        _ = stopping => {},
                        _ = work(incoming, outgoing, gate) => {},
                    }
                });
            })
            .map_err(|_| Error::Unavailable)?;
        Ok(Self {
            commands,
            replies,
            shutdown: Some(shutdown),
            thread: Some(thread),
        })
    }

    pub fn send(&self, request: Request) -> Result<(), Error> {
        self.commands
            .try_send(request)
            .map_err(|_| Error::Unavailable)
    }

    pub fn poll(&self) -> impl Iterator<Item = Reply> + '_ {
        self.replies.try_iter()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        // This cancels pending commands; it never stops playback on the TV.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
struct Outgoing {
    ctx: egui::Context,
    outgoing: mpsc::Sender<Reply>,
}

impl Outgoing {
    fn send(&self, reply: Reply) {
        // Without a receiver the worker is about to be shut down.
        let _ = self.outgoing.send(reply);
        self.ctx.request_repaint();
    }
}

/// The TV in use.
type Connected = Option<(Device, lounge::Session)>;

async fn work(
    mut incoming: tokio::sync::mpsc::Receiver<Request>,
    outgoing: Outgoing,
    gate: RequestGate,
) {
    let mut connected: Connected = None;
    // Came in while another request ran.
    let mut waiting = VecDeque::new();
    // Stops with the worker, and with the choice of a TV.
    let mut scan = tokio::task::JoinSet::new();
    loop {
        let request = match (waiting.pop_front(), &mut connected) {
            (Some(request), _) => Some(request),
            (None, None) => incoming.recv().await,
            (None, Some((_, session))) => tokio::select! {
                biased;
                request = incoming.recv() => request,
                heard = session.listen() => {
                    match heard {
                        Some(playback) => outgoing.send(Reply::Playback(playback)),
                        None => {
                            connected = None;
                            outgoing.send(Reply::Ended);
                        }
                    }
                    continue;
                }
            },
        };
        let Some(mut request) = request else { break };
        while let Ok(newer) = incoming.try_recv() {
            waiting.push_back(newer);
        }
        if let Request::Control { control, .. } = &mut request {
            while let Some(Request::Control { control: newer, .. }) = waiting.front()
                && control.replaced_by(*newer)
            {
                *control = *newer;
                waiting.pop_front();
            }
        }
        match request {
            Request::Scan => {
                scan.shutdown().await;
                let outgoing = outgoing.clone();
                scan.spawn(async move {
                    let found = outgoing.clone();
                    let result = tokio::time::timeout(
                        DEADLINE,
                        dial::discover(move |device| found.send(Reply::Found(device))),
                    )
                    .await
                    .unwrap_or(Err(Error::TimedOut));
                    outgoing.send(Reply::Scanned(result));
                });
            }
            Request::CheckSponsor { .. } if !waiting.is_empty() => {
                outgoing.send(Reply::SponsorChecked(Ok(Sponsor::default())));
            }
            request => {
                let starts = matches!(request, Request::Start { .. });
                let checks = matches!(request, Request::CheckSponsor { .. });
                if starts && !scan.is_empty() {
                    scan.shutdown().await;
                    outgoing.send(Reply::Scanned(Ok(())));
                }
                let mut run = std::pin::pin!(execute(request, &mut connected, &gate));
                // A TV can take minutes to start. Somebody who gives up or
                // picks another video does not wait for it.
                let reply = loop {
                    let gives_way = |newer: &Request| {
                        checks
                            || starts
                                && matches!(newer, Request::Start { .. } | Request::Disconnect)
                    };
                    if waiting.iter().any(gives_way) {
                        break None;
                    }
                    tokio::select! {
                        biased;
                        newer = incoming.recv() => match newer {
                            Some(newer) => waiting.push_back(newer),
                            None => return,
                        },
                        reply = &mut run => break Some(reply),
                    }
                };
                match reply {
                    Some(reply) => outgoing.send(reply),
                    None if checks => {
                        outgoing.send(Reply::SponsorChecked(Ok(Sponsor::default())));
                    }
                    // What was meant for the start given up is pointless.
                    None => {
                        while waiting.front().is_some_and(|request| {
                            !matches!(request, Request::Start { .. } | Request::Disconnect)
                        }) {
                            waiting.pop_front();
                        }
                    }
                }
            }
        }
    }
}

/// Each operation has one deadline.
async fn execute(request: Request, connected: &mut Connected, gate: &RequestGate) -> Reply {
    match request {
        Request::CheckSponsor {
            enabled,
            device,
            video,
            segments,
            categories,
        } => Reply::SponsorChecked(
            tokio::time::timeout(Duration::from_secs(15), async {
                session(connected, &device)?
                    .skip_sponsor(&video, &segments, &categories, &enabled)
                    .await
            })
            .await
            .unwrap_or(Err(Error::TimedOut)),
        ),
        Request::Disconnect => {
            if let Some((_, mut session)) = connected.take() {
                // The TV then stops showing this device as connected. It
                // plays on either way.
                let _ = tokio::time::timeout(Duration::from_secs(3), session.leave()).await;
            }
            Reply::Disconnected
        }
        Request::Refresh => {
            if let Some((_, session)) = connected {
                session.refresh();
            }
            Reply::Refreshed
        }
        Request::Scan => Reply::Scanned(Err(Error::InvalidRequest)),
        Request::FindYouTube(host) => Reply::Devices(find(host).await.map(|device| vec![device])),
        Request::Link(code) => Reply::Devices(
            tokio::time::timeout(DEADLINE, lounge::link(&code, gate))
                .await
                .unwrap_or(Err(Error::TimedOut))
                .map(|(screen, name)| vec![linked(screen, name)]),
        ),
        Request::Start {
            device,
            videos,
            seconds,
        } => {
            let result = tokio::time::timeout(
                START_DEADLINE,
                start(&device, &videos, seconds, connected, gate),
            )
            .await
            .unwrap_or(Err(Error::TimedOut));
            Reply::Started {
                device,
                video: videos.into_iter().next(),
                result,
            }
        }
        Request::Control { device, control } => {
            let result = tokio::time::timeout(DEADLINE, steer(&device, control, connected))
                .await
                .unwrap_or(Err(Error::TimedOut));
            Reply::Controlled { control, result }
        }
        Request::Queue {
            device,
            video,
            next,
        } => Reply::Queued(
            tokio::time::timeout(DEADLINE, async {
                if !video_id(&video) {
                    return Err(Error::InvalidRequest);
                }
                session(connected, &device)?.queue(&video, next).await
            })
            .await
            .unwrap_or(Err(Error::TimedOut)),
        ),
    }
}

async fn start(
    device: &Device,
    videos: &[String],
    seconds: u32,
    connected: &mut Connected,
    gate: &RequestGate,
) -> Result<(), Error> {
    if !reachable(device) || !videos.iter().all(|video| video_id(video)) {
        return Err(Error::InvalidRequest);
    }
    // The next video on the TV in use needs no new connection.
    if let Ok(session) = session(connected, device)
        && !videos.is_empty()
    {
        match session.play(videos, seconds).await {
            Ok(()) => return Ok(()),
            Err(Error::YouTubePaused) => return Err(Error::YouTubePaused),
            Err(_) => {}
        }
    }
    *connected = None;
    let session = lounge_session(device, gate).await?;
    let (_, session) = connected.insert((device.clone(), session));
    if videos.is_empty() {
        session.ask().await
    } else {
        session.play(videos, seconds).await?;
        // For the volume slider, which can wait.
        let _ = session.ask_volume().await;
        Ok(())
    }
}

async fn steer(device: &Device, control: Control, connected: &mut Connected) -> Result<(), Error> {
    if !reachable(device) {
        return Err(Error::InvalidRequest);
    }
    let session = session(connected, device)?;
    let google_cast = device.protocol == Protocol::GoogleCast;
    match control {
        Control::Stop => {
            let closed = match &device.protocol {
                Protocol::GoogleCast => castv2::close_youtube(device.host).await,
                Protocol::YouTube { endpoint } => dial::stop(endpoint, device.host).await,
                Protocol::Linked { .. } => Err(Error::Unsupported),
            };
            // A TV that does not close the app stops the video instead.
            if closed.is_err() {
                session.control(Control::Stop).await?;
            }
            *connected = None;
            Ok(())
        }
        // The volume of the Cast device itself, as its own remote changes.
        Control::Volume(_) | Control::VolumeUp | Control::VolumeDown if google_cast => {
            let change = match control {
                Control::Volume(percent) => castv2::Volume::To(percent),
                Control::VolumeUp => castv2::Volume::By(10),
                _ => castv2::Volume::By(-10),
            };
            match castv2::set_volume(device.host, change).await {
                Ok(percent) => {
                    session.heard_volume(percent);
                    Ok(())
                }
                Err(_) => session.control(control).await,
            }
        }
        control => session.control(control).await,
    }
}

fn session<'a>(
    connected: &'a mut Connected,
    device: &Device,
) -> Result<&'a mut lounge::Session, Error> {
    connected
        .as_mut()
        .filter(|(target, _)| target == device)
        .map(|(_, session)| session)
        .ok_or(Error::ConnectionExpired)
}

/// A TV known by the screen its code gave.
pub fn linked(screen: String, name: String) -> Device {
    Device {
        host: IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
        name,
        protocol: Protocol::Linked { screen },
    }
}

/// The TV at an address somebody typed.
async fn find(host: IpAddr) -> Result<Device, Error> {
    if !local_address(host) {
        return Err(Error::InvalidRequest);
    }
    let (cast, dial) = tokio::join!(castv2::answers(host), dial::find(host));
    if cast {
        return Ok(Device {
            host,
            name: "Google Cast".into(),
            protocol: Protocol::GoogleCast,
        });
    }
    dial
}

fn video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

/// Joins a YouTube app already on screen, so the TV keeps what it shows;
/// otherwise (or when that screen refuses a session) launches it fresh.
async fn lounge_session(device: &Device, gate: &RequestGate) -> Result<lounge::Session, Error> {
    let endpoint = match &device.protocol {
        Protocol::Linked { screen } => {
            return lounge::Session::connect(screen, gate).await;
        }
        Protocol::YouTube { endpoint } => endpoint.clone(),
        Protocol::GoogleCast => match castv2::open_youtube(device.host).await {
            Ok(screen) => return lounge::Session::connect(&screen, gate).await,
            // Many Cast TVs answer DIAL too.
            Err(error) => match dial::find(device.host).await.map(|found| found.protocol) {
                Ok(Protocol::YouTube { endpoint }) => endpoint,
                _ => return Err(error),
            },
        },
    };
    if let Some(screen) = dial::running_screen(&endpoint, device.host).await? {
        match lounge::Session::connect(&screen, gate).await {
            Ok(session) => return Ok(session),
            Err(Error::YouTubePaused) => return Err(Error::YouTubePaused),
            Err(_) => (),
        }
    }
    let screen = dial::launch(&endpoint, device.host).await?;
    lounge::Session::connect(&screen, gate).await
}

/// Whether a segment should be auto-skipped on Cast: configured as `AutoSkip`
/// and using `SegmentAction::Skip` (mute-only segments cannot be muted on TV).
fn should_cast_auto_skip(
    segment: &youtfast_core::model::Segment,
    categories: &youtfast_core::model::SponsorCategories,
) -> bool {
    categories.behavior_for(&segment.category) == youtfast_core::model::SponsorBehavior::AutoSkip
        && segment.action == youtfast_core::model::SegmentAction::Skip
}

/// Seconds until the next skippable segment starts, to space out checks.
pub(crate) fn next_segment_in(
    position: f64,
    segments: &[youtfast_core::model::Segment],
    categories: &youtfast_core::model::SponsorCategories,
) -> Option<f64> {
    if !position.is_finite() || position < 0.0 {
        return None;
    }
    segments
        .iter()
        .filter(|segment| {
            should_cast_auto_skip(segment, categories)
                && segment.start.is_finite()
                && segment.start > position
        })
        .map(|segment| segment.start - position)
        .min_by(f64::total_cmp)
}

pub(crate) fn sponsor_target(
    position: f64,
    segments: &[youtfast_core::model::Segment],
    categories: &youtfast_core::model::SponsorCategories,
) -> Option<f64> {
    if !position.is_finite() || position < 0.0 {
        return None;
    }
    segments
        .iter()
        .filter(|segment| {
            should_cast_auto_skip(segment, categories)
                && segment.start.is_finite()
                && segment.end.is_finite()
                && segment.start >= 0.0
                && segment.end > segment.start
                && position >= segment.start
                && position + 2.0 < segment.end
        })
        .map(|segment| segment.end)
        .max_by(f64::total_cmp)
}

/// Adds a TV to the list, one row for each: a TV that answers both Google Cast
/// and DIAL is one TV, and Google Cast is the better way to it.
pub fn add_device(devices: &mut Vec<Device>, device: Device) {
    let linked = matches!(device.protocol, Protocol::Linked { .. });
    let known = devices.iter().position(|known| {
        if linked {
            known.protocol == device.protocol
        } else {
            known.host == device.host && !matches!(known.protocol, Protocol::Linked { .. })
        }
    });
    match known {
        Some(index) => {
            if linked
                || device.protocol == Protocol::GoogleCast
                || devices[index].protocol != Protocol::GoogleCast
            {
                devices[index] = device;
            }
        }
        None if devices.len() < 128 => devices.push(device),
        None => return,
    }
    devices.sort_by(|a, b| a.name.cmp(&b.name).then(a.host.cmp(&b.host)));
}

/// Linked TVs are reached through YouTube; every other target must be local.
fn reachable(device: &Device) -> bool {
    matches!(device.protocol, Protocol::Linked { .. }) || local_address(device.host)
}

fn local_address(host: IpAddr) -> bool {
    if place::stand_in(host) {
        return true;
    }
    match host {
        IpAddr::V4(host) => host.is_private() || host.is_link_local(),
        IpAddr::V6(host) => host.is_unique_local() || host.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod tests;
