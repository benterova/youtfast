//! The account and the feeds: YouTube's own API (InnerTube) with the
//! signed-in session, and channel RSS without one. Everything here runs on
//! the backend runtime and returns the app's types.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use edit::Lookup as _;
use youtfast_core::model::{
    Channel, ChannelHeader, ChannelMeta, ChannelTab, HistoryRow, PlaylistSummary, Video,
};
use youtfast_core::{privacy::YOUTUBE_RATE_LIMITED, util};

pub mod channel;
pub mod client;
mod discovery;
mod edit;
mod history_sync;
mod home;
mod live_chat;
pub mod items;
mod playlist;
pub mod rss;
pub mod watch;

pub use live_chat::live_chat;
pub use channel::{
    ChannelVideoTab, channel_about, channel_header_counts, channel_order_token,
    channel_playlists_page, channel_tab, channel_tab_params,
};
pub use client::{AuthError, Client, ContinuationEndpoint, Error};
pub use discovery::{
    ChannelOrder, PlaylistDetails, SearchDate, SearchKind, SearchLength, SearchOptions,
    SearchOrder, playlist_details, search_filtered, search_filtered_with_meta, suggestions,
};
pub use edit::{rate, rating, save_targets, set_saved};
pub use history_sync::mark_watched;
pub use home::recommended;
pub use items::absolute;
pub use watch::{comments, details};

/// Channel feeds fetched at once: RSS is cheap, but hundreds of
/// subscriptions should not open hundreds of connections.
const RSS_CONCURRENCY: usize = 8;
/// How long a channel's RSS answer is kept: uploads take minutes to
/// reach RSS anyway, so re-fetching sooner buys nothing.
const RSS_TTL: i64 = 10 * 60;
/// Channel RSS answers by channel id (when, videos), shared by the feed
/// and the alerts check so neither re-fetches what the other just got.
pub type RssCache = std::sync::Mutex<HashMap<String, (i64, Vec<Video>)>>;

/// Builds the InnerTube client. Session cookies live only in memory and are
/// never persisted to disk by this client.
pub fn client() -> Result<Client, Error> {
    Client::default_client()
}

/// How long a connection may take to open.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// The HTTP client under InnerTube. Certificates are checked by the
/// operating system's verifier rather than against its roots read once: a
/// fresh Windows keeps a few roots and downloads the others only when its
/// own verifier needs them, so until something else (a browser) had
/// reached Google, every request failed. Without the platform verifier,
/// reqwest's own (the native roots) is kept.
pub fn http() -> reqwest::ClientBuilder {
    let default_redirects = reqwest::redirect::Policy::default();
    let builder = reqwest::ClientBuilder::new()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if client::is_sorry(attempt.url()) {
                attempt.stop()
            } else {
                default_redirects.redirect(attempt)
            }
        }));
    match platform_tls() {
        Some(config) => builder.use_preconfigured_tls(config),
        None => builder,
    }
}

fn platform_tls() -> Option<rustls::ClientConfig> {
    static PLATFORM_TLS: std::sync::LazyLock<Option<rustls::ClientConfig>> =
        std::sync::LazyLock::new(|| {
            use rustls_platform_verifier::BuilderVerifierExt;
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            Some(
                rustls::ClientConfig::builder_with_provider(provider)
                    .with_safe_default_protocol_versions()
                    .ok()?
                    .with_platform_verifier()
                    .ok()?
                    .with_no_client_auth(),
            )
        });
    PLATFORM_TLS.clone()
}

/// Whether the failure means the session is gone (signed out elsewhere,
/// expired, or rotated away by the browser it came from). A 403 is not
/// always that: YouTube's bot check and rate limits answer 403 too, and
/// say so in the message — calling those an expired session sends the
/// user to sign in again over a session that is fine.
pub fn is_signed_out(error: &Error) -> bool {
    match error {
        Error::Auth(_) | Error::HttpStatus(401, _) => true,
        Error::HttpStatus(403, message) => !client::limiting_status(403, message),
        _ => false,
    }
}

/// An error as text for the user and the log: reqwest's message can end in
/// the request's URL ("... for url (...)"), which helps nobody.
pub fn text(error: Error) -> String {
    youtfast_core::privacy::safe_error(&error.to_string())
}

/// Starts using a session, checking it with YouTube first.
pub async fn sign_in(rp: &Client, cookie: String) -> Result<(), Error> {
    rp.user_auth_set_cookie(cookie).await
}

pub async fn sign_out(rp: &Client) {
    // Fails only when there was no session, which is the goal anyway.
    rp.user_auth_remove_cookie().await;
}

/// The home feed: the account's subscription feed when signed in, and the
/// latest videos of every channel subscribed on this device. Newest first.
/// Channels whose RSS `cache` still holds fresh answer from it.
pub async fn feed(
    rp: &Client,
    channels: Vec<Channel>,
    account: bool,
    cache: &RssCache,
) -> Result<(Vec<Video>, Option<More>), String> {
    feed_with_rss(rp, channels, account, cache, |client, id| async move {
        rss::fetch(&client, &id).await
    })
    .await
}

async fn feed_with_rss<F, Fut>(
    rp: &Client,
    channels: Vec<Channel>,
    account: bool,
    cache: &RssCache,
    fetch: F,
) -> Result<(Vec<Video>, Option<More>), String>
where
    F: Fn(Client, String) -> Fut,
    Fut: Future<Output = Result<Vec<Video>, Error>> + Send + 'static,
{
    rp.check_paused().map_err(text)?;
    let mut videos = Vec::new();
    let mut problems = Vec::new();
    let mut more = None;
    if account {
        match rp
            .post_raw(
                "browse",
                &json!({ "browseId": "FEsubscriptions" }),
                true,
                None,
            )
            .await
        {
            Ok(page) => {
                let visitor_data = page
                    .at("/responseContext/visitorData")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let (sub_videos, ctoken) = items::collect_videos_and_ctoken(&page);
                more = ctoken.map(|ctoken| More {
                    ctoken,
                    endpoint: ContinuationEndpoint::Browse,
                    visitor_data,
                    authenticated: true,
                    ours: false,
                    owner: None,
                });
                videos.extend(sub_videos);
            }
            Err(Error::RateLimited) => return Err(YOUTUBE_RATE_LIMITED.into()),
            Err(error) => problems.push(format!("your account's feed: {}", text(error))),
        }
    }

    let now = util::now();
    // Channels whose RSS is still fresh answer from the cache; the rest
    // are fetched and kept there.
    let mut fresh = Vec::new();
    {
        let cache = cache.lock().unwrap();
        for channel in channels {
            match cache.get(&channel.id) {
                Some((at, hit)) if now - at < RSS_TTL => videos.extend(hit.iter().cloned()),
                _ => fresh.push(channel),
            }
        }
    }
    let mut fresh = fresh.into_iter();
    let mut keep = |channel: Channel, channel_videos: Vec<Video>| {
        cache
            .lock()
            .unwrap()
            .insert(channel.id, (now, channel_videos.clone()));
        videos.extend(channel_videos);
    };
    // Let one request finish the probe before starting any other channel.
    // After an inconclusive answer, the original click cannot probe again.
    if rp.gate().status() != crate::backoff::Status::Ready
        && let Some(channel) = fresh.next()
    {
        let result = fetch(rp.clone(), channel.id.clone()).await;
        rp.check_paused().map_err(text)?;
        keep(channel, result.map_err(text)?);
    }
    let mut tasks = spawn_limited(fresh, |channel| {
        let request = fetch(rp.clone(), channel.id.clone());
        async move { (channel, request.await) }
    });
    let mut failed_channels = 0;
    let mut limited = false;
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok((channel, Ok(videos_of_channel))) => keep(channel, videos_of_channel),
            Ok((_, Err(Error::RateLimited))) => limited = true,
            Ok((channel, Err(error))) => {
                log::warn!(
                    "could not read the feed of {}: {}",
                    channel.name,
                    text(error)
                );
                failed_channels += 1;
            }
            Err(error) => {
                log::warn!("a feed task failed: {error}");
                failed_channels += 1;
            }
        }
    }
    if limited && videos.is_empty() {
        return Err(YOUTUBE_RATE_LIMITED.into());
    }
    if failed_channels > 0 {
        problems.push(format!("{failed_channels} channels could not be read"));
    }
    if videos.is_empty() && !problems.is_empty() {
        return Err(problems.join("; "));
    }

    let mut positions = HashMap::<String, usize>::new();
    let mut unique = 0;
    for index in 0..videos.len() {
        if let Some(&position) = positions.get(&videos[index].id) {
            let (kept, rest) = videos.split_at_mut(unique);
            let video = &rest[index - unique];
            kept[position].complete_from(video);
            kept[position].short |= video.short;
        } else {
            positions.insert(videos[index].id.clone(), unique);
            videos.swap(unique, index);
            unique += 1;
        }
    }
    videos.truncate(unique);
    // Undated videos go last; the sort is stable, so they keep the order
    // their source gave them.
    videos.sort_by_key(|video| Reverse(video.published_at));
    Ok((videos, more))
}

/// The newest Shorts of the given channels, up to `per` each, interleaved
/// so no channel floods the shelf. Channels that fail are skipped.
pub async fn channel_shorts(rp: &Client, channels: Vec<String>, per: usize) -> Vec<Video> {
    let mut tasks = spawn_limited(channels, |id| {
        let rp = rp.clone();
        async move {
            let result = channel_tab(&rp, &id, &ChannelTab::Shorts, ChannelOrder::Latest).await;
            (id, result)
        }
    });
    let mut each = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok((_, Ok((_, videos, _)))) => {
                let shorts: Vec<Video> = videos
                    .into_iter()
                    .take(per)
                    .map(|mut video| {
                        video.short = true;
                        video
                    })
                    .collect();
                each.push(shorts);
            }
            Ok((id, Err(error))) => {
                log::warn!("could not read the shorts of {id}: {error}");
            }
            Err(error) => {
                log::warn!("a shorts task failed: {error}");
            }
        }
    }
    interleave(each)
}

/// Spawns `fetch` for every item, [`RSS_CONCURRENCY`] at a time.
fn spawn_limited<T, F, R>(items: impl IntoIterator<Item = T>, fetch: impl Fn(T) -> F) -> JoinSet<R>
where
    F: Future<Output = R> + Send + 'static,
    R: Send + 'static,
{
    let semaphore = Arc::new(Semaphore::new(RSS_CONCURRENCY));
    let mut tasks = JoinSet::new();
    for item in items {
        let semaphore = Arc::clone(&semaphore);
        let task = fetch(item);
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await;
            task.await
        });
    }
    tasks
}

/// Round-robin over the lists so every channel takes its turn: the first
/// item of each, then the second of each, until all are spent.
pub fn interleave<T>(lists: Vec<Vec<T>>) -> Vec<T> {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut out = Vec::new();
    loop {
        let mut any = false;
        for list in &mut lists {
            if let Some(item) = list.next() {
                out.push(item);
                any = true;
            }
        }
        if !any {
            return out;
        }
    }
}

/// How to continue a paged list: YouTube's continuation token, the
/// endpoint it came from, and whether the list it continues needed the
/// signed-in session (the account's lists always do).
#[derive(Clone, Debug)]
pub struct More {
    pub ctoken: String,
    pub endpoint: ContinuationEndpoint,
    pub visitor_data: Option<String>,
    pub authenticated: bool,
    /// A playlist continuation handled by `playlist::more`.
    pub ours: bool,
    /// The channel whose own tab the list is: YouTube leaves the channel out
    /// of those videos, and a continuation page has no header to take it from.
    pub owner: Option<Box<Owner>>,
}

/// The channel a channel tab's videos belong to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
}

impl Owner {
    pub(crate) fn of(header: &ChannelHeader) -> Self {
        Self {
            id: header.id.clone(),
            name: header.name.clone(),
            avatar: header.avatar.clone(),
        }
    }

    /// Fills what the video lacks from its channel. A video of another
    /// channel (a collaboration) keeps its own name and gets no avatar.
    pub fn fill(&self, video: &mut Video) {
        let channel_id = video.channel_id.get_or_insert_with(|| self.id.clone());
        if *channel_id != self.id {
            return;
        }
        video.channel.get_or_insert_with(|| self.name.clone());
        if video.channel_avatar.is_none() {
            video.channel_avatar.clone_from(&self.avatar);
        }
    }
}

async fn post_continuation(rp: &Client, more: &More) -> Result<Value, String> {
    rp.post_raw(
        more.endpoint.as_str(),
        &json!({ "continuation": more.ctoken }),
        more.authenticated,
        more.visitor_data.as_deref(),
    )
    .await
    .map_err(text)
}

fn next_more(more: &More, ctoken: Option<String>, page: &Value) -> Option<More> {
    ctoken.map(|ctoken| More {
        ctoken,
        endpoint: more.endpoint,
        visitor_data: page
            .at("/responseContext/visitorData")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| more.visitor_data.clone()),
        authenticated: more.authenticated,
        ours: more.ours,
        owner: more.owner.clone(),
    })
}

/// The next page of videos.
pub async fn more_videos(rp: &Client, more: &More) -> Result<(Vec<Video>, Option<More>), String> {
    if more.ours {
        return playlist::more(rp, more).await;
    }
    let page = post_continuation(rp, more).await?;
    let (mut videos, ctoken) = items::collect_videos_and_ctoken(&page);
    if let Some(owner) = &more.owner {
        videos.iter_mut().for_each(|video| owner.fill(video));
    }
    let next = next_more(more, ctoken, &page);
    Ok((videos, next))
}

/// The next page of playlists.
pub async fn more_playlists(
    rp: &Client,
    more: &More,
) -> Result<(Vec<PlaylistSummary>, Option<More>), String> {
    let page = post_continuation(rp, more).await?;
    let (playlists, ctoken) = items::collect_playlists_and_ctoken(&page);
    let next = next_more(more, ctoken, &page);
    Ok((playlists, next))
}

/// The next page of channels (the account's subscriptions) with metadata.
pub async fn more_channels_with_meta(
    rp: &Client,
    more: &More,
) -> Result<(Vec<Channel>, Vec<(String, ChannelMeta)>, Option<More>), String> {
    let page = post_continuation(rp, more).await?;
    let (channels, metas, ctoken) = items::collect_channels_with_meta_and_ctoken(&page);
    let next = next_more(more, ctoken, &page);
    Ok((channels, metas, next))
}

/// The next page of channels (the account's subscriptions).
pub async fn more_channels(
    rp: &Client,
    more: &More,
) -> Result<(Vec<Channel>, Option<More>), String> {
    let (channels, _, next) = more_channels_with_meta(rp, more).await?;
    Ok((channels, next))
}

/// The next page of the account's history.
pub async fn more_history(
    rp: &Client,
    more: &More,
) -> Result<(Vec<HistoryRow>, Option<More>), String> {
    let page = rp
        .post_raw(
            "browse",
            &json!({ "continuation": more.ctoken }),
            true,
            more.visitor_data.as_deref(),
        )
        .await
        .map_err(text)?;
    let (rows, ctoken) = items::collect_history_and_ctoken(&page);
    let next = next_more(more, ctoken, &page);
    Ok((rows, next))
}

/// The first page of the account's subscriptions, any channel metadata
/// present in that listing, and its continuation.
pub async fn subscriptions_with_meta(
    rp: &Client,
) -> Result<(Vec<Channel>, Vec<(String, ChannelMeta)>, Option<More>), Error> {
    let page = rp
        .post_raw("browse", &json!({ "browseId": "FEchannels" }), true, None)
        .await?;
    let visitor_data = page
        .at("/responseContext/visitorData")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (mut channels, metas, ctoken) = items::collect_channels_with_meta_and_ctoken(&page);
    channels.sort_by_cached_key(|channel| channel.name.to_lowercase());
    let more = ctoken.map(|ctoken| More {
        ctoken,
        endpoint: ContinuationEndpoint::Browse,
        visitor_data,
        authenticated: true,
        ours: false,
        owner: None,
    });
    Ok((channels, metas, more))
}

/// The first page of the account's subscriptions and its continuation;
/// the "Load more" rows ask for the next page.
pub async fn subscriptions(rp: &Client) -> Result<(Vec<Channel>, Option<More>), Error> {
    let (channels, _, more) = subscriptions_with_meta(rp).await?;
    Ok((channels, more))
}

/// The first page of the account's history and its continuation.
pub async fn history(rp: &Client) -> Result<(Vec<HistoryRow>, Option<More>), Error> {
    let page = rp
        .post_raw("browse", &json!({ "browseId": "FEhistory" }), true, None)
        .await?;
    let visitor_data = page
        .at("/responseContext/visitorData")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (rows, ctoken) = items::collect_history_and_ctoken(&page);
    let more = ctoken.map(|ctoken| More {
        ctoken,
        endpoint: ContinuationEndpoint::Browse,
        visitor_data,
        authenticated: true,
        ours: false,
        owner: None,
    });
    Ok((rows, more))
}

pub async fn watch_later(rp: &Client) -> Result<(Vec<Video>, Option<More>), Error> {
    playlist::videos(rp, "WL")
        .await
        .map_err(|text| Error::Other(text.into()))
}

pub async fn liked(rp: &Client) -> Result<(Vec<Video>, Option<More>), Error> {
    playlist::videos(rp, "LL")
        .await
        .map_err(|text| Error::Other(text.into()))
}

pub async fn playlists(rp: &Client) -> Result<(Vec<PlaylistSummary>, Option<More>), Error> {
    let page = rp
        .post_raw(
            "browse",
            &json!({ "browseId": "FEplaylist_aggregation" }),
            true,
            None,
        )
        .await?;
    let visitor_data = page
        .at("/responseContext/visitorData")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (mut list, mut ctoken) = items::collect_playlists_and_ctoken(&page);
    if list.is_empty()
        && let Ok(fallback) = rp
            .post_raw("browse", &json!({ "browseId": "FElibrary" }), true, None)
            .await
    {
        let (fb_list, fb_ctoken) = items::collect_playlists_and_ctoken(&fallback);
        list = fb_list;
        ctoken = fb_ctoken;
    }
    let more = ctoken.map(|ctoken| More {
        ctoken,
        endpoint: ContinuationEndpoint::Browse,
        visitor_data,
        authenticated: true,
        ours: false,
        owner: None,
    });
    Ok((list, more))
}

#[cfg(test)]
mod tests;
