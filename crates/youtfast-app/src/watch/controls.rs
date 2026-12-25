//! Playback settings and places: the position left, audio only, quality,
//! fullscreen and the way back to the watch page.

use super::{App, Mpv, Quality, View, mpv};

impl App {
    /// Remembers where the video being watched was left; a live stream has
    /// no such place.
    pub(crate) fn remember_position(&mut self) {
        let status = self
            .state
            .cast
            .status(self.state.watching.as_ref())
            .or_else(|| self.player.as_ref().map(Mpv::status));
        if let (Some(video), Some(status)) = (&self.state.watching, status)
            && !status.idle
            && !video.live
        {
            self.state
                .library
                .set_position(&video.id, status.position, status.duration);
            self.save_library();
        }
    }

    pub(crate) fn toggle_audio_only(&mut self) {
        self.set_audio_only(!self.state.audio_only);
    }

    /// Toggles streaming and decoding only audio, reloading the video being
    /// watched where it was so the change takes effect immediately.
    pub(crate) fn set_audio_only(&mut self, audio_only: bool) {
        if audio_only == self.state.audio_only {
            return;
        }
        log::info!("audio only set to {audio_only}");
        self.state.audio_only = audio_only;
        let locale = self.state.settings.language;
        let osd = if audio_only {
            youtfast_i18n::gettext(locale, "Audio only")
        } else {
            youtfast_i18n::gettext(locale, "Video mode")
        };
        self.show_osd(osd.into_owned());
        let Some(player) = &mut self.player else {
            return;
        };
        if let Err(error) = player.set_audio_only(audio_only) {
            log::warn!("mpv: {error}");
            return;
        }
        if !self.state.playing_local {
            self.reload_playback(false);
        }
        if !audio_only {
            self.resume_loaded_picture();
        }
    }

    // Local vid switches (and a refused network reload) have no new Loaded event.
    pub(crate) fn resume_loaded_picture(&self) {
        if self.state.player_error.is_none()
            && self.player.as_ref().is_some_and(Mpv::has_loaded_file)
            && let Some(surface) = &self.surface
        {
            surface.allow_frames();
        }
    }

    /// Allows 60 frames a second or not, for the open video too.
    pub(crate) fn set_smooth(&mut self, on: bool) {
        self.state.settings.smooth = on;
        self.save_settings();
        mpv::set_smooth(on);
        let limit = self.state.settings.quality.limit();
        self.evict_all_warm_slots();
        for (_, slot) in self.warm_pool.slots_mut() {
            if let Err(error) = slot.player.set_max_resolution(limit) {
                log::warn!("mpv: {error}");
            }
        }
        if let Some(player) = &mut self.player
            && let Err(error) = player.set_max_resolution(limit)
        {
            log::warn!("mpv: {error}");
        }
        if !self.state.playing_local && !self.state.audio_only {
            self.reload_playback(false);
        }
    }

    /// Bounds the streams from now on, and reloads the video being watched
    /// where it was, so the new quality shows at once.
    pub(crate) fn set_quality(&mut self, quality: Quality) {
        let changed_quality = quality != self.state.settings.quality;
        let was_audio_only = self.state.audio_only;
        if !changed_quality && !was_audio_only {
            return;
        }
        if was_audio_only {
            self.state.audio_only = false;
        }
        if changed_quality {
            log::info!("quality set to {quality:?}");
            self.state.settings.quality = quality;
            self.save_settings();
            self.evict_all_warm_slots();
            for (_, slot) in self.warm_pool.slots_mut() {
                if let Err(error) = slot.player.set_max_resolution(quality.limit()) {
                    log::warn!("mpv: {error}");
                }
            }
        }
        let Some(player) = &mut self.player else {
            return;
        };
        if was_audio_only && let Err(error) = player.set_audio_only(false) {
            log::warn!("mpv: {error}");
        }
        if let Err(error) = player.set_max_resolution(quality.limit()) {
            log::warn!("mpv: {error}");
            return;
        }
        if !self.state.playing_local {
            self.reload_playback(false);
        }
        if was_audio_only {
            self.resume_loaded_picture();
        }
    }

    /// Back to the watch page of the video playing, from the mini player
    /// or the desktop's media controls.
    pub(crate) fn return_to_watch(&mut self) {
        if self.state.watching.is_some() && self.state.view != View::Watch {
            self.push_location();
            self.state.view = View::Watch;
            self.state.selection.clear();
        }
        self.state.mini_closed = false;
        self.state.watch_scroll_to_video = true;
    }

    /// A video playing must be drawn: the mini player or pop-out PiP does
    /// it, and once closed the watch page does.
    pub(crate) fn show_playing(&mut self) {
        if !self.state.pip_open && self.state.mini_closed {
            self.return_to_watch();
        }
    }

    /// Leaving the watch page hands the video to the mini player, which
    /// keeps drawing it (an undrawn render-API video output stalls), and
    /// remembers where it was left.
    pub(crate) fn leave_video(&mut self, ctx: &egui::Context) {
        self.set_fullscreen(ctx, false);
        self.state.player_menu = crate::PlayerMenu::Closed;
        if self.state.view == View::Watch {
            self.remember_position();
            if self.state.mini_closed && !self.state.pip_open {
                self.with_player(|player| player.set_paused(true));
            }
        }
    }

    pub(crate) fn set_fullscreen(&mut self, ctx: &egui::Context, fullscreen: bool) {
        if fullscreen {
            // Fullscreen draws only in the root viewport. Reclaim the video
            // surface before the next frame, without changing playback.
            self.close_pip(ctx, false);
        }
        if self.state.fullscreen != fullscreen {
            self.state.fullscreen = fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(fullscreen));
        }
    }

    pub(crate) fn with_player(&self, command: impl FnOnce(&Mpv) -> Result<(), mpv::Error>) {
        if let Some(player) = &self.player
            && let Err(error) = command(player)
        {
            log::warn!("mpv: {error}");
        }
    }

    /// Re-evaluates the starting speed once `details` or `ytdl_loaded` reveals
    /// a video's `channel_id` or `live` status.
    pub(super) fn sync_started_video_speed(&mut self) {
        let Some(video) = &self.state.watching else {
            return;
        };
        if video.live {
            self.applied_speed_live = true;
            if let Some(player) = &self.player
                && crate::player::at_live_edge(true, player.status())
                && (player.status().speed - 1.0).abs() >= 0.01
            {
                self.with_player(|player| player.set_speed(1.0));
            }
            return;
        }
        if !self.speed_manual
            && (self.applied_speed_live
                || (!self.speed_channel_applied && video.channel_id.is_some()))
        {
            self.applied_speed_live = false;
            self.speed_channel_applied = video.channel_id.is_some();
            let speed = self.state.target_speed_for(video);
            self.with_player(|player| player.set_speed(speed));
        }
    }
}
