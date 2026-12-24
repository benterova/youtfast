//! One finger gesture, one axis. A row that scrolls sideways inside a page that scrolls up and down used to take
//! every drag that started on it, whatever its direction, because egui gives a drag to the innermost scroll area at
//! the moment of the press.
//!
//! As on Android, nothing moves until the finger has gone [`SLOP`] points. Then the direction is judged once and
//! holds until the finger lifts: the row only for a clearly sideways movement ([`SIDEWAYS`]), else the page. Until
//! then egui is not told that the finger moves, so a small wobble is still a tap or a press and hold. The distance
//! held back is given out little by little as the finger goes on, so the content catches up without a jump.
//!
//! Only presses that egui gave to such a row are treated this way. The mouse, the wheel, the touchpad, and a finger
//! anywhere else are left alone.

use egui::scroll_area::{ScrollAreaOutput, State};
use egui::{Context, Event, Id, Pos2, RawInput, ScrollArea, Ui, Vec2, Vec2b, vec2};

/// How far a finger goes before its direction is judged, in points. Android waits for 8.
pub const SLOP: f32 = 10.0;
/// The movement is sideways if it goes at least this many times as far across as up or down: within 30.5 degrees of
/// horizontal.
pub const SIDEWAYS: f32 = 1.7;
/// How much of the distance held back is given out for each point the finger goes on.
const CATCH_UP: f32 = 0.5;
/// A touch that stops something faster than this, in points a second, only stops it: it is no tap.
const GLIDING: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Page,
}

/// Which way a finger goes that is `offset` away from where it came down. `None` while it is too early to say.
pub fn decide(offset: Vec2) -> Option<Axis> {
    if offset.length() < SLOP {
        None
    } else if offset.x.abs() >= SIDEWAYS * offset.y.abs() {
        Some(Axis::Row)
    } else {
        Some(Axis::Page)
    }
}

#[derive(Clone, Copy)]
struct Gesture {
    /// The scroll areas: the row under the finger and the page around it.
    row: Id,
    page: Id,
    /// Where the finger came down, and where it is.
    origin: Pos2,
    finger: Pos2,
    /// Where egui believes the finger is.
    told: Pos2,
    axis: Option<Axis>,
    /// The way still held back: a direction and a distance.
    behind: Vec2,
    left: f32,
    /// The touch stopped a glide, so it must not open anything.
    stopped_glide: bool,
    /// The finger lifted, or a press and hold took it. The areas are held still for this one pass more.
    over: bool,
}

impl Gesture {
    /// The scroll area that moves.
    fn moving(&self) -> Option<Id> {
        self.axis.map(|axis| {
            if axis == Axis::Row {
                self.row
            } else {
                self.page
            }
        })
    }

    /// The finger moved. Returns where egui should believe it is, or nothing while undecided.
    fn moved(&mut self, to: Pos2) -> Option<Pos2> {
        if self.axis.is_none() {
            self.finger = to;
            self.axis = Some(decide(to - self.origin)?);
            let ahead = to - self.told;
            self.left = ahead.length().min(SLOP);
            self.behind = ahead.normalized();
        } else {
            self.left = (self.left - CATCH_UP * (to - self.finger).length()).max(0.0);
            self.finger = to;
        }
        self.told = to - self.behind * self.left;
        Some(self.told)
    }
}

#[derive(Clone, Default)]
struct Tracker {
    /// Rows with more to show than fits, each with the page around it, as drawn in this pass.
    rows: Vec<(Id, Id)>,
    /// The pages being drawn, outermost first.
    pages: Vec<Id>,
    gesture: Option<Gesture>,
}

fn tracker<R>(ctx: &Context, use_it: impl FnOnce(&mut Tracker) -> R) -> R {
    ctx.data_mut(|data| use_it(data.get_temp_mut_or_default(Id::new("touch-axis"))))
}

/// The widget with which egui lets a finger drag the scroll area `area`.
fn handle(area: Id) -> Id {
    area.with("area")
}

/// Call once for each pass, before anything is drawn: notices when egui gives a finger to a row.
pub(super) fn note(ctx: &Context) {
    let (press, touch) = ctx.input(|input| {
        let pointer = &input.pointer;
        let press = pointer
            .any_down()
            .then(|| pointer.press_origin().zip(pointer.latest_pos()))
            .flatten();
        (press, input.any_touches())
    });
    let started = ctx.drag_started_id();
    let dragged = ctx.dragged_id();
    let new = tracker(ctx, |tracker| {
        let rows = std::mem::take(&mut tracker.rows);
        tracker.pages.clear();
        tracker.gesture = tracker.gesture.filter(|gesture| !gesture.over);
        if let Some(gesture) = &mut tracker.gesture {
            let taken = gesture.axis.is_none() && dragged != Some(handle(gesture.row));
            gesture.over = press.is_none() || taken;
        }
        let ((origin, told), started) = (press.filter(|_| touch)?, started?);
        if tracker.gesture.is_some() {
            return None;
        }
        let (row, page) = rows.into_iter().find(|(row, _)| handle(*row) == started)?;
        Some(Gesture {
            row,
            page,
            origin,
            finger: told,
            told,
            axis: None,
            behind: Vec2::ZERO,
            left: 0.0,
            stopped_glide: false,
            over: false,
        })
    });
    if let Some(mut gesture) = new {
        gesture.stopped_glide = [gesture.row, gesture.page].iter().any(|area| {
            State::load(ctx, *area).is_some_and(|state| state.velocity().length() > GLIDING)
        });
        tracker(ctx, |tracker| tracker.gesture = Some(gesture));
    }
}

/// Call before each frame with the input egui is about to get: holds a finger on a row back until its direction is
/// clear and hands the drag to the page if it goes up or down.
pub fn steer(ctx: &Context, input: &mut RawInput) {
    let Some(mut gesture) = tracker(ctx, |tracker| tracker.gesture).filter(|gesture| !gesture.over)
    else {
        return;
    };
    let mut lifted = false;
    let mut cancelled = false;
    let mut events = Vec::with_capacity(input.events.len() + 3);
    // Tells egui that this is no click, without moving anything: it counts how far each step is from the press.
    let no_click = |events: &mut Vec<Event>, gesture: &Gesture| {
        events.push(Event::PointerMoved(gesture.origin + vec2(0.0, 1000.0)));
        events.push(Event::PointerMoved(gesture.told));
    };
    if std::mem::take(&mut gesture.stopped_glide) {
        no_click(&mut events, &gesture);
    }
    for mut event in input.events.drain(..) {
        match &mut event {
            Event::Touch {
                phase: egui::TouchPhase::Cancel,
                ..
            } => cancelled = true,
            Event::PointerMoved(pos) if !lifted => {
                let undecided = gesture.axis.is_none();
                let Some(told) = gesture.moved(*pos) else {
                    continue;
                };
                if undecided {
                    no_click(&mut events, &gesture);
                    if gesture.axis == Some(Axis::Page) {
                        ctx.set_dragged_id(handle(gesture.page));
                    }
                }
                *pos = told;
            }
            Event::PointerButton {
                pos,
                pressed: false,
                ..
            } if !lifted => {
                if cancelled {
                    no_click(&mut events, &gesture);
                }
                *pos = gesture.told;
                lifted = true;
            }
            _ => {}
        }
        events.push(event);
    }
    input.events = events;
    tracker(ctx, |tracker| tracker.gesture = Some(gesture));
}

/// Whether the scroll area `id` must stand still because the finger is on a row and does not move this one.
fn held(ctx: &Context, id: Id) -> bool {
    tracker(ctx, |tracker| {
        tracker.gesture.is_some_and(|gesture| {
            (id == gesture.row || id == gesture.page) && gesture.moving() != Some(id)
        })
    }) && ctx.dragged_id() != Some(handle(id))
}

/// End the glide of the scroll area `id`, or keep the drag it just lost to the page from starting one. egui keeps the
/// speed to itself, so the area starts anew where it is.
fn stop(ctx: &Context, id: Id) {
    let lost = ctx.drag_stopped_id() == Some(handle(id));
    if let Some(state) = State::load(ctx, id).filter(|state| lost || state.velocity() != Vec2::ZERO)
    {
        let mut still = State::default();
        still.offset = state.offset;
        still.store(ctx, id);
    }
}

/// Show `area`, whose id is `id` and which scrolls along `axes`, as part of the gestures above.
pub fn show<R>(
    ui: &mut Ui,
    id: Id,
    axes: Vec2b,
    area: ScrollArea,
    contents: impl FnOnce(&mut Ui) -> R,
) -> ScrollAreaOutput<R> {
    let held = held(ui.ctx(), id);
    if held {
        stop(ui.ctx(), id);
    }
    if axes.y {
        tracker(ui.ctx(), |tracker| tracker.pages.push(id));
    }
    let output = area.show(ui, contents);
    if axes.y {
        tracker(ui.ctx(), |tracker| tracker.pages.pop());
    } else if axes.x && output.content_size.x > output.inner_rect.width() {
        tracker(ui.ctx(), |tracker| {
            if let Some(page) = tracker.pages.last() {
                tracker.rows.push((id, *page));
            }
        });
    }
    output
}

#[cfg(test)]
#[path = "axis_tests.rs"]
mod tests;
