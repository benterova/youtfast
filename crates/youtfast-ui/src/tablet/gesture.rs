//! The finger on the video, as a machine without a screen or a clock: it is told where the finger is and what time it
//! is, and says what that means.
//!
//! As in YouTube's own app: one tap shows or hides the controls. Two taps on a half of the video skip, and further taps
//! there add to it. No tap pauses; the button does. The second tap held, or a plain hold, plays fast until the finger
//! lifts. Up and down take the video along, across seeks.
//!
//! A thumb that holds is never quite still, and the glass loses it at times. So a hold allows for more movement than a
//! tap would, and a finger that comes back at once goes on playing fast.

use egui::{Pos2, Rect, Vec2};

/// How far a finger goes before it is a movement.
const SLOP: f32 = 24.0;
/// The same for a second tap: nobody seeks with one, but many hold it.
const SLOP_SECOND: f32 = 48.0;
/// How far apart two taps may be, whatever halves they are on.
const NEAR: f32 = 110.0;
/// A finger back within this time, and this near, had not meant to end the fast playback.
const BACK: f64 = 0.3;
/// How long it then lies there first, so that a tap is still a tap.
const HOLD_BACK: f64 = 0.08;
/// How long after a tap the next one still belongs to it.
const DOUBLE: f64 = 0.28;
/// How long after a skip a further single tap adds to it.
const CHAIN: f64 = 0.65;
/// How long the second tap is held before it plays fast, and a first one.
const HOLD_SECOND: f64 = 0.25;
const HOLD: f64 = 0.4;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    /// Show or hide the controls.
    Tap,
    /// Skip once more; `taps` counts those in a row, this one included.
    Skip { forward: bool, taps: u32 },
    /// Play fast, or as before.
    Fast(bool),
    /// The finger moves the video up or down and is this far from where that began.
    Pull(f32),
    /// It lifted: go on as it moved, or back if it was taken away (`None`). A quick pull has its mean speed here, in
    /// points a second, any other 0: egui needs three frames to tell a speed, and slow frames leave it fewer.
    PullEnd { quick: Option<f32> },
    /// The finger seeks and is this part of the width from where it came down.
    Scrub(f32),
    /// It lifted: go there, or stay if it was taken away.
    ScrubEnd { go: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    /// Not clear yet.
    Waiting,
    Fast,
    Pull,
    Scrub,
    /// Nothing more until the finger lifts.
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    from: Pos2,
    last: Pos2,
    /// How far down it was when it began to pull the video.
    start: f32,
    at: f64,
    zone: Zone,
    /// It follows a tap at the same place.
    second: bool,
    /// How long it lies there before it plays fast.
    hold: f64,
    doing: Doing,
    /// It began at the edge of the screen, where swipes belong to the system.
    edge: bool,
}

#[derive(Clone, Copy, Debug)]
struct Taps {
    zone: Zone,
    /// Where the last one was.
    at: Pos2,
    /// 1 is a single tap that may still become a double one.
    count: u32,
    until: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Gesture {
    press: Option<Press>,
    taps: Option<Taps>,
    /// Where the finger that played fast lifted last, and when.
    lifted: Option<(Pos2, f64)>,
}

pub fn zone(video: Rect, at: Pos2) -> Zone {
    if at.x < video.center().x {
        Zone::Left
    } else {
        Zone::Right
    }
}

impl Gesture {
    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }

    /// Whether this finger plays fast now.
    pub fn fast(&self) -> bool {
        self.press.is_some_and(|press| press.doing == Doing::Fast)
    }

    pub fn down(&mut self, video: Rect, at: Pos2, now: f64) -> Option<Out> {
        let late = self.tick(now);
        let mut zone = zone(video, at);
        // A tap somewhere else ends what was waited for.
        let other = self
            .taps
            .take_if(|taps| taps.zone != zone && taps.at.distance(at) > NEAR);
        // Two taps across the middle are for the half of the first.
        if let Some(taps) = &self.taps {
            zone = taps.zone;
        }
        let back = self
            .lifted
            .take()
            .is_some_and(|(place, then)| now - then <= BACK && place.distance(at) <= NEAR);
        let second = self.taps.is_some();
        self.press = Some(Press {
            from: at,
            last: at,
            start: 0.0,
            at: now,
            zone,
            second: second || back,
            hold: if back {
                HOLD_BACK
            } else if second {
                HOLD_SECOND
            } else {
                HOLD
            },
            doing: Doing::Waiting,
            edge: false,
        });
        late.or(other.filter(|taps| taps.count == 1).map(|_| Out::Tap))
    }

    /// The finger that just came down is at the edge of the screen: it may tap and hold, but not swipe.
    pub fn at_edge(&mut self) {
        if let Some(press) = &mut self.press {
            press.edge = true;
        }
    }

    pub fn moved(&mut self, video: Rect, to: Pos2) -> Option<Out> {
        let press = self.press.as_mut()?;
        press.last = to;
        let way: Vec2 = to - press.from;
        if press.doing == Doing::Waiting {
            let slop = if press.second { SLOP_SECOND } else { SLOP };
            if way.length() < slop {
                return None;
            }
            press.doing = if press.edge {
                Doing::Done
            } else if way.y.abs() > way.x.abs() {
                Doing::Pull
            } else {
                Doing::Scrub
            };
            press.start = slop.copysign(way.y);
            self.taps = None;
        }
        match press.doing {
            // From where it was clear on, so that the video does not jump to the finger. The video may be turned back
            // through there, and then goes the other way.
            Doing::Pull => Some(Out::Pull(way.y - press.start)),
            Doing::Scrub => Some(Out::Scrub(way.x / video.width().max(1.0))),
            _ => None,
        }
    }

    pub fn up(&mut self, now: f64) -> Option<Out> {
        // A hold whose time came while nobody looked is still no tap.
        let late = self.tick(now);
        let press = self.press.take()?;
        match press.doing {
            Doing::Fast => {
                self.lifted = Some((press.last, now));
                return late.is_none().then_some(Out::Fast(false));
            }
            Doing::Scrub => return Some(Out::ScrubEnd { go: true }),
            Doing::Pull => {
                let quick = crate::motion::quick(press.last - press.from, now - press.at).y;
                return Some(Out::PullEnd { quick: Some(quick) });
            }
            Doing::Done => return None,
            Doing::Waiting => {}
        }
        let count = self.taps.map_or(0, |taps| taps.count) + 1;
        let wait = if count == 1 { DOUBLE } else { CHAIN };
        self.taps = Some(Taps {
            zone: press.zone,
            at: press.last,
            count,
            until: now + wait,
        });
        (count >= 2).then_some(Out::Skip {
            forward: press.zone == Zone::Right,
            taps: count - 1,
        })
    }

    /// The finger was taken away: a second one came down, or the window lost it.
    pub fn cancel(&mut self) -> Option<Out> {
        self.taps = None;
        match self.press.take()?.doing {
            Doing::Fast => Some(Out::Fast(false)),
            Doing::Scrub => Some(Out::ScrubEnd { go: false }),
            Doing::Pull => Some(Out::PullEnd { quick: None }),
            _ => None,
        }
    }

    /// What the time that passed means.
    pub fn tick(&mut self, now: f64) -> Option<Out> {
        if let Some(press) = &mut self.press {
            if press.doing == Doing::Waiting && now - press.at >= press.hold {
                press.doing = Doing::Fast;
                self.taps = None;
                return Some(Out::Fast(true));
            }
            return None;
        }
        self.taps
            .take_if(|taps| now >= taps.until)
            .filter(|taps| taps.count == 1)
            .map(|_| Out::Tap)
    }

    /// When [`Self::tick`] has something to say next.
    pub fn next(&self) -> Option<f64> {
        match &self.press {
            Some(press) if press.doing == Doing::Waiting => Some(press.at + press.hold),
            Some(_) => None,
            None => self.taps.map(|taps| taps.until),
        }
    }
}

/// How many seconds the whole width of the video is worth when a finger seeks on it: fine in a short video, far in a
/// long one.
pub fn reach(duration: f64) -> f64 {
    (duration * 0.25).clamp(60.0, 900.0).min(duration.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    const VIDEO: Rect = Rect {
        min: Pos2::ZERO,
        max: Pos2 { x: 800.0, y: 450.0 },
    };
    const LEFT: Pos2 = Pos2 { x: 100.0, y: 200.0 };
    const MIDDLE: Pos2 = Pos2 { x: 400.0, y: 200.0 };
    const RIGHT: Pos2 = Pos2 { x: 700.0, y: 200.0 };

    fn tap(gesture: &mut Gesture, at: Pos2, now: f64) -> Vec<Out> {
        let down = gesture.down(VIDEO, at, now);
        down.into_iter().chain(gesture.up(now + 0.06)).collect()
    }

    #[test]
    fn one_tap_waits_for_a_second_and_then_shows_the_controls() {
        let mut gesture = Gesture::default();
        assert_eq!(tap(&mut gesture, RIGHT, 1.0), []);
        let next = gesture.next().unwrap();
        assert_eq!(gesture.tick(next - 0.01), None);
        assert_eq!(gesture.tick(next), Some(Out::Tap));
        assert_eq!(gesture.next(), None, "nothing wakes the screen afterwards");
    }

    #[test]
    fn two_taps_skip_and_further_ones_add() {
        let mut gesture = Gesture::default();
        tap(&mut gesture, RIGHT, 1.0);
        assert_eq!(
            tap(&mut gesture, RIGHT, 1.2),
            [Out::Skip {
                forward: true,
                taps: 1
            }]
        );
        assert_eq!(
            tap(&mut gesture, RIGHT, 1.7),
            [Out::Skip {
                forward: true,
                taps: 2
            }]
        );
        assert_eq!(
            tap(&mut gesture, RIGHT, 2.2),
            [Out::Skip {
                forward: true,
                taps: 3
            }]
        );
        assert_eq!(
            gesture.tick(3.0),
            None,
            "a chain that ends shows no controls"
        );
        assert_eq!(
            tap(&mut gesture, RIGHT, 3.1),
            [],
            "and the next tap is a first one"
        );
    }

    #[test]
    fn the_left_half_goes_back_and_the_middle_never_pauses() {
        let mut gesture = Gesture::default();
        tap(&mut gesture, LEFT, 1.0);
        assert_eq!(
            tap(&mut gesture, LEFT, 1.2),
            [Out::Skip {
                forward: false,
                taps: 1
            }]
        );
        let mut gesture = Gesture::default();
        tap(&mut gesture, MIDDLE, 1.0);
        assert_eq!(
            tap(&mut gesture, MIDDLE, 1.2),
            [Out::Skip {
                forward: true,
                taps: 1
            }]
        );
        assert_eq!(gesture.tick(9.0), None, "and shows no controls");
    }

    #[test]
    fn swipes_from_the_edge_are_the_systems() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        gesture.at_edge();
        assert_eq!(gesture.moved(VIDEO, MIDDLE + vec2(0.0, 200.0)), None);
        assert_eq!(gesture.up(1.2), None);
        gesture.down(VIDEO, MIDDLE, 3.0);
        gesture.at_edge();
        assert_eq!(gesture.up(3.05), None);
        assert_eq!(gesture.tick(4.0), Some(Out::Tap), "a tap there counts");
    }

    #[test]
    fn taps_at_two_sides_are_two_taps() {
        let mut gesture = Gesture::default();
        tap(&mut gesture, LEFT, 1.0);
        assert_eq!(tap(&mut gesture, RIGHT, 1.2), [Out::Tap]);
        assert_eq!(gesture.tick(2.0), Some(Out::Tap));
    }

    #[test]
    fn the_second_tap_held_plays_fast_until_it_lifts() {
        let mut gesture = Gesture::default();
        tap(&mut gesture, RIGHT, 1.0);
        assert_eq!(gesture.down(VIDEO, RIGHT, 1.2), None);
        let next = gesture.next().unwrap();
        assert!((next - 1.45).abs() < 1e-9);
        assert_eq!(gesture.tick(next), Some(Out::Fast(true)));
        assert_eq!(
            gesture.moved(VIDEO, RIGHT + vec2(-200.0, 90.0)),
            None,
            "the finger may wander"
        );
        assert_eq!(gesture.up(5.0), Some(Out::Fast(false)));
        assert_eq!(gesture.tick(9.0), None, "no tap and no skip comes after it");
    }

    #[test]
    fn a_plain_hold_plays_fast_too_and_a_lost_finger_ends_it() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        assert_eq!(gesture.tick(1.3), None);
        assert_eq!(gesture.tick(1.41), Some(Out::Fast(true)));
        assert_eq!(gesture.cancel(), Some(Out::Fast(false)));
        assert_eq!(gesture.cancel(), None);
    }

    #[test]
    fn a_thumb_that_rolls_still_holds() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        assert_eq!(gesture.moved(VIDEO, MIDDLE + vec2(13.0, 18.0)), None);
        assert_eq!(gesture.tick(1.41), Some(Out::Fast(true)), "a plain hold");
        gesture.up(2.0);
        tap(&mut gesture, RIGHT, 5.0);
        gesture.down(VIDEO, RIGHT + vec2(-30.0, 20.0), 5.2);
        assert_eq!(gesture.moved(VIDEO, RIGHT + vec2(-60.0, 50.0)), None);
        assert_eq!(gesture.tick(5.46), Some(Out::Fast(true)), "a second tap");
    }

    #[test]
    fn two_taps_across_the_middle_belong_together() {
        let mut gesture = Gesture::default();
        tap(&mut gesture, MIDDLE - vec2(20.0, 0.0), 1.0);
        assert_eq!(gesture.down(VIDEO, MIDDLE + vec2(20.0, 0.0), 1.2), None);
        assert_eq!(gesture.tick(1.46), Some(Out::Fast(true)));
        assert_eq!(gesture.up(3.0), Some(Out::Fast(false)));
        tap(&mut gesture, MIDDLE - vec2(20.0, 0.0), 5.0);
        assert_eq!(
            tap(&mut gesture, MIDDLE + vec2(20.0, 0.0), 5.2),
            [Out::Skip {
                forward: false,
                taps: 1
            }],
            "the first one says which way"
        );
    }

    #[test]
    fn a_finger_the_glass_lost_goes_on() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        gesture.tick(1.41);
        gesture.moved(VIDEO, RIGHT);
        assert_eq!(gesture.up(3.0), Some(Out::Fast(false)));
        assert_eq!(gesture.down(VIDEO, RIGHT + vec2(20.0, 0.0), 3.1), None);
        assert_eq!(gesture.tick(3.19), Some(Out::Fast(true)));
        assert!(gesture.fast());
        assert_eq!(gesture.up(4.0), Some(Out::Fast(false)));
        assert_eq!(tap(&mut gesture, RIGHT, 4.1), [], "a tap stays a tap");
        assert_eq!(gesture.tick(5.0), Some(Out::Tap));
        gesture.down(VIDEO, RIGHT, 6.0);
        assert_eq!(gesture.tick(6.2), None, "later it is a new hold");
    }

    #[test]
    fn a_hold_seen_only_when_it_ends_is_no_tap() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        assert_eq!(gesture.up(3.0), None, "fast and back at once is nothing");
        assert_eq!(gesture.tick(4.0), None);
    }

    #[test]
    fn up_and_down_take_the_video_along() {
        for way in [-1.0, 1.0] {
            let mut gesture = Gesture::default();
            gesture.down(VIDEO, MIDDLE, 1.0);
            let to = |y: f32| MIDDLE + vec2(5.0, y * way);
            assert_eq!(gesture.moved(VIDEO, to(20.0)), None, "a wobble");
            assert_eq!(gesture.moved(VIDEO, to(30.0)), Some(Out::Pull(6.0 * way)));
            assert_eq!(
                gesture.moved(VIDEO, to(170.0)),
                Some(Out::Pull(146.0 * way))
            );
            assert_eq!(gesture.tick(3.0), None, "a movement is no hold");
            assert_eq!(
                gesture.moved(VIDEO, to(0.0)),
                Some(Out::Pull(-24.0 * way)),
                "and back"
            );
            assert_eq!(gesture.up(3.1), Some(Out::PullEnd { quick: Some(0.0) }));
            assert_eq!(gesture.tick(9.0), None, "no tap comes after it");
        }
    }

    #[test]
    fn a_quick_pull_has_a_speed_however_few_frames_saw_it() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        gesture.moved(VIDEO, MIDDLE - vec2(0.0, 140.0));
        let Some(Out::PullEnd { quick: Some(speed) }) = gesture.up(1.112) else {
            panic!("a pull ends as one");
        };
        assert!((speed + 1250.0).abs() < 1.0, "{speed}");
    }

    #[test]
    fn a_lost_finger_ends_a_pull_without_going_on() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        gesture.moved(VIDEO, MIDDLE + vec2(0.0, 90.0));
        assert_eq!(gesture.cancel(), Some(Out::PullEnd { quick: None }));
    }

    #[test]
    fn a_held_finger_that_wobbles_never_pulls_and_fast_playback_stays_a_hold() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        for (step, y) in [12.0, 23.0, -20.0].into_iter().enumerate() {
            assert_eq!(gesture.moved(VIDEO, MIDDLE + vec2(0.0, y)), None, "{step}");
        }
        assert_eq!(gesture.tick(1.5), Some(Out::Fast(true)));
        for y in [30.0, 200.0, -200.0] {
            assert_eq!(gesture.moved(VIDEO, MIDDLE + vec2(0.0, y)), None);
            assert_eq!(gesture.moved(VIDEO, MIDDLE + vec2(y, 0.0)), None);
        }
        assert_eq!(gesture.up(4.0), Some(Out::Fast(false)));
    }

    #[test]
    fn across_seeks_from_where_the_finger_came_down() {
        let mut gesture = Gesture::default();
        gesture.down(VIDEO, MIDDLE, 1.0);
        assert_eq!(
            gesture.moved(VIDEO, MIDDLE + vec2(8.0, 0.0)),
            None,
            "a wobble"
        );
        assert_eq!(
            gesture.moved(VIDEO, MIDDLE + vec2(80.0, 10.0)),
            Some(Out::Scrub(0.1))
        );
        assert_eq!(
            gesture.moved(VIDEO, MIDDLE + vec2(-80.0, 90.0)),
            Some(Out::Scrub(-0.1))
        );
        assert_eq!(gesture.up(2.0), Some(Out::ScrubEnd { go: true }));
        gesture.down(VIDEO, MIDDLE, 3.0);
        gesture.moved(VIDEO, pos2(500.0, 200.0));
        assert_eq!(gesture.cancel(), Some(Out::ScrubEnd { go: false }));
    }

    #[test]
    fn the_width_is_worth_more_in_a_long_video() {
        assert_eq!(reach(30.0), 30.0);
        assert_eq!(reach(200.0), 60.0);
        assert_eq!(reach(1200.0), 300.0);
        assert_eq!(reach(36000.0), 900.0);
        assert_eq!(reach(0.0), 0.0);
    }
}
