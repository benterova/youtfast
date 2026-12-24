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
fn the_small_player_opens_upwards_and_goes_every_other_way() {
    assert_eq!(swiped(vec2(3.0, -40.0)), Swiped::Up);
    assert_eq!(swiped(vec2(3.0, 40.0)), Swiped::Away);
    assert_eq!(swiped(vec2(-120.0, 20.0)), Swiped::Away);
    assert_eq!(swiped(vec2(120.0, -20.0)), Swiped::Away);
    assert_eq!(swiped(vec2(40.0, 5.0)), Swiped::Nowhere);
}
