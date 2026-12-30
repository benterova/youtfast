//! The player's controls: speed, mute, captions, seeking, the queue,
//! SponsorBlock toggles, the mini player and the playback tick.

use super::{
    AUTOPLAY_AFTER, App, Command, Duration, Instant, Mpv, OSD_FOR, SUGGEST_AFTER, SponsorBehavior,
    SponsorCategory, Video, at_live_edge, base_language, LIVE_DELAY, LIVE_JUMP, live_target, LiveLost, LIVE_REOPENED, caption_languages, focus,
    pause_closed_pip, pick_subtitle, pip_viewport_id, pip_window_size, reorder_queue, speed_label,
    watch,
};

impl App {
    pub(crate) fn move_queue(&mut self, from: usize, to: usize) {
        reorder_queue(&mut self.state.queue, from, to);
        self.state.refresh_autoplay();
    }

    /// Retry the same video without making a second history entry or
    /// replacing its queue/source list.
    pub(crate) fn retry_playback(&mut self) {
        self.load_again(false);
    }

    /// Loads the open video anew: where it is, or where a TV left it.
    pub(crate) fn load_again(&mut self, paused: bool) {
        if self.casting() {
            return;
        }
        self.local_playback_generation += 1;
        let Some(video) = &self.state.watching else {
            return;
        };
        let left_at = self
            .resume_at
            .as_ref()
            .filter(|(id, _)| *id == video.id)
            .map(|(_, position)| *position)
            .or_else(|| self.state.library.resume_position(&video.id))
            .filter(|_| !video.live);
        let local_file = (!video.live)
            .then(|| self.state.local_download_file(&video.id))
            .flatten();
        let Some(player) = &mut self.player else {
            return;
        };
        if let Some(local_path) = local_file {
            if let Some(surface) = &self.surface {
                surface.forget();
            }
            let start = if self.playback_deferred {
                self.playback_deferred = false;
                left_at
            } else {
                Some(player.status().position.max(0.0))
            };
            let id = video.id.clone();
            self.queue_local_playback(&id, local_path, start, paused);
            return;
        }
        self.pending_local_playback = None;
        let request = match self.backend.begin_playback(true) {
            Ok(request) => request,
            Err(message) => {
                self.state.player_error = Some(message.into());
                return;
            }
        };
        if let Some(surface) = &self.surface {
            surface.forget();
        }
        let signed_in =
            watch::take_bot_check_retry(&mut self.bot_checked_videos, &video.id, &request, player);
        let result = if self.playback_deferred {
            self.playback_deferred = false;
            player.load_with_browser_session(&video.url(), left_at, signed_in)
        } else if signed_in {
            let place = super::place(video.live, player.status());
            player.load_with_browser_session(&video.url(), place, true)
        } else {
            let place = super::place(video.live, player.status());
            player.reload(&video.url(), place, paused)
        };
        // Nothing sounds before the file opened, which takes longer than this.
        if paused && let Err(error) = player.set_paused(true) {
            log::warn!("mpv: {error}");
        }
        self.state.player_error = result.err().map(|error| error.to_string());
        self.playback_request = self.state.player_error.is_none().then(|| {
            watch::PlaybackRequest::new(
                player.load_id(),
                request,
                Instant::now(),
                self.backend.context(),
            )
        });
    }

    pub(crate) fn toggle_loop(&mut self) {
        self.state.playback_loop = !self.state.playback_loop;
        let looping = self.state.playback_loop
            || self
                .state
                .watching
                .as_ref()
                .is_some_and(|v| self.state.loops_short(v));
        self.with_player(|player| player.set_looping(looping));
    }

    pub(crate) fn set_caption_scale(&mut self, scale: f64) {
        self.state.settings.caption_scale = scale.clamp(0.5, 2.0);
        self.apply_caption_style();
    }

    pub(crate) fn set_caption_background(&mut self, background: bool) {
        self.state.settings.caption_background = background;
        self.apply_caption_style();
    }

    pub(super) fn apply_caption_style(&mut self) {
        let scale = self.state.settings.caption_scale;
        let background = self.state.settings.caption_background;
        self.with_player(|player| player.set_caption_style(scale, background));
        self.save_settings();
    }

    pub(crate) fn show_osd(&mut self, text: String) {
        self.state.osd = Some((text, Instant::now() + OSD_FOR));
    }

    pub(crate) fn set_speed(&mut self, speed: f64) {
        let live_edge = match &self.player {
            Some(player) => at_live_edge(self.state.watching_live(), player.status()),
            None => self.state.watching_live(),
        };
        let (applied, save) = self.state.record_speed(speed, live_edge);
        self.speed_manual = true;
        self.with_player(|player| player.set_speed(applied));
        self.show_osd(speed_label(applied));
        if save {
            self.save_settings();
        }
    }

    pub(crate) fn set_temporary_speed(&mut self, speed: f64) {
        let live_edge = self
            .player
            .as_ref()
            .is_some_and(|player| at_live_edge(self.state.watching_live(), player.status()));
        let speed = if live_edge {
            1.0
        } else {
            youtfast_storage::settings::sanitize_speed(speed)
        };
        self.with_player(|player| player.set_speed(speed));
    }

    pub(crate) fn set_remember_channel_speed(&mut self, remember: bool) {
        let current_speed = self
            .player
            .as_ref()
            .map_or(self.state.settings.playback_speed, |player| {
                player.status().speed
            });
        if self
            .state
            .set_remember_channel_speed(remember, current_speed)
        {
            self.save_settings();
        }
    }

    pub(crate) fn toggle_mute(&mut self) {
        let Some(status) = self.player.as_ref().map(|player| player.status()) else {
            return;
        };
        let unmute = self
            .state
            .prepare_manual_unmute(status.position, status.muted);
        self.with_player(|player| player.set_muted(!unmute));
        self.show_osd(if unmute { "Unmuted" } else { "Muted" }.to_owned());
    }

    pub(crate) fn seek_fraction(&mut self, fraction: f64) {
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        if status.duration > 0.0 && !self.state.watching_live() {
            let seconds = status.duration * fraction.clamp(0.0, 1.0);
            self.apply_seek(seconds);
        }
    }

    pub(super) fn apply_seek(&mut self, seconds: f64) {
        let ctx = self.backend.context().clone();
        let seek = crate::Action::SeekTo {
            seconds,
            exact: true,
        };
        if self.cast_steers(&ctx, &seek) {
            return;
        }
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.status().seekable)
        {
            self.with_player(|player| player.seek_to(seconds, true));
            self.media.seeked(seconds);
        }
    }

    /// Shows a captions track and keeps its language for the next videos.
    pub(crate) fn set_subtitle(&mut self, id: Option<i64>) {
        self.with_player(|player| player.set_subtitle(id));
        let lang = id.and_then(|id| {
            self.player.as_ref().and_then(|player| {
                player
                    .status()
                    .subtitles
                    .iter()
                    .find(|subtitle| subtitle.id == id)
                    .map(|subtitle| base_language(&subtitle.lang))
            })
        });
        self.show_osd(match &lang {
            Some(_) => "Captions on".to_owned(),
            None => "Captions off".to_owned(),
        });
        if lang.is_some() || self.state.settings.captions.is_some() {
            self.state.settings.captions = lang;
            self.save_settings();
            let languages = caption_languages(&self.state.settings);
            if let Some(player) = &mut self.player
                && let Err(error) = player.set_caption_languages(languages)
            {
                log::warn!("mpv: {error}");
            }
        }
    }

    /// `c` and the captions button: off when shown, else the kept language
    /// (or the first track offered).
    pub(crate) fn toggle_captions(&mut self) {
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        if status.direct_stream && !self.state.playing_local {
            self.reload_playback(true);
        } else if status.subtitles.iter().any(|subtitle| subtitle.selected) {
            self.set_subtitle(None);
        } else {
            self.enable_loaded_captions();
        }
    }

    /// Select an offered track, including after an explicit yt-dlp reload.
    pub(crate) fn enable_loaded_captions(&mut self) {
        self.captions_pending = false;
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        let subtitles = &status.subtitles;
        let kept = self
            .state
            .settings
            .captions
            .as_deref()
            .and_then(|lang| pick_subtitle(subtitles, lang));
        let desktop = caption_languages(&self.state.settings)
            .iter()
            .find_map(|lang| pick_subtitle(subtitles, lang));
        let any = subtitles.first().map(|subtitle| subtitle.id);
        match kept.or(desktop).or(any) {
            Some(id) => self.set_subtitle(Some(id)),
            None => self.show_osd("No captions".to_owned()),
        }
    }

    /// A live stream, back to its edge. What the player has loaded may be old: it stops loading while it is paused.
    pub(crate) fn go_live(&mut self) {
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        if self.casting() {
            return;
        }
        if status.idle || !status.seekable || self.live_lost.is_some() {
            // It did not open, stopped, or cannot be rewound: only opening it leads to the newest part.
            if !status.buffering {
                self.open_live_edge();
            }
            return;
        }
        let behind = status.behind_live().is_some();
        let target = (status.live_end() - LIVE_DELAY).max(0.0);
        self.state.tablet.fast = None;
        self.state.seek_preview = None;
        if (status.speed - 1.0).abs() >= 0.01 {
            self.with_player(|player| player.set_speed(1.0));
        }
        // Only what is loaded can be reached in this stream, and that is old.
        if behind && status.kept_from.is_some() && target > status.duration.max(status.cached_until) {
            self.open_live_edge();
            self.show_osd("Live".to_owned());
            return;
        }
        if behind {
            self.with_player(|player| player.seek_to(target, false));
            self.live_jump = Some(Instant::now());
        }
        self.with_player(|player| player.set_paused(false));
        self.show_osd("Live".to_owned());
    }

    /// Opens a live stream anew at its edge.
    fn open_live_edge(&mut self) {
        // One that did not get there this way is asked for from the start.
        let quickly = self.live_reopened.is_none_or(|at| at.elapsed() > LIVE_REOPENED);
        self.live_reopened = Some(Instant::now());
        self.live_jump = None;
        if quickly && self.reopen_live() {
            self.live_jump = self.live_reopened;
            return;
        }
        if let Some(player) = &mut self.player {
            player.forget_live_place();
        }
        self.load_again(false);
    }

    fn reopen_live(&mut self) -> bool {
        let Some(player) = &mut self.player else {
            return false;
        };
        let Ok(request) = self.backend.begin_playback(true) else {
            return false;
        };
        if !player.open_live_again().unwrap_or_else(|error| {
            log::warn!("mpv: {error}");
            false
        }) {
            return false;
        }
        self.state.player_error = None;
        self.direct_fallback = Some(watch::DirectFallback::at_live_edge(player.load_id()));
        self.playback_request = Some(watch::PlaybackRequest::new(
            player.load_id(),
            request,
            Instant::now(),
            self.backend.context(),
        ));
        true
    }

    /// A live stream came to its end by itself. Opened anew and at its end once more, it is over.
    pub(crate) fn live_stopped(&mut self, now: Instant) {
        let over = self.live_lost.is_none()
            && self
                .live_reopened
                .is_some_and(|at| now.duration_since(at) < LIVE_REOPENED);
        if over {
            if let Some(video) = &mut self.state.watching {
                video.live = false;
            }
            self.show_osd("The live stream has ended".to_owned());
        } else if self.live_lost.is_none() {
            self.live_lost = LiveLost::again(None, now);
        }
    }

    /// Opens a live stream anew after the connection was lost, until it plays.
    fn check_live_lost(&mut self, ctx: &egui::Context) {
        let Some(lost) = self.live_lost else { return };
        if !self.state.watching_live() || self.casting() {
            self.live_lost = None;
            return;
        }
        // Each try counts until its answer is there.
        let loading = self
            .player
            .as_ref()
            .is_some_and(|player| !player.has_loaded_file());
        if loading && self.state.player_error.is_none() {
            return;
        }
        let playing = self.player.as_ref().is_some_and(Mpv::is_playing);
        if playing && self.state.player_error.is_none() {
            self.live_lost = None;
            return;
        }
        let left = lost.next.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        self.live_lost = LiveLost::again(self.live_lost, Instant::now());
        self.open_live_edge();
    }

    /// Whether the last jump to the edge arrived. If not, because the parts between are gone or the connection was, the
    /// stream is opened anew.
    fn check_live_jump(&mut self, ctx: &egui::Context) {
        let Some(at) = self.live_jump else { return };
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        let left = LIVE_JUMP.saturating_sub(at.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
        } else if !self.state.watching_live() || status.paused {
            self.live_jump = None;
        } else if status.idle || status.behind_live().is_some() {
            self.open_live_edge();
        } else {
            self.live_jump = None;
        }
    }

    /// A seek in a live stream: at most to its edge, at least to the oldest part that is left.
    pub(crate) fn seek_live(&mut self, seconds: f64, exact: bool) {
        let Some(status) = self.player.as_ref().map(Mpv::status) else {
            return;
        };
        match live_target(status, seconds) {
            Some(target) => {
                self.live_jump = None;
                self.with_player(|player| player.seek_to(target, exact));
            }
            None => self.go_live(),
        }
    }

    pub(crate) fn play_next(&mut self) {
        let next = self.state.next_video().cloned();
        match next {
            Some(video) => self.advance(video, true),
            None => self.show_osd("No video up next".to_owned()),
        }
    }

    pub(crate) fn play_previous(&mut self) {
        let previous = self.state.previous_video().cloned();
        if let Some(video) = previous {
            self.advance(video, true);
        }
    }

    /// The video ended: the next one starts after a countdown, unless
    /// autoplay is off or nothing comes next. A queued video plays even
    /// with autoplay off, as YouTube's queue does.
    pub(crate) fn start_autoplay(&mut self) {
        if !self
            .state
            .cast
            .allows_local_autoplay(self.local_playback_generation)
        {
            return;
        }
        if !self.state.autoplay_allowed() {
            return;
        }
        let next = self.state.next_video().cloned();
        if let Some(video) = next {
            self.state.autoplay = Some((video, Instant::now() + AUTOPLAY_AFTER));
        }
    }

    pub(crate) fn enqueue(&mut self, video: Video, next: bool) {
        self.state.queue.retain(|queued| queued.id != video.id);
        let id = video.id.clone();
        if next {
            self.state.queue.insert(0, video);
            self.state.notice = Some("Playing next".to_owned());
        } else {
            self.state.queue.push(video);
            self.state.notice = Some("Added to queue".to_owned());
        }
        self.cast_enqueued(id, next);
        self.state.refresh_autoplay();
    }

    pub(crate) fn clear_sponsor_mute(&mut self) {
        if self.state.sponsor_muted.take().is_some() {
            self.with_player(|player| player.set_muted(false));
        }
    }

    pub(crate) fn set_sponsorblock(&mut self, on: bool) {
        let (unmute, load) = self.state.set_sponsorblock(on);
        self.save_settings();
        if unmute {
            self.with_player(|player| player.set_muted(false));
        }
        for id in load {
            self.backend.send(Command::LoadSegments(id));
        }
    }

    pub(crate) fn set_sponsor_category(
        &mut self,
        category: SponsorCategory,
        behavior: SponsorBehavior,
    ) {
        let unmute = self.state.set_sponsor_category(category, behavior);
        self.save_settings();
        if unmute {
            self.with_player(|player| player.set_muted(false));
        }
    }

    /// The skip button: past the segment playing.
    pub(crate) fn skip_segment(&mut self) {
        let Some(position) = self.shown_status().map(|status| status.position) else {
            return;
        };
        if let Some((end, unmute)) = self.state.skip_segment_at(position) {
            if unmute {
                self.with_player(|player| player.set_muted(false));
            }
            self.apply_seek(end);
        }
    }

    pub(crate) fn close_mini_player(&mut self) {
        self.remember_position();
        self.with_player(|player| player.set_paused(true));
        self.state.mini_closed = true;
        self.state.playing_waiting = None;
        self.state.autoplay = None;
    }

    pub(crate) fn open_pip(&mut self, ctx: &egui::Context) {
        if self.state.watching.is_none() {
            return;
        }
        let aspect = self
            .player
            .as_ref()
            .map_or(0.0, |player| player.status().video_aspect);
        self.state.pip_size = pip_window_size(aspect);
        self.state.pip_open = true;
        if let Some(player) = &mut self.player
            && let Err(error) = player.set_pip_open(true)
        {
            log::warn!("mpv: {error}");
        }
        self.state.player_menu = crate::PlayerMenu::Closed;
        self.set_fullscreen(ctx, false);
        let pip_id = pip_viewport_id();
        if let Some(surface) = &self.surface {
            surface.set_viewport(Some(pip_id));
        }
        self.sync_pip_bridge(ctx);
        ctx.send_viewport_cmd_to(pip_id, egui::ViewportCommand::Visible(true));
        ctx.request_repaint_of(pip_id);
    }

    pub(crate) fn close_pip(&mut self, ctx: &egui::Context, pause: bool) {
        if !self.state.pip_open {
            return;
        }
        self.state.pip_open = false;
        if let Some(player) = &mut self.player
            && let Err(error) = player.set_pip_open(false)
        {
            log::warn!("mpv: {error}");
        }
        if let Some(surface) = &self.surface {
            surface.set_viewport(None);
        }
        let pip_id = pip_viewport_id();
        ctx.send_viewport_cmd_to(pip_id, egui::ViewportCommand::Visible(false));
        ctx.send_viewport_cmd_to(pip_id, egui::ViewportCommand::Close);
        if pause {
            self.remember_position();
            pause_closed_pip(&mut self.state, self.player.as_ref());
        }
        ctx.request_repaint();
    }

    pub(crate) fn return_from_pip(&mut self, ctx: &egui::Context) {
        self.close_pip(ctx, false);
        self.return_to_watch();
        // Raising or restoring root is best effort; Wayland does not support it.
        focus(ctx);
    }

    pub(crate) fn sync_pip_bridge(&self, ctx: &egui::Context) -> bool {
        let demo_synthetic = cfg!(feature = "demo")
            && ctx.data(|d| {
                d.get_temp::<bool>(egui::Id::new("synthetic-images"))
                    .unwrap_or(false)
            });
        self.state
            .pip_bridge
            .sync(&self.state, self.shown_status(), demo_synthetic)
    }

    /// Each frame: the countdown to the next video, SponsorBlock's skips,
    /// the kept captions language, and the note over the video fading.
    pub(crate) fn playback_tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some((_, at)) = &self.state.osd {
            if *at <= now {
                self.state.osd = None;
            } else {
                ctx.request_repaint_after(*at - now);
            }
        }
        if let Some((_, at)) = &self.state.autoplay {
            if *at <= now {
                // A source may have changed while the countdown was visible.
                self.state.refresh_autoplay();
                if let Some((video, _)) = self.state.autoplay.take() {
                    self.advance(video, false);
                }
            } else {
                // The countdown's seconds tick down on screen.
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        // Only what the checks below read: this runs every frame, and the
        // status carries strings and the captions' list.
        let Some((paused, seekable, muted, position, speed, live_edge)) =
            self.player.as_ref().map(|player| {
                let status = player.status();
                (
                    status.paused,
                    status.seekable,
                    status.muted,
                    status.position,
                    status.speed,
                    at_live_edge(self.state.watching_live(), status),
                )
            })
        else {
            return;
        };
        let live = self.state.watching_live();
        if let Some(player) = &mut self.player {
            player.set_live(live);
        }
        self.check_live_jump(ctx);
        self.check_live_lost(ctx);
        if live_edge && (speed - 1.0).abs() >= 0.01 {
            self.with_player(|player| player.set_speed(1.0));
        }
        if self.captions_pending
            && let Some(subtitles) = self
                .player
                .as_ref()
                .map(|player| player.status().subtitles.clone())
                .filter(|subtitles| !subtitles.is_empty())
        {
            self.captions_pending = false;
            if let Some(id) = self
                .state
                .settings
                .captions
                .as_deref()
                .and_then(|lang| pick_subtitle(&subtitles, lang))
            {
                self.with_player(|player| player.set_subtitle(Some(id)));
            }
        }
        let tick = self
            .state
            .tick_sponsorblock(paused, seekable, muted, position);
        if let Some(mute) = tick.set_muted {
            self.with_player(|player| player.set_muted(mute));
        }
        if let Some(end) = tick.seek_to {
            self.apply_seek(end);
        }
        if let Some(osd) = tick.osd {
            self.show_osd(osd.to_owned());
        }
    }

    /// Asks for suggestions once the search text has stayed the same a
    /// moment; an empty field or one already searched has none.
    pub(crate) fn suggest_tick(&mut self, ctx: &egui::Context) {
        let query = self.state.query.trim();
        if query.is_empty()
            || youtfast_core::links::video_id_from_link(query).is_some()
            || youtfast_core::links::channel_from_link(query).is_some()
        {
            self.state.suggestions.clear();
            self.query_changed = None;
            if self.suggested != query {
                self.suggested.clear();
                self.suggested.push_str(query);
            }
            return;
        }
        if query == self.suggested {
            return;
        }
        match &self.query_changed {
            Some((text, at)) if text == query => {
                let waited = at.elapsed();
                if waited >= SUGGEST_AFTER {
                    let owned = query.to_owned();
                    self.query_changed = None;
                    self.suggested.clone_from(&owned);
                    self.backend.send(Command::Suggest(owned));
                } else {
                    ctx.request_repaint_after(SUGGEST_AFTER - waited);
                }
            }
            _ => {
                self.query_changed = Some((query.to_owned(), Instant::now()));
                ctx.request_repaint_after(SUGGEST_AFTER);
            }
        }
    }
}
