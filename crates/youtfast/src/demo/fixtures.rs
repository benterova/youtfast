//! Synthetic library, subscription and Shorts data for the demo views.
use youtfast_app::State;
use youtfast_core::model::*;

pub(super) fn populate_subscriptions_demo(state: &mut State) {
    let entries = [
        (
            "UCdemo_ayub",
            "Ayub",
            Some("@ayubdev"),
            Some(94_500),
            Some(182),
            Some("Software architecture, distributed systems and practical PostgreSQL tutorials."),
            true,
            Some((
                "subvid00001",
                "Zero-Downtime Migrations in Practice",
                42_000,
                "5 hours ago",
                false,
            )),
            3,
        ),
        (
            "UCdemo_clojure",
            "ClojureTV",
            Some("@ClojureTV"),
            Some(68_200),
            Some(615),
            Some(
                "Recorded talks from Clojure/conj, EuroClojure and community functional programming meetups.",
            ),
            true,
            Some((
                "subvid00002",
                "Building Reliable Concurrent Pipelines in Clojure",
                19_400,
                "1 day ago",
                false,
            )),
            2,
        ),
        (
            "UCdemo_comp",
            "Computerphile",
            Some("@Computerphile"),
            Some(2_640_000),
            Some(850),
            Some(
                "Videos all about computers and computer stuff, hosted by researchers and engineers.",
            ),
            true,
            Some((
                "subvid00003",
                "Why Branch Prediction Changed Everything",
                310_000,
                "6 hours ago",
                false,
            )),
            5,
        ),
        (
            "UCdemo_akita",
            "Fabio Akita",
            Some("@Akitando"),
            Some(512_000),
            Some(240),
            Some(
                "Deep technical dives into operating systems, Linux, networking and software craft.",
            ),
            true,
            Some((
                "subvid00004",
                "How Linux Memory Allocation Actually Works",
                145_000,
                "2 days ago",
                false,
            )),
            4,
        ),
        (
            "UCdemo_ken",
            "Ken",
            Some("@ken_builds"),
            Some(41_000),
            Some(96),
            Some("Hands-on systems builds, hardware teardowns and terminal tooling."),
            false,
            None,
            1,
        ),
        (
            "UCdemo_laravel",
            "Laravel Daily",
            Some("@LaravelDaily"),
            Some(175_000),
            Some(980),
            Some("Daily backend engineering tips, query optimization and test-driven workflows."),
            true,
            Some((
                "subvid00005",
                "Debugging N+1 Queries Without Guesswork",
                28_000,
                "Live",
                true,
            )),
            0,
        ),
        (
            "UCdemo_rails",
            "Ruby on Rails",
            Some("@rubyonrails"),
            Some(89_000),
            Some(410),
            Some("Official framework releases, Rails World keynotes and core engineering updates."),
            true,
            Some((
                "subvid00006",
                "Rails World 2026: Native Speed & Simplicity",
                64_000,
                "4 days ago",
                false,
            )),
            0,
        ),
        (
            "UCdemo_pg",
            "Smart Postgres",
            Some("@smartpostgres"),
            Some(32_800),
            Some(74),
            Some(
                "Query plans, vacuum tuning, B-tree internals and indexing strategies for high throughput.",
            ),
            false,
            None,
            0,
        ),
        (
            "UCdemo_prime",
            "The PrimeTime",
            Some("@ThePrimeTimeagen"),
            Some(740_000),
            Some(1_420),
            Some(
                "Systems performance, code reviews, compiler discussions and programming streams.",
            ),
            true,
            Some((
                "subvid00007",
                "Reading Open Source Codebases Like a Pro",
                215_000,
                "3 hours ago",
                false,
            )),
            6,
        ),
    ];

    let mut channels = Vec::new();
    let mut feed_videos = Vec::new();
    state.library.clear_history();
    let now = youtfast_core::util::now();

    for (idx, (id, name, handle, subs, vids, bio, verified, latest, watched_n)) in
        entries.into_iter().enumerate()
    {
        channels.push(Channel {
            id: id.into(),
            name: name.into(),
            avatar: Some(format!("https://synthetic/avatar-{id}")),
        });
        state.merge_channel_meta(
            id.into(),
            ChannelMeta {
                handle: handle.map(str::to_owned),
                subscribers: subs,
                videos: vids,
                description: bio.map(str::to_owned),
                verified,
            },
        );
        if let Some((vid_id, title, views, published, live)) = latest {
            feed_videos.push(Video {
                id: vid_id.into(),
                title: title.into(),
                channel: Some(name.into()),
                channel_id: Some(id.into()),
                channel_avatar: Some(format!("https://synthetic/avatar-{id}")),
                duration: (!live).then_some(780.0 + idx as f64 * 95.0),
                views: Some(views),
                live,
                members_only: Some(false),
                published_at: (!live).then_some(now - (idx as i64 + 1) * 7_200),
                published: Some(published.into()),
                short: false,
            });
        }
        for w in 0..watched_n {
            state.library.record_watch(
                Video {
                    title: format!("{name} — watched session #{}", w + 1),
                    channel: Some(name.into()),
                    channel_id: Some(id.into()),
                    duration: Some(920.0),
                    views: Some(15_000),
                    published: Some("1 week ago".into()),
                    ..Video::from_id(format!("hist{idx:02}_{w:04}"))
                },
                now - (w as i64 * 3_600),
            );
        }
    }

    state.account = youtfast_app::AccountState::SignedIn(1);
    state.library.active_account = Some(1);
    if state.library.accounts.is_empty() {
        state
            .library
            .accounts
            .push(youtfast_storage::library::Account {
                id: 1,
                name: "Work".into(),
                source: AccountSource::File,
            });
    }
    state.source = Source::Account;
    state.query.clear();
    state.watching = None;
    state.video_tabs = Default::default();
    state
        .library
        .set_subscriptions(channels.iter().take(4).cloned().collect());
    state.account_subscriptions = Listing::Ready(channels);
    state.feed = Listing::Ready(feed_videos);
    state.alerts.push(state.feed.items()[0].clone());
}

pub(super) fn populate_home_shorts_demo(state: &mut State) {
    populate_subscriptions_demo(state);
    state.view = View::Home;
    state.feed_filter = FeedFilter::All;
    let now = youtfast_core::util::now();
    if let Listing::Ready(feed) = &mut state.feed {
        for (idx, video) in feed.iter_mut().enumerate() {
            let offset = if idx < 3 {
                (idx as i64 + 1) * 1_800
            } else {
                24 * 3_600 + idx as i64 * 7_200
            };
            video.published_at = Some(now - offset);
        }
    }
    let shorts = [
        (
            "shrtdemo01",
            "Qual é o aprendizado do apagão do Microsoft 365?",
            Some("Fabio Akita"),
            Some("UCakita"),
            144,
        ),
        (
            "shrtdemo02",
            "How to help AI produce great PR reviews",
            Some("Laravel Daily"),
            Some("UClaravel"),
            1_100,
        ),
        (
            "shrtdemo03",
            "Hero Magic Archer is completely broken",
            Some("Ken"),
            Some("UCken"),
            411_000,
        ),
        (
            "shrtdemo04",
            "thanks supercell for this wild balance patch",
            Some("Ken"),
            Some("UCken"),
            853_000,
        ),
        (
            "shrtdemo05",
            "Evolved Mega Knight vs Pekka timing guide",
            None,
            None,
            867_000,
        ),
        (
            "shrtdemo06",
            "GOBLIN QUEEN crazy comeback in overtime",
            Some("Ken"),
            Some("UCken"),
            451_000,
        ),
        (
            "shrtdemo07",
            "Goblin Queen clutch tower defense",
            None,
            None,
            1_200_000,
        ),
        (
            "shrtdemo08",
            "this is so cool in modern Rust UI",
            Some("The PrimeTime"),
            Some("UCprime"),
            254_000,
        ),
        (
            "shrtdemo09",
            "Why indexes speed up PostgreSQL queries",
            Some("Smart Postgres"),
            Some("UCpg"),
            92_000,
        ),
        (
            "shrtdemo10",
            "Ruby on Rails 8 Solid Queue in 45 seconds",
            Some("Ruby on Rails"),
            Some("UCrails"),
            64_000,
        ),
    ];
    state.shorts = Listing::Ready(
        shorts
            .into_iter()
            .map(|(id, title, channel, channel_id, views)| Video {
                title: title.into(),
                channel: channel.map(str::to_owned),
                channel_id: channel_id.map(str::to_owned),
                views: Some(views),
                short: true,
                ..Video::from_id(id.into())
            })
            .collect(),
    );
}

pub(super) fn populate_library_demo(state: &mut State, page: &str) {
    populate_subscriptions_demo(state);
    state.view = match page {
        "watch-later" => View::WatchLater,
        "downloads" => View::Downloads,
        "liked" => View::Liked,
        "playlists" => View::Playlists,
        _ => View::History,
    };
    let now = youtfast_core::util::now();
    let sample_videos = [
        (
            "libvid00001",
            "Zero-Downtime PostgreSQL Migrations at Scale",
            "Ayub",
            "UCayub",
            1_420.0,
            42_000,
            "5 hours ago",
            615.0,
        ),
        (
            "libvid00002",
            "Building Reliable Concurrent Pipelines in Clojure",
            "ClojureTV",
            "UCclojure",
            1_845.0,
            19_000,
            "1 day ago",
            0.0,
        ),
        (
            "libvid00003",
            "Why Branch Prediction Changed Modern CPUs",
            "Computerphile",
            "UCcomp",
            1_090.0,
            310_000,
            "6 hours ago",
            480.0,
        ),
        (
            "libvid00004",
            "How Linux Memory Allocation Actually Works",
            "Fabio Akita",
            "UCakita",
            2_760.0,
            145_000,
            "2 days ago",
            1_250.0,
        ),
        (
            "libvid00005",
            "Laravel 12 Queues and Worker Isolation Deep Dive",
            "Laravel Daily",
            "UClaravel",
            980.0,
            31_000,
            "1 day ago",
            0.0,
        ),
        (
            "libvid00006",
            "PostgreSQL 17 Vacuum, BRIN & Partial Indexes Explained",
            "Smart Postgres",
            "UCpg",
            1_340.0,
            28_500,
            "3 days ago",
            0.0,
        ),
        (
            "libvid00007",
            "Reading Open Source Compilers Without Getting Lost",
            "The PrimeTime",
            "UCprime",
            1_620.0,
            215_000,
            "3 hours ago",
            320.0,
        ),
        (
            "libvid00008",
            "Rails 8 Deployment From Scratch With Kamal",
            "Ruby on Rails",
            "UCrails",
            1_150.0,
            64_000,
            "4 days ago",
            0.0,
        ),
    ];

    let built_videos: Vec<Video> = sample_videos
        .iter()
        .map(
            |(id, title, channel, channel_id, duration, views, published, _)| Video {
                title: (*title).into(),
                channel: Some((*channel).into()),
                channel_id: Some((*channel_id).into()),
                channel_avatar: Some(format!("https://synthetic/avatar-{channel_id}")),
                duration: Some(*duration),
                views: Some(*views),
                published: Some((*published).into()),
                ..Video::from_id((*id).into())
            },
        )
        .collect();

    state.library.set_watch_later(built_videos.clone());
    state.account_watch_later = Listing::Ready(built_videos.clone());
    state.liked = Listing::Ready(built_videos.clone());

    state.settings.history_sync = youtfast_storage::settings::HistorySync::Merged;
    state.library.set_history(
        sample_videos
            .iter()
            .zip(built_videos.iter())
            .enumerate()
            .map(
                |(idx, ((_, _, _, _, _, _, _, pos), video))| youtfast_storage::library::Watched {
                    video: video.clone(),
                    at: now - (idx as i64 * 7_200 + 300),
                    position: *pos,
                },
            )
            .collect(),
    );
    state.account_history_generation += 1;
    state.account_history = Listing::Ready(vec![
        HistoryRow {
            video: built_videos[0].clone(),
            when: Some("Today".into()), left: None },
        HistoryRow {
            video: built_videos[2].clone(),
            when: Some("Today".into()), left: None },
        HistoryRow {
            video: built_videos[3].clone(),
            when: Some("Yesterday".into()), left: None },
        HistoryRow {
            video: built_videos[5].clone(),
            when: Some("Yesterday".into()), left: None },
    ]);

    state.playlists = Listing::Ready(vec![
        PlaylistSummary {
            id: "PL_systems".into(),
            name: "Systems Engineering & Operating Systems".into(),
            thumbnail: Some("https://synthetic/pl-systems".into()),
            channel: Some("Fabio Akita".into()),
            videos: Some(24),
        },
        PlaylistSummary {
            id: "PL_postgres".into(),
            name: "Production PostgreSQL Internals".into(),
            thumbnail: Some("https://synthetic/pl-postgres".into()),
            channel: Some("Smart Postgres".into()),
            videos: Some(18),
        },
        PlaylistSummary {
            id: "PL_architecture".into(),
            name: "Distributed Systems & Migrations".into(),
            thumbnail: Some("https://synthetic/pl-arch".into()),
            channel: Some("Ayub".into()),
            videos: Some(12),
        },
        PlaylistSummary {
            id: "PL_clojure".into(),
            name: "Functional Concurrency Talks".into(),
            thumbnail: Some("https://synthetic/pl-clojure".into()),
            channel: Some("ClojureTV".into()),
            videos: Some(31),
        },
        PlaylistSummary {
            id: "PL_comp".into(),
            name: "Hardware Architecture Classics".into(),
            thumbnail: Some("https://synthetic/pl-comp".into()),
            channel: Some("Computerphile".into()),
            videos: Some(46),
        },
        PlaylistSummary {
            id: "PL_empty".into(),
            name: "Saved For Weekend Reading".into(),
            thumbnail: None,
            channel: Some("Work".into()),
            videos: Some(5),
        },
    ]);
}
