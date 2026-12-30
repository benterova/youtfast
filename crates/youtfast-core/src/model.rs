//! The app's own types. Views see these, never yt-dlp's JSON, InnerTube's
//! types or mpv's.

use serde::{Deserialize, Serialize};

mod sponsor;

pub use sponsor::{Segment, SegmentAction, SponsorBehavior, SponsorCategories, SponsorCategory};

/// A video as a search result, a feed entry, or the one being watched.
/// Also what the library stores, so new fields need `#[serde(default)]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Video {
    /// YouTube's 11-character id.
    pub id: String,
    /// Empty for a video opened from a link, until mpv reports the title.
    pub title: String,
    #[serde(default)]
    pub channel: Option<String>,
    /// The channel's `UC…` id, which its page and subscribing need.
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub channel_avatar: Option<String>,
    /// Seconds; `None` for live streams and when unknown (RSS has none).
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub views: Option<u64>,
    #[serde(default)]
    pub live: bool,
    /// Behind a channel membership ("Members only" on YouTube).
    /// `None` when the source does not report membership status (links, RSS,
    /// yt-dlp, Shorts, older library files); `Some(false)` when confirmed public.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members_only: Option<bool>,
    /// When it was published, in Unix seconds, for ordering a feed.
    #[serde(default)]
    pub published_at: Option<i64>,
    /// YouTube's own wording ("2 days ago"), when it gave one.
    #[serde(default)]
    pub published: Option<String>,
    /// A Shorts-tab item (vertical, under a minute).
    #[serde(default)]
    pub short: bool,
}

impl Video {
    /// A video known only by its id, as from a pasted link.
    pub fn from_id(id: String) -> Self {
        Self {
            id,
            title: String::new(),
            channel: None,
            channel_id: None,
            channel_avatar: None,
            duration: None,
            views: None,
            live: false,
            members_only: None,
            published_at: None,
            published: None,
            short: false,
        }
    }

    /// Whether YouTube marked this video as members-only.
    pub fn is_members_only(&self) -> bool {
        self.members_only == Some(true)
    }

    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.id)
    }

    /// The 320x180 thumbnail every video has.
    pub fn thumbnail(&self) -> String {
        const HEAD: &str = "https://i.ytimg.com/vi/";
        const TAIL: &str = "/mqdefault.jpg";
        let mut url = String::with_capacity(HEAD.len() + self.id.len() + TAIL.len());
        url.push_str(HEAD);
        url.push_str(&self.id);
        url.push_str(TAIL);
        url
    }

    /// Fills what this one lacks from `other`, the same video described by
    /// another source (yt-dlp's answer for a video opened from a link).
    pub fn complete_from(&mut self, other: &Video) {
        if self.title.is_empty() {
            self.title.clone_from(&other.title);
        }
        // An empty name or id, as older versions stored (`YT-12`), is an unknown one.
        let known = |field: &mut Option<String>, other: &Option<String>| {
            *field = field
                .take()
                .filter(|text| !text.is_empty())
                .or_else(|| other.clone());
        };
        known(&mut self.channel, &other.channel);
        known(&mut self.channel_id, &other.channel_id);
        self.channel_avatar = self
            .channel_avatar
            .take()
            .or_else(|| other.channel_avatar.clone());
        self.duration = self.duration.or(other.duration);
        self.views = self.views.or(other.views);
        self.members_only = self.members_only.or(other.members_only);
        self.published_at = self.published_at.or(other.published_at);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    /// YouTube's `UC…` id.
    pub id: String,
    pub name: String,
    /// The avatar's URL, when the source had one.
    #[serde(default)]
    pub avatar: Option<String>,
}

/// Extra channel metadata learned in memory from InnerTube responses.
///
/// Kept outside [`Channel`] so stored subscriptions and Takeout merges stay
/// compact while the Subscriptions and search views can render richer cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelMeta {
    pub handle: Option<String>,
    pub subscribers: Option<u64>,
    pub videos: Option<u64>,
    pub description: Option<String>,
    pub verified: bool,
}

impl ChannelMeta {
    /// Merges newly parsed metadata into `self` without erasing richer
    /// fields learned from channel pages or search results.
    pub fn merge_from(&mut self, incoming: Self) {
        if incoming.handle.is_some() {
            self.handle = incoming.handle;
        }
        if incoming.subscribers.is_some() {
            self.subscribers = incoming.subscribers;
        }
        if incoming.videos.is_some() {
            self.videos = incoming.videos;
        }
        if incoming
            .description
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty())
        {
            self.description = incoming.description;
        }
        self.verified |= incoming.verified;
    }

    pub fn is_empty(&self) -> bool {
        self.handle.is_none()
            && self.subscribers.is_none()
            && self.videos.is_none()
            && self.description.is_none()
            && !self.verified
    }
}

/// Sort order for the Subscriptions grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubscriptionSort {
    #[default]
    Name,
    Recent,
    Watched,
}

impl SubscriptionSort {
    pub const ALL: [Self; 3] = [Self::Name, Self::Recent, Self::Watched];
}

#[cfg(test)]
mod channel_meta_tests {
    use super::ChannelMeta;

    #[test]
    fn channel_meta_merge_preserves_existing_fields_when_incoming_is_sparse() {
        let mut meta = ChannelMeta {
            handle: Some("@Computerphile".into()),
            subscribers: Some(2_640_000),
            videos: Some(850),
            description: Some("Videos about computers and stuff.".into()),
            verified: true,
        };
        meta.merge_from(ChannelMeta {
            handle: None,
            subscribers: Some(2_650_000),
            videos: None,
            description: Some("   ".into()),
            verified: false,
        });
        assert_eq!(meta.handle.as_deref(), Some("@Computerphile"));
        assert_eq!(meta.subscribers, Some(2_650_000));
        assert_eq!(meta.videos, Some(850));
        assert_eq!(
            meta.description.as_deref(),
            Some("Videos about computers and stuff.")
        );
        assert!(meta.verified);
    }
}

/// A playlist in the account's library.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub channel: Option<String>,
    pub videos: Option<u64>,
}

/// A single value being fetched, like [`Listing`] for a non-vec.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Fetch<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Fetch<T> {
    /// The value when it is here.
    pub fn ready(&self) -> Option<&T> {
        match self {
            Fetch::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// A piece of a description or a comment: text, or a link that does
/// something inside the app or in the browser.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    /// A web link, opened in the browser.
    Link {
        text: String,
        url: String,
    },
    /// A `12:34` timestamp in the video being watched.
    Seek {
        text: String,
        seconds: u32,
    },
    /// A link to another video.
    Video {
        text: String,
        id: String,
    },
    /// A link to a channel.
    Channel {
        text: String,
        id: String,
    },
}

impl Span {
    /// What the span shows on screen.
    pub fn text(&self) -> &str {
        match self {
            Span::Text(text)
            | Span::Link { text, .. }
            | Span::Seek { text, .. }
            | Span::Video { text, .. }
            | Span::Channel { text, .. } => text,
        }
    }
}

/// A chapter of the video: `[00:00] Intro`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub name: String,
    /// Where it starts, in seconds.
    pub seconds: u32,
}

/// What the watch page knows about the video being watched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub id: String,
    pub title: String,
    pub channel: Channel,
    /// The channel's subscriber count.
    pub subscribers: Option<u64>,
    pub views: u64,
    /// Hidden by the creator when `None`.
    pub likes: Option<u32>,
    /// YouTube's wording ("Aug 2, 2013").
    pub published: Option<String>,
    /// "2026-10-04", parsed from the date.
    pub published_date: Option<String>,
    pub live: bool,
    /// Behind a channel membership ("Members only" on YouTube); `None` when
    /// the watch page omitted primary video metadata.
    pub members_only: Option<bool>,
    pub description: Vec<Span>,
    pub chapters: Vec<Chapter>,
    /// The recommended videos.
    pub related: Vec<Video>,
    /// The first comments page's continuation token.
    pub comments_token: Option<String>,
    /// How many comments YouTube reports.
    pub comment_count: Option<u64>,
    /// Needed to fetch comments.
    pub visitor_data: Option<String>,
    pub chat: crate::chat::ChatOffer,
}

/// A comment on the video, or a reply to one.
#[derive(Clone, Debug, PartialEq)]
pub struct CommentRow {
    pub id: String,
    pub author: Option<String>,
    /// The author's channel id, to open their page.
    pub author_id: Option<String>,
    /// The author's avatar, small.
    pub author_avatar: Option<String>,
    pub text: Vec<Span>,
    /// Image or animated GIF attached by the commenter.
    pub image: Option<String>,
    /// YouTube's wording ("3 days ago").
    pub published: String,
    pub likes: Option<u32>,
    pub replies: u32,
    /// The replies page's continuation token.
    pub replies_token: Option<String>,
    pub pinned: bool,
    /// Written by the channel's owner.
    pub by_owner: bool,
    /// Hearted by the channel's owner.
    pub hearted: bool,
}

/// The account's rating of a video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rating {
    #[default]
    None,
    Like,
    Dislike,
}

/// A playlist of the account in the watch page's save menu, and whether
/// it holds the video.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveTarget {
    /// `WL` for Watch later.
    pub id: String,
    pub name: String,
    pub saved: bool,
}

/// The tab a channel page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChannelTab {
    #[default]
    Videos,
    Shorts,
    Live,
    Playlists,
    About,
    /// The channel's own search; the text is the query.
    Search(String),
}

/// What a channel page's header shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelHeader {
    pub id: String,
    pub name: String,
    /// `@handle`
    pub handle: Option<String>,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub subscribers: Option<u64>,
    pub videos: Option<u64>,
    /// Whether the channel has a Shorts tab.
    pub has_shorts: bool,
    /// Whether the channel has a Live tab.
    pub has_live: bool,
}

/// The channel's About tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelAbout {
    pub url: String,
    pub description: String,
    /// `(title, url)` links to elsewhere.
    pub links: Vec<(String, String)>,
    pub views: Option<u64>,
    /// "2013-08-02".
    pub created: Option<String>,
    pub country: Option<String>,
    pub subscribers: Option<u64>,
    pub videos: Option<u64>,
}

/// A line of history: the video, and when it was watched in words
/// ("Today", "Yesterday", "3 days ago").
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryRow {
    pub video: Video,
    pub when: Option<String>,
    /// Where YouTube says it was left, in seconds; zero once watched to its
    /// end, `None` when the page does not say.
    pub left: Option<f64>,
}

/// Something loaded from the network, as a view shows it.
#[derive(Clone, Debug, Default)]
pub enum Listing<T> {
    #[default]
    Idle,
    Loading,
    Ready(Vec<T>),
    Failed(String),
}

impl<T> Listing<T> {
    pub fn items(&self) -> &[T] {
        match self {
            Listing::Ready(items) => items,
            _ => &[],
        }
    }

    /// The loaded items mutably, to append a continuation.
    pub fn items_mut(&mut self) -> &mut Vec<T> {
        if !matches!(self, Listing::Ready(_)) {
            *self = Listing::Ready(Vec::new());
        }
        match self {
            Listing::Ready(items) => items,
            _ => unreachable!(),
        }
    }
}

/// Search results.
pub type Results = Listing<Video>;

/// How the account was signed in. Not a secret: the cookies themselves
/// live in the credential store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountSource {
    /// A cookies.txt file the user exported.
    File,
    /// The YouTube login of this browser ("chromium", "firefox"), read again
    /// whenever the copy the app holds expires.
    Browser(String),
}

impl AccountSource {
    pub fn label(&self) -> String {
        match self {
            AccountSource::File => "a cookies.txt file".to_owned(),
            AccountSource::Browser(browser) => browser_label(browser),
        }
    }
}

/// The browsers yt-dlp reads cookies from, by its names for them.
pub const BROWSERS: [&str; 7] = [
    "chromium", "chrome", "brave", "firefox", "vivaldi", "edge", "opera",
];

pub fn browser_label(spec: &str) -> String {
    let (browser, profile) = match spec.split_once(':') {
        Some((browser, profile)) => (browser, Some(profile)),
        None => (spec, None),
    };
    let name = match browser {
        "chromium" => "Chromium",
        "chrome" => "Google Chrome",
        "brave" => "Brave",
        "firefox" => "Firefox",
        "vivaldi" => "Vivaldi",
        "edge" => "Microsoft Edge",
        "opera" => "Opera",
        other => other,
    };
    // A profile given as a whole path shows as its folder.
    match profile.map(|profile| profile.rsplit('/').next().unwrap_or(profile)) {
        Some(profile) => format!("{name} ({profile})"),
        None => name.to_owned(),
    }
}

/// Where a page that exists both ways takes its list from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The signed-in YouTube account.
    #[default]
    Account,
    /// What this app keeps on this computer.
    Device,
}

/// Home's chips: which of the feed's videos it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FeedFilter {
    /// Recommendations rather than the subscriptions' uploads: the
    /// account's own, or made from the history here (`State::for_you`).
    #[default]
    ForYou,
    All,
    /// Published since local midnight.
    Today,
    /// Not in this computer's history.
    Unwatched,
    Live,
}

impl FeedFilter {
    pub const ALL: [FeedFilter; 5] = [
        FeedFilter::ForYou,
        FeedFilter::All,
        FeedFilter::Today,
        FeedFilter::Unwatched,
        FeedFilter::Live,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ForYou => "For you",
            Self::All => "All",
            Self::Today => "Today",
            Self::Unwatched => "Unwatched",
            Self::Live => "Live",
        }
    }

    /// Whether the video passes; `watched` says whether it is in the
    /// history.
    pub fn keeps(self, video: &Video, watched: bool, today: &crate::util::Today) -> bool {
        match self {
            FeedFilter::ForYou | FeedFilter::All => true,
            FeedFilter::Today => today.bucket(video.published_at) == crate::util::AgeBucket::Today,
            FeedFilter::Unwatched => !watched,
            FeedFilter::Live => video.live,
        }
    }
}

/// The most a video may stream at. Remembered between runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    /// Up to [`Quality::AUTO`]: sharp on most screens, and light on the
    /// network and the decoder.
    #[default]
    Auto,
    /// Up to this resolution (1440 for 1440p).
    Max(u32),
}

impl Quality {
    pub const AUTO: u32 = 1080;

    /// The resolution streams are bounded by.
    pub fn limit(self) -> u32 {
        match self {
            Quality::Auto => Self::AUTO,
            Quality::Max(resolution) => resolution,
        }
    }
}

/// A resolution a video offers or plays at, by its smaller side as YouTube
/// labels it: 1080 for both 1920x1080 and a vertical 1080x1920.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub lines: u32,
    /// Frames per second, rounded.
    pub fps: u32,
}

impl Resolution {
    pub fn from_size(width: u32, height: u32, fps: u32) -> Self {
        Self {
            lines: width.min(height),
            fps,
        }
    }

    /// "1080p", or "1080p60" past 30 frames per second.
    pub fn label(self) -> String {
        if self.fps > 30 {
            format!("{}p{}", self.lines, self.fps)
        } else {
            format!("{}p", self.lines)
        }
    }
}

/// What a paged list's rows are.
pub enum PageItems {
    Videos(Vec<Video>),
    Channels(Vec<Channel>),
    History(Vec<HistoryRow>),
    Playlists(Vec<PlaylistSummary>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The subscription feed.
    #[default]
    Home,
    Results,
    Watch,
    Subscriptions,
    History,
    WatchLater,
    Downloads,
    /// The account's liked videos.
    Liked,
    /// The account's playlists.
    Playlists,
    /// One playlist's videos; `State::page` says which.
    Playlist,
    /// One channel's latest videos; `State::page` says which.
    Channel,
    /// New uploads since the last look.
    Notifications,
    Account,
    /// The choices between runs: the theme.
    Settings,
}

/// One of the sections on the Settings page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsGroup {
    #[default]
    Appearance,
    Playback,
    Sidebar,
    History,
    Notifications,
    Downloads,
    About,
}

impl SettingsGroup {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Playback,
        Self::Sidebar,
        Self::History,
        Self::Notifications,
        Self::Downloads,
        Self::About,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::Playback => 1,
            Self::Sidebar => 2,
            Self::History => 3,
            Self::Notifications => 4,
            Self::Downloads => 5,
            Self::About => 6,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Playback => "Playback",
            Self::Sidebar => "Sidebar",
            Self::History => "History",
            Self::Notifications => "Notifications",
            Self::Downloads => "Downloads",
            Self::About => "About",
        }
    }
}

#[cfg(test)]
mod tests;
