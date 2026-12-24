//! Shared hover, click, selection and menu interactions for video cards and
//! rows, with the device-playlist submenu they open.

use egui::{Color32, CornerRadius, CursorIcon, Id, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use youtfast_i18n::{Locale, gettext as tr};

use super::{take_link_rects, video_accessible_label};
use crate::widgets::{focus_outline, hover_fade, mix, press_fade, style_spec};
use youtfast_app::{Action, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, RADIUS};
use youtfast_core::model::{Channel, Video};

/// A compact overlay icon button over a thumbnail (Watch later, Add to queue).
fn overlay_icon_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    icon: Icon,
    tint: Color32,
    hint: &str,
) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(hint);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), hint));
    let hover = hover_fade(ui, &response);
    let press = press_fade(ui, &response);
    let radius = CornerRadius::same(RADIUS);
    let bg = Color32::from_black_alpha((195.0 + 40.0 * hover - 15.0 * press) as u8);
    ui.painter().rect_filled(rect, radius, bg);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha((32.0 + 36.0 * hover) as u8)),
        egui::StrokeKind::Inside,
    );
    focus_outline(ui, &response, radius);
    let icon_size = 18.0;
    icon.image(tint, icon_size).paint_at(
        ui,
        Rect::from_center_size(rect.center(), vec2(icon_size, icon_size)),
    );
    response
}

/// Paints the selection checkbox and selected highlight overlay on a video card/row.
/// Performs only an O(1) `HashSet` lookup (zero allocations).
pub(crate) fn paint_selection_overlay(
    ui: &mut Ui,
    response: &Response,
    state: &State,
    video: &Video,
) {
    let checked = state.selection.contains(&video.id);
    let spec = style_spec(ui);
    if checked {
        let radius = CornerRadius::same(spec.card_radius);
        ui.painter().rect_filled(
            response.rect,
            radius,
            state.palette.accent.gamma_multiply(0.08),
        );
        ui.painter().rect_stroke(
            response.rect,
            radius,
            Stroke::new(2.0, state.palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let cb_rect = Rect::from_min_size(
        response.rect.left_top() + vec2(12.0, 12.0),
        vec2(22.0, 22.0),
    );
    let cb_radius = CornerRadius::same(5);
    if checked {
        ui.painter()
            .rect_filled(cb_rect, cb_radius, state.palette.accent);
        Icon::Check.image(state.palette.on_accent, 14.0).paint_at(
            ui,
            Rect::from_center_size(cb_rect.center(), vec2(14.0, 14.0)),
        );
    } else {
        let hover = hover_fade(ui, response);
        ui.painter().rect_filled(
            cb_rect,
            cb_radius,
            Color32::from_black_alpha((165.0 + 45.0 * hover) as u8),
        );
        ui.painter().rect_stroke(
            cb_rect,
            cb_radius,
            Stroke::new(1.5, Color32::from_white_alpha((200.0 + 55.0 * hover) as u8)),
            egui::StrokeKind::Inside,
        );
    }
}

/// Shared card/row actions. Child hit targets never also open the video.
pub fn video_interactions(
    ui: &mut Ui,
    response: &Response,
    state: &State,
    video: &Video,
    actions: &mut Vec<Action>,
) {
    video_interactions_at(ui, response, state, video, None, actions);
}

/// Shared card/row actions with optional listing row `index` for multi-select.
pub fn video_interactions_at(
    ui: &mut Ui,
    response: &Response,
    state: &State,
    video: &Video,
    index: Option<usize>,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;

    if !ui.is_rect_visible(response.rect) {
        return;
    }
    let selecting = state.is_selecting();
    if selecting {
        // Consume any stashed link rects so they never leak to the next card.
        let _ = take_link_rects(response.id);
        if let Some(index) = index {
            let checked = state.selection.contains(&video.id);
            response.widget_info(|| {
                let label = video_accessible_label(state, video, locale);
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    ui.is_enabled(),
                    checked,
                    label,
                )
            });
            paint_selection_overlay(ui, response, state, video);
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                let range = ui.input(|i| i.modifiers.shift);
                actions.push(Action::SelectVideo {
                    id: video.id.clone(),
                    index,
                    range,
                });
            }
        }
        return;
    }

    let mut handled = false;
    response.widget_info(|| {
        let label = video_accessible_label(state, video, locale);
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    // `put` advances its Ui's layout cursor. These controls overlay a card
    // already allocated by the parent, so keep their layout and automatic
    // widget IDs in a stable child instead of moving the next card/row.
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(response.id.with("video-actions"))
            .max_rect(response.rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let ui = &mut overlay;
    if let Some(id) = &video.channel_id {
        let (channel_rect, avatar_rect) = take_link_rects(response.id).unwrap_or_else(|| {
            ui.ctx().data(|d| {
                (
                    d.get_temp::<Rect>(response.id.with("channel-rect")),
                    d.get_temp::<Rect>(response.id.with("avatar-rect")),
                )
            })
        });
        for (part, rect) in [("channel-rect", channel_rect), ("avatar-rect", avatar_rect)] {
            let Some(rect) = rect else {
                continue;
            };
            let link = ui
                .interact(
                    rect,
                    response.id.with(("open-channel", part)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr(locale, "Open channel").as_ref());
            if link.clicked() {
                handled = true;
                actions.push(Action::OpenChannel(Channel {
                    id: id.clone(),
                    name: video.channel.clone().unwrap_or_default(),
                    avatar: video.channel_avatar.clone(),
                }));
            }
        }
    }
    let menu_rect = Rect::from_center_size(
        pos2(response.rect.right() - 16.0, response.rect.bottom() - 48.0),
        egui::Vec2::splat(crate::tablet::target(ui.ctx(), 30.0)),
    );
    let menu = ui
        .interact(menu_rect, response.id.with("more-menu"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tr(locale, "More actions").as_ref());
    menu.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            tr(locale, "More actions").as_ref(),
        )
    });
    let menu_hover = hover_fade(ui, &menu);
    if menu_hover > 0.0 {
        let circle_fill = mix(
            state.palette.surface_hover,
            state.palette.surface_active,
            press_fade(ui, &menu),
        );
        ui.painter().circle_filled(
            menu_rect.center(),
            15.0,
            circle_fill.gamma_multiply(menu_hover),
        );
    }
    focus_outline(ui, &menu, CornerRadius::same(15));
    let menu_tint = mix(state.palette.secondary, state.palette.text, menu_hover);
    Icon::More.image(menu_tint, 18.0).paint_at(
        ui,
        Rect::from_center_size(menu_rect.center(), vec2(18.0, 18.0)),
    );
    handled |= menu.clicked();
    egui::Popup::menu(&menu).show(|ui| {
        crate::results::video_menu_items(ui, state, video, actions);
    });
    // Under a finger they would appear with the tap and take the next one; the menu has both.
    if !crate::tablet::on(ui.ctx())
        && (response.hovered() || response.has_focus() || ui.rect_contains_pointer(response.rect))
    {
        let clock = Rect::from_min_size(
            response.rect.left_top() + vec2(10.0, 10.0),
            vec2(32.0, 32.0),
        );
        let add = Rect::from_min_size(clock.min + vec2(36.0, 0.0), clock.size());
        let in_later = state.library.in_watch_later(&video.id);
        let later_hint = if in_later {
            tr(locale, "Remove from Watch later")
        } else {
            tr(locale, "Watch later on this device")
        };
        if overlay_icon_button(
            ui,
            clock,
            response.id.with("watch-later"),
            Icon::Clock,
            if in_later {
                state.palette.accent
            } else {
                Color32::WHITE
            },
            later_hint.as_ref(),
        )
        .clicked()
        {
            handled = true;
            actions.push(Action::ToggleWatchLater(video.clone()));
        }
        if overlay_icon_button(
            ui,
            add,
            response.id.with("add-queue"),
            Icon::Queue,
            Color32::WHITE,
            tr(locale, "Add to queue").as_ref(),
        )
        .clicked()
        {
            handled = true;
            actions.push(Action::Enqueue {
                video: video.clone(),
                next: false,
            });
        }
    }
    crate::results::video_menu(response, state, video, actions);
    if response.clicked() && !handled {
        if let Some(rect) = super::thumbnail_in(response.rect) {
            crate::tablet::journey::tapped(ui.ctx(), &video.id, rect);
        }
        actions.push(if ui.input(|i| i.modifiers.command) {
            Action::OpenVideoTab(video.clone())
        } else {
            Action::Open(video.clone())
        });
    }
}

/// Submenu for adding or removing `video` from device-local playlists.
pub(crate) fn save_to_playlist_menu(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;
    ui.menu_button(tr(locale, "Save to playlist").as_ref(), |ui| {
        if state.library.playlists().next().is_none() {
            ui.label(
                egui::RichText::new(tr(locale, "No playlists on this device"))
                    .font(theme::regular(13.0))
                    .color(state.palette.secondary),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.4).min(320.0))
            .show(ui, |ui| {
                for playlist in state.library.playlists() {
                    ui.horizontal(|ui| {
                        if device_playlist_checkbox(ui, playlist, &video.id, locale).is_some() {
                            actions.push(Action::TogglePlaylistVideo {
                                playlist: playlist.id.clone(),
                                video: video.clone(),
                            });
                        }
                    });
                }
            });
    });
}

/// The changed membership of a device playlist, if the checkbox was toggled.
pub(crate) fn device_playlist_checkbox(
    ui: &mut Ui,
    playlist: &youtfast_storage::library::DevicePlaylist,
    video_id: &str,
    locale: Locale,
) -> Option<bool> {
    let mut saved = playlist.contains_video(video_id);
    let can_toggle = saved || !playlist.is_full();
    let changed = ui
        .add_enabled(
            can_toggle,
            egui::Checkbox::new(
                &mut saved,
                egui::RichText::new(&playlist.name).font(theme::regular(14.0)),
            ),
        )
        .changed();
    if !can_toggle {
        ui.label(tr(locale, "Playlist is full"));
    }
    changed.then_some(saved)
}
