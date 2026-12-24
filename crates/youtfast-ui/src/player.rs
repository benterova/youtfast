//! The player as YouTube draws it: the video, and over its bottom edge the
//! controls — the seek bar with the chapters and SponsorBlock's segments,
//! then play, next, volume and the time (or the live badge) at the left,
//! captions, the settings menu, theater and full screen at the right. They
//! show while the pointer moves over the video and stay while it is
//! paused. Notes ("+10 s"), the skip button and the countdown to the next
//! video go over the picture too; [`mini`] is the corner player other
//! pages show.

mod controls;
mod menu;
mod mini;
mod overlays;
mod pip;
mod surface;
mod tablet;

pub(crate) use menu::menu_keys;
pub use mini::mini;
pub(crate) use mini::{active_rect as mini_rect, set_active_rect as set_mini_rect};
pub(crate) use overlays::overlay_keys;
pub use pip::pip;
pub(crate) use surface::{on_video_style, picture_held};
pub(crate) use tablet::{aspect, player_tablet, settle};

use std::time::{Duration, Instant};

use egui::{Align, CornerRadius, CursorIcon, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use youtfast_app::Action;
use youtfast_app::{PlayerMenu, State};
use youtfast_appearance::icons::Icon;
use youtfast_i18n::{Locale, gettext as tr};
use youtfast_mpv::{Status, VideoSurface};

/// How long the controls stay after the pointer stops moving.
const CONTROLS_FOR: Duration = Duration::from_millis(2500);
/// The controls' strip: the seek bar over a row of buttons.
pub(super) const STRIP: f32 = 64.0;
const CONTROL_PADDING: f32 = 12.0;
const HOLD_AFTER: f64 = 0.4;

#[derive(Clone)]
struct SpeedHold {
    keyboard: bool,
    video: String,
    started: f64,
    original: f64,
    active: bool,
}

#[derive(Clone)]
struct PendingClick {
    video: String,
    deadline: f64,
}

fn hold_id() -> egui::Id {
    egui::Id::new("player-speed-hold")
}

fn click_id() -> egui::Id {
    egui::Id::new("player-pending-click")
}

pub(super) fn focused_control(ctx: &egui::Context, id: egui::Id) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    focused.is_some_and(|focused| {
        ctx.data(|data| data.get_temp::<Vec<egui::Id>>(id))
            .is_some_and(|controls| controls.contains(&focused))
    })
}

pub(super) fn keyboard_video_focus(response: &egui::Response) -> bool {
    let ctx = &response.ctx;
    let id = egui::Id::new("player-keyboard-navigation");
    let (tab, pointer) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Tab),
            input.pointer.any_pressed(),
        )
    });
    if tab || pointer {
        ctx.data_mut(|data| data.insert_temp(id, tab && !pointer));
    }
    // Tab can move focus away while the video response is registered. Keep
    // the controls alive for that pass so egui can give focus to the next one.
    (response.has_focus() || response.lost_focus())
        && ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false))
}

pub(super) fn remember_control_focus(response: &egui::Response) {
    response.ctx.data_mut(|data| {
        let controls =
            data.get_temp_mut_or_default::<Vec<egui::Id>>(egui::Id::new("player-control-focus"));
        if !controls.contains(&response.id) {
            controls.push(response.id);
        }
    });
}

fn controls_have_focus(ctx: &egui::Context) -> bool {
    focused_control(ctx, egui::Id::new("player-control-focus"))
}

pub(super) fn control_button(ui: &mut Ui, icon: Icon, size: f32, hint: &str) -> egui::Response {
    let response = crate::widgets::icon_button(ui, icon, size, hint);
    remember_control_focus(&response);
    response
}

/// A tap pauses on release. Keep immediate activation for paused or unseekable video.
pub(crate) fn space_pressed(
    ctx: &egui::Context,
    state: &State,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    if let (Some(video), Some(status)) = (&state.watching, status)
        && state.view == youtfast_core::model::View::Watch
        && !status.paused
        && !status.idle
        && status.duration > 0.0
        && state.player_error.is_none()
        && !state.pip_open
        && state.autoplay.is_none()
        && !youtfast_app::player::at_live_edge(state.watching_live(), status)
    {
        let started = ctx.input(|i| i.time);
        ctx.data_mut(|data| {
            if data.get_temp::<SpeedHold>(hold_id()).is_none() {
                data.insert_temp(
                    hold_id(),
                    SpeedHold {
                        keyboard: true,
                        video: video.id.clone(),
                        started,
                        original: status.speed,
                        active: false,
                    },
                );
            }
        });
        ctx.request_repaint_after(Duration::from_secs_f64(HOLD_AFTER));
    } else {
        actions.push(Action::TogglePause);
    }
}

fn keyboard_available(ctx: &egui::Context, state: &State) -> bool {
    !ctx.text_edit_focused()
        && !state.keys_open
        && !state.cast.open
        && !state.palette_open
        && !state.notifications_popup_open
        && !state.pip_open
        && state.player_menu == PlayerMenu::Closed
        && !egui::Popup::is_any_open(ctx)
}

/// Called after drawing the interface, including frames where the full
/// player is no longer drawn. A release, lost window focus or navigation
/// always restores the speed that was active before the long press.
pub fn release_speed_hold(ctx: &egui::Context, state: &State, actions: &mut Vec<Action>) {
    let (focused, mouse, space, released) = ctx.input(|i| {
        (
            i.focused,
            i.pointer.primary_down(),
            i.key_down(egui::Key::Space),
            i.key_released(egui::Key::Space),
        )
    });
    let watching = state.watching.as_ref().map(|video| video.id.as_str());
    if ctx
        .data(|data| data.get_temp::<PendingClick>(click_id()))
        .is_some_and(|click| {
            watching != Some(click.video.as_str())
                || state.view != youtfast_core::model::View::Watch
        })
    {
        ctx.data_mut(|data| data.remove::<PendingClick>(click_id()));
    }
    let stop = ctx
        .data(|data| data.get_temp::<SpeedHold>(hold_id()))
        .filter(|hold| {
            !focused
                || !(if hold.keyboard {
                    space && keyboard_available(ctx, state)
                } else {
                    mouse
                })
                || watching != Some(hold.video.as_str())
                || state.view != youtfast_core::model::View::Watch
        });
    if let Some(hold) = stop {
        ctx.data_mut(|data| data.remove::<SpeedHold>(hold_id()));
        if hold.active {
            actions.push(Action::SetTemporarySpeed(hold.original));
        } else if hold.keyboard
            && focused
            && released
            && keyboard_available(ctx, state)
            && watching == Some(hold.video.as_str())
            && state.view == youtfast_core::model::View::Watch
        {
            actions.push(Action::TogglePause);
        }
    }
}

fn speed_hold(
    ui: &Ui,
    response: &egui::Response,
    state: &State,
    status: &Status,
    actions: &mut Vec<Action>,
) -> bool {
    let locale: Locale = state.settings.language;
    let id = hold_id();
    let now = ui.input(|input| input.time);
    let hold = ui.ctx().data(|data| data.get_temp::<SpeedHold>(id));
    let held = if hold.as_ref().is_some_and(|h| h.keyboard) {
        keyboard_available(ui.ctx(), state)
            && ui.input(|i| i.focused && i.key_down(egui::Key::Space))
    } else {
        ui.input(|input| input.pointer.primary_down())
    };
    let mut consumed = hold.as_ref().is_some_and(|hold| hold.active);
    if let Some(mut hold) = hold {
        if held && !hold.active && now - hold.started >= HOLD_AFTER {
            hold.active = true;
            actions.push(Action::SetTemporarySpeed(2.0));
            consumed = true;
            ui.ctx().data_mut(|data| data.insert_temp(id, hold));
        }
        if held {
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }
    } else if response.is_pointer_button_down_on()
        && held
        && !status.idle
        && !status.paused
        && state.player_error.is_none()
        && !youtfast_app::player::at_live_edge(state.watching_live(), status)
        && let Some(video) = &state.watching
    {
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                id,
                SpeedHold {
                    keyboard: false,
                    video: video.id.clone(),
                    started: now,
                    original: status.speed,
                    active: false,
                },
            );
        });
        ui.ctx().request_repaint_after(Duration::from_millis(30));
    }
    if consumed && held {
        overlays::bubble(
            ui,
            pos2(response.rect.center().x, response.rect.top() + 58.0),
            &tr(locale, "Speed 2×"),
        );
    }
    consumed
}

/// Where the player is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// On the watch page, theater mode included.
    Page,
    Fullscreen,
    Short,
}

/// The video in `rect`, with everything that goes over it.
pub fn player(
    ui: &mut Ui,
    rect: Rect,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    mode: Mode,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    if state.pip_open {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, egui::Color32::BLACK);
        let mut box_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
        );
        box_ui.vertical_centered(|ui| {
            let space = (rect.height() / 2.0 - 36.0).max(12.0);
            ui.add_space(space);
            ui.label(
                egui::RichText::new(tr(locale, "Playing in picture-in-picture"))
                    .font(youtfast_appearance::theme::medium(15.0))
                    .color(egui::Color32::WHITE),
            );
            ui.add_space(12.0);
            let palette = crate::widgets::on_card(&state.palette);
            if crate::widgets::button(
                ui,
                &palette,
                tr(locale, "Return video to main window").as_ref(),
                crate::widgets::ButtonStyle::Primary,
            )
            .clicked()
            {
                actions.push(Action::ReturnFromPip);
            }
        });
        return;
    }
    let response = ui.interact(rect, ui.id().with("video"), Sense::click_and_drag());
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("video-keyboard-focus"), response.id));
    surface::picture(ui, rect, state, status, surface);
    let Some(status) = status else {
        return;
    };
    let held_speed = speed_hold(ui, &response, state, status, actions);
    surface::video_context_menu(&response, state, status, actions);
    let now = Instant::now();
    let hovered = ui.rect_contains_pointer(rect);
    let moved =
        ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO || input.pointer.any_pressed());
    if hovered && moved {
        state.controls_until = Some(now + CONTROLS_FOR);
    }
    let recent = state.controls_until.filter(|until| *until > now);
    let previous_menu = state.player_menu;
    let menu_open = previous_menu != PlayerMenu::Closed;
    if mode == Mode::Fullscreen
        && hovered
        && !menu_open
        && !state.palette_open
        && !state.keys_open
        && !state.cast.open
        && !egui::Popup::is_any_open(ui.ctx())
    {
        controls::wheel_volume(ui, status, actions);
    }
    let keyboard_focus = keyboard_video_focus(&response);
    let shown = menu_open
        || keyboard_focus
        || controls_have_focus(ui.ctx())
        || state.seek_preview.is_some()
        || status.paused
        || state.autoplay.is_some()
        || (hovered && recent.is_some());
    if let (Some(until), false) = (recent, status.paused) {
        ui.ctx().request_repaint_after(until - now);
    }
    if hovered && !shown {
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
    let click = ui
        .ctx()
        .data(|data| data.get_temp::<PendingClick>(click_id()));
    let time = ui.input(|input| input.time);
    if state.player_error.is_some() {
        ui.ctx()
            .data_mut(|data| data.remove::<PendingClick>(click_id()));
    } else if response.double_clicked() && !held_speed {
        ui.ctx()
            .data_mut(|data| data.remove::<PendingClick>(click_id()));
        actions.push(Action::ToggleFullscreen);
    } else if response.clicked() && !held_speed {
        if menu_open {
            state.player_menu = PlayerMenu::Closed;
        } else if response.clicked_by(egui::PointerButton::Primary) {
            if click
                .is_some_and(|click| state.watching.as_ref().is_some_and(|v| v.id == click.video))
            {
                actions.push(Action::TogglePause);
            }
            if let Some(video) = &state.watching {
                let delay = ui
                    .ctx()
                    .memory(|memory| memory.options.input_options.max_double_click_delay);
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        click_id(),
                        PendingClick {
                            video: video.id.clone(),
                            deadline: time + delay,
                        },
                    )
                });
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(delay));
            }
        } else {
            actions.push(Action::TogglePause);
        }
    } else if let Some(click) = click {
        if state
            .watching
            .as_ref()
            .is_none_or(|video| video.id != click.video)
        {
            ui.ctx()
                .data_mut(|data| data.remove::<PendingClick>(click_id()));
        } else if time >= click.deadline {
            ui.ctx()
                .data_mut(|data| data.remove::<PendingClick>(click_id()));
            actions.push(Action::TogglePause);
        } else {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(click.deadline - time));
        }
    }

    let retry_button = Rect::from_center_size(rect.center() + vec2(0.0, 52.0), vec2(180.0, 36.0));
    // A child, not a scope: the overlay must not advance the page's layout
    // cursor, or the metadata is drawn inside the player. It exists whether or
    // not there is an error so the page's later auto ids stay the same.
    let mut retry = ui.new_child(UiBuilder::new().max_rect(retry_button));
    if state.player_error.is_some()
        && retry
            .add_enabled(
                crate::youtube_pause::retry_enabled(
                    state.youtube_requests,
                    std::time::Instant::now(),
                ),
                egui::Button::new(tr(locale, "Retry")).min_size(retry_button.size()),
            )
            .clicked()
    {
        actions.push(Action::RetryPlayback);
    }

    overlays::osd(ui, rect, state);
    if state.autoplay.is_some() {
        overlays::countdown(ui, rect, state, actions);
        return;
    }
    if !shown {
        overlays::skip_button(ui, rect, rect, state, status, false, actions);
        return;
    }
    let live = state.watching_live();
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::new("player-control-focus"),
            Vec::<egui::Id>::new(),
        )
    });
    let spec = crate::widgets::style_spec(ui);
    let preferred_inset = if spec.floating_dock && mode != Mode::Short {
        spec.dock_inset
    } else {
        0.0
    };
    let full_width = (rect.width() - 2.0 * CONTROL_PADDING).max(0.0);
    let dock_width = full_width - 2.0 * preferred_inset;
    let buttons = controls::ButtonLayout::new(state, status, mode, live);
    let layout = buttons.preferred(dock_width, mode);
    let (dock_inset, layout) = if layout.fits(dock_width) {
        (preferred_inset, layout)
    } else {
        // Reclaim the dock inset before dropping any transport buttons.
        (0.0, buttons.preferred(full_width, mode).compact(full_width))
    };
    let strip = Rect::from_min_max(
        pos2(rect.left() + dock_inset, rect.bottom() - STRIP - dock_inset),
        pos2(rect.right() - dock_inset, rect.bottom() - dock_inset),
    );
    overlays::skip_button(ui, rect, strip, state, status, true, actions);
    if dock_inset > 0.0 {
        let dock_radius = CornerRadius::same(spec.dock_radius);
        let dock_alpha = if spec.floating_chrome { 172 } else { 205 };
        ui.painter().rect_filled(
            strip,
            dock_radius,
            egui::Color32::from_black_alpha(dock_alpha),
        );
        ui.painter().rect_stroke(
            strip,
            dock_radius,
            egui::Stroke::new(
                1.0,
                egui::Color32::from_white_alpha(if spec.floating_chrome { 42 } else { 28 }),
            ),
            egui::StrokeKind::Inside,
        );
    } else {
        surface::shade(ui, rect);
    }
    let inner = strip.shrink2(vec2(
        CONTROL_PADDING.min(strip.width() / 2.0),
        if dock_inset > 0.0 { 4.0 } else { 0.0 },
    ));
    let bar = Rect::from_min_max(inner.min, pos2(inner.right(), inner.top() + 16.0));
    if live {
        // A live stream has no timeline to seek in: the bar is full.
        let track = Rect::from_center_size(bar.center(), vec2(bar.width(), 3.0));
        ui.painter()
            .rect_filled(track, CornerRadius::same(1), state.palette.accent);
    } else {
        controls::seek_bar(ui, bar, state, status, actions);
    }
    let row = Rect::from_min_max(pos2(inner.left(), bar.bottom()), inner.max);
    let mut row_controls = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(Layout::left_to_right(Align::Center)),
    );
    surface::on_video_style(&mut row_controls);
    controls::buttons(
        &mut row_controls,
        layout,
        state,
        status,
        mode,
        live,
        actions,
    );
    if state.player_menu != PlayerMenu::Closed
        && menu::menu(ui, rect, state, status, live, actions)
        && state.player_menu == previous_menu
    {
        state.player_menu = PlayerMenu::Closed;
    }
}

#[cfg(test)]
mod tests;
