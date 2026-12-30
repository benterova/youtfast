//! What the backend has to say, taken in once a frame.

use super::{
    AccountState, App, Command, Event, Fetch, Instant, PlaylistAdvance, SyncStatus, images, util,
};

impl App {
    /// Takes in what the backend and mpv have to say.
    pub(crate) fn poll(&mut self) {
        // The themes folder or Omarchy's palette changed on disk.
        if self.custom_themes.needs_reload() {
            self.load_themes();
        }
        if self.custom_themes.poll() {
            self.adopt_themes();
        }
        for event in self.backend.poll() {
            self.handle(event);
        }
        self.state.dismiss_clear_finished_after_navigation();
        self.poll_player();
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::YouTubeRequests(status) => self.state.youtube_requests = status,
            Event::HistoryMarked => {
                self.state.history_needs_refresh = true;
            }
            Event::PlayingPlaylist {
                generation,
                id,
                result,
            } => {
                match self.state.finish_playlist_page(
                    self.playing_generation,
                    generation,
                    &id,
                    result,
                ) {
                    Some(reason) if !self.await_playlist_page(reason) => match reason {
                        PlaylistAdvance::Manual => self.play_next(),
                        PlaylistAdvance::Autoplay if self.state.settings.autoplay => {
                            self.start_autoplay()
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            Event::Extras { generation, result } if generation == self.details_generation => {
                self.state.extras = match result {
                    Ok(extras) => Fetch::Ready(extras),
                    Err(error) => Fetch::Failed(error),
                };
            }
            Event::Extras { .. } => {}
            Event::Loaded {
                slot,
                generation,
                result,
            } => {
                if self.generations.get(&slot) == Some(&generation)
                    && self.state.accepts_loaded_slot(slot)
                {
                    self.fill(slot, result);
                }
            }
            Event::Details { generation, result } => self.on_details(generation, *result),
            Event::Chat { generation, result } => {
                self.state.chat.answer(generation, result, std::time::Instant::now());
            }
            Event::Comments {
                generation,
                key,
                token,
                result,
            } => self.on_comments(generation, key, token, result),
            Event::Imported { result, revision } => self.on_imported(*result, revision),
            Event::ImportMerged {
                library,
                counts,
                revision,
            } => self.on_import_merged(*library, counts, revision),
            Event::Rating { id, result } => self.on_rating(id, result),
            Event::RateFailed {
                id,
                previous,
                error,
            } => self.on_rate_failed(id, previous, error),
            Event::RateSucceeded { id, rating } => self.on_rate_succeeded(id, rating),
            Event::SaveTargets { id, result } => self.on_save_targets(id, result),
            Event::SaveFailed {
                id,
                playlist,
                saved,
                error,
            } => self.on_save_failed(id, playlist, saved, error),
            Event::SaveSucceeded {
                id,
                playlist,
                saved,
            } => self.on_save_succeeded(id, playlist, saved),
            Event::SigningIn => self.state.account = AccountState::SigningIn,
            Event::AccountAdded(account) => {
                self.state.library.accounts.push(account);
                self.save_library();
            }
            Event::AccountRemoved(id) => {
                if self.state.account_removed(id) {
                    self.save_library();
                }
            }
            Event::AccountRemovalFailed(id, message) => {
                self.state.account_removal_failed(id, message);
            }
            Event::SignedIn(id) => self.on_signed_in(id),
            Event::SignInFailed(error) => {
                self.on_signed_out();
                self.state.account = AccountState::Failed(error);
            }
            Event::PlaybackCookies { account, browser } => {
                if self.state.account == AccountState::SignedIn(account) {
                    self.set_playback_cookies(Some(browser));
                }
            }
            Event::SessionExpired(error) => {
                self.on_signed_out();
                self.state.account =
                    AccountState::Failed(format!("{error} Sign in again to see your account."));
            }
            Event::SessionUnavailable { id, error } => {
                self.on_session_unavailable(id, error);
            }
            Event::SignedOut => self.on_signed_out(),
            Event::CheckAlerts => self.check_alerts(),
            Event::ThumbnailCancelled(url) => images::cancelled(&url),
            Event::Thumbnail { url, result } => {
                images::completed(self.backend.context(), &url, result);
            }
            Event::DeArrowThumbnail {
                url,
                consent,
                result,
            } => {
                if consent.is_current() && self.state.settings.dearrow_thumbnails {
                    images::completed(self.backend.context(), &url, result);
                }
            }
            Event::Suggestions { query, items } => {
                if query == self.state.query.trim() {
                    self.state.suggestions = items;
                    self.state.suggestion_cursor = None;
                }
            }
            Event::Segments { id, segments } => {
                if self.state.settings.sponsorblock {
                    self.state.cast.receive_segments(&id, &segments);
                }
                if self.state.accept_segments(&id, segments) {
                    self.with_player(|player| player.set_muted(false));
                }
            }
            Event::DeArrow {
                video_id,
                consent,
                branding,
            } => {
                self.complete_dearrow(video_id, branding, consent);
            }
            Event::Notice(notice) => self.state.notice = Some(notice),
            Event::CheckUpdates => {
                let want_updates =
                    self.state.settings.update_notifications || self.state.settings.auto_update;
                if want_updates
                    && !matches!(
                        self.state.update,
                        youtfast_desktop::updater::UpdateState::Checking
                            | youtfast_desktop::updater::UpdateState::Installing(_)
                            | youtfast_desktop::updater::UpdateState::Installed { .. }
                    )
                {
                    self.state.update = youtfast_desktop::updater::UpdateState::Checking;
                    self.backend
                        .send(Command::CheckForUpdates { manual: false });
                }
            }
            Event::UpdateChecked { result, manual } => self.on_update_checked(result, manual),
            Event::UpdateInstalled {
                release,
                auto,
                result,
            } => self.on_update_installed(*release, auto, result),
            Event::CheckDeviceSync { generation } => {
                if self.device_sync_is_current(generation) {
                    if matches!(self.state.sync_status, SyncStatus::Syncing) {
                        // Run once the current round ends instead of dropping it.
                        self.sync_dirty_since = Some(Instant::now());
                    } else {
                        self.sync_devices_now(false);
                    }
                }
            }
            Event::DeviceSyncIncoming {
                generation,
                snapshot,
            } => {
                if self.device_sync_is_current(generation) {
                    self.apply_sync_snapshot(*snapshot);
                    if !matches!(self.state.sync_status, SyncStatus::Syncing) {
                        self.state.sync_status = SyncStatus::Synced(util::now());
                    }
                }
            }
            Event::DeviceSyncCompleted {
                generation,
                result,
                manual,
            } => {
                if self.device_sync_is_current(generation) {
                    self.on_device_sync_completed(result, manual);
                }
            }
            Event::DeviceSyncAddresses {
                generation,
                addresses,
            } => {
                if self.device_sync_is_current(generation) {
                    self.state.sync_addresses = addresses;
                }
            }
            Event::BrowserProfiles { browsers, profiles } => {
                let pick_default = self.state.browsers.is_empty()
                    || !browsers.contains(&self.state.browser.as_str());
                if pick_default && let Some(&first) = browsers.first() {
                    self.state.browser = first.to_owned();
                }
                self.state.browsers = browsers;
                self.state.browser_profiles = profiles;
            }
            Event::Download(event) => self.handle_download_event(event),
            Event::DownloadTools(tools) => self.state.download_tools = Some(tools),
            Event::DownloadFolderPicked(folder) => {
                self.state.settings.downloads.folder = Some(folder);
                self.save_settings();
            }
        }
    }

    fn on_update_checked(
        &mut self,
        result: Result<Option<Box<youtfast_desktop::updater::ReleaseInfo>>, String>,
        manual: bool,
    ) {
        use youtfast_desktop::updater::{UpdateState, should_auto_install};
        match result {
            Ok(Some(release)) => {
                let release = *release;
                if should_auto_install(self.state.settings.auto_update, &release) {
                    self.state.update = UpdateState::Installing(release.clone());
                    self.backend.send(Command::InstallUpdate {
                        release: Box::new(release),
                        auto: true,
                    });
                } else {
                    let already_notified = self.state.settings.last_notified_version.as_deref()
                        == Some(release.version.as_str());
                    if self.state.settings.update_notifications && (!already_notified || manual) {
                        self.state.settings.last_notified_version = Some(release.version.clone());
                        self.save_settings();
                        self.backend.send(Command::NotifyUpdate {
                            version: release.version.clone(),
                            kind: release.kind,
                            auto_installed: false,
                            language: self.state.settings.language,
                        });
                    }
                    self.state.notice = Some(if release.kind.is_major() {
                        "A new major version of YouTFast is available.".to_owned()
                    } else {
                        "A new version of YouTFast is available.".to_owned()
                    });
                    self.state.update = UpdateState::Available(release);
                }
            }
            Ok(None) => {
                self.state.update = UpdateState::UpToDate;
                if manual {
                    self.state.notice = Some("YouTFast is up to date.".to_owned());
                }
            }
            Err(error) => {
                self.state.update = UpdateState::Failed(error.clone());
                if manual {
                    self.state.notice = Some(error);
                }
            }
        }
    }

    fn on_update_installed(
        &mut self,
        release: youtfast_desktop::updater::ReleaseInfo,
        auto: bool,
        result: Result<youtfast_desktop::updater::InstallOutcome, String>,
    ) {
        use youtfast_desktop::updater::{InstallOutcome, UpdateState};
        match result {
            Ok(outcome) => {
                let pending_apply_on_exit = match outcome {
                    InstallOutcome::Applied => false,
                    InstallOutcome::StagedForExit(pending) => {
                        self.pending_update = Some(*pending);
                        true
                    }
                };
                self.state.settings.last_updated_version = Some(release.version.clone());
                self.state.settings.last_updated_changelog = Some(release.changelog.clone());
                self.state.full_changelog_open = true;
                self.save_settings();
                if auto && self.state.settings.update_notifications {
                    self.backend.send(Command::NotifyUpdate {
                        version: release.version.clone(),
                        kind: release.kind,
                        auto_installed: true,
                        language: self.state.settings.language,
                    });
                }
                self.state.notice = Some(if pending_apply_on_exit {
                    "Update ready. Restart YouTFast to finish installing.".to_owned()
                } else {
                    "Update installed. Restart YouTFast to use the new version.".to_owned()
                });
                self.state.update = UpdateState::Installed {
                    version: release.version,
                    kind: release.kind,
                    changelog: release.changelog,
                    auto,
                    pending_apply_on_exit,
                };
            }
            Err(error) => {
                self.state.notice = Some(error.clone());
                self.state.update = UpdateState::Failed(error);
            }
        }
    }
}
