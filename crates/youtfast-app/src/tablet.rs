//! What the tablet adds to the application: the state its views keep, and what happens when the screen locks or the
//! window goes out of sight.

use std::sync::LazyLock;

use super::{App, Duration, Instant, Mpv, State, View};

/// How long the window stays hidden before the pictures stop. A look at another application costs less than fetching them
/// again: a decoder hardly faster than 60 pictures a second then takes long to catch up with the sound.
/// `YOUTFAST_HIDDEN_FOR` sets other seconds, for tests.
static HIDDEN_FOR: LazyLock<Duration> = LazyLock::new(|| {
    let seconds = std::env::var("YOUTFAST_HIDDEN_FOR").ok();
    Duration::from_secs(seconds.and_then(|s| s.parse().ok()).unwrap_or(30))
});
/// How long the sound does not wait for the pictures after they start again.
const CATCH_UP_FOR: Duration = Duration::from_secs(15);

/// How long the window may still be full screen after the video no longer is. The desktop answers a request later, and
/// moves the window meanwhile.
const LEAVES_FULLSCREEN: Duration = Duration::from_millis(700);

/// A window that stayed full screen without a video that is. It covers the bar at the top then, and the on-screen
/// keyboard opens behind it.
#[derive(Debug, Default)]
pub(super) struct Stuck {
    since: Option<Instant>,
}

impl Stuck {
    /// Whether to ask once more, or when to look again.
    fn look(&mut self, window: bool, video: bool, now: Instant) -> Result<bool, Duration> {
        if !window || video {
            self.since = None;
            return Ok(false);
        }
        let waited = now.duration_since(*self.since.get_or_insert(now));
        if waited < LEAVES_FULLSCREEN {
            return Err(LEAVES_FULLSCREEN - waited);
        }
        self.since = Some(now);
        Ok(true)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tablet {
    /// The tablet interface is drawn. Off only in the tests written for the desktop one.
    pub on: bool,
    /// The video whose comments are open. Another video starts with them closed.
    pub comments: Option<String>,
    /// The controls lie over the video. While it plays they go by themselves at `controls_until`.
    pub controls: bool,
    /// The speed to go back to when the finger that plays at double speed lifts.
    pub fast: Option<f64>,
    /// The pages that do not fit in the bottom bar are listed.
    pub more: bool,
    pub locked: bool,
    /// The page that is under the watch page, if its content is the one at hand: it shows while the video is pulled
    /// down.
    pub under: Option<View>,
}

impl Tablet {
    pub fn on() -> Self {
        Self {
            on: true,
            ..Self::default()
        }
    }
}

/// What a tick changes, apart from the player so that it can be tested.
#[derive(Debug, PartialEq, Eq)]
struct Tick {
    pause: bool,
    unseen: bool,
    awake: bool,
}

/// `was_locked` is the lock at the last tick, `picture` whether the open file has or would have one, `endless` whether it
/// is a Short that begins again by itself.
fn tick(was_locked: bool, locked: bool, hidden: bool, playing: bool, picture: bool, endless: bool) -> Tick {
    // What plays goes on behind a locked screen, without pictures. Only a Short stops: it would begin again for ever and
    // keep the tablet from sleeping. The lock screen's own play button still starts it.
    let pause = locked && !was_locked && playing && picture && endless;
    let seen = !locked && !hidden;
    Tick {
        pause,
        unseen: !seen,
        awake: seen && playing && picture,
    }
}

impl App {
    pub(super) fn tablet_tick(&mut self, ctx: &egui::Context) {
        if !self.state.tablet.on {
            return;
        }
        let out_of_sight = ctx.input(|input| input.viewport().visible() == Some(false));
        let now = Instant::now();
        // Only a window in sight is touched. Whatever was said about it before, its pictures are wanted.
        if ctx.input(|input| input.events.iter().any(is_touch)) {
            self.session.touched();
            self.hidden_since = None;
        }
        let hidden = if out_of_sight {
            let since = *self.hidden_since.get_or_insert(now);
            let waited = now.duration_since(since);
            if waited < *HIDDEN_FOR {
                ctx.request_repaint_after(*HIDDEN_FOR - waited);
            }
            waited >= *HIDDEN_FOR
        } else {
            self.hidden_since = None;
            false
        };
        let window = ctx.input(|input| input.viewport().fullscreen == Some(true));
        match self.stuck.look(window, self.state.fullscreen, now) {
            Ok(false) => {}
            Ok(true) => {
                eprintln!("youtfast: the window stayed full screen, asked again to leave it");
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.request_repaint_after(LEAVES_FULLSCREEN);
            }
            Err(wait) => ctx.request_repaint_after(wait),
        }
        self.print_stats(now);
        self.notice_tick(ctx, now);
        let locked = self.session.locked();
        if locked && !self.state.tablet.locked && self.casting() {
            // Should the TV not take the video, it does not start behind the lock screen.
            self.with_player(|player| player.set_paused(true));
        }
        let (playing, picture) = playing(&self.state, self.player.as_ref());
        let endless = self.state.watching.as_ref().is_some_and(|video| self.state.loops_short(video));
        let tick = tick(self.state.tablet.locked, locked, hidden, playing, picture, endless);
        self.state.tablet.locked = locked;
        if tick.pause {
            eprintln!("youtfast: a Short paused, the screen locked");
            self.with_player(|player| player.set_paused(true));
        }
        if let Some(player) = &mut self.player
            && player.unseen() != tick.unseen
        {
            // The pictures have to be fetched again; the sound, which is there already, goes on meanwhile. A paused video
            // waits for them instead.
            let catches_up = !tick.unseen && !player.resumes_together();
            self.catching_up = catches_up.then_some(now + CATCH_UP_FOR);
            if let Err(error) = player
                .set_waits_for_data(!catches_up)
                .and_then(|()| player.set_unseen(tick.unseen))
            {
                log::warn!("mpv: {error}");
            }
            if !tick.unseen {
                self.resume_loaded_picture();
            }
        }
        if let Some(until) = self.catching_up {
            if now < until {
                ctx.request_repaint_after(until - now);
            } else {
                self.catching_up = None;
                self.with_player(|player| player.set_waits_for_data(true));
            }
        }
        if let Some(player) = &mut self.player
            && let Err(error) = player.set_coarse_position(true)
        {
            log::warn!("mpv: {error}");
        }
        self.session.keep_awake(tick.awake);
        eframe::set_self_paced(tick.awake && !out_of_sight);
        // The interface that ends a hold is not drawn now.
        if (locked || out_of_sight)
            && let Some(speed) = self.state.tablet.fast.take()
        {
            self.set_temporary_speed(speed);
        }
    }
}

impl App {
    /// A notice goes by itself, as on a phone. One that asks for something stays.
    fn notice_tick(&mut self, ctx: &egui::Context, now: Instant) {
        let Some(notice) = &self.state.notice else {
            self.notice_since = None;
            return;
        };
        let Some(shown) = notice_time(notice) else {
            return;
        };
        let since = match &self.notice_since {
            Some((seen, since)) if seen == notice => *since,
            _ => {
                self.notice_since = Some((notice.clone(), now));
                now
            }
        };
        let gone = now.duration_since(since);
        if gone >= shown {
            self.state.notice = None;
            self.notice_since = None;
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(shown - gone);
        }
    }
}

/// How long a notice stays; `None`: until it is closed.
fn notice_time(notice: &str) -> Option<Duration> {
    if notice.contains("version") || notice.contains("Update") {
        None
    } else if notice.starts_with("Could not") {
        Some(Duration::from_secs(8))
    } else if notice.contains("TV") {
        // Longer to read, or with a button to reach.
        Some(Duration::from_secs(7))
    } else {
        Some(Duration::from_secs(3))
    }
}

impl App {
    /// With `YOUTFAST_STATS=5`, a line about the video every five seconds, for `youtfast-measure` and the tests.
    fn print_stats(&mut self, now: Instant) {
        static EVERY: LazyLock<Option<Duration>> = LazyLock::new(|| {
            let seconds = std::env::var("YOUTFAST_STATS").ok()?.parse().ok()?;
            Duration::try_from_secs_f64(seconds).ok()
        });
        if EVERY.is_none() {
            return;
        }
        self.pace.drawn(now);
        if let Some(every) = *EVERY
            && self.stats_at.is_none_or(|at| now.duration_since(at) >= every)
            && let Some(player) = &self.player
        {
            self.stats_at = Some(now);
            eprintln!("youtfast-stats {} {}", player.stats(), self.pace.take());
        }
    }
}

/// How evenly the page is drawn, for the measurements.
#[derive(Default)]
pub(crate) struct Pace {
    last: Option<Instant>,
    gaps: Vec<Duration>,
}

impl Pace {
    fn drawn(&mut self, now: Instant) {
        if let Some(last) = self.last.replace(now) {
            self.gaps.push(now.duration_since(last));
        }
    }

    /// Times drawn since the last call, and the middle, 95th percentile and longest wait between two, in ms.
    fn take(&mut self) -> String {
        let mut gaps = std::mem::take(&mut self.gaps);
        gaps.sort();
        let at = |part: usize| {
            let index = (gaps.len() * part / 100).min(gaps.len().saturating_sub(1));
            gaps.get(index).map_or(0.0, |gap| gap.as_secs_f64() * 1000.0)
        };
        format!(
            "drawn={} gap={:.1} gap95={:.1} gapmax={:.1}",
            gaps.len(),
            at(50),
            at(95),
            at(100)
        )
    }
}

fn is_touch(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::PointerButton { pressed: true, .. }
            | egui::Event::Touch {
                phase: egui::TouchPhase::Start,
                ..
            }
    )
}

/// Whether something plays, and whether with pictures.
fn playing(state: &State, player: Option<&Mpv>) -> (bool, bool) {
    let playing = player.is_some_and(|player| {
        let status = player.status();
        !status.idle && !status.paused
    });
    (playing && state.watching.is_some(), !state.audio_only)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pace_is_told_once() {
        let mut pace = Pace::default();
        let start = Instant::now();
        for ms in [0, 10, 20, 60] {
            pace.drawn(start + Duration::from_millis(ms));
        }
        assert_eq!(pace.take(), "drawn=3 gap=10.0 gap95=40.0 gapmax=40.0");
        assert_eq!(pace.take(), "drawn=0 gap=0.0 gap95=0.0 gapmax=0.0");
    }

    #[test]
    fn a_window_that_stays_full_screen_is_asked_again_until_it_leaves() {
        let mut stuck = Stuck::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(stuck.look(true, true, at(0)), Ok(false), "wanted");
        assert_eq!(stuck.look(true, false, at(10)), Err(LEAVES_FULLSCREEN));
        assert!(stuck.look(true, false, at(400)).is_err(), "on its way");
        assert_eq!(stuck.look(true, false, at(710)), Ok(true));
        assert!(stuck.look(true, false, at(720)).is_err(), "not every frame");
        assert_eq!(stuck.look(true, false, at(1410)), Ok(true));
        assert_eq!(stuck.look(false, false, at(1500)), Ok(false), "gone");
        assert!(stuck.look(true, false, at(1600)).is_err(), "a new one waits again");
        assert_eq!(stuck.look(true, true, at(3000)), Ok(false));
    }

    #[test]
    fn behind_a_locked_screen_only_the_pictures_stop() {
        let goes_on = Tick {
            pause: false,
            unseen: true,
            awake: false,
        };
        assert_eq!(tick(false, true, false, true, true, false), goes_on, "a video");
        assert_eq!(tick(false, true, false, true, false, false), goes_on, "sound alone");
        assert!(tick(false, true, false, true, true, true).pause, "a Short never ends");
        assert_eq!(tick(true, true, false, true, true, true), goes_on, "started on the lock screen");
    }

    #[test]
    fn the_screen_stays_on_only_for_a_video_that_plays_in_sight() {
        assert!(tick(false, false, false, true, true, false).awake);
        assert!(!tick(false, false, false, false, true, false).awake, "paused");
        assert!(!tick(false, false, false, true, false, false).awake, "sound alone");
        assert!(!tick(false, false, true, true, true, false).awake, "hidden");
        assert!(
            tick(false, false, true, true, true, false).unseen,
            "a hidden window needs no pictures"
        );
    }

    #[test]
    fn a_notice_goes_by_itself_unless_it_asks_for_something() {
        assert_eq!(notice_time("Link copied"), Some(Duration::from_secs(3)));
        assert_eq!(notice_time("Could not save"), Some(Duration::from_secs(8)));
        assert_eq!(notice_time("A new version of YouTFast is available."), None);
        assert_eq!(notice_time("Update installed. Restart YouTFast to use the new version."), None);
    }
}
