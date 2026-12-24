use std::time::Duration;

use super::*;
use egui::pos2;

const WINDOW: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2 { x: 800.0, y: 600.0 },
};

/// One frame at `time`. Returns its shapes and whether another one is wanted.
fn frame(ctx: &Context, time: f64, contents: impl FnMut(&mut Ui)) -> (Vec<ClippedShape>, bool) {
    crate::tablet::switch_on(ctx);
    let input = egui::RawInput {
        screen_rect: Some(WINDOW),
        time: Some(time),
        ..Default::default()
    };
    let output = ctx.run_ui(input, contents);
    let wanted = output
        .viewport_output
        .values()
        .any(|viewport| viewport.repaint_delay < Duration::from_secs(1));
    (output.shapes, wanted)
}

/// A context past the frames that egui asks for by itself.
fn context() -> Context {
    let ctx = Context::default();
    for step in 0..4 {
        frame(&ctx, f64::from(step) * 0.01, |_| {});
    }
    ctx
}

fn color(shapes: &[ClippedShape], place: Rect) -> Option<(Rect, Rect, Color32)> {
    shapes.iter().find_map(|clipped| match &clipped.shape {
        Shape::Rect(rect) if (rect.rect.size() - place.size()).length() < 0.01 => {
            Some((rect.rect, clipped.clip_rect, rect.fill))
        }
        _ => None,
    })
}

#[test]
fn time_counts_not_frames_and_a_long_frame_does_not_jump() {
    let mut clock = Clock::default();
    assert_eq!(clock.tick(100.0), 0.0, "however long nothing moved");
    assert!((clock.tick(100.011) - 0.011).abs() < 1e-5);
    assert_eq!(clock.tick(103.0), LONGEST as f32);
    clock.stop();
    assert_eq!(clock.tick(200.0), 0.0);
}

#[test]
fn a_glide_is_the_same_at_60_and_90_hertz_and_never_swings_past() {
    let run = |rate: f32| {
        let mut glide = Glide::rest(0.0);
        glide.to = 1.0;
        let mut last = 0.0;
        for _ in 0..(rate * 0.2) as usize {
            glide.step(1.0 / rate, 0.001);
            assert!(glide.at >= last && glide.at <= 1.0);
            last = glide.at;
        }
        glide
    };
    assert!((run(60.0).at - run(90.0).at).abs() < 0.001);
    let mut glide = run(60.0);
    for _ in 0..60 {
        glide.step(1.0 / 60.0, 0.001);
    }
    assert_eq!(glide, Glide::rest(1.0), "it arrives and rests");
}

#[test]
fn a_glide_that_is_turned_back_goes_on_from_where_it_is_with_its_speed() {
    let mut glide = Glide::rest(0.0);
    glide.to = 1.0;
    glide.step(0.06, 0.001);
    let before = glide;
    glide.to = 0.0;
    glide.step(0.001, 0.001);
    assert!((glide.at - before.at).abs() < 0.02, "no jump");
    assert!(glide.speed > 0.0, "it still has its speed");
    for _ in 0..200 {
        glide.step(0.01, 0.001);
    }
    assert_eq!(glide, Glide::rest(0.0));
}

#[test]
fn a_fade_can_turn_at_any_time() {
    let mut fade = Fade::default();
    fade.step(true, 0.08, 0.16, 0.12);
    assert!((fade.0 - 0.5).abs() < 1e-5);
    fade.step(false, 0.03, 0.16, 0.12);
    assert!((fade.0 - 0.25).abs() < 1e-5);
    fade.step(false, 9.0, 0.16, 0.12);
    assert_eq!(fade.0, 0.0);
    assert!(!fade.moving(false) && fade.moving(true));
}

#[test]
fn only_one_quick_movement_has_a_mean_speed() {
    assert_eq!(quick(vec2(0.0, -140.0), 0.1), vec2(0.0, -1400.0));
    assert_eq!(quick(vec2(0.0, 300.0), 1.0), Vec2::ZERO);
    assert!(quick(vec2(30.0, 0.0), 0.0).x <= 1000.0, "within one frame");
}

#[test]
fn what_is_revealed_leaves_as_it_was_and_then_nothing_is_drawn() {
    let ctx = context();
    let place = Rect::from_min_size(pos2(100.0, 100.0), vec2(50.0, 20.0));
    let show = |time: f64, shown: bool| {
        frame(&ctx, time, |ui| {
            Reveal::new("a", shown).show(ui, |ui| {
                ui.painter().rect_filled(place, 0.0, Color32::WHITE);
            });
        })
    };
    let alpha = |shapes: &[ClippedShape]| color(shapes, place).map_or(0, |found| found.2.a());
    assert_eq!(alpha(&show(1.0, false).0), 0);
    assert!(show(1.01, true).1, "it comes");
    let (shapes, wanted) = show(1.05, true);
    let half = alpha(&shapes);
    assert!(half > 0 && half < 255 && wanted);
    // Turned back on its way: from there, not from the start.
    let turned = alpha(&show(1.055, false).0);
    assert!(turned > 0 && turned <= half);
    let (shapes, wanted) = show(1.10, true);
    assert!(alpha(&shapes) > turned && wanted);
    for step in 0..6 {
        show(1.15 + f64::from(step) * 0.05, true);
    }
    let (shapes, wanted) = show(1.5, true);
    assert!(alpha(&shapes) == 255 && !wanted, "at rest nothing is drawn");
    show(1.51, false);
    let (shapes, wanted) = show(1.55, false);
    assert!(alpha(&shapes) > 0 && wanted, "its last shapes fade");
    for step in 0..6 {
        show(1.6 + f64::from(step) * 0.05, false);
    }
    let (shapes, wanted) = show(2.0, false);
    assert!(alpha(&shapes) == 0 && !wanted);
}

#[test]
fn what_was_left_with_its_page_does_not_fade_out_when_that_comes_back() {
    let ctx = context();
    let mut painted = 0;
    let mut show = |time: f64, shown: bool| {
        frame(&ctx, time, |ui| {
            Reveal::new("a", shown).show(ui, |ui| {
                ui.painter().rect_filled(WINDOW, 0.0, Color32::WHITE);
                painted += 1;
            });
        })
    };
    show(1.0, true);
    show(1.05, true);
    frame(&ctx, 1.1, |_| {});
    frame(&ctx, 1.2, |_| {});
    let (shapes, wanted) = show(1.3, false);
    assert!(color(&shapes, WINDOW).is_none() && !wanted);
}

#[test]
fn a_change_of_value_counts_and_the_first_one_does_not() {
    let ctx = context();
    let at = |time: f64, value: u32| {
        let mut part = 0.0;
        let (_, wanted) = frame(&ctx, time, |ui| {
            part = since_change(ui.ctx(), Id::new("a"), value, 0.1);
        });
        (part, wanted)
    };
    assert_eq!(at(1.0, 1), (1.0, false));
    assert_eq!(at(1.1, 2), (0.0, true));
    let (part, wanted) = at(1.13, 2);
    assert!((part - 0.3).abs() < 0.01 && wanted);
    at(1.17, 2);
    assert_eq!(at(1.22, 2).0, 1.0);
    // egui draws one more frame after the last one that was asked for.
    assert_eq!(at(1.23, 2), (1.0, false));
}

#[test]
fn a_symbol_swells_when_it_is_switched_on_and_not_off() {
    let ctx = context();
    let at = |time: f64, on: bool| {
        let mut size = 0.0;
        frame(&ctx, time, |ui| size = pop(ui.ctx(), Id::new("a"), on));
        size
    };
    assert_eq!(at(1.0, false), 1.0);
    at(1.01, true);
    assert!(at(1.05, true) > 1.0);
    at(1.06, false);
    assert_eq!(at(1.07, false), 1.0);
}

#[test]
fn pictures_fade_in_only_when_they_were_waited_for() {
    let ctx = context();
    let at = |time: f64, name: &str, ready: bool| {
        let mut part = 0.0;
        frame(&ctx, time, |ui| {
            part = arrival(ui.ctx(), Id::new(name), ready)
        });
        part
    };
    assert_eq!(at(1.0, "cached", true), 1.0);
    assert_eq!(at(1.0, "slow", false), 0.0);
    assert_eq!(at(3.0, "slow", true), 0.0);
    let half = at(3.06, "slow", true);
    assert!((half - 0.5).abs() < 0.01);
    assert_eq!(at(3.13, "slow", true), 1.0);
    assert_eq!(at(3.15, "slow", true), 1.0);
}

#[test]
fn a_part_opens_over_time_and_what_grows_by_itself_does_not() {
    let ctx = context();
    let height = |time: f64, open: bool, tall: f32| {
        let mut height = 0.0;
        let (_, wanted) = frame(&ctx, time, |ui| {
            let top = ui.next_widget_position().y;
            unfold(ui, Id::new("a"), open, |ui| {
                ui.allocate_exact_size(vec2(100.0, tall), egui::Sense::hover());
            });
            height = ui.min_rect().bottom() - top;
        });
        (height, wanted)
    };
    assert_eq!(height(1.0, false, 20.0), (20.0, false));
    assert_eq!(height(1.1, false, 40.0), (40.0, false), "it grew by itself");
    let (start, wanted) = height(1.2, true, 240.0);
    assert!(start < 60.0 && wanted);
    let (later, _) = height(1.25, true, 240.0);
    assert!(later > start && later < 240.0);
    let (back, _) = height(1.26, false, 40.0);
    assert!(
        back > 40.0 && back <= later + 40.0,
        "turned back from there"
    );
    for step in 0..20 {
        height(1.3 + f64::from(step) * 0.05, false, 40.0);
    }
    assert_eq!(height(2.5, false, 40.0), (40.0, false));
}

fn rows(ctx: &Context, time: f64, names: &[&str]) -> (Vec<(String, f32)>, bool) {
    let clip = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 300.0));
    let (shapes, wanted) = frame(ctx, time, |ui| {
        ui.set_clip_rect(clip);
        list(ui, Id::new("rows"), Pos2::ZERO, |ui| {
            for (index, row) in names.iter().enumerate() {
                let at = pos2(0.0, index as f32 * 100.0);
                name(ui, Id::new(row), at);
                let size = vec2(100.0 + row.len() as f32, 90.0);
                let place = Rect::from_min_size(at, size);
                ui.painter().rect_filled(place, 0.0, Color32::WHITE);
                row_ends(ui);
            }
        });
    });
    let mut found = Vec::new();
    for row in names {
        let size = vec2(100.0 + row.len() as f32, 90.0);
        if let Some((place, edge, _)) = color(&shapes, Rect::from_min_size(Pos2::ZERO, size)) {
            assert_eq!(edge, clip, "the edge of the list stays");
            found.push(((*row).to_owned(), place.top()));
        }
    }
    (found, wanted)
}

#[test]
fn a_removed_row_leaves_a_gap_that_closes() {
    let ctx = context();
    let top = |rows: &[(String, f32)], name: &str| {
        rows.iter()
            .find(|row| row.0 == name)
            .expect("it is there")
            .1
    };
    let (seen, wanted) = rows(&ctx, 1.0, &["a", "bb", "ccc"]);
    assert_eq!((top(&seen, "bb"), wanted), (100.0, false));
    // The last one was below the edge until now and comes along.
    let (seen, wanted) = rows(&ctx, 1.1, &["a", "ccc", "dddd"]);
    assert_eq!(top(&seen, "a"), 0.0);
    assert_eq!(top(&seen, "ccc"), 200.0, "no jump");
    assert_eq!(top(&seen, "dddd"), 300.0);
    assert!(wanted);
    let (seen, _) = rows(&ctx, 1.14, &["a", "ccc", "dddd"]);
    assert!(top(&seen, "ccc") > 100.0 && top(&seen, "ccc") < 200.0);
    for step in 0..20 {
        rows(&ctx, 1.2 + f64::from(step) * 0.05, &["a", "ccc", "dddd"]);
    }
    let (seen, wanted) = rows(&ctx, 2.4, &["a", "ccc", "dddd"]);
    assert_eq!((top(&seen, "ccc"), wanted), (100.0, false));
}

#[test]
fn rows_of_another_list_and_the_same_video_twice_stay_where_they_are() {
    let mut places = HashMap::new();
    let (a, b) = (Id::new("a"), Id::new("b"));
    let at = |y: f32| vec2(0.0, y);
    let rows = [(a, at(0.0)), (a, at(100.0)), (b, at(200.0))];
    let still = |places: &[Place]| {
        let mut places = places.iter();
        places.all(|place| place.slip == Vec2::ZERO && place.fade.0 == 1.0)
    };
    assert!(still(&settle(&mut places, &rows, 0.0, 800.0)));
    assert!(still(&settle(&mut places, &rows, 0.01, 800.0)));
    assert!(still(&settle(&mut places, &[(a, at(5000.0))], 0.01, 800.0)));
    // Scrolled into sight.
    let more = [(a, at(5000.0)), (b, at(5100.0))];
    assert!(still(&settle(&mut places, &more, 0.01, 800.0)));
}

#[test]
fn a_new_row_fades_in_where_the_others_make_room() {
    let mut places = HashMap::new();
    let [a, b, c] = ["a", "b", "c"].map(Id::new);
    let at = |y: f32| vec2(0.0, y);
    settle(&mut places, &[(a, at(0.0)), (b, at(100.0))], 0.0, 800.0);
    let rows = [(a, at(0.0)), (c, at(100.0)), (b, at(200.0))];
    let first = settle(&mut places, &rows, 0.0, 800.0);
    assert_eq!((first[1].slip, first[1].fade.0), (Vec2::ZERO, 0.0));
    assert_eq!((first[2].slip, first[2].fade.0), (at(-100.0), 1.0));
    let later = settle(&mut places, &rows, 0.08, 800.0);
    assert!((later[1].fade.0 - 0.5).abs() < 0.01);
    assert!(later[2].slip.y > -100.0);
}

#[test]
fn a_menu_rises_leaves_and_then_nothing_is_drawn() {
    let ctx = context();
    let size = vec2(120.0, 60.0);
    let show = |time: f64, open: bool| {
        frame(&ctx, time, |ui| {
            if open {
                egui::Area::new(Id::new("menu"))
                    .order(Order::Foreground)
                    .fixed_pos(pos2(200.0, 200.0))
                    .show(ui.ctx(), |ui| {
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
                        // The shade behind a dialog covers all of the window all the time.
                        ui.painter().with_clip_rect(WINDOW).rect_filled(
                            WINDOW,
                            0.0,
                            Color32::BLACK,
                        );
                    });
            }
            popups(ui.ctx());
        })
    };
    let at = |shapes: &[ClippedShape]| color(shapes, Rect::from_min_size(Pos2::ZERO, size));
    show(1.0, true);
    let (shapes, wanted) = show(1.02, true);
    assert!(at(&shapes).expect("it is open").0.top() > 200.0 && wanted);
    if let Some((shade, ..)) = color(&shapes, WINDOW) {
        assert_eq!(shade, WINDOW);
    }
    for step in 0..10 {
        show(1.05 + f64::from(step) * 0.05, true);
    }
    let (shapes, wanted) = show(1.6, true);
    assert_eq!(at(&shapes).expect("it is open").0.top(), 200.0);
    assert!(!wanted, "an open menu draws nothing");
    show(1.61, false);
    let (shapes, wanted) = show(1.65, false);
    let (_, _, faded) = at(&shapes).expect("it fades out");
    assert!(faded.a() < 255 && wanted);
    for step in 0..8 {
        show(1.7 + f64::from(step) * 0.05, false);
    }
    let (shapes, wanted) = show(2.2, false);
    assert!(at(&shapes).is_none() && !wanted);
}

#[test]
fn placeholders_fade_over_what_has_arrived() {
    let ctx = context();
    let place = Rect::from_min_size(pos2(10.0, 10.0), vec2(77.0, 33.0));
    let show = |time: f64, loading: bool| {
        frame(&ctx, time, |ui| {
            if loading {
                let mark = Mark::new(ui);
                ui.painter().rect_filled(place, 0.0, Color32::WHITE);
                placeholders(ui, mark);
            }
            placeholders_leave(ui, false);
        })
    };
    let (_, wanted) = show(1.0, true);
    assert!(!wanted, "waiting draws nothing");
    let (_, wanted) = show(3.0, false);
    assert!(wanted);
    let (shapes, _) = show(3.05, false);
    let alpha = color(&shapes, place).expect("still there").2.a();
    assert!(alpha > 0 && alpha < 255);
    for step in 0..6 {
        show(3.1 + f64::from(step) * 0.05, false);
    }
    let (shapes, wanted) = show(3.5, false);
    assert!(color(&shapes, place).is_none() && !wanted);
}

#[test]
fn copied_shapes_keep_their_pictures_until_they_are_gone() {
    let ctx = context();
    let picture = ctx.load_texture("a", egui::ColorImage::example(), Default::default());
    let id = picture.id();
    let mut copied = None;
    frame(&ctx, 1.0, |ui| {
        let mark = Mark::new(ui);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let image = Shape::image(id, WINDOW, uv, Color32::WHITE);
        ui.painter().add(Shape::Vec(vec![image]));
        copied = Some(mark.copy(ui.ctx()));
    });
    drop(picture);
    let there = || ctx.tex_manager().read().meta(id).is_some();
    assert!(there());
    copied = None;
    assert!(copied.is_none() && !there());
}
