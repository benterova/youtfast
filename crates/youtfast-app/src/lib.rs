//! The application: its state, and the actions the views ask for.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::glow;

use youtfast_appearance::theme::{self, Palette};
use youtfast_backend::{
    Backend, Command, CommentsKey, DownloadControl, Event, ForYouRequest, Payload,
    RecommendationCacheMode, Request, SignInMethod, Slot, TopicSearchConsent,
};
use youtfast_core::download::DownloadTools;
use youtfast_core::model::{
    AccountSource, Channel, ChannelAbout, ChannelHeader, ChannelMeta, ChannelTab, CommentRow,
    Details, FeedFilter, Fetch, HistoryRow, Listing, PageItems, PlaylistSummary, Quality, Rating,
    Resolution, Results, SaveTarget, Segment, SegmentAction, SettingsGroup, Source,
    SponsorBehavior, SponsorCategory, SubscriptionSort, Video, View,
};
use youtfast_core::util;
use youtfast_desktop::instance::{self, Queue as RemoteQueue};
use youtfast_logic::alerts;
use youtfast_logic::warm_pool::{SlotKind, WarmPool};
use youtfast_mpv::{self as mpv, GetProcAddress, Mpv, NativeDisplay, VideoSurface};
use youtfast_storage::account;
use youtfast_storage::downloads::Downloads;
use youtfast_storage::library::{Account, DevicePlaylist, Import, Library};
use youtfast_storage::paths::Dirs;
use youtfast_storage::settings::{Settings, ThemeChoice};
use youtfast_youtube::innertube;
use youtfast_youtube::ytdlp;

pub use action::Action;
pub use downloads::{
    DownloadButtonState, DownloadStatus, MAX_BATCH_DOWNLOAD, PendingClearFinished,
    PendingDownloadAll,
};
pub use history_cache::HistoryCache;
pub use listing_caches::{AccountSubscriptionsIndex, ChannelActivity, ListingCaches};
pub use selection::Selection;
pub use snapshots::{CachedStreams, PlaybackSnapshot, PlayingContext, TabSnapshot, WatchSnapshot};
pub use state::{
    AccountState, Page, PlayerMenu, PlaylistAdvance, RECENT_SEARCHES_LIMIT, State, SyncStatus,
    apply_sidebar_action, sidebar_uses_automatic_rail,
};
pub use tablet::Tablet;
pub use watch::failure_message;
pub use youtfast_backend::YouTubeRequestStatus;

use frame::focus;
use lifecycle::{DETAILS_KEPT, RATINGS_KEPT};
use snapshots::TAB_STASH_COMMENTS_MAX;

/// Draws one frame of the views and collects the actions they push: the
/// interface's `ui::frame`. The application calls it without depending on
/// the views, which depend on it.
pub type Views =
    fn(&mut egui::Ui, &mut State, Option<&mpv::Status>, Option<&VideoSurface>, &mut Vec<Action>);

/// How long kept details are shown instead of asked for again, in seconds;
/// views and likes move, and Refresh asks again at once.
const DETAILS_FRESH: i64 = 30 * 60;
/// How long the volume stays still before it is saved: a drag of the
/// slider is one save, not one per frame.
const VOLUME_SAVE_AFTER: Duration = Duration::from_secs(1);
/// How long kept ratings are shown instead of asked for again, in seconds:
/// the app's own changes update them, so only a rating changed elsewhere
/// (in a browser) shows late.
const RATING_FRESH: i64 = 30 * 60;

pub struct App {
    cast_worker: Option<youtfast_cast::Worker>,
    /// The TV's volume before it was muted from here.
    cast_volume: f64,
    local_playback_generation: u64,
    state: State,
    backend: Backend,
    dirs: Dirs,
    /// `None` when mpv could not start; `state.player_error` says why.
    player: Option<Mpv>,
    /// Bounded LRU pool of inactive warm/idle `(Mpv, VideoSurface)` slots
    /// (`capacity = 2`, so `K = 3` total players with the active slot).
    warm_pool: WarmPool<watch::WarmSlot>,
    /// Browser/profile for signed-in retries, independent of the active slot.
    playback_browser: Option<String>,
    /// Monotonic epoch for warm-slot LRU and idle-TTL timing.
    started_at: Instant,
    /// OpenGL loader & native display handle saved for lazily creating warm slots.
    gl_proc_address: Option<GetProcAddress>,
    native_display: NativeDisplay,
    playback_request: Option<watch::PlaybackRequest>,
    /// In-memory direct stream URLs for the active video, moved into its tab
    /// snapshot when switching away.
    active_streams: Option<CachedStreams>,
    /// When the active load bypassed yt-dlp with cached stream URLs, holds the
    /// parameters needed to retry transparently through yt-dlp on failure.
    direct_fallback: Option<watch::DirectFallback>,
    pending_local_playback: Option<watch::LocalPlayback>,
    playback_deferred: bool,
    /// Where a video goes on that is not loaded here: it plays on a TV, or is on its way there.
    resume_at: Option<(String, f64)>,
    /// When a live stream was sent to its edge, until it is known to have arrived.
    live_jump: Option<Instant>,
    live_reopened: Option<Instant>,
    live_lost: Option<player::LiveLost>,
    bot_checked_videos: HashSet<String>,
    surface: Option<VideoSurface>,
    /// Bumped by every request; each slot remembers its latest, so a late
    /// answer to an older request is dropped.
    generation: u64,
    generations: HashMap<Slot, u64>,
    topic_search: loading::ForYouTopicSearch,
    for_you_refresh: loading::ForYouRefresh,
    /// The generation the details/comments requests of the video being
    /// watched were sent with; a later `open` drops their answers.
    details_generation: u64,
    playing_generation: u64,
    playback_report: history_sync::PlaybackReport,
    playback_tick: Instant,
    buffer_policy: watch::BufferPolicy,
    /// The watch pages seen lately, so going back to one asks YouTube
    /// again only for its comments.
    details_cache: util::Recent<Details>,
    /// The account's ratings of the videos watched lately (see
    /// [`RATING_FRESH`]).
    ratings: util::Recent<Rating>,
    /// The comments page in flight, to put its token back on failure.
    more_comments_token: Option<String>,
    library_revision: std::cell::Cell<u64>,
    /// The channel the open page shows, to detect a channel switch.
    open_channel: Option<String>,
    /// The shelf's Shorts tabs were asked for this feed already; a new
    /// feed load asks again, but only while Home is showing the shelf.
    shelf_asked: bool,
    /// Where Back goes: the pages a video, channel or playlist was opened
    /// from.
    back: Vec<navigation::Location>,
    forward: Vec<navigation::Location>,
    /// The palettes the settings page offers, scanned off the interface
    /// thread.
    custom_themes: theme::Catalog,
    /// Wakes the window when a theme scan finishes or a watched file
    /// changes.
    theme_waker: fastframe_theme::Waker,
    /// A change of palette revealed from the middle of the window outwards.
    theme_transition: fastframe_theme::Transition,
    /// The cursor's reset marker: the view and listing it was zeroed for.
    cursor_key: (View, usize),
    /// When the volume last changed, while it is not yet saved.
    volume_changed: Option<Instant>,
    /// The search text suggestions were last asked for, and when the
    /// field last changed: they are asked once typing pauses.
    suggested: String,
    query_changed: Option<(String, Instant)>,
    /// The search on its way (its generation, and whether it is for more rows), and since when.
    search_since: Option<((u64, bool), Instant)>,
    /// The kept captions language still has to be picked for the video
    /// loaded.
    captions_pending: bool,
    /// User changed playback speed manually during the current video.
    speed_manual: bool,
    /// Whether the current video's initially applied speed treated it as live.
    applied_speed_live: bool,
    /// Whether per-channel speed precedence has been resolved for the current video.
    speed_channel_applied: bool,
    /// What later launches ask the running copy, drained each frame.
    remote: RemoteQueue,
    /// The desktop's media controls.
    media: now_playing::MediaControls,
    /// The login session: the screen lock and keeping the screen on.
    session: youtfast_desktop::session::Session,
    /// Since when the window has been out of sight.
    hidden_since: Option<Instant>,
    stuck: tablet::Stuck,
    pace: tablet::Pace,
    /// The notice on the screen, and since when.
    notice_since: Option<(String, Instant)>,
    /// Until when the sound does not wait for pictures that start again.
    catching_up: Option<Instant>,
    stats_at: Option<Instant>,
    /// The installed fonts for other scripts, until they are in.
    fonts: Option<theme::SystemFonts>,
    /// Held so the instance lock and channel outlive the app; the app
    /// creator closure is dropped once it has run.
    _instance: std::sync::Arc<instance::Guard>,
    /// Verified Windows update waiting for process exit before applying.
    pending_update: Option<youtfast_desktop::updater::PendingUpdate>,
    /// Launch the updated binary once `on_exit` finishes cleanup.
    relaunch_after_exit: bool,
    /// Ensures `on_exit` spawns any update/relaunch helper at most once.
    update_dispatched: bool,
    /// When the local library last changed while device sync is enabled.
    sync_dirty_since: Option<Instant>,
    /// Invalidates both inbound and outbound results after reconfiguration.
    device_sync_generation: u64,
    views: Views,
}

mod accounts;
mod action;
mod apply;
pub mod cast;
pub mod chat;
pub mod dearrow;
mod device_sync;
mod downloads;
mod events;
mod frame;
mod history_cache;
mod history_sync;
pub mod images;
mod lifecycle;
mod listing_caches;
mod loading;
mod navigation;
mod notifications;
pub mod now_playing;
pub mod player;
mod selection;
mod snapshots;
mod state;
#[cfg(test)]
mod subscription_state_tests;
mod tablet;
#[cfg(test)]
mod test_support;
mod themes;
pub mod touch;
mod video_actions;
mod watch;
#[cfg(test)]
mod watch_bench;
