//! What YouTFast keeps on this computer, with or without an account:
//! subscriptions, watch history (with where each video was left), and
//! Watch later. One JSON file, written atomically off the interface thread.

mod device_sync;
mod filters;
mod history;
mod import;
mod merge;
mod playlists;
mod serialization;
mod subscriptions;
mod watch_later;

#[cfg(test)]
mod playlist_tests;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::sync::SyncMetadata;
use serialization::RawLibrary;
use youtfast_core::model::{AccountSource, Channel, Video};

pub use history::RESUME_MARGIN;
pub use playlists::DevicePlaylist;

/// History keeps the most recent this many videos.
pub(crate) const HISTORY_LIMIT: usize = 1000;
/// Maximum number of hidden video ids kept in the local library.
pub const HIDDEN_VIDEOS_LIMIT: usize = 5_000;
/// Maximum number of blocked channels kept in the local library.
pub const BLOCKED_CHANNELS_LIMIT: usize = 1_000;
/// Maximum number of device-local playlists kept in `library.json`.
pub const PLAYLISTS_LIMIT: usize = 200;
/// Maximum number of videos kept in a single device-local playlist.
pub const PLAYLIST_VIDEOS_LIMIT: usize = 5_000;
/// Prefix distinguishing device-local playlist IDs from YouTube playlist IDs.
const LOCAL_PLAYLIST_PREFIX: &str = "local-";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "RawLibrary")]
pub struct Library {
    subscriptions: Arc<Vec<Channel>>,
    /// Most recent first.
    history: Arc<Vec<Watched>>,
    /// Most recently added first.
    watch_later: Arc<Vec<Video>>,
    /// Copy-on-write so snapshots share the collection and its unchanged playlists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    playlists: Arc<Vec<Arc<DevicePlaylist>>>,
    /// The YouTube accounts signed in here, named. The sessions
    /// themselves are in the credential store, one entry per id.
    pub accounts: Vec<Account>,
    /// Highest account id ever reserved by this device, including failed sign-ins.
    last_account_id: u32,
    /// The account the app is signed in as, if any.
    pub active_account: Option<u32>,
    /// Unix seconds when the user last opened Notifications; uploads
    /// newer than it are "new".
    pub alerts_seen_at: Option<i64>,
    /// Unix seconds of the newest upload already shown as a desktop
    /// notification.
    pub alerts_notified_at: Option<i64>,
    /// Video ids hidden via "Not interested", oldest first, bounded to
    /// [`HIDDEN_VIDEOS_LIMIT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden_videos: Arc<Vec<String>>,
    /// Channels blocked via "Don't recommend channel", oldest first, bounded
    /// to [`BLOCKED_CHANNELS_LIMIT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocked_channels: Arc<Vec<Channel>>,
    /// Per-item modification timestamps and tombstones for device sync.
    #[serde(default, skip_serializing_if = "SyncMetadata::is_empty")]
    pub(crate) sync: Arc<SyncMetadata>,
    /// Whether loading assigned fresh IDs that must be saved before syncing.
    #[serde(skip)]
    migrated_playlist_ids: bool,
    /// The single account older files carried; folded into `accounts` on
    /// load, then never written again.
    #[serde(skip_serializing)]
    pub account: Option<AccountSource>,
    /// The history's video ids with where each was left, for `watched` and
    /// `resume_position` without scanning it. Kept by `reindex_watched` and
    /// the position setters; rebuilt on load, never written.
    #[serde(skip)]
    watched_ids: Arc<HashMap<String, f64>>,
    /// Changes whenever the history's rows or their titles change (not their
    /// resume positions), so views can cache what they derive from it.
    /// Unique across libraries; 0 until the first change.
    #[serde(skip)]
    history_stamp: u64,
    #[serde(skip)]
    subscriptions_stamp: u64,
    #[serde(skip)]
    watch_later_stamp: u64,
    #[serde(skip)]
    playlists_stamp: u64,
    #[serde(skip)]
    filters_stamp: u64,
    /// In-memory index of `subscriptions` for O(1) `is_subscribed` lookups.
    #[serde(skip)]
    subscribed_ids: Arc<HashSet<String>>,
    /// In-memory index of `watch_later` for O(1) `in_watch_later` lookups.
    #[serde(skip)]
    watch_later_ids: Arc<HashSet<String>>,
    /// In-memory index of `hidden_videos` for O(1) lookups.
    #[serde(skip)]
    hidden_ids: Arc<HashSet<String>>,
    /// In-memory index of `blocked_channels` for O(1) lookups.
    #[serde(skip)]
    blocked_ids: Arc<HashSet<String>>,
}

/// Hands out monotonic library change stamps.
static LIBRARY_STAMPS: AtomicU64 = AtomicU64::new(1);

/// A named YouTube account; how its session was read is its `source`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// This library's own number: the keyring key and the active marker.
    pub id: u32,
    pub name: String,
    pub source: AccountSource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watched {
    pub video: Video,
    /// Unix seconds.
    pub at: i64,
    /// Where it was left, in seconds; zero once finished.
    #[serde(default)]
    pub position: f64,
}

/// An imported watch entry, whose source may not supply resume data.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ImportedWatch {
    pub video: Video,
    pub at: i64,
    /// `Some(0.0)` means finished; `None` means no resume data was provided.
    #[serde(default)]
    pub position: Option<f64>,
}

/// What a Google Takeout or library backup file brought.
#[derive(Debug, Default, PartialEq)]
pub struct Import {
    pub subscriptions: Vec<Channel>,
    pub history: Vec<ImportedWatch>,
    pub watch_later: Vec<Video>,
    pub playlists: Vec<DevicePlaylist>,
}

impl Library {
    /// Reserves a new local keyring identity. The caller must save before using it.
    pub fn reserve_account_id(&mut self) -> Option<u32> {
        let largest_existing = self
            .accounts
            .iter()
            .map(|account| account.id)
            .max()
            .unwrap_or(0);
        let id = self.last_account_id.max(largest_existing).checked_add(1)?;
        self.last_account_id = id;
        Some(id)
    }

    /// Reads the library. A missing file is an empty library; an unreadable
    /// one is moved aside rather than overwritten by the next save.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let mut library: Library = crate::paths::load_json(path, "library")?;
        // Older files' single `account` becomes account 1.
        if library.accounts.is_empty()
            && let Some(source) = library.account.take()
        {
            library.accounts.push(Account {
                id: 1,
                name: "My account".to_owned(),
                source,
            });
            library.active_account = Some(1);
            library.last_account_id = library.last_account_id.max(1);
        }
        if library.migrated_playlist_ids {
            // Persist the assigned identities before a peer can see them;
            // a crash before the first background save must not create copies.
            library.save(path)?;
            library.migrated_playlist_ids = false;
        }
        Ok(library)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::paths::save_json(path, self)
    }

    /// The account with this id.
    pub fn account(&self, id: u32) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    /// The account with this id, to change.
    pub fn account_mut(&mut self, id: u32) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|account| account.id == id)
    }

    /// Whether `name` is already an account's; the add form refuses it.
    pub fn account_name_taken(&self, name: &str) -> bool {
        self.accounts.iter().any(|account| account.name == name)
    }

    fn touch_history(&mut self) {
        self.history_stamp = LIBRARY_STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    fn touch_subscriptions(&mut self) {
        self.subscriptions_stamp = LIBRARY_STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    fn touch_watch_later(&mut self) {
        self.watch_later_stamp = LIBRARY_STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    fn touch_playlists(&mut self) {
        self.playlists_stamp = LIBRARY_STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    fn touch_filters(&mut self) {
        self.filters_stamp = LIBRARY_STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    /// Changes whenever the history's rows or their titles do; see the field.
    pub fn history_stamp(&self) -> u64 {
        self.history_stamp
    }

    pub fn subscriptions_stamp(&self) -> u64 {
        self.subscriptions_stamp
    }

    pub fn watch_later_stamp(&self) -> u64 {
        self.watch_later_stamp
    }

    pub fn playlists_stamp(&self) -> u64 {
        self.playlists_stamp
    }

    pub fn filters_stamp(&self) -> u64 {
        self.filters_stamp
    }

    /// Replaces what the library knows about a video (its title once a
    /// video opened from a link has loaded, for example).
    pub fn update_video(&mut self, video: &Video) {
        if self.watched_ids.contains_key(&video.id) {
            let mut changed = false;
            for watched in Arc::make_mut(&mut self.history) {
                if watched.video.id == video.id {
                    watched.video = video.clone();
                    changed = true;
                }
            }
            if changed {
                self.touch_history();
            }
        }
        if self.watch_later_ids.contains(&video.id) {
            let mut changed = false;
            for later in Arc::make_mut(&mut self.watch_later) {
                if later.id == video.id {
                    *later = video.clone();
                    changed = true;
                }
            }
            if changed {
                self.touch_watch_later();
            }
        }
        let mut playlists_changed = false;
        for index in 0..self.playlists.len() {
            if self.playlists[index].contains_video(&video.id)
                && let Some(row) = self.playlists[index]
                    .videos
                    .iter()
                    .position(|entry| entry.id == video.id && entry != video)
            {
                self.playlist_mut(index).videos[row] = video.clone();
                playlists_changed = true;
            }
        }
        if playlists_changed {
            self.touch_playlists();
        }
    }
}

/// Removes and returns the first item of `list` that `matches` accepts.
fn take_first<T>(list: &mut Vec<T>, matches: impl FnMut(&T) -> bool) -> Option<T> {
    let index = list.iter().position(matches)?;
    Some(list.remove(index))
}
