//! The watch page for a finger: the video stays, what is about it and the lists scroll beside or under it.

use egui::{Align2, CornerRadius, Id, Margin, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};
use youtfast_app::{Action, State, Tab};
use youtfast_appearance::theme;
use youtfast_core::model::Fetch;
use youtfast_core::util;
use youtfast_i18n::gettext as tr;
use youtfast_mpv::{Status, VideoSurface};

use super::comments::comments;
use super::queue::{queue, related, up_next};
use super::video::details;
use crate::tablet::layout;
use crate::{player, results, widgets};

const MARGIN: f32 = 16.0;
const TABS: f32 = 52.0;

pub(crate) fn show_tablet(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    let Some(watching) = state.watching.clone() else {
        return;
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(state.palette.window))
        .show(ui, |ui| {
            let window = ui.max_rect();
            let place = layout::watch(window, state.settings.theater);
            if place.scrolls {
                let page = ScrollArea::vertical()
                    .id_salt(("tablet-theatre", &watching.id))
                    .auto_shrink(false);
                page.show(ui, |ui| {
                    let (video, _) = ui.allocate_exact_size(place.video.size(), Sense::hover());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.vertical(|ui| {
                            ui.set_width(place.about.width());
                            inset(ui, |ui| details(ui, state, &watching, status, actions));
                        });
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            tabs(ui, state);
                            inset(ui, |ui| lists(ui, state, actions));
                        });
                    });
                    player::player_tablet(ui, video, state, status, surface, false, actions);
                });
                return;
            }
            player::player_tablet(ui, place.video, state, status, surface, false, actions);
            part(ui, place.about, |ui| {
                let about = ScrollArea::vertical()
                    .id_salt(("tablet-about", &watching.id))
                    .auto_shrink(false);
                about.show(ui, |ui| {
                    inset(ui, |ui| details(ui, state, &watching, status, actions));
                    if place.side.is_none() {
                        tabs(ui, state);
                        inset(ui, |ui| lists(ui, state, actions));
                    }
                });
            });
            if let Some(side) = place.side {
                part(ui, side, |ui| {
                    tabs(ui, state);
                    let lists_id = (
                        "tablet-side",
                        &watching.id,
                        state.tablet.tab == Tab::Comments,
                    );
                    ScrollArea::vertical()
                        .id_salt(lists_id)
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            inset(ui, |ui| lists(ui, state, actions));
                        });
                });
            }
        });
}

/// The video over the whole window.
pub(crate) fn fullscreen_tablet(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(egui::Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            player::player_tablet(ui, rect, state, status, surface, true, actions);
        });
}

fn part(ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut Ui)) {
    let mut part = ui.new_child(UiBuilder::new().max_rect(rect));
    part.set_clip_rect(rect.intersect(ui.clip_rect()));
    contents(&mut part);
}

fn inset(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let margin = Margin::same(MARGIN as i8);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
}

/// "Up next" and "Comments", each half the width.
fn tabs(ui: &mut Ui, state: &mut State) {
    let locale = state.settings.language;
    let palette = state.palette;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TABS), Sense::hover());
    let count = state
        .details
        .ready()
        .and_then(|details| details.comment_count);
    let comments = tr(locale, "Comments");
    let comments = match count {
        Some(count) => format!("{comments}  {}", util::compact(count)),
        None => comments.into_owned(),
    };
    let next = tr(locale, "Up next").into_owned();
    for (index, (tab, label)) in [(Tab::UpNext, next), (Tab::Comments, comments)]
        .into_iter()
        .enumerate()
    {
        let half = vec2(bar.width() / 2.0, bar.height());
        let rect = Rect::from_min_size(bar.min + vec2(index as f32 * half.x, 0.0), half);
        let response = ui.interact(rect, Id::new(("tablet-tab", index)), Sense::click());
        let on = state.tablet.tab == tab;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), on, &label)
        });
        if response.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.surface_hover);
        }
        let (font, color) = if on {
            (theme::semibold(15.0), palette.text)
        } else {
            (theme::medium(15.0), palette.secondary)
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, &label, font, color);
        if on {
            let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 3.0), rect.max);
            ui.painter()
                .rect_filled(line, CornerRadius::ZERO, palette.accent);
        }
        if response.clicked() {
            state.tablet.tab = tab;
        }
    }
    let line = egui::Stroke::new(1.0, widgets::hairline_color(&palette));
    ui.painter().hline(bar.x_range(), bar.bottom(), line);
}

fn lists(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    match state.tablet.tab {
        Tab::UpNext => {
            queue(ui, state, actions);
            up_next(ui, state, false, actions);
            ui.add_space(16.0);
            related(ui, state, false, actions);
        }
        Tab::Comments => match &state.details {
            Fetch::Ready(details)
                if details.comments_token.is_none() && details.comment_count.is_none() =>
            {
                results::nothing(ui, state, &tr(locale, "Comments are turned off"));
            }
            Fetch::Ready(_) => comments(ui, state, actions),
            Fetch::Failed(error) => results::failed(ui, state, error, actions),
            _ => widgets::loading(ui, &state.palette, "comments", locale),
        },
    }
}
