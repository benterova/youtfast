//! The interface for a finger: a search field on top, the pages in a bar at the bottom or a rail at the left, the video
//! that goes on in a small player in a corner, and the watch page laid out for the hand ([`crate::watch`]'s `tablet` part, with the
//! player's `tablet` part over the picture). The pages themselves are the desktop's, with larger targets where
//! [`on`] says so.

pub(crate) mod gesture;
pub(crate) mod layout;

use egui::{
    Align, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Pos2, Rect, Response, Sense,
    Ui, Vec2, pos2, vec2,
};
use youtfast_app::{Action, State, touch};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_core::model::View;
use youtfast_i18n::gettext as tr;
use youtfast_mpv::{Status, VideoSurface};

use crate::{command_line_id, player, sidebar, topbar, watch, widgets};

/// The smallest side of anything to tap.
pub(crate) const TARGET: f32 = 48.0;
const TOP_BAR: f32 = 60.0;
const BOTTOM_BAR: f32 = 64.0;
const RAIL: f32 = 88.0;
/// The small player: its part of the page, its narrowest and widest, and its distance from the edges.
const MINI_SHARE: f32 = 0.36;
const MINI_WIDTH: (f32, f32) = (240.0, 380.0);
const MINI_GAP: f32 = 14.0;
/// How many seconds a thrown small player flies on, and how far at most: enough to leave the screen from a corner
/// beside the edge, too little for a fast way to another corner to end outside.
const THROW: f32 = 0.12;
const THROW_MOST: f32 = 150.0;

fn flag() -> Id {
    Id::new("tablet-interface")
}

/// Whether the tablet interface is drawn.
pub(crate) fn on(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(flag())).unwrap_or(false)
}

/// `desktop`, or what a finger needs.
pub(crate) fn target(ctx: &Context, desktop: f32) -> f32 {
    if on(ctx) {
        desktop.max(TARGET)
    } else {
        desktop
    }
}

/// Roomier menus and lists, and scroll bars that only show where the page is. The theme writes the style anew when it
/// changes, so this looks each time.
fn style(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(flag(), true));
    if ctx.global_style().spacing.interact_size.y == TARGET {
        return;
    }
    ctx.all_styles_mut(|style| {
        style.spacing.interact_size.y = TARGET;
        style.spacing.button_padding = vec2(16.0, 10.0);
        style.spacing.icon_width = 24.0;
        style.spacing.icon_width_inner = 14.0;
        style.spacing.slider_width = 180.0;
        style.spacing.combo_height = 420.0;
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.bar_width = 4.0;
        style.spacing.scroll.floating_allocated_width = 0.0;
        // A finger that drags over a text scrolls; it does not mark.
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 1.0e6;
    });
}

pub(crate) fn show(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    let ctx = ui.ctx().clone();
    touch::note(&ctx);
    style(&ctx);
    if state.view == View::Watch && state.watching.is_some() {
        state.tablet.more = false;
        if state.fullscreen {
            watch::fullscreen_tablet(ui, state, status, surface, actions);
        } else {
            watch::show_tablet(ui, state, status, surface, actions);
        }
    } else {
        pages(ui, state, status, surface, actions);
    }
    player::settle(&ctx, state, actions);
}

fn pages(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    let wide = layout::wide(ui.ctx().content_rect().size());
    top_bar(ui, state, wide, actions);
    let nav = if wide {
        rail(ui, state, actions)
    } else {
        bottom_bar(ui, state, actions)
    };
    let mini = mini(ui, state, status, surface, actions, wide, nav);
    // Notices stay clear of the bars, and of the small player in their corner.
    let covered = match (mini, wide) {
        (Some(mini), true) => Some(mini),
        (Some(mini), false) => Some(mini.union(nav)),
        (None, true) => None,
        (None, false) => Some(nav),
    };
    if let Some(rect) = covered {
        player::set_mini_rect(ui.ctx(), rect);
    }
    crate::youtube_pause::show(ui, state);
    if state.tablet.more && !wide {
        more(ui, state, actions);
        return;
    }
    ui.push_id(state.navigation_key(), |ui| {
        crate::page(ui, state, status, surface, actions)
    });
}

/// Back, the search field and refresh.
fn top_bar(ui: &mut Ui, state: &mut State, wide: bool, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = state.palette;
    egui::Panel::top("tablet-top")
        .exact_size(TOP_BAR)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(8, 0)),
        )
        .show(ui, |ui| {
            let bar = ui.max_rect();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_enabled_ui(state.can_go_back, |ui| {
                    if widgets::icon_button(ui, Icon::Back, 22.0, &tr(locale, "Back")).clicked() {
                        state.tablet.more = false;
                        actions.push(Action::Back);
                    }
                });
                let room = bar.right() - ui.next_widget_position().x - TARGET - 16.0;
                let width = if wide { room.min(720.0) } else { room };
                let gap = ((room - width) / 2.0).max(0.0);
                ui.add_space(gap);
                let at = Rect::from_center_size(
                    pos2(ui.next_widget_position().x + width / 2.0, bar.center().y),
                    vec2(width, TARGET),
                );
                let submit = tr(locale, "Search");
                let hint = tr(locale, "Search or paste a link");
                let search =
                    widgets::SearchField::new(command_line_id(), width).submit_icon(&submit);
                let (field, submitted) = widgets::search_field_with_submit(
                    ui,
                    &palette,
                    &mut state.query,
                    &hint,
                    locale,
                    search,
                );
                if field.changed() {
                    state.suggestions.clear();
                    state.suggestion_cursor = None;
                }
                let entered =
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if entered || submitted {
                    state.tablet.more = false;
                    // The keyboard goes away with the focus.
                    field.surrender_focus();
                    actions.push(Action::Search(state.query.clone()));
                }
                topbar::suggestions(ui, state, &field, at, actions);
                ui.add_space(gap);
                if widgets::icon_button(ui, Icon::Refresh, 20.0, &tr(locale, "Refresh")).clicked() {
                    actions.push(Action::Refresh);
                }
            });
        });
}

/// One page of the bar or the rail: the icon over its name.
fn nav_button(
    ui: &mut Ui,
    state: &State,
    rect: Rect,
    icon: Icon,
    label: &str,
    on: bool,
    dot: bool,
) -> Response {
    let palette = &state.palette;
    let response = ui.interact(rect, ui.id().with(label), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), on, label)
    });
    let color = if on { palette.text } else { palette.secondary };
    let middle = pos2(rect.center().x, rect.center().y - 9.0);
    if on || response.is_pointer_button_down_on() {
        let fill = if on {
            palette.surface_active
        } else {
            palette.surface_hover
        };
        ui.painter().rect_filled(
            Rect::from_center_size(middle, vec2(56.0, 30.0)),
            CornerRadius::same(15),
            fill,
        );
    }
    let picture = Rect::from_center_size(middle, vec2(22.0, 22.0));
    icon.image(color, 22.0).paint_at(ui, picture);
    if dot {
        ui.painter()
            .circle_filled(picture.right_top(), 4.0, palette.accent);
    }
    let font = if on {
        theme::semibold(12.0)
    } else {
        theme::medium(12.0)
    };
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 4.0);
    let text = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.center().x - text.size().x / 2.0, middle.y + 17.0),
        text,
        color,
    );
    response
}

/// Whether `view` is where `button` leads, or a page opened from there.
fn belongs(view: View, button: View) -> bool {
    view == button
        || (button == View::Playlists && view == View::Playlist)
        || (button == View::Subscriptions && view == View::Channel)
        || (button == View::Home && view == View::Results)
}

/// The pages always in reach of the thumb.
const FIRST: [View; 4] = [
    View::Home,
    View::Subscriptions,
    View::WatchLater,
    View::History,
];

fn bottom_bar(ui: &mut Ui, state: &mut State, actions: &mut Vec<Action>) -> Rect {
    let locale = state.settings.language;
    egui::Panel::bottom("tablet-nav")
        .exact_size(BOTTOM_BAR)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(state.palette.panel))
        .show(ui, |ui| {
            let bar = ui.max_rect();
            let items = sidebar::sidebar_items(state);
            let first = FIRST.map(|view| items.iter().find(|item| item.1 == view));
            let shown: Vec<_> = first.into_iter().flatten().collect();
            let width = bar.width() / (shown.len() + 1) as f32;
            let place = |index: usize| {
                Rect::from_min_size(
                    bar.min + vec2(index as f32 * width, 0.0),
                    vec2(width, bar.height()),
                )
            };
            let mut more = state.tablet.more;
            let mut found = false;
            for (index, (icon, view, label, count)) in shown.iter().enumerate() {
                let here = belongs(state.view, *view);
                found |= here;
                let dot = count.is_some_and(|count| count > 0);
                if nav_button(ui, state, place(index), *icon, label, here && !more, dot).clicked() {
                    more = false;
                    actions.push(Action::Navigate(*view));
                }
            }
            let last = place(shown.len());
            let dot = items
                .iter()
                .any(|item| !FIRST.contains(&item.1) && item.3.is_some_and(|count| count > 0));
            if nav_button(
                ui,
                state,
                last,
                Icon::More,
                &tr(locale, "More"),
                more || !found,
                dot,
            )
            .clicked()
            {
                more = !more;
            }
            drop(items);
            state.tablet.more = more;
        })
        .response
        .rect
}

fn rail(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
    egui::Panel::left("tablet-rail")
        .exact_size(RAIL)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(state.palette.panel))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (icon, view, label, count) in sidebar::sidebar_items(state) {
                        let (rect, _) = ui.allocate_exact_size(vec2(RAIL, 62.0), Sense::hover());
                        let here = belongs(state.view, view);
                        let dot = count.is_some_and(|count| count > 0);
                        if nav_button(ui, state, rect, icon, &label, here, dot).clicked() {
                            actions.push(Action::Navigate(view));
                        }
                    }
                });
        })
        .response
        .rect
}

/// The pages the bar has no room for.
fn more(ui: &mut Ui, state: &mut State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let mut chosen = false;
    crate::results::panel(ui, |ui| {
        crate::results::title(ui, state, &tr(locale, "More"), None);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (icon, view, label, count) in sidebar::sidebar_items(state) {
                    if FIRST.contains(&view) {
                        continue;
                    }
                    let here = belongs(state.view, view);
                    if widgets::nav_item(ui, &state.palette, icon, &label, count, here, false)
                        .clicked()
                    {
                        chosen = true;
                        actions.push(Action::Navigate(view));
                    }
                }
            });
    });
    if chosen {
        state.tablet.more = false;
    }
}

/// How far a throw at `speed` carries.
fn carried(speed: Vec2) -> Vec2 {
    let way = speed * THROW;
    way * (THROW_MOST / way.length().max(THROW_MOST))
}

/// Where the small player is: its corner, and how far a finger has it away from there.
#[derive(Clone, Copy)]
struct Floating {
    right: bool,
    bottom: bool,
    off: Vec2,
}

impl Default for Floating {
    fn default() -> Self {
        Self {
            right: true,
            bottom: true,
            off: Vec2::ZERO,
        }
    }
}

impl Floating {
    fn home(&self, room: Rect, size: Vec2) -> Pos2 {
        pos2(
            if self.right {
                room.right() - size.x
            } else {
                room.left()
            },
            if self.bottom {
                room.bottom() - size.y
            } else {
                room.top()
            },
        )
    }

    /// The finger let go with the middle of the player at `middle`, where a throw carries it. Off the screen ends the
    /// video (`false`); otherwise the nearest corner takes the player, which glides there from where it is.
    fn land(&mut self, middle: Pos2, screen: Rect, room: Rect, size: Vec2) -> bool {
        if middle.x < screen.left() || middle.x > screen.right() || middle.y > screen.bottom() {
            return false;
        }
        let now = self.home(room, size) + self.off;
        self.right = middle.x > room.center().x;
        self.bottom = middle.y > room.center().y;
        self.off = now - self.home(room, size);
        true
    }
}

/// The open video while another page shows: a small player over a corner of the page, with pause and close. A tap goes
/// back to the video, a finger takes it to another corner or off the screen. Returns where it is if that is the corner
/// of the notices.
fn mini(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
    wide: bool,
    nav: Rect,
) -> Option<Rect> {
    let status = status.filter(|_| state.watching.is_some())?;
    let key = Id::new("tablet-mini");
    let ctx = ui.ctx().clone();
    if state.mini_closed
        || state.pip_open
        || (status.idle && state.player_error.is_none() && !status.buffering)
    {
        // The next one starts in its usual corner.
        ctx.data_mut(|data| data.remove::<Floating>(key));
        return None;
    }
    let locale = state.settings.language;
    let screen = ctx.content_rect();
    let room = Rect::from_min_max(
        pos2(
            if wide { nav.right() } else { screen.left() },
            screen.top() + TOP_BAR,
        ),
        pos2(
            screen.right(),
            if wide { screen.bottom() } else { nav.top() },
        ),
    )
    .shrink(MINI_GAP);
    let width = (room.width() * MINI_SHARE)
        .clamp(MINI_WIDTH.0, MINI_WIDTH.1)
        .round();
    let size = vec2(width, (width * 9.0 / 16.0).round());
    let mut floating = ctx
        .data(|data| data.get_temp::<Floating>(key))
        .unwrap_or_default();
    let place = Rect::from_min_size(floating.home(room, size) + floating.off, size);
    let mut away = false;
    egui::Area::new(key)
        .order(egui::Order::Middle)
        .fixed_pos(place.min)
        .constrain(false)
        .sense(Sense::hover())
        .show(&ctx, |ui| {
            let (rect, back) = ui.allocate_exact_size(size, Sense::click_and_drag());
            back.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    tr(locale, "Back to the video"),
                )
            });
            let radius = CornerRadius::same(14);
            let shadow = egui::Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha(140),
            };
            ui.painter().add(shadow.as_shape(rect, radius));
            ui.painter().rect_filled(rect, radius, Color32::BLACK);
            player::picture_rounded(ui, rect, radius, state, Some(status), surface);
            if status.duration > 0.0 && !state.watching_live() {
                let part = (status.position / status.duration).clamp(0.0, 1.0) as f32;
                let line = Rect::from_min_max(
                    pos2(rect.left() + 14.0, rect.bottom() - 6.0),
                    pos2(rect.right() - 14.0, rect.bottom() - 3.0),
                );
                ui.painter()
                    .rect_filled(line, 1.5, Color32::from_white_alpha(70));
                let played = Rect::from_min_size(line.min, vec2(line.width() * part, 3.0));
                ui.painter().rect_filled(played, 1.5, state.palette.accent);
            }
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(1.0, Color32::from_white_alpha(34)),
                egui::StrokeKind::Inside,
            );
            let half = TARGET / 2.0;
            let (icon, hint) = if status.paused {
                (Icon::Play, "Play")
            } else {
                (Icon::Pause, "Pause")
            };
            let mut over = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            player::on_video_style(&mut over);
            for (middle, icon, hint, action) in [
                (
                    rect.left_bottom() + vec2(half, -half - 4.0),
                    icon,
                    hint,
                    Action::TogglePause,
                ),
                (
                    rect.right_top() + vec2(-half, half),
                    Icon::Close,
                    "Close and pause",
                    Action::CloseMiniPlayer,
                ),
            ] {
                over.painter()
                    .circle_filled(middle, 17.0, Color32::from_black_alpha(150));
                let spot = Rect::from_center_size(middle, vec2(TARGET, TARGET));
                let pressed = over
                    .scope_builder(egui::UiBuilder::new().max_rect(spot), |ui| {
                        widgets::icon_button(ui, icon, 20.0, &tr(locale, hint)).clicked()
                    })
                    .inner;
                if pressed {
                    actions.push(action);
                }
            }
            if back.dragged() {
                floating.off += back.drag_delta();
                ui.ctx().request_repaint();
            } else if back.drag_stopped() && !touch::cancelled(ui.ctx()) {
                let speed = ui.ctx().input(|input| input.pointer.velocity());
                away = !floating.land(rect.center() + carried(speed), screen, room, size);
            } else if floating.off != Vec2::ZERO {
                // The way to the corner: fast at first, then slower.
                let passed = ui.ctx().input(|input| input.stable_dt).min(0.05);
                floating.off *= (-16.0 * passed).exp();
                if floating.off.length() < 0.5 {
                    floating.off = Vec2::ZERO;
                }
                ui.ctx().request_repaint();
            }
            if back.clicked() {
                actions.push(Action::ReturnToWatch);
            }
        });
    if away {
        actions.push(Action::CloseMiniPlayer);
        floating = Floating::default();
    }
    ctx.data_mut(|data| data.insert_temp(key, floating));
    (floating.right && floating.bottom).then_some(place)
}

#[cfg(test)]
mod tests;
