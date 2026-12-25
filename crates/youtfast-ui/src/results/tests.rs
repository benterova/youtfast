use super::*;

use egui::Key;

#[test]
fn moving_across_dates_respects_partial_rows() {
    let grid = Grid {
        frame: 0,
        view: View::Home,
        columns: 3,
        groups: vec![0, 5, 6],
    };
    for (from, key, to) in [
        (2, Key::J, 4),
        (4, Key::J, 5),
        (5, Key::J, 6),
        (8, Key::K, 5),
        (5, Key::K, 3),
        (4, Key::L, 4),
        (6, Key::H, 6),
        (6, Key::L, 7),
        (7, Key::J, 7),
        (0, Key::K, 0),
    ] {
        assert_eq!(grid.step(from, 9, key), to);
    }
}

#[test]
fn grid_shortcuts_target_the_video_in_the_rendered_column() {
    let videos: Vec<_> = (0..5).map(|i| Video::from_id(format!("{i:011}"))).collect();
    let target = videos[4].clone();
    let mut state = State {
        view: View::Channel,
        page_videos: Listing::Ready(videos),
        cursor: 1,
        cursor_active: true,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    ctx.run_ui(Default::default(), |ui| grid(ui, &state, 3, vec![]))
        .textures_delta
        .clear();
    for key in [Key::J, Key::Q, Key::W, Key::X, Key::Enter] {
        let modifiers = if key == Key::Enter {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::NONE
        };
        ctx.run_ui(
            egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                crate::keys::handle(ui.ctx(), &mut state, None, &mut actions);
                grid(ui, &state, 3, vec![]);
            },
        )
        .textures_delta
        .clear();
    }
    assert!(state.is_cursor(4));
    assert_eq!(
        actions,
        [
            Action::Enqueue {
                video: target.clone(),
                next: false
            },
            Action::ToggleWatchLater(target.clone()),
            Action::SelectVideo {
                id: target.id.clone(),
                index: 4,
                range: false
            },
            Action::OpenVideoTab(target)
        ]
    );
}

#[test]
fn fresh_grid_activates_first_card_consumes_keys_and_clamps_zero_columns() {
    let videos: Vec<_> = (0..6).map(|i| Video::from_id(format!("{i:011}"))).collect();
    let mut state = State {
        view: View::Channel,
        page_videos: Listing::Ready(videos),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let step_key = |state: &mut State, actions: &mut Vec<Action>, cols: usize, key: Key| {
        let mut still_pressed = false;
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                crate::keys::handle(ui.ctx(), state, None, actions);
                still_pressed = ui.input(|i| i.key_pressed(key));
                let _ = ui.button("focusable");
                grid(ui, state, cols, vec![]);
            },
        )
        .textures_delta
        .clear();
        still_pressed
    };

    // Zero columns clamps to 1 instead of panicking on division.
    ctx.run_ui(Default::default(), |ui| grid(ui, &state, 0, vec![]))
        .textures_delta
        .clear();
    assert!(!step_key(&mut state, &mut actions, 3, Key::J));
    assert!(state.is_cursor(0));

    // Second J advances by one row (3 columns) to card 3.
    assert!(!step_key(&mut state, &mut actions, 3, Key::J));
    assert!(state.is_cursor(3));

    // ArrowRight moves horizontally, consumes the key, and leaves focus unset.
    assert!(!step_key(&mut state, &mut actions, 3, Key::ArrowRight));
    assert!(state.is_cursor(4));
    assert!(ctx.memory(|m| m.focused().is_none()));
}

#[test]
fn recommendations_contribute_their_full_virtual_height_to_watch() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let state = State {
        view: View::Watch,
        ..Default::default()
    };
    let videos: Vec<_> = (0..100)
        .map(|i| Video::from_id(format!("{i:011}")))
        .collect();
    for large in [false, true] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(640., 480.),
                )),
                ..Default::default()
            },
            |ui| {
                let page = egui::ScrollArea::vertical().show(ui, |ui| {
                    rows(ui, &state, &videos, large, false, &mut Vec::new())
                });
                assert!(page.content_size.y >= 106. * videos.len() as f32);
            },
        )
        .textures_delta
        .clear();
    }
}

#[test]
fn loading_placeholders_keep_stable_geometry_at_phone_and_desktop_widths() {
    for width in [480.0, 1280.0] {
        for view in [
            youtfast_core::model::View::Home,
            youtfast_core::model::View::Results,
            youtfast_core::model::View::Channel,
            youtfast_core::model::View::Subscriptions,
            youtfast_core::model::View::Playlist,
        ] {
            let ctx = egui::Context::default();
            youtfast_appearance::theme::install_fonts(&ctx);
            let state = State {
                view,
                ..Default::default()
            };
            let mut previous = Vec::new();
            for frame in 0..3 {
                let mut rects = Vec::new();
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 720.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            rects = loading_placeholders(ui, &state);
                        });
                    },
                );
                output.textures_delta.clear();
                assert!(!rects.is_empty());
                assert!(rects.iter().all(|rect| rect.is_finite()
                    && rect.width() > 0.0
                    && rect.height() > 0.0
                    && rect.left() >= 0.0
                    && rect.right() <= width));
                if frame == 2 {
                    assert_eq!(
                        rects, previous,
                        "loading geometry moved for {view:?} at {width}"
                    );
                }
                previous = rects;
            }
            assert_eq!(
                youtfast_app::images::drawn_count(&ctx),
                0,
                "placeholders must not request real thumbnails"
            );
        }
    }
}

fn click_label(
    state: &State,
    label: &str,
    hint: Option<&str>,
    render: fn(&mut Ui, &State, &mut Vec<Action>),
) -> Vec<Action> {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let mut first = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| render(ui, state, &mut Vec::new()),
    );
    if let Some(hint) = hint {
        assert!(
            first.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::epaint::Shape::Text(text) if text.galley.text() == hint
            )),
            "missing {hint}"
        );
    }
    let position = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text) if text.galley.text().contains(label) => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("button {label} missing"));
    first.textures_delta.clear();
    let mut actions = Vec::new();
    for pressed in [true, false] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| render(ui, state, &mut actions),
        );
        output.textures_delta.clear();
    }
    actions
}

#[test]
fn retry_on_failed_typed_search_requests_a_refresh() {
    let mut state = State {
        view: youtfast_core::model::View::Results,
        search_query: "Rust".into(),
        ..Default::default()
    };
    state.search_options.kind = youtfast_youtube::innertube::SearchKind::Channels;
    state.results_channels = Listing::Failed("Falha temporária".into());
    assert_eq!(click_label(&state, "Retry", None, show), [Action::Refresh]);
}

#[test]
fn a_youtube_pause_disables_listing_retry_and_pagination_but_not_local_rows() {
    use std::time::{Duration, Instant};
    use youtfast_app::YouTubeRequestStatus;
    use youtfast_core::model::{Channel, FeedFilter, Fetch, View};

    let mut state = State {
        view: View::Results,
        results: Listing::Failed("Synthetic failure".into()),
        youtube_requests: YouTubeRequestStatus::PausedUntil(
            Instant::now() + Duration::from_secs(120),
        ),
        ..Default::default()
    };
    let countdown = Some("Try again in 2 min");
    assert!(click_label(&state, "Retry", countdown, show).is_empty());
    assert!(
        click_label(&state, "Load more", countdown, |ui, state, actions| {
            widgets::more_row(ui, state, &Fetch::Idle, true, actions);
        })
        .is_empty()
    );
    assert!(
        click_label(&state, "Retry", countdown, |ui, state, actions| {
            widgets::more_row(
                ui,
                state,
                &Fetch::Failed("Synthetic failure".into()),
                true,
                actions,
            );
        })
        .is_empty()
    );
    state.view = View::Home;
    state.feed_filter = FeedFilter::All;
    state.feed = Listing::Ready(vec![Video::from_id("synthetic00".into())]);
    state.feed_shown = 0;
    state.library.push_subscription(Channel::default());
    assert_eq!(
        click_label(&state, "Load more", None, super::super::library::home),
        [Action::LoadMore]
    );
}

#[test]
fn playlist_with_metadata_exposes_play_all_as_an_action() {
    let state = State {
        view: youtfast_core::model::View::Playlist,
        page: Some(youtfast_app::Page::Playlist {
            id: "synthetic-playlist".into(),
            name: "Título anterior".into(),
        }),
        playlist_details: Some(youtfast_youtube::innertube::PlaylistDetails {
            name: "Aulas de Rust".into(),
            channel: Some("Canal".into()),
            description: "Aprenda Rust".into(),
            videos: Some(30),
            ..Default::default()
        }),
        page_videos: Listing::Ready(vec![Video::from_id("aaaaaaaaaaa".into())]),
        ..Default::default()
    };
    assert_eq!(
        click_label(&state, "Play all", None, super::super::library::page),
        [Action::PlayPlaylist]
    );
}

fn scroll_to_footer_and_click(
    state: &State,
    width: f32,
    render: fn(&mut Ui, &State, &mut Vec<Action>),
) {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 720.0));
    let mut button = None;
    for frame in 0..40 {
        let mut events = vec![egui::Event::PointerMoved(egui::pos2(width / 2.0, 560.0))];
        if frame > 0 {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: egui::vec2(0.0, -1000.0),
                modifiers: egui::Modifiers::NONE,
            });
        }
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(frame as f64 / 10.0),
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| render(ui, state, &mut Vec::new()),
        );
        button = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text)
                if matches!(text.galley.text(), "Load more" | "Carregar mais") =>
            {
                let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                (shape.clip_rect.contains_rect(rect) && screen.contains_rect(rect)).then_some(rect)
            }
            _ => None,
        });
        output.textures_delta.clear();
        if button.is_some() {
            break;
        }
    }
    let rect =
        button.unwrap_or_else(|| panic!("continuation footer is unreachable at width {width}"));
    assert!(rect.bottom() <= screen.bottom() && rect.right() <= screen.right());
    let mut actions = Vec::new();
    for (frame, pressed) in [true, false].into_iter().enumerate() {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(5.0 + frame as f64 / 10.0),
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(rect.center()),
                    egui::Event::PointerButton {
                        pos: rect.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| render(ui, state, &mut actions),
        );
        output.textures_delta.clear();
    }
    // A list whose end shows also asks by itself.
    actions.retain(|action| *action != Action::PrefetchMore);
    assert_eq!(
        actions,
        [Action::LoadMore],
        "footer did not receive the click at width {width}"
    );
}

#[test]
fn channel_search_and_playlist_footers_are_reachable_and_clickable_after_long_lists() {
    let more = youtfast_youtube::innertube::More {
        ctoken: "synthetic-next-page".into(),
        endpoint: youtfast_youtube::innertube::ContinuationEndpoint::Browse,
        visitor_data: None,
        authenticated: false,
        ours: false,
        owner: None,
    };
    let mut channels = State {
        view: youtfast_core::model::View::Results,
        results_more: Some(more.clone()),
        ..Default::default()
    };
    channels.search_options.kind = youtfast_youtube::innertube::SearchKind::Channels;
    channels.results_channels = Listing::Ready(
        (0..60)
            .map(|index| youtfast_core::model::Channel {
                id: format!("UC{index:022}"),
                name: format!("Canal {index}"),
                avatar: None,
            })
            .collect(),
    );
    let playlist = State {
        view: youtfast_core::model::View::Playlist,
        page: Some(youtfast_app::Page::Playlist {
            id: "synthetic-playlist".into(),
            name: "Playlist sintética".into(),
        }),
        page_more: Some(more),
        page_videos: Listing::Ready(
            (0..60)
                .map(|index| Video::from_id(format!("{index:011}")))
                .collect(),
        ),
        ..Default::default()
    };
    for width in [480.0, 1280.0] {
        scroll_to_footer_and_click(&channels, width, show);
        scroll_to_footer_and_click(&playlist, width, super::super::library::page);
        let mut empty = State {
            view: youtfast_core::model::View::Playlist,
            page: playlist.page.clone(),
            page_videos: Listing::Ready(Vec::new()),
            ..State::default()
        };
        empty.page_more = playlist.page_more.clone();
        scroll_to_footer_and_click(&empty, width, super::super::library::page);
    }
}

#[test]
fn rows_with_nested_controls_keep_their_identity_when_scrolled() {
    let ctx = egui::Context::default();
    let mut ids = Vec::new();
    for offset in [0.0, 200.0] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 480.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| {
                            virtual_rows(ui, 32.0, 1000, None, |ui, index| {
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 32.0),
                                    egui::Sense::click(),
                                );
                                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                                inner.label("nested control");
                                if index == 7 {
                                    ids.push(response.id);
                                }
                            });
                        });
                });
            },
        );
        output.textures_delta.clear();
    }
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0], ids[1]);
}

#[test]
fn only_visible_rows_and_a_small_margin_are_laid_out() {
    assert_eq!(visible_rows(0.0, 400.0, 100.0, 1000), 0..5);
    assert_eq!(visible_rows(99000.0, 100000.0, 100.0, 1000), 989..1000);
    assert_eq!(visible_rows(-500.0, -100.0, 100.0, 1000), 0..0);
    assert_eq!(visible_rows(-500.0, -10.0, 100.0, 1000), 0..1);
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let state = State::default();
    let videos: Vec<_> = (0..1000)
        .map(|index| Video::from_id(format!("{index:011}")))
        .collect();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| video_rows(ui, &state, &videos, &mut Vec::new()));
        },
    );
    output.textures_delta.clear();
    let drawn = youtfast_app::images::drawn_count(&ctx);
    assert!(drawn > 0 && drawn < 10, "drawn thumbnails: {drawn}");
}

#[test]
fn keyboard_selection_reaches_an_offscreen_row_and_the_footer_stays_in_the_flow() {
    let ctx = egui::Context::default();
    let mut seen = false;
    let mut footer = false;
    for frame in 0..60 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(frame as f64 / 10.0),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 480.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        virtual_rows(ui, 106.0, 1000, (frame == 1).then_some(999), |ui, index| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 106.0),
                                egui::Sense::hover(),
                            );
                            if index == 999 && ui.is_rect_visible(rect) {
                                seen = true;
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 32.0),
                            egui::Sense::hover(),
                        );
                        footer |= ui.is_rect_visible(rect);
                        if frame == 30 {
                            ui.scroll_to_rect(rect, Some(egui::Align::BOTTOM));
                        }
                    });
                });
            },
        );
        output.textures_delta.clear();
    }
    assert!(seen, "the selected row never reached the viewport");
    assert!(footer, "the continuation footer never reached the viewport");
}

#[test]
fn selection_mode_toggles_cards_instead_of_opening_and_shows_top_bar() {
    let mut videos = vec![
        Video::from_id("sel00000001".into()),
        Video::from_id("sel00000002".into()),
    ];
    videos[0].title = "First selectable video".into();
    videos[1].title = "Second selectable video".into();
    let mut state = State {
        view: View::Results,
        results: Listing::Ready(videos),
        ..Default::default()
    };

    // Clicking Select in the header toggles selection mode.
    assert_eq!(
        click_label(&state, "Select", None, show),
        [Action::ToggleSelectionMode]
    );

    // Enter selection mode and select the first row: top bar appears and clicking a card
    // emits SelectVideo instead of Open.
    state.selection.enter(View::Results);
    let actions = click_label(&state, "First selectable video", Some("0 selected"), show);
    assert_eq!(
        actions,
        [Action::SelectVideo {
            id: "sel00000001".into(),
            index: 0,
            range: false,
        }]
    );

    state.select_video("sel00000001", 0, false);
    assert_eq!(
        click_label(&state, "Add to queue", Some("1 selected"), show),
        [Action::EnqueueSelected]
    );
    assert_eq!(
        click_label(&state, "Watch later", Some("1 selected"), show),
        [Action::AddSelectedToWatchLater]
    );
    assert_eq!(
        click_label(&state, "Clear", Some("1 selected"), show),
        [Action::ClearSelection]
    );

    // Download button in selection bar appears only when downloads are enabled.
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| show(ui, &state, &mut Vec::new()),
    );
    out.textures_delta.clear();
    assert!(
        !out.shapes.iter().any(|shape| matches!(&shape.shape, egui::epaint::Shape::Text(text) if text.galley.text() == "Download")),
        "Download button must be hidden while downloads are disabled"
    );

    state.settings.downloads.notice_accepted = true;
    state.settings.downloads.enabled = true;
    assert_eq!(
        click_label(&state, "Download", Some("1 selected"), show),
        [Action::DownloadSelected]
    );
}
