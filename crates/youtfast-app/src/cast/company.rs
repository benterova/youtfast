//! Sharing a TV: joining what it already plays, and leaving it with or without
//! ending its video.

use super::{Action, Request};
use crate::App;
use youtfast_core::model::Video;

impl App {
    /// Whether connecting only takes over what the TV plays: with nothing open
    /// here, or with a paused video that is not the page looked at. Playing
    /// that afterwards still sends it.
    pub(super) fn joins(&self) -> bool {
        let paused = self
            .player
            .as_ref()
            .is_none_or(youtfast_mpv::Mpv::wants_pause);
        self.state.watching.is_none()
            || self.state.view != crate::View::Watch
                && self.state.cast.session.is_none()
                && (paused || self.state.mini_closed)
    }

    /// The mini player's close, by its button or with a swipe. What it showed
    /// on a TV ends there too, with a notice to take that back.
    pub(crate) fn close_mini_player_and_tv(&mut self, ctx: &egui::Context) {
        let position = self.position();
        self.close_mini_player();
        let Some(watching) = self.state.watching.clone() else {
            return;
        };
        let Some(request) = self.state.cast.end(&watching, position) else {
            return;
        };
        self.resume_at = Some((watching.id, position));
        self.state.cast.local_handoff = Some(self.local_playback_generation);
        self.state.notice = self
            .state
            .cast
            .ended
            .as_ref()
            .map(|ended| ended.notice().0.into());
        if let Err(error) = self.cast_request(ctx, request) {
            self.state.cast.failed_to_send(error);
            self.tv_not_stopped();
        }
        self.settle_local();
    }

    pub(super) fn tv_not_stopped(&mut self) {
        self.state.cast.ended = None;
        self.state.notice = Some("Could not stop the video on the TV. Use the TV's remote.".into());
    }

    /// The button of the notice about a mini player closed: plays the video on
    /// the TV again where it was, or stops one that was left playing.
    pub(crate) fn cast_ended(&mut self, ctx: &egui::Context) {
        let Some(mut ended) = self.state.cast.ended.take() else {
            return;
        };
        self.state.notice = None;
        if ended.stopped {
            if self.watching_id() != Some(&ended.video) || self.casting() {
                return;
            }
            self.state.mini_closed = false;
            self.resume_at = Some((ended.video, ended.position));
            self.state.cast.tried = Some(ended.device);
            self.cast_connect(ctx, Action::Retry, false);
        } else {
            let request = Request::End {
                device: ended.device.clone(),
                videos: vec![ended.video.clone()],
            };
            if let Err(error) = self.cast_request(ctx, request) {
                self.state.cast.failed_to_send(error);
                self.tv_not_stopped();
                return;
            }
            ended.stopped = true;
            self.state.notice = Some(ended.notice().0.into());
        }
    }

    /// The list of a TV that plays what did not come from here: Next and
    /// Previous go along it.
    pub(super) fn take_list(&mut self, list: &[String]) {
        let theirs = self.state.cast.session.as_ref().is_some_and(|session| {
            let video = session.video.as_ref();
            !session.ours && video.is_some_and(|video| list.contains(&video.id))
        });
        if !theirs || self.state.up_next.iter().map(|video| &video.id).eq(list) {
            return;
        }
        let videos: Vec<Video> = list.iter().map(|id| self.state.known_video(id)).collect();
        self.state.up_next = videos.into();
    }

    /// What became known about the video open here, and what the TV plays after
    /// one that did not come from here.
    pub(super) fn follow_details(&mut self) {
        let Some(session) = &mut self.state.cast.session else {
            return;
        };
        let (Some(open), Some(video)) = (&self.state.watching, &mut session.video) else {
            return;
        };
        if open.id == video.id && open.title != video.title {
            video.clone_from(open);
            session.status.title = Some(open.title.clone());
        }
    }
}
