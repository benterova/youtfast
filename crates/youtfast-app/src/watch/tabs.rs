//! Video tabs: stashing a tab's watch page and playback, switching to
//! another tab, closing one, and stopping playback with the last.

use super::open::OpenOrigin;
use super::{
    Action, App, Fetch, HashSet, PlaybackSnapshot, PlayingContext, State, TAB_STASH_COMMENTS_MAX,
    TabSnapshot, Video, View, WarmSlot, WatchSnapshot,
};

/// Which watch-page panes were restored from a stashed tab snapshot.
#[derive(Default)]
pub(super) struct RestoredWatch {
    pub(super) details: bool,
    pub(super) comments: bool,
    pub(super) segments: bool,
}

impl State {
    /// Only a user mute follows playback to another slot.
    pub(super) fn carried_mute(&self, muted: bool) -> bool {
        muted && self.sponsor_muted.is_none()
    }

    /// Hands over what the playing video plays from, leaving nothing.
    pub(super) fn take_playing_context(&mut self) -> PlayingContext {
        PlayingContext {
            up_next: std::mem::take(&mut self.up_next),
            playlist: self.playing_playlist.take(),
            more: self.playing_more.take(),
        }
    }

    pub(super) fn give_playing_context(&mut self, context: PlayingContext) {
        self.up_next = context.up_next;
        self.playing_playlist = context.playlist;
        self.playing_more = context.more;
        self.playing_more_state = Fetch::Idle;
        self.playing_waiting = None;
    }

    /// Captures the watch page's UI state into a bounded snapshot for an
    /// inactive tab, leaving the active watch fields empty.
    pub(super) fn take_watch_snapshot(&mut self) -> WatchSnapshot {
        let details = match std::mem::take(&mut self.details) {
            Fetch::Ready(details) => Some(details),
            _ => None,
        };
        let mut comments = match std::mem::take(&mut self.comments) {
            Fetch::Ready(rows) => Some(rows),
            _ => None,
        };
        let mut comments_next = self.comments_next.take();
        if let Some(rows) = &mut comments
            && rows.len() > TAB_STASH_COMMENTS_MAX
        {
            rows.truncate(TAB_STASH_COMMENTS_MAX);
            comments_next = None;
        }
        let mut comment_pages = std::mem::take(&mut self.comment_pages);
        let mut replies = std::mem::take(&mut self.replies);
        let mut comments_open = std::mem::take(&mut self.comments_open);
        if let Some(rows) = &comments {
            let kept: HashSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
            comment_pages.retain(|id, _| kept.contains(id.as_str()));
            replies
                .retain(|id, fetch| kept.contains(id.as_str()) && !matches!(fetch, Fetch::Loading));
            comments_open.retain(|id| kept.contains(id.as_str()));
        } else {
            comment_pages.clear();
            replies.clear();
            comments_open.clear();
        }
        WatchSnapshot {
            details,
            comments,
            comments_next,
            comments_visitor_data: self.comments_visitor_data.take(),
            comment_pages,
            replies,
            description_open: std::mem::take(&mut self.description_open),
            comments_open,
            segments: std::mem::take(&mut self.segments),
            skipped: std::mem::take(&mut self.skipped),
            segments_loaded: std::mem::take(&mut self.segments_loaded),
            resolutions: std::mem::take(&mut self.resolutions),
            scroll_offset: self.watch_scroll_offset,
        }
    }

    /// Restores a previously stashed watch-page snapshot onto `State`.
    pub(super) fn restore_watch_snapshot(&mut self, watch: WatchSnapshot) -> RestoredWatch {
        let mut restored = RestoredWatch::default();
        if let Some(details) = watch.details {
            self.details = Fetch::Ready(details);
            restored.details = true;
        }
        if let Some(comments) = watch.comments {
            self.comments = Fetch::Ready(comments);
            self.comments_next = watch.comments_next;
            self.comments_visitor_data = watch.comments_visitor_data;
            self.comment_pages = watch.comment_pages;
            self.replies = watch.replies;
            self.comments_open = watch.comments_open;
            restored.comments = true;
        }
        self.description_open = watch.description_open;
        if self.settings.sponsorblock && watch.segments_loaded {
            self.segments = watch.segments;
            self.skipped = watch.skipped;
            self.segments_loaded = true;
            restored.segments = true;
        }
        self.resolutions = watch.resolutions;
        self.watch_scroll_to_video = false;
        self.watch_restore_scroll = Some(watch.scroll_offset);
        restored
    }

    /// Nothing plays any more: what came with the last video goes too, so
    /// the desktop's media keys cannot start a video from its list.
    pub(super) fn forget_playback(&mut self) {
        self.watching = None;
        self.give_playing_context(PlayingContext::default());
        self.autoplay = None;
        self.segments.clear();
        self.segments_loaded = false;
        self.skipped.clear();
        self.sponsor_muted = None;
        self.resolutions.clear();
        self.player_error = None;
        self.seek_preview = None;
        self.playing_local = false;
        self.offline_details = false;
    }
}

impl App {
    /// Captures the active video tab's playback, list, and watch-page state
    /// before switching to another tab.
    pub(super) fn capture_tab_snapshot(&mut self) -> TabSnapshot {
        let playing = self.state.take_playing_context();
        let watch = self.state.take_watch_snapshot();
        let live = self.state.watching_live();
        let playback = match &self.player {
            Some(player) => {
                let status = player.status();
                let position = (!status.idle
                    && !live
                    && status.position.is_finite()
                    && status.position >= 0.0)
                    .then_some(status.position);
                PlaybackSnapshot {
                    position,
                    paused: player.wants_pause(),
                    audio_only: self.state.audio_only,
                    manual_speed: self.speed_manual.then_some(status.speed),
                }
            }
            None => PlaybackSnapshot {
                audio_only: self.state.audio_only,
                ..PlaybackSnapshot::default()
            },
        };
        TabSnapshot {
            playing,
            playback,
            watch,
            cached_streams: self.active_streams.take(),
        }
    }

    /// Plays a tab with the list and watch state it had before; the tab left
    /// keeps its own. A tab opened in the background starts fresh.
    pub(crate) fn select_video_tab(&mut self, video: Video) {
        self.open_video(video, true, OpenOrigin::Tab);
    }

    /// Closing the playing tab plays its neighbour where the video was shown:
    /// the watch page, or the mini player (left paused if it was closed). The
    /// last tab stops playback, and only the watch page then goes Home.
    pub(crate) fn close_video_tab(&mut self, ctx: &egui::Context, id: &str) {
        let playing = self.state.video_tabs.active() == Some(id);
        if playing {
            self.remember_position();
        }
        self.state.video_tabs.close(id);
        self.forget_locations_of(id);
        if !playing {
            if self.warm_pool.evict(id, WarmSlot::stop) {
                ctx.request_repaint();
            }
            return;
        }
        let view = self.state.view;
        if let Some(next) = self.state.video_tabs.selected().cloned() {
            let mini_closed = self.state.mini_closed;
            // As `advance`: the page underneath is not a place to go back to.
            self.state.view = View::Watch;
            self.select_video_tab(next);
            self.state.view = view;
            if view != View::Watch && mini_closed {
                self.close_mini_player();
            }
        } else {
            self.stop_playback(ctx);
            if view == View::Watch {
                self.apply(ctx, Action::Navigate(View::Home));
            }
        }
    }

    fn stop_playback(&mut self, ctx: &egui::Context) {
        self.pending_local_playback = None;
        self.close_pip(ctx, false);
        self.close_mini_player();
        self.clear_sponsor_mute();
        if let Some(surface) = &self.surface {
            surface.forget();
        }
        if let Some(player) = &mut self.player
            && let Err(error) = player.stop()
        {
            log::warn!("mpv: {error}");
        }
        self.evict_all_warm_slots();
        self.playback_request = None;
        self.active_streams = None;
        self.direct_fallback = None;
        self.playback_deferred = false;
        self.playback_report.cancel();
        self.playing_generation += 1;
        self.reset_watch_panes();
        self.state.forget_playback();
        self.set_fullscreen(ctx, false);
        // Ensure one UI pass runs promptly so `VideoSurface::release_if_idle`
        // can delete the offscreen FBO and pump `vo_libmpv` cleanup on the GL thread.
        ctx.request_repaint();
    }
}
