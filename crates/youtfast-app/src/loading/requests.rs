//! Asking the backend for lists: loads, recommendations, pages and imports.

use super::{
    AccountState, App, ChannelTab, Command, DevicePlaylist, Duration, FeedFilter, Fetch,
    ForYouRefresh, ForYouRequest, Import, Instant, Library, Listing, Page, RecommendationCacheMode,
    Request, Slot, Source, Video, View, innertube, util,
};

/// How long a search may show as loading. The backend gives up sooner and says why; this is for an answer that never
/// comes at all.
const SEARCH_LIMIT: Duration = Duration::from_secs(30);

/// After how many seconds the account's history is read again for where videos were left.
const HISTORY_AGE: i64 = 300;

impl App {
    /// Loads what a view shows: always when `force`d (Refresh, a new
    /// sign-in), otherwise only what is not there yet or failed.
    pub(crate) fn load(&mut self, view: View, force: bool) {
        self.load_with_intent(view, force, false);
    }

    /// Ends a search that has been loading too long, so that Retry shows. An answer that comes later still counts.
    pub(crate) fn search_tick(&mut self, ctx: &egui::Context) {
        let Some(more) = self.state.search_waits() else {
            self.search_since = None;
            return;
        };
        let search = (
            self.generations.get(&Slot::Search).copied().unwrap_or(0),
            more,
        );
        let since = match self.search_since {
            Some((known, since)) if known == search => since,
            _ => {
                let now = Instant::now();
                self.search_since = Some((search, now));
                now
            }
        };
        match SEARCH_LIMIT.checked_sub(since.elapsed()) {
            Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
            _ => {
                log::warn!("loading Search failed: no answer from the backend");
                self.search_since = None;
                self.state
                    .fill_search(Err("The request timed out. Retry.".into()));
            }
        }
    }

    pub(crate) fn load_explicitly(&mut self, view: View) {
        self.load_with_intent(view, true, true);
    }

    pub(super) fn load_with_intent(&mut self, view: View, force: bool, allow_probe: bool) {
        fn stale<T>(listing: &Listing<T>) -> bool {
            matches!(listing, Listing::Idle | Listing::Failed(_))
        }
        fn stale_fetch<T>(fetch: &Fetch<T>) -> bool {
            matches!(fetch, Fetch::Idle | Fetch::Failed(_))
        }
        // Where videos were left elsewhere: the account's history is needed on every page, and again after a while.
        if view != View::History
            && self.state.signed_in()
            && !matches!(self.state.account_history, Listing::Loading)
            && self
                .state
                .history_requested_at
                .is_none_or(|at| util::now() - at > HISTORY_AGE)
        {
            self.state.history_needs_refresh = false;
            self.state.history_requested_at = Some(util::now());
            self.request_with_intent(false, Slot::History, Request::History);
        }
        let account = self.state.source() == Source::Account;
        let state = &self.state;
        match view {
            View::Results
                if force
                    || match state.search_options.kind {
                        innertube::SearchKind::Videos => stale(&state.results),
                        innertube::SearchKind::Channels => stale(&state.results_channels),
                        innertube::SearchKind::Playlists => stale(&state.results_playlists),
                    } =>
            {
                if let Some(request) = state.search_request() {
                    self.request_with_intent(allow_probe, Slot::Search, request);
                }
            }
            View::Home if force || stale(&state.feed) || stale(&state.for_you) => {
                if self.state.defer_home_load_for_sign_in() {
                    return;
                }
                if (force && self.state.feed_filter == FeedFilter::ForYou)
                    || (!self.for_you_refresh.pending() && stale(&self.state.for_you))
                {
                    self.load_for_you(
                        force,
                        allow_probe && self.state.feed_filter == FeedFilter::ForYou,
                    );
                }
                if self.state.should_defer_home_feed() {
                    return;
                }
                if (!force || self.state.feed_filter == FeedFilter::ForYou)
                    && !stale(&self.state.feed)
                {
                    self.ask_shelf();
                    return;
                }
                self.load_feed(allow_probe && self.state.feed_filter != FeedFilter::ForYou);
            }
            View::Subscriptions => {
                if account && (force || stale(&state.account_subscriptions)) {
                    self.request_with_intent(
                        allow_probe,
                        Slot::Subscriptions,
                        Request::Subscriptions,
                    );
                }
                if force || stale(&self.state.feed) {
                    self.load_feed(allow_probe && !account);
                }
            }
            View::History
                if state.history_source() != Some(Source::Device)
                    && (force || state.history_needs_refresh || stale(&state.account_history)) =>
            {
                self.state.history_needs_refresh = false;
                self.state.history_requested_at = Some(util::now());
                self.request_with_intent(allow_probe, Slot::History, Request::History);
            }
            View::WatchLater if account && (force || stale(&state.account_watch_later)) => {
                self.request_with_intent(allow_probe, Slot::WatchLater, Request::WatchLater);
            }
            View::Liked if force || stale(&state.liked) => {
                self.request_with_intent(allow_probe, Slot::Liked, Request::Liked)
            }
            View::Playlists if self.state.signed_in() && (force || stale(&state.playlists)) => {
                self.request_with_intent(allow_probe, Slot::Playlists, Request::Playlists);
            }
            View::Playlist => {
                if let Some(Page::Playlist { id, .. }) = &state.page {
                    if DevicePlaylist::is_local_id(id) {
                        let id = id.clone();
                        self.sync_local_playlist_page(&id);
                    } else if force || stale(&state.page_videos) {
                        let request = Request::Playlist(id.clone());
                        self.request_with_intent(allow_probe, Slot::Page, request);
                    }
                }
            }
            View::Channel => {
                let Some(Page::Channel(channel)) = &state.page else {
                    return;
                };
                let id = channel.id.clone();
                match &self.state.channel_tab {
                    // The About pane has no rows to refresh.
                    ChannelTab::About => {
                        if force || stale_fetch(&self.state.channel_about) {
                            self.state.channel_about = Fetch::Loading;
                            let request = self.state.channel_about_request(id);
                            self.send_request_with_intent(allow_probe, Slot::Page, request);
                        }
                    }
                    ChannelTab::Playlists => {
                        if force || stale(&self.state.page_playlists) {
                            self.state.page_playlists = Listing::Loading;
                            self.send_request_with_intent(
                                allow_probe,
                                Slot::Page,
                                Request::ChannelTab {
                                    id,
                                    tab: ChannelTab::Playlists,
                                    order: self.state.channel_order,
                                },
                            );
                        }
                    }
                    tab if force || stale(&self.state.page_videos) => {
                        self.request_with_intent(
                            allow_probe,
                            Slot::Page,
                            Request::ChannelTab {
                                id,
                                tab: tab.clone(),
                                order: self.state.channel_order,
                            },
                        );
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        // Back on Home with the feed already here, its shelf is due.
        self.ask_shelf();
    }

    /// Populates `View::Playlist` directly from a device-local playlist without network requests.
    pub(crate) fn sync_local_playlist_page(&mut self, id: &str) {
        if let Some(playlist) = self.state.library.playlist(id).cloned() {
            let thumbnail = playlist.videos.first().map(Video::thumbnail);
            let count = playlist.videos.len() as u64;
            self.state.page = Some(Page::Playlist {
                id: playlist.id,
                name: playlist.name.clone(),
            });
            self.state.playlist_details = Some(innertube::PlaylistDetails {
                name: playlist.name,
                thumbnail,
                channel: Some(
                    youtfast_i18n::gettext(self.state.settings.language, "On this device")
                        .into_owned(),
                ),
                description: String::new(),
                videos: Some(count),
            });
            self.state.page_more = None;
            self.state.page_more_state = Fetch::Idle;
            self.state.page_videos = Listing::Ready(playlist.videos);
        } else {
            self.state.page = None;
            self.state.playlist_details = None;
            self.state.page_videos = Listing::Idle;
            self.state.page_more = None;
            self.state.page_more_state = Fetch::Idle;
            if self.state.view == View::Playlist {
                self.state.view = View::Playlists;
                self.load(View::Playlists, false);
            }
        }
    }

    /// Loads the combined account + RSS feed for Home and Subscriptions activity.
    pub(super) fn load_feed(&mut self, allow_probe: bool) {
        let state = &self.state;
        let signed_in = state.signed_in();
        let channels = state.device_only_subscriptions();
        self.state.feed_shown = 40;
        self.state.feed_more = None;
        self.state.feed_more_state = Fetch::Idle;
        self.state.shorts = Listing::Idle;
        if channels.is_empty() && !signed_in {
            self.state.feed = Listing::Ready(Vec::new());
        } else {
            self.request_with_intent(
                allow_probe,
                Slot::Feed,
                Request::Feed {
                    channels,
                    account: signed_in,
                },
            );
        }
    }

    /// Asks for Home's For you: the account's when signed in, with this
    /// computer's history as the seeds either way, in case it has none.
    pub(super) fn load_for_you(&mut self, force: bool, allow_probe: bool) {
        let refresh = std::mem::take(&mut self.for_you_refresh);
        let cache_mode = if !force && refresh.cache_only == Some(true) {
            RecommendationCacheMode::CacheOnly
        } else if force && allow_probe {
            RecommendationCacheMode::Refresh
        } else {
            RecommendationCacheMode::PreferCache
        };
        self.revoke_topic_search();
        let state = &self.state;
        let preferences = state.settings.recommendations.clone();
        let account = cache_mode != RecommendationCacheMode::CacheOnly
            && state.should_request_account_for_you(force);
        let seeds = youtfast_logic::recommend::seeds_for_library(&state.library);
        if seeds.is_empty() && !account && preferences.topic_queries(false).is_empty() {
            self.generations.remove(&Slot::ForYou);
            self.state.for_you = Listing::Ready(Vec::new());
            self.state.for_you_more = None;
            self.state.for_you_more_state = Fetch::Idle;
            self.state.for_you_source = Some(Source::Device);
            self.state.for_you_partial = false;
            return;
        }
        let taste = youtfast_logic::recommend::taste_for_library(&state.library);
        let topic_search_consent = self.topic_search.grant(!seeds.is_empty());
        self.request_with_intent(
            allow_probe,
            Slot::ForYou,
            Request::ForYou(Box::new(ForYouRequest {
                account,
                cache_mode,
                seeds,
                taste,
                preferences,
                topic_search_consent,
            })),
        );
    }

    pub(crate) fn revoke_topic_search(&mut self) {
        self.topic_search.revoke();
    }

    pub(crate) fn recheck_topic_search_history(&mut self) {
        if self.topic_search.recheck_history(&self.state.library) {
            self.state.invalidate_local_for_you(&mut self.generations);
        }
    }

    pub(crate) fn set_recommendations(
        &mut self,
        ctx: &egui::Context,
        preferences: youtfast_storage::settings::Recommendations,
    ) {
        let preferences = preferences.sanitized();
        if self.state.settings.recommendations == preferences {
            return;
        }
        let source_changed =
            self.state.settings.recommendations.prefer_local != preferences.prefer_local;
        let cache_only = !self.state.for_you_partial
            && (self.for_you_refresh.cache_only.is_some() || self.state.for_you_source.is_some())
            && self.state.recommendation_edit_is_ranking_only(&preferences);
        self.revoke_topic_search();
        self.state.settings.recommendations = preferences;
        if self.state.view == View::Home && self.state.feed_filter == FeedFilter::ForYou {
            self.state.selection.clear();
        }
        self.save_settings();
        // A source switch must discard even a ready account feed. Other edits
        // only affect device candidates, not the account's rows or continuation.
        if source_changed {
            self.state.for_you_source = None;
        }
        self.state.invalidate_local_for_you(&mut self.generations);
        if matches!(self.state.for_you, Listing::Ready(_)) {
            return;
        }
        self.for_you_refresh
            .schedule(ctx.input(|input| input.time), cache_only);
        ctx.request_repaint_after(ForYouRefresh::DELAY);
    }

    pub(crate) fn tick_for_you_refresh(&mut self, ctx: &egui::Context) {
        match self
            .for_you_refresh
            .remaining(ctx.input(|input| input.time))
        {
            Some(Duration::ZERO) => self.load_visible_for_you(),
            Some(delay) => ctx.request_repaint_after(delay),
            None => {}
        }
    }

    pub(crate) fn save_feed_filters(&mut self) {
        self.recheck_topic_search_history();
        self.save_library();
        self.state.invalidate_local_for_you(&mut self.generations);
        self.load_visible_for_you();
    }

    pub(crate) fn load_visible_for_you(&mut self) {
        if !self.for_you_refresh.pending()
            && self.state.account != AccountState::SigningIn
            && self.state.view == View::Home
            && self.state.feed_filter == FeedFilter::ForYou
            && matches!(self.state.for_you, Listing::Idle)
        {
            self.load_for_you(false, false);
        }
    }

    pub(crate) fn load_visible_home_feed(&mut self) {
        if self.state.view == View::Home
            && self.state.feed_filter != FeedFilter::ForYou
            && matches!(self.state.feed, Listing::Idle)
            && self.state.account != AccountState::SigningIn
        {
            self.load_feed(false);
        }
    }

    /// Asks the backend for a list, marking it loading.
    pub(crate) fn request(&mut self, slot: Slot, request: Request) {
        self.request_with_intent(false, slot, request);
    }

    pub(super) fn request_with_intent(&mut self, allow_probe: bool, slot: Slot, request: Request) {
        self.state.begin_listing(slot);
        if matches!(slot, Slot::Feed) {
            self.shelf_asked = false;
        }
        self.send_request_with_intent(allow_probe, slot, request);
    }

    /// `request` without touching the listing: a request whose answer
    /// augments what is already shown (the shelf's shorts).
    pub(crate) fn send_request(&mut self, slot: Slot, request: Request) {
        self.send_request_with_intent(false, slot, request);
    }

    pub(super) fn send_request_with_intent(
        &mut self,
        allow_probe: bool,
        slot: Slot,
        request: Request,
    ) {
        self.generation += 1;
        self.generations.insert(slot, self.generation);
        self.backend.send(Command::Load {
            slot,
            generation: self.generation,
            request,
            allow_probe,
        });
    }

    /// Asks for the next page of what a slot shows.
    pub(super) fn send_continuation(&mut self, slot: Slot, request: Request, allow_probe: bool) {
        // The slot's generation, not the latest anywhere: a request on
        // another slot must not strand this one.
        let generation = self.generations.get(&slot).copied().unwrap_or(0);
        self.backend.send(Command::Load {
            slot,
            generation,
            request,
            allow_probe,
        });
    }

    /// Shows more of Home's feed or of the page's list, asking for the
    /// next page when the rows here run out.
    pub(crate) fn load_more(&mut self, allow_probe: bool) {
        let can_request = allow_probe
            || self.backend.youtube_gate().status().allows(
                youtfast_youtube::backoff::RequestIntent::Background,
                Instant::now(),
            );
        if let Some((slot, request)) = self.state.next_page(can_request) {
            self.send_continuation(slot, request, allow_probe);
        }
    }

    /// Queues a parsed import only if the library has not changed since it was requested.
    pub(crate) fn on_imported(&mut self, result: Result<Import, String>, revision: u64) {
        if let Some(command) =
            self.state
                .prepare_import(result, revision, self.library_revision.get())
        {
            self.backend.send(command);
        }
    }

    pub(crate) fn on_import_merged(
        &mut self,
        library: Library,
        counts: (usize, usize, usize),
        revision: u64,
    ) {
        if !self.state.accept_import(
            library,
            counts,
            revision,
            self.library_revision.get(),
            &mut self.generations,
        ) {
            return;
        }
        self.recheck_topic_search_history();
        self.save_library();
        self.load(self.state.view, false);
    }
}
