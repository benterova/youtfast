//! Playing on a TV. While one is connected, it plays every video opened here and
//! the player's controls and the media keys steer it. From the choice of a TV
//! on, the player on this device is held silent; once the TV has the video,
//! nothing is loaded here. It gets the TV's position back afterwards, paused.
//! Only a start that failed or was cancelled lets it go on as it was.
//! Connecting without a video in view changes nothing on the TV: its video is
//! taken over here. Closing the mini player ends the video on the TV too.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant, SystemTime};
use youtfast_cast::{
    Action, Control, Device, Error, Playback, Protocol, Reply, Request, Step, Worker,
};
use youtfast_core::model::{Segment, SegmentAction, SponsorBehavior, SponsorCategories, Video};
use youtfast_mpv::Status;
use youtfast_storage::settings::LinkedTv;

mod company;

/// Videos sent along with the one to play, so that the TV goes on by itself
/// while this device sleeps.
const AFTER: usize = 25;
/// What the TV said before a command reached it is not news about that command.
const SETTLE: Duration = Duration::from_secs(2);
/// And before it switched to a video just sent, which can take an ad.
const SWITCH: Duration = Duration::from_secs(20);
/// A TV without a video for this long stopped it. Between two videos it can
/// have none for a moment.
const NOTHING: Duration = Duration::from_secs(3);
/// How far the clock on the wall gets ahead of the running time before this
/// device counts as having slept.
const SLEPT: Duration = Duration::from_secs(5);

/// After this long the user is told what is waited for, and can try again.
const SLOW: Duration = Duration::from_secs(12);

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub devices: Vec<Device>,
    pub searched: bool,
    pub address: String,
    pub code: String,
    pub error: Option<Error>,
    pub session: Option<Session>,
    /// The TVs the search under way found. They replace the list when it ends.
    found: Option<Vec<Device>>,
    pending: Option<Pending>,
    /// Counts the starts: only the answer to the last one counts.
    attempt: u64,
    /// What the start under way waits for, and since when it is under way.
    pub step: Option<Step>,
    since: Option<Instant>,
    /// The TV of the last start until it worked, for another try.
    tried: Option<Device>,
    local_handoff: Option<u64>,
    /// The videos sent to the TV in use, which are this device's to stop.
    list: Vec<String>,
    /// The TV whose video ended with the mini player, for the notice about it.
    pub ended: Option<Ended>,
    /// Connecting now only takes over what the TV plays.
    pub joins: bool,
    /// The next video opened is the one the TV already plays.
    following: bool,
    sponsor_pending: Option<PendingSponsorCheck>,
    sponsor_check_at: Option<Instant>,
    sponsor_segments: Vec<Segment>,
    sponsor_skipped: Vec<f64>,
    /// The running time, which stands still during sleep, and the clock on
    /// the wall, when last looked at.
    clocks: Option<(Instant, SystemTime)>,
}

struct PendingSponsorCheck {
    enabled: Arc<AtomicBool>,
    requested_at: Instant,
}

/// What the mini player that was closed showed.
pub struct Ended {
    pub device: Device,
    pub video: String,
    pub position: f64,
    /// It was sent from here and is being stopped. Otherwise the TV plays on.
    pub stopped: bool,
}

impl Ended {
    /// The notice about it, and what its button says.
    pub fn notice(&self) -> (&'static str, &'static str) {
        if self.stopped {
            ("Stopped on the TV.", "Undo")
        } else {
            ("Disconnected. The TV plays on.", "Stop on TV")
        }
    }
}

pub struct Session {
    pub device: Device,
    /// Nothing yet on a TV joined without a video.
    pub video: Option<Video>,
    /// The TV said that it plays this video.
    pub confirmed: bool,
    /// The connection is being made again. The TV plays on.
    pub lost: bool,
    /// YouTube is not open on the TV. A video opened here opens it.
    pub closed: bool,
    /// YouTube is open there without a video.
    pub nothing: bool,
    /// The TV no longer has the video shown; playing it sends it again.
    pub stopped: bool,
    /// The video came from this device, and nobody else changed it since.
    pub ours: bool,
    others: bool,
    nothing_since: Option<Instant>,
    /// The local playback there was when the TV was joined without a video. A
    /// later one is for the TV.
    joined: Option<u64>,
    /// The user was told what a TV joined without a video shows.
    told: bool,
    /// What the TV said about a video it changed to, until that is open here.
    heard: Option<Playback>,
    /// When the video was sent.
    sent: Instant,
    /// The TV's playback in the terms of the player here, for its controls.
    pub status: Status,
    /// When `status.position` was right.
    at: Instant,
    position_from: Option<Instant>,
    volume_from: Option<Instant>,
    switch_until: Option<Instant>,
}

impl Session {
    fn new(device: Device, video: Option<Video>, seconds: f64, now: Instant) -> Self {
        let mut session = Self {
            device,
            ours: video.is_some(),
            video: None,
            confirmed: false,
            lost: false,
            closed: false,
            nothing: false,
            stopped: false,
            others: false,
            nothing_since: None,
            joined: None,
            told: false,
            heard: None,
            sent: now,
            status: Status {
                volume: 50.0,
                speed: 1.0,
                has_video: true,
                ..Status::default()
            },
            at: now,
            position_from: None,
            volume_from: None,
            switch_until: None,
        };
        session.show(video, seconds, now);
        session
    }

    /// Another video is on its way to the TV.
    fn show(&mut self, video: Option<Video>, seconds: f64, now: Instant) {
        self.confirmed = false;
        (self.closed, self.nothing, self.stopped) = (false, false, false);
        self.nothing_since = None;
        self.sent = now;
        self.status.title = video.as_ref().map(|video| video.title.clone());
        self.status.duration = video
            .as_ref()
            .filter(|video| !video.live)
            .and_then(|video| video.duration)
            .unwrap_or(0.0);
        self.status.position = seconds;
        self.status.paused = false;
        self.status.buffering = video.is_some();
        self.status.idle = video.is_none();
        self.status.seekable = false;
        self.switch_until = video.is_some().then_some(now + SWITCH);
        self.position_from = None;
        self.at = now;
        self.video = video;
    }

    /// The TV took the video and has not shown it for a while.
    pub fn slow(&self) -> bool {
        self.video.is_some() && !self.confirmed && self.sent.elapsed() >= SLOW
    }

    /// Whether the position on the TV moves by itself now.
    fn moves(&self) -> bool {
        self.confirmed && !self.status.idle && !self.status.paused && !self.status.buffering
    }

    fn tick(&mut self, now: Instant) {
        if self.moves() {
            let position = self.status.position + now.duration_since(self.at).as_secs_f64();
            self.status.position = if self.status.duration > 0.0 {
                position.min(self.status.duration)
            } else {
                position
            };
        }
        self.at = now;
        if !self.stopped && self.nothing_since.is_some_and(|at| now >= at + NOTHING) {
            self.stopped = true;
            self.status.paused = true;
            self.status.buffering = false;
        }
    }

    /// Whether [`Self::tick`] changes something soon.
    fn ticks(&self) -> bool {
        self.moves() || !self.confirmed || self.nothing_since.is_some() && !self.stopped
    }

    /// Takes in what the TV said. Returns the video it changed to by itself.
    fn hear(&mut self, playback: &Playback, now: Instant) -> Option<String> {
        self.tick(now);
        self.lost = playback.lost;
        self.others = playback.others;
        self.closed = playback.closed;
        self.nothing = playback.nothing;
        if !playback.nothing {
            self.nothing_since = None;
        } else if self.confirmed {
            self.nothing_since.get_or_insert(now);
        }
        if let Some(volume) = playback.volume
            && self.volume_from.is_none_or(|from| now >= from)
        {
            self.status.volume = volume;
        }
        let video = playback.video.as_ref()?;
        if self.video.as_ref().is_none_or(|known| known.id != *video) {
            // The one from before the switch, still on screen.
            if self.switch_until.is_some_and(|until| now < until) {
                return None;
            }
            self.heard = Some(playback.clone());
            return Some(video.clone());
        }
        self.stopped = false;
        if playback.playing {
            self.confirmed = true;
            self.switch_until = None;
        }
        self.status.idle = false;
        self.status.paused = !playback.playing && !playback.waiting;
        // An ad has its own time; the video waits for it.
        self.status.buffering = playback.waiting || playback.ad;
        self.status.seekable = self.confirmed && !playback.ad;
        if let Some(duration) = playback.duration
            && self.video.as_ref().is_some_and(|video| !video.live)
        {
            self.status.duration = duration;
        }
        if let Some(position) = playback.position
            && self.position_from.is_none_or(|from| now >= from)
        {
            self.status.position = position;
        }
        None
    }

    /// Shows what a command does before the TV confirms it.
    fn foresee(&mut self, control: Control, now: Instant) {
        self.tick(now);
        let step = |by: f64| match by {
            by if self.status.duration > 0.0 => {
                (self.status.position + by).clamp(0.0, self.status.duration)
            }
            by => (self.status.position + by).max(0.0),
        };
        match control {
            Control::Play => self.status.paused = false,
            Control::Pause => self.status.paused = true,
            Control::Rewind => self.status.position = step(-10.0),
            Control::Forward => self.status.position = step(10.0),
            Control::SeekTo(seconds) => self.status.position = f64::from(seconds),
            Control::Volume(percent) => self.status.volume = f64::from(percent),
            Control::VolumeDown => self.status.volume = (self.status.volume - 10.0).max(0.0),
            Control::VolumeUp => self.status.volume = (self.status.volume + 10.0).min(100.0),
            Control::Stop => {}
        }
        match control {
            Control::Rewind | Control::Forward | Control::SeekTo(_) => {
                self.position_from = Some(now + SETTLE);
            }
            Control::Volume(_) | Control::VolumeDown | Control::VolumeUp => {
                self.volume_from = Some(now + SETTLE);
            }
            _ => {}
        }
    }
}

/// What a reply asks of the app.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The TV took this video from the local playback of that generation.
    HandOff { video: String, generation: u64 },
    /// The TV went on to this video by itself.
    Follow(String),
    /// The TV no longer plays; local playback can go on from here.
    Back {
        video: Video,
        position: f64,
        duration: f64,
    },
    /// A TV linked with a code, to be remembered.
    Linked(LinkedTv),
}

enum Pending {
    Find,
    Start {
        device: Device,
        video: Option<Box<Video>>,
        seconds: f64,
        generation: u64,
    },
    Stop,
}

impl State {
    /// Whether this device slept since the last call.
    fn slept(&mut self, now: Instant, wall: SystemTime) -> bool {
        let Some((then, wall_then)) = self.clocks.replace((now, wall)) else {
            return false;
        };
        wall.duration_since(wall_then)
            .is_ok_and(|passed| passed > now.duration_since(then) + SLEPT)
    }

    /// After a sleep, the connection may be dead and what was heard last is
    /// old: asks the TV anew. The TV itself played on.
    fn after_sleep(&mut self, now: Instant, wall: SystemTime) -> Option<Request> {
        (self.slept(now, wall) && self.session.is_some()).then_some(Request::Refresh)
    }

    pub(super) fn receive_segments(&mut self, id: &str, segments: &[Segment]) {
        if self
            .session
            .as_ref()
            .and_then(|session| session.video.as_ref())
            .is_some_and(|video| video.id == id)
        {
            self.sponsor_segments = segments.to_vec();
        }
    }

    fn cancel_pending_sponsor_check(&self) {
        if let Some(check) = &self.sponsor_pending {
            check.enabled.store(false, Ordering::Relaxed);
        }
    }

    /// Disarms the current request without freeing its slot before the reply arrives.
    pub(super) fn sponsor_policy_changed(&mut self) {
        self.cancel_pending_sponsor_check();
        self.sponsor_check_at = None;
    }

    fn sponsor_request(
        &mut self,
        enabled: bool,
        categories: SponsorCategories,
        now: Instant,
    ) -> Option<Request> {
        if !enabled
            || self.busy()
            || self.sponsor_pending.is_some()
            || self.sponsor_check_at.is_some_and(|at| now < at)
        {
            return None;
        }
        let session = self.session.as_ref().filter(|session| session.confirmed)?;
        let video = session.video.as_ref().filter(|video| !video.live)?;
        let segments: Vec<_> = self
            .sponsor_segments
            .iter()
            .filter(|segment| {
                categories.behavior_for(&segment.category) == SponsorBehavior::AutoSkip
                    && segment.action == SegmentAction::Skip
                    && !self.sponsor_skipped.contains(&segment.end)
            })
            .cloned()
            .collect();
        if segments.is_empty() {
            return None;
        }
        let enabled = Arc::new(AtomicBool::new(true));
        self.sponsor_pending = Some(PendingSponsorCheck {
            enabled: Arc::clone(&enabled),
            requested_at: now,
        });
        self.sponsor_check_at = Some(now + Duration::from_secs(2));
        Some(Request::CheckSponsor {
            enabled,
            device: session.device.clone(),
            video: video.id.clone(),
            segments,
            categories,
        })
    }

    pub fn allows_local_autoplay(&self, generation: u64) -> bool {
        self.local_handoff != Some(generation)
    }

    pub fn resume_local_playback(&mut self) {
        self.local_handoff = None;
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn starting(&self) -> bool {
        matches!(self.pending, Some(Pending::Start { .. }))
    }

    /// The start under way takes longer than most.
    pub fn slow(&self) -> bool {
        self.starting() && self.since.is_some_and(|since| since.elapsed() >= SLOW)
    }

    /// Whether the last start failed and can be tried again.
    pub fn can_retry(&self) -> bool {
        self.error.is_some() && self.tried.is_some() && self.session.is_none() && !self.busy()
    }

    pub fn scanning(&self) -> bool {
        self.found.is_some() || matches!(self.pending, Some(Pending::Find))
    }

    /// The TV's playback, when it plays the video open here.
    pub fn status(&self, watching: Option<&Video>) -> Option<&Status> {
        let session = self.session.as_ref()?;
        (session.video.as_ref()?.id == watching?.id).then_some(&session.status)
    }

    /// The name of the TV that plays the video open here.
    pub fn shown_tv(&self, watching: Option<&Video>) -> Option<&str> {
        self.status(watching)?;
        Some(&self.session.as_ref()?.device.name)
    }

    /// Shows the TVs linked with a code earlier.
    pub fn remember(&mut self, linked: &[LinkedTv]) {
        for tv in linked {
            youtfast_cast::add_device(
                &mut self.devices,
                youtfast_cast::linked(tv.screen.clone(), tv.name.clone()),
            );
        }
    }

    /// Pure transition shared by the app and the isolated UI harness.
    pub fn prepare(
        &mut self,
        action: Action,
        watching: Option<&Video>,
        position: f64,
        generation: u64,
    ) -> Option<Request> {
        if matches!(
            action,
            Action::Disconnect | Action::Control(_) | Action::Start(_) | Action::Retry
        ) {
            self.cancel_pending_sponsor_check();
        }
        let now = Instant::now();
        let retry = action == Action::Retry;
        let action = if retry {
            // Nothing of the last try is used again.
            let device = self
                .session
                .take()
                .map(|session| session.device)
                .or(self.tried.take())?;
            self.pending = None;
            youtfast_cast::add_device(&mut self.devices, device.clone());
            Action::Start(device)
        } else {
            action
        };
        let request = match action {
            Action::Open => {
                self.open = true;
                if self.scanning() || self.busy() || self.session.is_some() {
                    return None;
                }
                self.found = Some(Vec::new());
                Request::Scan
            }
            Action::Scan => {
                if self.scanning() || self.busy() {
                    return None;
                }
                self.found = Some(Vec::new());
                Request::Scan
            }
            Action::FindYouTube(address) => {
                if self.busy() || self.session.is_some() {
                    return None;
                }
                let Ok(host) = address.trim().parse() else {
                    self.error = Some(Error::InvalidRequest);
                    return None;
                };
                self.pending = Some(Pending::Find);
                self.tried = None;
                Request::FindYouTube(host)
            }
            Action::Link(code) => {
                if self.busy() || self.session.is_some() {
                    return None;
                }
                self.pending = Some(Pending::Find);
                self.tried = None;
                Request::Link(code)
            }
            Action::Forget(device) => {
                self.devices.retain(|known| *known != device);
                return None;
            }
            Action::Start(device) => {
                if self.busy() || !(retry || self.knows(&device)) {
                    return None;
                }
                let seconds = match watching {
                    Some(video) if !video.live && position.is_finite() => position.max(0.0).floor(),
                    _ => 0.0,
                };
                self.sponsor_segments.clear();
                self.sponsor_skipped.clear();
                self.pending = Some(Pending::Start {
                    device: device.clone(),
                    video: watching.cloned().map(Box::new),
                    seconds,
                    generation,
                });
                self.attempt += 1;
                self.step = None;
                self.since = Some(now);
                self.tried = Some(device.clone());
                Request::Start {
                    attempt: self.attempt,
                    fresh: true,
                    device,
                    videos: watching.iter().map(|video| video.id.clone()).collect(),
                    seconds: seconds as u32,
                }
            }
            Action::Control(control) => {
                if self.busy() {
                    return None;
                }
                let session = self.session.as_mut()?;
                session.foresee(control, now);
                if control == Control::Stop {
                    self.pending = Some(Pending::Stop);
                }
                Request::Control {
                    device: session.device.clone(),
                    control,
                }
            }
            // Became a start above.
            Action::Retry => return None,
            Action::Disconnect => {
                self.session = None;
                self.pending = None;
                self.tried = None;
                Request::Disconnect
            }
        };
        self.error = None;
        Some(request)
    }

    /// Only TVs that a search, an address or a code led to in this run.
    fn knows(&self, device: &Device) -> bool {
        self.devices.contains(device)
            || self
                .session
                .as_ref()
                .is_some_and(|session| session.device == *device)
    }

    fn forget_sponsors(&mut self) {
        self.cancel_pending_sponsor_check();
        self.sponsor_check_at = None;
        self.sponsor_segments.clear();
        self.sponsor_skipped.clear();
    }

    /// The video opened here goes to the TV in use.
    fn send(&mut self, video: &Video, seconds: f64, after: Vec<String>) -> Option<Request> {
        self.forget_sponsors();
        let session = self.session.as_mut()?;
        let seconds = if video.live || !seconds.is_finite() {
            0.0
        } else {
            seconds.max(0.0).floor()
        };
        session.show(Some(video.clone()), seconds, Instant::now());
        session.ours = true;
        self.error = None;
        let mut videos = vec![video.id.clone()];
        videos.extend(after);
        self.list = videos.clone();
        self.attempt += 1;
        Some(Request::Start {
            attempt: self.attempt,
            fresh: false,
            device: session.device.clone(),
            videos,
            seconds: seconds as u32,
        })
    }

    pub fn failed_to_send(&mut self, error: Error) {
        self.pending = None;
        self.found = None;
        self.error = Some(error);
    }

    /// Leaves the TV; what it played can go on here.
    fn back(&mut self) -> Option<Outcome> {
        self.pending = None;
        let mut session = self.session.take()?;
        session.tick(Instant::now());
        Some(Outcome::Back {
            video: session.video?,
            position: session.status.position,
            duration: session.status.duration,
        })
    }

    pub fn finish(&mut self, reply: Reply) -> Option<Outcome> {
        let now = Instant::now();
        match reply {
            Reply::SponsorChecked(result) => {
                // Ignore an invalidated check's result and polling advice.
                let check = self.sponsor_pending.take()?;
                if !check.enabled.load(Ordering::Relaxed) {
                    return None;
                }
                match result {
                    Ok(sponsor) => {
                        if let Some(end) = sponsor.skipped {
                            self.sponsor_skipped.push(end);
                        }
                        // Far from the next segment, check less often (at most
                        // every ten seconds, so a seek on the TV is still caught).
                        if let Some(next_in) = sponsor.next_in {
                            self.sponsor_check_at = Some(
                                check.requested_at
                                    + Duration::from_secs_f64((next_in - 1.0).clamp(2.0, 10.0)),
                            );
                        }
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Reply::Found(device) => {
                if let Some(found) = &mut self.found {
                    youtfast_cast::add_device(found, device.clone());
                    youtfast_cast::add_device(&mut self.devices, device);
                }
            }
            Reply::Scanned(result) => {
                let found = self.found.take()?;
                self.searched = true;
                match result {
                    // A search cut short by a choice says nothing about the rest.
                    Ok(()) if !self.starting() => {
                        self.devices.retain(|known| {
                            matches!(known.protocol, Protocol::Linked { .. })
                                || found.iter().any(|device| device.host == known.host)
                        });
                    }
                    Ok(()) => {}
                    Err(error) if self.devices.is_empty() => self.error = Some(error),
                    Err(_) => {}
                }
            }
            Reply::Devices(result) => {
                if !matches!(self.pending, Some(Pending::Find)) {
                    return None;
                }
                self.pending = None;
                match result {
                    Ok(devices) => {
                        self.searched = true;
                        let mut linked = None;
                        for device in devices {
                            if let Protocol::Linked { screen } = &device.protocol {
                                linked = Some(Outcome::Linked(LinkedTv {
                                    screen: screen.clone(),
                                    name: device.name.clone(),
                                }));
                            }
                            if let Some(found) = &mut self.found {
                                youtfast_cast::add_device(found, device.clone());
                            }
                            youtfast_cast::add_device(&mut self.devices, device);
                        }
                        return linked;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Reply::Step { attempt, step } => {
                if attempt == self.attempt {
                    self.step = Some(step);
                }
            }
            // An answer to a start that was given up or replaced.
            Reply::Started { attempt, .. } if attempt != self.attempt => {}
            Reply::Started {
                device,
                video: id,
                result,
                ..
            } => return self.started(device, id, result, now),
            Reply::Playback(playback) => {
                let session = self.session.as_mut()?;
                let next = session.hear(&playback, now)?;
                // What the TV went on to by itself is still from here. Another
                // remote control may have chosen anything else.
                session.ours &= !session.others || self.list.contains(&next);
                return Some(Outcome::Follow(next));
            }
            Reply::Ended => {
                // While the next video starts, the answer to that decides.
                if !self.starting() {
                    if self
                        .session
                        .as_ref()
                        .is_some_and(|session| session.video.is_some() && !session.confirmed)
                    {
                        self.error = Some(Error::TvClosed);
                        self.open = true;
                    }
                    return self.back();
                }
            }
            Reply::Controlled { control, result } => {
                if control == Control::Stop {
                    if !matches!(self.pending, Some(Pending::Stop)) {
                        return None;
                    }
                    self.pending = None;
                    if result.is_ok() {
                        return self.back();
                    }
                }
                // After a disconnect nobody waits for the answer.
                if self.session.is_some() {
                    self.error = result.err();
                }
            }
            Reply::Queued(result) => {
                if self.session.is_some() {
                    self.error = result.err();
                }
            }
            // The app tells what became of a stop.
            Reply::Stopped(_) | Reply::Disconnected | Reply::Refreshed => {}
        }
        None
    }

    fn started(
        &mut self,
        device: Device,
        id: Option<String>,
        result: Result<(), Error>,
        now: Instant,
    ) -> Option<Outcome> {
        if !self.starting() {
            // A video opened while connected.
            let session = self.session.as_mut()?;
            // The TV may have been found at a new address.
            session.device = device;
            let error = result.err()?;
            // Shown with the choice to try again.
            self.tried = Some(session.device.clone());
            self.open = true;
            let back = self.back();
            self.error = Some(error);
            return back;
        }
        let Some(Pending::Start {
            video,
            seconds,
            generation,
            ..
        }) = self.pending.take()
        else {
            return None;
        };
        if let Err(error) = result {
            // What played here goes on; the picker says why.
            self.open = true;
            self.error = Some(error);
            return None;
        }
        self.tried = None;
        self.open = false;
        let mut session = Session::new(device, video.map(|video| *video), seconds, now);
        if session.video.is_none() {
            session.joined = Some(generation);
            session.closed = self.step == Some(Step::NotOpen);
        }
        self.session = Some(session);
        Some(Outcome::HandOff {
            video: id?,
            generation,
        })
    }

    /// The mini player with the TV's video was closed at `position`: leaves the
    /// TV, and stops it if the video came from here.
    fn end(&mut self, watching: &Video, position: f64) -> Option<Request> {
        let (device, stopped) = match (&self.session, &self.pending) {
            (Some(session), _) if self.status(Some(watching)).is_some() => {
                (session.device.clone(), session.ours)
            }
            // On its way there, or there already without being confirmed.
            (
                None,
                Some(Pending::Start {
                    device,
                    video: Some(video),
                    ..
                }),
            ) if video.id == watching.id => (device.clone(), true),
            _ => return None,
        };
        self.forget_sponsors();
        self.pending = None;
        self.session = None;
        self.error = None;
        self.ended = Some(Ended {
            device: device.clone(),
            video: watching.id.clone(),
            position,
            stopped,
        });
        Some(if stopped {
            Request::End {
                device,
                videos: self.ours(&watching.id),
            }
        } else {
            Request::Disconnect
        })
    }

    /// The videos to stop: the TV may have gone on to the next one meanwhile.
    fn ours(&self, video: &str) -> Vec<String> {
        let mut videos = self.list.clone();
        if !videos.iter().any(|id| id == video) {
            videos.push(video.to_owned());
        }
        videos
    }

    /// What a TV joined without a video shows, once.
    fn tell(&mut self) -> Option<&'static str> {
        let session = self.session.as_mut()?;
        if session.told || session.video.is_some() || !(session.closed || session.nothing) {
            return None;
        }
        session.told = true;
        Some(session.shows())
    }
}

impl Session {
    /// What a TV without a video shows.
    pub fn shows(&self) -> &'static str {
        if self.closed {
            "Connected. YouTube is not open on the TV; the next video you play opens it."
        } else if self.nothing {
            "Connected. YouTube on the TV shows no video; the next one you play goes there."
        } else {
            "Open a video to play it there."
        }
    }
}

impl super::State {
    /// EOF and playlist replies may already be queued when Cast confirms.
    /// Cancel existing advancement and keep that playback from scheduling more.
    pub(super) fn accept_cast_handoff(
        &mut self,
        id: &str,
        generation: u64,
        current_generation: u64,
    ) -> bool {
        if generation != current_generation
            || !self.watching.as_ref().is_some_and(|video| video.id == id)
        {
            return false;
        }
        self.autoplay = None;
        self.playing_waiting = None;
        self.cast.local_handoff = Some(generation);
        true
    }
}

impl super::State {
    /// What comes after the video on the TV: the queue, then with autoplay
    /// what would play next here.
    fn after_this(&self) -> Vec<String> {
        let Some(watching) = &self.watching else {
            return Vec::new();
        };
        if self.playback_loop || self.loops_short(watching) {
            return Vec::new();
        }
        let mut after: Vec<String> = self.queue.iter().map(|video| video.id.clone()).collect();
        if self.settings.autoplay {
            let start = self
                .up_next
                .iter()
                .position(|video| video.id == watching.id)
                .map_or(0, |index| index + 1);
            after.extend(self.up_next[start..].iter().map(|video| video.id.clone()));
            after.extend(self.next_video().map(|video| video.id.clone()));
        }
        let mut seen = std::collections::HashSet::from([watching.id.clone()]);
        after.retain(|id| seen.insert(id.clone()));
        after.truncate(AFTER);
        after
    }

    /// The video the TV went on to, with what is known about it here.
    fn known_video(&self, id: &str) -> Video {
        let related = self.details.ready().into_iter().flat_map(|d| &d.related);
        self.queue
            .iter()
            .chain(&self.up_next)
            .chain(related)
            .find(|video| video.id == id)
            .cloned()
            .unwrap_or_else(|| Video::from_id(id.to_owned()))
    }
}

impl super::App {
    /// The playback the controls show and steer: the TV's while it plays the
    /// open video, else the player's.
    pub(super) fn shown_status(&self) -> Option<&Status> {
        self.state
            .cast
            .status(self.state.watching.as_ref())
            .or_else(|| self.player.as_ref().map(youtfast_mpv::Mpv::status))
    }

    /// Whether a TV plays or is about to: videos opened go there, and nothing
    /// is loaded or plays here.
    pub(super) fn casting(&self) -> bool {
        self.state.cast.session.is_some() || self.state.cast.starting()
    }

    /// Holds the player here silent while a TV is in use or being connected, and
    /// lets it go afterwards: as it was before after a start that failed, paused
    /// after a TV that played.
    fn settle_local(&mut self) {
        let Some(player) = &self.player else {
            return;
        };
        if !self.casting() && self.playback_deferred && self.state.mini_closed {
            // Closed while the TV played: nothing loads until it is wanted.
            return;
        }
        let result = if self.casting() {
            let hold = if player.held() { Ok(()) } else { player.hold() };
            if self.state.cast.session.is_some() && !player.wants_pause() {
                hold.and_then(|()| player.set_paused(true))
            } else {
                hold
            }
        } else if player.held() {
            let paused = player.wants_pause();
            let result = player.let_go();
            if self.playback_deferred {
                self.load_again(paused);
            }
            result
        } else {
            Ok(())
        };
        if let Err(error) = result {
            log::warn!("mpv: {error}");
        }
    }

    /// The TV has the open video: nothing of it stays loaded here, so that no
    /// sound, decoding or download goes on.
    fn unload_local(&mut self) {
        self.clear_sponsor_mute();
        self.pending_local_playback = None;
        self.playback_request = None;
        self.active_streams = None;
        self.direct_fallback = None;
        self.state.playing_local = false;
        self.state.player_error = None;
        self.playback_deferred = true;
        if let Some(player) = &mut self.player
            && let Err(error) = player.stop()
        {
            log::warn!("mpv: {error}");
            self.state.notice =
                Some("The TV is playing, but local playback could not be paused.".into());
        }
    }

    /// Where the open video is: on the TV, here, or where it is to go on.
    fn position(&self) -> f64 {
        let watching = self.state.watching.as_ref();
        if let Some(status) = self.state.cast.status(watching) {
            return status.position;
        }
        match &self.player {
            Some(player) if player.has_loaded_file() => player.status().position,
            _ => self
                .resume_at
                .as_ref()
                .filter(|(id, _)| watching.is_some_and(|video| video.id == *id))
                .map_or(0.0, |(_, position)| *position),
        }
    }

    /// Sends the open video to the TV just connected, which has another one or
    /// none: it was opened meanwhile.
    fn send_open_video(&mut self, ctx: &egui::Context) {
        let Some(video) = self.state.watching.clone() else {
            return;
        };
        let seconds = self.position();
        self.unload_local();
        self.state.autoplay = None;
        self.state.playing_waiting = None;
        self.local_playback_generation += 1;
        self.state.cast.local_handoff = Some(self.local_playback_generation);
        let after = self.state.after_this();
        if let Some(request) = self.state.cast.send(&video, seconds, after)
            && let Err(error) = self.cast_request(ctx, request)
        {
            self.state.cast.failed_to_send(error);
        }
        self.load_cast_segments(&video.id);
    }

    fn cast_request(&mut self, ctx: &egui::Context, request: Request) -> Result<(), Error> {
        if self.cast_worker.is_none() {
            self.cast_worker = Some(Worker::start(
                ctx.clone(),
                self.backend.youtube_gate().clone(),
            )?);
        }
        self.cast_worker
            .as_ref()
            .ok_or(Error::Unavailable)?
            .send(request)
    }

    pub(super) fn cast_action(&mut self, ctx: &egui::Context, action: Action) {
        let joins = self.joins();
        self.cast_connect(ctx, action, joins);
    }

    fn cast_connect(&mut self, ctx: &egui::Context, action: Action, joins: bool) {
        match &action {
            Action::Open => self.state.cast.remember(&self.state.settings.linked_tvs),
            Action::Forget(device) => {
                if let Protocol::Linked { screen } = &device.protocol {
                    let linked = &mut self.state.settings.linked_tvs;
                    linked.retain(|tv| tv.screen != *screen);
                    self.save_settings();
                }
            }
            // The position moves back here before the session is gone.
            Action::Disconnect => {
                if let Some(back) = self.state.cast.back() {
                    self.cast_outcome(ctx, back);
                }
            }
            _ => {}
        }
        let position = self.position();
        // A new try ends the connection; should it fail, the video goes on from here.
        if action == Action::Retry
            && self.state.cast.session.is_some()
            && let Some(video) = &self.state.watching
        {
            self.resume_at = Some((video.id.clone(), position));
        }
        let Some(mut request) = self.state.cast.prepare(
            action,
            self.state.watching.as_ref().filter(|_| !joins),
            position,
            self.local_playback_generation,
        ) else {
            return;
        };
        if let Request::Start { videos, .. } = &mut request
            && !videos.is_empty()
        {
            videos.extend(self.state.after_this());
        }
        if let Request::Start { videos, .. } = &request {
            self.state.cast.list.clone_from(videos);
        }
        if let Err(error) = self.cast_request(ctx, request) {
            self.state.cast.failed_to_send(error);
        }
        self.settle_local();
    }

    /// Sends the video just opened to the TV in use, unless the TV is where
    /// it came from.
    pub(super) fn cast_opened(&mut self, seconds: f64) {
        let Some(video) = self.state.watching.clone() else {
            return;
        };
        if std::mem::take(&mut self.state.cast.following) {
            // The last video's segments say nothing about this one.
            self.state.cast.forget_sponsors();
            if let Some(session) = &mut self.state.cast.session {
                let now = Instant::now();
                session.show(Some(video), 0.0, now);
                // The TV is on it already.
                session.switch_until = None;
                session.confirmed = true;
                if let Some(playback) = session.heard.take() {
                    session.hear(&playback, now);
                }
            }
        } else {
            let after = self.state.after_this();
            let ctx = self.backend.context().clone();
            if let Some(request) = self.state.cast.send(&video, seconds, after)
                && let Err(error) = self.cast_request(&ctx, request)
            {
                self.state.cast.failed_to_send(error);
            }
        }
        if let Some(session) = &mut self.state.cast.session {
            session.at = Instant::now();
        }
    }

    /// Adds a queued video to what the TV plays.
    pub(super) fn cast_enqueued(&mut self, video: String, next: bool) {
        let Some(session) = &self.state.cast.session else {
            return;
        };
        let request = Request::Queue {
            device: session.device.clone(),
            video,
            // The TV also has what comes after the queue, so a first queued
            // video goes before that.
            next: next || self.state.queue.len() <= 1,
        };
        let ctx = self.backend.context().clone();
        if let Err(error) = self.cast_request(&ctx, request) {
            self.state.cast.error = Some(error);
        }
    }

    /// The player's own controls steer the TV while it plays the open video.
    /// Returns whether the action was one of them.
    pub(super) fn cast_steers(&mut self, ctx: &egui::Context, action: &crate::Action) -> bool {
        use crate::Action as Player;
        let stopped = match &self.state.cast.session {
            Some(session) if session.video.is_none() => true,
            Some(session) => {
                session.stopped
                    && self
                        .state
                        .cast
                        .shown_tv(self.state.watching.as_ref())
                        .is_some()
            }
            None => false,
        };
        // The TV has no video: playing the one open here sends it.
        if stopped
            && self.state.watching.is_some()
            && matches!(action, Player::TogglePause | Player::SetPaused(false))
        {
            self.show_playing();
            self.send_open_video(ctx);
            return true;
        }
        let Some(status) = self.state.cast.status(self.state.watching.as_ref()) else {
            return false;
        };
        let (position, duration) = (status.position, status.duration);
        let (paused, volume, seekable) = (status.paused, status.volume, status.seekable);
        let end = if duration > 0.0 { duration } else { f64::MAX };
        let seek = |seconds: f64| {
            seekable.then(|| Control::SeekTo(seconds.clamp(0.0, end).round() as u32))
        };
        let control = match action {
            Player::TogglePause if paused => Some(Control::Play),
            Player::TogglePause => Some(Control::Pause),
            Player::SetPaused(true) => Some(Control::Pause),
            Player::SetPaused(false) => Some(Control::Play),
            Player::SeekTo { seconds, .. } => seek(*seconds),
            Player::SeekBy(seconds) => seek(position + seconds),
            Player::SeekFraction(fraction) if duration > 0.0 => {
                seek(duration * fraction.clamp(0.0, 1.0))
            }
            Player::SetVolume(volume) => Some(Control::Volume(volume.clamp(0.0, 100.0) as u8)),
            Player::ToggleMute if volume > 0.0 => {
                self.cast_volume = volume;
                Some(Control::Volume(0))
            }
            Player::ToggleMute => Some(Control::Volume(self.cast_volume.max(10.0) as u8)),
            // Only the player on this device can do these.
            Player::SeekFraction(_)
            | Player::FrameStep(_)
            | Player::GoLive
            | Player::SetSpeed(_)
            | Player::ToggleCaptions
            | Player::SetSubtitle(_) => None,
            _ => return false,
        };
        if let Some(control) = control {
            if control == Control::Play {
                self.show_playing();
            }
            self.cast_action(ctx, Action::Control(control));
            if let Control::SeekTo(seconds) = control {
                self.media.seeked(f64::from(seconds));
            }
        }
        true
    }

    fn cast_outcome(&mut self, ctx: &egui::Context, outcome: Outcome) {
        match outcome {
            Outcome::HandOff { video, generation } => {
                self.load_cast_segments(&video);
                if self.state.accept_cast_handoff(
                    &video,
                    generation,
                    self.local_playback_generation,
                ) {
                    self.unload_local();
                } else {
                    // Another video was opened while the TV was starting.
                    self.send_open_video(ctx);
                }
            }
            Outcome::Follow(id) => {
                let joined = self.state.cast.session.as_ref().and_then(|s| s.joined);
                let first = self.state.cast.session.as_ref();
                if first.is_some_and(|session| session.video.is_none())
                    && self.state.watching.is_some()
                    && joined != Some(self.local_playback_generation)
                {
                    // One was opened here meanwhile, and goes there.
                    return;
                }
                if self.state.view != crate::View::Watch {
                    // It comes up in the mini player, not over the page.
                    self.state.mini_closed = false;
                }
                let video = self.state.known_video(&id);
                self.state.cast.following = true;
                self.advance(video, false);
                self.state.cast.following = false;
            }
            Outcome::Back {
                video,
                position,
                duration,
            } => {
                if !video.live {
                    self.state
                        .library
                        .set_position(&video.id, position, duration);
                    self.save_library();
                }
                self.resume_at = Some((video.id, position));
                self.with_player(|player| player.set_paused(true));
                self.settle_local();
                self.state.cast.local_handoff = Some(self.local_playback_generation);
            }
            Outcome::Linked(tv) => {
                let linked = &mut self.state.settings.linked_tvs;
                linked.retain(|known| known.screen != tv.screen);
                linked.push(tv);
                self.save_settings();
            }
        }
    }

    fn load_cast_segments(&mut self, id: &str) {
        if !self.state.settings.sponsorblock {
            return;
        }
        if self
            .state
            .watching
            .as_ref()
            .is_some_and(|video| video.id == id)
        {
            self.state.cast.receive_segments(id, &self.state.segments);
        }
        self.backend
            .send(youtfast_backend::Command::LoadSegments(id.to_owned()));
    }

    pub(super) fn poll_cast(&mut self, ctx: &egui::Context) {
        let replies: Vec<_> = self
            .cast_worker
            .iter()
            .flat_map(|worker| worker.poll())
            .collect();
        for reply in replies {
            if matches!(reply, Reply::Stopped(Err(_))) && !self.casting() {
                self.tv_not_stopped();
            }
            let ended = matches!(reply, Reply::Ended);
            let list = match &reply {
                Reply::Playback(playback) => playback.list.clone(),
                _ => Vec::new(),
            };
            if let Some(outcome) = self.state.cast.finish(reply) {
                if ended && self.state.cast.error.is_none() {
                    self.state.notice =
                        Some("The TV stopped playing. The video is paused here.".into());
                }
                self.cast_outcome(ctx, outcome);
            }
            self.take_list(&list);
        }
        // Joined without a video, and one was opened meanwhile.
        if self.state.watching.is_some()
            && self.state.cast.session.as_ref().is_some_and(|session| {
                session.video.is_none() && session.joined != Some(self.local_playback_generation)
            })
        {
            self.send_open_video(ctx);
        }
        self.follow_details();
        self.state.cast.joins = self.joins();
        if let Some(shows) = self.state.cast.tell() {
            self.state.notice = Some(shows.into());
        }
        self.settle_local();
        let now = Instant::now();
        if let Some(request) = self.state.cast.after_sleep(now, SystemTime::now())
            && let Err(error) = self.cast_request(ctx, request)
        {
            self.state.cast.error = Some(error);
        }
        if let Some(session) = &mut self.state.cast.session {
            session.tick(now);
            if session.ticks() {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
        if let Some(request) = self.state.cast.sponsor_request(
            self.state.settings.sponsorblock,
            self.state.settings.sponsorblock_categories,
            now,
        ) && let Some(worker) = &self.cast_worker
            && let Err(error) = worker.send(request)
        {
            self.state.cast.sponsor_pending = None;
            self.state.cast.error = Some(error);
        }
    }
}

/// A TV of this name that plays the video.
#[cfg(test)]
pub(crate) fn on_tv(video: &Video, name: &str) -> State {
    let device = Device {
        host: std::net::Ipv4Addr::new(192, 168, 1, 20).into(),
        name: name.into(),
        protocol: Protocol::GoogleCast,
    };
    let mut session = Session::new(device, Some(video.clone()), 0.0, Instant::now());
    session.hear(
        &Playback {
            video: Some(video.id.clone()),
            playing: true,
            ..Playback::default()
        },
        Instant::now(),
    );
    State {
        session: Some(session),
        ..State::default()
    }
}

#[cfg(test)]
mod tests;
