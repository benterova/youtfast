//! Casting to TVs: Google Cast and DIAL open YouTube on the TV, and the Lounge
//! service plays the videos there. No account cookies or TV addresses are saved.
//! A lazy worker runs the commands outside the UI and YouTube session runtime,
//! and between commands listens to what the TV plays.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::mpsc;
use std::time::Duration;

/// A search, or an exchange of a code.
const DEADLINE: Duration = Duration::from_secs(30);
/// A command to the TV in use.
const COMMAND_DEADLINE: Duration = Duration::from_secs(15);
/// For a TV to be told to stop, also when the connection is only coming back.
const END_DEADLINE: Duration = Duration::from_secs(60);
/// What the app waits for that when it is closed.
const LAST_WORDS: Duration = Duration::from_secs(3);
/// More commands than fingers can queue while one is on its way.
const QUEUE: usize = 32;

use youtfast_youtube::backoff::RequestGate;

mod castv2;
mod connect;
mod dial;
#[cfg(test)]
mod fake_http;
pub mod lounge;
mod place;

pub use connect::Step;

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
    /// The TV tried last once more, on a new connection.
    Retry,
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
    NotReachable,
    NotOpened,
    AppSilent,
    Offline,
    NotLinked,
    TvClosed,
}

impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::YouTubePaused => youtfast_core::privacy::YOUTUBE_RATE_LIMITED,
            Self::NotReachable => {
                "The TV does not answer. Turn it on and check that it is on the same Wi-Fi network."
            }
            Self::NotOpened => "The TV did not open YouTube in time. Check the TV and try again.",
            Self::AppSilent => {
                "YouTube on the TV does not answer. Close it on the TV, then try again."
            }
            Self::Offline => {
                "YouTube's servers do not answer. Check the internet connection of this device."
            }
            Self::NotLinked => "YouTube no longer knows this TV. Link it with a new code.",
            Self::TvClosed => "YouTube was closed on the TV.",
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
        /// Comes back in the replies, to tell them from those to an earlier try.
        attempt: u64,
        /// Not over the connection there is.
        fresh: bool,
        device: Device,
        /// The video to play and the ones after it, which the TV plays by
        /// itself. Empty joins the TV and changes nothing on it: YouTube is not
        /// opened either ([`Step::NotOpen`]).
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
    /// Stops the TV and leaves it, on a new connection if need be. Only one of
    /// `videos` is stopped. Goes on beside other requests; a start on the same
    /// TV replaces it.
    End {
        device: Device,
        videos: Vec<String>,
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
    /// What a start waits for now.
    Step {
        attempt: u64,
        step: Step,
    },
    /// The TV, with the address it was found at, took the video; [`Reply::Playback`] says when it plays.
    Started {
        attempt: u64,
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
    /// What [`Request::End`] came to.
    Stopped(Result<(), Error>),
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
    /// The connection is lost and being made again; the TV plays on.
    pub lost: bool,
    /// YouTube is open on the TV without a video.
    pub nothing: bool,
    /// YouTube is not open on the TV.
    pub closed: bool,
    /// Other remote controls are connected to the TV too.
    pub others: bool,
    /// What the TV plays in order. Empty if it does not say.
    pub list: Vec<String>,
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
                    let mut ending = Ending::default();
                    tokio::select! {
                        _ = stopping => {},
                        _ = work(incoming, outgoing, gate, &mut ending) => {},
                    }
                    // The app was closed right after a TV was told to stop.
                    let _ = tokio::time::timeout(LAST_WORDS, ending.done()).await;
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
    ending: &mut Ending,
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
            Request::End { device, videos } => {
                let session = connected
                    .take()
                    .filter(|(target, _)| *target == device)
                    .map(|(_, session)| session);
                let (gate, outgoing) = (gate.clone(), outgoing.clone());
                ending.start(device.clone(), async move {
                    let result = end(device, &videos, session, &gate).await;
                    outgoing.send(Reply::Stopped(result));
                });
            }
            Request::CheckSponsor { .. } if !waiting.is_empty() => {
                outgoing.send(Reply::SponsorChecked(Ok(Sponsor::default())));
            }
            request => {
                let starts = matches!(request, Request::Start { .. });
                let checks = matches!(request, Request::CheckSponsor { .. });
                if let Request::Start { device, .. } = &request {
                    ending.give_up(device);
                }
                if starts && !scan.is_empty() {
                    scan.shutdown().await;
                    outgoing.send(Reply::Scanned(Ok(())));
                }
                let mut run = std::pin::pin!(execute(request, &mut connected, &gate, &outgoing));
                // Somebody who gives up, or picks another TV or video, does not
                // wait for what a TV out of reach was asked before.
                let reply = loop {
                    let gives_way = |newer: &Request| checks || leaves(newer);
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
                        while waiting.front().is_some_and(|request| !leaves(request)) {
                            waiting.pop_front();
                        }
                    }
                }
            }
        }
    }
}

/// Whether what runs is pointless once this is asked for.
fn leaves(request: &Request) -> bool {
    matches!(
        request,
        Request::Start { .. } | Request::Disconnect | Request::End { .. }
    )
}

/// The TVs being told to stop.
#[derive(Default)]
struct Ending {
    tasks: tokio::task::JoinSet<()>,
    devices: Vec<(Device, tokio::task::AbortHandle)>,
}

impl Ending {
    fn start(&mut self, device: Device, task: impl Future<Output = ()> + Send + 'static) {
        while self.tasks.try_join_next().is_some() {}
        self.give_up(&device);
        self.devices.push((device, self.tasks.spawn(task)));
    }

    /// This TV is wanted again.
    fn give_up(&mut self, device: &Device) {
        self.devices.retain(|(ending, task)| {
            if ending == device {
                task.abort();
            }
            ending != device && !task.is_finished()
        });
    }

    async fn done(&mut self) {
        while self.tasks.join_next().await.is_some() {}
    }
}

/// Stops the TV and makes sure that it did: asks on a new connection if there
/// is none that works, and closes YouTube on a TV that plays on.
async fn end(
    mut device: Device,
    videos: &[String],
    mut session: Option<lounge::Session>,
    gate: &RequestGate,
) -> Result<(), Error> {
    let since = std::time::Instant::now();
    let mut last = Error::TimedOut;
    let result = tokio::time::timeout(END_DEADLINE, async {
        loop {
            let current = match session.take() {
                Some(session) => Ok(Some(session)),
                None => connect::join(&mut device, gate, &|_| {}).await,
            };
            let mut current = match current {
                Ok(Some(session)) => session,
                // YouTube is not open there any more.
                Ok(None) => return Ok(()),
                Err(error @ (Error::NotLinked | Error::YouTubePaused)) => return Err(error),
                Err(error) => {
                    last = error;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            let stopped = match current.finish(videos).await {
                Ok(true) => Ok(()),
                Ok(false) => match close(&device).await {
                    // A linked TV can only be asked through YouTube.
                    Err(_) => current.control(Control::Pause).await,
                    closed => closed,
                },
                Err(error) => Err(error),
            };
            match stopped {
                Ok(()) => {
                    let _ = tokio::time::timeout(Duration::from_secs(3), current.leave()).await;
                    return Ok(());
                }
                Err(Error::YouTubePaused) => return Err(Error::YouTubePaused),
                Err(error) => last = error,
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    })
    .await
    .unwrap_or(Err(last));
    connect::note(
        match result {
            Ok(()) => "TV stopped",
            Err(_) => "TV not stopped",
        },
        since,
    );
    result
}

/// Closes YouTube on the TV.
async fn close(device: &Device) -> Result<(), Error> {
    match &device.protocol {
        Protocol::GoogleCast => castv2::close_youtube(device.host).await,
        Protocol::YouTube { endpoint } => dial::stop(endpoint, device.host).await,
        Protocol::Linked { .. } => Err(Error::Unsupported),
    }
}

/// Each operation has one deadline.
async fn execute(
    request: Request,
    connected: &mut Connected,
    gate: &RequestGate,
    outgoing: &Outgoing,
) -> Reply {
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
                // plays on either way, so nobody waits for the answer.
                tokio::spawn(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(3), session.leave()).await;
                });
            }
            Reply::Disconnected
        }
        Request::Refresh => {
            if let Some((_, session)) = connected {
                session.refresh();
            }
            Reply::Refreshed
        }
        // Both run beside the others.
        Request::Scan => Reply::Scanned(Err(Error::InvalidRequest)),
        Request::End { .. } => Reply::Stopped(Err(Error::InvalidRequest)),
        Request::FindYouTube(host) => Reply::Devices(find(host).await.map(|device| vec![device])),
        Request::Link(code) => Reply::Devices(
            tokio::time::timeout(DEADLINE, lounge::link(&code, gate))
                .await
                .unwrap_or(Err(Error::TimedOut))
                .map(|(screen, name)| vec![linked(screen, name)]),
        ),
        Request::Start {
            attempt,
            fresh,
            mut device,
            videos,
            seconds,
        } => {
            let result = if reachable(&device) && videos.iter().all(|video| video_id(video)) {
                let start = connect::Start {
                    videos: &videos,
                    seconds,
                    fresh,
                    gate,
                    step: &|step| outgoing.send(Reply::Step { attempt, step }),
                };
                connect::start(&mut device, connected, start).await
            } else {
                Err(Error::InvalidRequest)
            };
            Reply::Started {
                attempt,
                device,
                video: videos.into_iter().next(),
                result,
            }
        }
        Request::Control { device, control } => {
            let result = tokio::time::timeout(COMMAND_DEADLINE, steer(&device, control, connected))
                .await
                .unwrap_or(Err(Error::TimedOut));
            Reply::Controlled { control, result }
        }
        Request::Queue {
            device,
            video,
            next,
        } => Reply::Queued(
            tokio::time::timeout(COMMAND_DEADLINE, async {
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

async fn steer(device: &Device, control: Control, connected: &mut Connected) -> Result<(), Error> {
    if !reachable(device) {
        return Err(Error::InvalidRequest);
    }
    let session = session(connected, device)?;
    let google_cast = device.protocol == Protocol::GoogleCast;
    match control {
        Control::Stop => {
            // A TV that does not close the app stops the video instead.
            if close(device).await.is_err() {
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
