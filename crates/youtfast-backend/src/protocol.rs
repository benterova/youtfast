//! What the interface and the runtime say to each other: [`Command`]s
//! one way, [`Event`]s the other, and the list requests and answers they
//! carry.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use youtfast_core::download::DownloadTools;
use youtfast_core::model::{
    Channel, ChannelAbout, ChannelHeader, ChannelMeta, HistoryRow, PageItems, PlaylistSummary,
    Rating, SaveTarget, Video,
};
use youtfast_storage::downloads::Downloads;
use youtfast_storage::library::{Account, Import, Library};
use youtfast_storage::settings::Settings;
use youtfast_youtube::innertube;

mod download;

pub use download::{DownloadControl, DownloadEvent, DownloadJob};

/// A file the user is choosing in the native dialog. Made on the interface
/// thread (macOS requires it there) and awaited on the runtime.
pub type Picked = Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>;

/// The view owns the sender; dropping it removes obsolete work from the
/// semaphore queues. A transfer already in progress can still populate disk.
#[derive(Clone, Debug)]
pub struct ThumbnailInterest(tokio::sync::watch::Sender<()>);
pub type ThumbnailRequest = (String, bool, tokio::sync::watch::Receiver<()>);

impl ThumbnailInterest {
    pub fn pair() -> (Self, tokio::sync::watch::Receiver<()>) {
        let (tx, rx) = tokio::sync::watch::channel(());
        (Self(tx), rx)
    }

    pub fn cancel(self) {
        self.0.send_replace(());
    }
}

/// A single, revocable opt-in generation. Re-enabling creates a fresh token.
#[derive(Clone, Debug)]
pub struct DeArrowConsent(Arc<AtomicBool>);

impl DeArrowConsent {
    /// Starts a new generation after the user has opted in.
    pub fn granted() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    /// Revokes this generation for all queued work and outstanding replies.
    pub fn revoke(self) {
        self.0.store(false, Ordering::Release);
    }

    /// Whether this generation still authorizes a request or its reply.
    pub fn is_current(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Each For you load authorizes topic searches only until it is superseded.
#[derive(Clone)]
pub struct TopicSearchConsent(tokio::sync::watch::Sender<bool>);

impl TopicSearchConsent {
    pub fn granted() -> Self {
        Self(tokio::sync::watch::channel(true).0)
    }

    pub fn revoke(self) {
        self.0.send_replace(false);
    }

    /// Whether the load still authorizes topic searches and their results.
    pub fn is_current(&self) -> bool {
        *self.0.borrow()
    }

    pub(super) async fn revoked(&self) {
        let _ = self.0.subscribe().wait_for(|&current| !current).await;
    }
}

/// The list a request fills. One request per slot is current; an answer
/// to an older one is dropped (see `App::generations`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Search,
    Feed,
    Subscriptions,
    History,
    WatchLater,
    Liked,
    Playlists,
    /// A playlist's or a channel's videos.
    Page,
    /// Home's shorts shelf.
    Shorts,
    /// The timer's new-upload check (same sources as the feed).
    Alerts,
    /// Home's For you.
    ForYou,
}

/// How local recommendation candidate lookups interact with the cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecommendationCacheMode {
    /// Reuse fresh cached pages without network; serve stale cached pages as
    /// an immediate preview while fetching fresh replacements.
    #[default]
    PreferCache,
    /// Local ranking edits: use fresh cached candidates only, never fetch.
    CacheOnly,
    /// Explicit user refresh: bypass fresh cache entries to fetch new pages.
    Refresh,
}

/// Payload for [`Request::ForYou`], boxed to keep [`Request`] and [`Command`] compact.
pub struct ForYouRequest {
    pub account: bool,
    /// Controls how local candidate lookups read and refresh the cache.
    pub cache_mode: RecommendationCacheMode,
    pub seeds: Vec<youtfast_logic::recommend::Seed>,
    pub taste: youtfast_logic::recommend::Taste,
    pub preferences: youtfast_storage::settings::Recommendations,
    pub topic_search_consent: TopicSearchConsent,
}

pub enum Request {
    Search {
        query: String,
        options: innertube::SearchOptions,
    },
    MoreSearch {
        more: innertube::More,
        kind: innertube::SearchKind,
    },
    /// The home feed: the account's when signed in, plus these channels'
    /// RSS.
    Feed {
        channels: Vec<Channel>,
        account: bool,
    },
    Subscriptions,
    History,
    WatchLater,
    Liked,
    Playlists,
    Playlist(String),
    /// A channel page's tab: its videos, shorts or live list, its
    /// playlists, or its search.
    ChannelTab {
        id: String,
        tab: youtfast_core::model::ChannelTab,
        order: innertube::ChannelOrder,
    },
    /// A channel page's About pane.
    ChannelAbout {
        id: String,
        needs_header: bool,
    },
    /// The next page of the channel tab's or a playlist's list.
    More {
        more: youtfast_youtube::innertube::More,
        /// `true` to continue the playlists tab, `false` a video list.
        playlists: bool,
    },
    /// The next page of the account's feed.
    MoreFeed(youtfast_youtube::innertube::More),
    /// The next page of the account's subscriptions.
    MoreSubscriptions(youtfast_youtube::innertube::More),
    /// The next page of the account's history.
    MoreHistory(youtfast_youtube::innertube::More),
    /// The next page of an account video list (Watch later, liked).
    MoreVideos(youtfast_youtube::innertube::More),
    /// The next page of the account's playlists.
    MorePlaylists(youtfast_youtube::innertube::More),
    /// The timer's check of the feed's sources.
    Alerts {
        channels: Vec<Channel>,
        account: bool,
    },
    /// The Shorts tabs of the feed's channels, for Home's shelf.
    Shorts {
        channels: Vec<String>,
    },
    /// Home's For you: the account's when `account` and
    /// it has some, else the seeds' related videos ranked by the taste.
    ForYou(Box<ForYouRequest>),
}

pub enum Payload {
    Search {
        items: PageItems,
        channel_meta: Vec<(String, ChannelMeta)>,
        more: Option<innertube::More>,
    },
    PlaylistPage {
        details: Box<innertube::PlaylistDetails>,
        items: Vec<Video>,
        more: Option<innertube::More>,
    },
    Videos(Vec<Video>),
    /// The feed's first page and its continuation.
    Feed {
        videos: Vec<Video>,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// A video list's first page and its continuation (Watch later,
    /// liked videos, a playlist's videos).
    VideoList {
        items: Vec<Video>,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// The first page of the account's subscriptions and its continuation.
    Channels {
        items: Vec<Channel>,
        channel_meta: Vec<(String, ChannelMeta)>,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// The first page of the account's history and its continuation.
    History {
        items: Vec<HistoryRow>,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// The first page of the account's playlists and its continuation.
    Playlists {
        items: Vec<PlaylistSummary>,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// A channel tab's first page: the header plus videos or playlists.
    ChannelPage {
        header: Box<ChannelHeader>,
        items: PageItems,
        more: Option<youtfast_youtube::innertube::More>,
    },
    /// A channel's About tab.
    About {
        header: Option<Box<ChannelHeader>>,
        about: Box<ChannelAbout>,
    },
    /// Home's For you, and whether it is the account's own.
    ForYou {
        videos: Vec<Video>,
        more: Option<youtfast_youtube::innertube::More>,
        from_account: bool,
        /// `true` for an early batch emitted while remaining local candidates
        /// are still being fetched.
        partial: bool,
    },
    /// A continued page of a paged list.
    More {
        items: PageItems,
        channel_meta: Vec<(String, ChannelMeta)>,
        more: Option<youtfast_youtube::innertube::More>,
    },
}

/// Which comment list a [`Command::LoadComments`] fills.
#[derive(Clone, Debug, PartialEq)]
pub enum CommentsKey {
    /// The video's own comments.
    Top,
    /// A comment's replies.
    Replies(String),
    /// Renew only the attachment URL, leaving the comment and paging intact.
    ImageRefresh { comment: String, old_url: String },
}

pub enum Command {
    /// Report one started playback in this session only.
    MarkWatched {
        id: String,
        session: u64,
    },
    LoadPlaylistMore {
        generation: u64,
        id: String,
        more: youtfast_youtube::innertube::More,
    },
    LoadExtras {
        generation: u64,
        id: String,
        language: String,
    },
    Load {
        slot: Slot,
        generation: u64,
        request: Request,
        allow_probe: bool,
    },
    /// The watch page's metadata, description, chapters and the comments'
    /// first token.
    LoadDetails {
        generation: u64,
        id: String,
        allow_probe: bool,
    },
    /// The alerts timer: 0 turns it off, a number of minutes restarts it.
    SetAlertsEvery(u32),
    /// Put new uploads on the desktop.
    Notify {
        videos: Vec<Video>,
        language: youtfast_i18n::Locale,
    },
    /// A page of comments or replies.
    LoadComments {
        generation: u64,
        key: CommentsKey,
        video_id: String,
        token: String,
        allow_probe: bool,
        visitor_data: Option<String>,
    },
    /// The next answer of a live chat.
    LoadChat {
        generation: u64,
        token: String,
    },
    ImportTakeout {
        picked: Picked,
        revision: u64,
    },
    ExportLibrary(Picked, Box<Library>),
    ExportOpml(Picked, Vec<Channel>),
    ImportBackup {
        picked: Picked,
        revision: u64,
    },
    MergeImport {
        library: Box<Library>,
        import: Box<Import>,
        revision: u64,
    },
    /// The account's rating of a video.
    LoadRating(String),
    /// Rate a video on the account (`Rating::None` clears it).
    Rate {
        id: String,
        rating: Rating,
        /// The rating shown before, to put back if YouTube refuses.
        previous: Rating,
    },
    /// The account's playlists, each with whether it holds the video.
    LoadSaveTargets(String),
    /// Add the video to an account playlist, or take it out.
    SetSaved {
        id: String,
        playlist: String,
        saved: bool,
    },
    /// A new account signs in: file or browser read first, then the
    /// session lands in the keyring under the account's id.
    AddAccount {
        account: Account,
        method: SignInMethod,
    },
    /// Sign back in as this account with its kept session.
    Switch(Account),
    /// Leave the current account; its session stays in the keyring.
    SignOut,
    /// Reset a failed session without clearing the user's selected account.
    ResetSession,
    /// Forget an account: its keyring entry is deleted too.
    RemoveAccount(u32),
    SaveLibrary(Box<Library>),
    /// Refresh the backend's in-memory Library snapshot for device sync
    /// without marking the Library dirty for disk persistence.
    SyncLibrarySnapshot(Box<Library>),
    SaveSettings(Box<Settings>),
    /// Thumbnail URLs the interface is drawing from the network, for the
    /// disk cache to keep next time.
    CacheThumbnails(Vec<ThumbnailRequest>),
    /// Community thumbnail requests, never written to disk.
    DeArrowThumbnails {
        urls: Vec<ThumbnailRequest>,
        consent: DeArrowConsent,
    },
    /// What YouTube suggests for the search being typed.
    Suggest(String),
    /// The SponsorBlock segments of a video, by its id.
    LoadSegments(String),
    /// DeArrow community branding for a video, requested by hash prefix.
    DeArrow {
        video_id: String,
        consent: DeArrowConsent,
    },
    /// Scan installed browsers and their profile lists off the interface thread.
    LoadBrowserProfiles,
    /// Check GitHub Releases for a newer version of YouTFast.
    CheckForUpdates {
        manual: bool,
    },
    /// Enable or disable the periodic background release-check timer.
    SetUpdateSchedule(bool),
    /// Download, verify SHA-256 and install `release`.
    InstallUpdate {
        release: Box<youtfast_desktop::updater::ReleaseInfo>,
        auto: bool,
    },
    /// Show a desktop notification about a new or automatically installed version.
    NotifyUpdate {
        version: String,
        kind: youtfast_desktop::updater::UpdateKind,
        auto_installed: bool,
        language: youtfast_i18n::Locale,
    },
    /// Configure the encrypted device-sync listener and background schedule.
    ConfigureDeviceSync {
        settings: youtfast_storage::settings::DeviceSync,
        generation: u64,
    },
    /// Run a one-shot peer library sync against the configured peer address.
    SyncDevices {
        generation: u64,
        manual: bool,
    },
    /// Queue one video for signed-out local downloading.
    Download(Box<DownloadJob>),
    /// Pause, cancel, retry, or reconfigure the download queue.
    DownloadControl(DownloadControl),
    /// Check whether `yt-dlp` and `ffmpeg` are available on `PATH`.
    CheckDownloadTools,
    /// Persist the latest downloads snapshot through its `SaveGate`.
    SaveDownloads(Box<Downloads>),
    /// Stop any running job, then delete the files owned by this download.
    DeleteDownload {
        id: String,
        files: Vec<PathBuf>,
        partial: bool,
    },
    /// The app has received the outcome and now tracks its files.
    AcknowledgeDownloadOutcome(String),
    /// Reveal a downloaded file or open the download folder in the file manager.
    ShowInFolder(PathBuf),
    /// Await a native folder picker opened on the UI thread.
    PickDownloadFolder(Picked),
}

/// How a new account proves itself.
pub enum SignInMethod {
    /// A cookies.txt the user picked; the file is read on the backend.
    File(Picked),
    /// A browser's cookies, through yt-dlp (`browser` or
    /// `browser:profile`, already in the account's source).
    Browser,
}

pub enum Event {
    YouTubeRequests(super::YouTubeRequestStatus),
    HistoryMarked,
    PlayingPlaylist {
        generation: u64,
        id: String,
        result: Result<(Vec<Video>, Option<youtfast_youtube::innertube::More>), String>,
    },
    Extras {
        generation: u64,
        result: Result<youtfast_youtube::extras::Extras, String>,
    },
    Loaded {
        slot: Slot,
        generation: u64,
        result: Result<Payload, String>,
    },
    Details {
        generation: u64,
        result: Box<Result<youtfast_core::model::Details, String>>,
    },
    Chat {
        generation: u64,
        result: Result<youtfast_core::chat::ChatPage, String>,
    },
    Comments {
        generation: u64,
        key: CommentsKey,
        token: String,
        result: Result<(Vec<youtfast_core::model::CommentRow>, Option<String>), String>,
    },
    Imported {
        result: Box<Result<Import, String>>,
        revision: u64,
    },
    ImportMerged {
        library: Box<Library>,
        counts: (usize, usize, usize),
        revision: u64,
    },
    Rating {
        id: String,
        result: Result<Rating, String>,
    },
    /// A rating the account refused; the app puts `previous` back.
    RateFailed {
        id: String,
        previous: Rating,
        error: String,
    },
    RateSucceeded {
        id: String,
        rating: Rating,
    },
    SaveTargets {
        id: String,
        result: Result<Vec<SaveTarget>, String>,
    },
    /// A playlist change the account refused; the app undoes it.
    SaveFailed {
        id: String,
        playlist: String,
        saved: bool,
        error: String,
    },
    SaveSucceeded {
        id: String,
        playlist: String,
        saved: bool,
    },
    SigningIn,
    /// The account signed in, by its library id.
    SignedIn(u32),
    /// How mpv's yt-dlp reads the signed-in account's browser
    /// (`--cookies-from-browser`), so videos play signed in too.
    PlaybackCookies {
        account: u32,
        browser: String,
    },
    /// A new account's session was checked and stored; the app keeps it.
    AccountAdded(Account),
    /// The local keyring confirmed deletion of this account's session.
    AccountRemoved(u32),
    /// The local keyring did not confirm deletion. The account can be retried.
    AccountRemovalFailed(u32, String),
    SignInFailed(String),
    /// The kept session no longer works, and could not be renewed.
    SessionExpired(String),
    /// The kept session could not be checked; retry the selected account.
    SessionUnavailable {
        id: u32,
        error: String,
    },
    SignedOut,
    /// Something the user should know that belongs to no page.
    Notice(String),
    /// The alerts timer fired; the app sends the check request.
    CheckAlerts,
    ThumbnailCancelled(String),
    Thumbnail {
        url: String,
        result: Result<Arc<[u8]>, youtfast_youtube::thumbs::Failure>,
    },
    DeArrowThumbnail {
        url: String,
        consent: DeArrowConsent,
        result: Result<Arc<[u8]>, youtfast_youtube::thumbs::Failure>,
    },
    Suggestions {
        query: String,
        items: Vec<String>,
    },
    Segments {
        id: String,
        segments: Vec<youtfast_core::model::Segment>,
    },
    DeArrow {
        video_id: String,
        consent: DeArrowConsent,
        branding: Option<youtfast_youtube::dearrow::Branding>,
    },
    /// Detected local browsers and profiles for browser sign-in.
    BrowserProfiles {
        browsers: Vec<&'static str>,
        profiles: Vec<youtfast_storage::account::BrowserProfile>,
    },
    /// The update timer fired; the app triggers a background check if idle.
    CheckUpdates,
    UpdateChecked {
        result: Result<Option<Box<youtfast_desktop::updater::ReleaseInfo>>, String>,
        manual: bool,
    },
    UpdateInstalled {
        release: Box<youtfast_desktop::updater::ReleaseInfo>,
        auto: bool,
        result: Result<youtfast_desktop::updater::InstallOutcome, String>,
    },
    /// The periodic device-sync timer fired; the app starts a sync if idle.
    CheckDeviceSync {
        generation: u64,
    },
    /// An authenticated peer pushed a library snapshot to this device's listener.
    DeviceSyncIncoming {
        generation: u64,
        snapshot: Box<youtfast_storage::sync::SyncSnapshot>,
    },
    /// Result of an outbound sync: one snapshot per device reached, or the
    /// listener's startup failure.
    DeviceSyncCompleted {
        generation: u64,
        result: Result<Vec<youtfast_storage::sync::SyncSnapshot>, String>,
        manual: bool,
    },
    /// Refined local addresses for device sync, with VPN identities confirmed
    /// against Tailscale and NetBird status off the UI thread.
    DeviceSyncAddresses {
        generation: u64,
        addresses: Vec<youtfast_storage::sync::LocalSyncAddress>,
    },
    /// Progress or state transition for a device-local download.
    Download(DownloadEvent),
    /// Availability of `yt-dlp` and `ffmpeg` for downloads.
    DownloadTools(DownloadTools),
    /// A download destination folder chosen by the user.
    DownloadFolderPicked(PathBuf),
}

impl Command {
    pub(super) fn account_write(&self) -> bool {
        matches!(
            self,
            Self::MarkWatched { .. } | Self::Rate { .. } | Self::SetSaved { .. }
        )
    }

    pub(super) fn changes_session(&self) -> bool {
        matches!(
            self,
            Self::AddAccount { .. } | Self::Switch(_) | Self::SignOut | Self::ResetSession
        )
    }

    pub(super) fn ordered(&self) -> bool {
        self.changes_session()
            || matches!(
                self,
                Self::RemoveAccount(_)
                    | Self::Load { .. }
                    | Self::SaveLibrary(_)
                    | Self::SyncLibrarySnapshot(_)
                    | Self::SaveSettings(_)
                    | Self::SaveDownloads(_)
                    // The download manager applies these in arrival order:
                    // a batch keeps its order, settings precede the first
                    // job, and a cancel precedes a re-download.
                    | Self::Download(_)
                    | Self::DownloadControl(_)
                    | Self::DeleteDownload { .. }
                    | Self::AcknowledgeDownloadOutcome(_)
                    | Self::CheckDownloadTools
                    | Self::SetAlertsEvery(_)
                    | Self::SetUpdateSchedule(_)
                    | Self::ConfigureDeviceSync { .. }
            )
    }
}

impl Event {
    pub(super) fn sanitize(mut self) -> Self {
        match &mut self {
            Self::PlayingPlaylist {
                result: Err(error), ..
            } => *error = youtfast_core::privacy::safe_error(error),
            Self::Extras {
                result: Err(error), ..
            } => *error = youtfast_core::privacy::safe_error(error),
            Self::Loaded {
                result: Err(error), ..
            }
            | Self::Comments {
                result: Err(error), ..
            }
            | Self::Chat {
                result: Err(error), ..
            }
            | Self::Rating {
                result: Err(error), ..
            }
            | Self::SaveTargets {
                result: Err(error), ..
            }
            | Self::RateFailed { error, .. }
            | Self::SaveFailed { error, .. }
            | Self::SignInFailed(error)
            | Self::SessionExpired(error)
            | Self::SessionUnavailable { error, .. }
            | Self::UpdateChecked {
                result: Err(error), ..
            }
            | Self::UpdateInstalled {
                result: Err(error), ..
            }
            | Self::DeviceSyncCompleted {
                result: Err(error), ..
            } => *error = youtfast_core::privacy::safe_error(error),
            Self::Details { result, .. } => {
                if let Err(error) = result.as_mut() {
                    *error = youtfast_core::privacy::safe_error(error);
                }
            }
            _ => {}
        }
        self
    }

    pub(super) fn current(&self, epoch: u64, current: u64) -> bool {
        epoch == current
            || matches!(
                self,
                Self::YouTubeRequests(_)
                    | Self::Imported { .. }
                    | Self::ImportMerged { .. }
                    | Self::Notice(_)
                    | Self::AccountRemoved(_)
                    | Self::AccountRemovalFailed(..)
                    | Self::CheckAlerts
                    | Self::CheckUpdates
                    | Self::Thumbnail { .. }
                    | Self::ThumbnailCancelled(_)
                    | Self::DeArrowThumbnail { .. }
                    | Self::Suggestions { .. }
                    | Self::Segments { .. }
                    | Self::DeArrow { .. }
                    | Self::UpdateChecked { .. }
                    | Self::UpdateInstalled { .. }
                    | Self::BrowserProfiles { .. }
                    | Self::CheckDeviceSync { .. }
                    | Self::DeviceSyncIncoming { .. }
                    | Self::DeviceSyncCompleted { .. }
                    | Self::DeviceSyncAddresses { .. }
                    | Self::Download(_)
                    | Self::DownloadTools(_)
                    | Self::DownloadFolderPicked(_)
            )
    }
}
