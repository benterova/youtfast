use super::*;

#[test]
fn visible_subscriptions_filters_by_handle_or_bio_and_sorts_by_activity() {
    let mut state = State::default();
    state.library.set_subscriptions(vec![
        Channel {
            id: "UC_alpha".into(),
            name: "Alpha Channel".into(),
            avatar: None,
        },
        Channel {
            id: "UC_beta".into(),
            name: "Beta Systems".into(),
            avatar: None,
        },
        Channel {
            id: "UC_gamma".into(),
            name: "Gamma Notes".into(),
            avatar: None,
        },
    ]);
    state.merge_channel_meta(
        "UC_beta".into(),
        ChannelMeta {
            handle: Some("@betahandle".into()),
            description: Some("Deep dives on Postgres".into()),
            ..Default::default()
        },
    );
    state.feed = Listing::Ready(vec![Video {
        title: "Latest Gamma".into(),
        channel: Some("Gamma Notes".into()),
        channel_id: Some("UC_gamma".into()),
        ..Video::from_id("vid_gamma001".into())
    }]);
    state.library.record_watch(
        Video {
            title: "Postgres internals".into(),
            channel: Some("Beta Systems".into()),
            channel_id: Some("UC_beta".into()),
            ..Video::from_id("vid_beta001".into())
        },
        10,
    );

    state.subscriptions_query = "postgres".into();
    let filtered: Vec<&str> = state
        .visible_subscriptions()
        .into_iter()
        .map(|ch| ch.id.as_str())
        .collect();
    assert_eq!(filtered, ["UC_beta"]);

    state.subscriptions_query.clear();
    state.subscriptions_sort = SubscriptionSort::Recent;
    let by_recent: Vec<&str> = state
        .visible_subscriptions()
        .into_iter()
        .map(|ch| ch.id.as_str())
        .collect();
    assert_eq!(by_recent, ["UC_gamma", "UC_alpha", "UC_beta"]);

    state.subscriptions_sort = SubscriptionSort::Watched;
    let by_watched: Vec<&str> = state
        .visible_subscriptions()
        .into_iter()
        .map(|ch| ch.id.as_str())
        .collect();
    assert_eq!(by_watched, ["UC_beta", "UC_alpha", "UC_gamma"]);
}

#[test]
fn visible_library_lists_filter_by_title_and_channel() {
    let mut state = State {
        account: AccountState::SignedIn(1),
        source: Source::Account,
        account_watch_later: Listing::Ready(vec![
            Video {
                title: "Rust Async".into(),
                channel: Some("Systems Lab".into()),
                ..Video::from_id("wl000000001".into())
            },
            Video {
                title: "Cooking Pasta".into(),
                channel: Some("Kitchen Notes".into()),
                ..Video::from_id("wl000000002".into())
            },
        ]),
        liked: Listing::Ready(vec![
            Video {
                title: "PostgreSQL Indexing".into(),
                channel: Some("Smart Postgres".into()),
                ..Video::from_id("lk000000001".into())
            },
            Video {
                title: "UI Design".into(),
                channel: Some("Design Weekly".into()),
                ..Video::from_id("lk000000002".into())
            },
        ]),
        playlists: Listing::Ready(vec![
            PlaylistSummary {
                id: "PL_rust".into(),
                name: "Systems Study".into(),
                thumbnail: None,
                channel: Some("Fabio Akita".into()),
                videos: Some(12),
            },
            PlaylistSummary {
                id: "PL_music".into(),
                name: "Focus Mix".into(),
                thumbnail: None,
                channel: Some("Chill Station".into()),
                videos: Some(8),
            },
        ]),
        account_history: Listing::Ready(vec![
            HistoryRow {
                video: Video {
                    title: "Linear Algebra".into(),
                    channel: Some("3Blue1Brown".into()),
                    ..Video::from_id("hs000000001".into())
                },
                when: Some("Today".into()), left: None },
            HistoryRow {
                video: Video {
                    title: "Rust Lifetimes".into(),
                    channel: Some("Jon Gjengset".into()),
                    ..Video::from_id("hs000000002".into())
                },
                when: Some("Today".into()), left: None },
        ]),
        ..State::default()
    };
    state.settings.history_sync = youtfast_storage::settings::HistorySync::Separate;

    state.watch_later_query = "systems".into();
    assert_eq!(
        state
            .visible_watch_later()
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["wl000000001"]
    );

    state.liked_query = "postgres".into();
    assert_eq!(
        state
            .visible_liked()
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["lk000000001"]
    );

    state.playlists_query = "akita".into();
    assert_eq!(
        state
            .visible_playlists()
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["PL_rust"]
    );

    let local_id = state.library.create_playlist("Rust Study").unwrap();
    state.playlists_query = "rust".into();
    assert_eq!(
        state
            .visible_playlists()
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        [local_id.as_str()]
    );
    state.playlists_query = "device".into();
    assert_eq!(
        state
            .visible_playlists()
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        [local_id.as_str()]
    );

    state.history_query = "gjengset".into();
    assert_eq!(
        state
            .history_rows()
            .iter()
            .map(|r| r.video.id.as_str())
            .collect::<Vec<_>>(),
        ["hs000000002"]
    );
}

#[test]
fn hidden_videos_blocked_channels_and_hide_watched_filter_home_and_subscriptions() {
    let mut state = State::default();
    let make_video = |id: &str, channel_id: &str| Video {
        title: format!("Video {id}"),
        channel: Some(format!("Channel {channel_id}")),
        channel_id: Some(channel_id.to_owned()),
        ..Video::from_id(id.to_owned())
    };
    let v_ok = make_video("ok000000001", "UC_ok");
    let v_watched = make_video("wt000000001", "UC_ok");
    let v_hidden = make_video("hd000000001", "UC_ok");
    let v_blocked = make_video("bl000000001", "UC_bad");

    state.library.set_subscriptions(vec![
        Channel {
            id: "UC_ok".into(),
            name: "OK Channel".into(),
            avatar: None,
        },
        Channel {
            id: "UC_bad".into(),
            name: "Bad Channel".into(),
            avatar: None,
        },
    ]);
    state.feed = Listing::Ready(vec![
        v_ok.clone(),
        v_watched.clone(),
        v_hidden.clone(),
        v_blocked.clone(),
    ]);
    state.feed_shown = 10;
    state.for_you = Listing::Ready(vec![
        v_ok.clone(),
        v_watched.clone(),
        v_hidden.clone(),
        v_blocked.clone(),
    ]);
    state.results = Listing::Ready(vec![v_hidden.clone(), v_blocked.clone()]);
    state.page_videos = Listing::Ready(vec![v_hidden.clone(), v_blocked.clone()]);

    state.library.record_watch(v_watched.clone(), 10);
    state.library.hide_video("hd000000001".into());
    state.library.block_channel(Channel {
        id: "UC_bad".into(),
        name: "Bad Channel".into(),
        avatar: None,
    });

    // ForYou filters hidden videos and blocked channels.
    state.feed_filter = FeedFilter::ForYou;
    assert_eq!(
        state
            .visible_feed()
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["ok000000001", "wt000000001"]
    );

    // Feed All + hide_watched filters watched too.
    state.feed_filter = FeedFilter::All;
    state.settings.hide_watched = true;
    assert_eq!(
        state
            .visible_feed()
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["ok000000001"]
    );
    state.feed_filter = FeedFilter::ForYou;
    assert_eq!(
        state
            .visible_feed()
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["ok000000001"]
    );

    // Subscriptions filters blocked channels and hides watched feed activity.
    let activity = state.subscription_activity();
    assert_eq!(activity["UC_ok"].recent_count, 1);
    assert_eq!(
        activity["UC_ok"].latest_video.map(|v| v.id.as_str()),
        Some("ok000000001")
    );
    assert!(!activity.contains_key("UC_bad"));
    let subs: Vec<&str> = state
        .visible_subscriptions_with_activity(&activity)
        .into_iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(subs, ["UC_ok"]);

    // Search and Channel listings remain unfiltered.
    assert_eq!(state.results.items().len(), 2);
    assert_eq!(state.page_videos.items().len(), 2);
}
