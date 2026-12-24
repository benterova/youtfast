use super::*;

#[test]
fn pages_opened_from_a_page_keep_its_button_lit() {
    assert!(belongs(View::Channel, View::Subscriptions));
    assert!(belongs(View::Playlist, View::Playlists));
    assert!(belongs(View::Results, View::Home));
    assert!(!belongs(View::Settings, View::Home));
}

#[test]
fn a_finger_gets_larger_targets_than_a_mouse() {
    let ctx = Context::default();
    assert_eq!(target(&ctx, 30.0), 30.0);
    style(&ctx);
    assert_eq!(target(&ctx, 30.0), TARGET);
    assert_eq!(target(&ctx, 52.0), 52.0);
    assert_eq!(ctx.global_style().spacing.interact_size.y, TARGET);
}

#[test]
fn the_small_player_lands_in_the_nearest_corner_or_goes() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
    let room = Rect::from_min_max(pos2(88.0, 60.0), pos2(1280.0, 800.0)).shrink(MINI_GAP);
    let size = vec2(380.0, 214.0);
    let mut player = Floating {
        off: vec2(-600.0, -400.0),
        ..Floating::default()
    };
    let before = player.home(room, size) + player.off;
    assert!(player.land(before + size / 2.0, screen, room, size));
    assert!(!player.right && !player.bottom);
    assert!((player.home(room, size) + player.off - before).length() < 0.01, "no jump");
    assert!(room.contains_rect(Rect::from_min_size(player.home(room, size), size)));
    assert!(player.land(pos2(1270.0, 790.0), screen, room, size));
    assert!(player.right && player.bottom);
    for gone in [pos2(-5.0, 300.0), pos2(1290.0, 300.0), pos2(600.0, 810.0)] {
        assert!(!player.land(gone, screen, room, size));
    }
}

#[test]
fn a_fast_way_to_another_corner_does_not_throw_the_small_player_out() {
    assert_eq!(carried(vec2(500.0, 0.0)), vec2(60.0, 0.0));
    assert!((carried(vec2(-4400.0, -8500.0)).length() - THROW_MOST).abs() < 0.01);
    assert_eq!(carried(Vec2::ZERO), Vec2::ZERO);
}
