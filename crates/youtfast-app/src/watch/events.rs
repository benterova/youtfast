//! What mpv has to say: loads, failures, the end of a video and yt-dlp's
//! answer.

use super::requests::{playback_was_limited, quick_route_may_lack};
use super::{
    App, CachedStreams, Command, Instant, Mpv, PlaybackRequest, PlaylistAdvance, VideoSurface,
    failure_message, mpv, ytdlp,
};

impl App {
    /// Takes in what mpv has to say.
    pub(crate) fn poll_player(&mut self) {
        self.poll_warm_pool();
        let Some(player) = &mut self.player else {
            return;
        };
        if self.pending_local_playback.is_some()
            && !self.state.audio_only
            && self
                .surface
                .as_ref()
                .is_some_and(VideoSurface::renderer_pending)
        {
            return;
        }
        if let Some(local) = self.pending_local_playback.take() {
            self.state.player_error = player
                .load_direct(&mpv::DirectLoad {
                    primary_url: &local.path.to_string_lossy(),
                    audio_url: None,
                    user_agent: None,
                    sub_files: &local.subtitles,
                    start: local.start,
                    paused: local.paused,
                })
                .err()
                .map(|error| error.to_string());
            self.state.playing_local = self.state.player_error.is_none();
        }
        let now = Instant::now();
        if PlaybackRequest::cancel_if_expired(&mut self.playback_request, player, now) {
            self.direct_fallback = None;
            self.playback_deferred = true;
            self.playback_report.cancel();
            self.state.player_error = Some("The request timed out. Retry.".into());
            if let Some(surface) = &self.surface {
                surface.forget();
            }
        } else if let Some(deadline) = self
            .playback_request
            .as_ref()
            .and_then(|request| request.deadline)
        {
            self.backend
                .context()
                .request_repaint_after(deadline.saturating_duration_since(now));
        }
        let elapsed = now.saturating_duration_since(self.playback_tick);
        self.playback_tick = now;
        let events = player.poll();
        if !self.state.playing_local {
            self.buffer_policy
                .update(player, self.state.settings.playback_buffer, now);
        }
        // yt-dlp's answer is there once a video has loaded.
        let json = events.iter().find_map(|event| match event {
            mpv::Event::Loaded(load) => player.take_ytdl_json(*load),
            _ => None,
        });
        for event in events {
            match event {
                mpv::Event::Started => {
                    self.playback_report.started(
                        self.backend.session_epoch(),
                        self.state.signed_in(),
                        self.state.settings.history_sync,
                    );
                }
                mpv::Event::Loaded(load) => {
                    if let Some(request) = &mut self.playback_request {
                        request.loaded(load);
                    }
                    let _ = self
                        .direct_fallback
                        .take_if(|fallback| fallback.load == load);
                    self.state.player_error = None;
                    self.captions_pending = self.state.settings.captions.is_some();
                    if self.playback_request.as_mut().is_some_and(|request| {
                        request.load == load && std::mem::take(&mut request.enable_captions)
                    }) {
                        if let Some(player) = &mut self.player {
                            player.refresh_subtitles();
                        }
                        self.enable_loaded_captions();
                    }
                    if !self.state.audio_only
                        && let Some(surface) = &self.surface
                    {
                        surface.allow_frames();
                    }
                }
                mpv::Event::Failed(load, failure) => {
                    let Some(mut request) = self
                        .playback_request
                        .take_if(|request| request.load == load)
                    else {
                        if self.state.playing_local
                            && self
                                .player
                                .as_ref()
                                .is_some_and(|player| player.load_id() == load)
                        {
                            self.playback_report.cancel();
                            self.state.player_error = Some(failure_message(failure).into());
                        }
                        continue;
                    };
                    if let Some(fallback) = self
                        .direct_fallback
                        .take_if(|fallback| fallback.load == load)
                    {
                        self.active_streams = None;
                        if !playback_was_limited(failure)
                            && let (Some(player), Some(video)) =
                                (&mut self.player, &self.state.watching)
                        {
                            match fallback.retry(player, &video.url(), &mut request) {
                                Ok(()) => {
                                    self.playback_request = Some(request);
                                    log::info!(
                                        "cached stream failed ({failure:?}); falling back to yt-dlp"
                                    );
                                    continue;
                                }
                                Err(error) => log::warn!("mpv: {error}"),
                            }
                        }
                    }
                    // The quick route has not every video: ask again by all.
                    if quick_route_may_lack(failure)
                        && let Some(player) = &mut self.player
                    {
                        let paused = player.wants_pause();
                        match player.retry_thoroughly() {
                            Ok(true) => {
                                if paused && let Err(error) = player.set_paused(true) {
                                    log::warn!("mpv: {error}");
                                }
                                request.load = player.load_id();
                                self.playback_request = Some(request);
                                log::info!("quick route failed ({failure:?}); trying all");
                                continue;
                            }
                            Ok(false) => {}
                            Err(error) => log::warn!("mpv: {error}"),
                        }
                    }
                    log::warn!("video did not play ({failure:?})");
                    let enable_captions = request.enable_captions;
                    let intent = request.failed(failure);
                    if failure == mpv::Failure::BotCheck
                        && let Some(video) = &self.state.watching
                    {
                        self.bot_checked_videos.insert(video.id.clone());
                    }
                    // Bot checks wait for a later explicit probe. An age
                    // restriction already proved YouTube answered this probe.
                    let retried = matches!(
                        failure,
                        mpv::Failure::AgeRestricted | mpv::Failure::Unavailable
                    ) && self.retry_signed_in_playback(intent, enable_captions);
                    if retried {
                        log::info!("refused signed out ({failure:?}); trying signed in");
                    } else {
                        self.playback_report.cancel();
                        self.state.player_error = Some(failure_message(failure).into());
                        if self.live_lost.is_some() {
                            self.live_lost = crate::player::LiveLost::again(self.live_lost, now);
                            if self.live_lost.is_some() {
                                self.state.player_error =
                                    Some("The connection to the live stream was lost. Trying again…".into());
                            }
                        }
                    }
                }
                mpv::Event::Idle => {
                    if (self.state.watching.is_none() || self.playback_deferred)
                        && let Some(surface) = &self.surface
                    {
                        surface.release_renderer();
                    }
                }
                mpv::Event::Finished if self.state.watching_live() => self.live_stopped(now),
                mpv::Event::Finished => {
                    self.clear_sponsor_mute();
                    if let Some(video) = &self.state.watching {
                        self.state.library.mark_finished(&video.id);
                        self.save_library();
                    }
                    if self
                        .state
                        .cast
                        .allows_local_autoplay(self.local_playback_generation)
                        && (self.state.settings.autoplay || !self.state.queue.is_empty())
                        && !self.await_playlist_page(PlaylistAdvance::Autoplay)
                    {
                        self.start_autoplay();
                    }
                }
            }
        }
        if let Some(player) = &self.player {
            let playing = player.is_playing() && self.state.player_error.is_none();
            if self.playback_report.advance(
                self.backend.session_epoch(),
                self.state.signed_in(),
                self.state.settings.history_sync,
                playing,
                elapsed,
            ) && let Some(video) = &self.state.watching
            {
                self.backend.send(Command::MarkWatched {
                    id: video.id.clone(),
                    session: self.backend.session_epoch(),
                });
            }
        }
        if let Some(json) = json {
            // Kept from before a quality change until there is news.
            let loaded = ytdlp::ytdl_loaded(&json);
            self.state.resolutions = loaded.resolutions;
            let signed_in = self.player.as_ref().is_some_and(Mpv::is_signed_in);
            let same_video = loaded
                .video
                .as_ref()
                .zip(self.state.watching.as_ref())
                .is_some_and(|(details, watching)| details.id == watching.id);
            if let (Some(details), Some(watching)) = (loaded.video, self.state.watching.as_mut())
                && details.id == watching.id
            {
                watching.complete_from(&details);
                // Whether it is live now: a list may still call a finished
                // stream live.
                watching.live = details.live;
                let watching = watching.clone();
                self.state.video_tabs.update(&watching);
                self.state.library.update_video(&watching);
                self.recheck_topic_search_history();
                self.save_library();
                self.sync_started_video_speed();
            }
            if same_video && !signed_in && !self.state.watching_live() {
                self.active_streams = loaded.streams.map(|streams| CachedStreams {
                    streams,
                    quality: self.state.settings.quality,
                    audio_only: self.state.audio_only,
                });
            }
        }
    }
}
