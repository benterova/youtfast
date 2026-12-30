//! Starting the application, and saving what it keeps.

use anyhow::Context as _;
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

use super::{
    AccountState, Action, App, Backend, Command, Dirs, Downloads, HashMap, HashSet, Instant,
    Library, Mpv, NativeDisplay, Quality, Settings, State, VideoSurface, View, Views, WarmPool,
    device_sync, history_sync, images, instance, loading, mpv, now_playing, player, theme, themes,
    util, watch,
};

/// Where the chosen quality was kept in eframe's storage before the
/// settings file; read once to bring it over.
const QUALITY_KEY: &str = "quality";

/// How many watch pages' details are kept: some 15 to 30 KB each.
pub(crate) const DETAILS_KEPT: usize = 50;
/// How many videos' ratings are kept (see [`RATING_FRESH`]).
pub(crate) const RATINGS_KEPT: usize = 200;

impl App {
    /// `open` is the command line's link or search, if any.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        open: Option<String>,
        guard: std::sync::Arc<instance::Guard>,
        fonts: theme::SystemFonts,
        views: Views,
    ) -> anyhow::Result<Self> {
        let ctx = &cc.egui_ctx;
        guard.set_context(ctx);
        let fonts = (!fonts.install(ctx)).then_some(fonts);
        egui_extras::install_image_loaders(ctx);
        images::install_static_loader(ctx);
        images::install_animation_loader(ctx);
        youtfast_appearance::icon_loader::install(ctx);
        youtfast_appearance::coverage::install_colour_emoji(ctx);
        let dirs = Dirs::new().context("could not make the data folders")?;
        images::init(dirs.cache.join("thumbnails"));
        let backend = Backend::start(ctx.clone(), dirs.clone(), mpv::memory_pressure)
            .context("could not start the backend")?;

        let mut settings =
            Settings::load(&dirs.settings()).context("could not safely load the settings")?;
        mpv::set_smooth(settings.smooth);
        // The tablet has little memory: the smaller buffer until somebody chooses.
        if !dirs.settings().exists() {
            settings.playback_buffer = youtfast_storage::settings::PlaybackBuffer::Compact;
        }
        settings.device_sync = settings.device_sync.clone().sanitized();
        settings.recommendations = settings.recommendations.clone().sanitized();
        // The quality eframe's storage kept before the settings file
        // existed moves over once.
        if !dirs.settings().exists()
            && let Some(quality) = cc
                .storage
                .and_then(|storage| eframe::get_value::<Quality>(storage, QUALITY_KEY))
        {
            settings.quality = quality;
        }
        let mut custom_themes = theme::Catalog::default();
        theme::enable_desktop_themes(&mut custom_themes);
        let theme_ctx = ctx.clone();
        let theme_waker = fastframe_theme::Waker::new(move || theme_ctx.request_repaint());
        custom_themes.start(
            dirs.config.join("themes"),
            themes::selected_theme(&settings),
            &theme_waker,
        );
        let palette = settings.palette();
        let applied_style = settings.interface_style;
        theme::apply_style(ctx, &palette, applied_style);
        let mut state = State {
            library: Library::load(&dirs.library()).context("could not safely load the library")?,
            downloads: Downloads::load(&dirs.downloads())
                .context("could not safely load the downloads")?,
            themes_dir: dirs.config.join("themes").display().to_string(),
            palette,
            applied_interface_style: applied_style,
            sync_port_draft: settings.device_sync.port.to_string(),
            settings,
            tablet: crate::Tablet::on(),
            browser: "chromium".to_owned(),
            browser_profiles: Vec::new(),
            browsers: Vec::new(),
            ..State::default()
        };
        state.refresh_sync_addresses();
        let gl_proc_address = cc.get_proc_address.clone();
        let native_display = native_display(cc);
        // One player at a time: each more costs memory and one of the few sessions of the video chip.
        let warm_slots = if state.tablet.on {
            0
        } else {
            watch::MAX_WARM_SLOTS
        };
        let mut app = Self {
            state,
            backend,
            dirs,
            player: None,
            warm_pool: WarmPool::new(warm_slots),
            playback_browser: None,
            started_at: Instant::now(),
            gl_proc_address,
            native_display,
            surface: None,
            generation: 0,
            cast_worker: None,
            local_playback_generation: 0,
            generations: HashMap::new(),
            topic_search: loading::ForYouTopicSearch::default(),
            for_you_refresh: loading::ForYouRefresh::default(),
            details_generation: 0,
            playing_generation: 0,
            playback_request: None,
            active_streams: None,
            direct_fallback: None,
            pending_local_playback: None,
            playback_deferred: false,
            resume_at: None,
            live_jump: None,
            live_reopened: None,
            live_lost: None,
            cast_volume: 50.0,
            bot_checked_videos: HashSet::new(),
            playback_report: history_sync::PlaybackReport::default(),
            playback_tick: Instant::now(),
            buffer_policy: Default::default(),
            details_cache: util::Recent::new(DETAILS_KEPT),
            ratings: util::Recent::new(RATINGS_KEPT),
            more_comments_token: None,
            library_revision: std::cell::Cell::new(0),
            open_channel: None,
            shelf_asked: false,
            back: Vec::new(),
            forward: Vec::new(),
            custom_themes,
            theme_waker,
            theme_transition: fastframe_theme::Transition::default(),
            cursor_key: (View::default(), 0),
            volume_changed: None,
            suggested: String::new(),
            query_changed: None,
            search_since: None,
            captions_pending: false,
            speed_manual: false,
            applied_speed_live: false,
            speed_channel_applied: false,
            remote: guard.commands(),
            media: now_playing::MediaControls::start(ctx),
            session: {
                let ctx = ctx.clone();
                youtfast_desktop::session::Session::start(move || ctx.request_repaint())
            },
            hidden_since: None,
            stuck: Default::default(),
            pace: Default::default(),
            notice_since: None,
            catching_up: None,
            stats_at: None,
            fonts,
            _instance: guard,
            pending_update: None,
            relaunch_after_exit: false,
            update_dispatched: false,
            sync_dirty_since: None,
            device_sync_generation: 0,
            views,
        };
        let open = open.filter(|text| !text.trim().is_empty());
        // Start session restoration or the initial Home load before libmpv
        // and secondary background services so network/cache work overlaps
        // with player initialization.
        if let Some(active) = app.state.library.active_account
            && let Some(account) = app.state.library.account(active).cloned()
        {
            app.state.account = AccountState::SigningIn;
            app.backend.send(Command::Switch(account));
        }
        if open.is_none() {
            app.load(View::Home, false);
        }
        app.init_player(ctx);
        if app.state.settings.device_sync.enabled {
            app.backend.send(Command::SyncLibrarySnapshot(Box::new(
                app.state.library.clone(),
            )));
        }
        app.configure_device_sync();
        if app.state.settings.device_sync.enabled {
            app.sync_devices_now(false);
        }
        app.set_alerts_timer();
        app.refresh_theme_list();
        if let (Some(version), Some(changelog)) = (
            &app.state.settings.last_updated_version,
            &app.state.settings.last_updated_changelog,
        ) && !changelog.is_empty()
            && youtfast_desktop::updater::Version::parse(version)
                >= youtfast_desktop::updater::Version::parse(
                    youtfast_desktop::updater::CURRENT_VERSION,
                )
        {
            app.state.full_changelog_open = true;
        }
        let schedule_updates = youtfast_desktop::updater::ENABLED
            && (app.state.settings.update_notifications || app.state.settings.auto_update);
        app.backend
            .send(Command::SetUpdateSchedule(schedule_updates));
        if schedule_updates {
            app.state.update = youtfast_desktop::updater::UpdateState::Checking;
            app.backend.send(Command::CheckForUpdates { manual: false });
        }
        app.startup_downloads();
        if let Some(open) = open {
            app.state.query = open.clone();
            app.apply(ctx, Action::Search(open));
        }
        Ok(app)
    }

    fn init_player(&mut self, ctx: &egui::Context) {
        match Mpv::new(
            ctx,
            self.state.settings.quality.limit(),
            self.state.settings.volume,
            player::caption_languages(&self.state.settings),
        ) {
            Ok(player) => {
                watch::apply_playback_buffer(&player, self.state.settings.playback_buffer);
                let surface = self.gl_proc_address.clone().map(|get_proc_address| {
                    VideoSurface::new(
                        player.handle(),
                        get_proc_address,
                        self.native_display,
                        ctx.clone(),
                    )
                });
                if surface.is_none() {
                    self.state.player_error =
                        Some("This window has no OpenGL context for video".into());
                }
                self.player = Some(player);
                self.surface = surface;
            }
            Err(error) => {
                log::error!("could not start mpv: {error}");
                self.state.player_error = Some(format!("Could not start mpv ({error})"));
            }
        }
    }

    pub(crate) fn save_library(&mut self) {
        self.library_revision.set(self.library_revision.get() + 1);
        self.backend
            .send(Command::SaveLibrary(Box::new(self.state.library.clone())));
        if self.state.settings.device_sync.enabled {
            self.sync_dirty_since = Some(Instant::now());
            self.backend
                .context()
                .request_repaint_after(device_sync::SYNC_DEBOUNCE);
        }
    }

    pub(crate) fn save_settings(&self) {
        self.backend
            .send(Command::SaveSettings(Box::new(self.state.settings.clone())));
    }
}

/// The display mpv needs to share hardware-decoded frames with OpenGL.
fn native_display(cc: &eframe::CreationContext<'_>) -> NativeDisplay {
    match cc.display_handle().map(|handle| handle.as_raw()) {
        Ok(RawDisplayHandle::Wayland(handle)) => NativeDisplay::Wayland(handle.display.as_ptr()),
        Ok(RawDisplayHandle::Xlib(handle)) => {
            handle.display.map_or(NativeDisplay::None, |display| {
                NativeDisplay::X11(display.as_ptr())
            })
        }
        _ => NativeDisplay::None,
    }
}
