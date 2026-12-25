//! Lists: asking the backend for them, and putting their answers in place.

use super::*;

mod fill;
mod requests;

impl State {
    fn search_request(&self) -> Option<Request> {
        (!self.search_query.trim().is_empty()).then(|| Request::Search {
            query: self.search_query.clone(),
            options: self.search_options,
        })
    }

    fn start_search(&mut self) {
        self.results = Listing::Idle;
        self.results_channels = Listing::Idle;
        self.results_playlists = Listing::Idle;
        match self.search_options.kind {
            innertube::SearchKind::Videos => self.results = Listing::Loading,
            innertube::SearchKind::Channels => self.results_channels = Listing::Loading,
            innertube::SearchKind::Playlists => self.results_playlists = Listing::Loading,
        }
        self.results_more = None;
        self.results_more_state = Fetch::Idle;
    }

    /// Whether the page shows a search as on its way: `Some(true)` for more rows of one.
    fn search_waits(&self) -> Option<bool> {
        let first = matches!(self.results, Listing::Loading)
            || matches!(self.results_channels, Listing::Loading)
            || matches!(self.results_playlists, Listing::Loading);
        let more = matches!(self.results_more_state, Fetch::Loading);
        (first || more).then_some(!first)
    }

    fn search_continuation(&self) -> Option<(Slot, Request)> {
        self.results_more
            .clone()
            .filter(|_| !matches!(self.results_more_state, Fetch::Loading))
            .map(|more| {
                (
                    Slot::Search,
                    Request::MoreSearch {
                        more,
                        kind: self.search_options.kind,
                    },
                )
            })
    }

    fn fill_search(&mut self, result: Result<Payload, String>) {
        match result {
            Ok(Payload::Search {
                items,
                channel_meta,
                more,
            }) => {
                self.merge_channel_metas(channel_meta);
                self.results_more = more;
                self.results_more_state = Fetch::Idle;
                match items {
                    PageItems::Videos(items) => self.results = Listing::Ready(items),
                    PageItems::Channels(items) => self.results_channels = Listing::Ready(items),
                    PageItems::Playlists(items) => self.results_playlists = Listing::Ready(items),
                    _ => {}
                }
            }
            Ok(Payload::More {
                items,
                channel_meta,
                more,
            }) => {
                self.merge_channel_metas(channel_meta);
                self.results_more = more;
                self.results_more_state = Fetch::Idle;
                match items {
                    PageItems::Videos(items) => self.results.items_mut().extend(items),
                    PageItems::Channels(items) => self.results_channels.items_mut().extend(items),
                    PageItems::Playlists(items) => self.results_playlists.items_mut().extend(items),
                    _ => {}
                }
            }
            Err(error) if matches!(self.results_more_state, Fetch::Loading) => {
                self.results_more_state = Fetch::Failed(error)
            }
            Err(error) => match self.search_options.kind {
                innertube::SearchKind::Videos => self.results = Listing::Failed(error),
                innertube::SearchKind::Channels => self.results_channels = Listing::Failed(error),
                innertube::SearchKind::Playlists => self.results_playlists = Listing::Failed(error),
            },
            _ => {}
        }
    }

    fn fill_playlist(
        &mut self,
        details: innertube::PlaylistDetails,
        items: Vec<Video>,
        more: Option<innertube::More>,
    ) {
        self.playlist_details = Some(details);
        self.page_more = more;
        self.page_more_state = Fetch::Idle;
        self.page_videos = Listing::Ready(items);
    }

    fn fill_channel_page(
        &mut self,
        header: ChannelHeader,
        items: PageItems,
        more: Option<innertube::More>,
    ) {
        self.fill_channel_header(header);
        self.page_more = more;
        self.page_more_state = Fetch::Idle;
        match items {
            PageItems::Videos(videos) => self.page_videos = Listing::Ready(videos),
            PageItems::Playlists(items) => self.page_playlists = Listing::Ready(items),
            _ => {}
        }
    }

    fn channel_about_request(&self, id: String) -> Request {
        Request::ChannelAbout {
            id,
            needs_header: self.channel_header.is_none(),
        }
    }

    fn fill_channel_about(&mut self, header: Option<ChannelHeader>, about: ChannelAbout) {
        if let Some(header) = header {
            self.fill_channel_header(header);
        }
        if let Some(Page::Channel(channel)) = &self.page {
            let description = about
                .description
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            self.merge_channel_meta(
                channel.id.clone(),
                youtfast_core::model::ChannelMeta {
                    subscribers: about.subscribers,
                    videos: about.videos,
                    description: (!description.is_empty()).then_some(description),
                    ..Default::default()
                },
            );
        }
        self.channel_about = Fetch::Ready(about);
    }

    fn fill_channel_header(&mut self, header: ChannelHeader) {
        // A channel opened from a link only gets its UC… id, real name and
        // avatar once the header arrives, including through About.
        if let Some(Page::Channel(channel)) = &mut self.page {
            channel.id = header.id.clone();
            channel.name = header.name.clone();
            if header.avatar.is_some() {
                channel.avatar = header.avatar.clone();
            }
        }
        self.merge_channel_meta(
            header.id.clone(),
            youtfast_core::model::ChannelMeta {
                handle: header.handle.clone(),
                subscribers: header.subscribers,
                videos: header.videos,
                ..Default::default()
            },
        );
        self.channel_header = Some(header);
    }

    fn import_is_current(&mut self, revision: u64, current: u64) -> bool {
        if revision == current {
            return true;
        }
        self.notice = Some(
            "The library changed while importing. Retry the import to keep your latest changes."
                .into(),
        );
        false
    }

    fn prepare_import(
        &mut self,
        result: Result<Import, String>,
        revision: u64,
        current: u64,
    ) -> Option<Command> {
        if !self.import_is_current(revision, current) {
            return None;
        }

        match result {
            Ok(import) => Some(Command::MergeImport {
                library: Box::new(self.library.clone()),
                import: Box::new(import),
                revision,
            }),
            Err(error) => {
                self.notice = Some(error);
                None
            }
        }
    }

    fn accept_import(
        &mut self,
        library: Library,
        (subscriptions, history, watch_later): (usize, usize, usize),
        revision: u64,
        current: u64,
        generations: &mut HashMap<Slot, u64>,
    ) -> bool {
        if !self.import_is_current(revision, current) {
            return false;
        }
        self.library = library;
        self.feed = Listing::Idle;
        self.invalidate_local_for_you(generations);
        let subs_str = subscriptions.to_string();
        let hist_str = history.to_string();
        let wl_str = watch_later.to_string();
        self.notice = Some(if watch_later > 0 {
            youtfast_i18n::format(
                self.settings.language,
                "Imported {subscriptions} new subscriptions, {history} new videos of history, and {watch_later} Watch later videos.",
                &[
                    ("subscriptions", subs_str.as_str()),
                    ("history", hist_str.as_str()),
                    ("watch_later", wl_str.as_str()),
                ],
            )
        } else {
            youtfast_i18n::format(
                self.settings.language,
                "Imported {subscriptions} new subscriptions and {history} new videos of history.",
                &[
                    ("subscriptions", subs_str.as_str()),
                    ("history", hist_str.as_str()),
                ],
            )
        });
        true
    }

    fn recommendation_edit_is_ranking_only(
        &self,
        preferences: &youtfast_storage::settings::Recommendations,
    ) -> bool {
        use youtfast_storage::settings::RecommendationPriority::Recent;

        let previous = &self.settings.recommendations;
        let has_history = youtfast_logic::recommend::has_eligible_history(&self.library);
        previous.prefer_local == preferences.prefer_local
            && previous.duration == preferences.duration
            && (previous.priority == Recent) == (preferences.priority == Recent)
            && previous.topics == preferences.topics
            && previous.topic_queries(has_history) == preferences.topic_queries(has_history)
    }

    fn should_request_account_for_you(&self, force: bool) -> bool {
        self.signed_in()
            && !self.settings.recommendations.prefer_local
            && (force || self.for_you_source != Some(Source::Device))
    }

    /// Defers signed-out Home loads while an account sign-in or startup
    /// restore is still in flight, keeping the active tab in a loading state
    /// until `Event::SignedIn` or `Event::SignedOut` triggers the real load.
    pub(super) fn defer_home_load_for_sign_in(&mut self) -> bool {
        if self.account != AccountState::SigningIn {
            return false;
        }
        if self.feed_filter == FeedFilter::ForYou && matches!(self.for_you, Listing::Idle) {
            self.for_you = Listing::Loading;
        } else if self.feed_filter != FeedFilter::ForYou && matches!(self.feed, Listing::Idle) {
            self.feed = Listing::Loading;
        }
        true
    }

    /// Holds off on starting the subscription feed while the visible For you
    /// tab is still loading so startup RSS/Shorts traffic does not compete
    /// with recommendations.
    fn should_defer_home_feed(&self) -> bool {
        self.feed_filter == FeedFilter::ForYou
            && (matches!(self.for_you, Listing::Loading) || self.for_you_partial)
    }

    /// Whether Home still needs its background subscription feed once For you
    /// has settled.
    fn needs_deferred_home_feed(&self) -> bool {
        self.view == View::Home
            && self.account != AccountState::SigningIn
            && matches!(self.feed, Listing::Idle)
    }

    /// Account recommendations are filtered at display time. Keep their
    /// rows and generation together so an in-flight continuation can land.
    pub(super) fn invalidate_local_for_you(&mut self, generations: &mut HashMap<Slot, u64>) {
        if self.for_you_source == Some(Source::Account) && matches!(self.for_you, Listing::Ready(_))
        {
            return;
        }
        self.for_you = Listing::Idle;
        self.for_you_more = None;
        self.for_you_more_state = Fetch::Idle;
        self.for_you_partial = false;
        generations.remove(&Slot::ForYou);
    }

    /// A change in eligible-history state supersedes the current local feed.
    pub(super) fn record_watch_for_feed(
        &mut self,
        video: Video,
        now: i64,
        generations: &mut HashMap<Slot, u64>,
    ) {
        use youtfast_logic::recommend::has_eligible_history;

        let had_eligible_history = has_eligible_history(&self.library);
        self.library.record_watch(video, now);
        if had_eligible_history != has_eligible_history(&self.library) {
            self.invalidate_local_for_you(generations);
        }
    }

    pub(super) fn accepts_loaded_slot(&self, slot: Slot) -> bool {
        // Device playlists own the page rows and never request a remote page.
        slot != Slot::Page
            || !matches!(&self.page, Some(Page::Playlist { id, .. }) if DevicePlaylist::is_local_id(id))
    }

    /// Marks a slot's list as loading its first page: a fresh first page
    /// drops the list's continuation too.
    fn begin_listing(&mut self, slot: Slot) {
        let state = self;
        if state.slot_replaces_selection(slot) {
            state.selection.clear();
        }
        // A fresh first page drops the list's continuation too.
        match slot {
            Slot::Search => {
                state.start_search();
            }
            Slot::Feed => state.feed = Listing::Loading,
            Slot::Subscriptions => {
                state.account_subscriptions = Listing::Loading;
                state.subscriptions_more = None;
                state.subscriptions_more_state = Fetch::Idle;
            }
            Slot::History => {
                state.account_history = Listing::Loading;
                state.account_history_generation += 1;
                state.history_more = None;
                state.history_more_state = Fetch::Idle;
            }
            Slot::WatchLater => {
                state.account_watch_later = Listing::Loading;
                state.watch_later_more = None;
                state.watch_later_more_state = Fetch::Idle;
            }
            Slot::Liked => {
                state.liked = Listing::Loading;
                state.liked_more = None;
                state.liked_more_state = Fetch::Idle;
            }
            Slot::Playlists => {
                state.playlists = Listing::Loading;
                state.playlists_more = None;
                state.playlists_more_state = Fetch::Idle;
            }
            Slot::Page => {
                state.page_videos = Listing::Loading;
                state.page_more = None;
                state.page_more_state = Fetch::Idle;
            }
            Slot::Shorts => state.shorts = Listing::Loading,
            Slot::Alerts => {}
            Slot::ForYou => {
                state.for_you = Listing::Loading;
                state.for_you_more = None;
                state.for_you_more_state = Fetch::Idle;
                state.for_you_partial = false;
            }
        }
    }

    /// The continuation of the list the page on screen shows: the slot
    /// its next page fills, and the request that asks for it. `None`
    /// when the page's list is not paged or its next page is already on
    /// its way.
    fn continuation(&self) -> Option<(Slot, Request)> {
        let in_flight = |fetch: &Fetch<()>| !matches!(fetch, Fetch::Loading);
        let state = self;
        // The channel page's tabs and a playlist's page all continue
        // through the page slot: the playlists tab asks for playlists,
        // every other list videos.
        let page = match state.view {
            View::Channel => Some(matches!(state.channel_tab, ChannelTab::Playlists)),
            View::Playlist => Some(false),
            _ => None,
        };
        if let Some(playlists) = page {
            return state
                .page_more
                .clone()
                .filter(|_| in_flight(&state.page_more_state))
                .map(|more| (Slot::Page, Request::More { more, playlists }));
        }
        match state.view {
            View::Results => state.search_continuation(),
            View::Subscriptions => state
                .subscriptions_more
                .clone()
                .filter(|_| in_flight(&state.subscriptions_more_state))
                .map(|more| (Slot::Subscriptions, Request::MoreSubscriptions(more))),
            View::History if state.history_source() != Some(Source::Device) => state
                .history_more
                .clone()
                .filter(|_| in_flight(&state.history_more_state))
                .map(|more| (Slot::History, Request::MoreHistory(more))),
            View::WatchLater if state.source() == Source::Account => state
                .watch_later_more
                .clone()
                .filter(|_| in_flight(&state.watch_later_more_state))
                .map(|more| (Slot::WatchLater, Request::MoreVideos(more))),
            View::Liked => state
                .liked_more
                .clone()
                .filter(|_| in_flight(&state.liked_more_state))
                .map(|more| (Slot::Liked, Request::MoreVideos(more))),
            View::Playlists => state
                .playlists_more
                .clone()
                .filter(|_| in_flight(&state.playlists_more_state))
                .map(|more| (Slot::Playlists, Request::MorePlaylists(more))),
            _ => None,
        }
    }

    /// What [`App::load_more`] asks for: the next page of Home's feed or of
    /// the page's list, marked on its way so that a double click cannot
    /// send it twice. Draws more of Home's rows first when they are here.
    /// `can_request` is whether YouTube may be asked now.
    fn next_page(&mut self, can_request: bool) -> Option<(Slot, Request)> {
        if self.view == View::Home && self.feed_filter == FeedFilter::ForYou {
            if can_request
                && !matches!(self.for_you_more_state, Fetch::Loading)
                && let Some(more) = self.for_you_more.clone()
            {
                self.for_you_more_state = Fetch::Loading;
                return Some((Slot::ForYou, Request::MoreVideos(more)));
            }
            return None;
        }
        if self.view == View::Home {
            let len = self.feed.items().len();
            if self.feed_shown < len {
                // More rows are already here; draw them.
                self.feed_shown += 40;
            } else if can_request
                && !matches!(self.feed_more_state, Fetch::Loading)
                && let Some(more) = self.feed_more.clone()
            {
                self.feed_more_state = Fetch::Loading;
                return Some((Slot::Feed, Request::MoreFeed(more)));
            }
            return None;
        }
        if !can_request {
            return None;
        }
        let (slot, request) = self.continuation()?;
        let state = match slot {
            Slot::Search => &mut self.results_more_state,
            Slot::Subscriptions => &mut self.subscriptions_more_state,
            Slot::History => &mut self.history_more_state,
            Slot::WatchLater => &mut self.watch_later_more_state,
            Slot::Liked => &mut self.liked_more_state,
            Slot::Playlists => &mut self.playlists_more_state,
            Slot::Page => &mut self.page_more_state,
            _ => return None,
        };
        *state = Fetch::Loading;
        Some((slot, request))
    }
}

#[derive(Default)]
pub(super) struct ForYouTopicSearch(Option<(bool, TopicSearchConsent)>);

impl ForYouTopicSearch {
    fn grant(&mut self, has_eligible_history: bool) -> TopicSearchConsent {
        let consent = TopicSearchConsent::granted();
        self.0 = Some((has_eligible_history, consent.clone()));
        consent
    }

    fn revoke(&mut self) {
        if let Some((_, consent)) = self.0.take() {
            consent.revoke();
        }
    }

    fn recheck_history(&mut self, library: &Library) -> bool {
        let changed = self.0.as_ref().is_some_and(|(had_history, _)| {
            *had_history != youtfast_logic::recommend::has_eligible_history(library)
        });
        if changed {
            self.revoke();
        }
        changed
    }
}

#[derive(Default)]
pub(super) struct ForYouRefresh {
    deadline: Option<f64>,
    cache_only: Option<bool>,
}

impl ForYouRefresh {
    const DELAY: Duration = Duration::from_millis(600);

    fn schedule(&mut self, now: f64, cache_only: bool) {
        self.deadline = Some(now + Self::DELAY.as_secs_f64());
        self.cache_only = Some(self.cache_only.unwrap_or(true) && cache_only);
    }

    fn pending(&self) -> bool {
        self.deadline.is_some()
    }

    fn remaining(&mut self, now: f64) -> Option<Duration> {
        let seconds = self.deadline? - now;
        if seconds <= 0.0 {
            self.deadline = None;
            return Some(Duration::ZERO);
        }
        Some(Duration::from_secs_f64(seconds))
    }
}

/// A feed continuation page: shorts to the shelf, the rest appended
/// without repeats. Returns how many rows landed in the feed.
fn merge_feed_page(feed: &mut Vec<Video>, shorts: &mut Vec<Video>, page: Vec<Video>) -> usize {
    let (shelf, rest): (Vec<Video>, Vec<Video>) = page.into_iter().partition(|video| video.short);
    merge_shelf(shorts, shelf);
    let known: HashSet<String> = feed.iter().map(|video| video.id.clone()).collect();
    let fresh: Vec<Video> = rest
        .into_iter()
        .filter(|video| !known.contains(&video.id))
        .collect();
    let landed = fresh.len();
    feed.extend(fresh);
    landed
}

/// Keeps the first shelf card and fills in details from later copies.
fn merge_shelf(shorts: &mut Vec<Video>, incoming: Vec<Video>) {
    let mut positions: HashMap<_, _> = shorts
        .iter()
        .enumerate()
        .map(|(index, short)| (short.id.clone(), index))
        .collect();
    for short in incoming {
        if let Some(&index) = positions.get(&short.id) {
            shorts[index].complete_from(&short);
        } else {
            positions.insert(short.id.clone(), shorts.len());
            shorts.push(short);
        }
    }
}

/// Number of leading cards kept pinned when the final local recommendation
/// batch replaces an early partial batch, avoiding layout jumps under the cursor.
const STABLE_PARTIAL_HEAD: usize = 10;

/// Merges the final ranked local recommendations onto an already-visible
/// partial batch while keeping the leading cards in place (refreshing their
/// metadata when present in `final_videos`) and appending remaining videos.
fn merge_partial_for_you(existing: &[Video], final_videos: Vec<Video>) -> Vec<Video> {
    let mut fresh_by_id: HashMap<String, Video> = final_videos
        .iter()
        .map(|video| (video.id.clone(), video.clone()))
        .collect();
    let mut out = Vec::with_capacity(final_videos.len().max(existing.len()));
    let mut seen = HashSet::with_capacity(final_videos.len().max(STABLE_PARTIAL_HEAD));
    for video in existing.iter().take(STABLE_PARTIAL_HEAD) {
        if seen.insert(video.id.clone()) {
            out.push(
                fresh_by_id
                    .remove(&video.id)
                    .unwrap_or_else(|| video.clone()),
            );
        }
    }
    for video in final_videos {
        if seen.insert(video.id.clone()) {
            out.push(video);
        }
    }
    out
}

#[cfg(test)]
mod tests;
