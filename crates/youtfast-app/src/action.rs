//! What the views ask the application to do.

use youtfast_core::download::{DownloadQuality, DownloadSpeedLimit};
use youtfast_core::model::{
    Channel, ChannelTab, FeedFilter, Quality, Rating, SettingsGroup, Source, SponsorBehavior,
    SponsorCategory, Video, View,
};

/// What a view asks the app to do. Views push these while drawing; the app
/// applies them after the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Open or close the command palette (`Ctrl+K` / `Cmd+K`).
    ToggleCommandPalette,
    /// Close the command palette.
    CloseCommandPalette,
    /// Jump to a section on the Settings page.
    SetSettingsGroup(SettingsGroup),
    Cast(youtfast_cast::Action),
    SetSearchOptions(youtfast_youtube::innertube::SearchOptions),
    SetChannelOrder(youtfast_youtube::innertube::ChannelOrder),
    SetHistoryQuery(String),
    SetWatchLaterQuery(String),
    SetLikedQuery(String),
    SetPlaylistsQuery(String),
    CreatePlaylist(String),
    CreatePlaylistWithVideo {
        name: String,
        video: Video,
    },
    RenamePlaylist {
        id: String,
        name: String,
    },
    DeletePlaylist(String),
    TogglePlaylistVideo {
        playlist: String,
        video: Video,
    },
    RemovePlaylistVideo {
        playlist: String,
        video_id: String,
    },
    MovePlaylistVideo {
        playlist: String,
        from: usize,
        to: usize,
    },
    RemoveHistory(String),
    PlayPlaylist,
    /// A search, or a YouTube link to open.
    Search(String),
    Open(Video),
    OpenVideoTab(Video),
    SelectVideoTab(String),
    CloseVideoTab(String),
    ReopenVideoTab,
    MoveVideoTab {
        id: String,
        target: String,
    },
    /// The "+" button: go Home and open the next video in a new tab.
    NewVideoTab,
    /// Goes back to where the current page was opened from.
    Back,
    Forward,
    /// Leaves the watch page for the page it was opened from, even after
    /// videos opened over one another there (Esc).
    LeaveWatch,
    Navigate(View),
    OpenChannel(Channel),
    OpenPlaylist {
        id: String,
        name: String,
    },
    /// Loads the page on screen again.
    Refresh,
    SetSource(Source),
    SetHistoryFilter(youtfast_logic::history::HistoryFilter),
    SetSubscriptionsQuery(String),
    SetSubscriptionsSort(youtfast_core::model::SubscriptionSort),
    TogglePause,
    /// The desktop's media controls ask for play or pause directly.
    SetPaused(bool),
    /// Seconds from the start; `exact` once the seek bar is released.
    SeekTo {
        seconds: f64,
        exact: bool,
    },
    SeekBy(f64),
    /// 0 to 100.
    SetVolume(f64),
    ToggleFullscreen,
    ExitFullscreen,
    /// The watch page between its usual layout and theater mode.
    ToggleTheater,
    /// Show or hide the live chat, now and next time.
    ToggleChat,
    RetryChat,
    /// All messages of the live chat, or those YouTube thinks best.
    SetChatAll(bool),
    ToggleMiniPlayer,
    SetScrollMiniplayer(bool),
    /// Up to 60 frames a second, or up to 30.
    SetSmooth(bool),
    /// The sidebar's buttons: their order and which are shown.
    SetSidebar(Vec<youtfast_storage::settings::SidebarEntry>),
    SetPlaybackBuffer(youtfast_storage::settings::PlaybackBuffer),
    SetHistorySync(youtfast_storage::settings::HistorySync),
    SeekChapter(bool),
    RetryPlayback,
    ToggleLoop,
    MoveQueue {
        from: usize,
        to: usize,
    },
    SetCaptionScale(f64),
    SetCaptionBackground(bool),
    LoadExtras,
    ToggleTranscript,
    ToggleAudioOnly,
    SetQuality(Quality),
    SetTheme(youtfast_storage::settings::ThemeChoice),
    /// Change the visual style, surfaces, and transition language.
    SetInterfaceStyle(youtfast_appearance::theme::InterfaceStyle),
    SetLanguage(youtfast_i18n::Locale),
    /// Draw the interface with this face, now.
    SetInterfaceFont(youtfast_appearance::theme::InterfaceFont),
    /// Open a prefilled GitHub issue about the system font, in the browser.
    ReportInterfaceFont,
    /// Subscribes on this device, or unsubscribes.
    ToggleSubscription(Channel),
    /// Adds to this device's Watch later, or removes.
    ToggleWatchLater(Video),
    ClearHistory,
    ImportTakeout,
    ExportLibrary,
    ExportOpml,
    ImportBackup,
    /// "sign in with cookies.txt" for the account being added.
    AddAccountFile,
    /// `sign in with <browser>` for the account being added, with the
    /// browser and profile typed under Advanced.
    AddAccountBrowser,
    /// A detected browser profile's `Sign in`, by its index in
    /// `State::browser_profiles`.
    AddAccountProfile(usize),
    /// The form's Advanced part opened or closed.
    ToggleAccountAdvanced,
    /// The account name/profile fields of the add form (view-owned).
    SetAccountName(String),
    SetAccountProfile(String),
    /// `[ switch ]` on an account row.
    SwitchAccount(u32),
    /// `[ rename ]` editing the name, then Enter saves.
    RenameAccount {
        id: u32,
        name: String,
    },
    /// Update the inline name without saving it yet.
    SetRenameDraft {
        id: u32,
        name: String,
    },
    /// `[ remove ]` after the inline confirm.
    RemoveAccount(u32),
    /// Open an account row's inline rename field / remove confirm.
    MarkRenaming {
        id: u32,
        name: String,
    },
    MarkRemoving(u32),
    /// Dismiss the remove confirm.
    CancelRemoving,
    /// Open the notifications popup and mark its current alerts as visited.
    VisitNotifications,
    /// `[ check now ]` on the Notifications page.
    CheckAlertsNow,
    /// `[ mark all seen ]` on the Notifications page.
    MarkAlertsSeen,
    /// The notifications settings pane's toggles.
    SetAlerts(bool),
    SetDesktopNotifications(bool),
    SetAlertsEvery(u32),
    /// `[ sign out ]`: the session stays kept for switching back.
    SignOut,
    SetBrowser(String),
    DismissNotice,
    /// The next page of comments.
    LoadMoreComments,
    /// Shows a comment's replies, loading them the first time; a second
    /// time hides them.
    ToggleReplies(String),
    /// The description's `[ more ]`/`[ less ]`.
    ToggleDescription,
    /// A long comment's `[ read more ]`/`[ show less ]`, by its id.
    ToggleCommentText(String),
    /// Rate the video being watched on the account.
    Rate(Rating),
    /// The save menu opened: ask for the account's playlists.
    LoadSaveTargets,
    /// Add the video being watched to an account playlist, or take it out.
    SetSaved {
        playlist: String,
        saved: bool,
    },
    /// The share menu's `Start at` box.
    SetShareAtTime(bool),
    /// The sidebar between open and its collapsed rail.
    ToggleSidebar,
    /// Home's chips.
    SetFeedFilter(FeedFilter),
    SetRecommendations(youtfast_storage::settings::Recommendations),
    /// The watch page's `[ share ]`: the link to the clipboard.
    CopyLink(String),
    CopyLinkAtCurrentTime,
    ShowShortcuts,
    /// A link in a description or comment: opens in the browser. Only
    /// http/https are honoured.
    OpenUrl(String),
    /// Switch the channel page's tab.
    SetChannelTab(ChannelTab),
    /// The channel page's search field's text (a view-owned field).
    SetChannelQuery(String),
    /// The next page of the current channel tab's list.
    LoadMore,
    PrefetchMore,
    /// 0.25 to 2.
    SetSpeed(f64),
    /// Temporary 2× hold and its restore; never persisted.
    SetTemporarySpeed(f64),
    /// Remember or forget the current playback speed for the current channel.
    SetRememberChannelSpeed(bool),
    /// Remove all remembered per-channel playback speeds.
    ClearChannelSpeeds,
    ToggleMute,
    /// One frame ahead (`true`) or back, paused.
    FrameStep(bool),
    /// A part of the video from its start (0 to 1): the number keys.
    SeekFraction(f64),
    /// Shows the captions track (mpv's id) and keeps its language for the
    /// next videos; `None` turns captions off.
    SetSubtitle(Option<i64>),
    /// `c`: captions on in the language kept (or the first offered), or off.
    ToggleCaptions,
    /// A live stream back to its live edge.
    GoLive,
    /// The queue's next video, else Up next's, else the first related.
    PlayNext,
    /// The video before the one playing in Up next (a Short's ↑).
    PlayPrevious,
    /// Stops the countdown to the next video.
    CancelAutoplay,
    SetAutoplay(bool),
    /// Adds a video to the queue: at its end, or first (`next`).
    Enqueue {
        video: Video,
        next: bool,
    },
    /// Takes a video out of the queue, by its id.
    Dequeue(String),
    ClearQueue,
    SetSponsorBlock(bool),
    SetSponsorCategory(SponsorCategory, SponsorBehavior),
    SetDeArrowTitles(bool),
    SetDeArrowThumbnails(bool),
    /// Jumps over the SponsorBlock segment being played.
    SkipSegment,
    /// The mini player's video, back on its watch page.
    ReturnToWatch,
    /// The mini player's close: pauses and hides it, and ends what it shows on
    /// a TV.
    CloseMiniPlayer,
    /// The button of the notice that the closed mini player's video ended on
    /// the TV ([`crate::cast::Ended`]).
    CastEnded,
    /// Open or return from the pop-out picture-in-picture OS window.
    TogglePip,
    /// Close the pop-out picture-in-picture window and pause playback.
    ClosePip,
    /// Close the pop-out picture-in-picture window and return to the app.
    ReturnFromPip,
    /// Check GitHub Releases for a newer version of YouTFast.
    CheckForUpdates,
    /// Download, verify and install the available update.
    InstallUpdate,
    /// Close YouTFast, finish any staged update, and launch the new version.
    RestartToUpdate,
    /// Copy a terminal update command to the clipboard.
    CopyUpdateCommand(String),
    /// Toggle desktop notifications when a new version is available.
    SetUpdateNotifications(bool),
    /// Toggle automatic installation of minor and patch updates.
    SetAutoUpdate(bool),
    /// Show or hide the full bundled changelog in the About section.
    ToggleFullChangelog,
    /// Hides a video from Home, Subscriptions, and local recommendations.
    HideVideo(String),
    /// Clears all hidden videos from this device's library.
    ClearHiddenVideos,
    /// Blocks a channel from Home, Subscriptions, and local recommendations.
    BlockChannel(Channel),
    /// Unblocks a previously blocked channel by id.
    UnblockChannel(String),
    /// Toggles hiding watched videos on Home and Subscriptions.
    SetHideWatched(bool),
    /// Enables or disables direct peer-to-peer device library sync.
    SetDeviceSyncEnabled(bool),
    /// Updates the peer device's Tailscale, NetBird, or local network address.
    SetDeviceSyncPeer(String),
    /// Updates the shared pairing key for device sync.
    SetDeviceSyncKey(String),
    /// Generates a fresh random pairing key for device sync.
    GenerateDeviceSyncKey,
    /// Copies the device sync pairing key to the clipboard.
    CopySyncKey,
    /// Copies a detected local sync address (`ip:port`) to the clipboard.
    CopySyncAddress(String),
    /// Sets the local TCP port used by the device sync listener.
    SetDeviceSyncPort(u16),
    /// Sets the automatic device sync interval in minutes.
    SetDeviceSyncEvery(u32),
    /// Immediately triggers a manual peer library sync.
    SyncDevicesNow,
    /// Enters or exits multi-select mode in the current video listing.
    ToggleSelectionMode,
    /// Leaves multi-select mode and clears selected videos.
    ExitSelectionMode,
    /// Clears selected videos while staying in selection mode.
    ClearSelection,
    /// Toggles one video in the current listing, or selects a range when `range` is true.
    SelectVideo {
        id: String,
        index: usize,
        range: bool,
    },
    /// Selects every loaded video row in the current listing (`Ctrl+A` / `Cmd+A`).
    SelectAllVideos,
    /// Adds all selected videos to the playback queue in selection order.
    EnqueueSelected,
    /// Adds all selected videos to this device's Watch later.
    AddSelectedToWatchLater,
    /// Opens the Download all confirmation for all currently selected videos.
    DownloadSelected,
    /// Queue a single video for signed-out local downloading.
    Download {
        video: Video,
        quality: Option<DownloadQuality>,
    },
    /// Open the confirmation dialog to queue multiple videos for download.
    DownloadAll {
        videos: Vec<Video>,
        quality: Option<DownloadQuality>,
    },
    /// Confirm and enqueue the pending "Download all" batch.
    ConfirmDownloadAll,
    /// Dismiss the pending "Download all" confirmation dialog.
    CancelDownloadAll,
    /// Pause an active or queued download, keeping partial files for resume.
    PauseDownload(String),
    /// Resume a paused download.
    ResumeDownload(String),
    /// Cancel a download and remove its partial files.
    CancelDownload(String),
    /// Re-queue a failed download.
    RetryDownload(String),
    /// Remove a record from the Downloads list and optionally delete its media file.
    RemoveDownload {
        id: String,
        delete_file: bool,
    },
    /// Move a queued download to position `to` in the pending queue.
    MoveDownload {
        id: String,
        to: usize,
    },
    /// Pause all active and queued downloads.
    PauseAllDownloads,
    /// Resume all paused downloads.
    ResumeAllDownloads,
    /// Clear all finished records from the Downloads list without deleting files.
    ClearFinishedDownloads,
    ConfirmClearFinishedDownloads,
    CancelClearFinishedDownloads,
    /// Open and play a downloaded video.
    PlayDownload(String),
    /// Reveal a downloaded file in the system file manager.
    ShowDownloadInFolder(String),
    /// Open the configured download folder in the system file manager.
    OpenDownloadsFolder,
    /// Manually probe the YouTube request circuit for waiting downloads.
    RetryDownloadsNow,
    /// Navigate to the Downloads page and clear the unseen completion indicator.
    VisitDownloads,
    /// Toggle the opt-in Downloads feature (opens the one-time notice first time).
    SetDownloadsEnabled(bool),
    /// Accept the one-time downloads notice and enable downloads.
    AcceptDownloadsNotice,
    /// Dismiss the one-time downloads notice without enabling downloads.
    CancelDownloadsNotice,
    /// Open the native folder picker for the download directory.
    PickDownloadFolder,
    /// Set the default download quality.
    SetDownloadQuality(DownloadQuality),
    /// Set the maximum simultaneous downloads (1–3).
    SetDownloadParallel(u8),
    /// Toggle desktop notifications when a download finishes.
    SetDownloadNotify(bool),
    /// Toggle saving subtitles with downloaded videos (embedded with ffmpeg, else sidecar .vtt).
    SetDownloadSubtitles(bool),
    /// Set the total download bandwidth limit (divided across simultaneous downloads).
    SetDownloadSpeedLimit(DownloadSpeedLimit),
}
