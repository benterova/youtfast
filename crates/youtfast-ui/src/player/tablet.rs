//! The player under a finger: [`Gesture`] says what the finger means, and the controls are few and large.

use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, Id, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use youtfast_app::player::{at_live_edge, captions_offered};
use youtfast_app::{Action, PlayerMenu, State, touch};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_core::model::View;
use youtfast_core::util;
use youtfast_i18n::gettext as tr;
use youtfast_mpv::{Status, VideoSurface};

use super::controls::{chapter_at, live_rewinds, seek_bar, timeline};
use super::surface::{on_video_style, picture};
use super::{menu, overlays};
use crate::motion::{self, Change, Mark, Reveal};
use crate::tablet::TARGET;
use crate::tablet::gesture::{Gesture, Out, reach};
use crate::tablet::journey::{self, Landing};
use crate::widgets;

/// How long the controls stay while a video plays.
const CONTROLS_FOR: Duration = Duration::from_secs(3);
/// How long the note about a skip stays, in seconds.
const SKIP_NOTE: f64 = 0.7;
/// What one skip is, in seconds.
const SKIP: f64 = 10.0;
const FAST: f64 = 2.0;
/// The height in which a finger finds the seek bar.
const SEEK: f32 = 44.0;
/// Swipes that begin this close to the edge of the window are left to the system.
const EDGE: f32 = 24.0;

#[derive(Clone, Default)]
struct Finger {
    gesture: Gesture,
    /// Where the video was when the finger began to seek.
    scrub_from: Option<f64>,
    /// The last skip: forward, how many, and until when to say so.
    skip: Option<(bool, u32, f64)>,
    was_paused: bool,
    /// The video it is on.
    video: Option<String>,
    /// What this finger did is over, though it still lies there.
    spent: bool,
    /// Where the controls lay in the last frame. egui gives a press on one of them to the video below too, as the
    /// start of a drag.
    covered: Vec<Rect>,
}

fn finger_id() -> Id {
    Id::new("tablet-player-finger")
}

/// Whether the fast playback this finger started must end, whatever became of the player.
pub(crate) fn settle(ctx: &egui::Context, state: &mut State, actions: &mut Vec<Action>) {
    if state.view != View::Watch {
        state.seek_preview = None;
        ctx.data_mut(|data| data.remove::<Finger>(finger_id()));
    }
    let pressed = ctx
        .data(|data| data.get_temp::<Finger>(finger_id()))
        .is_some_and(|finger| finger.gesture.pressed());
    if !pressed && let Some(speed) = state.tablet.fast.take() {
        actions.push(Action::SetTemporarySpeed(speed));
    }
}

/// Follow the finger on the video, `response`, and carry out what it means.
fn follow(
    ui: &Ui,
    response: &egui::Response,
    state: &mut State,
    status: &Status,
    finger: &mut Finger,
    actions: &mut Vec<Action>,
) {
    let rect = response.rect;
    // The place stays known in the frame in which the finger lifts. The start is where it touched: a quick swipe can lie
    // within one slow frame.
    let fast = finger.gesture.fast();
    let (now, at, start, released, lost, down) = ui.input(|input| {
        (
            input.time,
            input.pointer.interact_pos().or(input.pointer.latest_pos()),
            input.pointer.press_origin(),
            input.pointer.primary_released(),
            // While it plays fast, a palm or the other thumb may touch the glass too.
            (input.multi_touch().is_some() && !fast) || !input.focused,
            input.pointer.any_down(),
        )
    });
    let lost = lost || touch::cancelled(ui.ctx());
    if !ui.input(|input| input.pointer.any_down()) {
        finger.spent = false;
    }
    let edge = !ui
        .ctx()
        .content_rect()
        .shrink(EDGE)
        .contains(start.or(at).unwrap_or(rect.center()));
    let mut outs = Vec::new();
    let gesture = &mut finger.gesture;
    let held = if fast {
        down
    } else {
        response.is_pointer_button_down_on()
    };
    if gesture.pressed() {
        if let Some(at) = at
            && !lost
        {
            outs.extend(gesture.moved(rect, at));
        }
        if lost {
            finger.spent = true;
            outs.extend(gesture.cancel());
        } else if released {
            outs.extend(gesture.up(now));
        } else if !held {
            outs.extend(gesture.cancel());
        }
    } else if !lost
        && !finger.spent
        && let Some(at) = at.or(response.interact_pointer_pos())
        && let start = start.unwrap_or(at)
        && !finger.covered.iter().any(|rect| rect.contains(start))
    {
        if response.is_pointer_button_down_on() {
            outs.extend(gesture.down(rect, start, now));
            if edge {
                gesture.at_edge();
            }
            outs.extend(gesture.moved(rect, at));
        } else if response.clicked() || response.drag_stopped() {
            // Down and up within one frame.
            outs.extend(gesture.down(rect, start, now));
            if edge {
                gesture.at_edge();
            }
            outs.extend(gesture.moved(rect, at));
            outs.extend(gesture.up(now));
        }
    }
    outs.extend(gesture.tick(now));
    if let Some(next) = gesture.next() {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64((next - now).max(0.001)));
    }
    let live = state.watching_live();
    let casting = state.cast.session.is_some();
    let (first, last) = timeline(live, status);
    let can_seek = if live {
        !casting && status.seekable && last - first > 15.0
    } else {
        status.duration > 0.0
    };
    for out in outs {
        match out {
            Out::Tap if state.player_menu != PlayerMenu::Closed => {
                state.player_menu = PlayerMenu::Closed
            }
            Out::Tap => {
                state.tablet.controls = !state.tablet.controls;
                state.controls_until = Some(Instant::now() + CONTROLS_FOR);
            }
            Out::Skip { forward, taps } => {
                // At the edge of a live stream there is nothing further on.
                if can_seek && !(forward && at_live_edge(live, status)) {
                    finger.skip = Some((forward, taps, now + SKIP_NOTE));
                    actions.push(Action::SeekBy(if forward { SKIP } else { -SKIP }));
                }
            }
            Out::Fast(true) => {
                if !status.paused && !status.idle && !at_live_edge(state.watching_live(), status) {
                    state.tablet.fast = Some(status.speed);
                    state.tablet.controls = false;
                    actions.push(Action::SetTemporarySpeed(FAST));
                }
            }
            Out::Fast(false) => {
                if let Some(speed) = state.tablet.fast.take() {
                    actions.push(Action::SetTemporarySpeed(speed));
                }
            }
            Out::Pull(by) => {
                let y = start.or(at).unwrap_or(rect.center()).y;
                journey::update(ui.ctx(), |journey| {
                    if !journey.pulled() {
                        journey.grab(y);
                    }
                    journey.follow(by);
                });
                journey::again_from_here(ui.ctx());
            }
            Out::PullEnd { quick } => {
                let seen = ui.input(|input| input.pointer.velocity().y);
                // The faster of the two: a slow frame hides speed, it never adds any.
                let speed = quick.map(|quick| {
                    if quick.abs() > seen.abs() {
                        quick
                    } else {
                        seen
                    }
                });
                let landing = journey::update(ui.ctx(), |journey| journey.release(speed));
                journey::again_from_here(ui.ctx());
                match landing {
                    Landing::Back => {}
                    Landing::Mini => minimise(state, actions),
                    Landing::Full => actions.push(Action::ToggleFullscreen),
                    Landing::Page => actions.push(Action::ExitFullscreen),
                }
            }
            Out::Scrub(part) => {
                if can_seek {
                    let from = *finger.scrub_from.get_or_insert(status.position);
                    let to = from + f64::from(part) * reach(last - first);
                    state.seek_preview = Some(to.clamp(first, last));
                }
            }
            Out::ScrubEnd { go } => {
                finger.scrub_from = None;
                if let Some(seconds) = state.seek_preview.take()
                    && go
                {
                    actions.push(Action::SeekTo {
                        seconds,
                        exact: true,
                    });
                }
            }
        }
    }
}

/// Leave the page; the video goes on in the bar.
fn minimise(state: &mut State, actions: &mut Vec<Action>) {
    state.mini_closed = false;
    state.tablet.controls = false;
    actions.push(Action::LeaveWatch);
}

/// So far may the video be scrolled and still take swipes itself.
const AWAY: f32 = 8.0;

/// The video in `rect` with everything over it.
pub(crate) fn player_tablet(
    ui: &mut Ui,
    rect: Rect,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    full: bool,
    actions: &mut Vec<Action>,
) {
    // Partly scrolled out of its page, the video leaves the finger to the page: a swipe back down shall not shrink it.
    let away = !full && ui.clip_rect().top() - rect.top() > AWAY;
    let sense = if away {
        Sense::click()
    } else {
        Sense::click_and_drag()
    };
    let from = Mark::new(ui);
    let way = journey::update(ui.ctx(), |journey| {
        if !full {
            journey.laid_out(rect);
        }
        journey.clone()
    });
    // On its way the video is where it is seen; `tablet::show` paints it there, over everything.
    let place = if way.apart {
        way.shown(aspect(status)).0
    } else {
        rect
    };
    let response = ui.interact(place, Id::new("tablet-video"), sense);
    if !way.apart {
        picture(ui, rect, state, status, surface);
    }
    let over = Mark::new(ui);
    if let Some(status) = status {
        over_video(ui, rect, state, status, full, away, &response, actions);
    }
    let shapes = way.apart.then(|| over.copy(ui.ctx()));
    if way.apart {
        over.change(ui.ctx(), &Change::fade(0.0));
    }
    let to = Mark::new(ui);
    journey::update(ui.ctx(), |journey| {
        journey.over = shapes;
        journey.player = (from.index(), to.index());
    });
}

/// Width by height of the picture.
pub(crate) fn aspect(status: Option<&Status>) -> f32 {
    let known = status.map(|status| status.video_aspect as f32);
    known
        .filter(|aspect| aspect.is_finite() && *aspect > 0.1)
        .unwrap_or(16.0 / 9.0)
}

/// What the finger does, and everything over the picture.
#[allow(clippy::too_many_arguments)]
fn over_video(
    ui: &mut Ui,
    rect: Rect,
    state: &mut State,
    status: &Status,
    full: bool,
    away: bool,
    response: &egui::Response,
    actions: &mut Vec<Action>,
) {
    let mut finger = ui
        .ctx()
        .data(|data| data.get_temp::<Finger>(finger_id()))
        .unwrap_or_default();
    let video = state.watching.as_ref().map(|video| video.id.to_string());
    if finger.video != video {
        // Another video: the finger that lies on it still held the last one.
        finger = Finger {
            video,
            spent: ui.input(|input| input.pointer.any_down()),
            was_paused: finger.was_paused,
            ..Finger::default()
        };
        if let Some(speed) = state.tablet.fast.take()
            && status.speed == FAST
        {
            actions.push(Action::SetTemporarySpeed(speed));
        }
    }
    // Paused from elsewhere, the video shows how to go on.
    if status.paused && !finger.was_paused && !status.idle {
        state.tablet.controls = true;
    }
    finger.was_paused = status.paused;
    if away {
        if response.clicked() {
            state.tablet.controls = !state.tablet.controls;
        }
        // Nor does the same finger, once it has brought the video back.
        finger.spent |= ui.input(|input| input.pointer.any_down());
    } else if state.autoplay.is_none() {
        follow(ui, response, state, status, &mut finger, actions);
    }
    notes(ui, rect, state, status, &mut finger, actions);
    let scrubbing = finger.scrub_from.is_some();
    finger.covered.clear();
    controls(
        ui,
        rect,
        state,
        status,
        full,
        scrubbing,
        response,
        &mut finger.covered,
        actions,
    );
    ui.ctx()
        .data_mut(|data| data.insert_temp(finger_id(), finger));
}

/// Everything over the picture that takes a tap; `covered` gets where.
#[allow(clippy::too_many_arguments)]
fn controls(
    ui: &mut Ui,
    rect: Rect,
    state: &mut State,
    status: &Status,
    full: bool,
    scrubbing: bool,
    video: &egui::Response,
    covered: &mut Vec<Rect>,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;
    let before = state.player_menu;
    let mut over = ui.new_child(UiBuilder::new().id_salt("tablet-player").max_rect(rect));
    let ui = &mut over;
    on_video_style(ui);
    if state.autoplay.is_some() {
        overlays::countdown(ui, rect, state, actions);
        return;
    }
    if state.player_error.is_some() {
        let button = Rect::from_center_size(rect.center() + vec2(0.0, 72.0), vec2(180.0, TARGET));
        covered.push(button);
        let may = crate::youtube_pause::retry_enabled(state.youtube_requests, Instant::now());
        ui.scope_builder(UiBuilder::new().max_rect(button), |ui| {
            let retry = egui::Button::new(tr(locale, "Retry")).min_size(button.size());
            if ui.add_enabled(may, retry).clicked() {
                actions.push(Action::RetryPlayback);
            }
        });
    }
    let now = Instant::now();
    let busy =
        state.player_menu != PlayerMenu::Closed || (state.seek_preview.is_some() && !scrubbing);
    if state.tablet.controls {
        let touched = ui.input(|input| {
            input.pointer.any_down()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| rect.contains(at))
        });
        if busy || touched || state.controls_until.is_none() {
            state.controls_until = Some(now + CONTROLS_FOR);
        }
        if !status.paused && !busy {
            match state.controls_until.filter(|until| *until > now) {
                Some(until) => ui.ctx().request_repaint_after(until - now),
                None => state.tablet.controls = false,
            }
        }
    }
    let shown = (state.tablet.controls || busy) && !scrubbing && state.tablet.fast.is_none();
    let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - SEEK - TARGET), rect.max);
    covered.extend(overlays::skip_button(
        ui, rect, strip, state, status, shown, actions,
    ));
    Reveal::new("tablet-controls", shown).show(ui, |ui| {
        buttons(ui, rect, strip, state, status, full, covered, actions);
    });
    if state.player_menu != PlayerMenu::Closed {
        let window = ui.ctx().content_rect();
        let live = state.watching_live();
        let mut top = ui.new_child(UiBuilder::new().id_salt("tablet-menu").max_rect(window));
        top.set_clip_rect(window);
        let elsewhere = menu::menu(&mut top, window, state, status, live, actions);
        // Not the tap that just opened it. A tap on the video closes it too, through the gesture.
        if elsewhere
            && state.player_menu == before
            && !video.is_pointer_button_down_on()
            && !video.clicked()
        {
            state.player_menu = PlayerMenu::Closed;
        }
    }
}

/// What is said over the picture without any controls: a skip, the double speed, the time a finger seeks to.
fn notes(
    ui: &mut Ui,
    rect: Rect,
    state: &State,
    status: &Status,
    finger: &mut Finger,
    actions: &mut Vec<Action>,
) {
    let now = ui.input(|input| input.time);
    finger.skip = finger.skip.filter(|(_, _, until)| *until > now);
    if let Some((forward, taps, until)) = finger.skip {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(until - now));
        skipped(
            ui,
            rect,
            forward,
            f64::from(taps) * SKIP,
            ((until - now) / SKIP_NOTE) as f32,
        );
    } else {
        overlays::osd(ui, rect, state);
    }
    Reveal::new("tablet-fast", state.tablet.fast.is_some())
        .from(vec2(0.0, -8.0))
        .show(ui, |ui| {
            overlays::bubble(ui, pos2(rect.center().x, rect.top() + 40.0), "2×");
        });
    if let (Some(from), Some(to)) = (finger.scrub_from, state.seek_preview) {
        let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 6.0), rect.max);
        let live = state.watching_live();
        let (first, last) = timeline(live, status);
        let part = ((to - first) / (last - first).max(0.001)).clamp(0.0, 1.0) as f32;
        let played = Rect::from_min_size(bar.min, vec2(bar.width() * part, bar.height()));
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, Color32::from_white_alpha(70));
        ui.painter()
            .rect_filled(played, CornerRadius::ZERO, state.palette.accent);
        if !live {
            crate::extras::seek_preview(ui, bar, state, to, actions);
        }
        let sign = if to < from { "−" } else { "+" };
        let text = format!(
            "{}   {sign}{}",
            if live { live_time(last - to) } else { util::duration(to) },
            util::duration((to - from).abs())
        );
        overlays::bubble(ui, pos2(rect.center().x, rect.bottom() - 20.0), &text);
    }
}

/// The ripple of a skip: a round shade over that side, arrows that run its way, and the seconds so far. `left` falls
/// from 1 to 0.
fn skipped(ui: &Ui, rect: Rect, forward: bool, seconds: f64, left: f32) {
    let way = if forward { 1.0 } else { -1.0 };
    let side = if forward { rect.right() } else { rect.left() };
    let fade = (left * 3.0).clamp(0.0, 1.0);
    let shade = |most: f32| Color32::from_white_alpha((most * fade) as u8);
    let radius = rect.height().max(rect.width() * 0.5);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let middle = pos2(side + way * (radius - rect.width() * 0.36), rect.center().y);
    painter.circle_filled(middle, radius, shade(46.0));
    let at = pos2(side - way * rect.width() * 0.17, rect.center().y);
    let lit = ((1.0 - left) * 6.0) as usize % 3;
    for arrow in 0..3 {
        let x = at.x + way * (arrow as f32 - 1.0) * 18.0;
        let y = at.y - 14.0;
        let points = vec![
            pos2(x - way * 6.0, y - 9.0),
            pos2(x + way * 8.0, y),
            pos2(x - way * 6.0, y + 9.0),
        ];
        let color = shade(if arrow == lit { 255.0 } else { 130.0 });
        painter.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    }
    painter.text(
        at + vec2(0.0, 14.0),
        egui::Align2::CENTER_CENTER,
        format!("{}{seconds:.0} s", if forward { "+" } else { "−" }),
        theme::semibold(16.0),
        shade(255.0),
    );
}

/// YouTube's switch for playing the next video by itself. Returns whether it was tapped.
fn autoplay_switch(ui: &Ui, at: egui::Pos2, on: bool, label: &str) -> bool {
    let place = Rect::from_center_size(at, vec2(TARGET, TARGET));
    let response = ui.interact(place, Id::new("tablet-autoplay"), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, label));
    let track = Rect::from_center_size(at, vec2(34.0, 14.0));
    ui.painter()
        .rect_filled(track, CornerRadius::same(7), Color32::from_white_alpha(110));
    let ctx = ui.ctx();
    let part = ctx.animate_bool_with_time(response.id.with("on"), on, motion::IN);
    let part = motion::between(part, 0.0, 1.0);
    let knob = pos2(track.left() + 8.0 + (track.width() - 16.0) * part, at.y);
    let color = widgets::mix(Color32::from_gray(190), Color32::WHITE, part);
    ui.painter().circle_filled(knob, 10.0, color);
    let icon = if on { Icon::Play } else { Icon::Pause };
    icon.image(Color32::BLACK, 12.0)
        .paint_at(ui, Rect::from_center_size(knob, vec2(12.0, 12.0)));
    response.clicked()
}

/// How far behind its edge a place in a live stream is.
fn live_time(behind: f64) -> String {
    format!("−{}", util::duration(behind.max(0.0)))
}

/// Red and still at the edge of a live stream; behind it, a button that leads back.
fn live_button(
    ui: &mut Ui,
    left: egui::Pos2,
    state: &State,
    behind: bool,
    paused: bool,
    actions: &mut Vec<Action>,
) -> Rect {
    let locale = state.settings.language;
    let text = tr(locale, if behind { "Go to live" } else { "LIVE" });
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::semibold(14.0), Color32::WHITE);
    let size = vec2(galley.size().x + 40.0, TARGET);
    let place = Rect::from_min_size(left - vec2(0.0, TARGET / 2.0), size);
    let response = ui.interact(place, Id::new("tablet-live"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, behind || paused, text.as_ref())
    });
    let pill = Rect::from_center_size(place.center(), vec2(size.x, 34.0));
    let pressed = widgets::press_fade(ui, &response);
    let (fill, dot) = if behind {
        (Color32::from_white_alpha((46.0 + 60.0 * pressed) as u8), Color32::from_gray(190))
    } else {
        (Color32::from_black_alpha(110), state.palette.red)
    };
    ui.painter().rect_filled(pill, CornerRadius::same(17), fill);
    ui.painter()
        .circle_filled(pos2(pill.left() + 16.0, pill.center().y), 4.5, dot);
    let at = pos2(pill.left() + 27.0, pill.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, Color32::WHITE);
    if response.clicked() && (behind || paused) {
        actions.push(Action::GoLive);
    }
    place
}

#[allow(clippy::too_many_arguments)]
fn buttons(
    ui: &mut Ui,
    rect: Rect,
    strip: Rect,
    state: &mut State,
    status: &Status,
    full: bool,
    covered: &mut Vec<Rect>,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;
    let live = state.watching_live();
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(120));
    // One button centred at `at`; the round ones in the middle lie on a dark disc.
    let mut button =
        |ui: &mut Ui, at: egui::Pos2, icon: Icon, size: f32, hint: &'static str, lit: bool| {
            let edge = (size + 12.0).max(TARGET);
            let place = Rect::from_center_size(at, vec2(edge, edge));
            covered.push(place);
            if lit {
                ui.painter()
                    .circle_filled(at, 20.0, Color32::from_white_alpha(60));
            }
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                widgets::icon_button(ui, icon, size, &tr(locale, hint)).clicked()
            })
            .inner
        };
    let half = TARGET / 2.0;
    let top = rect.top() + half + 4.0;
    let left = rect.left() + half + 8.0;
    if button(
        ui,
        pos2(left, top),
        Icon::ChevronDown,
        26.0,
        "Miniplayer",
        false,
    ) {
        if full {
            actions.push(Action::ExitFullscreen);
        } else {
            minimise(state, actions);
        }
    }
    let mut x = rect.right() - half - 8.0;
    if button(ui, pos2(x, top), Icon::Settings, 22.0, "Settings", false) {
        state.player_menu = if state.player_menu == PlayerMenu::Closed {
            PlayerMenu::Main
        } else {
            PlayerMenu::Closed
        };
    }
    x -= TARGET + 4.0;
    let casting = state.cast.session.is_some();
    if button(ui, pos2(x, top), Icon::Cast, 22.0, "Cast to TV", casting) {
        actions.push(Action::Cast(youtfast_cast::Action::Open));
    }
    if !casting && captions_offered(state, status) {
        x -= TARGET + 4.0;
        let on = status.subtitles.iter().any(|subtitle| subtitle.selected);
        if button(ui, pos2(x, top), Icon::Captions, 22.0, "Captions", on) {
            actions.push(Action::ToggleCaptions);
        }
    }
    x -= TARGET + 4.0;
    let autoplay = state.settings.autoplay;
    let switch = Rect::from_center_size(pos2(x, top), vec2(TARGET, TARGET));
    let label = tr(locale, "Autoplay");
    let switched = autoplay_switch(ui, pos2(x, top), autoplay, &label);
    if switched {
        actions.push(Action::SetAutoplay(!autoplay));
    }
    if !state.playing_local && !casting {
        x -= TARGET + 4.0;
        if button(
            ui,
            pos2(x, top),
            Icon::AudioOnly,
            22.0,
            "Audio only",
            state.audio_only,
        ) {
            actions.push(Action::ToggleAudioOnly);
        }
    }
    if full && let Some(video) = &state.watching {
        let from = left + half + 8.0;
        let font = theme::semibold(16.0);
        let mut job = egui::text::LayoutJob::simple_singleline(
            state.display_title(video).to_owned(),
            font,
            Color32::WHITE,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((x - half - 16.0 - from).max(10.0));
        let title = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(from, top - title.size().y / 2.0),
            title,
            Color32::WHITE,
        );
    }

    // While it opens, the spinner is in the middle.
    if state.player_error.is_none() && !status.idle && !status.buffering {
        let middle = rect.center();
        ui.painter()
            .circle_filled(middle, 38.0, Color32::from_black_alpha(120));
        let (icon, hint) = if status.paused {
            (Icon::Play, "Play")
        } else {
            (Icon::Pause, "Pause")
        };
        if button(ui, middle, icon, 40.0, hint, false) {
            actions.push(Action::TogglePause);
        }
        let away = (rect.width() * 0.17).clamp(84.0, 170.0);
        // Both keep their place, faded while there is nothing to go to.
        let faded = |ui: &Ui, at: egui::Pos2, icon: Icon| {
            icon.image(Color32::from_white_alpha(80), 28.0)
                .paint_at(ui, Rect::from_center_size(at, vec2(28.0, 28.0)));
        };
        let (before, after) = (middle - vec2(away, 0.0), middle + vec2(away, 0.0));
        if state.previous_video().is_none() {
            faded(ui, before, Icon::SkipBack);
        } else if button(ui, before, Icon::SkipBack, 28.0, "Previous video", false) {
            actions.push(Action::PlayPrevious);
        }
        if state.next_video().is_none() && state.playing_more.is_none() {
            faded(ui, after, Icon::SkipForward);
        } else if button(ui, after, Icon::SkipForward, 28.0, "Next video", false) {
            actions.push(Action::PlayNext);
        }
    }

    let row = strip.top() + half;
    let mut right = rect.right() - half - 8.0;
    let (icon, hint) = if full {
        (Icon::ExitFullscreen, "Exit full screen")
    } else {
        (Icon::Fullscreen, "Full screen")
    };
    if button(ui, pos2(right, row), icon, 22.0, hint, false) {
        actions.push(Action::ToggleFullscreen);
    }
    let wide = crate::tablet::layout::wide(ui.ctx().content_rect().size());
    if state.has_chat() && (wide || !full) {
        right -= TARGET + 4.0;
        let on = state.chat_open();
        if button(ui, pos2(right, row), Icon::MessageSquare, 22.0, "Live chat", on) {
            actions.push(Action::ToggleChat);
        }
    }
    if !full && wide {
        right -= TARGET + 4.0;
        if button(
            ui,
            pos2(right, row),
            Icon::Theater,
            22.0,
            "Theater mode",
            state.settings.theater,
        ) {
            actions.push(Action::ToggleTheater);
        }
    }
    if live {
        // What a TV shows of a live stream is not known here, nor can it be steered to its edge.
        if state.cast.session.is_some() || status.idle {
            return;
        }
        let rewinds = live_rewinds(status);
        let behind = status.behind_live().is_some();
        let badge = live_button(ui, pos2(rect.left() + 12.0, row), state, behind, status.paused, actions);
        covered.push(badge);
        if status.paused {
            // It falls behind while nothing else changes.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let (first, last) = timeline(live, status);
        let at = state.seek_preview.unwrap_or(status.position).clamp(first, last.max(first));
        if behind || state.seek_preview.is_some() {
            ui.painter().text(
                pos2(badge.right() + 12.0, row),
                egui::Align2::LEFT_CENTER,
                live_time(last - at),
                theme::medium(14.0),
                Color32::WHITE,
            );
        }
        if !rewinds {
            return;
        }
        let bar = Rect::from_min_max(
            pos2(rect.left() + 18.0, rect.bottom() - SEEK),
            pos2(rect.right() - 18.0, rect.bottom()),
        );
        covered.push(bar);
        seek_bar(ui, bar, state, status, actions);
        return;
    }
    let at = state.seek_preview.unwrap_or(status.position);
    let mut text = format!(
        "{} / {}",
        util::duration(at),
        util::duration(status.duration)
    );
    if let Some(chapter) = chapter_at(state, at) {
        text = format!("{text}  ·  {chapter}");
    }
    let mut job =
        egui::text::LayoutJob::simple_singleline(text, theme::medium(14.0), Color32::WHITE);
    job.wrap =
        egui::text::TextWrapping::truncate_at_width((right - half - rect.left() - 32.0).max(10.0));
    let time = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left() + 18.0, row - time.size().y / 2.0),
        time,
        Color32::WHITE,
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 18.0, rect.bottom() - SEEK),
        pos2(rect.right() - 18.0, rect.bottom()),
    );
    covered.extend([bar, switch]);
    seek_bar(ui, bar, state, status, actions);
}
