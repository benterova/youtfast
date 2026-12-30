//! What one frame costs on the busiest views.
//!
//! Run with:
//! `cargo test --release -p youtfast-ui --lib frame_cost -- --ignored --nocapture --test-threads=1`
//!
//! Each scenario draws the whole window (`ui::show`) from synthetic data: no
//! network, no player. The thumbnail cache is never installed in tests, so
//! images stay pending and nothing is requested. Only CPU time spent on the
//! interface thread is measured; nothing is rasterised or uploaded.
#![allow(
    unsafe_code,
    reason = "a counting global allocator, in a test-only module"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use egui::vec2;

use super::show;
use youtfast_app::{AccountState, Page, State};
use youtfast_core::model::{
    Channel, Chapter, CommentRow, Details, FeedFilter, Fetch, HistoryRow, Listing, PlaylistSummary,
    Source, Span, SubscriptionSort, Video, View,
};
use youtfast_logic::history::HistoryFilter;
use youtfast_storage::library::Watched;
use youtfast_storage::settings::HistorySync;

/// Counts allocations so a run can report them next to the time.
struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const WARM_UP: usize = 30;
const FRAMES: usize = 300;
const HOUR: i64 = 3600;

fn video(index: usize, published_at: Option<i64>) -> Video {
    let mut video = Video::from_id(format!("{index:011}"));
    video.title = format!(
        "Video number {index}{} with a title long enough to wrap onto a second line",
        if index.is_multiple_of(10) {
            " alpha"
        } else {
            ""
        }
    );
    video.channel = Some(format!("Channel {}", index % 37));
    video.channel_id = Some(format!("UC{:022}", index % 37));
    video.duration = Some(60.0 + (index % 90) as f64 * 40.0);
    video.views = Some(1_000 + index as u64 * 733);
    video.published_at = published_at;
    video.published = Some(format!("{} days ago", index % 30));
    video
}

/// `count` videos, newest first, `step` seconds apart, from now.
fn videos(count: usize, step: i64) -> Vec<Video> {
    let now = youtfast_core::util::now();
    (0..count)
        .map(|index| video(index, Some(now - index as i64 * step)))
        .collect()
}

fn state(view: View) -> State {
    let mut state = State {
        view,
        ..Default::default()
    };
    state.settings.alerts = true;
    state
}

fn history(query: &str) -> State {
    let now = youtfast_core::util::now();
    let mut state = state(View::History);
    state.account = AccountState::SignedIn(1);
    state.settings.history_sync = HistorySync::Merged;
    state.history_filter = HistoryFilter::All;
    state.history_query = query.to_owned();
    state.library.set_history(
        (0..1000)
            .map(|index| Watched {
                video: video(index, None),
                at: now - index as i64 * HOUR * 2,
                position: (index % 50) as f64 * 10.0,
            })
            .collect(),
    );
    state.account_history = Listing::Ready(
        (1000..1200)
            .map(|index| HistoryRow {
                video: video(index, None),
                when: Some(
                    match index % 100 {
                        0..=39 => "Today",
                        40..=79 => "Yesterday",
                        _ => "Monday",
                    }
                    .to_owned(),
                ), left: None })
            .collect(),
    );
    state
}

fn home() -> State {
    let mut state = state(View::Home);
    state.feed = Listing::Ready(videos(400, 3 * HOUR));
    state.feed_shown = 400;
    state.feed_filter = FeedFilter::All;
    // An empty library would show the "Your feed is empty" welcome instead.
    state.library.set_subscriptions(vec![Channel {
        id: "UC0000000000000000000001".to_owned(),
        name: "Channel 1".to_owned(),
        avatar: None,
    }]);
    state
}

fn notifications() -> State {
    let mut state = state(View::Notifications);
    state.alerts_visit = videos(300, HOUR);
    state
}

fn spans(count: usize) -> Vec<Span> {
    let mut spans = Vec::new();
    for index in 0..count {
        spans.push(Span::Text(format!("Line {index} of the description, ")));
        spans.push(if index % 2 == 0 {
            Span::Link {
                text: format!("https://example.com/{index}"),
                url: format!("https://example.com/{index}"),
            }
        } else {
            Span::Seek {
                text: format!("{index}:{:02}", index % 60),
                seconds: index as u32 * 7,
            }
        });
        spans.push(Span::Text("\n".to_owned()));
    }
    spans
}

fn watch() -> State {
    let mut state = state(View::Watch);
    let watching = video(1, Some(youtfast_core::util::now() - 5 * HOUR));
    let channel = Channel {
        id: "UC0000000000000000000001".to_owned(),
        name: "Channel 1".to_owned(),
        avatar: None,
    };
    state.details = Fetch::Ready(Details {
        chat: youtfast_core::chat::ChatOffer::None,
        id: watching.id.clone(),
        title: watching.title.clone(),
        channel,
        subscribers: Some(120_000),
        views: 48_000,
        likes: Some(2_300),
        published: Some("Oct 4, 2026".to_owned()),
        published_date: Some("2026-10-04".to_owned()),
        live: false,
        members_only: None,
        description: spans(40),
        chapters: Vec::new(),
        related: (0..20).map(|index| video(2_000 + index, None)).collect(),
        comments_token: None,
        comment_count: Some(200),
        visitor_data: None,
    });
    state.comments = Fetch::Ready(
        (0..200)
            .map(|index| CommentRow {
                id: format!("comment-{index}"),
                author: Some(format!("@viewer{index}")),
                author_id: Some(format!("UC{index:022}")),
                author_avatar: Some(format!("https://yt3.example/avatar/{index}")),
                text: spans(1 + index % 3),
                image: None,
                published: format!("{} days ago", index % 30),
                likes: Some(index as u32),
                replies: (index % 4) as u32,
                replies_token: None,
                pinned: index == 0,
                by_owner: index % 25 == 0,
                hearted: index % 10 == 0,
            })
            .collect(),
    );
    state.watching = Some(watching);
    state
}

fn results() -> State {
    let mut state = state(View::Results);
    state.search_query = "alpha".to_owned();
    state.results = Listing::Ready(videos(200, 6 * HOUR));
    state
}

fn subscriptions() -> State {
    let now = youtfast_core::util::now();
    let mut state = state(View::Subscriptions);
    state.library.set_subscriptions(
        (0usize..5_000)
            .map(|index| Channel {
                id: format!("UC{index:022}"),
                name: if index.is_multiple_of(10) {
                    format!("Channel alpha {index}")
                } else {
                    format!("Channel {index}")
                },
                avatar: None,
            })
            .collect(),
    );
    state.library.set_history(
        (0..1_000)
            .map(|index| Watched {
                video: video(index, None),
                at: now - index as i64 * HOUR,
                position: 30.0,
            })
            .collect(),
    );
    state.feed = Listing::Ready(videos(400, 3 * HOUR));
    state.subscriptions_query = "alpha".to_owned();
    state.subscriptions_sort = SubscriptionSort::Name;
    state
}

fn watch_later() -> State {
    let mut state = state(View::WatchLater);
    state.library.set_watch_later(videos(5_000, HOUR));
    state.watch_later_query = "alpha".to_owned();
    state
}

fn playlists() -> State {
    let mut state = state(View::Playlists);
    state.account = AccountState::SignedIn(1);
    for p in 0..200 {
        if let Some(id) = state.library.create_playlist(&format!("Playlist {p}")) {
            for v in 0..5 {
                let _ = state.library.add_to_playlist(&id, video(p * 5 + v, None));
            }
        }
    }
    state.playlists = Listing::Ready(
        (0..200)
            .map(|index| PlaylistSummary {
                id: format!("PL{index:016}"),
                name: format!("Account playlist {index}"),
                thumbnail: None,
                channel: Some(format!("Channel {}", index % 37)),
                videos: Some(25),
            })
            .collect(),
    );
    state
}

fn channel_videos() -> State {
    let mut state = state(View::Channel);
    state.page = Some(Page::Channel(Channel {
        id: "UC0000000000000000000001".to_owned(),
        name: "Channel 1".to_owned(),
        avatar: None,
    }));
    state.page_videos = Listing::Ready(videos(300, 6 * HOUR));
    state
}

fn watch_rich() -> State {
    let mut state = watch();
    let now = youtfast_core::util::now();
    // Non-matching IDs (offset by 100_000) exercise save_menu's worst-case scan.
    state.library.set_watch_later(
        (0..5_000)
            .map(|index| video(100_000 + index, Some(now - index as i64 * HOUR)))
            .collect(),
    );
    for p in 0..200 {
        if let Some(id) = state.library.create_playlist(&format!("Rich playlist {p}")) {
            for v in 0..100 {
                let _ = state
                    .library
                    .add_to_playlist(&id, video(200_000 + p * 100 + v, None));
            }
        }
    }
    if let Fetch::Ready(details) = &mut state.details {
        details.chapters = (0..30)
            .map(|index| Chapter {
                name: format!("Chapter {index}"),
                seconds: index as u32 * 45,
            })
            .collect();
    }
    state
}

fn home_for_you() -> State {
    let mut state = state(View::Home);
    state.feed = Listing::Ready(videos(50, 3 * HOUR));
    state.feed_filter = FeedFilter::ForYou;
    state.for_you = Listing::Ready(videos(120, 3 * HOUR));
    state.for_you_source = Some(Source::Device);
    state.settings.recommendations.prefer_local = true;
    state.library.set_subscriptions(vec![Channel {
        id: "UC0000000000000000000001".to_owned(),
        name: "Channel 1".to_owned(),
        avatar: None,
    }]);
    state
}

fn palette_open() -> State {
    let now = youtfast_core::util::now();
    let mut state = home();
    state.palette_open = true;
    state.palette_query = "watch alpha".to_owned();
    state.recent_searches = (0..20)
        .map(|index| format!("recent query {index}"))
        .collect();
    state.library.set_history(
        (0..200)
            .map(|index| Watched {
                video: video(index, None),
                at: now - index as i64 * HOUR,
                position: 10.0,
            })
            .collect(),
    );
    state
}

/// Draws one frame; every tenth frame the pointer moves, so hover work is
/// part of the mix without making the run depend on timing.
fn frame(ctx: &egui::Context, state: &mut State, index: usize) {
    let events = if index.is_multiple_of(10) {
        let x = 300.0 + (index % 50) as f32 * 12.0;
        vec![egui::Event::PointerMoved(egui::pos2(x, 400.0))]
    } else {
        Vec::new()
    };
    let mut actions = Vec::new();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1512.0, 900.0),
            )),
            time: Some(index as f64 / 60.0),
            predicted_dt: 1.0 / 60.0,
            events,
            ..Default::default()
        },
        |ui| show(ui, state, None, None, &mut actions),
    );
    output.textures_delta.clear();
    std::hint::black_box((&output.shapes, &actions));
}

fn measure(name: &str, state: State) {
    measure_with_setup(name, state, |_| {});
}

fn measure_with_setup(name: &str, mut state: State, setup: impl FnOnce(&egui::Context)) {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    setup(&ctx);
    for index in 0..WARM_UP {
        frame(&ctx, &mut state, index);
    }
    let mut times = Vec::with_capacity(FRAMES);
    let allocations = ALLOCATIONS.load(Ordering::Relaxed);
    for index in WARM_UP..WARM_UP + FRAMES {
        let start = Instant::now();
        frame(&ctx, &mut state, index);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let allocations = (ALLOCATIONS.load(Ordering::Relaxed) - allocations) / FRAMES as u64;
    let mean = times.iter().sum::<f64>() / FRAMES as f64;
    times.sort_by(f64::total_cmp);
    let (p50, p95) = (times[FRAMES / 2], times[FRAMES * 95 / 100]);
    println!(
        "frame_cost {name} mean={mean:.3}ms p50={p50:.3}ms p95={p95:.3}ms frames={FRAMES} allocs_per_frame={allocations}"
    );
}

#[test]
#[ignore = "a measurement, not a check; see the module docs"]
fn frame_cost() {
    measure("history", history(""));
    measure("history_search", history("alpha"));
    measure("home", home());
    measure("notifications", notifications());
    measure("watch", watch());
    measure("results", results());
    measure("subscriptions", subscriptions());
    measure("watch_later", watch_later());
    measure("playlists", playlists());
    measure("channel_videos", channel_videos());
    measure("watch_rich", watch_rich());
    measure_with_setup(
        "home_for_you",
        home_for_you(),
        crate::library::open_recommendation_panel,
    );
    measure("palette_open", palette_open());
    let tablet = [
        ("tablet_history", history("")),
        ("tablet_home", home()),
        ("tablet_watch", watch()),
        ("tablet_watch_rich", watch_rich()),
        ("tablet_results", results()),
        ("tablet_playlists", playlists()),
    ];
    for (name, state) in tablet {
        measure_with_setup(name, state, crate::tablet::switch_on);
    }
}
