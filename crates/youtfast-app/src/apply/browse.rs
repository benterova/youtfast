//! Actions that move between pages, tabs and searches.

use super::ControlFlow;
use crate::{App, Command, FeedFilter, Page, PlayerMenu, Video, View};

impl App {
    pub(super) fn toggle_command_palette(&mut self) {
        self.state.palette_open = !self.state.palette_open;
        self.state.palette_query.clear();
        self.state.palette_cursor = 0;
        if self.state.palette_open {
            self.state.keys_open = false;
            self.state.notifications_popup_open = false;
            self.state.downloads_popup_open = false;
            self.state.player_menu = PlayerMenu::Closed;
        }
    }

    pub(super) fn close_command_palette(&mut self) {
        self.state.palette_open = false;
        self.state.palette_query.clear();
        self.state.palette_cursor = 0;
    }

    /// An opened link leaves the search field: what is typed next is a search of its own, not more of the link.
    fn forget_link(&mut self) {
        self.state.suggestions.clear();
        self.state.query.clear();
    }

    pub(super) fn submit_search(&mut self, ctx: &egui::Context, text: &str) -> ControlFlow<()> {
        let text = text.trim();
        if text.is_empty() {
            return ControlFlow::Break(());
        }
        if let Some(id) = youtfast_core::links::video_id_from_link(text) {
            self.forget_link();
            self.open(Video::from_id(id));
            return ControlFlow::Break(());
        }
        if let Some(channel) = youtfast_core::links::channel_from_link(text) {
            self.forget_link();
            self.open_page(ctx, View::Channel, Page::Channel(channel));
            return ControlFlow::Break(());
        }
        self.push_location();
        self.leave_video(ctx);
        self.state.suggestions.clear();
        self.suggested = text.to_owned();
        self.state.query = text.to_owned();
        self.state.search_query = text.to_owned();
        self.state.record_recent_search(text);
        self.state.view = View::Results;
        self.state.selection.clear();
        self.load_explicitly(View::Results);
        ControlFlow::Continue(())
    }

    pub(super) fn activate_video_tab(&mut self, id: String) {
        if let Some(video) = self.state.video_tabs.video(&id).cloned() {
            if self.state.watching.as_ref().is_some_and(|v| v.id == id) {
                self.return_to_watch();
            } else {
                self.select_video_tab(video);
            }
        }
    }

    pub(super) fn navigate(&mut self, ctx: &egui::Context, view: View) {
        if self.state.view != view {
            self.push_location();
        }
        self.leave_video(ctx);
        self.state.view = view;
        self.state.selection.clear();
        if view == View::Notifications {
            self.mark_notifications_visited();
        }
        if view == View::Downloads {
            self.state.downloads_unseen = false;
        }
        // A browser profile made since start-up shows up too.
        if view == View::Account {
            self.backend.send(Command::LoadBrowserProfiles);
        }
        // The Downloads settings report the tools even while
        // downloads are off, when start-up does not look for them.
        if view == View::Settings {
            self.check_download_tools();
        }
        self.load(view, false);
    }

    pub(super) fn refresh_view(&mut self) {
        self.state.selection.clear();
        self.load_explicitly(self.state.view);
        // On the watch page, Refresh also re-requests the details.
        if self.state.view == View::Watch
            && let Some(video) = self.state.watching.clone()
        {
            self.refresh_details(video, true);
        }
    }

    pub(super) fn set_feed_filter(&mut self, filter: FeedFilter) -> ControlFlow<()> {
        self.state.feed_filter = filter;
        self.state.selection.clear();
        if self.state.defer_home_load_for_sign_in() {
            return ControlFlow::Break(());
        }
        self.load_visible_for_you();
        self.load_visible_home_feed();
        ControlFlow::Continue(())
    }
}
