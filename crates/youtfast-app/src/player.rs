//! The player's own controls: speed, mute, captions, the queue and what
//! plays next, live streams' edge, SponsorBlock's skips, the mini player,
//! and the search field's suggestions.

use std::sync::{Arc, Mutex, PoisonError};

use super::*;

mod controls;
mod sponsor;

/// The viewport identifier for the pop-out picture-in-picture OS window.
pub fn pip_viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("pip-window")
}

/// Computes the initial logical size of the pop-out picture-in-picture window
/// from `aspect`, keeping it within sensible bounds around 16:9.
pub fn pip_window_size(aspect: f64) -> [f32; 2] {
    let aspect = if aspect.is_finite() && aspect > 0.25 && aspect <= 4.0 {
        aspect as f32
    } else {
        16.0 / 9.0
    };
    if aspect >= 1.0 {
        let width = 384.0_f32;
        [width, (width / aspect).clamp(135.0, 720.0)]
    } else {
        let height = 384.0_f32;
        [(height * aspect).clamp(240.0, 480.0), height]
    }
}

/// The scalar playback fields used by the video picture and detached controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct PictureStatus {
    pub volume: f64,
    pub muted: bool,
    pub position: f64,
    pub duration: f64,
    pub video_aspect: f64,
    pub paused: bool,
    pub idle: bool,
    pub buffering: bool,
    pub has_video: bool,
}

impl From<&mpv::Status> for PictureStatus {
    fn from(status: &mpv::Status) -> Self {
        Self {
            volume: status.volume,
            muted: status.muted,
            position: status.position,
            duration: status.duration,
            video_aspect: status.video_aspect,
            paused: status.paused,
            idle: status.idle,
            buffering: status.buffering,
            has_video: status.has_video,
        }
    }
}

/// Snapshot of playback and theme state mirrored to the deferred PiP viewport.
#[derive(Clone, Debug, Default)]
pub struct PipSnapshot {
    pub status: Option<PictureStatus>,
    pub player_error: Option<Arc<str>>,
    pub audio_only: bool,
    pub watching_live: bool,
    pub thumbnail: Option<Arc<str>>,
    /// The TV that plays the video instead.
    pub tv: Option<Arc<str>>,
    pub palette: Palette,
    pub interface_style: theme::InterfaceStyle,
    pub language: youtfast_i18n::Locale,
    pub demo_synthetic_images: bool,
}

#[derive(Default)]
struct PipShared {
    snapshot: PipSnapshot,
    thumbnail_video_id: Option<String>,
    actions: Vec<Action>,
}

/// Thread-safe bridge between `App` on the root viewport and the deferred PiP
/// viewport callback.
#[derive(Clone, Default)]
pub struct PipBridge(Arc<Mutex<PipShared>>);

impl PipBridge {
    /// Updates the mirrored snapshot and returns whether visible PiP state
    /// changed since the previous sync.
    pub fn sync(
        &self,
        state: &State,
        status: Option<&mpv::Status>,
        demo_synthetic_images: bool,
    ) -> bool {
        let mut shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let tv = state.cast.shown_tv(state.watching.as_ref());
        let cover_video = state
            .watching
            .as_ref()
            .filter(|_| state.audio_only || tv.is_some());
        let cover_id = cover_video.map(|video| video.id.as_str());
        let thumbnail = if shared.thumbnail_video_id.as_deref() == cover_id {
            shared.snapshot.thumbnail.clone()
        } else {
            shared.thumbnail_video_id = cover_id.map(str::to_owned);
            cover_video.map(|video| Arc::from(video.thumbnail()))
        };
        let player_error =
            if shared.snapshot.player_error.as_deref() == state.player_error.as_deref() {
                shared.snapshot.player_error.clone()
            } else {
                state.player_error.as_deref().map(Arc::from)
            };
        let next = PipSnapshot {
            status: status.map(PictureStatus::from),
            player_error,
            audio_only: state.audio_only,
            watching_live: state.watching_live(),
            thumbnail,
            tv: tv.map(Arc::from),
            palette: state.palette,
            interface_style: state.applied_interface_style,
            language: state.settings.language,
            demo_synthetic_images,
        };
        let changed = snapshot_key(&shared.snapshot) != snapshot_key(&next);
        shared.snapshot = next;
        changed
    }

    /// Returns a cloned snapshot for painting the PiP viewport.
    pub fn snapshot(&self) -> PipSnapshot {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot
            .clone()
    }

    /// Queues an action from the PiP viewport for `App::logic` to apply.
    pub fn push_action(&self, action: Action) {
        let mut shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if action == Action::ClosePip {
            // Close is terminal even if another deferred pass already
            // queued a playback action which root hasn't consumed yet.
            shared.actions.clear();
        } else if shared.actions.last() == Some(&Action::ClosePip) {
            return;
        }
        shared.actions.push(action);
    }

    /// Drains queued PiP actions on the root viewport.
    pub fn take_actions(&self) -> Vec<Action> {
        let mut shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut shared.actions)
    }
}

#[derive(PartialEq)]
struct StatusKey {
    silent: bool,
    paused: bool,
    idle: bool,
    buffering: bool,
    has_video: bool,
    position_tenths: i64,
    duration_tenths: i64,
    aspect_bits: u64,
}

#[derive(PartialEq)]
struct SnapshotKey<'a> {
    status: Option<StatusKey>,
    player_error: Option<&'a str>,
    audio_only: bool,
    watching_live: bool,
    thumbnail: Option<&'a str>,
    tv: Option<&'a str>,
    palette: Palette,
    interface_style: theme::InterfaceStyle,
    language: youtfast_i18n::Locale,
    demo_synthetic_images: bool,
}

fn snapshot_key(snapshot: &PipSnapshot) -> SnapshotKey<'_> {
    SnapshotKey {
        status: snapshot.status.as_ref().map(|s| StatusKey {
            silent: s.muted || s.volume <= 0.0,
            paused: s.paused,
            idle: s.idle,
            buffering: s.buffering,
            has_video: s.has_video,
            position_tenths: (s.position * 10.0).round() as i64,
            duration_tenths: (s.duration * 10.0).round() as i64,
            aspect_bits: s.video_aspect.to_bits(),
        }),
        player_error: snapshot.player_error.as_deref(),
        audio_only: snapshot.audio_only,
        watching_live: snapshot.watching_live,
        thumbnail: snapshot.thumbnail.as_deref(),
        tv: snapshot.tv.as_deref(),
        palette: snapshot.palette,
        interface_style: snapshot.interface_style,
        language: snapshot.language,
        demo_synthetic_images: snapshot.demo_synthetic_images,
    }
}

fn pause_closed_pip(state: &mut State, player: Option<&Mpv>) {
    if let Some(player) = player
        && let Err(error) = player.set_paused(true)
    {
        log::warn!("mpv: {error}");
    }
    state.playing_waiting = None;
    state.autoplay = None;
}

/// How long a note stays over the video.
const OSD_FOR: Duration = Duration::from_millis(900);
/// The countdown before the next video plays.
const AUTOPLAY_AFTER: Duration = Duration::from_secs(8);
/// How long typing pauses before suggestions are asked for.
const SUGGEST_AFTER: Duration = Duration::from_millis(250);
/// So far behind its newest part a live stream plays after a jump to it: what is newer has to load first.
pub const LIVE_DELAY: f64 = 12.0;
/// After a jump to the edge of a live stream that did not arrive, it is opened anew.
pub(crate) const LIVE_JUMP: Duration = Duration::from_secs(8);
/// The speeds the menu and `<`/`>` step through.
pub const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// The languages yt-dlp is asked for captions in: the kept one, the
/// desktop's, then English, as base codes ("pt").
pub fn caption_languages(settings: &Settings) -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    languages(settings.captions.as_deref(), locale.as_deref())
}

fn languages(kept: Option<&str>, locale: Option<&str>) -> Vec<String> {
    let mut languages = Vec::new();
    // "pt_BR.UTF-8" and "pt-BR" both come down to "pt"; "C" is no language.
    let locale = locale.filter(|locale| !matches!(*locale, "C" | "POSIX"));
    for code in [kept, locale, Some("en")].into_iter().flatten() {
        let base = base_language(code);
        if !base.is_empty() && !languages.contains(&base) {
            languages.push(base);
        }
    }
    languages
}

/// "pt" for "pt-BR", "pt_BR.UTF-8", "pt-en" (Portuguese from English) and
/// "pt-orig".
pub fn base_language(code: &str) -> String {
    code.split(['-', '_', '.'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// The captions track to show for `language`: the uploader's own first,
/// then the automatic ones in the video's language, then a translation.
pub fn pick_subtitle(subtitles: &[mpv::Subtitle], language: &str) -> Option<i64> {
    let base = base_language(language);
    subtitles
        .iter()
        .filter(|subtitle| base_language(&subtitle.lang) == base)
        .min_by_key(|subtitle| {
            if subtitle.lang.ends_with("-orig") {
                1
            } else if subtitle.title.contains(" from ") {
                2
            } else {
                0
            }
        })
        .map(|subtitle| subtitle.id)
}

/// The speed after `speed` in [`SPEEDS`], one step `up` or down.
pub fn step_speed(speed: f64, up: bool) -> f64 {
    let index = SPEEDS
        .iter()
        .position(|step| (step - speed).abs() < 0.01)
        .unwrap_or(3);
    let index = if up {
        (index + 1).min(SPEEDS.len() - 1)
    } else {
        index.saturating_sub(1)
    };
    SPEEDS[index]
}

/// "1×", "1.25×".
pub fn speed_label(speed: f64) -> String {
    let text = format!("{speed:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text}×")
}

/// Whether the player offers captions: tracks mpv already has, or YouTube's
/// for a direct stream. A saved file offers only the subtitles saved with it.
pub fn captions_offered(state: &State, status: &mpv::Status) -> bool {
    !status.subtitles.is_empty() || (status.direct_stream && !status.idle && !state.playing_local)
}

/// A live stream that stopped although nobody stopped it: the connection was lost, or the stream is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LiveLost {
    tries: u32,
    next: Instant,
}

impl LiveLost {
    /// The next time to open the stream anew: soon at first, then once every half minute. `None` after some ten
    /// minutes, when only the button to retry is left.
    pub(crate) fn again(last: Option<Self>, now: Instant) -> Option<Self> {
        let tries = last.map_or(0, |last| last.tries + 1);
        let wait = Duration::from_secs(2 << tries.min(4)).min(Duration::from_secs(30));
        (tries < 22).then(|| Self {
            tries,
            next: now + wait,
        })
    }
}

/// So long after a live stream was opened anew by its known address, the next time asks yt-dlp again.
pub(crate) const LIVE_REOPENED: Duration = Duration::from_secs(30);

#[test]
fn a_lost_live_stream_is_tried_less_and_less_often_and_not_for_ever() {
    let now = Instant::now();
    let mut lost = LiveLost::again(None, now);
    let mut waits = Vec::new();
    while let Some(this) = lost {
        waits.push((this.next - now).as_secs());
        lost = LiveLost::again(lost, now);
    }
    assert_eq!(waits[..6], [2, 4, 8, 16, 30, 30]);
    assert_eq!(waits.len(), 22);
}

/// Whether `status` is currently at the live edge of a live stream.
pub fn at_live_edge(watching_live: bool, status: &mpv::Status) -> bool {
    watching_live && status.behind_live().is_none()
}

/// Where a seek in a live stream goes; `None`: to its edge.
fn live_target(status: &mpv::Status, seconds: f64) -> Option<f64> {
    let newest = status.live_end() - LIVE_DELAY;
    // The very first parts are gone by the time they are asked for.
    (seconds < newest - 5.0).then(|| seconds.max(status.live_start() + 5.0))
}

/// Where to open a video again that is open: `None` is a live stream's edge, below zero is as far behind it.
pub(crate) fn place(live: bool, status: &mpv::Status) -> Option<f64> {
    if live {
        status.behind_live().map(|behind| -behind)
    } else {
        Some(status.position.max(0.0))
    }
}

impl State {
    /// Shorts loop by default only outside playlist playback.
    pub(super) fn loops_short(&self, video: &Video) -> bool {
        video.short && self.playing_playlist.is_none()
    }

    fn autoplay_allowed(&self) -> bool {
        !self.watching_live()
            && !self.watching.as_ref().is_some_and(|v| self.loops_short(v))
            && !self.playback_loop
            && (self.settings.autoplay || !self.queue.is_empty())
            // Suggestions never end. Behind a locked screen only what was chosen plays on, so that the tablet can sleep.
            && !(self.tablet.locked && self.listed_next().is_none())
    }

    /// Picks the queue's first video, then the next source row, then a related video.
    pub fn next_video(&self) -> Option<&Video> {
        let id = self.watching.as_ref().map(|video| video.id.as_str());
        let shorts = self.watching.as_ref().is_some_and(|v| self.loops_short(v));
        self.listed_next().or_else(|| {
            self.details
                .ready()?
                .related
                .iter()
                .find(|video| Some(video.id.as_str()) != id && (!shorts || video.short))
        })
    }

    /// The next video of the queue or of the list that the current one was started from.
    fn listed_next(&self) -> Option<&Video> {
        if let Some(first) = self.queue.first() {
            return Some(first);
        }
        let id = self.watching.as_ref().map(|video| video.id.as_str());
        let shorts = self.watching.as_ref().is_some_and(|v| self.loops_short(v));
        let start = self
            .up_next
            .iter()
            .position(|video| Some(video.id.as_str()) == id)
            .map_or(0, |index| index + 1);
        self.up_next[start..]
            .iter()
            .find(|video| !shorts || video.short)
    }

    /// Picks the previous row in the current video's source list.
    pub fn previous_video(&self) -> Option<&Video> {
        let watching = self.watching.as_ref()?;
        let index = self
            .up_next
            .iter()
            .position(|video| video.id == watching.id)?;
        self.up_next[..index]
            .iter()
            .rev()
            .find(|video| !self.loops_short(watching) || video.short)
    }
}

/// Move one queued item without duplicating or dropping any other item.
fn reorder_queue(queue: &mut Vec<Video>, from: usize, to: usize) {
    if from < queue.len() && to < queue.len() && from != to {
        let video = queue.remove(from);
        queue.insert(to, video);
    }
}

fn within_mute_segment(segment: &Segment, position: f64) -> bool {
    position >= segment.start && position < segment.end
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SponsorTick {
    pub set_muted: Option<bool>,
    pub seek_to: Option<f64>,
    pub osd: Option<&'static str>,
}

fn skipped_osd(category: &str) -> &'static str {
    SponsorCategory::parse(category).map_or("Segment skipped", SponsorCategory::skipped_osd)
}

fn muted_osd(category: &str) -> &'static str {
    SponsorCategory::parse(category).map_or("Segment muted", SponsorCategory::muted_osd)
}

#[cfg(test)]
mod tests;
