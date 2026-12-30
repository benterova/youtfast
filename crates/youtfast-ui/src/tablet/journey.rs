//! The way of the video between where it was tapped, the watch page, the small player and the whole screen.
//!
//! The page that is shown changes at once and takes taps at once; only the video, and the page that is left, are still on
//! their way. One number says how far: 0 on the watch page, 1 away from it. A finger that pulls the video sets that
//! number itself, so everything can be stopped, turned back and thrown at any time.

use egui::{Context, Id, Rect, Vec2, vec2};

use crate::motion::{Clock, Glide, Shapes, between, lerp_rect};

/// The distance nobody sees, as a part of the way.
const NEAR: f32 = 0.0015;
/// How far a throw is looked ahead, in seconds, and from which part of the way on a pull counts.
const AHEAD: f32 = 0.18;
const ENOUGH: f32 = 0.35;
/// The fastest throw, in ways a second.
const FASTEST: f32 = 9.0;
/// The way between the watch page and the whole screen, as a part of the height of the window.
const FULL_WAY: f32 = 0.6;
/// How long a tap on a picture may be ago when its video opens.
const TAPPED_FOR: f64 = 1.5;

/// Where the video is when it is not on the watch page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Away {
    /// In the small player.
    #[default]
    Mini,
    /// In the picture that was tapped.
    Picture(Rect),
    /// Nowhere: it rises with its page.
    Below,
}

/// A finger that pulls the video.
#[derive(Clone, Copy, Debug)]
struct Pull {
    /// Where on the video it lies, from 0 at the top to 1.
    grip: f32,
    part: f32,
    full: f32,
}

#[derive(Clone, Debug)]
struct Tapped {
    video: String,
    rect: Rect,
    at: f64,
}

/// What the frame shows, as [`Journey::arrive`] needs to know it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scene<'a> {
    pub(crate) window: Rect,
    /// The part of the window the video has on the whole screen.
    pub(crate) whole: Rect,
    /// The watch page is shown, with this video.
    pub(crate) watch: Option<&'a str>,
    pub(crate) full: bool,
    /// Where the video is on the watch page when nothing is scrolled.
    pub(crate) video: Rect,
    /// Where the small player is or would be, if there will be one.
    pub(crate) mini: Option<Rect>,
}

#[derive(Clone, Default)]
pub(crate) struct Journey {
    part: Glide,
    full: Glide,
    clock: Clock,
    away: Away,
    /// What is left of a jump: how far the corners of the video are from the way.
    slip: (Vec2, Vec2),
    pull: Option<Pull>,
    tapped: Option<Tapped>,
    window: Rect2,
    whole: Rect2,
    layout: Rect2,
    /// The place of the video on the page before anything is scrolled.
    place: Rect2,
    mini: Rect2,
    /// What was shown last: `None` before the first frame.
    seen: Option<(Option<String>, bool)>,
    /// The page behind the watch page, and when it was painted.
    pub(crate) page: Option<(Shapes, f64)>,
    /// What was about the video, while it leaves.
    pub(crate) about: Option<Shapes>,
    /// What the last frame showed without the video, if something was tapped in it: what the next page comes from.
    pub(crate) left: Option<Shapes>,
    /// The controls over the video, which is painted after them while it moves.
    pub(crate) over: Option<Shapes>,
    /// Where in the layer the video and its controls were painted.
    pub(crate) player: (usize, usize),
    /// In this frame the video is painted on its way, not on its page.
    pub(crate) apart: bool,
}

/// A rectangle that starts as nothing instead of as egui's inverted one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect2(Rect);

impl Default for Rect2 {
    fn default() -> Self {
        Self(Rect::ZERO)
    }
}

/// How the parts of the watch page look on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// How solid the ground of the watch page is.
    pub(crate) ground: f32,
    /// How visible what is about the video is, and how far below its place.
    pub(crate) about: f32,
    pub(crate) down: f32,
    /// How visible the buttons of the small player are.
    pub(crate) mini: f32,
    /// How visible the controls over the video are.
    pub(crate) over: f32,
    /// How dark it is around a video on its way to the whole screen.
    pub(crate) dark: f32,
}

fn id() -> Id {
    Id::new("tablet-journey")
}

/// The journey as this frame shows it.
pub(crate) fn get(ctx: &Context) -> Journey {
    ctx.data(|data| data.get_temp(id())).unwrap_or_default()
}

pub(crate) fn update<R>(ctx: &Context, change: impl FnOnce(&mut Journey) -> R) -> R {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default::<Journey>(id())))
}

/// `video` was tapped, and its picture is at `rect`.
pub(crate) fn tapped(ctx: &Context, video: &str, rect: Rect) {
    let at = ctx.input(|input| input.time);
    update(ctx, |journey| {
        journey.tapped = Some(Tapped {
            video: video.to_owned(),
            rect,
            at,
        });
    });
}

/// Call once at the start of a frame.
pub(crate) fn start(ctx: &Context, scene: &Scene<'_>) -> Journey {
    let now = ctx.input(|input| input.time);
    let journey = update(ctx, |journey| {
        journey.arrive(scene, now);
        journey.step(now);
        journey.apart = journey.between_pages() || journey.between_sizes();
        journey.over = None;
        journey.clone()
    });
    if journey.moving() {
        ctx.request_repaint();
    }
    journey
}

/// Ask for a frame if what a finger has just done sets the video in motion.
pub(crate) fn again_from_here(ctx: &Context) {
    let journey = get(ctx);
    if journey.moving() || journey.pulled() && !journey.apart {
        ctx.request_repaint();
    }
}

impl Journey {
    /// Take in what is shown now, and set out if that is something else than before.
    fn arrive(&mut self, scene: &Scene<'_>, now: f64) {
        let turned = self.window.0 != scene.window;
        self.window = Rect2(scene.window);
        self.whole = Rect2(scene.whole);
        let before = std::mem::replace(&mut self.place, Rect2(scene.video)).0;
        // Theatre mode: the video goes on from where it is to its larger or smaller place.
        let on = self.seen.as_ref().is_some_and(|(video, _)| video.is_some());
        if !turned && before != scene.video && on && scene.watch.is_some() && self.resting() {
            let shown = self.layout.0;
            self.slip = (shown.min - scene.video.min, shown.max - scene.video.max);
            self.layout = Rect2(scene.video);
        }
        if turned || self.layout.0 == Rect::ZERO || scene.watch.is_some() && self.resting() {
            self.layout = Rect2(scene.video);
        }
        if let Some(mini) = scene.mini {
            self.mini = Rect2(mini);
        }
        let tapped = self.tapped.take_if(|tapped| {
            scene.watch == Some(tapped.video.as_str()) || now - tapped.at > TAPPED_FOR
        });
        let tapped = tapped.filter(|tapped| {
            scene.watch == Some(tapped.video.as_str()) && now - tapped.at <= TAPPED_FOR
        });
        let before = self
            .seen
            .replace((scene.watch.map(str::to_owned), scene.full));
        let left = self.left.take();
        let on = scene.watch.is_some();
        let goal = if on { 0.0 } else { 1.0 };
        let Some((video, full)) = before else {
            self.part = Glide::rest(goal);
            self.full = Glide::rest(if scene.full { 1.0 } else { 0.0 });
            return;
        };
        self.full.to = if scene.full { 1.0 } else { 0.0 };
        if full != scene.full {
            self.pull = None;
            self.about = left.clone();
        }
        match (video.is_some(), on) {
            (false, true) => {
                self.pull = None;
                let caught = self.part.at < 1.0 && self.away == Away::Mini && tapped.is_none();
                if !caught {
                    self.away = match (tapped, scene.mini) {
                        (Some(tapped), _) => Away::Picture(tapped.rect),
                        (None, Some(_)) => Away::Mini,
                        (None, None) => Away::Below,
                    };
                    self.part = Glide::rest(1.0);
                    self.slip = Default::default();
                }
                self.page = left.map(|left| (left, now));
                self.part.to = 0.0;
            }
            (true, false) => {
                self.about = left;
                self.pull = None;
                let away = if scene.mini.is_some() {
                    Away::Mini
                } else {
                    Away::Below
                };
                self.go_by(away);
                self.part.to = 1.0;
            }
            // Another video in its place, from the list beside it.
            (true, true) if video.as_deref() != scene.watch => {
                self.pull = None;
                if let Some(tapped) = tapped
                    && !scene.full
                {
                    self.away = Away::Picture(tapped.rect);
                    self.part = Glide::rest(1.0);
                    self.slip = Default::default();
                    self.page = left.map(|left| (left, now));
                }
                self.part.to = 0.0;
            }
            _ => {}
        }
    }

    /// Change where the video is away to, without a jump.
    fn go_by(&mut self, away: Away) {
        if self.away == away {
            return;
        }
        let shown = self.video(self.layout.0);
        self.away = away;
        if self.part.at > 0.0 {
            self.slip = Default::default();
            let next = self.video(self.layout.0);
            self.slip = (shown.min - next.min, shown.max - next.max);
        }
    }

    fn step(&mut self, now: f64) {
        if self.pull.is_some() {
            self.clock.stop();
            return;
        }
        if !self.moving() {
            self.rest();
            return;
        }
        let passed = self.clock.tick(now);
        self.part.step(passed, NEAR);
        self.full.step(passed, NEAR);
        let left = (-16.0 * passed).exp();
        for slip in [&mut self.slip.0, &mut self.slip.1] {
            *slip *= left;
            if slip.length() < 0.5 {
                *slip = Vec2::ZERO;
            }
        }
        // Nothing swings past the end of the way.
        for glide in [&mut self.part, &mut self.full] {
            if !(0.0..=1.0).contains(&glide.at) {
                *glide = Glide {
                    at: glide.at.clamp(0.0, 1.0),
                    speed: 0.0,
                    to: glide.to,
                };
            }
        }
        if !self.moving() {
            self.rest();
        }
    }

    fn rest(&mut self) {
        self.clock.stop();
        self.about = None;
        self.page = None;
    }

    /// The finger that has the video is `by` further down than where it took it.
    pub(crate) fn follow(&mut self, by: f32) {
        let Some(pull) = self.pull else {
            return;
        };
        self.part = Glide::rest((pull.part + by / self.way(pull.grip)).clamp(0.0, 1.0));
        // What is not used for the one way is there for the other.
        let rest = by.min(0.0);
        let by = if pull.full > 0.0 { by } else { rest };
        self.full = Glide::rest((pull.full - by / self.full_way()).clamp(0.0, 1.0));
        if pull.full > 0.0 {
            self.part = Glide::rest(0.0);
        }
    }

    /// How far down a point of the video at `grip` goes on its way to the small player.
    fn way(&self, grip: f32) -> f32 {
        let (layout, mini) = (self.layout.0, self.mini.0);
        let way = mini.top() - layout.top() + grip * (mini.height() - layout.height());
        way.max(120.0)
    }

    fn full_way(&self) -> f32 {
        (self.window.0.height() * FULL_WAY).max(120.0)
    }

    /// A finger begins to pull the video, at `y`.
    pub(crate) fn grab(&mut self, y: f32) {
        self.go_by(Away::Mini);
        let video = self.video(self.layout.0);
        let grip = ((y - video.top()) / video.height().max(1.0)).clamp(0.0, 1.0);
        self.pull = Some(Pull {
            grip,
            part: self.part.at,
            full: self.full.at,
        });
    }

    /// The finger lifts at `speed`, down in points a second, or is taken away. Returns where the video goes.
    pub(crate) fn release(&mut self, speed: Option<f32>) -> Landing {
        let Some(pull) = self.pull.take() else {
            return Landing::Back;
        };
        let was_full = pull.full > 0.5;
        let part_speed = speed.unwrap_or(0.0) / self.way(pull.grip);
        let full_speed = -speed.unwrap_or(0.0) / self.full_way();
        if was_full {
            self.full.speed = full_speed.clamp(-FASTEST, FASTEST);
            self.full.to = 1.0;
            let gone = 1.0 - (self.full.at + full_speed * AHEAD);
            return if speed.is_some() && gone > ENOUGH {
                Landing::Page
            } else {
                Landing::Back
            };
        }
        (self.part.to, self.full.to) = (0.0, 0.0);
        if self.part.at > 0.0 {
            self.part.speed = part_speed.clamp(-FASTEST, FASTEST);
            if speed.is_some() && self.part.at + part_speed * AHEAD > ENOUGH {
                return Landing::Mini;
            }
        } else if self.full.at > 0.0 {
            self.full.speed = full_speed.clamp(-FASTEST, FASTEST);
            if speed.is_some() && self.full.at + full_speed * AHEAD > ENOUGH {
                return Landing::Full;
            }
        }
        Landing::Back
    }

    pub(crate) fn pulled(&self) -> bool {
        self.pull.is_some()
    }

    fn resting(&self) -> bool {
        !self.moving() && self.pull.is_none()
    }

    /// Whether the next frame looks different by itself.
    pub(crate) fn moving(&self) -> bool {
        self.pull.is_none()
            && (self.part.moving() || self.full.moving() || self.slip != Default::default())
    }

    /// Whether the video is somewhere between the watch page and elsewhere.
    pub(crate) fn between_pages(&self) -> bool {
        let on = self.seen.as_ref().is_some_and(|(video, _)| video.is_some());
        self.part.at != if on { 0.0 } else { 1.0 }
            || self.part.moving()
            || self.slip != Default::default()
    }

    /// Whether it is somewhere between the watch page and the whole screen.
    pub(crate) fn between_sizes(&self) -> bool {
        let full = self.seen.as_ref().is_some_and(|(_, full)| *full);
        self.full.at != if full { 1.0 } else { 0.0 } || self.full.moving()
    }

    /// Whether the page comes and goes as a whole.
    pub(crate) fn below(&self) -> bool {
        self.away == Away::Below
    }

    /// The video is at `layout` on the page as it is scrolled now.
    pub(crate) fn laid_out(&mut self, layout: Rect) {
        self.layout = Rect2(layout);
    }

    /// The place of the video's controls as they were laid out in this frame.
    pub(crate) fn layout_or_window(&self) -> Rect {
        if self.seen.as_ref().is_some_and(|(_, full)| *full) {
            self.whole.0
        } else {
            self.layout.0
        }
    }

    /// How round the corners are, which are `mini` in the small player.
    pub(crate) fn radius(&self, mini: f32) -> f32 {
        if self.away == Away::Below {
            0.0
        } else {
            mini * self.part.at
        }
    }

    /// Where the video is now if its place on the watch page is `layout`.
    pub(crate) fn video(&self, layout: Rect) -> Rect {
        let away = match self.away {
            Away::Mini => self.mini.0,
            Away::Picture(rect) => rect,
            Away::Below => layout.translate(vec2(0.0, self.window.0.height())),
        };
        let rect = lerp_rect(layout, away, self.part.at);
        Rect::from_min_max(rect.min + self.slip.0, rect.max + self.slip.1)
    }

    /// Where the video is now, and the size its pictures are drawn in on the way: that of the larger end, for a
    /// picture of this `aspect`.
    pub(crate) fn shown(&self, aspect: f32) -> (Rect, Vec2) {
        if self.full.at > 0.0 || self.full.moving() {
            let rect = lerp_rect(self.layout.0, self.whole.0, self.full.at);
            return (rect, fit(self.whole.0, aspect).size());
        }
        (self.video(self.layout.0), fit(self.layout.0, aspect).size())
    }

    pub(crate) fn look(&self) -> Look {
        let here = 1.0 - self.part.at;
        // Without a place to come from, the page rises as a whole.
        let below = self.away == Away::Below;
        // The controls are only over a video that is all but in its place.
        let sized = if self.full.to > 0.5 {
            self.full.at
        } else {
            1.0 - self.full.at
        };
        // Those are laid out for its new place already.
        let off = self.slip.0.length().max(self.slip.1.length());
        let placed = 1.0 - between(off, 10.0, 90.0);
        Look {
            ground: if below { 1.0 } else { between(here, 0.0, 0.7) },
            about: if below { 1.0 } else { between(here, 0.45, 1.0) },
            down: if below { self.window.0.height() } else { 36.0 } * (1.0 - here),
            mini: between(self.part.at, 0.6, 1.0),
            dark: between(self.full.at, 0.0, 0.5),
            over: between(here, 0.8, 1.0) * between(sized, 0.8, 1.0) * placed,
        }
    }
}

/// The largest part of `room` with this `aspect`, in its middle.
pub(crate) fn fit(room: Rect, aspect: f32) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.1 {
        aspect
    } else {
        16.0 / 9.0
    };
    let width = room.width().min(room.height() * aspect);
    Rect::from_center_size(room.center(), vec2(width, width / aspect))
}

/// What a pull ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Everything stays as it was.
    Back,
    Mini,
    Full,
    /// From the whole screen to the page.
    Page,
}

#[cfg(test)]
mod tests;
