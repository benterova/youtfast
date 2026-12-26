use super::*;

#[test]
fn the_video_box_keeps_every_landscape_aspect_and_uses_16_9_for_portrait() {
    for aspect in [
        16.0 / 9.0,
        16.0 / 10.0,
        3.0 / 2.0,
        4.0 / 3.0,
        5.0 / 4.0,
        1.85,
        2.0,
        2.35,
        2.39,
        21.0 / 9.0,
    ] {
        let video = video_box(vec2(1280.0, 708.0), aspect);
        assert!(
            (video.x / video.y - aspect as f32).abs() < 0.001,
            "aspect {aspect} became {}x{}",
            video.x,
            video.y
        );
    }
    for aspect in [1.0, 4.0 / 5.0, 9.0 / 16.0] {
        let video = video_box(vec2(1280.0, 708.0), aspect);
        assert!(
            (video.x / video.y - 16.0 / 9.0).abs() < 0.001,
            "square or portrait aspect {aspect} must use the 16:9 box"
        );
    }
    for aspect in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e20, f64::MAX] {
        let video = video_box(vec2(1280.0, 708.0), aspect);
        assert!((video.x / video.y - 16.0 / 9.0).abs() < 0.001);
    }
    // YouTube's 360 px short-window target keeps 16:9 and 4:3 readable
    // when the column is wide enough; wider videos only get 240 px.
    let short = video_box(vec2(639.6, 305.5), 16.0 / 9.0);
    assert!((short.y - 360.0).abs() < 0.3);
    let four_three = video_box(vec2(639.6, 305.5), 4.0 / 3.0);
    assert!((four_three.x - 480.0).abs() < 0.1 && (four_three.y - 360.0).abs() < 0.1);
    let ultrawide = video_box(vec2(639.6, 200.0), 21.0 / 9.0);
    assert!((ultrawide.x - 560.0).abs() < 0.1 && (ultrawide.y - 240.0).abs() < 0.1);
}

#[test]
fn watch_columns_match_youtubes_aspect_cap_reserve_and_sidebar() {
    let wide = vec2(1757.0, 844.0);
    let sixteen_nine = watch_columns(wide, 16.0 / 9.0);
    assert!((sixteen_nine.video.x - 1280.0).abs() < 0.1);
    assert!((sixteen_nine.video.y - 720.0).abs() < 0.1);
    assert!((sixteen_nine.sidebar - 453.0).abs() < 0.1);
    assert!(sixteen_nine.indent.abs() < 0.1);
    assert!(sixteen_nine.large);

    let four_three = watch_columns(wide, 4.0 / 3.0);
    assert!((four_three.video.x - 1029.33).abs() < 0.1);
    assert!((four_three.video.y - 772.0).abs() < 0.1);
    assert!((four_three.sidebar - 600.0).abs() < 0.1);
    assert!((four_three.indent - 51.83).abs() < 0.1);
    assert!(four_three.large);

    let ultrawide = watch_columns(wide, 21.0 / 9.0);
    assert!((ultrawide.video.x - 1280.0).abs() < 0.1);
    assert!((ultrawide.video.y - 548.57).abs() < 0.1);
    assert!((ultrawide.sidebar - 453.0).abs() < 0.1);
    assert!(ultrawide.indent.abs() < 0.1);

    let portrait = watch_columns(wide, 9.0 / 16.0);
    assert!((portrait.video.x / portrait.video.y - 16.0 / 9.0).abs() < 0.001);

    let capped = watch_columns(vec2(2200.0, 1600.0), 16.0 / 9.0);
    assert!((capped.video.x - 1280.0).abs() < 0.1);
    assert!((capped.video.y - 720.0).abs() < 0.1);
    assert!((capped.sidebar - 600.0).abs() < 0.1);
    assert!((capped.indent - 148.0).abs() < 0.1);

    // A synthetic content area where the 380 px sidebar leaves 639.6 px
    // for the video. The 72 px reserve leaves 401.5 px: 16:9 is
    // width-limited, while 4:3 rises to 535x401.
    let small = vec2(1043.6, 473.5);
    let small_sixteen_nine = watch_columns(small, 16.0 / 9.0);
    assert!((small_sixteen_nine.video.x - 639.6).abs() < 0.2);
    assert!((small_sixteen_nine.video.y - 360.0).abs() < 0.3);
    assert!((small_sixteen_nine.sidebar - 380.0).abs() < 0.1);
    assert!(small_sixteen_nine.indent.abs() < 0.1);
    assert!(!small_sixteen_nine.large);

    let small_four_three = watch_columns(small, 4.0 / 3.0);
    assert!((small_four_three.video.x - 535.33).abs() < 0.2);
    assert!((small_four_three.video.y - 401.5).abs() < 0.2);
    assert!((small_four_three.sidebar - 484.27).abs() < 0.2);
    assert!(small_four_three.indent.abs() < 0.1);
    assert!(small_four_three.large);

    let small_ultrawide = watch_columns(small, 21.0 / 9.0);
    assert!((small_ultrawide.video.x - 639.6).abs() < 0.2);
    assert!((small_ultrawide.video.y - 274.1).abs() < 0.2);
    assert!((small_ultrawide.sidebar - 380.0).abs() < 0.1);
    assert!(small_ultrawide.indent.abs() < 0.1);
    assert!(!small_ultrawide.large);
}

#[test]
fn narrow_wide_layouts_are_width_limited_below_the_height_targets() {
    // At 1000 px the wide layout leaves 596 px for the video, narrower
    // than 16:9 at 360 px, so the width sets 335 px. The target applies
    // when the column permits it.
    let columns = watch_columns(vec2(1000.0, 300.0), 16.0 / 9.0);
    assert!((columns.video.x - 596.0).abs() < 0.1);
    assert!((columns.video.y - 335.25).abs() < 0.1);
    // Theater follows YouTube's viewport formula without a minimum.
    let theater = theater_columns(vec2(1000.0, 300.0));
    assert!((theater.video.x - 1000.0).abs() < 0.1);
    assert!((theater.video.y - 187.0).abs() < 0.1);
}

#[test]
fn theater_keeps_the_channel_row_above_the_fold_and_the_up_next_sidebar() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let related = Video::from_id("bbbbbbbbbbb".to_owned());
    let next = Video {
        title: "Demo".to_owned(),
        ..Video::from_id("ccccccccccc".to_owned())
    };
    let mut state = State {
        view: youtfast_core::model::View::Watch,
        watching: Some(Video::from_id("aaaaaaaaaaa".to_owned())),
        up_next: vec![next],
        details: Fetch::Ready(youtfast_core::model::Details {
            channel: Channel {
                id: "UCdemo".to_owned(),
                name: "Demo Channel".to_owned(),
                avatar: None,
            },
            subscribers: Some(1_234),
            related: vec![related],
            ..Default::default()
        }),
        ..State::default()
    };
    state.settings.theater = true;
    let status = Status {
        paused: true,
        video_aspect: 16.0 / 9.0,
        ..Status::default()
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
            ..Default::default()
        },
        |ui| {
            let mut actions = Vec::new();
            show(ui, &mut state, Some(&status), None, &mut actions);
        },
    );
    let video = output
        .shapes
        .iter()
        .filter_map(|shape| largest_black_rect(&shape.shape))
        .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
        .expect("the theater picture must be black");

    fn text_rect(shape: &egui::Shape, wanted: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == wanted => {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            egui::Shape::Text(_) => None,
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, wanted)),
            _ => None,
        }
    }
    let channel = output
        .shapes
        .iter()
        .find_map(|shape| text_rect(&shape.shape, "Demo Channel"))
        .expect("the channel row must be drawn");
    let up_next = output
        .shapes
        .iter()
        .find_map(|shape| text_rect(&shape.shape, "Up next"))
        .expect("theater must keep the Up next sidebar");
    output.textures_delta.clear();
    assert!((video.width() - 1232.0).abs() < 0.5);
    // The 1280x800 screen leaves 784 px after the panel's top margin;
    // theater keeps YouTube's 113 px strip below the picture.
    assert!((video.height() - 671.0).abs() < 0.5);
    assert!(
        channel.bottom() <= 800.0 - 20.0,
        "the channel row must stay above the fold, not at {channel:?}"
    );
    // The 380 px sidebar starts after the 828 px metadata column, not
    // under the full-width player.
    assert!(
        up_next.min.x > 800.0,
        "Up next must stay in the right column, not at {up_next:?}"
    );
}

#[test]
fn audio_only_keeps_the_thumbnail_at_16_9() {
    let status = Status {
        video_aspect: 4.0 / 3.0,
        ..Status::default()
    };
    let mut state = State::default();
    assert!((watch_aspect(&state, Some(&status)) - 4.0 / 3.0).abs() < 0.001);
    state.audio_only = true;
    assert!((watch_aspect(&state, Some(&status)) - 16.0 / 9.0).abs() < 0.001);

    state.audio_only = false;
    let idle = Status {
        video_aspect: 4.0 / 3.0,
        idle: true,
        ..Status::default()
    };
    assert!((watch_aspect(&state, Some(&idle)) - 16.0 / 9.0).abs() < 0.001);
    let unknown = Status::default();
    assert!((watch_aspect(&state, Some(&unknown)) - 16.0 / 9.0).abs() < 0.001);
}

#[test]
fn the_watch_page_draws_the_video_at_its_reported_aspect() {
    for aspect in [16.0 / 9.0, 4.0 / 3.0, 21.0 / 9.0] {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = State {
            view: youtfast_core::model::View::Watch,
            watching: Some(Video::from_id("aaaaaaaaaaa".to_owned())),
            details: Fetch::Ready(youtfast_core::model::Details::default()),
            ..State::default()
        };
        let status = Status {
            paused: true,
            video_aspect: aspect,
            ..Status::default()
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
                ..Default::default()
            },
            |ui| {
                let mut actions = Vec::new();
                show(ui, &mut state, Some(&status), None, &mut actions);
            },
        );
        let video = output
            .shapes
            .iter()
            .filter_map(|shape| largest_black_rect(&shape.shape))
            .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
            .expect("the video pane must be black");
        output.textures_delta.clear();
        assert!(
            (video.width() / video.height() - aspect as f32).abs() < 0.01,
            "aspect {aspect} drew a {}x{} pane",
            video.width(),
            video.height()
        );
        assert!(
            video.width() <= 1232.0 - SIDEBAR_WIDTH - GAP + 0.5,
            "the video must fit beside the Up next column"
        );
    }
}
