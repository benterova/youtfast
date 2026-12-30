//! The watch page, laid out as YouTube's: the video pane and its
//! controls, the title, the channel's line with the actions, the
//! description, chapters and comments, and the Up next pane beside them.

mod actions;
mod chat;
mod comments;
mod heights;
mod layout;
mod menus;
mod queue;
mod shorts;
mod tablet;
mod video;
use layout::{
    GAP, METADATA_RESERVE, WIDE, theater_columns, video_box, watch_aspect, watch_columns,
};
use queue::{queue, related, up_next};
use shorts::shorts;
pub(crate) use tablet::{fullscreen_tablet, place, show_tablet};
use video::{about_video, video_pane};

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Rect, Response, RichText, Sense, Stroke, Ui, pos2,
    vec2,
};
use heights::Heights;

use super::player::{self, Mode};
use super::{results, widgets};
use youtfast_app::{Action, DownloadButtonState, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, Palette};
use youtfast_core::download::DownloadQuality;
use youtfast_core::model::{Channel, CommentRow, Fetch, Rating, Video};
use youtfast_core::util;
use youtfast_i18n::{Locale, format as trf, gettext as tr};
use youtfast_mpv::{Status, VideoSurface};

pub fn show(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    if state.watching_short() {
        // Shorts keeps the watch page's original 24 px frame; the other watch
        // views use the shared 24/16/0 panel.
        egui::CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(egui::Margin::same(24)))
            .show(ui, |ui| shorts(ui, state, status, surface, actions));
        return;
    }
    results::panel(ui, |ui| {
        // The normal layout keeps the title visible under the video when the
        // window is tall enough; the channel line and actions may follow below
        // the fold, as on a short YouTube page. Theater keeps the title and
        // channel row visible when there is room.
        let content_height = ui.available_height();
        let height_budget = (content_height - METADATA_RESERVE).max(1.0);
        let aspect = watch_aspect(state, status);
        let Some(watching) = state.watching.clone() else {
            return;
        };
        let theater = state.settings.theater;
        let mut scrolled_past_video = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("watch-page")
            .auto_shrink(false);
        if std::mem::take(&mut state.watch_scroll_to_video) {
            state.watch_restore_scroll = None;
            scroll = scroll.vertical_scroll_offset(0.0);
        } else if let Some(offset) = state.watch_restore_scroll.take() {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let scroll_output = scroll.show(ui, |ui| {
            if theater {
                let columns = theater_columns(vec2(ui.available_width(), content_height));
                scrolled_past_video =
                    video_pane(ui, state, status, surface, columns.video, actions);
                if ui.available_width() >= WIDE {
                    let sidebar = columns.sidebar;
                    let main = (ui.available_width() - sidebar - GAP).max(1.0);
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(main);
                            about_video(ui, state, &watching, status, actions);
                        });
                        ui.add_space((GAP - ui.spacing().item_spacing.x).max(0.0));
                        ui.vertical(|ui| {
                            ui.set_width(sidebar);
                            queue(ui, state, actions);
                            up_next(ui, state, false, actions);
                            ui.add_space(24.0);
                            related(ui, state, false, actions);
                        });
                    });
                    ui.add_space(24.0);
                } else {
                    about_video(ui, state, &watching, status, actions);
                    ui.add_space(24.0);
                    queue(ui, state, actions);
                    up_next(ui, state, false, actions);
                    ui.add_space(24.0);
                    related(ui, state, false, actions);
                    ui.add_space(24.0);
                }
            } else if ui.available_width() >= WIDE {
                let columns = watch_columns(vec2(ui.available_width(), content_height), aspect);
                ui.horizontal_top(|ui| {
                    ui.add_space(columns.indent);
                    ui.vertical(|ui| {
                        ui.set_width(columns.video.x);
                        scrolled_past_video =
                            video_pane(ui, state, status, surface, columns.video, actions);
                        about_video(ui, state, &watching, status, actions);
                    });
                    ui.add_space((GAP - ui.spacing().item_spacing.x).max(0.0));
                    ui.vertical(|ui| {
                        ui.set_width(columns.sidebar);
                        let large = columns.large;
                        queue(ui, state, actions);
                        up_next(ui, state, large, actions);
                        ui.add_space(24.0);
                        related(ui, state, large, actions);
                    });
                });
                ui.add_space(24.0);
            } else {
                let size = video_box(vec2(ui.available_width(), height_budget), aspect);
                scrolled_past_video = video_pane(ui, state, status, surface, size, actions);
                about_video(ui, state, &watching, status, actions);
                ui.add_space(24.0);
                queue(ui, state, actions);
                up_next(ui, state, false, actions);
                ui.add_space(24.0);
                related(ui, state, false, actions);
                ui.add_space(24.0);
            }
        });
        state.watch_scroll_offset = scroll_output.state.offset.y;
        if scrolled_past_video
            && state.settings.scroll_miniplayer
            && !state.mini_closed
            && !state.pip_open
        {
            player::mini(ui.ctx(), state, status, surface, actions);
        }
    });
}

/// The video over the whole window, with the controls over its bottom edge.
pub fn fullscreen(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            player::player(ui, rect, state, status, surface, Mode::Fullscreen, actions);
        });
}

#[cfg(test)]
mod tests;
