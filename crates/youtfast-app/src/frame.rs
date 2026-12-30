//! One frame: what eframe runs before and while drawing, and at exit.

use super::{
    Action, App, Mpv, SlotKind, VOLUME_SAVE_AFTER, WarmPool, glow, images, instance, navigation,
    now_playing, player, theme,
};

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.state.palette.window.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.state.tablet.on {
            crate::touch::announce(ctx, input);
            crate::touch::let_go(ctx, input);
            crate::touch::axis::steer(ctx, input);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.fonts.as_ref().is_some_and(|fonts| fonts.poll(ctx)) {
            self.fonts = None;
        }
        self.state.interface_font_missing = theme::face_missing();
        // Listed once by the font thread, after the faces themselves.
        if self.state.font_families.is_empty() {
            let families = theme::installed_families();
            if !families.is_empty() {
                self.state.font_families = families.to_vec();
            }
        }
        // A pending EOF may schedule autoplay; closing PiP must cancel it
        // before the playback tick can start another video.
        self.poll();
        self.tick_for_you_refresh(ctx);
        for action in self.state.pip_bridge.take_actions() {
            self.apply(ctx, action);
        }
        if self.state.pip_open && self.sync_pip_bridge(ctx) {
            ctx.request_repaint_of(player::pip_viewport_id());
        }
        self.poll_cast(ctx);
        images::sweep(ctx, self.backend.memory_pressure());
        for (url, manual) in images::drain_expired() {
            self.refresh_comment_image(url, manual);
        }
        self.drain_thumbnails();
        self.drain_dearrow();
        // What later launches sent to the running copy.
        let remote: Vec<instance::Remote> = std::mem::take(
            &mut *self
                .remote
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for remote in remote {
            match remote {
                instance::Remote::Show => focus(ctx),
                instance::Remote::Open(text) => {
                    focus(ctx);
                    self.apply(ctx, Action::Search(text));
                }
                instance::Remote::ReloadThemes => self.load_themes(),
            }
        }
        // What the desktop's media controls asked for, and what they show.
        for effect in self.media.commands(&self.state) {
            match effect {
                now_playing::Effect::Action(action) => self.apply(ctx, *action),
                now_playing::Effect::Raise => focus(ctx),
                now_playing::Effect::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        let status = self
            .state
            .cast
            .status(self.state.watching.as_ref())
            .or_else(|| self.player.as_ref().map(Mpv::status));
        self.media.update(&self.state, status);
        // The keyboard cursor restarts at the top of a changed list.
        let key = (self.state.view, navigation::cursor_key(&self.state));
        if key != self.cursor_key {
            self.state.reset_cursor();
            self.state.selection.clear();
            self.cursor_key = key;
        } else if self
            .state
            .selection
            .view
            .is_some_and(|view| view != self.state.view)
        {
            self.state.selection.clear();
        }
        self.playback_tick(ctx);
        self.tablet_tick(ctx);
        self.chat_tick(ctx);
        self.prefetch_playlist();
        self.suggest_tick(ctx);
        self.search_tick(ctx);
        self.device_sync_tick();
        // The volume, once it has stayed still for a moment.
        if self
            .volume_changed
            .is_some_and(|changed| changed.elapsed() >= VOLUME_SAVE_AFTER)
        {
            self.volume_changed = None;
            self.save_settings();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.update_theme(ui.ctx());
        if self.pending_local_playback.is_some()
            && !self.state.audio_only
            && let Some(surface) = &self.surface
        {
            surface.prepare_renderer(ui);
        }
        if self.state.pip_open {
            self.sync_pip_bridge(ui.ctx());
        }
        let mut actions = Vec::new();
        self.state.can_go_back = !self.back.is_empty();
        self.state.can_go_forward = !self.forward.is_empty();
        self.state.tablet.under = self.view_under_watch();
        // The views change the state, which holds the TV's status.
        let on_tv = self
            .state
            .cast
            .status(self.state.watching.as_ref())
            .cloned();
        let status = on_tv
            .as_ref()
            .or_else(|| self.player.as_ref().map(Mpv::status));
        (self.views)(
            ui,
            &mut self.state,
            status,
            self.surface.as_ref(),
            &mut actions,
        );
        if let Some(surface) = &self.surface {
            if self.state.audio_only || self.state.player_error.is_some() {
                surface.discard_picture(ui);
            } else if self.state.watching.is_none() {
                surface.release_if_idle(ui);
            }
        }
        for (kind, slot) in self.warm_pool.slots_mut() {
            match kind {
                SlotKind::Idle => slot.release_if_idle(ui),
                SlotKind::Warm(_) => slot.release_target(ui),
            }
        }
        self.theme_transition.paint(ui.ctx());
        let ctx = ui.ctx().clone();
        for action in actions {
            self.apply(&ctx, action);
        }
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        // What the TV plays goes on; its position is written below.
        self.cast_worker.take();
        // The position of the video playing, written here and now: the
        // backend may not get to a queued save before the process ends.
        let status = self
            .state
            .cast
            .status(self.state.watching.as_ref())
            .or_else(|| self.player.as_ref().map(Mpv::status));
        if let (Some(video), Some(status)) = (&self.state.watching, status)
            && !video.live
        {
            self.state
                .library
                .set_position(&video.id, status.position, status.duration);
        }
        // A volume changed in the last second is not saved yet.
        self.backend
            .save_final(&self.state.library, &self.state.settings, &self.dirs);
        self.backend
            .save_downloads_final(&self.state.downloads, &self.dirs);
        // The renderer goes first, with the GL context current, and mpv
        // after it, as libmpv requires.
        if let (Some(surface), Some(gl)) = (self.surface.take(), gl) {
            surface.destroy(gl);
        }
        self.player = None;
        let warm_pool = std::mem::replace(&mut self.warm_pool, WarmPool::new(0));
        for slot in warm_pool.into_slots() {
            slot.destroy(gl);
        }
        if !self.update_dispatched {
            self.update_dispatched = true;
            if let Some(pending) = self.pending_update.take() {
                pending.spawn_on_exit(self.relaunch_after_exit);
            } else if self.relaunch_after_exit {
                youtfast_desktop::updater::spawn_relaunch_after_exit();
            }
        }
    }
}

/// Brings the window up, as a second launch or a desktop click asks.
pub(crate) fn focus(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}
