//! Watch history and where each video was left.

use std::collections::HashMap;
use std::sync::Arc;

use super::{HISTORY_LIMIT, Library, Watched, take_first};
use youtfast_core::model::Video;

/// A video left within this many seconds of its start or end starts over.
pub const RESUME_MARGIN: f64 = 15.0;

impl Library {
    /// Device watch history, most recent first.
    pub fn history(&self) -> &[Watched] {
        &self.history
    }

    /// Replaces the device watch history and updates its $O(1)$ index.
    pub fn set_history(&mut self, history: Vec<Watched>) {
        self.history = Arc::new(history);
        self.reindex_watched();
    }

    /// Appends a watch entry directly (used by tests and offline fixtures).
    pub fn push_history(&mut self, watched: Watched) {
        Arc::make_mut(&mut self.history).push(watched);
        self.reindex_watched();
    }

    pub fn set_history_video_members_only(&mut self, index: usize, members_only: Option<bool>) {
        if let Some(watched) = Arc::make_mut(&mut self.history).get_mut(index) {
            watched.video.members_only = members_only;
            self.touch_history();
        }
    }

    /// Rebuilds the video-id index `watched` reads after the history
    /// changed (load, a recorded watch, a Takeout merge, a clear).
    pub(super) fn reindex_watched(&mut self) {
        // The first entry of an id is the one `resume_position` reads.
        let mut ids = HashMap::with_capacity(self.history.len());
        for watched in self.history.iter() {
            ids.entry(watched.video.id.clone())
                .or_insert(watched.position);
        }
        Arc::make_mut(&mut self.sync)
            .position_at
            .retain(|id, _| ids.contains_key(id));
        self.watched_ids = Arc::new(ids);
        self.touch_history();
    }

    /// Puts the video at the top of the history, keeping where it was left.
    pub fn record_watch(&mut self, video: Video, now: i64) {
        let sync = Arc::make_mut(&mut self.sync);
        let at = sync.record_watch_timestamp(&video.id, now);
        sync.removed_history.remove(&video.id);
        let history = Arc::make_mut(&mut self.history);
        let position = take_first(history, |watched| watched.video.id == video.id)
            .map_or(0.0, |watched| watched.position);
        history.insert(
            0,
            Watched {
                video,
                at,
                position,
            },
        );
        history.truncate(HISTORY_LIMIT);
        self.reindex_watched();
    }

    /// Whether the video is in the history.
    pub fn watched(&self, video_id: &str) -> bool {
        self.watched_ids.contains_key(video_id)
    }

    /// Where to start the video: where it was left, unless that was right at
    /// its start or end.
    pub fn resume_position(&self, video_id: &str) -> Option<f64> {
        let position = *self.watched_ids.get(video_id)?;
        (position >= RESUME_MARGIN).then_some(position)
    }

    /// Remembers where the video was left. Near its end counts as finished,
    /// so it starts over next time.
    pub fn set_position(&mut self, video_id: &str, position: f64, duration: f64) {
        if !self.watched_ids.contains_key(video_id) {
            return;
        }
        let Some(watched) = Arc::make_mut(&mut self.history)
            .iter_mut()
            .find(|watched| watched.video.id == video_id)
        else {
            return;
        };
        let finished = duration > 0.0 && position >= duration - RESUME_MARGIN;
        watched.position = if finished || !position.is_finite() {
            0.0
        } else {
            position
        };
        let watched_at = watched.at;
        Arc::make_mut(&mut self.sync).touch_position(
            video_id,
            watched_at,
            youtfast_core::util::now(),
        );
        self.sync_position(video_id);
    }

    /// The video was watched to its end: next time it starts over.
    pub fn mark_finished(&mut self, video_id: &str) {
        if !self.watched_ids.contains_key(video_id) {
            return;
        }
        if let Some(watched) = Arc::make_mut(&mut self.history)
            .iter_mut()
            .find(|watched| watched.video.id == video_id)
        {
            watched.position = 0.0;
            let watched_at = watched.at;
            Arc::make_mut(&mut self.sync).touch_position(
                video_id,
                watched_at,
                youtfast_core::util::now(),
            );
            self.sync_position(video_id);
        }
    }

    /// Copies the first history entry of this id's position into the index.
    fn sync_position(&mut self, video_id: &str) {
        if let Some(watched) = self.history.iter().find(|w| w.video.id == video_id)
            && self.watched_ids.contains_key(video_id)
            && let Some(slot) = Arc::make_mut(&mut self.watched_ids).get_mut(video_id)
        {
            *slot = watched.position;
        }
    }

    pub fn clear_history(&mut self) {
        let max_at = self.history.iter().map(|w| w.at).max();
        Arc::make_mut(&mut self.sync).bump_history_cleared(max_at, youtfast_core::util::now());
        Arc::make_mut(&mut self.history).clear();
        Arc::make_mut(&mut self.watched_ids).clear();
        self.touch_history();
    }

    /// Removes this video's watch and resume position while keeping the index in sync.
    pub fn remove_history(&mut self, id: &str) -> bool {
        let watched_at = self
            .history
            .iter()
            .find(|watched| watched.video.id == id)
            .map(|watched| watched.at);
        if watched_at.is_none() {
            self.touch_history();
            return false;
        }
        let history = Arc::make_mut(&mut self.history);
        let before = history.len();
        history.retain(|watched| watched.video.id != id);
        Arc::make_mut(&mut self.watched_ids).remove(id);
        if before != history.len() {
            Arc::make_mut(&mut self.sync).mark_history_removed(
                id,
                watched_at,
                youtfast_core::util::now(),
            );
            self.touch_history();
            true
        } else {
            self.touch_history();
            false
        }
    }

    /// A local search by title or channel; never sends watch history to YouTube.
    pub fn history_matching<'a>(&'a self, query: &str) -> impl Iterator<Item = &'a Watched> {
        let query = query.trim().to_lowercase();
        self.history.iter().filter(move |watched| {
            query.is_empty()
                || watched.video.title.to_lowercase().contains(&query)
                || watched
                    .video
                    .channel
                    .as_ref()
                    .is_some_and(|name| name.to_lowercase().contains(&query))
        })
    }
}
