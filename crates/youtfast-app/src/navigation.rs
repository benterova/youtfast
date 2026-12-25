//! Bounded in-memory browser navigation. Never restores a library snapshot or
//! account state, and pending requests are invalidated when a location returns.
use super::*;
use crate::watch::OpenOrigin;

#[derive(Clone)]
pub(super) struct Location {
    view: View,
    page: Option<Page>,
    query: String,
    search_query: String,
    search_options: innertube::SearchOptions,
    results: Results,
    channels: Listing<Channel>,
    playlists: Listing<PlaylistSummary>,
    results_more: Option<innertube::More>,
    channel_tab: ChannelTab,
    channel_order: innertube::ChannelOrder,
    channel_query: String,
    header: Option<ChannelHeader>,
    videos: Listing<Video>,
    page_playlists: Listing<PlaylistSummary>,
    about: Fetch<ChannelAbout>,
    page_more: Option<innertube::More>,
    playlist_details: Option<innertube::PlaylistDetails>,
    source: Source,
    history_filter: youtfast_logic::history::HistoryFilter,
    filter: FeedFilter,
    cursor: usize,
    cursor_active: bool,
    watching: Option<Video>,
    up_next: Vec<Video>,
    playing_playlist: Option<String>,
    playing_more: Option<innertube::More>,
    /// The video that took this watch page's place in its tab: going back
    /// to it from that video's watch page plays it in the same tab.
    replaced_by: Option<String>,
}

impl Location {
    pub(super) fn capture(s: &State) -> Self {
        Self {
            view: s.view,
            page: s.page.clone(),
            query: s.query.clone(),
            search_query: s.search_query.clone(),
            search_options: s.search_options,
            results: s.results.clone(),
            channels: s.results_channels.clone(),
            playlists: s.results_playlists.clone(),
            results_more: s.results_more.clone(),
            channel_tab: s.channel_tab.clone(),
            channel_order: s.channel_order,
            channel_query: s.channel_query.clone(),
            header: s.channel_header.clone(),
            videos: s.page_videos.clone(),
            page_playlists: s.page_playlists.clone(),
            about: s.channel_about.clone(),
            page_more: s.page_more.clone(),
            playlist_details: s.playlist_details.clone(),
            source: s.source,
            history_filter: s.history_filter,
            filter: s.feed_filter,
            cursor: s.cursor,
            cursor_active: s.cursor_active,
            watching: s.watching.clone(),
            up_next: s.up_next.clone(),
            playing_playlist: s.playing_playlist.clone(),
            playing_more: s.playing_more.clone(),
            replaced_by: None,
        }
    }
    /// Whether `s` still holds the content of this page.
    fn still_loaded(&self, s: &State) -> bool {
        self.page == s.page && self.search_query == s.search_query && self.source == s.source
    }

    /// Whether going back here would play `id` on the watch page.
    fn plays(&self, id: &str) -> bool {
        self.video() == Some(id)
    }

    /// The video going back here would play on the watch page.
    fn video(&self) -> Option<&str> {
        watch_video(self.view, self.watching.as_ref())
    }

    /// The watch page as it is before `next` opens over it, a page of its
    /// own to go back to; `None` away from the watch page. Unless `next`
    /// keeps its tab apart, it takes this one's place.
    pub(super) fn step(s: &State, next: &str, keeps_tab: bool) -> Option<Self> {
        watch_video(s.view, s.watching.as_ref()).filter(|id| *id != next)?;
        Some(Self {
            replaced_by: (!keeps_tab).then(|| next.to_owned()),
            ..Self::capture(s)
        })
    }

    /// Whether going here from the watch page `s` plays this video in
    /// the tab of the video that replaced it, as Back does in a browser
    /// tab, rather than in a tab of its own.
    fn returns_in_tab_of(&self, s: &State) -> bool {
        self.video()
            .is_some_and(|id| s.video_tabs.video(id).is_none())
            && self.replaced_by.is_some()
            && self.replaced_by.as_deref() == watch_video(s.view, s.watching.as_ref())
    }

    pub(super) fn restore(self, s: &mut State) -> Option<Video> {
        fn settled<T>(v: Listing<T>) -> Listing<T> {
            if matches!(v, Listing::Loading) {
                Listing::Idle
            } else {
                v
            }
        }
        s.view = self.view;
        s.page = self.page;
        // The field shows what the results are for, not what was typed before leaving them.
        s.query = if self.view == View::Results {
            self.search_query.clone()
        } else {
            self.query
        };
        s.suggestions.clear();
        s.search_query = self.search_query;
        s.search_options = self.search_options;
        s.results = settled(self.results);
        s.results_channels = settled(self.channels);
        s.results_playlists = settled(self.playlists);
        s.results_more = self.results_more;
        s.results_more_state = Fetch::Idle;
        s.channel_tab = self.channel_tab;
        s.channel_order = self.channel_order;
        s.channel_query = self.channel_query;
        s.channel_header = self.header;
        s.page_videos = settled(self.videos);
        s.page_playlists = settled(self.page_playlists);
        s.channel_about = if matches!(self.about, Fetch::Loading) {
            Fetch::Idle
        } else {
            self.about
        };
        s.page_more = self.page_more;
        s.page_more_state = Fetch::Idle;
        s.playlist_details = self.playlist_details;
        s.source = self.source;
        s.history_filter = self.history_filter;
        s.feed_filter = self.filter;
        s.cursor = self.cursor;
        s.cursor_active = self.cursor_active;
        s.cursor_moved = false;
        s.selection.clear();
        let watching = self.watching.filter(|_| self.view == View::Watch);
        if watching.is_some() {
            s.up_next = self.up_next;
            s.playing_playlist = self.playing_playlist;
            s.playing_more = self.playing_more;
            s.playing_more_state = Fetch::Idle;
            s.playing_waiting = None;
        }
        watching
    }
}

/// The video the watch page plays, when `view` is the watch page.
fn watch_video(view: View, watching: Option<&Video>) -> Option<&str> {
    watching
        .filter(|_| view == View::Watch)
        .map(|v| v.id.as_str())
}

/// The page the watch pages on top of `back` were opened from.
fn page_under_watch(back: &[Location]) -> Option<usize> {
    back.iter().rposition(|l| l.view != View::Watch)
}

/// Back and Forward each keep this many locations, dropping the oldest.
const HISTORY_LIMIT: usize = 30;

fn push_bounded(stack: &mut Vec<Location>, location: Location) {
    if stack.len() >= HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(location);
}

impl State {
    pub(super) fn extras_need_request(&self) -> bool {
        match &self.extras {
            Fetch::Loading => false,
            Fetch::Ready(extras) => extras.retry_needed(),
            _ => true,
        }
    }
    pub(super) fn reset_watch_fetches(&mut self) {
        self.extras = Fetch::Idle;
        self.details = Fetch::Loading;
        self.offline_details = false;
        self.comments = Fetch::Idle;
        self.comments_next = None;
        self.comments_more = Fetch::Idle;
        self.replies.clear();
    }
    pub(super) fn set_autoplay_choice(&mut self, on: bool) {
        self.settings.autoplay = on;
        if !on {
            self.autoplay = None;
            if self.playing_waiting == Some(PlaylistAdvance::Autoplay) {
                self.playing_waiting = None;
            }
        }
    }
    pub(super) fn finish_playlist_page(
        &mut self,
        current: u64,
        generation: u64,
        id: &str,
        result: Result<(Vec<Video>, Option<innertube::More>), String>,
    ) -> Option<PlaylistAdvance> {
        if current != generation || self.playing_playlist.as_deref() != Some(id) {
            return None;
        }
        match result {
            Ok((videos, more)) => {
                let mut known: HashSet<String> =
                    self.up_next.iter().map(|v| v.id.clone()).collect();
                self.up_next
                    .extend(videos.into_iter().filter(|v| known.insert(v.id.clone())));
                self.playing_more = more;
                self.playing_more_state = Fetch::Idle;
                self.playing_waiting.take()
            }
            Err(error) => {
                self.playing_more_state = Fetch::Failed(error);
                self.notice =
                    Some("Could not load the next playlist videos. Use Next to retry.".into());
                None
            }
        }
    }
    pub(super) fn needs_playlist_page(&self) -> bool {
        self.watching.as_ref().is_some_and(|watching| {
            self.up_next
                .iter()
                .position(|v| v.id == watching.id)
                .is_some_and(|i| i + 1 == self.up_next.len())
        }) && self.queue.is_empty()
            && self.playing_more.is_some()
    }
    /// Stable widget scope keeps each page's own scroll position and focus IDs.
    pub fn navigation_key(&self) -> egui::Id {
        let page = match &self.page {
            Some(Page::Channel(c)) => c.id.as_str(),
            Some(Page::Playlist { id, .. }) => id.as_str(),
            None => "",
        };
        egui::Id::new((
            self.view as u8,
            page,
            &self.channel_tab,
            self.search_query.as_str(),
            self.source as u8,
        ))
    }
}

impl App {
    pub(super) fn push_location(&mut self) {
        self.push(Location::capture(&self.state));
    }
    pub(super) fn push(&mut self, location: Location) {
        push_bounded(&mut self.back, location);
        self.forward.clear();
    }
    /// The page [`Self::leave_watch`] goes to, if what the state holds is its content.
    pub(super) fn view_under_watch(&self) -> Option<View> {
        if self.state.view != View::Watch {
            return None;
        }
        match page_under_watch(&self.back) {
            Some(page) => self.back[page]
                .still_loaded(&self.state)
                .then_some(self.back[page].view),
            None => Some(View::Home),
        }
    }

    /// Leaves the watch page for the page it was opened from, past the
    /// videos opened over one another there, which Back would replay.
    pub(super) fn leave_watch(&mut self, ctx: &egui::Context) {
        match page_under_watch(&self.back) {
            Some(page) => {
                self.back.truncate(page + 1);
                self.travel(ctx, false);
            }
            None => self.apply(ctx, Action::Navigate(View::Home)),
        }
    }
    /// A closed tab's video does not come back through Back or Forward.
    pub(super) fn forget_locations_of(&mut self, id: &str) {
        self.back.retain(|location| !location.plays(id));
        self.forward.retain(|location| !location.plays(id));
    }

    pub(super) fn travel(&mut self, ctx: &egui::Context, forward: bool) {
        let target = if forward {
            self.forward.pop()
        } else {
            self.back.pop()
        };
        let Some(target) = target else {
            return;
        };
        self.leave_video(ctx);
        // From the watch page of the video that replaced it in its tab, a
        // video comes back in that tab, as in a browser tab's history.
        let same_tab = target.returns_in_tab_of(&self.state);
        let current = Location {
            replaced_by: target.video().filter(|_| same_tab).map(str::to_owned),
            ..Location::capture(&self.state)
        };
        let stack = if forward {
            &mut self.back
        } else {
            &mut self.forward
        };
        push_bounded(stack, current);
        let video = target.restore(&mut self.state);
        self.generation += 1;
        self.generations.insert(Slot::Search, self.generation);
        self.generations.insert(Slot::Page, self.generation);
        self.open_channel = match &self.state.page {
            Some(Page::Channel(c)) => Some(c.id.clone()),
            _ => None,
        };
        if let Some(video) = video {
            self.playing_generation += 1;
            if self
                .state
                .watching
                .as_ref()
                .is_none_or(|v| v.id != video.id)
            {
                // History is shared by the tabs: a video whose tab is gone
                // comes back in a tab of its own, never over another one.
                if !same_tab && self.state.video_tabs.video(&video.id).is_none() {
                    self.state.video_tabs.request_new_tab();
                }
                self.open_video(video, true, OpenOrigin::Restore);
            } else {
                self.return_to_watch();
            }
        } else {
            self.load(self.state.view, false);
        }
        self.cursor_key = (self.state.view, cursor_key(&self.state));
    }
    /// Advancing a playing list must not replace its origin with the page
    /// currently browsed underneath the mini player.
    pub(super) fn advance(&mut self, video: Video, allow_probe: bool) {
        let browsing = (self.state.view != View::Watch
            && (!self.state.mini_closed || self.state.pip_open))
            .then_some(self.state.view);
        self.state.view = View::Watch;
        // The page browsed under the mini player is no step to go back to.
        let origin = if browsing.is_some() {
            OpenOrigin::Restore
        } else {
            OpenOrigin::List
        };
        self.open_video(video, allow_probe, origin);
        if let Some(view) = browsing {
            self.state.view = view;
        }
    }
    pub(super) fn prefetch_playlist(&mut self) {
        let near_end = self
            .state
            .watching
            .as_ref()
            .and_then(|v| self.state.up_next.iter().position(|item| item.id == v.id))
            .is_some_and(|i| i + 3 >= self.state.up_next.len());
        if (near_end || self.state.needs_playlist_page())
            && self.state.playing_more_state == Fetch::Idle
        {
            self.request_playlist_page();
        }
    }
    fn request_playlist_page(&mut self) {
        if matches!(self.state.playing_more_state, Fetch::Loading) {
            return;
        }
        if let (Some(id), Some(more)) = (&self.state.playing_playlist, &self.state.playing_more) {
            self.backend.send(Command::LoadPlaylistMore {
                generation: self.playing_generation,
                id: id.clone(),
                more: more.clone(),
            });
            self.state.playing_more_state = Fetch::Loading;
        }
    }
    pub(super) fn await_playlist_page(&mut self, reason: PlaylistAdvance) -> bool {
        if self.state.needs_playlist_page() {
            self.state.playing_waiting = Some(reason);
            self.request_playlist_page();
            self.show_osd("Loading next videos…".into());
            true
        } else {
            false
        }
    }
    pub(super) fn load_extras(&mut self) {
        if !self.state.extras_need_request() {
            return;
        }
        let Some(video) = self.state.watching.as_ref() else {
            return;
        };
        let language = player::caption_languages(&self.state.settings)
            .into_iter()
            .next()
            .unwrap_or_else(|| "en".into());
        self.state.extras = Fetch::Loading;
        self.backend.send(Command::LoadExtras {
            generation: self.details_generation,
            id: video.id.clone(),
            language,
        });
    }
}

pub(super) fn chapter_target(
    chapters: &[youtfast_core::model::Chapter],
    position: f64,
    forward: bool,
) -> Option<f64> {
    if forward {
        chapters
            .iter()
            .find(|c| f64::from(c.seconds) > position + 0.1)
            .map(|c| f64::from(c.seconds))
    } else {
        chapters
            .iter()
            .rev()
            .find(|c| f64::from(c.seconds) < position - 3.0)
            .map(|c| f64::from(c.seconds))
            .or(Some(0.0))
    }
}

/// The cursor's reset key: which view's listing it is on, and whether it
/// is still coming in. A switch of view, source or listing state restarts
/// it at the top.
pub fn cursor_key(state: &State) -> usize {
    fn tag<T>(listing: &Listing<T>) -> usize {
        match listing {
            Listing::Idle => 0,
            Listing::Loading => 1,
            Listing::Ready(_) => 2,
            Listing::Failed(_) => 3,
        }
    }
    let source = usize::from(state.source() == youtfast_core::model::Source::Device) * 10;
    match state.view {
        View::Home if state.feed_filter == youtfast_core::model::FeedFilter::ForYou => {
            tag(&state.for_you)
        }
        View::Home => tag(&state.feed) + 10 * state.feed_filter as usize,
        View::Results => match state.search_options.kind {
            youtfast_youtube::innertube::SearchKind::Videos => tag(&state.results),
            youtfast_youtube::innertube::SearchKind::Channels => tag(&state.results_channels),
            youtfast_youtube::innertube::SearchKind::Playlists => tag(&state.results_playlists),
        },
        View::Subscriptions => {
            tag(&state.account_subscriptions) + 10 * state.subscriptions_sort as usize + source
        }
        View::History => tag(&state.account_history) + 10 * state.history_filter as usize + source,
        View::WatchLater => tag(&state.account_watch_later) + source,
        View::Liked => tag(&state.liked),
        View::Playlists => tag(&state.playlists),
        View::Playlist => tag(&state.page_videos),
        View::Notifications => 80 + state.alerts_visit.len().min(1),
        View::Channel => {
            let tab = match state.channel_tab {
                ChannelTab::Videos => 0,
                ChannelTab::Shorts => 10,
                ChannelTab::Live => 20,
                ChannelTab::Playlists => 30,
                ChannelTab::About => 40,
                ChannelTab::Search(_) => 50,
            };
            match state.channel_tab {
                ChannelTab::Playlists => tab + tag(&state.page_playlists),
                ChannelTab::About => tab + matches!(state.channel_about, Fetch::Ready(_)) as usize,
                _ => tab + tag(&state.page_videos),
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_playlist_pages_continue_before_falling_back_to_related() {
        let video = Video::from_id("aaaaaaaaaaa".into());
        let mut s = State {
            watching: Some(video.clone()),
            up_next: vec![video],
            playing_playlist: Some("PLsame".into()),
            playing_waiting: Some(PlaylistAdvance::Manual),
            ..State::default()
        };
        let more = innertube::More {
            ctoken: "next".into(),
            endpoint: innertube::ContinuationEndpoint::Browse,
            visitor_data: None,
            authenticated: false,
            ours: true,
            owner: None,
        };
        assert_eq!(
            s.finish_playlist_page(2, 2, "PLsame", Ok((Vec::new(), Some(more)))),
            Some(PlaylistAdvance::Manual)
        );
        assert!(s.needs_playlist_page());
        s.watching.as_mut().unwrap().short = true;
        s.up_next
            .extend((0..5).map(|i| Video::from_id(format!("long{i}"))));
        assert!(
            !s.needs_playlist_page(),
            "regular videos follow Shorts in playlists"
        );
        s.playing_more = None;
        assert!(!s.needs_playlist_page());
    }
    #[test]
    fn a_video_opened_over_the_watch_page_is_a_step_back_in_its_tab() {
        let a = Video::from_id("aaaaaaaaaaa".into());
        let mut s = State {
            view: View::Watch,
            watching: Some(a.clone()),
            ..State::default()
        };
        s.video_tabs.open(a);
        let step = Location::step(&s, "bbbbbbbbbbb", false).expect("a page to go back to");
        assert_eq!(step.video(), Some("aaaaaaaaaaa"));
        assert_eq!(step.replaced_by.as_deref(), Some("bbbbbbbbbbb"));
        // Reopening the same video, or opening from a list, is no step here.
        assert!(Location::step(&s, "aaaaaaaaaaa", false).is_none());
        s.view = View::Home;
        assert!(Location::step(&s, "bbbbbbbbbbb", false).is_none());
        s.view = View::Watch;
        // A video that keeps a tab of its own leaves this one in place.
        let step = Location::step(&s, "ccccccccccc", true).expect("a page to go back to");
        assert_eq!(step.replaced_by, None);
    }

    #[test]
    fn going_back_from_the_replacing_video_reuses_its_tab_and_never_another() {
        let a = Video::from_id("aaaaaaaaaaa".into());
        let b = Video::from_id("bbbbbbbbbbb".into());
        let mut s = State {
            view: View::Watch,
            watching: Some(a.clone()),
            ..State::default()
        };
        s.video_tabs.open(a.clone());
        let back = Location::step(&s, &b.id, false).unwrap();
        s.video_tabs.open(b.clone());
        s.watching = Some(b.clone());
        assert_eq!(s.video_tabs.videos().count(), 1, "B took A's tab");
        assert!(back.returns_in_tab_of(&s));
        // Browsing under the mini player, A comes back in a tab of its own.
        s.view = View::Home;
        assert!(!back.returns_in_tab_of(&s));
        s.view = View::Watch;
        // So it does from another tab's watch page, which it never replaced.
        let c = Video::from_id("ccccccccccc".into());
        s.video_tabs.request_new_tab();
        s.video_tabs.open(c.clone());
        s.watching = Some(c);
        assert!(!back.returns_in_tab_of(&s));
        // A video with a tab of its own is selected there instead.
        s.watching = Some(b);
        s.video_tabs.add(a);
        assert!(!back.returns_in_tab_of(&s));
    }

    #[test]
    fn leaving_the_watch_page_skips_the_videos_opened_over_one_another() {
        let mut s = State {
            view: View::Home,
            ..State::default()
        };
        let home = Location::capture(&s);
        s.view = View::Watch;
        s.watching = Some(Video::from_id("aaaaaaaaaaa".into()));
        let watch = Location::capture(&s);
        let stack = [home.clone(), watch.clone(), watch.clone()];
        assert_eq!(page_under_watch(&stack), Some(0));
        let stack = [watch.clone(), home, watch.clone()];
        assert_eq!(page_under_watch(&stack), Some(1));
        assert_eq!(page_under_watch(&[watch]), None);
        assert_eq!(page_under_watch(&[]), None);
    }

    #[test]
    fn only_watch_locations_of_a_video_play_it_again() {
        let a = Video::from_id("aaaaaaaaaaa".into());
        let mut s = State {
            view: View::Watch,
            watching: Some(a),
            ..State::default()
        };
        assert!(Location::capture(&s).plays("aaaaaaaaaaa"));
        assert!(!Location::capture(&s).plays("bbbbbbbbbbb"));
        // A page browsed under the mini player does not bring the video back.
        s.view = View::Home;
        assert!(!Location::capture(&s).plays("aaaaaaaaaaa"));
    }

    #[test]
    fn restoring_a_watch_location_restores_its_playlist_but_preserves_global_queue() {
        let a = Video::from_id("aaaaaaaaaaa".into());
        let b = Video::from_id("bbbbbbbbbbb".into());
        let mut s = State {
            view: View::Watch,
            watching: Some(a.clone()),
            up_next: vec![a.clone(), b.clone()],
            playing_playlist: Some("PLfirst".into()),
            ..State::default()
        };
        let location = Location::capture(&s);
        s.watching = Some(b);
        s.up_next.clear();
        s.playing_playlist = None;
        s.queue.push(a.clone());
        assert_eq!(location.restore(&mut s), Some(a));
        assert_eq!(s.up_next.len(), 2);
        assert_eq!(s.playing_playlist.as_deref(), Some("PLfirst"));
        assert_eq!(s.queue.len(), 1);
    }
    #[test]
    fn stale_pages_cannot_restore_an_old_playlist_or_advance_after_cancelled_autoplay() {
        let mut s = State {
            playing_playlist: Some("PLsame".into()),
            playing_waiting: Some(PlaylistAdvance::Autoplay),
            ..State::default()
        };
        let video = Video::from_id("aaaaaaaaaaa".into());
        assert_eq!(
            s.finish_playlist_page(2, 1, "PLsame", Ok((vec![video.clone()], None))),
            None
        );
        assert!(s.up_next.is_empty());
        s.set_autoplay_choice(false);
        assert_eq!(
            s.finish_playlist_page(2, 2, "PLsame", Ok((vec![video], None))),
            None
        );
        s.playing_waiting = Some(PlaylistAdvance::Manual);
        s.set_autoplay_choice(false);
        assert_eq!(
            s.finish_playlist_page(2, 2, "PLsame", Ok((Vec::new(), None))),
            Some(PlaylistAdvance::Manual)
        );
    }
    #[test]
    fn transcript_failures_retry_and_refresh_does_not_strand_an_inflight_request() {
        let mut s = State {
            extras: Fetch::Ready(youtfast_youtube::extras::Extras {
                preview: None,
                language: "en".into(),
                transcript: Err("unavailable".into()),
            }),
            ..State::default()
        };
        assert!(s.extras_need_request());
        s.extras = Fetch::Loading;
        assert!(!s.extras_need_request());
        s.reset_watch_fetches();
        assert!(s.extras_need_request());
        s.extras = Fetch::Ready(youtfast_youtube::extras::Extras {
            preview: None,
            language: "en".into(),
            transcript: Ok(Vec::new()),
        });
        assert!(!s.extras_need_request());
    }
    #[test]
    fn returning_to_results_puts_their_words_back_in_the_field() {
        let mut s = State {
            view: View::Results,
            search_query: "house".into(),
            // Typed for the next search, before the results were left.
            query: "house cat".into(),
            ..State::default()
        };
        let results = Location::capture(&s);
        s.search_query = "house cat".into();
        results.restore(&mut s);
        assert_eq!(s.query, "house");
        assert_eq!(s.search_query, "house");
    }
    #[test]
    fn returning_to_a_channel_restores_its_identity_without_rolling_back_library() {
        let mut s = State {
            view: View::Channel,
            page: Some(Page::Channel(Channel {
                id: "UCfirst".into(),
                name: "First".into(),
                avatar: None,
            })),
            channel_tab: ChannelTab::Shorts,
            cursor: 4,
            cursor_active: true,
            ..State::default()
        };
        let id = s.navigation_key();
        let page = Location::capture(&s);
        s.page = Some(Page::Channel(Channel {
            id: "UCsecond".into(),
            ..Channel::default()
        }));
        s.library.clear_history();
        s.library
            .push_watch_later(Video::from_id("ccccccccccc".into()));
        page.restore(&mut s);
        assert_eq!(s.navigation_key(), id);
        assert_eq!(s.cursor, 4);
        assert!(s.cursor_active);
        assert_eq!(s.library.watch_later().len(), 1);
    }
    #[test]
    fn chapters_go_forward_and_restart_a_chapter_before_going_back() {
        let c = [
            youtfast_core::model::Chapter {
                name: "a".into(),
                seconds: 0,
            },
            youtfast_core::model::Chapter {
                name: "b".into(),
                seconds: 60,
            },
        ];
        assert_eq!(chapter_target(&c, 20.0, true), Some(60.0));
        assert_eq!(chapter_target(&c, 70.0, false), Some(60.0));
        assert_eq!(chapter_target(&c, 61.0, false), Some(0.0));
    }
}
