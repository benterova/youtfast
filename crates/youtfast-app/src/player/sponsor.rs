//! Per-channel speed memory, autoplay and SponsorBlock segment handling.

use super::{
    Segment, SegmentAction, SponsorBehavior, SponsorCategory, SponsorTick, State, Video, muted_osd,
    skipped_osd, within_mute_segment,
};

impl State {
    /// The playback speed a newly started `video` should use:
    /// live streams stay at 1×; otherwise channel speed -> global speed -> 1.0.
    pub fn target_speed_for(&self, video: &Video) -> f64 {
        if video.live {
            return 1.0;
        }
        if let Some(channel_id) = video.channel_id.as_deref()
            && !channel_id.is_empty()
            && let Some(speed) = self.settings.channel_speed(channel_id)
        {
            return speed;
        }
        youtfast_storage::settings::sanitize_speed(self.settings.playback_speed)
    }

    /// Whether the currently watching video's channel has a remembered speed.
    pub fn remembering_channel_speed(&self) -> bool {
        self.watching
            .as_ref()
            .and_then(|video| video.channel_id.as_deref())
            .filter(|id| !id.is_empty())
            .is_some_and(|channel_id| self.settings.channel_speed(channel_id).is_some())
    }

    /// Records a user-chosen speed change (`<`/`>` or the speed menu) and
    /// returns `(speed_to_apply, settings_changed)`. Live streams do not
    /// overwrite stored speeds, and at the live edge they stay at 1×.
    pub fn record_speed(&mut self, speed: f64, live_edge: bool) -> (f64, bool) {
        if live_edge {
            return (1.0, false);
        }
        let speed = youtfast_storage::settings::sanitize_speed(speed);
        if self.watching_live() {
            return (speed, false);
        }
        if let Some(channel_id) = self
            .watching
            .as_ref()
            .and_then(|video| video.channel_id.as_deref())
            .filter(|id| !id.is_empty())
            && self.settings.channel_speed(channel_id).is_some()
        {
            self.settings
                .set_channel_speed(channel_id.to_owned(), speed);
            return (speed, true);
        }
        self.settings.playback_speed = speed;
        (speed, true)
    }

    /// Enables or disables remembering `current_speed` for the playing video's
    /// channel. Returns whether `Settings` changed.
    pub fn set_remember_channel_speed(&mut self, remember: bool, current_speed: f64) -> bool {
        if self.watching_live() {
            return false;
        }
        let Some(channel_id) = self
            .watching
            .as_ref()
            .and_then(|video| video.channel_id.as_deref())
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
        else {
            return false;
        };
        if remember {
            self.settings.set_channel_speed(channel_id, current_speed);
            true
        } else {
            self.settings.remove_channel_speed(&channel_id)
        }
    }

    /// Keep an active countdown in sync with the queue and current sources.
    /// Changes to the choice do not restart the countdown.
    pub(crate) fn refresh_autoplay(&mut self) {
        let Some((_, deadline)) = self.autoplay.take() else {
            return;
        };
        if !self.autoplay_allowed() {
            return;
        }
        self.autoplay = self.next_video().cloned().map(|video| (video, deadline));
    }

    /// Returns whether a mute toggle or volume change should explicitly unmute mpv.
    pub(crate) fn prepare_manual_unmute(&mut self, position: f64, polled_muted: bool) -> bool {
        // The mpv status snapshot may not yet reflect this frame's SponsorBlock mute.
        let owned_mute = self.sponsor_muted.take();
        if owned_mute.is_none() && !polled_muted {
            return false;
        }
        self.skipped.extend(owned_mute);
        if self.settings.sponsorblock {
            let categories = self.settings.sponsorblock_categories;
            self.skipped.extend(
                self.segments
                    .iter()
                    .enumerate()
                    .filter(|(_, segment)| {
                        segment.action == SegmentAction::Mute
                            && categories.behavior_for(&segment.category)
                                == SponsorBehavior::AutoSkip
                            && within_mute_segment(segment, position)
                    })
                    .map(|(index, _)| index),
            );
        }
        true
    }

    /// Replaces the segments for this video; returns whether mpv needs to be unmuted.
    pub(crate) fn accept_segments(&mut self, id: &str, segments: Vec<Segment>) -> bool {
        if !self.settings.sponsorblock || self.watching.as_ref().is_none_or(|video| video.id != id)
        {
            return false;
        }
        self.segments_loaded = true;
        if self.segments == segments {
            return false;
        }
        let previous_mute = self.sponsor_muted;
        self.sponsor_muted = previous_mute.and_then(|index| {
            let active = self.segments.get(index)?;
            segments.iter().position(|segment| segment == active)
        });
        self.segments = segments;
        self.skipped.clear();
        previous_mute.is_some() && self.sponsor_muted.is_none()
    }

    /// First active segment that can be skipped via the skip button (`AutoSkip` or `ManualSkip`).
    /// Turns SponsorBlock on or off. Returns whether the player must be
    /// unmuted, and the videos whose segments to load, in order: the one
    /// on the TV, then the one playing here. Live streams have none.
    pub(crate) fn set_sponsorblock(&mut self, on: bool) -> (bool, Vec<String>) {
        self.settings.sponsorblock = on;
        self.cast.sponsor_policy_changed();
        let mut load = Vec::new();
        if on
            && let Some(session) = &self.cast.session
            && let Some(video) = &session.video
            && !video.live
        {
            load.push(video.id.clone());
        }
        let mut unmute = false;
        if !on {
            unmute = self.sponsor_muted.take().is_some();
            self.segments.clear();
            self.segments_loaded = false;
            self.skipped.clear();
            for snapshot in self.video_tabs.contexts_mut() {
                snapshot.watch.segments.clear();
                snapshot.watch.skipped.clear();
                snapshot.watch.segments_loaded = false;
            }
        } else if let Some(video) = &self.watching
            && !video.live
        {
            load.push(video.id.clone());
        }
        (unmute, load)
    }

    /// Sets what a category's segments do. Returns whether the player must
    /// be unmuted: the segment muting it now stops being auto-skipped.
    pub(crate) fn set_sponsor_category(
        &mut self,
        category: SponsorCategory,
        behavior: SponsorBehavior,
    ) -> bool {
        if self
            .settings
            .sponsorblock_categories
            .behavior_for(category.as_str())
            != behavior
        {
            self.cast.sponsor_policy_changed();
        }
        self.settings
            .sponsorblock_categories
            .set(category, behavior);
        behavior != SponsorBehavior::AutoSkip
            && self.sponsor_muted.is_some_and(|index| {
                self.segments
                    .get(index)
                    .is_some_and(|segment| segment.category == category.as_str())
            })
            && self.sponsor_muted.take().is_some()
    }

    /// The skip button at `position`: marks the segment playing skipped.
    /// Returns where to seek, and whether the player must be unmuted
    /// because the mute it holds does not reach past the skip.
    pub(crate) fn skip_segment_at(&mut self, position: f64) -> Option<(f64, bool)> {
        let index = self.current_skippable_segment(position)?;
        let end = self.segments[index].end;
        self.skipped.insert(index);
        let unmute = self.sponsor_muted.is_some_and(|muted_index| {
            muted_index == index
                || self
                    .segments
                    .get(muted_index)
                    .is_none_or(|segment| !within_mute_segment(segment, end))
        }) && self.sponsor_muted.take().is_some();
        Some((end, unmute))
    }

    pub(crate) fn current_skippable_segment(&self, position: f64) -> Option<usize> {
        self.segments.iter().position(|segment| {
            matches!(
                self.settings
                    .sponsorblock_categories
                    .behavior_for(&segment.category),
                SponsorBehavior::AutoSkip | SponsorBehavior::ManualSkip
            ) && position >= segment.start
                && position < segment.end - 0.3
        })
    }

    /// Advances SponsorBlock's auto-skip and auto-mute state for the current playback position.
    pub(crate) fn tick_sponsorblock(
        &mut self,
        paused: bool,
        seekable: bool,
        muted: bool,
        position: f64,
    ) -> SponsorTick {
        let mut tick = SponsorTick::default();
        if let Some(muted_index) = self.sponsor_muted {
            let still_active = self.settings.sponsorblock
                && self.segments.get(muted_index).is_some_and(|segment| {
                    self.settings
                        .sponsorblock_categories
                        .behavior_for(&segment.category)
                        == SponsorBehavior::AutoSkip
                        && segment.action == SegmentAction::Mute
                        && within_mute_segment(segment, position)
                });
            if !still_active {
                self.sponsor_muted = None;
                tick.set_muted = Some(false);
            }
        }
        if !self.settings.sponsorblock || paused || !seekable {
            return tick;
        }
        if let Some((index, segment)) = self.segments.iter().enumerate().find(|(index, segment)| {
            !self.skipped.contains(index)
                && self
                    .settings
                    .sponsorblock_categories
                    .behavior_for(&segment.category)
                    == SponsorBehavior::AutoSkip
                && segment.action == SegmentAction::Skip
                && position >= segment.start
                && position < segment.end - 0.3
        }) {
            self.skipped.insert(index);
            if self
                .sponsor_muted
                .is_some_and(|index| !within_mute_segment(&self.segments[index], segment.end))
            {
                self.sponsor_muted = None;
                tick.set_muted = Some(false);
            }
            tick.seek_to = Some(segment.end);
            tick.osd = Some(skipped_osd(&segment.category));
            return tick;
        }
        if self.sponsor_muted.is_none()
            && let Some((index, segment)) =
                self.segments.iter().enumerate().find(|(index, segment)| {
                    !self.skipped.contains(index)
                        && self
                            .settings
                            .sponsorblock_categories
                            .behavior_for(&segment.category)
                            == SponsorBehavior::AutoSkip
                        && segment.action == SegmentAction::Mute
                        && within_mute_segment(segment, position)
                })
        {
            let already_user_muted = muted && tick.set_muted != Some(false);
            if already_user_muted {
                self.skipped.insert(index);
            } else {
                self.sponsor_muted = Some(index);
                tick.set_muted = Some(true);
                tick.osd = Some(muted_osd(&segment.category));
            }
        }
        tick
    }
}
