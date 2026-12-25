use super::*;

fn search_items(kind: innertube::SearchKind, id: &str) -> PageItems {
    match kind {
        innertube::SearchKind::Videos => PageItems::Videos(vec![Video::from_id(id.into())]),
        innertube::SearchKind::Channels => PageItems::Channels(vec![Channel {
            id: id.into(),
            name: format!("Canal {id}"),
            avatar: None,
        }]),
        innertube::SearchKind::Playlists => PageItems::Playlists(vec![PlaylistSummary {
            id: id.into(),
            name: format!("Playlist {id}"),
            thumbnail: None,
            channel: None,
            videos: Some(2),
        }]),
    }
}

fn search_ids(state: &State) -> Vec<&str> {
    match state.search_options.kind {
        innertube::SearchKind::Videos => state
            .results
            .items()
            .iter()
            .map(|row| row.id.as_str())
            .collect(),
        innertube::SearchKind::Channels => state
            .results_channels
            .items()
            .iter()
            .map(|row| row.id.as_str())
            .collect(),
        innertube::SearchKind::Playlists => state
            .results_playlists
            .items()
            .iter()
            .map(|row| row.id.as_str())
            .collect(),
    }
}

#[test]
fn retry_search_keeps_the_submitted_query_and_all_filter_choices() {
    let options = innertube::SearchOptions {
        kind: innertube::SearchKind::Videos,
        order: innertube::SearchOrder::Views,
        date: innertube::SearchDate::Week,
        length: innertube::SearchLength::Long,
        live: true,
    };
    let mut state = State {
        query: "Texto ainda não enviado".into(),
        search_query: "Rust".into(),
        search_options: options,
        ..Default::default()
    };
    state.start_search();
    state.fill_search(Err("Falha temporária".into()));
    assert!(matches!(state.results, Listing::Failed(_)));
    let Some(Request::Search {
        query,
        options: sent,
    }) = state.search_request()
    else {
        panic!("retry must search again")
    };
    assert_eq!(query, "Rust");
    assert_eq!(sent, options);
    state.start_search();
    assert!(matches!(state.results, Listing::Loading));
    state.search_query.clear();
    assert!(state.search_request().is_none());
}

#[test]
fn changing_search_kind_discards_old_rows_and_continuations_before_loading() {
    for &kind in innertube::SearchKind::ALL {
        let mut state = State {
            results: Listing::Ready(vec![Video::from_id("old".into())]),
            results_channels: Listing::Ready(vec![Channel::default()]),
            results_playlists: Listing::Ready(vec![PlaylistSummary {
                id: "old".into(),
                name: "Old".into(),
                thumbnail: None,
                channel: None,
                videos: None,
            }]),
            results_more: Some(more("old-page")),
            results_more_state: Fetch::Failed("old error".into()),
            ..Default::default()
        };
        state.search_options.kind = kind;
        state.start_search();
        assert!(
            state.results.items().is_empty()
                && state.results_channels.items().is_empty()
                && state.results_playlists.items().is_empty()
        );
        assert!(state.results_more.is_none());
        assert!(matches!(state.results_more_state, Fetch::Idle));
        match kind {
            innertube::SearchKind::Videos => assert!(matches!(state.results, Listing::Loading)),
            innertube::SearchKind::Channels => {
                assert!(matches!(state.results_channels, Listing::Loading))
            }
            innertube::SearchKind::Playlists => {
                assert!(matches!(state.results_playlists, Listing::Loading))
            }
        }
    }
}

#[test]
fn every_search_kind_keeps_loaded_rows_when_paging_fails_and_can_retry() {
    for &kind in innertube::SearchKind::ALL {
        let mut state = State::default();
        state.search_options.kind = kind;
        state.start_search();
        state.fill_search(Ok(Payload::Search {
            items: search_items(kind, "first"),
            channel_meta: Vec::new(),
            more: Some(more("page-2")),
        }));
        assert_eq!(search_ids(&state), ["first"]);
        let Some((
            Slot::Search,
            Request::MoreSearch {
                more: next,
                kind: sent,
            },
        )) = state.search_continuation()
        else {
            panic!("missing typed continuation")
        };
        assert_eq!(sent, kind);
        assert_eq!(next.ctoken, "page-2");
        state.results_more_state = Fetch::Loading;
        assert!(state.search_continuation().is_none());
        state.fill_search(Err("Falha na próxima página".into()));
        assert!(matches!(state.results_more_state, Fetch::Failed(_)));
        assert_eq!(search_ids(&state), ["first"]);
        assert!(state.search_continuation().is_some());
        state.results_more_state = Fetch::Loading;
        state.fill_search(Ok(Payload::More {
            items: search_items(kind, "second"),
            channel_meta: Vec::new(),
            more: None,
        }));
        assert_eq!(search_ids(&state), ["first", "second"]);
        assert!(state.search_continuation().is_none());
        assert!(matches!(state.results_more_state, Fetch::Idle));
    }
}

#[test]
fn first_page_failure_targets_the_selected_search_kind() {
    for &kind in innertube::SearchKind::ALL {
        let mut state = State::default();
        state.search_options.kind = kind;
        state.start_search();
        state.fill_search(Err("Serviço indisponível".into()));
        match kind {
            innertube::SearchKind::Videos => {
                assert!(matches!(state.results, Listing::Failed(_)))
            }
            innertube::SearchKind::Channels => {
                assert!(matches!(state.results_channels, Listing::Failed(_)))
            }
            innertube::SearchKind::Playlists => {
                assert!(matches!(state.results_playlists, Listing::Failed(_)))
            }
        }
        assert!(matches!(state.results_more_state, Fetch::Idle));
    }
}

#[test]
fn playlist_metadata_and_video_order_land_together_without_replacing_the_page_identity() {
    let page = Page::Playlist {
        id: "playlist-id".into(),
        name: "Nome conhecido".into(),
    };
    let mut state = State {
        view: View::Playlist,
        page: Some(page.clone()),
        ..Default::default()
    };
    let details = innertube::PlaylistDetails {
        name: "Nome atualizado".into(),
        description: "Descrição".into(),
        channel: Some("Canal".into()),
        videos: Some(30),
        ..Default::default()
    };
    state.fill_playlist(
        details.clone(),
        vec![
            Video::from_id("first".into()),
            Video::from_id("second".into()),
        ],
        Some(more("next")),
    );
    assert_eq!(state.page, Some(page));
    assert_eq!(state.playlist_details.as_ref(), Some(&details));
    assert_eq!(
        state
            .page_videos
            .items()
            .iter()
            .map(|video| video.id.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
    assert_eq!(state.page_more.as_ref().unwrap().ctoken, "next");
    assert!(matches!(state.page_more_state, Fetch::Idle));
}

#[test]
fn channel_header_completes_a_channel_opened_from_a_link() {
    let linked =
        youtfast_core::links::channel_from_link("https://www.youtube.com/@BlenderStudio").unwrap();
    let mut state = State {
        view: View::Channel,
        page: Some(Page::Channel(linked)),
        ..Default::default()
    };
    let header = ChannelHeader {
        id: "UCz75RVbH8q2jdBJ4SnwuZZQ".into(),
        name: "Blender Studio".into(),
        handle: Some("@BlenderStudio".into()),
        avatar: Some("https://yt3.ggpht.com/avatar".into()),
        ..Default::default()
    };
    state.fill_channel_page(
        header,
        PageItems::Videos(vec![Video::from_id("aaaaaaaaaaa".into())]),
        None,
    );
    assert_eq!(
        state.page,
        Some(Page::Channel(Channel {
            id: "UCz75RVbH8q2jdBJ4SnwuZZQ".into(),
            name: "Blender Studio".into(),
            avatar: Some("https://yt3.ggpht.com/avatar".into()),
        }))
    );
}

#[test]
fn about_completes_channel_links_when_the_initial_videos_response_is_superseded() {
    for link in [
        "https://youtube.com/@ExampleChannel",
        "https://youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa",
        "https://youtube.com/c/ExampleChannel",
        "https://youtube.com/user/ExampleChannel",
    ] {
        let linked = youtfast_core::links::channel_from_link(link).unwrap();
        let mut state = State {
            view: View::Channel,
            page: Some(Page::Channel(linked.clone())),
            channel_tab: ChannelTab::About,
            channel_about: Fetch::Loading,
            page_videos: Listing::Loading,
            ..Default::default()
        };
        assert!(matches!(
            state.channel_about_request(linked.id.clone()),
            Request::ChannelAbout { id, needs_header: true } if id == linked.id
        ));
        let header = ChannelHeader {
            id: "UCaaaaaaaaaaaaaaaaaaaaaa".into(),
            name: "Example Channel".into(),
            avatar: Some("https://example.com/avatar.png".into()),
            has_shorts: true,
            has_live: true,
            ..Default::default()
        };
        let about = ChannelAbout {
            description: "Channel description".into(),
            ..Default::default()
        };
        // Only About's response arrives: the initial Videos generation
        // is obsolete, so it cannot supply the missing header.
        state.fill_channel_about(Some(header.clone()), about.clone());
        assert_eq!(state.channel_tab, ChannelTab::About);
        assert_eq!(state.channel_header, Some(header.clone()));
        assert_eq!(
            state.page,
            Some(Page::Channel(Channel {
                id: header.id,
                name: header.name,
                avatar: header.avatar,
            })),
            "{link}"
        );
        assert!(matches!(state.channel_about, Fetch::Ready(ref value) if value == &about));
        let header = state.channel_header.as_ref().unwrap();
        assert!(header.has_shorts && header.has_live);
    }
}

#[test]
fn about_reuses_an_existing_header_and_keeps_tab_rows_and_continuations() {
    let header = ChannelHeader {
        id: "UCaaaaaaaaaaaaaaaaaaaaaa".into(),
        name: "Example Channel".into(),
        ..Default::default()
    };
    let mut state = State {
        view: View::Channel,
        page: Some(Page::Channel(Channel {
            id: header.id.clone(),
            name: header.name.clone(),
            avatar: None,
        })),
        channel_tab: ChannelTab::About,
        ..Default::default()
    };
    state.fill_channel_page(
        header.clone(),
        PageItems::Videos(vec![Video::from_id("aaaaaaaaaaa".into())]),
        Some(more("next")),
    );
    assert!(matches!(
        state.channel_about_request(header.id.clone()),
        Request::ChannelAbout {
            needs_header: false,
            ..
        }
    ));
    state.fill_channel_about(None, ChannelAbout::default());
    assert_eq!(state.channel_header, Some(header));
    assert_eq!(state.page_videos.items()[0].id, "aaaaaaaaaaa");
    assert_eq!(state.page_more.as_ref().unwrap().ctoken, "next");
    assert!(matches!(state.channel_about, Fetch::Ready(_)));
}

#[test]
fn an_import_cannot_restore_history_cleared_while_it_was_parsing() {
    let mut state = State::default();
    let json = br#"{"version":1,"history":[{"video":{"id":"aaaaaaaaaaa","title":"Old"},"at":1}]}"#;
    let started = 1;
    state
        .library
        .record_watch(Video::from_id("aaaaaaaaaaa".into()), 1);
    state.library.clear_history();
    let current = 2;

    let parsed = youtfast_storage::backup::parse_reader(json.as_slice());
    assert!(state.prepare_import(parsed, started, current).is_none());
    assert!(state.library.history().is_empty());
    assert!(state.notice.as_deref().unwrap().contains("Retry"));
    assert!(matches!(
        state.prepare_import(Ok(Import::default()), current, current),
        Some(Command::MergeImport { revision: 2, .. })
    ));
}

#[test]
fn an_import_cannot_restore_history_cleared_while_it_was_merging() {
    let mut state = State::default();
    let mut old = Library::default();
    old.record_watch(Video::from_id("old-history".into()), 1);
    assert!(!state.accept_import(old, (0, 1, 0), 1, 2, &mut HashMap::new()));
    assert!(state.library.history().is_empty());
    assert!(state.notice.unwrap().contains("Retry"));
}

#[test]
fn accepting_a_backup_import_with_watch_later_reports_all_three_counts() {
    let mut state = State::default();
    let mut imported = Library::default();
    imported.toggle_watch_later(Video::from_id("wl000000001".into()));
    assert!(state.accept_import(imported, (2, 3, 1), 4, 4, &mut HashMap::new()));
    assert_eq!(state.library.watch_later().len(), 1);
    assert_eq!(
        state.notice.as_deref(),
        Some("Imported 2 new subscriptions, 3 new videos of history, and 1 Watch later videos.")
    );
}

#[test]
fn a_second_shelf_copy_supplies_the_owner_for_channel_blocks() {
    let mut state = State::default();
    assert!(state.library.block_channel(Channel {
        id: "UC_blocked".into(),
        name: "Blocked".into(),
        avatar: None,
    }));
    let short = Video {
        short: true,
        ..Video::from_id("bbbbbbbbbbb".into())
    };
    merge_feed_page(&mut Vec::new(), state.shorts.items_mut(), vec![short]);
    assert!(state.shows_feed_video(&state.shorts.items()[0]));
    let shorts = state.shorts.items_mut();
    merge_shelf(
        shorts,
        vec![Video {
            channel_id: Some("UC_blocked".into()),
            short: true,
            ..Video::from_id("bbbbbbbbbbb".into())
        }],
    );
    assert_eq!(shorts.len(), 1);
    assert!(!state.shows_feed_video(&state.shorts.items()[0]));
}

#[test]
fn signing_in_defers_home_load_and_marks_active_tab_loading() {
    let mut state = State {
        account: AccountState::SigningIn,
        feed_filter: FeedFilter::ForYou,
        ..State::default()
    };
    assert!(state.defer_home_load_for_sign_in());
    assert!(matches!(state.for_you, Listing::Loading));
    assert!(matches!(state.feed, Listing::Idle));

    let mut feed_state = State {
        account: AccountState::SigningIn,
        feed_filter: FeedFilter::All,
        ..State::default()
    };
    assert!(feed_state.defer_home_load_for_sign_in());
    assert!(matches!(feed_state.feed, Listing::Loading));
    assert!(matches!(feed_state.for_you, Listing::Idle));

    let mut signed_out = State::default();
    assert!(!signed_out.defer_home_load_for_sign_in());
    assert!(matches!(signed_out.for_you, Listing::Idle));
}

#[test]
fn home_defers_subscription_feed_only_while_visible_for_you_is_loading() {
    let mut state = State {
        view: View::Home,
        feed_filter: FeedFilter::ForYou,
        for_you: Listing::Loading,
        feed: Listing::Idle,
        ..State::default()
    };
    assert!(state.should_defer_home_feed());
    assert!(state.needs_deferred_home_feed());

    state.for_you = Listing::Ready(Vec::new());
    assert!(!state.should_defer_home_feed());
    assert!(state.needs_deferred_home_feed());

    state.feed = Listing::Loading;
    assert!(!state.needs_deferred_home_feed());

    state.for_you = Listing::Loading;
    state.feed_filter = FeedFilter::All;
    assert!(!state.should_defer_home_feed());

    state.feed = Listing::Idle;
    state.account = AccountState::SigningIn;
    assert!(!state.needs_deferred_home_feed());
}

#[test]
fn merge_partial_for_you_pins_visible_head_refreshes_metadata_and_reconciles_selection() {
    let existing: Vec<Video> = (0..12)
        .map(|i| Video {
            title: format!("Stale {i}"),
            ..Video::from_id(format!("early-{i}"))
        })
        .collect();
    let final_videos = vec![
        Video::from_id("late-top".into()),
        Video {
            title: "Fresh 2".into(),
            ..Video::from_id("early-2".into())
        },
        Video::from_id("early-11".into()),
        Video::from_id("late-extra".into()),
    ];
    let merged = merge_partial_for_you(&existing, final_videos);
    let ids: Vec<&str> = merged.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "early-0",
            "early-1",
            "early-2",
            "early-3",
            "early-4",
            "early-5",
            "early-6",
            "early-7",
            "early-8",
            "early-9",
            "late-top",
            "early-11",
            "late-extra",
        ]
    );
    assert_eq!(merged[2].title, "Fresh 2");

    let mut selection = Selection::default();
    selection.toggle(View::Home, "early-2", 2);
    selection.toggle(View::Home, "early-10", 10);
    selection.retain_after_partial_merge(&merged, STABLE_PARTIAL_HEAD);
    assert_eq!(selection.ids(), ["early-2"]);
    assert!(selection.contains("early-2"));
    assert!(!selection.contains("early-10"));
    assert_eq!(selection.anchor, None);

    let mut pinned_anchor = Selection::default();
    pinned_anchor.toggle(View::Home, "early-2", 2);
    pinned_anchor.retain_after_partial_merge(&merged, STABLE_PARTIAL_HEAD);
    assert_eq!(pinned_anchor.anchor, Some(2));
}

#[test]
fn home_defers_subscription_feed_while_partial_for_you_is_still_running() {
    let state = State {
        view: View::Home,
        feed_filter: FeedFilter::ForYou,
        for_you: Listing::Ready(vec![Video::from_id("early".into())]),
        for_you_partial: true,
        feed: Listing::Idle,
        ..State::default()
    };
    assert!(state.should_defer_home_feed());
}

#[test]
fn a_continuation_page_splits_shorts_and_skips_repeats() {
    let mut feed = vec![Video::from_id("a".to_owned())];
    let mut shorts = Vec::new();
    let mut new = Video::from_id("b".to_owned());
    new.short = true;
    let page = vec![
        Video::from_id("a".to_owned()),
        new,
        Video::from_id("c".to_owned()),
    ];
    assert_eq!(merge_feed_page(&mut feed, &mut shorts, page), 1);
    assert_eq!(
        feed.iter()
            .map(|video| video.id.as_str())
            .collect::<Vec<_>>(),
        ["a", "c"]
    );
    assert_eq!(
        shorts
            .iter()
            .map(|video| video.id.as_str())
            .collect::<Vec<_>>(),
        ["b"]
    );
}

#[test]
fn a_search_shows_as_waiting_until_it_is_answered_or_fails() {
    let mut state = State {
        search_query: "garden".into(),
        ..Default::default()
    };
    assert_eq!(state.search_waits(), None);
    state.start_search();
    assert_eq!(state.search_waits(), Some(false));
    state.fill_search(Err("The request timed out. Retry.".into()));
    assert_eq!(state.search_waits(), None);
    assert!(matches!(state.results, Listing::Failed(_)));
    // An answer that was only late replaces the failure.
    state.fill_search(Ok(Payload::Search {
        items: search_items(innertube::SearchKind::Videos, "aaaaaaaaaaa"),
        channel_meta: Vec::new(),
        more: None,
    }));
    assert_eq!(search_ids(&state), ["aaaaaaaaaaa"]);
    state.results_more_state = Fetch::Loading;
    assert_eq!(state.search_waits(), Some(true));
    state.fill_search(Err("The request timed out. Retry.".into()));
    assert_eq!(state.search_waits(), None);
    assert_eq!(search_ids(&state), ["aaaaaaaaaaa"], "the rows stay");
}
