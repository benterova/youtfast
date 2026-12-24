//! History's local merge. Account day headings are display text, not timestamps.
use std::collections::{HashMap, HashSet};

use youtfast_core::model::{HistoryRow, Video};
use youtfast_storage::library::Watched;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryFilter {
    #[default]
    All,
    Account,
    Device,
}

/// A displayed row; only device-backed rows can remove a local entry.
#[derive(Debug)]
pub struct Row<'a> {
    pub video: &'a Video,
    pub when: Option<String>,
    pub device: Option<&'a Watched>,
}

impl Row<'_> {
    #[cfg(test)]
    pub fn matches(&self, query: &str) -> bool {
        self.matches_lowered(&query.trim().to_lowercase())
    }

    /// `Row::matches` for a query already trimmed and lowercased, so a
    /// search over many rows prepares it once.
    pub fn matches_lowered(&self, query: &str) -> bool {
        self.video.title.to_lowercase().contains(query)
            || self
                .video
                .channel
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
                .contains(query)
    }
}

/// Where a cached row's video lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `library.history[i].video`
    Device(usize),
    /// `account_history[i].video`
    Account(usize),
}

/// A [`Row`] as indices into the two lists it came from, so a cache of rows
/// holds no borrows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub video: Origin,
    /// Index into `library.history` when this device has the video.
    pub device: Option<usize>,
    pub when: Option<String>,
    /// A new day heading starts here.
    pub heading: bool,
}

/// The rows from `start` to `end` that share one heading; only the first
/// run can lack one (rows before any heading).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub heading: Option<String>,
}

/// Turns rows into indices of `account` and `device`, which they borrow
/// from, and marks where the day headings fall.
pub fn entries(rows: &[Row<'_>], account: &[HistoryRow], device: &[Watched]) -> Vec<Entry> {
    let address = |video: &Video| std::ptr::from_ref(video) as usize;
    let account_at: HashMap<usize, usize> = account
        .iter()
        .enumerate()
        .map(|(index, row)| (address(&row.video), index))
        .collect();
    let device_at: HashMap<usize, usize> = device
        .iter()
        .enumerate()
        .map(|(index, watched)| (address(&watched.video), index))
        .collect();
    let mut day: Option<&str> = None;
    rows.iter()
        .filter_map(|row| {
            let video = address(row.video);
            let origin = match (device_at.get(&video), account_at.get(&video)) {
                (Some(&index), _) => Origin::Device(index),
                (None, Some(&index)) => Origin::Account(index),
                (None, None) => return None,
            };
            let heading = row.when.is_some() && row.when.as_deref() != day;
            if heading {
                day = row.when.as_deref();
            }
            Some(Entry {
                video: origin,
                device: row
                    .device
                    .and_then(|w| device_at.get(&address(&w.video)).copied()),
                when: row.when.clone(),
                heading,
            })
        })
        .collect()
}

/// The entries grouped under their headings.
pub fn runs(entries: &[Entry]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if entry.heading || runs.is_empty() {
            if let Some(last) = runs.last_mut() {
                last.end = index;
            }
            runs.push(Run {
                start: index,
                end: entries.len(),
                heading: entry
                    .heading
                    .then(|| entry.when.clone().unwrap_or_default()),
            });
        }
    }
    runs
}

fn date(at: i64) -> Option<jiff::civil::Date> {
    jiff::Timestamp::from_second(at)
        .ok()
        .map(|at| at.to_zoned(jiff::tz::TimeZone::system()).date())
}

// The request uses InnerTube's UTC default, independently of the UI's clock.
fn account_date(at: i64) -> Option<jiff::civil::Date> {
    jiff::Timestamp::from_second(at)
        .ok()
        .map(|at| at.to_zoned(jiff::tz::TimeZone::UTC).date())
}

/// InnerTube's request language is English. Only these two exact
/// headings have an unambiguous relative meaning; never parse weekdays or
/// localized month/date strings as timestamps.
fn section_date(heading: Option<&str>, now: i64) -> Option<jiff::civil::Date> {
    let today = account_date(now)?;
    match heading? {
        "Today" => Some(today),
        "Yesterday" => today.checked_sub(jiff::Span::new().days(1)).ok(),
        _ => None,
    }
}

/// Where to go on with a video that the account and maybe this device know.
/// The later viewing decides; within one day, or when the account's day is
/// not known, the one that got further does.
pub fn resume(device: Option<&Watched>, account: &HistoryRow, now: i64) -> Option<f64> {
    let web = account.left;
    let Some(device) = device else {
        return web;
    };
    let here = (device.position > 0.0).then_some(device.position);
    let day = section_date(account.when.as_deref(), now);
    let seen = account_date(device.at);
    let (Some(day), Some(seen)) = (day, seen) else {
        // Older than yesterday, or no heading at all.
        let recent = account_date(now).and_then(|today| today.yesterday().ok());
        return if account.when.is_some() && seen.is_some() && seen >= recent {
            here
        } else {
            further(here, web)
        };
    };
    match seen.cmp(&day) {
        std::cmp::Ordering::Greater => here,
        std::cmp::Ordering::Less => web.or(here),
        std::cmp::Ordering::Equal => further(here, web),
    }
}

fn further(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    a.into_iter().chain(b).reduce(f64::max)
}

pub fn account_rows<'a>(account: &'a [HistoryRow], device: &'a [Watched]) -> Vec<Row<'a>> {
    let device: HashMap<_, _> = device
        .iter()
        .map(|watched| (watched.video.id.as_str(), watched))
        .collect();
    let mut seen = HashSet::new();
    account
        .iter()
        .filter_map(|row| {
            if !seen.insert(row.video.id.as_str()) {
                return None;
            }
            let watched = device.get(row.video.id.as_str()).copied();
            Some(Row {
                video: watched.map_or(&row.video, |watched| &watched.video),
                when: row.when.clone(),
                device: watched,
            })
        })
        .collect()
}

/// Preserve account order, overlay device metadata for shared ids, and insert
/// device-only rows newest first before the first older or unknown section.
/// Same-day device-only rows precede the account rows (their times are unknown).
pub fn merge<'a>(account: &'a [HistoryRow], device: &'a [Watched], now: i64) -> Vec<Row<'a>> {
    let account_ids: HashSet<_> = account.iter().map(|row| row.video.id.as_str()).collect();
    let mut seen = HashSet::new();
    let mut local: Vec<_> = device
        .iter()
        .filter(|watched| !account_ids.contains(watched.video.id.as_str()))
        .collect();
    local.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.video.id.cmp(&b.video.id)));
    local.retain(|watched| seen.insert(watched.video.id.as_str()));
    let mut local = local.into_iter().peekable();
    let mut result = Vec::with_capacity(account.len() + device.len());
    let mut heading = None;
    let mut first = true;
    for row in account_rows(account, device) {
        if first || row.when != heading {
            first = false;
            let day = section_date(row.when.as_deref(), now);
            while local.peek().is_some_and(|watched| {
                day.is_none() || account_date(watched.at).is_none_or(|date| Some(date) >= day)
            }) {
                let watched = local.next().unwrap();
                result.push(Row {
                    video: &watched.video,
                    when: date(watched.at).map(|date| date.to_string()),
                    device: Some(watched),
                });
            }
            heading.clone_from(&row.when);
        }
        result.push(row);
    }
    result.extend(local.map(|watched| Row {
        video: &watched.video,
        when: date(watched.at).map(|date| date.to_string()),
        device: Some(watched),
    }));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watched(id: &str, at: i64) -> Watched {
        Watched {
            video: Video::from_id(id.into()),
            at,
            position: 42.0,
        }
    }
    fn account(id: &str, day: &str) -> HistoryRow {
        HistoryRow {
            video: Video::from_id(id.into()),
            when: Some(day.into()), left: None }
    }
    fn timestamp(day: &str) -> i64 {
        day.parse::<jiff::civil::Date>()
            .unwrap()
            .at(12, 0, 0, 0)
            .to_zoned(jiff::tz::TimeZone::UTC)
            .unwrap()
            .timestamp()
            .as_second()
    }

    #[test]
    fn shared_ids_keep_account_order_and_device_resume_and_search_metadata() {
        let account = [
            account("shared", "Today"),
            account("only-account", "Yesterday"),
            account("shared", "Yesterday"),
        ];
        let mut local = watched("shared", timestamp("2026-10-22"));
        local.video.title = "Rust history".into();
        local.video.channel = Some("Ciência".into());
        local.video.duration = Some(100.0);
        let device = [local];
        let rows = merge(&account, &device, timestamp("2026-10-23"));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].when.as_deref(), Some("Today"));
        assert_eq!(rows[0].device.unwrap().position, 42.0);
        assert_eq!(rows[0].video.duration, Some(100.0));
        assert!(rows[0].matches(" RUST "));
        assert!(rows[0].matches("ciência"));
        assert!(!rows[0].matches("absent"));
        assert!(rows[1].device.is_none());
    }

    #[test]
    fn local_rows_use_mapped_days_then_unknown_sections_without_reordering_account() {
        let account = [
            account("a", "Today"),
            account("b", "Yesterday"),
            account("c", "Monday"),
            account("d", "20 October"),
        ];
        let device = [
            watched("old", timestamp("2026-10-01")),
            watched("yesterday", timestamp("2026-10-22")),
            watched("today", timestamp("2026-10-23")),
        ];
        let rows = merge(&account, &device, timestamp("2026-10-23"));
        assert_eq!(
            rows.iter()
                .map(|row| row.video.id.as_str())
                .collect::<Vec<_>>(),
            ["today", "a", "yesterday", "b", "old", "c", "d"]
        );
        assert_eq!(rows[1].when.as_deref(), Some("Today"));
        assert_eq!(rows[5].when.as_deref(), Some("Monday"));
        assert_eq!(
            merge(&account, &device, timestamp("2026-10-23"))
                .iter()
                .map(|row| row.video.id.as_str())
                .collect::<Vec<_>>(),
            rows.iter()
                .map(|row| row.video.id.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn unknown_or_localized_headings_are_not_guessed_and_ties_are_stable() {
        let account = [account("account", "Hoje")];
        let device = [watched("z", 1), watched("a", 1), watched("a", 0)];
        let rows = merge(&account, &device, 0);
        assert_eq!(
            rows.iter()
                .map(|row| row.video.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "z", "account"]
        );
        assert_eq!(section_date(Some("Monday"), 0), None);
        assert_eq!(section_date(Some("Hoje"), 0), None);
        assert_eq!(section_date(None, 0), None);
        assert_eq!(merge(&[], &device, 0).len(), 2);
    }

    #[test]
    fn the_later_viewing_decides_where_to_go_on() {
        let now = 1_800_000_000;
        let day = 86_400;
        let row = |when: &str, left| HistoryRow {
            left,
            ..account("a", when)
        };
        let here = |at, position| Watched {
            position,
            ..watched("a", at)
        };
        let old = here(now - 3 * day, 100.0);
        assert_eq!(resume(None, &row("Today", Some(50.0)), now), Some(50.0));
        assert_eq!(resume(Some(&old), &row("Today", Some(50.0)), now), Some(50.0));
        assert_eq!(resume(Some(&old), &row("Today", Some(0.0)), now), Some(0.0));
        assert_eq!(resume(Some(&old), &row("Today", None), now), Some(100.0));
        let today = here(now, 100.0);
        assert_eq!(resume(Some(&today), &row("Yesterday", Some(500.0)), now), Some(100.0));
        assert_eq!(resume(Some(&today), &row("Today", Some(500.0)), now), Some(500.0));
        assert_eq!(resume(Some(&today), &row("Today", Some(50.0)), now), Some(100.0));
        assert_eq!(resume(Some(&today), &row("Dec 1", Some(500.0)), now), Some(100.0));
        assert_eq!(resume(Some(&here(now, 0.0)), &row("Yesterday", Some(500.0)), now), None);
    }
}
