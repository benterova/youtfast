//! The interface for a finger: a search field on top, the pages in a bar at the bottom or a rail at the left, the video
//! that goes on in a small player in a corner, and the watch page laid out for the hand ([`crate::watch`]'s `tablet` part, with the
//! player's `tablet` part over the picture). The pages themselves are the desktop's, with larger targets where
//! [`on`] says so.

pub(crate) mod gesture;
pub(crate) mod journey;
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

use crate::motion::{self, Change, Mark};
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
const MINI_RADIUS: f32 = 14.0;
/// How many seconds a thrown small player flies on, and how far at most: enough to leave the screen from a corner
/// beside the edge, too little for a fast way to another corner to end outside.
const THROW: f32 = 0.12;
const THROW_MOST: f32 = 150.0;
/// A finger that moves no further taps.
const TAP: f32 = 12.0;

fn flag() -> Id {
    Id::new("tablet-interface")
}

/// Whether the tablet interface is drawn.
pub(crate) fn on(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(flag())).unwrap_or(false)
}

/// Draw what a test shows as the tablet does.
#[cfg(test)]
pub(crate) fn switch_on(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(flag(), true));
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
    let window = ctx.content_rect();
    let watch = state.view == View::Watch && state.watching.is_some();
    let video = state.watching.as_ref().filter(|_| watch);
    let way = journey::start(
        &ctx,
        &journey::Scene {
            window,
            whole: layout::whole(window, state.chat_open()).0,
            watch: video.map(|video| video.id.as_str()),
            full: watch && state.fullscreen,
            video: watch::place(window, state).video,
            mini: (watch || mini_open(state, status)).then(|| mini_place(&ctx)),
        },
    );
    if watch {
        state.tablet.more = false;
        PageMotion::forget(&ctx);
        watch_page(ui, state, status, surface, &way, actions);
    } else {
        // egui does not paint an area in its first frame, in which it measures it.
        let measured = ctx.memory(|memory| memory.area_rect(mini_key())).is_some();
        let mark = Mark::new(ui);
        pages(ui, state, status, surface, Some(&way), actions);
        remember(&ctx, actions, || mark.copy(&ctx));
        if way.apart {
            leaving(ui, state, status, surface, &way, measured);
        }
    }
    player::settle(&ctx, state, actions);
}

/// Something was tapped: the next frame may show another page, which comes from this one.
fn remember(ctx: &Context, actions: &[Action], shapes: impl FnOnce() -> motion::Shapes) {
    if !actions.is_empty() {
        let shapes = shapes();
        journey::update(ctx, |journey| journey.left = Some(shapes));
    }
}

/// The watch page, and what is behind it while the video is on its way.
fn watch_page(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
    actions: &mut Vec<Action>,
) {
    let ctx = ui.ctx().clone();
    let window = ctx.content_rect();
    let painter = ui.painter().clone();
    let away = way.apart && way.between_pages();
    if away {
        behind(ui, state, status, surface, way);
    }
    // How solid the ground is shows only once the finger was followed.
    let ground = painter.add(egui::Shape::Noop);
    if state.fullscreen
        && way.apart
        && let Some(about) = &way.about
    {
        motion::paint(&painter, about, &Change::default());
    }
    let dark = state.fullscreen.then(|| painter.add(egui::Shape::Noop));
    let mark = Mark::new(ui);
    if state.fullscreen {
        watch::fullscreen_tablet(ui, state, status, surface, actions);
    } else {
        watch::show_tablet(ui, state, status, surface, actions);
    }
    let mut now = journey::get(&ctx);
    // A video in place of another one: what was about that one stays until this one lies there.
    remember(&ctx, actions, || mark.copy_without(&ctx, now.player));
    let look = now.look();
    let down = vec2(0.0, look.down);
    let fill = |color: Color32, alpha: f32, down: Vec2| {
        let rect = window.translate(down);
        egui::Shape::rect_filled(rect, CornerRadius::ZERO, color.gamma_multiply(alpha))
    };
    let below = if now.below() { down } else { Vec2::ZERO };
    painter.set(ground, fill(state.palette.window, look.ground, below));
    if away {
        let change = Change::fade(look.about).moved(down);
        mark.change(&ctx, &change);
    }
    match dark {
        Some(dark) if way.apart && way.about.is_some() => {
            painter.set(dark, fill(Color32::BLACK, look.dark, Vec2::ZERO));
        }
        Some(dark) => {
            painter.set(dark, fill(Color32::BLACK, 1.0, Vec2::ZERO));
        }
        None if look.dark > 0.0 => {
            painter.add(fill(Color32::BLACK, look.dark, Vec2::ZERO));
        }
        None => {}
    }
    if way.apart {
        on_its_way(ui, state, status, surface, &now);
        if let Some(over) = now.over.take() {
            let by = now.shown(player::aspect(status)).0.center() - now.layout_or_window().center();
            motion::paint(&painter, &over, &Change::fade(look.over).moved(by));
        }
    }
}

/// The page the video goes back to. It is painted from the shapes it had when it was left; for a finger that pulls the
/// video down it is laid out behind it, not for every frame.
fn behind(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
) {
    /// After this time, in seconds, its pictures may have come.
    const FRESH: f64 = 0.4;
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let mut page = way.page.clone();
    let old = page.as_ref().is_none_or(|(_, at)| now - at > FRESH);
    if way.pulled()
        && old
        && let Some(under) = state.tablet.under
    {
        let view = std::mem::replace(&mut state.view, under);
        let room = egui::UiBuilder::new()
            .layer_id(ui.layer_id())
            .max_rect(ui.max_rect());
        // The same name as the root has, so that its lists are where they were scrolled to.
        let mut root = Ui::new(ctx.clone(), ui.id(), room);
        let mark = Mark::new(&root);
        pages(&mut root, state, status, surface, None, &mut Vec::new());
        let shapes = mark.copy(&ctx);
        mark.change(&ctx, &Change::fade(0.0));
        state.view = view;
        page = Some((shapes, now));
        journey::update(&ctx, |journey| journey.page.clone_from(&page));
    }
    ui.painter()
        .rect_filled(ctx.content_rect(), CornerRadius::ZERO, state.palette.window);
    if let Some((shapes, _)) = &page {
        motion::paint(ui.painter(), shapes, &Change::default());
    }
}

/// The watch page that was left, over the page that is there now.
fn leaving(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
    mini: bool,
) {
    let look = way.look();
    let down = vec2(0.0, look.down);
    let window = ui.ctx().content_rect();
    let ground = window.translate(if way.below() { down } else { Vec2::ZERO });
    let fill = state.palette.window.gamma_multiply(look.ground);
    ui.painter().rect_filled(ground, CornerRadius::ZERO, fill);
    if let Some(about) = &way.about {
        motion::paint(ui.painter(), about, &Change::fade(look.about).moved(down));
    }
    // Otherwise the small player is the video.
    if way.below() || !mini {
        on_its_way(ui, state, status, surface, way);
    }
}

/// The video between two places.
fn on_its_way(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
) {
    let (rect, held) = way.shown(player::aspect(status));
    let radius = CornerRadius::same(way.radius(MINI_RADIUS) as u8);
    let window = ui.ctx().content_rect();
    let mut over = ui.new_child(egui::UiBuilder::new().max_rect(window));
    over.set_clip_rect(window);
    player::picture_held(&mut over, rect, radius, state, status, surface, Some(held));
}

/// How another page comes: with a page of its own from the right, back from the left, one of the bar from below.
#[derive(Clone)]
struct PageMotion {
    page: Id,
    view: View,
    from: Vec2,
    fade: motion::Fade,
    clock: motion::Clock,
    /// The page as it was when something was tapped in it.
    last: Option<motion::Shapes>,
    old: Option<motion::Shapes>,
}

impl PageMotion {
    const WAY: f32 = 28.0;

    fn id() -> Id {
        Id::new("tablet-page-motion")
    }

    /// The next page is there at once: it comes with the video.
    fn forget(ctx: &Context) {
        ctx.data_mut(|data| data.remove::<Self>(Self::id()));
    }

    fn deep(view: View) -> bool {
        matches!(view, View::Channel | View::Playlist | View::Results)
    }

    fn turn(&mut self, page: Id, view: View, pressed: bool) {
        if page == self.page {
            // Nothing came of the tap. Its pictures are not kept for longer.
            if !pressed {
                self.last = None;
            }
            return;
        }
        // Another tab or search of the same page is no other page.
        if view != self.view || Self::deep(view) && self.last.is_some() {
            self.from = match (Self::deep(self.view), Self::deep(view)) {
                (_, true) => vec2(Self::WAY, 0.0),
                (true, false) => vec2(-Self::WAY, 0.0),
                (false, false) => vec2(0.0, Self::WAY / 2.0),
            };
            self.old = self.last.take();
            self.fade = motion::Fade(0.0);
            self.clock.stop();
        }
        (self.page, self.view) = (page, view);
    }
}

/// The page in the room the bars leave, on its way in if it is another one than before.
fn turned(
    ui: &mut Ui,
    state: &mut State,
    actions: &mut Vec<Action>,
    contents: impl FnOnce(&mut Ui, &mut State, &mut Vec<Action>),
) {
    let ctx = ui.ctx().clone();
    let room = ui.available_rect_before_wrap();
    // The list of the other pages is a page too.
    let page = state.navigation_key().with(state.tablet.more);
    let kept = ctx.data(|data| data.get_temp::<PageMotion>(PageMotion::id()));
    let mut moved = kept.unwrap_or(PageMotion {
        page,
        view: state.view,
        from: Vec2::ZERO,
        fade: motion::Fade(1.0),
        clock: motion::Clock::default(),
        last: None,
        old: None,
    });
    let another = page != moved.page;
    let (press, pressed) = ctx.input(|input| {
        let pointer = &input.pointer;
        (
            pointer.any_pressed(),
            pointer.any_down() || pointer.any_released(),
        )
    });
    moved.turn(page, state.view, pressed);
    let mark = Mark::new(ui);
    contents(ui, state, actions);
    motion::placeholders_leave(ui, another);
    // What is tapped in the page or in the bars may lead to another one, some of it at once.
    if !actions.is_empty() || press {
        moved.last = Some(mark.copy(&ctx));
    }
    if moved.fade.moving(true) {
        let now = ctx.input(|input| input.time);
        let passed = moved.clock.tick(now);
        moved.fade.step(true, passed, motion::PAGE, motion::PAGE);
        let part = motion::ease_out(moved.fade.0);
        // With nothing to fade out, the new one is not dark at first either.
        let alpha = if moved.old.is_some() {
            part
        } else {
            0.4 + 0.6 * part
        };
        let change = Change::fade(alpha)
            .moved(moved.from * (1.0 - part))
            .inside(room);
        mark.change(&ctx, &change);
        // The old one is gone before the new one can be read, so that they never lie over each other.
        if let Some(old) = &moved.old {
            let change = Change::fade((1.0 - moved.fade.0 * 3.0).max(0.0)).inside(room);
            motion::paint(ui.painter(), old, &change);
        }
        ctx.request_repaint();
    } else {
        moved.old = None;
        moved.clock.stop();
    }
    ctx.data_mut(|data| data.insert_temp(PageMotion::id(), moved));
}

/// Everything but the watch page. Without a `way` it is only a look at it behind the video: nothing moves in it, and
/// there is no small player.
fn pages(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: Option<&journey::Journey>,
    actions: &mut Vec<Action>,
) {
    let wide = layout::wide(ui.ctx().content_rect().size());
    top_bar(ui, state, wide, actions);
    let nav = if wide {
        rail(ui, state, actions)
    } else {
        bottom_bar(ui, state, actions)
    };
    let mini = way.and_then(|way| mini(ui, state, status, surface, way, actions));
    // Notices stay clear of the bars, and of the small player in their corner.
    let covered = match (mini, wide) {
        (Some(mini), true) => Some(mini),
        (Some(mini), false) => Some(mini.union(nav)),
        (None, true) => None,
        (None, false) => Some(nav),
    };
    if let Some(rect) = covered.filter(|_| way.is_some()) {
        player::set_mini_rect(ui.ctx(), rect);
    }
    crate::youtube_pause::show(ui, state);
    let contents = |ui: &mut Ui, state: &mut State, actions: &mut Vec<Action>| {
        if state.tablet.more && !wide {
            more(ui, state, actions);
            return;
        }
        ui.push_id(state.navigation_key(), |ui| {
            crate::page(ui, state, status, surface, actions)
        });
    };
    if way.is_some() {
        turned(ui, state, actions, contents);
    } else {
        contents(ui, state, actions);
    }
}

/// Back, the search field, casting and refresh.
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
                let room = bar.right() - ui.next_widget_position().x - 2.0 * (TARGET + 8.0) - 8.0;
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
                let usual = topbar::keep_focus(ui.ctx());
                let (field, submitted) = widgets::search_field_with_submit(
                    ui,
                    &palette,
                    &mut state.query,
                    &hint,
                    locale,
                    search,
                );
                topbar::release_focus(ui.ctx(), usual);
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
                let cast = widgets::icon_button(ui, Icon::Cast, 22.0, &tr(locale, "Cast to TV"));
                if state.cast.session.is_some() {
                    ui.painter().circle_filled(
                        cast.rect.center() + vec2(12.0, -10.0),
                        4.0,
                        palette.accent,
                    );
                }
                if cast.clicked() {
                    actions.push(Action::Cast(youtfast_cast::Action::Open));
                }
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
    let ctx = ui.ctx();
    let lit = ctx.animate_bool_with_time(response.id.with("lit"), on, motion::IN);
    let pressed = widgets::press_fade(ui, &response);
    if lit > 0.0 || pressed > 0.0 {
        // The pill opens from the middle.
        let width = 56.0 * (0.55 + 0.45 * motion::ease_out(lit.max(pressed)));
        let fill = widgets::mix(palette.surface_hover, palette.surface_active, lit);
        ui.painter().rect_filled(
            Rect::from_center_size(middle, vec2(width, 30.0)),
            CornerRadius::same(15),
            fill.gamma_multiply(lit.max(pressed)),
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
    /// The finger on it: where on the player it lies, where it came down and when.
    grip: Option<(Vec2, Pos2, f64)>,
    /// How fast it was thrown off the screen.
    thrown: Option<Vec2>,
    leaving: Option<Leaving>,
}

/// The closed small player on its way off the screen.
#[derive(Clone, Copy, Debug)]
struct Leaving {
    speed: Vec2,
    clock: motion::Clock,
}

impl Leaving {
    /// The slowest, in points a second.
    const SLOWEST: f32 = 1500.0;

    /// Thrown at `speed`, or to the nearer side.
    fn new(place: Rect, screen: Rect, thrown: Option<Vec2>) -> Self {
        let side = if place.center().x < screen.center().x {
            vec2(-1.0, 0.0)
        } else {
            vec2(1.0, 0.0)
        };
        let speed = thrown.filter(|speed| speed.length() > 1.0);
        // Down or out at the sides. A slow one goes the way it hangs over the edge.
        let speed = speed.map_or(side, |speed| {
            let on = place.translate(carried(speed)).center();
            if on.y > screen.bottom() {
                vec2(speed.x, speed.y.abs().max(1.0))
            } else {
                vec2(side.x * speed.x.abs().max(1.0), speed.y)
            }
        });
        Self {
            speed: speed.normalized() * speed.length().max(Self::SLOWEST),
            clock: motion::Clock::default(),
        }
    }
}

impl Default for Floating {
    fn default() -> Self {
        Self {
            right: true,
            bottom: true,
            off: Vec2::ZERO,
            grip: None,
            thrown: None,
            leaving: None,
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

fn mini_key() -> Id {
    Id::new("tablet-mini")
}

/// Whether there is a small player on the pages.
fn mini_open(state: &State, status: Option<&Status>) -> bool {
    state.watching.is_some()
        && !state.mini_closed
        && !state.pip_open
        && status
            .is_some_and(|status| !status.idle || state.player_error.is_some() || status.buffering)
}

/// The part of the window it may be in, and its size.
fn mini_room(ctx: &Context) -> (Rect, Vec2) {
    let screen = ctx.content_rect();
    let wide = layout::wide(screen.size());
    let (left, below) = if wide { (RAIL, 0.0) } else { (0.0, BOTTOM_BAR) };
    let room = Rect::from_min_max(
        screen.min + vec2(left, TOP_BAR),
        screen.max - vec2(0.0, below),
    )
    .shrink(MINI_GAP);
    let width = (room.width() * MINI_SHARE)
        .clamp(MINI_WIDTH.0, MINI_WIDTH.1)
        .round();
    (room, vec2(width, (width * 9.0 / 16.0).round()))
}

/// Where the small player is, or will be.
fn mini_place(ctx: &Context) -> Rect {
    let (room, size) = mini_room(ctx);
    let floating = ctx.data(|data| data.get_temp::<Floating>(mini_key()));
    let floating = floating.unwrap_or_default();
    Rect::from_min_size(floating.home(room, size) + floating.off, size)
}

/// The closed small player flies off the screen.
fn mini_leaves(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
) {
    let ctx = ui.ctx().clone();
    let kept = ctx.data_mut(|data| data.remove_temp::<Floating>(mini_key()));
    let (Some(mut floating), Some(status)) = (kept, status) else {
        return;
    };
    if !state.mini_closed || state.watching.is_none() || way.apart {
        return;
    }
    let screen = ctx.content_rect();
    let (room, size) = mini_room(&ctx);
    let place = Rect::from_min_size(floating.home(room, size) + floating.off, size);
    let mut leaving = floating
        .leaving
        .unwrap_or_else(|| Leaving::new(place, screen, floating.thrown));
    let passed = leaving.clock.tick(ctx.input(|input| input.time));
    floating.off += leaving.speed * passed;
    floating.leaving = Some(leaving);
    let place = place.translate(leaving.speed * passed);
    if place.intersects(screen) {
        ctx.data_mut(|data| data.insert_temp(mini_key(), floating));
        ctx.request_repaint();
    } else {
        return;
    }
    egui::Area::new(mini_key())
        .order(egui::Order::Middle)
        .fixed_pos(place.min)
        .constrain(false)
        .interactable(false)
        .fade_in(false)
        .show(&ctx, |ui| {
            ui.set_clip_rect(screen);
            let radius = CornerRadius::same(MINI_RADIUS as u8);
            player::picture_held(ui, place, radius, state, Some(status), surface, None);
        });
}

/// The open video while another page shows: a small player over a corner of the page, with pause and close. A tap goes
/// back to the video, a finger takes it to another corner or off the screen. Returns where it is if that is the corner
/// of the notices.
fn mini(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    way: &journey::Journey,
    actions: &mut Vec<Action>,
) -> Option<Rect> {
    if !mini_open(state, status) {
        // The next one starts in its usual corner.
        mini_leaves(ui, state, status, surface, way);
        return None;
    }
    let status = status?;
    let key = mini_key();
    let ctx = ui.ctx().clone();
    let locale = state.settings.language;
    let screen = ctx.content_rect();
    let (room, size) = mini_room(&ctx);
    let mut floating = ctx
        .data(|data| data.get_temp::<Floating>(key))
        .unwrap_or_default();
    (floating.thrown, floating.leaving) = (None, None);
    let place = Rect::from_min_size(floating.home(room, size) + floating.off, size);
    // On its way from the watch page it is still larger.
    let held = way.apart.then(|| way.shown(player::aspect(Some(status))));
    let shown = held.map_or(place, |(rect, _)| rect);
    let mut away = false;
    egui::Area::new(key)
        .order(egui::Order::Middle)
        .fixed_pos(shown.min)
        .constrain(false)
        .fade_in(false)
        .sense(Sense::hover())
        .show(&ctx, |ui| {
            ui.set_clip_rect(screen);
            let back = ui.allocate_rect(shown, Sense::click_and_drag());
            let rect = shown;
            back.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    tr(locale, "Back to the video"),
                )
            });
            let radius = CornerRadius::same(way.radius(MINI_RADIUS) as u8);
            let shadow = egui::Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha(140),
            };
            ui.painter().add(shadow.as_shape(rect, radius));
            ui.painter().rect_filled(rect, radius, Color32::BLACK);
            let pictures = held.map(|(_, pictures)| pictures);
            player::picture_held(ui, rect, radius, state, Some(status), surface, pictures);
            let over_picture = Mark::new(ui);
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
                    if state.cast.shown_tv(state.watching.as_ref()).is_some() {
                        "Close"
                    } else {
                        "Close and pause"
                    },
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
            over_picture.change(ui.ctx(), &Change::fade(way.look().mini));
            let (finger, now, seen) = ui.input(|input| {
                let pointer = &input.pointer;
                (pointer.interact_pos(), input.time, pointer.velocity())
            });
            if let Some(at) = finger.filter(|_| back.is_pointer_button_down_on())
                && floating.grip.is_none()
            {
                let start = ui.input(|input| input.pointer.press_origin()).unwrap_or(at);
                floating.grip = Some((start - rect.min, start, now));
            }
            // It lies where the finger has it, also in the frame in which that lifts: a quick one moves most of its way
            // within a slow frame.
            let moved = finger.zip(floating.grip).filter(|_| !back.clicked());
            if let Some((at, (on, start, since))) = moved
                && (back.dragged() || back.drag_stopped() || at.distance(start) > TAP)
                && !touch::cancelled(ui.ctx())
            {
                floating.off = at - on - floating.home(room, size);
                if !back.is_pointer_button_down_on() {
                    let quick = motion::quick(at - start, now - since);
                    let speed = if quick.length() > seen.length() {
                        quick
                    } else {
                        seen
                    };
                    let middle = at - on + size / 2.0;
                    away = !floating.land(middle + carried(speed), screen, room, size);
                    floating.thrown = away.then_some(speed);
                }
                ui.ctx().request_repaint();
            } else if floating.off != Vec2::ZERO {
                // The way to the corner: fast at first, then slower.
                let passed = ui.ctx().input(|input| input.stable_dt).min(0.05);
                floating.off *= (-16.0 * passed).exp();
                if floating.off.length() < 0.5 {
                    floating.off = Vec2::ZERO;
                }
                ui.ctx().request_repaint();
            }
            if !back.is_pointer_button_down_on() {
                floating.grip = None;
            }
            if back.clicked() {
                actions.push(Action::ReturnToWatch);
            }
        });
    if away {
        actions.push(Action::CloseMiniPlayer);
    }
    ctx.data_mut(|data| data.insert_temp(key, floating));
    (floating.right && floating.bottom).then_some(place)
}

#[cfg(test)]
mod tests;
