//! Whether the person uses a finger. A finger cannot hover and drags to scroll, so rows then leave the drag to the
//! list, buttons that wait for the pointer are always there, and one tap plays.
//!
//! The newest input decides, and a finger is assumed until a mouse moves: this build is for a tablet.

use egui::{Context, Event, Sense};

pub mod axis;

fn id() -> egui::Id {
    egui::Id::new("last-input-was-touch")
}

/// Call once for each pass, before anything is drawn.
pub fn note(ctx: &Context) {
    let mouse = ctx.input(|input| {
        let touch = input
            .events
            .iter()
            .any(|event| matches!(event, Event::Touch { .. }));
        // egui repeats a touch as pointer events, so only those without a touch are a mouse.
        let pointer = input.events.iter().any(|event| {
            matches!(
                event,
                Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. }
            )
        });
        if touch {
            Some(false)
        } else {
            (pointer && !input.any_touches()).then_some(true)
        }
    });
    if let Some(mouse) = mouse {
        ctx.data_mut(|data| data.insert_temp(id(), !mouse));
    }
    axis::note(ctx);
}

/// Say that there is a touch screen before anybody touches it, once. egui lets a finger scroll only after it
/// has seen a touch, so the first swipe after the start moved nothing.
pub fn announce(ctx: &Context, input: &mut egui::RawInput) {
    let told = egui::Id::new("touch-screen-announced");
    if ctx.data_mut(|data| std::mem::replace(data.get_temp_mut_or_default::<bool>(told), true)) {
        return;
    }
    input.events.push(Event::Touch {
        device_id: egui::TouchDeviceId(u64::MAX),
        id: egui::TouchId(u64::MAX),
        phase: egui::TouchPhase::Cancel,
        pos: egui::Pos2::ZERO,
        force: None,
    });
}

fn cancelled_id() -> egui::Id {
    egui::Id::new("touch-cancelled")
}

/// Keep what follows a press for the next frame. egui looks for what was pressed where the finger is at the end of the
/// frame, and a quick swipe has left a small thing by then when a frame takes long.
fn press_first(ctx: &Context, input: &mut egui::RawInput) {
    let id = egui::Id::new("events-after-press");
    let mut events = ctx
        .data_mut(|data| data.remove_temp::<Vec<Event>>(id))
        .unwrap_or_default();
    events.append(&mut input.events);
    let press = events
        .iter()
        .position(|event| matches!(event, Event::PointerButton { pressed: true, .. }));
    if let Some(press) = press
        && events[press..]
            .iter()
            .any(|event| matches!(event, Event::PointerMoved(_)))
    {
        let later = events.split_off(press + 1);
        ctx.data_mut(|data| data.insert_temp(id, later));
        ctx.request_repaint();
    }
    input.events = events;
}

/// Let go of what a finger held when the system takes the finger away, for one of its own swipes for example. egui
/// only forgets where the finger was and goes on holding. It lifts here where it was, and too far moved for a click.
/// Call it for each input, before anything else looks at it.
pub fn let_go(ctx: &Context, input: &mut egui::RawInput) {
    press_first(ctx, input);
    let (mut down, mut at) = ctx.input(|input| {
        let pointer = &input.pointer;
        (
            pointer.any_down(),
            pointer.latest_pos().or(pointer.press_origin()),
        )
    });
    let mut cancelled = false;
    let mut events = Vec::with_capacity(input.events.len());
    for event in input.events.drain(..) {
        match &event {
            Event::PointerMoved(pos) => at = Some(*pos),
            Event::PointerButton { pos, pressed, .. } => {
                at = Some(*pos);
                down = *pressed;
            }
            Event::PointerGone if down => {
                let pos = at.unwrap_or_default();
                events.extend([
                    Event::PointerMoved(pos + egui::vec2(100.0, 0.0)),
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                down = false;
                cancelled = true;
            }
            _ => {}
        }
        events.push(event);
    }
    input.events = events;
    ctx.data_mut(|data| data.insert_temp(cancelled_id(), cancelled));
}

/// Whether the finger was taken away in this pass, so what it did must not count.
pub fn cancelled(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(cancelled_id()))
        .unwrap_or(false)
}

/// Whether the last input came from a finger.
pub fn active(ctx: &Context) -> bool {
    // The tests written for a mouse start as a mouse; the ones for a finger say so.
    ctx.data(|data| data.get_temp(id())).unwrap_or(!cfg!(test))
}

/// What a row or a card senses. A mouse can drag it; under a finger the drag scrolls the list.
pub fn row_sense(ctx: &Context) -> Sense {
    if active(ctx) {
        Sense::click()
    } else {
        Sense::click_and_drag()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(ctx: &Context, events: Vec<Event>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| note(ui.ctx()));
    }

    #[test]
    fn the_first_swipe_can_scroll() {
        let ctx = Context::default();
        let mut input = egui::RawInput::default();
        announce(&ctx, &mut input);
        let _ = ctx.run_ui(input, |ui| note(ui.ctx()));
        assert!(ctx.input(|input| input.has_touch_screen() && !input.any_touches()));
        assert!(active(&ctx));
        let mut again = egui::RawInput::default();
        announce(&ctx, &mut again);
        assert!(again.events.is_empty(), "said once");
    }

    #[test]
    fn a_swipe_within_one_frame_begins_where_it_came_down() {
        let ctx = Context::default();
        let (from, to) = (egui::pos2(20.0, 20.0), egui::pos2(20.0, 90.0));
        let press = Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        };
        let mut input = egui::RawInput {
            events: vec![
                Event::PointerMoved(from),
                press.clone(),
                Event::PointerMoved(to),
            ],
            ..Default::default()
        };
        let_go(&ctx, &mut input);
        assert_eq!(input.events, [Event::PointerMoved(from), press]);
        let mut next = egui::RawInput::default();
        let_go(&ctx, &mut next);
        assert_eq!(next.events, [Event::PointerMoved(to)]);
        let mut last = egui::RawInput::default();
        let_go(&ctx, &mut last);
        assert!(last.events.is_empty(), "only once");
    }

    #[test]
    fn a_finger_that_is_taken_away_lets_go_without_a_click() {
        let ctx = Context::default();
        let at = egui::pos2(20.0, 20.0);
        let mut run = |events: Vec<Event>| {
            let mut input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(100.0, 100.0),
                )),
                ..Default::default()
            };
            let_go(&ctx, &mut input);
            let mut seen = (false, false);
            let _ = ctx.run_ui(input, |ui| {
                let all = ui.max_rect();
                let response = ui.interact(all, egui::Id::new("all"), Sense::click_and_drag());
                seen = (response.is_pointer_button_down_on(), response.clicked());
            });
            (seen.0, seen.1, cancelled(&ctx))
        };
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        run(vec![]);
        assert_eq!(
            run(vec![Event::PointerMoved(at), press(true)]),
            (true, false, false)
        );
        assert_eq!(run(vec![Event::PointerGone]), (false, false, true));
        assert_eq!(run(vec![]), (false, false, false));
        run(vec![Event::PointerMoved(at), press(true)]);
        let lifted = run(vec![press(false), Event::PointerGone]);
        assert_eq!(lifted, (false, true, false), "an ordinary tap still clicks");
    }

    #[test]
    fn the_newest_input_decides() {
        let ctx = Context::default();
        ctx.data_mut(|data| data.insert_temp(id(), true));
        assert!(active(&ctx), "a finger until a mouse moves");
        assert!(!row_sense(&ctx).senses_drag());
        pass(&ctx, vec![Event::PointerMoved(egui::pos2(5.0, 5.0))]);
        assert!(!active(&ctx));
        assert!(row_sense(&ctx).senses_drag());
        let touch = |phase| Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos: egui::pos2(9.0, 9.0),
            force: None,
        };
        // As the window system layer sends it: the touch and its pointer events together.
        pass(
            &ctx,
            vec![
                touch(egui::TouchPhase::Start),
                Event::PointerMoved(egui::pos2(9.0, 9.0)),
            ],
        );
        assert!(active(&ctx));
        pass(&ctx, vec![touch(egui::TouchPhase::End), Event::PointerGone]);
        assert!(active(&ctx), "lifting the finger changes nothing");
    }
}
