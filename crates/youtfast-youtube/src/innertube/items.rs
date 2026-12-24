//! Parsing YouTube's JSON items (`videoRenderer`, `lockupViewModel`,
//! `shortsLockupViewModel`, `channelRenderer`, `playlistRenderer`) and rich
//! text spans into `youtfast_core::model` types.

use std::collections::HashMap;

use serde_json::Value;

use super::edit::{Lookup as _, collect_listed, find, text};
use youtfast_core::model::{HistoryRow, Video};
use youtfast_core::util;

mod channels;
mod playlists;
mod spans;
#[cfg(test)]
mod tests;

pub use channels::{
    channel_from_value, channel_with_meta_from_value, collect_channels_and_ctoken,
    collect_channels_with_meta_and_ctoken,
};
pub use playlists::{
    collect_playlists_and_ctoken, playlist_from_lockup, playlist_from_renderer, playlist_from_value,
};
pub use spans::{span_from_endpoint, spans_from_value};

/// The item renderers the lists below know, by their JSON key. Anything else
/// in an item list is reported: a YouTube layout change must show up in the
/// log instead of silently shortening or emptying a page.
const KNOWN_ITEMS: &[&str] = &[
    "videoRenderer",
    "gridVideoRenderer",
    "compactVideoRenderer",
    "lockupViewModel",
    "shortsLockupViewModel",
    "playlistRenderer",
    "gridPlaylistRenderer",
    "compactPlaylistRenderer",
    "channelRenderer",
    "gridChannelRenderer",
    "continuationItemRenderer",
    "continuationItemViewModel",
    "itemSectionRenderer",
    "richItemRenderer",
    "richSectionRenderer",
    "shelfRenderer",
    "reelShelfRenderer",
    "gridRenderer",
    "sectionListRenderer",
    "messageRenderer",
];

/// The renderer keys of one page that no reader recognised, deduplicated.
#[derive(Default)]
struct UnrecognisedItems(std::collections::BTreeSet<String>);

impl UnrecognisedItems {
    fn note(&mut self, value: &Value, listed: bool) {
        if !listed {
            return;
        }
        let Value::Object(map) = value else {
            return;
        };
        for key in map.keys() {
            if (key.ends_with("Renderer") || key.ends_with("ViewModel"))
                && !KNOWN_ITEMS.contains(&key.as_str())
            {
                self.0.insert(key.clone());
            }
        }
    }

    fn report(self, kind: &str, found: usize) {
        if self.0.is_empty() {
            return;
        }
        let keys = self.0.into_iter().collect::<Vec<_>>().join(", ");
        if found == 0 {
            log::warn!("no {kind} read; unrecognised InnerTube items: {keys}");
        } else {
            log::debug!("unrecognised InnerTube items alongside {found} {kind}: {keys}");
        }
    }
}

/// YouTube gives some image URLs as `//yt3.ggpht.com/…`.
pub fn absolute(url: &str) -> String {
    if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_owned()
    }
}

/// The URL of the widest image in a `thumbnails` or `sources` list.
pub fn widest(images: Option<&Value>) -> Option<String> {
    images?
        .as_array()?
        .iter()
        .filter_map(|image| {
            let width = image.get("width").and_then(Value::as_u64).unwrap_or(0);
            Some((width, image.get("url")?.as_str()?))
        })
        .max_by_key(|(width, _)| *width)
        .map(|(_, url)| absolute(url))
}

/// The smallest of a `thumbnails` or `sources` list at least `min_width`
/// pixels wide (or the largest when none reaches `min_width`).
pub fn at_least_value(images: Option<&Value>, min_width: u32) -> Option<String> {
    let list = images?.as_array()?;
    let pick = list
        .iter()
        .filter_map(|img| {
            let w = img.get("width").and_then(Value::as_u64)? as u32;
            let url = img.get("url")?.as_str()?;
            (w >= min_width).then_some((w, url))
        })
        .min_by_key(|(w, _)| *w)
        .or_else(|| {
            list.iter()
                .filter_map(|img| {
                    let w = img.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let url = img.get("url")?.as_str()?;
                    Some((w, url))
                })
                .max_by_key(|(w, _)| *w)
        })?;
    Some(absolute(pick.1))
}

/// `"12:34"` or `"1:02:03"` in seconds.
pub fn parse_length(text: &str) -> Option<f64> {
    let mut seconds = 0.0;
    for part in text.trim().split(':') {
        seconds = seconds * 60.0 + part.parse::<u32>().ok()? as f64;
    }
    Some(seconds)
}

/// `"1,234 views"`, `"1.2M views"`, `"35K watching"`, `"572K subscribers"` as a number.
pub fn parse_count(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let raw = text
        .split_whitespace()
        .find(|w| w.bytes().next().is_some_and(|b| b.is_ascii_digit()))?;
    let mut stack = [0u8; 32];
    let mut len = 0usize;
    let cleaned = if !raw.contains(',') {
        raw
    } else if raw.len() <= stack.len() {
        for byte in raw.bytes() {
            if byte != b',' {
                stack[len] = byte;
                len += 1;
            }
        }
        std::str::from_utf8(&stack[..len]).ok()?
    } else {
        return None;
    };
    let (number, scale) = match cleaned.as_bytes().last().copied()? {
        b'K' | b'k' => (&cleaned[..cleaned.len() - 1], 1e3),
        b'M' | b'm' => (&cleaned[..cleaned.len() - 1], 1e6),
        b'B' | b'b' => (&cleaned[..cleaned.len() - 1], 1e9),
        _ => (cleaned, 1.0),
    };
    let value: f64 = number.parse().ok()?;
    Some((value * scale).round() as u64)
}

fn strip_prefix_ascii_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn ends_with_ascii_case(text: &str, suffix: &str) -> bool {
    text.len()
        .checked_sub(suffix.len())
        .and_then(|start| text.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

/// Estimates a Unix timestamp from relative age text like `"4 hours ago"` or `"2 days ago"`.
pub fn parse_relative_age(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    let rest = strip_prefix_ascii_case(trimmed, "streamed ")
        .or_else(|| strip_prefix_ascii_case(trimmed, "premiered "))
        .unwrap_or(trimmed);
    let mut parts = rest.split_whitespace();
    let count: i64 = parts.next()?.parse().ok()?;
    if count < 0 {
        return None;
    }
    let unit = parts.next()?;
    let unit_seconds: i64 = if unit.eq_ignore_ascii_case("second")
        || unit.eq_ignore_ascii_case("seconds")
        || unit.eq_ignore_ascii_case("sec")
        || unit.eq_ignore_ascii_case("secs")
    {
        1
    } else if unit.eq_ignore_ascii_case("minute")
        || unit.eq_ignore_ascii_case("minutes")
        || unit.eq_ignore_ascii_case("min")
        || unit.eq_ignore_ascii_case("mins")
    {
        60
    } else if unit.eq_ignore_ascii_case("hour")
        || unit.eq_ignore_ascii_case("hours")
        || unit.eq_ignore_ascii_case("hr")
        || unit.eq_ignore_ascii_case("hrs")
    {
        3600
    } else if unit.eq_ignore_ascii_case("day") || unit.eq_ignore_ascii_case("days") {
        86_400
    } else if unit.eq_ignore_ascii_case("week")
        || unit.eq_ignore_ascii_case("weeks")
        || unit.eq_ignore_ascii_case("wk")
        || unit.eq_ignore_ascii_case("wks")
    {
        7 * 86_400
    } else if unit.eq_ignore_ascii_case("month")
        || unit.eq_ignore_ascii_case("months")
        || unit.eq_ignore_ascii_case("mo")
        || unit.eq_ignore_ascii_case("mos")
    {
        30 * 86_400
    } else if unit.eq_ignore_ascii_case("year")
        || unit.eq_ignore_ascii_case("years")
        || unit.eq_ignore_ascii_case("yr")
        || unit.eq_ignore_ascii_case("yrs")
    {
        365 * 86_400
    } else {
        return None;
    };
    if !parts.next()?.eq_ignore_ascii_case("ago") || parts.next().is_some() {
        return None;
    }
    let seconds = count.checked_mul(unit_seconds)?;
    Some(util::now().saturating_sub(seconds))
}

/// Whether a `badges` list marks its item as members-only. Older renderers
/// put the marker in `metadataBadgeRenderer.style`, modern lockups in
/// `badgeViewModel.badgeStyle`.
pub fn members_only_badges(badges: Option<&Value>) -> bool {
    badges.and_then(Value::as_array).is_some_and(|badges| {
        badges.iter().any(|badge| {
            ["/metadataBadgeRenderer/style", "/badgeViewModel/badgeStyle"]
                .into_iter()
                .filter_map(|path| badge.at(path).and_then(Value::as_str))
                .any(|style| style.contains("MEMBERS_ONLY"))
        })
    })
}

/// Reads an older `videoRenderer`, `gridVideoRenderer` or `compactVideoRenderer`.
pub fn from_renderer(renderer: &Value) -> Option<Video> {
    let id = renderer.get("videoId")?.as_str()?.to_owned();
    let owner = renderer
        .get("ownerText")
        .or_else(|| renderer.get("longBylineText"))
        .or_else(|| renderer.get("shortBylineText"));
    let live = renderer
        .get("badges")
        .and_then(Value::as_array)
        .is_some_and(|badges| {
            badges.iter().any(|badge| {
                badge
                    .at("/metadataBadgeRenderer/style")
                    .and_then(Value::as_str)
                    == Some("BADGE_STYLE_TYPE_LIVE_NOW")
            })
        })
        || renderer
            .get("thumbnailOverlays")
            .and_then(Value::as_array)
            .is_some_and(|overlays| {
                overlays.iter().any(|o| {
                    o.at("/thumbnailOverlayTimeStatusRenderer/style")
                        .and_then(Value::as_str)
                        == Some("LIVE")
                })
            });
    let short = renderer
        .at("/navigationEndpoint/reelWatchEndpoint")
        .is_some()
        || renderer
            .get("thumbnailOverlays")
            .and_then(Value::as_array)
            .is_some_and(|overlays| {
                overlays.iter().any(|o| {
                    o.at("/thumbnailOverlayTimeStatusRenderer/style")
                        .and_then(Value::as_str)
                        == Some("SHORTS")
                })
            });
    let avatar = renderer
        .at("/channelThumbnailSupportedRenderers/channelThumbnailWithLinkRenderer/thumbnail/thumbnails")
        .or_else(|| renderer.at("/channelThumbnail/thumbnails"));
    let published = text(renderer.get("publishedTimeText"));
    let published_at = published.as_deref().and_then(parse_relative_age);
    let duration = text(renderer.get("lengthText"))
        .or_else(|| {
            renderer
                .get("thumbnailOverlays")
                .and_then(Value::as_array)
                .and_then(|overlays| {
                    overlays
                        .iter()
                        .find_map(|o| text(o.at("/thumbnailOverlayTimeStatusRenderer/text")))
                })
        })
        .and_then(|length| parse_length(&length))
        .or_else(|| {
            renderer
                .get("lengthSeconds")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
        });
    let views = text(renderer.get("viewCountText"))
        .or_else(|| text(renderer.get("shortViewCountText")))
        .and_then(|views| parse_count(&views));
    Some(Video {
        id,
        title: text(renderer.get("title"))
            .or_else(|| text(renderer.get("headline")))
            .unwrap_or_default(),
        channel_avatar: widest(avatar),
        channel: text(owner),
        channel_id: owner.and_then(|owner| {
            find(owner, &|v| {
                v.at("/browseEndpoint/browseId")
                    .and_then(Value::as_str)
                    .filter(|id| id.starts_with("UC"))
            })
            .map(str::to_owned)
        }),
        duration,
        views,
        live,
        members_only: Some(members_only_badges(renderer.get("badges"))),
        published_at,
        published,
        short,
    })
}

const MAX_LOCKUP_STAT_PARTS: usize = 32;

fn row_text_parts(row: &Value) -> impl Iterator<Item = &str> {
    row.get("metadataParts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|part| part.at("/text/content").and_then(Value::as_str))
}

/// The metadata row that names a lockup's channel, found by its `UC…` browse
/// endpoint rather than by position: a members-only badge adds a second row
/// that carries no metadata parts. An unlinked first row still counts only
/// when it holds a single part, another row holds stats, and its text is
/// neither an age/schedule nor a labeled view count.
pub(super) fn lockup_channel_row(rows: &[Value]) -> Option<usize> {
    rows.iter()
        .position(|row| {
            find(row, &|value| {
                value
                    .at("/browseEndpoint/browseId")
                    .and_then(Value::as_str)
                    .filter(|id| id.starts_with("UC"))
            })
            .is_some()
        })
        .or_else(|| {
            let first = rows.first()?;
            let mut first_parts = row_text_parts(first);
            let first_text = first_parts.next()?;
            if first_parts.next().is_some() {
                return None;
            }
            let has_later_stats = rows[1..]
                .iter()
                .any(|row| row_text_parts(row).next().is_some());
            (has_later_stats
                && !is_age_or_schedule(first_text)
                && !is_view_count_labeled(first_text))
            .then_some(0)
        })
}

fn is_count_number(word: &str) -> bool {
    let core = word
        .strip_suffix(['K', 'k', 'M', 'm', 'B', 'b'])
        .unwrap_or(word);
    let bytes = core.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() || !bytes[bytes.len() - 1].is_ascii_digit() {
        return false;
    }
    let mut seen_dot = false;
    for &b in bytes {
        match b {
            b'0'..=b'9' => {}
            b',' if !seen_dot => {}
            b'.' if !seen_dot => seen_dot = true,
            _ => return false,
        }
    }
    true
}

/// Exact labeled view or watching counts (`"1.2M views"`, `"No views"`, `"35K watching"`).
fn is_view_count_labeled(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("no views") {
        return true;
    }
    let mut parts = trimmed.split_whitespace();
    let Some(number) = parts.next() else {
        return false;
    };
    if !is_count_number(number) {
        return false;
    }
    let Some(label) = parts.next() else {
        return false;
    };
    if label.eq_ignore_ascii_case("view") || label.eq_ignore_ascii_case("views") {
        parts.next().is_none()
    } else if label.eq_ignore_ascii_case("watching") {
        match parts.next() {
            None => true,
            Some(next) => next.eq_ignore_ascii_case("now") && parts.next().is_none(),
        }
    } else {
        false
    }
}

/// Bare abbreviated counts (`"1.2M"`) that appear in non-channel stats rows.
fn is_bare_count(text: &str) -> bool {
    is_count_number(text.trim())
}

/// Age or schedule text, which can start with a number without being a view count.
fn is_age_or_schedule(text: &str) -> bool {
    let trimmed = text.trim();
    parse_relative_age(trimmed).is_some()
        || ends_with_ascii_case(trimmed, " ago")
        || strip_prefix_ascii_case(trimmed, "scheduled for ").is_some()
        || strip_prefix_ascii_case(trimmed, "premieres ").is_some()
        || strip_prefix_ascii_case(trimmed, "premiered ").is_some()
        || strip_prefix_ascii_case(trimmed, "streamed ").is_some()
        || strip_prefix_ascii_case(trimmed, "started streaming ").is_some()
        || strip_prefix_ascii_case(trimmed, "will premiere ").is_some()
        || trimmed.eq_ignore_ascii_case("upcoming")
        || trimmed.eq_ignore_ascii_case("live now")
}

/// The views and age of a lockup, from the metadata parts that carry them.
/// A members-only card can hold the age alone (`[2 months ago]`), while an
/// ordinary card sends `[views, age]`; neither view count nor age is assumed
/// to come first, and the badge's row holds neither.
pub(super) fn lockup_stats(
    rows: &[Value],
    channel_row: Option<usize>,
) -> (Option<u64>, Option<String>) {
    let mut views = None;
    let mut age = None;
    let mut fallback_date = None;
    let parts = rows
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != channel_row)
        .flat_map(|(_, row)| row_text_parts(row))
        .take(MAX_LOCKUP_STAT_PARTS);
    for text in parts {
        if age.is_none() && is_age_or_schedule(text) {
            age = Some(text);
        } else if views.is_none() && (is_view_count_labeled(text) || is_bare_count(text)) {
            views = parse_count(text);
        } else if age.is_none()
            && fallback_date.is_none()
            && !is_view_count_labeled(text)
            && !is_bare_count(text)
        {
            fallback_date = Some(text);
        }
        if views.is_some() && age.is_some() {
            break;
        }
    }
    (views, age.or(fallback_date).map(str::to_owned))
}

/// Reads a modern `lockupViewModel` of a video (`YT-6` and `YT-7`).
pub fn from_lockup(lockup: &Value) -> Option<Video> {
    if lockup.get("contentType")?.as_str()? != "LOCKUP_CONTENT_TYPE_VIDEO" {
        return None;
    }
    let id = lockup.get("contentId")?.as_str()?.to_owned();
    let metadata = lockup.at("/metadata/lockupMetadataViewModel")?;
    let title = metadata
        .at("/title/content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let rows = metadata
        .at("/metadata/contentMetadataViewModel/metadataRows")
        .and_then(Value::as_array);
    let channel_row = rows.and_then(|rows| lockup_channel_row(rows));
    let part = |row: usize, part: usize| {
        rows.and_then(|rows| rows.get(row))
            .and_then(|row| row.get("metadataParts"))
            .and_then(Value::as_array)
            .and_then(|parts| parts.get(part))
            .and_then(|entry| entry.get("text"))
            .and_then(|text| text.get("content"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let channel = channel_row.and_then(|row| part(row, 0));
    let channel_id = channel_row
        .and_then(|row| {
            rows.and_then(|rows| rows.get(row)).and_then(|row| {
                find(row, &|value| {
                    value
                        .at("/browseEndpoint/browseId")
                        .and_then(Value::as_str)
                        .filter(|id| id.starts_with("UC"))
                })
            })
        })
        .map(str::to_owned);
    // The badge over the thumbnail: the length (in either overlay shape, YT-7), or LIVE.
    let badge = lockup.get("contentImage").and_then(|image| {
        find(image, &|value| {
            value
                .at("/thumbnailBadgeViewModel/text")
                .and_then(Value::as_str)
        })
    });
    let live = badge.is_some_and(|badge| badge.eq_ignore_ascii_case("live"));
    let members_only = rows.map(|rows| {
        rows.iter()
            .any(|row| members_only_badges(row.get("badges")))
    });
    let (views, published) = rows.map_or((None, None), |rows| lockup_stats(rows, channel_row));
    let published_at = published.as_deref().and_then(parse_relative_age);
    // YT-6: The channel's avatar, left of the title.
    let avatar = metadata
        .at("/image/decoratedAvatarViewModel/avatar/avatarViewModel/image/sources")
        .or_else(|| metadata.at("/image/avatarViewModel/image/sources"));
    Some(Video {
        id,
        title,
        channel_avatar: widest(avatar),
        channel,
        channel_id,
        duration: badge.and_then(parse_length),
        views,
        live,
        members_only,
        published_at,
        published,
        short: false,
    })
}

/// Reads a `shortsLockupViewModel` (`YT-2`: thumbnail in either `thumbnail`
/// or `thumbnailViewModel.thumbnailViewModel.image`).
pub fn from_short(short: &Value) -> Option<Video> {
    let sources = short
        .at("/thumbnailViewModel/thumbnailViewModel/image/sources")
        .or_else(|| short.at("/thumbnail/sources"))
        .and_then(Value::as_array)?;
    if sources.is_empty() {
        return None;
    }
    let id = short
        .at("/onTap/innertubeCommand/reelWatchEndpoint/videoId")
        .and_then(Value::as_str)
        .or_else(|| {
            short
                .get("entityId")
                .and_then(Value::as_str)
                .and_then(|entity| entity.strip_prefix("shorts-shelf-item-"))
        })?
        .to_owned();
    let title = short
        .at("/overlayMetadata/primaryText/content")
        .and_then(Value::as_str)
        .or_else(|| {
            short
                .get("accessibilityText")
                .and_then(Value::as_str)
                .and_then(|acc| acc.split(',').next())
        })
        .unwrap_or_default()
        .to_owned();
    let views = short
        .at("/overlayMetadata/secondaryText/content")
        .and_then(Value::as_str)
        .and_then(parse_count)
        .or_else(|| {
            short
                .get("accessibilityText")
                .and_then(Value::as_str)
                .and_then(parse_accessibility_views)
        });
    let channel_id = short
        .get("channelId")
        .and_then(Value::as_str)
        .filter(|id| id.starts_with("UC"))
        .or_else(|| {
            short
                .at("/onTap/innertubeCommand/reelWatchEndpoint/channelId")
                .and_then(Value::as_str)
                .filter(|id| id.starts_with("UC"))
        })
        .map(str::to_owned);
    Some(Video {
        id,
        title,
        channel: None,
        channel_avatar: None,
        channel_id,
        duration: None,
        views,
        live: false,
        members_only: None,
        published_at: None,
        published: None,
        short: true,
    })
}

fn parse_accessibility_views(text: &str) -> Option<u64> {
    for segment in text.split(", ") {
        let segment = segment.trim();
        if segment.contains("view") {
            let lower = segment.to_ascii_lowercase();
            let mut words = lower.split_whitespace();
            let number = words.next()?;
            let scale = match words.next()? {
                "thousand" => 1e3,
                "million" => 1e6,
                "billion" => 1e9,
                _ => return parse_count(segment),
            };
            let num: f64 = number.replace(',', "").parse().ok()?;
            return Some((num * scale).round() as u64);
        }
    }
    None
}

/// Reads any video item (`videoRenderer`, `compactVideoRenderer`,
/// `gridVideoRenderer`, `lockupViewModel`, or `shortsLockupViewModel`).
pub fn video_from_value(value: &Value) -> Option<Video> {
    if let Some(r) = value
        .get("videoRenderer")
        .or_else(|| value.get("gridVideoRenderer"))
        .or_else(|| value.get("compactVideoRenderer"))
    {
        from_renderer(r)
    } else if let Some(lockup) = value.get("lockupViewModel") {
        from_lockup(lockup)
    } else if let Some(short) = value.get("shortsLockupViewModel") {
        from_short(short)
    } else {
        None
    }
}

/// Collects all unique videos on a page and the first continuation token.
pub fn collect_videos_and_ctoken(page: &Value) -> (Vec<Video>, Option<String>) {
    let mut videos: Vec<Video> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut ctoken = None;
    let mut unknown = UnrecognisedItems::default();
    collect_listed(page, &mut |value, listed| {
        unknown.note(value, listed);
        if let Some(video) = video_from_value(value) {
            if let Some(&idx) = seen.get(&video.id) {
                let known = &mut videos[idx];
                known.complete_from(&video);
                known.short |= video.short;
            } else {
                let idx = videos.len();
                seen.insert(video.id.clone(), idx);
                videos.push(video);
            }
        } else if ctoken.is_none() {
            ctoken = extract_ctoken(value);
        }
    });
    unknown.report("videos", videos.len());
    (videos, ctoken)
}

pub fn extract_ctoken(value: &Value) -> Option<String> {
    value
        .at("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")
        .or_else(|| {
            value.at(
                "/continuationItemRenderer/button/buttonRenderer/command/continuationCommand/token",
            )
        })
        .or_else(|| {
            value.at(
                "/continuationItemViewModel/continuationCommand/innertubeCommand/continuationCommand/token",
            )
        })
        .or_else(|| {
            value.at(
                "/continuationItemRenderer/continuationEndpoint/browseContinuation/continuation",
            )
        })
        .or_else(|| value.at("/nextContinuationData/continuation"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// How much of a video has to be left for it to count as unfinished.
const END_MARGIN: f64 = 15.0;

/// Where the account left the video of a history item: the second its link
/// starts at, else the part under the red bar. Zero when it was watched to its
/// end, `None` without either.
fn left_at(item: &Value, duration: Option<f64>) -> Option<f64> {
    let duration = duration.filter(|duration| duration.is_finite() && *duration > 0.0);
    let part = find(item, &|value| {
        value
            .at("/thumbnailOverlayResumePlaybackRenderer/percentDurationWatched")
            .or_else(|| value.at("/thumbnailOverlayProgressBarViewModel/startPercent"))
            .and_then(Value::as_f64)
    })
    .filter(|part| (0.0..=100.0).contains(part));
    if part.is_some_and(|part| part >= 99.5) {
        return Some(0.0);
    }
    let start = find(item, &|value| {
        value
            .at("/watchEndpoint/startTimeSeconds")
            .and_then(Value::as_f64)
    })
    .filter(|start| *start > 0.0);
    let left = start.or_else(|| Some(duration? * part? / 100.0))?;
    Some(if duration.is_some_and(|duration| left >= duration - END_MARGIN) {
        0.0
    } else {
        left
    })
}

/// Collects history rows (`itemSectionRenderer` grouped by day header, or flat
/// continuation items) and the next continuation token.
pub fn collect_history_and_ctoken(page: &Value) -> (Vec<HistoryRow>, Option<String>) {
    let mut rows: Vec<HistoryRow> = Vec::new();
    let mut ctoken = None;
    let mut current_day: Option<String> = None;
    let mut unknown = UnrecognisedItems::default();
    collect_listed(page, &mut |value, listed| {
        unknown.note(value, listed);
        if let Some(section) = value.get("itemSectionRenderer") {
            let section_day = section
                .at("/header/itemSectionHeaderRenderer/title")
                .and_then(|t| {
                    text(Some(t)).or_else(|| {
                        t.at("/runs/0/text")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                });
            if section_day.is_some() {
                current_day = section_day;
            }
            if let Some(contents) = section.get("contents").and_then(Value::as_array) {
                for item in contents {
                    if let Some(video) = video_from_value(item)
                        && !rows.iter().any(|r| r.video.id == video.id)
                    {
                        rows.push(HistoryRow {
                            left: left_at(item, video.duration),
                            video,
                            when: current_day.clone(),
                        });
                    } else if ctoken.is_none() {
                        ctoken = extract_ctoken(item);
                    }
                }
            }
        } else if ctoken.is_none() {
            ctoken = extract_ctoken(value);
        }
    });
    if rows.is_empty() {
        let (videos, next) = collect_videos_and_ctoken(page);
        rows = videos
            .into_iter()
            .map(|video| HistoryRow {
                video,
                when: None,
                left: None,
            })
            .collect();
        if ctoken.is_none() {
            ctoken = next;
        }
    } else {
        unknown.report("history rows", rows.len());
    }
    (rows, ctoken)
}
