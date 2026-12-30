//! The watch page for a finger: the video stays, what is about it and the lists scroll beside or under it.

use egui::{Align2, CornerRadius, Id, Margin, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};
use youtfast_app::{Action, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_core::model::{Fetch, Span, Video};
use youtfast_core::util;
use youtfast_i18n::gettext as tr;
use youtfast_mpv::{Status, VideoSurface};

use super::chat;
use super::comments::comments;
use super::queue::queue;
use super::video::details;
use crate::motion::{self, Change, Mark, PAGE, Reveal, Shapes};
use crate::tablet::layout;
use crate::{player, results, widgets};

const MARGIN: f32 = 16.0;
/// Around the lists, whose rows have room of their own.
const NARROW: f32 = 8.0;
const HEADING: f32 = 56.0;
/// The narrowest card of a video. Two fit an upright tablet.
const CARD: f32 = 300.0;

/// The places on the page. In theatre mode the column would be far below the video: a chat takes it out of that.
pub(crate) fn place(window: Rect, state: &State) -> layout::Watch {
    layout::watch(window, state.settings.theater && !state.chat_open())
}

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
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            let window = ui.max_rect();
            let place = place(window, state);
            // Upright, everything is under the video, which stays: there the comments open in place of the rest.
            let Some(side) = place.side else {
                player::player_tablet(ui, place.video, state, status, surface, false, actions);
                part(ui, place.about, |ui| under_video(ui, state, &watching, status, actions));
                return;
            };
            // As on youtube.com: the video, what is about it and all comments are one page. The suggestions stay beside it.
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
                            about_and_comments(ui, state, &watching, status, actions);
                        });
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            inset(ui, NARROW, |ui| suggestions(ui, state, actions));
                        });
                    });
                    player::player_tablet(ui, video, state, status, surface, false, actions);
                });
                return;
            }
            let column = Rect::from_min_max(place.video.min, pos2(place.video.right(), window.bottom()));
            part(ui, column, |ui| {
                let page = ScrollArea::vertical()
                    .id_salt(("tablet-page", &watching.id))
                    .auto_shrink(false);
                page.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (video, _) = ui.allocate_exact_size(place.video.size(), Sense::hover());
                    ui.scope(|ui| {
                        ui.style_mut().spacing.item_spacing.y = egui::Spacing::default().item_spacing.y;
                        about_and_comments(ui, state, &watching, status, actions);
                    });
                    player::player_tablet(ui, video, state, status, surface, false, actions);
                });
            });
            let open = state.chat_open();
            let chat = Reveal::new("tablet-chat", open)
                .from(vec2(side.width(), 0.0))
                .times(PAGE, PAGE * 0.8)
                .solid();
            if !chat.there(ui.ctx()) {
                part(ui, side, |ui| {
                ScrollArea::vertical()
                    .id_salt(("tablet-side", &watching.id))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        inset(ui, NARROW, |ui| {
                            if !open && chat::card(ui, state) {
                                actions.push(Action::ToggleChat);
                            }
                            suggestions(ui, state, actions);
                        });
                    });
                });
            }
            part(ui, side, |ui| {
                chat.show(ui, |ui| chat::panel(ui, state, actions));
            });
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
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            let open = state.chat_open();
            let (video, _) = layout::whole(ui.max_rect(), open);
            player::player_tablet(ui, video, state, status, surface, true, actions);
            let (_, Some(side)) = layout::whole(ui.max_rect(), true) else {
                return;
            };
            let chat = Reveal::new("tablet-chat-whole", open)
                .from(vec2(side.width(), 0.0))
                .times(PAGE, PAGE * 0.8)
                .solid();
            part(ui, side, |ui| {
                chat.show(ui, |ui| chat::panel(ui, state, actions));
            });
        });
}

fn part(ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut Ui)) {
    let mut part = ui.new_child(UiBuilder::new().max_rect(rect));
    part.set_clip_rect(rect.intersect(ui.clip_rect()));
    contents(&mut part);
}

fn inset(ui: &mut Ui, margin: f32, contents: impl FnOnce(&mut Ui)) {
    let margin = Margin::same(margin as i8);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
}

/// Upright: what is about the video, the card that opens the comments, then the suggestions.
fn under_video(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let chat = state.chat_open();
    if chat {
        state.tablet.comments = None;
    }
    let comments = state.tablet.comments.as_deref() == Some(watching.id.as_str());
    let open = chat || comments;
    let room = ui.max_rect();
    let ctx = ui.ctx().clone();
    let covered = Id::new("tablet-under-comments");
    let sheet = Reveal::new("tablet-comments", open)
        .from(vec2(0.0, room.height()))
        .times(PAGE, PAGE * 0.8)
        .solid();
    if !open {
        let mark = Mark::new(ui);
        about(&mut ui.new_child(UiBuilder::new().max_rect(room)), state, watching, status, actions);
        // It was tapped: the sheet comes over what is shown now.
        let chat = actions.iter().any(|action| matches!(action, Action::ToggleChat));
        if state.tablet.comments.is_some() || chat {
            let shapes = mark.copy(&ctx);
            ctx.data_mut(|data| data.insert_temp(covered, shapes));
            ctx.request_repaint();
        }
    } else if sheet.there(&ctx) {
        ctx.data_mut(|data| data.remove::<Shapes>(covered));
    } else if let Some(shapes) = ctx.data(|data| data.get_temp::<Shapes>(covered)) {
        motion::paint(ui.painter(), &shapes, &Change::default());
    }
    sheet.show(ui, |ui| {
        ui.painter()
            .rect_filled(room, CornerRadius::ZERO, state.palette.window);
        if chat {
            let mut part = ui.new_child(UiBuilder::new().max_rect(room));
            chat::panel(&mut part, state, actions);
        } else {
            comments_panel(ui, state, watching, actions);
        }
    });
}

fn about(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let page = ScrollArea::vertical()
        .id_salt(("tablet-about", &watching.id))
        .auto_shrink(false);
    page.show(ui, |ui| {
        inset(ui, MARGIN, |ui| {
            details(ui, state, watching, status, actions);
            if state.has_chat() || state.chat_off().is_some() {
                ui.add_space(12.0);
                if chat::card(ui, state) {
                    actions.push(Action::ToggleChat);
                }
            }
            if comments_card(ui, state) {
                state.tablet.comments = Some(watching.id.clone());
            }
        });
        inset(ui, NARROW, |ui| suggestions(ui, state, actions));
    });
}

/// What is about the video and, without a tap, its comments.
fn about_and_comments(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    inset(ui, MARGIN, |ui| {
        details(ui, state, watching, status, actions);
        if state.details.ready().is_none() {
            return;
        }
        ui.add_space(16.0);
        let color = state.palette.text;
        if !comments_off(state) {
            ui.label(egui::RichText::new(comments_title(state)).font(theme::bold(18.0)).color(color));
            ui.add_space(4.0);
        }
        let id = Id::new(("tablet-comments-come", &watching.id));
        motion::arrives(ui, id, state.comments.ready().is_some(), |ui| {
            all_comments(ui, state, actions);
        });
    });
}

fn comments_title(state: &State) -> String {
    let title = tr(state.settings.language, "Comments");
    let details = state.details.ready();
    match details.and_then(|details| details.comment_count) {
        Some(count) => format!("{title}  {}", util::compact(count)),
        None => title.into_owned(),
    }
}

fn comments_off(state: &State) -> bool {
    let details = state.details.ready();
    details
        .is_some_and(|details| details.comments_token.is_none() && details.comment_count.is_none())
}

/// "Comments" with their number and the first one in a line. True when it was tapped.
fn comments_card(ui: &mut Ui, state: &State) -> bool {
    if state.details.ready().is_none() {
        return false;
    }
    let palette = &state.palette;
    let off = comments_off(state);
    ui.add_space(12.0);
    let first = state.comments.ready().and_then(|rows| rows.first());
    let height = if first.is_some() { 84.0 } else { 52.0 };
    let sense = if off { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
    let title = if off {
        tr(state.settings.language, "Comments are turned off").into_owned()
    } else {
        comments_title(state)
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &title)
    });
    let pressed = widgets::press_fade(ui, &response);
    let fill = widgets::mix(palette.surface, palette.surface_hover, pressed);
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let left = rect.left() + 14.0;
    let color = if off { palette.secondary } else { palette.text };
    ui.painter().text(
        pos2(left, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        &title,
        theme::semibold(15.0),
        color,
    );
    if let Some(comment) = first {
        let avatar = Rect::from_min_size(pos2(left, rect.top() + 46.0), vec2(26.0, 26.0));
        let author = comment.author.as_deref().unwrap_or("");
        widgets::avatar(
            ui,
            palette,
            comment.author_avatar.as_deref(),
            author,
            avatar,
        );
        let text: String = comment.text.iter().map(Span::text).collect();
        let mut line = egui::text::LayoutJob::simple_singleline(
            text.split_whitespace().collect::<Vec<_>>().join(" "),
            theme::regular(14.0),
            palette.text,
        );
        line.wrap =
            egui::text::TextWrapping::truncate_at_width(rect.right() - avatar.right() - 26.0);
        let line = ui.painter().layout_job(line);
        let at = pos2(
            avatar.right() + 12.0,
            avatar.center().y - line.size().y / 2.0,
        );
        ui.painter().galley(at, line, palette.text);
    }
    response.clicked()
}

/// The comments in place of the suggestions, under a heading that stays.
fn comments_panel(ui: &mut Ui, state: &mut State, watching: &Video, actions: &mut Vec<Action>) {
    heading(ui, state);
    ScrollArea::vertical()
        .id_salt(("tablet-comments", &watching.id))
        .auto_shrink(false)
        .show(ui, |ui| {
            inset(ui, MARGIN, |ui| all_comments(ui, state, actions));
        });
}

fn heading(ui: &mut Ui, state: &mut State) {
    let palette = state.palette;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADING), Sense::hover());
    ui.painter().text(
        pos2(bar.left() + MARGIN, bar.center().y),
        Align2::LEFT_CENTER,
        comments_title(state),
        theme::bold(17.0),
        palette.text,
    );
    let button = Rect::from_center_size(
        pos2(bar.right() - HEADING / 2.0, bar.center().y),
        vec2(HEADING, HEADING),
    );
    let mut close = ui.new_child(UiBuilder::new().max_rect(button).layout(
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
    ));
    let label = tr(state.settings.language, "Close");
    if widgets::icon_button(&mut close, Icon::Close, 20.0, &label).clicked() {
        state.tablet.comments = None;
    }
    let line = egui::Stroke::new(1.0, widgets::hairline_color(&palette));
    ui.painter().hline(bar.x_range(), bar.bottom(), line);
}

fn all_comments(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    match &state.details {
        Fetch::Ready(_) if comments_off(state) => {
            results::nothing(ui, state, &tr(locale, "Comments are turned off"));
        }
        Fetch::Ready(_) => comments(ui, state, actions),
        Fetch::Failed(error) => results::failed(ui, state, error, actions),
        _ => widgets::loading(ui, &state.palette, "comments", locale),
    }
}

/// What to watch next, without a heading: the list the video came from, then YouTube's suggestions, each video once.
fn suggested(state: &State) -> Vec<&Video> {
    let mut seen: std::collections::HashSet<&str> =
        state.queue.iter().map(|video| video.id.as_str()).collect();
    if let Some(watching) = &state.watching {
        seen.insert(&watching.id);
    }
    let related = state.details.ready().map(|details| &details.related);
    let all = state.up_next.iter().chain(related.into_iter().flatten());
    // Of a TV's own list only the identifiers are known.
    all.filter(|video| !video.title.is_empty() && seen.insert(&video.id))
        .collect()
}

/// Rows in the column beside the video, large cards where there is room for two.
fn suggestions(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    queue(ui, state, actions);
    let video = state.watching.as_ref().map(|video| &video.id);
    let id = Id::new(("tablet-suggestions-come", video));
    let videos = suggested(state);
    motion::arrives(ui, id, !videos.is_empty(), |ui| {
        suggested_videos(ui, state, videos, actions);
    });
}

fn suggested_videos(
    ui: &mut Ui,
    state: &State,
    videos: Vec<&Video>,
    actions: &mut Vec<Action>,
) {
    let columns = (ui.available_width() / CARD).floor() as usize;
    if columns < 2 {
        results::video_rows(ui, state, videos, actions);
        return;
    }
    let locale = state.settings.language;
    let gap = 8.0;
    let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
    for row in videos.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for video in row {
                let watched = widgets::watched(state, video);
                let card = widgets::video_card(ui, state, video, watched, false, width, locale);
                widgets::video_interactions_at(ui, &card, state, video, None, actions);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Video {
        Video {
            title: id.into(),
            ..Video::from_id(id.into())
        }
    }

    #[test]
    fn suggestions_have_each_video_once_and_not_the_one_that_plays() {
        let mut state = State::default();
        state.watching = Some(video("a"));
        state.queue = vec![video("q")].into();
        let unknown = Video::from_id("c".into());
        state.up_next = vec![video("a"), video("b"), video("b"), unknown, video("q")].into();
        let ids: Vec<_> = suggested(&state).iter().map(|v| v.id.clone()).collect();
        assert_eq!(ids, ["b"]);
    }
}
