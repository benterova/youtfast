//! Text boxes and the on-screen keyboard.
//!
//! The keyboard takes the lower part of the screen, so the window gets lower as soon as a box is tapped, and what
//! scrolls shows less. A box that is then out of sight is neither where the user types, nor does egui ask for text
//! input for it: the keyboard closed again at once. So every text box goes through [`follow`].

use egui::{Context, Id, Rect, Response, Ui, style::ScrollAnimation, vec2};
use youtfast_i18n::{Locale, gettext as tr};

/// For how long after the window changed its height, or the box got the focus, the box is brought back into view.
/// Afterwards the user may scroll it away. The keyboard comes in several steps.
const SETTLE: f64 = 0.6;
/// The room kept above and below the box.
const ROOM: f32 = 8.0;

#[derive(Clone, Copy)]
struct Seen {
    field: Id,
    height: f32,
    since: f64,
}

fn language_id() -> Id {
    Id::new("typing-language")
}

/// The language of the boxes' menu. Call it once a frame.
pub(crate) fn speak(ctx: &Context, locale: Locale) {
    ctx.data_mut(|data| data.insert_temp(language_id(), locale));
}

/// Holding a finger on a box, or a right click, offers Paste: a tablet has no Ctrl+V.
fn menu(field: &Response) {
    field.context_menu(|ui| {
        let ctx = ui.ctx().clone();
        let locale = ctx
            .data(|data| data.get_temp(language_id()))
            .unwrap_or(Locale::English);
        let size = vec2(120.0, crate::tablet::target(&ctx, 28.0));
        let paste = egui::Button::new(tr(locale, "Paste").as_ref()).min_size(size);
        if ui.add(paste).clicked() {
            // The tap on the menu took the focus from the box.
            field.request_focus();
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
    });
}

/// Call it with each text box after it was added, in the `ui` it scrolls with.
pub(crate) fn follow(ui: &Ui, field: &Response, password: bool) {
    menu(field);
    if !field.has_focus() {
        return;
    }
    let ctx = ui.ctx();
    let (height, now) = (ctx.content_rect().height(), ctx.input(|input| input.time));
    let id = Id::new("typing-in");
    let since = ctx.data_mut(|data| {
        let since = data
            .get_temp::<Seen>(id)
            .filter(|seen| seen.field == field.id && (seen.height - height).abs() < 0.5)
            .map_or(now, |seen| seen.since);
        data.insert_temp(
            id,
            Seen {
                field: field.id,
                height,
                since,
            },
        );
        since
    });
    let view = ui.clip_rect();
    let wanted = field.rect.expand2(vec2(0.0, ROOM));
    let seen = view.top() <= wanted.top() && wanted.bottom() <= view.bottom();
    if !seen && now - since < SETTLE && !ctx.input(|input| input.pointer.any_down()) {
        // Without an animation: nobody should type into a box on its way.
        ui.scroll_to_rect_animation(wanted, None, ScrollAnimation::none());
        ctx.request_repaint();
    }
    if ctx.output(|output| output.ime.is_some()) {
        return;
    }
    // egui asks for the keyboard only for a box in sight.
    let at = Rect::from_min_size(view.clamp(field.rect.min), vec2(1.0, field.rect.height()));
    let at = ctx
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or_default()
        * at;
    ctx.output_mut(|output| {
        output.ime = Some(egui::output::IMEOutput {
            purpose: if password {
                egui::IMEPurpose::Password
            } else {
                egui::IMEPurpose::Normal
            },
            rect: at,
            cursor_rect: at,
            should_interrupt_composition: false,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{RawInput, pos2};

    fn pass(ctx: &Context, height: f32, time: f64, text: &mut String) -> (bool, Rect, Rect) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, height))),
            time: Some(time),
            ..Default::default()
        };
        let (mut at, mut view) = (Rect::NOTHING, Rect::NOTHING);
        let output = ctx.run_ui(input, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(500.0);
                let field = ui.add(egui::TextEdit::singleline(text).id(Id::new("box")));
                follow(ui, &field, false);
                (at, view) = (field.rect, ui.clip_rect());
                ui.add_space(500.0);
            });
        });
        (output.platform_output.ime.is_some(), at, view)
    }

    #[test]
    fn the_keyboard_stays_and_the_box_comes_into_view_when_the_window_gets_lower() {
        let ctx = Context::default();
        let mut text = String::new();
        pass(&ctx, 800.0, 0.0, &mut text);
        ctx.memory_mut(|memory| memory.request_focus(Id::new("box")));
        assert!(pass(&ctx, 800.0, 0.1, &mut text).0);
        let mut last = (Rect::NOTHING, Rect::NOTHING);
        for step in 0..5 {
            let (asked, at, view) = pass(&ctx, 400.0, 1.0 + 0.02 * f64::from(step), &mut text);
            assert!(asked, "pass {step} let the keyboard close");
            last = (at, view);
        }
        assert!(last.1.contains_rect(last.0), "{last:?}");
    }

    #[test]
    fn a_box_the_user_scrolls_away_stays_away_and_keeps_the_keyboard() {
        let ctx = Context::default();
        let mut text = String::new();
        pass(&ctx, 400.0, 0.0, &mut text);
        ctx.memory_mut(|memory| memory.request_focus(Id::new("box")));
        for step in 1..5 {
            pass(&ctx, 400.0, 0.02 * f64::from(step), &mut text);
        }
        let wheel = |time| RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 400.0))),
            time: Some(time),
            events: vec![
                egui::Event::PointerMoved(pos2(100.0, 100.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, 900.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run_ui(wheel(2.0), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(500.0);
                let field = ui.add(egui::TextEdit::singleline(&mut text).id(Id::new("box")));
                follow(ui, &field, false);
                ui.add_space(500.0);
            });
        });
        let mut last = (false, Rect::NOTHING, Rect::NOTHING);
        for step in 1..40 {
            last = pass(&ctx, 400.0, 2.0 + 0.02 * f64::from(step), &mut text);
            assert!(last.0);
        }
        assert!(!last.2.intersects(last.1), "{last:?}");
    }

    /// The keyboard closed over one box after the other, because each was written by hand.
    #[test]
    fn every_text_box_of_the_app_is_followed() {
        fn look(folder: &std::path::Path, missing: &mut Vec<String>, boxes: &mut usize) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|name| name != "tests") {
                        look(&path, missing, boxes);
                    }
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                if path.ends_with("tests.rs") || path.ends_with("typing.rs") {
                    continue;
                }
                let made = ["TextEdit::singleline(", "TextEdit::multiline("]
                    .iter()
                    .map(|new| text.matches(new).count())
                    .sum::<usize>();
                *boxes += made;
                if made > text.matches("typing::follow(").count() {
                    missing.push(path.display().to_string());
                }
            }
        }
        let (mut missing, mut boxes) = (Vec::new(), 0);
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        look(&src, &mut missing, &mut boxes);
        assert!(boxes >= 6, "found only {boxes}");
        assert!(missing.is_empty(), "without typing::follow: {missing:?}");
    }
}
