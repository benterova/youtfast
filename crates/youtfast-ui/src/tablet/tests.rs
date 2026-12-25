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
    assert!(
        (player.home(room, size) + player.off - before).length() < 0.01,
        "no jump"
    );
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

/// The window under a finger, 90 pictures a second.
struct Hand {
    ctx: Context,
    state: State,
    actions: Vec<Action>,
    frame: u32,
    size: Vec2,
}

impl Hand {
    fn new(size: Vec2) -> Self {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let mut state = State {
            query: "garden".into(),
            suggestions: (0..14).map(|n| format!("garden {n}")).collect(),
            ..State::default()
        };
        state.tablet.on = true;
        let mut hand = Self {
            ctx,
            state,
            actions: Vec::new(),
            frame: 0,
            size,
        };
        hand.pass(Vec::new());
        hand.ctx
            .memory_mut(|memory| memory.request_focus(command_line_id()));
        for _ in 0..3 {
            hand.pass(Vec::new());
        }
        hand
    }

    fn pass(&mut self, events: Vec<egui::Event>) {
        self.frame += 1;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(f64::from(self.frame) / 90.0),
            events,
            ..Default::default()
        };
        touch::announce(&self.ctx, &mut input);
        touch::let_go(&self.ctx, &mut input);
        let (state, actions) = (&mut self.state, &mut self.actions);
        let mut output = self
            .ctx
            .run_ui(input, |ui| super::show(ui, state, None, None, actions));
        output.textures_delta.clear();
    }

    fn touch(&mut self, phase: egui::TouchPhase, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut events = vec![egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        }];
        // As egui-winit does.
        match phase {
            egui::TouchPhase::Start => {
                events.extend([egui::Event::PointerMoved(pos), button(true)])
            }
            egui::TouchPhase::Move => events.push(egui::Event::PointerMoved(pos)),
            _ => events.extend([button(false), egui::Event::PointerGone]),
        }
        self.pass(events);
    }

    fn list(&self) -> Option<Rect> {
        let shown = |id: Id| self.ctx.data(|data| data.get_temp::<(u64, Rect)>(id));
        shown(Id::new("search-suggestions"))
            .filter(|(frame, _)| frame + 1 >= self.ctx.cumulative_frame_nr())
            .map(|(_, rect)| rect)
    }

    fn typing(&self) -> bool {
        self.ctx
            .memory(|memory| memory.has_focus(command_line_id()))
    }

    fn searched(&self) -> Vec<&str> {
        let text = |action| match action {
            &Action::Search(ref text) => Some(text.as_str()),
            _ => None,
        };
        self.actions.iter().filter_map(text).collect()
    }
}

/// Sideways and upright, each with the on-screen keyboard open.
const ROOMS: [Vec2; 2] = [vec2(1280.0, 480.0), vec2(800.0, 900.0)];

#[test]
fn a_tap_on_a_suggestion_searches_it() {
    for size in ROOMS {
        let mut hand = Hand::new(size);
        let list = hand.list().expect("the list is open");
        assert!(
            list.top() >= 50.0 && list.bottom() <= size.y,
            "{list:?} covers the field or the keyboard"
        );
        let at = pos2(list.left() + 100.0, list.top() + 6.0 + 50.0 + 24.0);
        hand.touch(egui::TouchPhase::Start, at);
        for _ in 0..6 {
            hand.pass(Vec::new());
            assert!(
                hand.list().is_some() && hand.typing(),
                "it must stay until the finger lifts"
            );
        }
        hand.touch(egui::TouchPhase::End, at);
        hand.pass(Vec::new());
        assert_eq!(hand.searched(), ["garden 1"]);
        assert_eq!(hand.state.query, "garden 1");
        assert!(!hand.typing(), "the keyboard goes");
        assert!(hand.list().is_none());
    }
}

#[test]
fn a_drag_scrolls_the_suggestions_and_chooses_none() {
    let mut hand = Hand::new(ROOMS[0]);
    let list = hand.list().unwrap();
    let at = |up: f32| pos2(list.left() + 100.0, list.bottom() - 40.0 - up);
    hand.touch(egui::TouchPhase::Start, at(0.0));
    for step in 1..=10 {
        hand.touch(egui::TouchPhase::Move, at(20.0 * step as f32));
    }
    for _ in 0..10 {
        hand.pass(Vec::new());
    }
    hand.touch(egui::TouchPhase::End, at(200.0));
    for _ in 0..60 {
        hand.pass(Vec::new());
    }
    assert!(hand.searched().is_empty());
    assert!(
        hand.list().is_some() && hand.typing(),
        "the list stays open"
    );
    // What is under the first row's place now is further down the list.
    let first = pos2(list.left() + 100.0, list.top() + 30.0);
    hand.touch(egui::TouchPhase::Start, first);
    hand.pass(Vec::new());
    hand.touch(egui::TouchPhase::End, first);
    let chosen = hand.searched();
    assert_eq!(chosen.len(), 1);
    assert_ne!(chosen, ["garden 0"]);
}

#[test]
fn a_tap_beside_the_suggestions_closes_them() {
    let mut hand = Hand::new(ROOMS[0]);
    let beside = pos2(1200.0, 300.0);
    hand.touch(egui::TouchPhase::Start, beside);
    hand.touch(egui::TouchPhase::End, beside);
    hand.pass(Vec::new());
    hand.pass(Vec::new());
    assert!(hand.list().is_none() && !hand.typing());
    assert!(hand.searched().is_empty());
}
