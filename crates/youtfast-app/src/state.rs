//! What the views draw from: the state, and the small types it holds.

use youtfast_backend::YouTubeRequestStatus;

use super::{
    Account, AccountSubscriptionsIndex, Action, Channel, ChannelAbout, ChannelHeader, ChannelMeta,
    ChannelTab, CommentRow, Details, DownloadStatus, DownloadTools, Downloads, FeedFilter, Fetch,
    HashMap, HashSet, HistoryCache, HistoryRow, Instant, Library, Listing, ListingCaches, Palette,
    PendingDownloadAll, PlaylistSummary, Rating, Resolution, Results, SaveTarget, Segment,
    Selection, Settings, SettingsGroup, Source, SubscriptionSort, TabSnapshot, Video, View,
    account, cast, dearrow, downloads, innertube, player, theme,
};

/// The signed-in account, as the interface shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum AccountState {
    #[default]
    SignedOut,
    SigningIn,
    SignedIn(u32),
    /// Signing in failed, or the kept session stopped working.
    Failed(String),
}

/// The playlist or channel a page shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Channel(Channel),
    Playlist { id: String, name: String },
}

/// Status of peer-to-peer device library synchronization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SyncStatus {
    #[default]
    Idle,
    Syncing,
    Synced(i64),
    Failed(String),
}

/// What the views draw from.
#[derive(Default)]
pub struct State {
    pub video_tabs: youtfast_logic::video_tabs::VideoTabs<TabSnapshot>,
    pub cast: cast::State,
    /// The tablet interface and what it keeps between frames.
    pub tablet: crate::Tablet,
    pub view: View,
    /// The search field's text.
    pub query: String,
    pub results: Results,
    pub search_options: innertube::SearchOptions,
    pub search_query: String,
    pub results_channels: Listing<Channel>,
    pub results_playlists: Listing<PlaylistSummary>,
    pub subscriptions_query: String,
    pub subscriptions_sort: SubscriptionSort,
    pub channel_info: HashMap<String, ChannelMeta>,
    #[doc(hidden)]
    pub channel_info_generation: u64,
    #[doc(hidden)]
    pub listing_caches: std::cell::RefCell<ListingCaches>,
    pub history_query: String,
    pub watch_later_query: String,
    pub liked_query: String,
    pub playlists_query: String,
    pub history_filter: youtfast_logic::history::HistoryFilter,
    pub history_needs_refresh: bool,
    pub history_requested_at: Option<i64>,
    pub channel_order: innertube::ChannelOrder,
    pub playlist_details: Option<innertube::PlaylistDetails>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The results' next page, and a page on its way (or its error).
    pub results_more: Option<innertube::More>,
    pub results_more_state: Fetch<()>,
    /// The home feed (long videos; shorts go to the shelf).
    pub feed: Listing<Video>,
    /// How many feed rows are drawn; the rest sit behind scrolling.
    pub feed_shown: usize,
    /// Home's chip: which of the drawn rows it shows.
    pub feed_filter: FeedFilter,
    /// The account feed's next page, when it has one.
    pub feed_more: Option<innertube::More>,
    /// A feed continuation on its way, or its error.
    pub feed_more_state: Fetch<()>,
    /// Home's shorts shelf.
    pub shorts: Listing<Video>,
    /// Home's For you, its next page (the account's only) and a page on
    /// its way.
    pub for_you: Listing<Video>,
    pub for_you_more: Option<innertube::More>,
    pub for_you_more_state: Fetch<()>,
    /// Source of the last For you result, retained during a local reload.
    pub for_you_source: Option<Source>,
    /// `true` while For you shows an early partial batch and remaining local
    /// candidate lookups are still running.
    #[doc(hidden)]
    pub for_you_partial: bool,
    /// When the feed last landed; one fresh enough already is the
    /// alerts check's answer.
    pub feed_loaded_at: Option<i64>,
    /// The signed-in account's lists, each with the next page's
    /// directions and a page on its way (or its error).
    pub account_subscriptions: Listing<Channel>,
    #[doc(hidden)]
    pub account_subscriptions_index: std::cell::RefCell<AccountSubscriptionsIndex>,
    pub subscriptions_more: Option<innertube::More>,
    pub subscriptions_more_state: Fetch<()>,
    pub account_history: Listing<HistoryRow>,
    /// Bumped whenever `account_history` changes, so `history_rows` knows
    /// when to rebuild.
    pub account_history_generation: u64,
    /// History's merged, filtered rows (see [`State::history_cache`]).
    pub history_cache: std::cell::RefCell<Option<HistoryCache>>,
    pub history_more: Option<innertube::More>,
    pub history_more_state: Fetch<()>,
    pub account_watch_later: Listing<Video>,
    pub watch_later_more: Option<innertube::More>,
    pub watch_later_more_state: Fetch<()>,
    pub liked: Listing<Video>,
    pub liked_more: Option<innertube::More>,
    pub liked_more_state: Fetch<()>,
    pub playlists: Listing<PlaylistSummary>,
    pub playlists_more: Option<innertube::More>,
    pub playlists_more_state: Fetch<()>,
    pub page: Option<Page>,
    pub page_videos: Listing<Video>,
    /// What this computer keeps, with or without an account.
    pub library: Library,
    /// Device-local media downloads and restartable queue.
    pub downloads: Downloads,
    /// Transient progress and waiting status for active downloads.
    pub download_status: HashMap<String, DownloadStatus>,
    /// Records retained until the download manager reports the result.
    pub deleting: HashSet<String>,
    pub pending_clear_finished: Option<downloads::PendingClearFinished>,
    /// Availability of `yt-dlp` and `ffmpeg` detected on `PATH`.
    pub download_tools: Option<DownloadTools>,
    /// Whether this run already asked the backend to look for the tools.
    pub download_tools_requested: bool,
    /// Whether a download finished since the user last visited the Downloads page.
    pub downloads_unseen: bool,
    /// Whether the one-time downloads notice modal is currently open.
    pub downloads_notice_open: bool,
    /// Whether the top bar downloads popover is open.
    pub downloads_popup_open: bool,
    /// Pending "Download all" confirmation batch.
    pub pending_download_all: Option<PendingDownloadAll>,
    /// Whether the currently playing video was opened from a local downloaded file.
    pub playing_local: bool,
    /// Whether the watch page is showing saved offline metadata after a network failure.
    pub offline_details: bool,
    pub account: AccountState,
    /// Account or device, on pages that exist both ways.
    pub source: Source,
    /// Browsers to sign in with, as found on this computer.
    pub browsers: Vec<&'static str>,
    pub browser: String,
    /// A message for the user that belongs to no page.
    pub notice: Option<String>,
    /// The `?` overlay's bindings list is open.
    pub keys_open: bool,
    /// The keyboard cursor: the selected row in the current view's list.
    pub cursor: usize,
    /// Whether keyboard navigation (`j`/`k`/`g`/`G`) has activated the cursor
    /// highlight on the current list, so opening a view does not leave row 0
    /// permanently looking hovered before the keyboard moves it.
    pub cursor_active: bool,
    /// Set on the frame the cursor moved, so only that frame scrolls
    /// the row into view — asking every frame glues the page to it.
    pub cursor_moved: bool,
    /// Vertical page scroll requested by the arrow keys this frame, in points.
    pub page_scroll: f32,
    pub watching: Option<Video>,
    /// The list the video being watched was opened from.
    pub up_next: Vec<Video>,
    /// Shown over the video in place of the picture.
    pub player_error: Option<String>,
    pub youtube_requests: YouTubeRequestStatus,
    pub fullscreen: bool,
    /// Whether only audio is being streamed and decoded. Kept only for the
    /// current playback, not between runs.
    pub audio_only: bool,
    /// The sidebar toggle has been pressed this run: since then the saved
    /// choice rules every page, over the watch page's automatic rail.
    pub sidebar_toggled: bool,
    /// The seek bar's position while it is dragged.
    pub seek_preview: Option<f64>,
    /// The choices kept between runs (quality, volume).
    pub settings: Settings,
    /// The colours the interface draws, resolved from the settings.
    pub palette: Palette,
    /// The style applied alongside `palette`, which may lag the saved choice during capture.
    pub applied_interface_style: theme::InterfaceStyle,
    /// The palettes the settings page lists, as (filename, display name).
    pub themes: Vec<(String, String)>,
    /// Whether the desktop's palette is followed (Omarchy on Linux).
    pub follows_omarchy: bool,
    /// The interface font asked for (the system's, or a chosen family) could
    /// not be used, so Inter draws instead (`theme::face_missing`).
    pub interface_font_missing: bool,
    /// The installed families the settings offer as interface fonts
    /// (`theme::installed_families`); empty until listed, and outside Linux.
    pub font_families: Vec<String>,
    /// What the theme setting says under it; empty when all is well.
    pub theme_status: String,
    /// Where the palette files live, for the settings page to say.
    pub themes_dir: String,
    /// What the video being watched offers, highest first; empty until it
    /// loads.
    pub resolutions: Vec<Resolution>,
    /// The watch page's view of the video: description, chapters, comments.
    pub details: Fetch<Details>,
    /// The comments loaded so far.
    pub comments: Fetch<Vec<CommentRow>>,
    pub chat: crate::chat::Chat,
    /// The next comments page's token.
    pub comments_next: Option<String>,
    /// The next comments page on its way, or its error; a double click on
    /// `[ load more ]` cannot send the same page twice.
    pub comments_more: Fetch<()>,
    /// Visitor data the comments requests carry.
    pub comments_visitor_data: Option<String>,
    /// Original page tokens, kept only in memory to renew attachment URLs.
    pub comment_pages: HashMap<String, String>,
    pub comment_image_refreshes: HashSet<String>,
    /// Each comment's replies by comment id, when opened.
    pub replies: HashMap<String, Fetch<Vec<CommentRow>>>,
    /// The description expanded past its first rows.
    pub description_open: bool,
    /// The comments (and replies) expanded past their first rows, by id.
    pub comments_open: HashSet<String>,
    /// The account's rating of the video being watched.
    pub rating: Fetch<Rating>,
    /// The rating the like count was taken with, so a new rating moves the
    /// count shown by one.
    pub rating_base: Rating,
    /// Account writes in flight, keyed by video or video and playlist.
    pub rating_pending: HashSet<String>,
    pub save_pending: HashSet<(String, String)>,
    /// The save menu's account playlists, asked for when it first opens.
    pub save_targets: Fetch<Vec<SaveTarget>>,
    /// The share menu's `Start at` box: links start where the video is.
    pub share_at_time: bool,
    /// The channel page's header, kept while the same channel is open.
    pub channel_header: Option<ChannelHeader>,
    /// Which tab the channel page shows.
    pub channel_tab: ChannelTab,
    /// The channel page's playlists tab.
    pub page_playlists: Listing<PlaylistSummary>,
    /// The channel page's About pane.
    pub channel_about: Fetch<ChannelAbout>,
    /// The channel tab's next page, when there is one.
    pub page_more: Option<innertube::More>,
    /// The continuation on its way, or its error.
    pub page_more_state: Fetch<()>,
    /// The channel page's own search field's text.
    pub channel_query: String,
    /// The add-account form's fields.
    pub account_name: String,
    pub account_profile: String,
    /// The browser profiles found on this computer, each signed in with
    /// one click.
    pub browser_profiles: Vec<account::BrowserProfile>,
    /// The form's Advanced part (a browser and profile by hand) is open.
    pub account_advanced: bool,
    /// The account row being renamed, and the field's text.
    pub renaming: Option<(u32, String)>,
    /// The account row asking `remove?`.
    pub removing: Option<u32>,
    /// Accounts awaiting confirmation from the local credential store.
    pub removing_accounts: HashSet<u32>,
    pub switching_account: Option<u32>,
    /// Unseen uploads from the last check.
    pub alerts: Vec<Video>,
    /// The rows the Notifications view shows during this visit.
    pub alerts_visit: Vec<Video>,
    /// Whether the top-bar notifications popup is open.
    pub notifications_popup_open: bool,
    /// Unix seconds of the last check (the page's hint line).
    pub last_checked: Option<i64>,
    /// A check is in flight.
    pub alerts_checking: bool,
    /// The player's controls over the video stay until then: the pointer
    /// moved over it lately.
    pub controls_until: Option<Instant>,
    /// The player's own menu (speed, quality, captions), drawn over the
    /// video.
    pub player_menu: PlayerMenu,
    /// A short note over the video ("+10 s", "1.5×") and when it goes.
    pub osd: Option<(String, Instant)>,
    /// What plays next, before Up next: `Add to queue` and `Play next`.
    pub queue: Vec<Video>,
    /// The video the end-of-video countdown leads to, and when it starts.
    pub autoplay: Option<(Video, Instant)>,
    /// SponsorBlock's segments of the video being watched.
    pub segments: Vec<Segment>,
    /// Whether SponsorBlock already answered for the video being watched.
    pub segments_loaded: bool,
    /// The segments already skipped (or whose auto-mute was manually
    /// overridden), by index: seeking back into a skipped segment plays it.
    pub skipped: HashSet<usize>,
    /// The segment index that SponsorBlock currently has mpv muted for, if any.
    pub sponsor_muted: Option<usize>,
    /// Bounded in-memory cache of DeArrow community titles/thumbnails (never on disk).
    pub dearrow: dearrow::DeArrowCache,
    /// What YouTube suggests for the search being typed.
    pub suggestions: Vec<String>,
    /// The suggestion the arrow keys picked, if any.
    pub suggestion_cursor: Option<usize>,
    /// The mini player was closed: the video stays paused until reopened.
    pub mini_closed: bool,
    /// Whether the pop-out picture-in-picture OS window is open.
    pub pip_open: bool,
    /// Initial logical dimensions captured when opening the PiP window.
    pub pip_size: [f32; 2],
    /// State and action bridge for the deferred PiP viewport.
    pub pip_bridge: player::PipBridge,
    /// A return from the mini player reveals the inline video again.
    pub watch_scroll_to_video: bool,
    /// Vertical scroll offset of the watch page, kept for inactive tab snapshots.
    pub watch_scroll_offset: f32,
    /// One-shot vertical scroll offset to restore when returning to a tab.
    pub watch_restore_scroll: Option<f32>,
    pub playback_loop: bool,
    pub extras: Fetch<youtfast_youtube::extras::Extras>,
    pub transcript_open: bool,
    pub transcript_query: String,
    pub transcript_follow: bool,
    pub playing_playlist: Option<String>,
    pub playing_more: Option<innertube::More>,
    pub playing_more_state: Fetch<()>,
    pub playing_waiting: Option<PlaylistAdvance>,
    /// The wheel step, touchpad scale and glide, and axis lock for scrolling.
    pub scrolling: fastframe_scroll::Scrolling,
    /// Status of checking for or installing a YouTFast release update.
    pub update: youtfast_desktop::updater::UpdateState,
    /// Whether the full installed changelog is expanded in Settings → About.
    pub full_changelog_open: bool,
    /// Whether the `Ctrl+K` / `Cmd+K` command palette modal is open.
    pub palette_open: bool,
    /// The text currently typed in the command palette's search box.
    pub palette_query: String,
    /// The highlighted row index in the command palette's filtered list.
    pub palette_cursor: usize,
    /// Recent non-empty search queries submitted in this session, most recent first.
    pub recent_searches: Vec<String>,
    /// A Settings section requested by the command palette to scroll into view.
    pub settings_group: Option<SettingsGroup>,
    /// Status of peer-to-peer device sync.
    pub sync_status: SyncStatus,
    /// Draft text for the Settings → History → Listen port field.
    pub sync_port_draft: String,
    /// Reachable local VPN and LAN addresses for this computer.
    pub sync_addresses: Vec<youtfast_storage::sync::LocalSyncAddress>,
    /// In-memory multi-select state for the active video listing; never persisted.
    pub selection: Selection,
}

/// Maximum number of recent searches kept in memory for the command palette.
pub const RECENT_SEARCHES_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistAdvance {
    Manual,
    Autoplay,
}

/// Which page of the player's menu is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerMenu {
    #[default]
    Closed,
    Main,
    Speed,
    Quality,
    Captions,
    CaptionStyle,
}

impl State {
    /// The sidebar's toggle (`b`, or the top bar's button).
    pub fn toggle_sidebar(&mut self, automatically_collapsed: bool) {
        // The watch page starts folded to its rail, so the first press there
        // opens the sidebar instead of folding it again. Narrow windows use
        // the same automatic rail. From the first use the saved choice rules
        // every page, remembered for the run.
        if !self.sidebar_toggled {
            let was_collapsed = self.settings.sidebar_collapsed || automatically_collapsed;
            self.settings.sidebar_collapsed = !was_collapsed;
        } else {
            self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
        }
        self.sidebar_toggled = true;
    }

    /// The video being watched is a live stream now: yt-dlp's word once it
    /// has loaded, the list's or the watch page's until then.
    pub fn watching_live(&self) -> bool {
        self.watching.as_ref().is_some_and(|video| video.live)
    }

    /// The video being watched is a Short: drawn upright, looping.
    pub fn watching_short(&self) -> bool {
        self.watching.as_ref().is_some_and(|video| video.short)
    }

    pub fn signed_in(&self) -> bool {
        matches!(self.account, AccountState::SignedIn(_))
    }

    /// Whether `index` is the active keyboard cursor row or card.
    pub fn is_cursor(&self, index: usize) -> bool {
        self.cursor_active && self.cursor == index
    }

    /// Clears and resets the keyboard cursor for a new or changed list.
    pub fn reset_cursor(&mut self) {
        self.cursor = 0;
        self.cursor_active = false;
    }

    /// Records a submitted search query at the front of [`Self::recent_searches`],
    /// deduplicating case-insensitively and bounding to [`RECENT_SEARCHES_LIMIT`].
    pub fn record_recent_search(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let lowered = query.to_lowercase();
        self.recent_searches
            .retain(|existing| existing.to_lowercase() != lowered);
        self.recent_searches.insert(0, query.to_owned());
        self.recent_searches.truncate(RECENT_SEARCHES_LIMIT);
    }

    /// The account the app is signed in as, by its library id.
    pub fn active_account(&self) -> Option<&Account> {
        self.library
            .active_account
            .and_then(|id| self.library.account(id))
    }

    /// Where account-or-device pages take their list from now.
    pub fn source(&self) -> Source {
        if self.signed_in() {
            self.source
        } else {
            Source::Device
        }
    }

    /// History has its own filter in merged modes; other pages keep `source`.
    pub fn merged_history(&self) -> bool {
        self.signed_in()
            && self.settings.history_sync != youtfast_storage::settings::HistorySync::Separate
    }

    /// Where to start a video: where it was left on this device or, signed in,
    /// anywhere else with the account.
    pub fn resume_position(&self, id: &str) -> Option<f64> {
        let row = self
            .signed_in()
            .then(|| self.account_history.items())
            .and_then(|rows| rows.iter().find(|row| row.video.id == id));
        let Some(row) = row else {
            return self.library.resume_position(id);
        };
        let device = self
            .library
            .watched(id)
            .then(|| self.library.history().iter().find(|w| w.video.id == id))
            .flatten();
        youtfast_logic::history::resume(device, row, youtfast_core::util::now())
            .filter(|left| *left >= youtfast_storage::library::RESUME_MARGIN)
    }

    /// None denotes All, available only to signed-in merged history.
    pub fn history_source(&self) -> Option<Source> {
        use youtfast_logic::history::HistoryFilter;
        if !self.merged_history() {
            return Some(self.source());
        }
        match self.history_filter {
            HistoryFilter::All => None,
            HistoryFilter::Account => Some(Source::Account),
            HistoryFilter::Device => Some(Source::Device),
        }
    }

    /// Whether `video` passes local hidden/blocked and `hide_watched` filters
    /// for Home and Subscriptions.
    pub fn shows_feed_video(&self, video: &Video) -> bool {
        !self.library.is_hidden(video)
            && (!self.settings.hide_watched || !self.library.watched(&video.id))
    }

    /// Whether local For you has eligible watch history seeds or active topic queries.
    pub fn has_local_for_you_inputs(&self) -> bool {
        youtfast_logic::recommend::has_eligible_history(&self.library)
            || !self
                .settings
                .recommendations
                .topic_queries(false)
                .is_empty()
    }

    pub fn merge_channel_meta(&mut self, channel_id: String, meta: ChannelMeta) {
        if !meta.is_empty() && !channel_id.is_empty() {
            self.channel_info
                .entry(channel_id)
                .or_default()
                .merge_from(meta);
            self.channel_info_generation = self.channel_info_generation.wrapping_add(1);
        }
    }

    pub fn merge_channel_metas(&mut self, metas: Vec<(String, ChannelMeta)>) {
        for (channel_id, meta) in metas {
            self.merge_channel_meta(channel_id, meta);
        }
    }
}

/// Applies the sidebar action through the shared state transition used by
/// the app, demo and UI regression test.
pub fn apply_sidebar_action(state: &mut State, action: Action, width: f32) -> bool {
    let Action::ToggleSidebar = action else {
        return false;
    };
    let automatically_collapsed = sidebar_uses_automatic_rail(state, width);
    state.toggle_sidebar(automatically_collapsed);
    true
}

/// Whether the current view/window would use the rail before the user
/// overrides that automatic choice in this run.
pub fn sidebar_uses_automatic_rail(state: &State, width: f32) -> bool {
    state.view == View::Watch || width < 900.0
}
