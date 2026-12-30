//! The actions the views push, applied after the frame.

use std::ops::ControlFlow;

use super::{
    Action, App, Command, DownloadControl, Listing, Page, PlaylistAdvance, View,
    apply_sidebar_action, util,
};

mod browse;
mod library;
mod media;
mod preferences;

impl App {
    /// Applies one action, then drops a pending "clear finished" prompt
    /// once the Downloads page is left.
    pub(crate) fn apply(&mut self, ctx: &egui::Context, action: Action) {
        if self.dispatch(ctx, action).is_continue() {
            self.state.dismiss_clear_finished_after_navigation();
        }
    }

    /// `Break` skips that epilogue: a search that opens a link or does
    /// nothing, and a Home load held for signing in.
    fn dispatch(&mut self, ctx: &egui::Context, action: Action) -> ControlFlow<()> {
        if self.cast_steers(ctx, &action) {
            return ControlFlow::Continue(());
        }
        match action {
            Action::ToggleCommandPalette => self.toggle_command_palette(),
            Action::CloseCommandPalette => self.close_command_palette(),
            Action::SetSettingsGroup(group) => {
                self.state.settings_group = Some(group);
            }
            Action::Cast(action) => self.cast_action(ctx, action),
            Action::Search(text) => return self.submit_search(ctx, &text),
            Action::Open(video) => {
                self.state.selection.clear();
                self.open(video);
            }
            Action::OpenVideoTab(video) => self.state.video_tabs.add(video),
            Action::SelectVideoTab(id) => self.activate_video_tab(id),
            Action::NewVideoTab => {
                // Leaving the watch page keeps the video playing in the mini player.
                self.apply(ctx, Action::Navigate(View::Home));
                self.state.video_tabs.request_new_tab();
            }
            Action::MoveVideoTab { id, target } => self.state.video_tabs.move_to(&id, &target),
            Action::ReopenVideoTab => {
                if let Some(id) = self.state.video_tabs.reopen() {
                    self.apply(ctx, Action::SelectVideoTab(id));
                }
            }
            Action::CloseVideoTab(id) => {
                if self.state.view != View::Watch && self.state.video_tabs.video(&id).is_some() {
                    self.state.notice = Some("Tab closed".into());
                }
                self.close_video_tab(ctx, &id);
            }
            Action::LoadExtras => self.load_extras(),
            Action::ToggleTranscript => self.toggle_transcript(),
            Action::SeekChapter(forward) => self.seek_chapter(ctx, forward),
            Action::RetryPlayback => self.retry_playback(),
            Action::ToggleLoop => self.toggle_loop(),
            Action::MoveQueue { from, to } => self.move_queue(from, to),
            Action::SetCaptionScale(scale) => self.set_caption_scale(scale),
            Action::SetCaptionBackground(on) => self.set_caption_background(on),
            Action::ToggleMiniPlayer => self.toggle_mini_player(ctx),
            Action::SetSmooth(on) => self.set_smooth(on),
            Action::SetScrollMiniplayer(on) => {
                self.state.settings.scroll_miniplayer = on;
                self.save_settings();
            }
            Action::SetSidebar(entries) => {
                self.state.settings.sidebar = youtfast_storage::settings::sanitize_sidebar(entries);
                self.save_settings();
            }
            Action::SetPlaybackBuffer(buffer) => self.set_playback_buffer(buffer),
            Action::Back => self.travel(ctx, false),
            Action::Forward => self.travel(ctx, true),
            Action::LeaveWatch => self.leave_watch(ctx),
            Action::Navigate(view) => self.navigate(ctx, view),
            Action::OpenChannel(channel) => {
                self.open_page(ctx, View::Channel, Page::Channel(channel))
            }
            Action::OpenPlaylist { id, name } => {
                self.open_page(ctx, View::Playlist, Page::Playlist { id, name });
            }
            Action::Refresh => self.refresh_view(),
            Action::SetSearchOptions(options) => {
                self.state.search_options = options;
                self.state.selection.clear();
                self.load_explicitly(View::Results);
            }
            Action::SetChannelOrder(order) => {
                self.state.channel_order = order;
                self.state.selection.clear();
                self.load(View::Channel, true);
            }
            Action::SetHistoryQuery(query) => {
                self.state.history_query = query;
                self.state.reset_cursor();
                self.state.selection.clear();
            }
            Action::SetWatchLaterQuery(query) => {
                self.state.watch_later_query = query;
                self.state.reset_cursor();
                self.state.selection.clear();
            }
            Action::SetLikedQuery(query) => {
                self.state.liked_query = query;
                self.state.reset_cursor();
                self.state.selection.clear();
            }
            Action::SetPlaylistsQuery(query) => {
                self.state.playlists_query = query;
                self.state.reset_cursor();
            }
            Action::CreatePlaylist(name) => self.create_playlist(name),
            Action::CreatePlaylistWithVideo { name, video } => {
                self.create_playlist_with_video(name, video)
            }
            Action::RenamePlaylist { id, name } => self.rename_playlist(id, name),
            Action::DeletePlaylist(id) => self.delete_playlist(id),
            Action::TogglePlaylistVideo { playlist, video } => {
                let saved = !self.state.library.in_playlist(&playlist, &video.id);
                self.set_local_playlist_saved(&playlist, video, saved);
            }
            Action::RemovePlaylistVideo { playlist, video_id } => {
                self.remove_playlist_video(playlist, video_id)
            }
            Action::MovePlaylistVideo { playlist, from, to } => {
                self.move_playlist_video(playlist, from, to)
            }
            Action::SetSubscriptionsQuery(query) => {
                self.state.subscriptions_query = query;
                self.state.reset_cursor();
            }
            Action::SetSubscriptionsSort(sort) => {
                self.state.subscriptions_sort = sort;
                self.state.reset_cursor();
            }
            Action::RemoveHistory(id) => {
                if self.state.library.remove_history(&id) {
                    self.state.selection.clear();
                    self.save_feed_filters();
                }
            }
            Action::PlayPlaylist => {
                if let Some(video) = self.state.page_videos.items().first().cloned() {
                    self.state.selection.clear();
                    self.open(video);
                }
            }
            Action::SetHistorySync(sync) => {
                self.state.settings.history_sync = sync;
                self.state.history_filter = youtfast_logic::history::HistoryFilter::All;
                self.state.reset_cursor();
                self.state.selection.clear();
                self.save_settings();
            }
            Action::SetHistoryFilter(filter) => {
                self.state.history_filter = filter;
                self.state.reset_cursor();
                self.state.selection.clear();
                self.load(View::History, false);
            }
            Action::SetSource(source) => {
                self.state.source = source;
                self.state.selection.clear();
                self.load(self.state.view, false);
            }
            Action::TogglePause => self.toggle_pause(),
            Action::SetPaused(paused) => self.set_paused(paused),
            // A seek before the video has opened would fail in mpv: a
            // shortcut typed as the window appears, or the desktop's media
            // controls while it loads.
            Action::SeekTo { .. } | Action::SeekBy(_)
                if !self
                    .player
                    .as_ref()
                    .is_some_and(|player| player.status().seekable) => {}
            Action::SeekTo { seconds, exact } if self.state.watching_live() => {
                self.seek_live(seconds, exact);
            }
            Action::SeekTo { seconds, exact } => {
                self.with_player(|player| player.seek_to(seconds, exact));
                self.media.seeked(seconds);
            }
            Action::SeekBy(seconds) => self.seek_by(seconds),
            Action::SetVolume(volume) => self.set_volume(ctx, volume),
            Action::ToggleFullscreen => self.set_fullscreen(ctx, !self.state.fullscreen),
            Action::ExitFullscreen => self.set_fullscreen(ctx, false),
            Action::ToggleChat => {
                self.state.settings.live_chat = !self.state.settings.live_chat;
                self.save_settings();
            }
            Action::RetryChat => self.state.chat.retry(),
            Action::SetChatAll(all) => self.state.chat.choose(all),
            Action::ToggleTheater => {
                self.state.settings.theater = !self.state.settings.theater;
                self.save_settings();
            }
            Action::ToggleSidebar => {
                apply_sidebar_action(
                    &mut self.state,
                    Action::ToggleSidebar,
                    ctx.content_rect().width(),
                );
                self.save_settings();
            }
            Action::ToggleAudioOnly => self.toggle_audio_only(),
            Action::SetQuality(quality) => self.set_quality(quality),
            Action::SetTheme(choice) => self.set_theme(choice),
            Action::SetInterfaceStyle(style) => self.set_interface_style(ctx, style),
            Action::SetLanguage(language) => self.set_language(ctx, language),
            Action::SetInterfaceFont(choice) => self.set_interface_font(ctx, choice),
            Action::ReportInterfaceFont => preferences::report_interface_font(ctx),
            Action::ToggleSubscription(channel) => {
                self.state.library.toggle_subscription(channel);
                self.save_library();
                // The feed shows the change on its next visit.
                self.state.feed = Listing::Idle;
            }
            Action::ToggleWatchLater(video) => {
                self.state.library.toggle_watch_later(video);
                if self.state.view == View::WatchLater {
                    self.state.selection.clear();
                }
                self.save_library();
            }
            Action::ClearHistory => {
                self.state.library.clear_history();
                self.state.selection.clear();
                self.save_feed_filters();
            }
            Action::ImportTakeout => self.import_takeout(),
            Action::ExportLibrary => self.export_library(),
            Action::ExportOpml => self.export_opml(),
            Action::ImportBackup => self.import_backup(),
            Action::AddAccountFile => self.add_account_file(),
            Action::AddAccountBrowser => self.add_account_browser(),
            Action::AddAccountProfile(index) => self.add_account_profile(index),
            Action::ToggleAccountAdvanced => {
                self.state.account_advanced = !self.state.account_advanced;
            }
            Action::SetAccountName(name) => self.state.account_name = name,
            Action::SetAccountProfile(profile) => self.state.account_profile = profile,
            Action::SwitchAccount(id) => self.switch_account(id),
            Action::RenameAccount { id, name } => self.rename_account(id, &name),
            Action::SetRenameDraft { id, name } => {
                if let Some((editing, draft)) = &mut self.state.renaming
                    && *editing == id
                {
                    *draft = name;
                }
            }
            Action::MarkRenaming { id, name } => {
                self.state.renaming = Some((id, name));
                ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("rename account")));
            }
            Action::MarkRemoving(id) => self.state.removing = Some(id),
            Action::CancelRemoving => self.state.removing = None,
            Action::RemoveAccount(id) => self.remove_account(id),
            Action::SignOut => self.sign_out(),
            Action::SetBrowser(browser) => self.state.browser = browser,
            Action::DismissNotice => self.state.notice = None,
            Action::LoadMoreComments => self.load_more_comments(),
            Action::ToggleReplies(id) => self.toggle_replies(id),
            Action::ToggleDescription => {
                self.state.description_open = !self.state.description_open;
            }
            Action::ToggleCommentText(id) => {
                if !self.state.comments_open.remove(&id) {
                    self.state.comments_open.insert(id);
                }
            }
            Action::Rate(rating) => self.rate(rating),
            Action::LoadSaveTargets => self.load_save_targets(),
            Action::SetSaved { playlist, saved } => self.set_saved(playlist, saved),
            Action::SetShareAtTime(on) => self.state.share_at_time = on,
            Action::SetRecommendations(preferences) => self.set_recommendations(ctx, preferences),
            Action::SetFeedFilter(filter) => return self.set_feed_filter(filter),
            Action::ShowShortcuts => self.state.keys_open = true,
            Action::CopyLinkAtCurrentTime => self.copy_link_at_current_time(ctx),
            Action::CopyLink(url) => {
                ctx.copy_text(url);
                self.state.notice = Some("Link copied".to_owned());
            }
            Action::OpenUrl(url) => {
                // Web pages, and the share menu's e-mail.
                if url.starts_with("https://")
                    || url.starts_with("http://")
                    || url.starts_with("mailto:")
                {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
            }
            Action::SetChannelTab(tab) => self.set_channel_tab(tab),
            Action::CheckAlertsNow => self.check_alerts_now(),
            Action::MarkAlertsSeen => self.mark_alerts_seen(),
            Action::VisitNotifications => {
                if self.state.visit_alerts_popup(util::now()) {
                    self.save_library();
                }
            }
            Action::SetAlerts(on) => self.set_alerts(on),
            Action::SetDesktopNotifications(on) => {
                self.state.settings.desktop_notifications = on;
                self.save_settings();
            }
            Action::SetAlertsEvery(minutes) => self.set_alerts_every(minutes),
            Action::SetChannelQuery(text) => self.state.channel_query = text,
            Action::LoadMore => self.load_more(true),
            Action::PrefetchMore => self.load_more(false),
            Action::SetSpeed(speed) => self.set_speed(speed),
            Action::SetTemporarySpeed(speed) => self.set_temporary_speed(speed),
            Action::SetRememberChannelSpeed(remember) => self.set_remember_channel_speed(remember),
            Action::ClearChannelSpeeds => {
                if !self.state.settings.channel_speeds.is_empty() {
                    self.state.settings.channel_speeds.clear();
                    self.save_settings();
                }
            }
            Action::ToggleMute => self.toggle_mute(),
            Action::FrameStep(forward) => self.with_player(|player| player.frame_step(forward)),
            Action::SeekFraction(fraction) => self.seek_fraction(fraction),
            Action::SetSubtitle(id) => self.set_subtitle(id),
            Action::ToggleCaptions => self.toggle_captions(),
            Action::GoLive => self.go_live(),
            Action::PlayNext => {
                if !self.await_playlist_page(PlaylistAdvance::Manual) {
                    self.play_next();
                }
            }
            Action::PlayPrevious => self.play_previous(),
            Action::CancelAutoplay => {
                self.state.autoplay = None;
                self.state.playing_waiting = None;
            }
            Action::SetAutoplay(on) => {
                self.state.set_autoplay_choice(on);
                self.save_settings();
            }
            Action::Enqueue { video, next } => self.enqueue(video, next),
            Action::Dequeue(id) => {
                self.state.queue.retain(|video| video.id != id);
                self.state.refresh_autoplay();
            }
            Action::ClearQueue => {
                self.state.queue.clear();
                self.state.refresh_autoplay();
            }
            Action::SetSponsorBlock(on) => self.set_sponsorblock(on),
            Action::SetSponsorCategory(category, behavior) => {
                self.set_sponsor_category(category, behavior)
            }
            Action::SetDeArrowTitles(on) => self.set_dearrow_titles(ctx, on),
            Action::SetDeArrowThumbnails(on) => self.set_dearrow_thumbnails(ctx, on),
            Action::SkipSegment => self.skip_segment(),
            Action::ReturnToWatch => self.return_to_watch(),
            Action::CloseMiniPlayer => self.close_mini_player_and_tv(ctx),
            Action::CastEnded => self.cast_ended(ctx),
            Action::TogglePip => {
                if self.state.pip_open {
                    self.return_from_pip(ctx);
                } else {
                    self.open_pip(ctx);
                }
            }
            Action::ClosePip => self.close_pip(ctx, true),
            Action::ReturnFromPip => self.return_from_pip(ctx),
            Action::CheckForUpdates | Action::InstallUpdate
                if !youtfast_desktop::updater::ENABLED => {}
            Action::CheckForUpdates => self.check_for_updates(),
            Action::InstallUpdate => self.install_update(ctx),
            Action::RestartToUpdate => {
                self.relaunch_after_exit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::CopyUpdateCommand(command) => {
                ctx.copy_text(command);
                self.state.notice = Some("Update command copied".to_owned());
            }
            Action::SetUpdateNotifications(on) => self.set_update_notifications(on),
            Action::SetAutoUpdate(on) => self.set_auto_update(on),
            Action::ToggleFullChangelog => {
                self.state.full_changelog_open = !self.state.full_changelog_open;
            }
            Action::HideVideo(id) => {
                if self.state.library.hide_video(id) {
                    self.state.selection.clear();
                    self.save_feed_filters();
                }
            }
            Action::ClearHiddenVideos => {
                if self.state.library.clear_hidden_videos() {
                    self.state.selection.clear();
                    self.save_feed_filters();
                }
            }
            Action::BlockChannel(channel) => {
                if self.state.library.block_channel(channel) {
                    self.state.selection.clear();
                    self.save_feed_filters();
                }
            }
            Action::UnblockChannel(id) => {
                if self.state.library.unblock_channel(&id) {
                    self.state.selection.clear();
                    self.save_feed_filters();
                }
            }
            Action::SetHideWatched(hide) => {
                if self.state.settings.hide_watched != hide {
                    self.state.settings.hide_watched = hide;
                    self.state.selection.clear();
                    self.save_settings();
                }
            }
            Action::SetDeviceSyncEnabled(enabled) => self.set_device_sync_enabled(enabled),
            Action::SetDeviceSyncPeer(peer) => self.set_device_sync_peer(peer),
            Action::SetDeviceSyncKey(key) => self.set_device_sync_key(key),
            Action::GenerateDeviceSyncKey => self.generate_device_sync_key(),
            Action::CopySyncKey => self.copy_sync_key(ctx),
            Action::CopySyncAddress(addr) => {
                ctx.copy_text(addr);
                self.state.notice = Some("Address copied".to_owned());
            }
            Action::SetDeviceSyncPort(port) => self.set_device_sync_port(port),
            Action::SetDeviceSyncEvery(minutes) => self.set_device_sync_every(minutes),
            Action::SyncDevicesNow => self.sync_devices_now(true),
            Action::ToggleSelectionMode => {
                if self.state.supports_selection_view() {
                    self.state.selection.toggle_mode(self.state.view);
                }
            }
            Action::ExitSelectionMode => self.state.selection.clear(),
            Action::ClearSelection => self.state.selection.clear_items(),
            Action::SelectVideo { id, index, range } => {
                self.state.select_video(&id, index, range);
            }
            Action::SelectAllVideos => self.state.select_all_videos(),
            Action::EnqueueSelected => self.enqueue_selected(),
            Action::AddSelectedToWatchLater => self.add_selected_to_watch_later(),
            Action::DownloadSelected => self.download_selected(),
            Action::Download { video, quality } => self.download_single(video, quality),
            Action::DownloadAll { videos, quality } => self.request_download_all(videos, quality),
            Action::ConfirmDownloadAll => self.confirm_download_all(),
            Action::CancelDownloadAll => self.state.pending_download_all = None,
            Action::PauseDownload(id) => self.pause_download(id),
            Action::ResumeDownload(id) => self.resume_download(id),
            Action::CancelDownload(id) => self.cancel_download(id),
            Action::RetryDownload(id) => self.retry_download(id),
            Action::RemoveDownload { id, delete_file } => self.remove_download(id, delete_file),
            Action::MoveDownload { id, to } => self.move_download(id, to),
            Action::PauseAllDownloads => self.pause_all_downloads(),
            Action::ResumeAllDownloads => self.resume_all_downloads(),
            Action::ClearFinishedDownloads => self.state.request_clear_finished_downloads(),
            Action::ConfirmClearFinishedDownloads => self.clear_finished_downloads(),
            Action::CancelClearFinishedDownloads => self.state.dismiss_clear_finished_downloads(),
            Action::PlayDownload(id) => self.play_download(&id),
            Action::ShowDownloadInFolder(id) => self.show_download_in_folder(&id),
            Action::OpenDownloadsFolder => self.open_downloads_folder(),
            Action::RetryDownloadsNow => self
                .backend
                .send(Command::DownloadControl(DownloadControl::RetryNow)),
            Action::VisitDownloads => self.visit_downloads(ctx),
            Action::SetDownloadsEnabled(enabled) => self.set_downloads_enabled(enabled),
            Action::AcceptDownloadsNotice => self.accept_downloads_notice(),
            Action::CancelDownloadsNotice => self.state.downloads_notice_open = false,
            Action::PickDownloadFolder => self.pick_download_folder(),
            Action::SetDownloadQuality(quality) => self.set_download_quality(quality),
            Action::SetDownloadParallel(count) => self.set_download_parallel(count),
            Action::SetDownloadNotify(notify) => self.set_download_notify(notify),
            Action::SetDownloadSubtitles(save) => self.set_download_subtitles(save),
            Action::SetDownloadSpeedLimit(limit) => self.set_download_speed_limit(limit),
        }
        ControlFlow::Continue(())
    }
}
