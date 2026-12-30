//! The choices kept between runs: video quality and volume. One JSON file,
//! written atomically off the interface thread.

mod downloads;
mod playback;
mod recommendations;
mod sidebar;
mod sync;
mod theme;

#[cfg(test)]
mod recommendation_tests;
#[cfg(test)]
mod tests;

use std::path::Path;

use serde::{Deserialize, Serialize};

use youtfast_appearance::theme::CustomTheme;
use youtfast_core::model::{Quality, SponsorCategories};

pub use downloads::DownloadSettings;
pub use playback::{
    ChannelSpeed, MAX_CHANNEL_SPEEDS, MAX_SPEED, MIN_SPEED, PlaybackBuffer, sanitize_speed,
};
pub use recommendations::{
    RecommendationChannels, RecommendationDuration, RecommendationPriority, RecommendationTopic,
    Recommendations, recommendation_terms,
};
pub use sidebar::{SidebarButton, SidebarEntry, default_sidebar, sanitize_sidebar};
pub use sync::{DeviceSync, HistorySync, clamp_alerts_every};
pub use theme::ThemeChoice;

use playback::{default_playback_speed, read_channel_speeds, read_playback_speed};
use sidebar::read_sidebar;
use sync::default_alerts_every;

fn on() -> bool {
    true
}

fn default_volume() -> f64 {
    100.0
}

fn default_caption_scale() -> f64 {
    1.0
}

fn truncate_chars(input: &str, max_chars: usize) -> &str {
    input
        .char_indices()
        .nth(max_chars)
        .map_or(input, |(end, _)| &input[..end])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub downloads: DownloadSettings,
    #[serde(default)]
    pub recommendations: Recommendations,
    #[serde(default)]
    pub device_sync: DeviceSync,
    /// The interface language; older settings start in English too.
    #[serde(default)]
    pub language: youtfast_i18n::Locale,
    /// The face that draws the interface; older settings use the system's.
    #[serde(default)]
    pub interface_font: youtfast_appearance::theme::InterfaceFont,
    /// Visual style, surfaces and transition language of the interface.
    #[serde(default)]
    pub interface_style: youtfast_appearance::theme::InterfaceStyle,
    /// Applies only while signed in; older files keep separate histories.
    #[serde(default)]
    pub history_sync: HistorySync,
    /// How much video mpv keeps buffered in memory; defaults to Standard
    /// (up to 60s ahead, capped at 150 MiB ahead and 50 MiB behind).
    #[serde(default)]
    pub playback_buffer: PlaybackBuffer,
    /// The most a video may stream at.
    #[serde(default)]
    pub quality: Quality,
    /// Ask for up to 60 frames a second; off keeps to 30.
    #[serde(default = "on")]
    pub smooth: bool,
    /// mpv's volume, 0 to 100.
    #[serde(default = "default_volume")]
    pub volume: f64,
    /// Global playback speed, 0.25 to 2.0; older settings start at 1.0.
    #[serde(
        default = "default_playback_speed",
        deserialize_with = "read_playback_speed"
    )]
    pub playback_speed: f64,
    /// Per-channel playback speeds, oldest first, bounded to [`MAX_CHANNEL_SPEEDS`].
    #[serde(
        default,
        deserialize_with = "read_channel_speeds",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub channel_speeds: Vec<ChannelSpeed>,
    #[serde(default)]
    pub theme: ThemeChoice,
    /// The last palette the selected file gave, so start-up draws it before
    /// the scan finishes (and while the file is gone).
    #[serde(
        default,
        deserialize_with = "fastframe_theme::read_cached_theme",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_theme_cache: Option<CustomTheme>,
    /// The desktop's last palette (Omarchy), so Automatic survives a
    /// restart and the desktop's theme being unreadable.
    #[serde(
        default,
        deserialize_with = "fastframe_theme::read_cached_theme",
        skip_serializing_if = "Option::is_none"
    )]
    pub system_theme_cache: Option<CustomTheme>,
    /// Check the subscriptions for new uploads on a timer.
    #[serde(default = "on")]
    pub alerts: bool,
    /// Put the new uploads on the desktop too.
    #[serde(default = "on")]
    pub desktop_notifications: bool,
    /// How often, in minutes: 5, 15, 30 or 60 (the nearest wins).
    #[serde(default = "default_alerts_every")]
    pub alerts_every_minutes: u32,
    /// The watch page's theater mode: the video across the window, the
    /// rest under it.
    #[serde(default)]
    pub theater: bool,
    /// The live chat is open beside a live stream.
    #[serde(default = "on")]
    pub live_chat: bool,
    /// Show the mini player when the watch page's video scrolls out of view.
    #[serde(default)]
    pub scroll_miniplayer: bool,
    /// The sidebar collapsed to its rail of keys and avatars.
    #[serde(default)]
    pub sidebar_collapsed: bool,
    /// The sidebar's buttons in the order drawn, each shown or hidden. A
    /// saved list is read through [`sanitize_sidebar`], so it is complete.
    #[serde(default = "default_sidebar", deserialize_with = "read_sidebar")]
    pub sidebar: Vec<SidebarEntry>,
    /// At a video's end, the next one (the queue's, Up next's, then the
    /// first related) plays after a short countdown.
    #[serde(default = "on")]
    pub autoplay: bool,
    /// The captions' language ("en", "pt-BR"), or `None` while they are
    /// off. A video without that language shows none.
    #[serde(default)]
    pub captions: Option<String>,
    #[serde(default = "default_caption_scale")]
    pub caption_scale: f64,
    #[serde(default)]
    pub caption_background: bool,
    /// Skip sponsored segments through SponsorBlock (sponsor.ajay.app),
    /// asked by a prefix of the id's hash so the video is not named.
    #[serde(default)]
    pub sponsorblock: bool,
    /// Per-category SponsorBlock behaviors.
    #[serde(default)]
    pub sponsorblock_categories: SponsorCategories,
    /// Replace clickbait titles with community titles through DeArrow
    /// (sponsor.ajay.app), asked by a prefix of the id's hash so the video
    /// is not named. Off by default.
    #[serde(default)]
    pub dearrow_titles: bool,
    /// Replace thumbnails with community thumbnails through DeArrow
    /// (dearrow-thumb.ajay.app). Sends the video ID to DeArrow's thumbnail
    /// server; off by default.
    #[serde(default)]
    pub dearrow_thumbnails: bool,
    /// Check for new YouTFast releases and show a system notification when
    /// an update is available.
    #[serde(default = "on")]
    pub update_notifications: bool,
    /// Automatically download and install minor and patch updates in the
    /// background; major versions still require manual confirmation.
    #[serde(default)]
    pub auto_update: bool,
    /// The release version most recently notified on the desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_notified_version: Option<String>,
    /// The version most recently installed by the built-in updater, kept so
    /// its changelog stays visible after restarting into the new release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated_version: Option<String>,
    /// The changelog notes of `last_updated_version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated_changelog: Option<String>,
    /// Hide watched videos on Home and Subscriptions.
    #[serde(default)]
    pub hide_watched: bool,
    /// The TVs linked with a code, so that a code is typed once. They stay on
    /// this device: whoever has a screen's id can play videos on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_tvs: Vec<LinkedTv>,
}

/// A TV linked with the code its YouTube app shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedTv {
    pub screen: String,
    pub name: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            downloads: DownloadSettings::default(),
            device_sync: DeviceSync::default(),
            recommendations: Recommendations::default(),
            language: youtfast_i18n::Locale::default(),
            interface_font: youtfast_appearance::theme::InterfaceFont::default(),
            interface_style: youtfast_appearance::theme::InterfaceStyle::default(),
            history_sync: HistorySync::default(),
            playback_buffer: PlaybackBuffer::default(),
            quality: Quality::default(),
            smooth: on(),
            volume: default_volume(),
            playback_speed: default_playback_speed(),
            channel_speeds: Vec::new(),
            theme: ThemeChoice::default(),
            custom_theme_cache: None,
            system_theme_cache: None,
            alerts: on(),
            desktop_notifications: on(),
            alerts_every_minutes: default_alerts_every(),
            theater: false,
            live_chat: true,
            scroll_miniplayer: false,
            sidebar_collapsed: false,
            sidebar: default_sidebar(),
            autoplay: on(),
            captions: None,
            caption_scale: 1.0,
            caption_background: false,
            sponsorblock: false,
            sponsorblock_categories: SponsorCategories::default(),
            dearrow_titles: false,
            dearrow_thumbnails: false,
            update_notifications: on(),
            auto_update: false,
            last_notified_version: None,
            last_updated_version: None,
            last_updated_changelog: None,
            hide_watched: false,
            linked_tvs: Vec::new(),
        }
    }
}

impl Settings {
    /// Reads the settings. A missing file is the defaults; an unreadable
    /// one is moved aside rather than overwritten by the next save.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let mut settings: Self = crate::paths::load_json(path, "settings")?;
        settings.downloads.sanitize();
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::paths::save_json(path, self)
    }

    /// The remembered speed for `channel_id`, if any.
    pub fn channel_speed(&self, channel_id: &str) -> Option<f64> {
        self.channel_speeds
            .iter()
            .rev()
            .find(|entry| entry.channel_id == channel_id)
            .map(|entry| sanitize_speed(entry.speed))
    }

    /// Stores `speed` for `channel_id`, moving it to most recent and keeping
    /// at most [`MAX_CHANNEL_SPEEDS`] entries (dropping the oldest).
    pub fn set_channel_speed(&mut self, channel_id: String, speed: f64) {
        if channel_id.is_empty() {
            return;
        }
        let speed = sanitize_speed(speed);
        self.channel_speeds
            .retain(|entry| entry.channel_id != channel_id);
        self.channel_speeds.push(ChannelSpeed { channel_id, speed });
        if self.channel_speeds.len() > MAX_CHANNEL_SPEEDS {
            let excess = self.channel_speeds.len() - MAX_CHANNEL_SPEEDS;
            self.channel_speeds.drain(..excess);
        }
    }

    /// Removes any remembered speed for `channel_id`. Returns whether an entry
    /// was removed.
    pub fn remove_channel_speed(&mut self, channel_id: &str) -> bool {
        let before = self.channel_speeds.len();
        self.channel_speeds
            .retain(|entry| entry.channel_id != channel_id);
        self.channel_speeds.len() != before
    }
}
