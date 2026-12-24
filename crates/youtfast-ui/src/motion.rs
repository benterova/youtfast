//! Motion on the tablet: how things travel, fade and leave, in one place. The views say what moves and where to.
//!
//! Everything goes by the clock, never by the frame, so 60 and 90 Hz look the same, and a long frame does not make
//! anything jump: time is counted up to [`LONGEST`] a frame. What moves asks for the next frame itself; what has
//! arrived asks for nothing.
//!
//! Nothing here lays anything out again. What was already painted in this frame is moved and faded in the layer's list
//! of shapes ([`Mark`]), and what left is painted from a copy of its last shapes ([`Shapes`]).

use std::collections::HashMap;
use std::sync::Arc;

use egui::emath::TSTransform;
use egui::epaint::{ClippedShape, shape_transform::adjust_colors};
use egui::layers::ShapeIdx;
use egui::{Color32, Context, Id, LayerId, Order, Painter, Rect, Shape, Ui, Vec2, vec2};

/// Small things: a press, a menu, the controls over a video.
pub(crate) const IN: f32 = 0.16;
/// Leaving is a little faster.
pub(crate) const OUT: f32 = 0.12;
/// Pages and panels.
pub(crate) const PAGE: f32 = 0.22;
/// A picture that has just arrived.
const PICTURE: f32 = 0.12;
/// The most time one frame may count, in seconds.
const LONGEST: f64 = 0.05;
/// How fast a [`Glide`] closes in. Nine tenths of the way take 0.18 s, all that can be seen of it 0.3 s.
const STIFF: f32 = 21.0;
/// How far a menu comes from.
const POPUP: f32 = 10.0;

fn now(ctx: &Context) -> f64 {
    ctx.input(|input| input.time)
}

/// Ask for the next frame, because something moves.
pub(crate) fn again(ctx: &Context) {
    ctx.request_repaint();
}

pub(crate) fn ease_out(at: f32) -> f32 {
    egui::emath::easing::cubic_out(at.clamp(0.0, 1.0))
}

/// The speed of a finger that went `way` in all of the `passed` seconds it lay there, if that was one quick movement,
/// otherwise nothing. egui needs three frames to tell a speed, and slow frames leave a quick finger fewer.
pub(crate) fn quick(way: Vec2, passed: f64) -> Vec2 {
    if passed < 0.25 {
        way / passed.max(0.03) as f32
    } else {
        Vec2::ZERO
    }
}

/// 0 up to `from`, 1 from `to` on, soft in between.
pub(crate) fn between(at: f32, from: f32, to: f32) -> f32 {
    let at = ((at - from) / (to - from)).clamp(0.0, 1.0);
    at * at * (3.0 - 2.0 * at)
}

pub(crate) fn lerp_rect(from: Rect, to: Rect, at: f32) -> Rect {
    Rect::from_min_max(from.min.lerp(to.min, at), from.max.lerp(to.max, at))
}

/// The time since the last frame of one movement. It starts with nothing, however long nothing moved before.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Clock(Option<f64>);

impl Clock {
    pub(crate) fn tick(&mut self, now: f64) -> f32 {
        let last = self.0.replace(now);
        last.map_or(0.0, |last| (now - last).clamp(0.0, LONGEST)) as f32
    }

    pub(crate) fn stop(&mut self) {
        self.0 = None;
    }
}

/// A value on its way to another, as if a spring without a bounce pulled it. It keeps its speed when it gets another
/// goal or when a finger lets go of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Glide {
    pub(crate) at: f32,
    /// Per second.
    pub(crate) speed: f32,
    pub(crate) to: f32,
}

impl Glide {
    pub(crate) fn rest(at: f32) -> Self {
        Self {
            at,
            speed: 0.0,
            to: at,
        }
    }

    pub(crate) fn moving(&self) -> bool {
        self.at != self.to || self.speed != 0.0
    }

    /// `passed` seconds later. `near` is the distance nobody sees.
    pub(crate) fn step(&mut self, passed: f32, near: f32) {
        if !self.moving() {
            return;
        }
        let off = self.at - self.to;
        let pull = self.speed + STIFF * off;
        let left = (-STIFF * passed).exp();
        let next = (off + pull * passed) * left;
        self.speed = (self.speed - STIFF * pull * passed) * left;
        // No bounce: past the goal is at the goal.
        let past = off * next < 0.0;
        if past || (next.abs() < near && self.speed.abs() < near * STIFF) {
            *self = Self::rest(self.to);
        } else {
            self.at = self.to + next;
        }
    }
}

/// How far something is there, from 0 to 1, at an even pace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fade(pub(crate) f32);

impl Fade {
    pub(crate) fn step(&mut self, shown: bool, passed: f32, enter: f32, leave: f32) {
        self.0 = if shown {
            (self.0 + passed / enter).min(1.0)
        } else {
            (self.0 - passed / leave).max(0.0)
        };
    }

    pub(crate) fn moving(self, shown: bool) -> bool {
        self.0 != if shown { 1.0 } else { 0.0 }
    }
}

/// What happens to shapes that are painted already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Change {
    pub(crate) by: TSTransform,
    pub(crate) alpha: f32,
    /// They stay inside.
    pub(crate) inside: Rect,
}

impl Default for Change {
    fn default() -> Self {
        Self {
            by: TSTransform::IDENTITY,
            alpha: 1.0,
            inside: Rect::EVERYTHING,
        }
    }
}

impl Change {
    pub(crate) fn fade(alpha: f32) -> Self {
        Self {
            alpha,
            ..Self::default()
        }
    }

    pub(crate) fn moved(mut self, by: Vec2) -> Self {
        self.by = TSTransform::from_translation(by);
        self
    }

    pub(crate) fn inside(mut self, inside: Rect) -> Self {
        self.inside = inside;
        self
    }

    fn apply(&self, clipped: &mut ClippedShape) {
        if self.alpha <= 0.0 {
            clipped.shape = Shape::Noop;
            return;
        }
        if self.by != TSTransform::IDENTITY {
            clipped.clip_rect = self.by * clipped.clip_rect;
            place(&mut clipped.shape, self.by);
        }
        clipped.clip_rect = clipped.clip_rect.intersect(self.inside);
        if self.alpha < 1.0 {
            fade(&mut clipped.shape, self.alpha);
        }
    }
}

/// Like [`Shape::transform`], without a copy of the letters when a text only moves.
fn place(shape: &mut Shape, by: TSTransform) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|shape| place(shape, by)),
        Shape::Text(text) if by.scaling == 1.0 => text.pos += by.translation,
        shape => shape.transform(by),
    }
}

/// Fade a shape. A text has a number for that, so its letters need no copy.
fn fade(shape: &mut Shape, alpha: f32) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|shape| fade(shape, alpha)),
        Shape::Text(text) => text.opacity_factor *= alpha,
        shape => adjust_colors(shape, move |color| {
            if *color != Color32::PLACEHOLDER {
                *color = color.gamma_multiply(alpha);
            }
        }),
    }
}

/// The last shapes of something that is gone, or that waits behind what is shown. Cheap to clone.
pub(crate) type Shapes = Arc<Vec<ClippedShape>>;

/// A place in the list of what a layer paints in this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    layer: LayerId,
    at: usize,
}

impl Mark {
    pub(crate) fn new(ui: &Ui) -> Self {
        Self::of(ui.ctx(), ui.layer_id())
    }

    fn of(ctx: &Context, layer: LayerId) -> Self {
        let at = ctx.graphics(|graphics| graphics.get(layer).map_or(0, |list| list.next_idx().0));
        Self { layer, at }
    }

    /// Change what was painted from here on.
    pub(crate) fn change(self, ctx: &Context, change: &Change) {
        if *change == Change::default() {
            return;
        }
        ctx.graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(self.layer) else {
                return;
            };
            for index in self.at..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(index), |shape| change.apply(shape));
            }
        });
    }

    pub(crate) fn index(self) -> usize {
        self.at
    }

    /// A copy of what was painted from here on. Video cannot be copied and is left out.
    pub(crate) fn copy(self, ctx: &Context) -> Shapes {
        self.copy_without(ctx, (0, 0))
    }

    /// The same without what was painted from the one index up to the other.
    pub(crate) fn copy_without(self, ctx: &Context, (from, to): (usize, usize)) -> Shapes {
        Arc::new(ctx.graphics(|graphics| {
            let list = graphics.get(self.layer);
            list.into_iter()
                .flat_map(|list| list.all_entries().enumerate().skip(self.at))
                .filter(|(index, _)| !(from..to).contains(index))
                .map(|(_, clipped)| clipped)
                .filter(|clipped| !matches!(clipped.shape, Shape::Callback(_) | Shape::Noop))
                .cloned()
                .collect()
        }))
    }
}

/// Paint `shapes` again, changed.
pub(crate) fn paint(painter: &Painter, shapes: &Shapes, change: &Change) {
    if change.alpha <= 0.0 {
        return;
    }
    let layer = painter.layer_id();
    painter.ctx().graphics_mut(|graphics| {
        let list = graphics.entry(layer);
        for clipped in shapes.iter() {
            let mut clipped = clipped.clone();
            change.apply(&mut clipped);
            list.add(clipped.clip_rect, clipped.shape);
        }
    });
}

#[derive(Clone, Default)]
struct Shown {
    fade: Fade,
    clock: Clock,
    last: Option<Shapes>,
}

/// Something that comes and goes over a page: it fades, and comes from a little way off. Once it is no longer shown its
/// last shapes leave, which take no taps.
pub(crate) struct Reveal {
    id: Id,
    shown: bool,
    enter: f32,
    leave: f32,
    from: Vec2,
}

impl Reveal {
    pub(crate) fn new(id: impl std::hash::Hash + std::fmt::Debug, shown: bool) -> Self {
        Self {
            id: Id::new(("reveal", Id::new(id))),
            shown,
            enter: IN,
            leave: OUT,
            from: Vec2::ZERO,
        }
    }

    pub(crate) fn from(mut self, from: Vec2) -> Self {
        self.from = from;
        self
    }

    pub(crate) fn times(mut self, enter: f32, leave: f32) -> Self {
        (self.enter, self.leave) = (enter, leave);
        self
    }

    pub(crate) fn show<R>(self, ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let ctx = ui.ctx().clone();
        let kept = ctx.data(|data| data.get_temp::<Shown>(self.id));
        if !self.shown && kept.is_none() {
            return None;
        }
        let mut kept = kept.unwrap_or_default();
        let passed = kept.clock.tick(now(&ctx));
        kept.fade.step(self.shown, passed, self.enter, self.leave);
        let part = ease_out(kept.fade.0);
        let change = Change::fade(part).moved(self.from * (1.0 - part));
        let result = if self.shown {
            let mark = Mark::new(ui);
            let result = contents(ui);
            kept.last = Some(mark.copy(&ctx));
            mark.change(&ctx, &change);
            Some(result)
        } else {
            if let Some(last) = &kept.last {
                paint(ui.painter(), last, &change);
            }
            None
        };
        let moving = kept.fade.moving(self.shown);
        if moving {
            again(&ctx);
        } else {
            kept.clock.stop();
        }
        ctx.data_mut(|data| {
            if self.shown || moving {
                data.insert_temp(self.id, kept);
            } else {
                data.remove::<Shown>(self.id);
            }
        });
        result
    }
}

/// How far a change has come since `value` was last another one, from 0 to 1. The first value is no change.
pub(crate) fn since_change<T>(ctx: &Context, id: Id, value: T, time: f32) -> f32
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    let id = id.with("since-change");
    let kept = ctx.data(|data| data.get_temp::<(T, Fade, Clock)>(id));
    let first = kept.is_none();
    let (last, mut fade, mut clock) =
        kept.unwrap_or_else(|| (value.clone(), Fade(1.0), Clock::default()));
    let changed = last != value;
    if changed {
        fade = Fade(0.0);
        clock.stop();
    }
    if !changed && !first && fade.0 == 1.0 {
        return 1.0;
    }
    let passed = clock.tick(now(ctx));
    fade.step(true, passed, time, time);
    if fade.moving(true) {
        again(ctx);
    } else {
        clock.stop();
    }
    ctx.data_mut(|data| data.insert_temp(id, (value, fade, clock)));
    fade.0
}

/// A symbol that has just been switched on grows and settles. The factor of its size.
pub(crate) fn pop(ctx: &Context, id: Id, on: bool) -> f32 {
    let part = since_change(ctx, id, on, 0.26);
    if on && part < 1.0 {
        1.0 + 0.28 * (part * std::f32::consts::PI).sin() * (1.0 - part * 0.5)
    } else {
        1.0
    }
}

/// Open or close what `contents` lays out below here, by the height the page gives it. Only a change of `open` moves;
/// whatever arrives later has its room at once.
pub(crate) fn unfold<R>(
    ui: &mut Ui,
    id: Id,
    open: bool,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    #[derive(Clone, Copy)]
    struct Room {
        open: bool,
        height: f32,
        glide: Option<(Glide, Clock)>,
    }
    let ctx = ui.ctx().clone();
    let room = ctx.data(|data| data.get_temp::<Room>(id));
    let start = ui.next_widget_position();
    let width = ui.available_width();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        start,
        vec2(width, ui.available_height()),
    )));
    let mark = Mark::new(&inner);
    let result = contents(&mut inner);
    let height = inner.min_rect().height();
    let mut glide = room.and_then(|room| {
        let turned = room.open != open;
        let (mut glide, mut clock) = match room.glide {
            Some(glide) => glide,
            None if turned => (Glide::rest(room.height), Clock::default()),
            None => return None,
        };
        glide.to = height;
        glide.step(clock.tick(now(&ctx)), 0.5);
        glide.moving().then_some((glide, clock))
    });
    // Another width is another page.
    if ctx.data(|data| data.get_temp::<f32>(id.with("width"))) != Some(width) {
        glide = None;
        ctx.data_mut(|data| data.insert_temp(id.with("width"), width));
    }
    let shown = glide.map_or(height, |(glide, _)| glide.at);
    if glide.is_some() {
        let inside = Rect::from_min_size(start, vec2(width, shown)).expand2(vec2(40.0, 0.0));
        mark.change(&ctx, &Change::default().inside(inside));
        again(&ctx);
    }
    ui.allocate_rect(
        Rect::from_min_size(start, vec2(width, shown)),
        egui::Sense::hover(),
    );
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            Room {
                open,
                height: shown,
                glide,
            },
        );
    });
    result
}

/// The pictures that were waited for: `None` while they are on their way, then since when they are there.
#[derive(Clone, Default)]
struct Arriving(HashMap<Id, Option<f64>>);

/// How much of a picture to show, from 0 to 1. One that was waited for fades in, one that was there is there.
pub(crate) fn arrival(ctx: &Context, picture: Id, ready: bool) -> f32 {
    let now = now(ctx);
    let part = ctx.data_mut(|data| {
        let waiting = &mut data
            .get_temp_mut_or_default::<Arriving>(Id::new("arriving-pictures"))
            .0;
        if !ready {
            // Those that were scrolled away are never seen to arrive.
            if waiting.len() > 200 {
                waiting.clear();
            }
            waiting.insert(picture, None);
            return 0.0;
        }
        let Some(since) = waiting.get_mut(&picture) else {
            return 1.0;
        };
        let part = ((now - *since.get_or_insert(now)) as f32 / PICTURE).clamp(0.0, 1.0);
        if part == 1.0 {
            waiting.remove(&picture);
        }
        part
    });
    if ready && part < 1.0 {
        again(ctx);
    }
    part
}

#[derive(Clone)]
struct Popup {
    fade: Fade,
    clock: Clock,
    shapes: Shapes,
    seen: bool,
}

#[derive(Clone, Default)]
struct Popups(HashMap<LayerId, Popup>);

/// Menus, dialogs and notices, wherever they are opened: egui fades them in, here they also rise a little, and they
/// fade out instead of being gone. Call once at the end of a frame.
pub(crate) fn popups(ctx: &Context) {
    let id = Id::new("tablet-popups");
    let mut kept = ctx
        .data_mut(|data| data.remove_temp::<Popups>(id))
        .unwrap_or_default();
    let ghosts = LayerId::new(Order::Foreground, Id::new("popups-leaving"));
    let open: Vec<LayerId> = ctx.memory(|memory| {
        let areas = memory.areas();
        areas
            .visible_layer_ids()
            .into_iter()
            .filter(|layer| layer.order == Order::Foreground && *layer != ghosts)
            .collect()
    });
    if open.is_empty() && kept.0.is_empty() {
        return;
    }
    let now = now(ctx);
    for popup in kept.0.values_mut() {
        popup.seen = false;
    }
    for layer in open {
        let mark = Mark { layer, at: 0 };
        let shapes = mark.copy(ctx);
        // A layer that was there last frame and painted nothing in this one is closed.
        if shapes.is_empty() {
            continue;
        }
        let popup = kept.0.entry(layer).or_insert_with(|| Popup {
            fade: Fade::default(),
            clock: Clock::default(),
            shapes: Arc::default(),
            seen: true,
        });
        popup.seen = true;
        popup.shapes = shapes;
        if popup.fade.moving(true) {
            popup.fade.step(true, popup.clock.tick(now), IN, OUT);
            let rise = POPUP * (1.0 - ease_out(popup.fade.0));
            mark.change(ctx, &Change::default().moved(vec2(0.0, rise)));
            again(ctx);
        } else {
            popup.clock.stop();
        }
    }
    let painter = Painter::new(ctx.clone(), ghosts, ctx.content_rect());
    kept.0.retain(|_, popup| {
        if popup.seen {
            return true;
        }
        popup.fade.step(false, popup.clock.tick(now), IN, OUT);
        let part = popup.fade.0;
        paint(&painter, &popup.shapes, &Change::fade(part));
        again(ctx);
        part > 0.0
    });
    ctx.data_mut(|data| data.insert_temp(id, kept));
}
