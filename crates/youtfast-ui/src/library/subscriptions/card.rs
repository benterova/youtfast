//! A channel's card in the Subscriptions and discovery grids: avatar, name,
//! stats, the latest uploads strip, and the card's context menu.

use egui::text::LayoutJob;
use egui::{Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use youtfast_i18n::{Locale, format as trf, gettext as tr};

use super::CHANNEL_CARD_HEIGHT;
use crate::widgets;
use youtfast_app::{Action, ChannelActivity, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, Palette, RADIUS};
use youtfast_core::model::{Channel, ChannelMeta, Video};

#[allow(
    clippy::too_many_arguments,
    reason = "Card renders pre-indexed channel metadata, activity and selection width without redundant lookups"
)]
pub(super) fn channel_card(
    ui: &mut Ui,
    state: &State,
    channel: &Channel,
    meta: Option<&ChannelMeta>,
    activity: ChannelActivity<'_>,
    selected: bool,
    removable: bool,
    width: f32,
    actions: &mut Vec<Action>,
) {
    let palette = &state.palette;
    let locale = state.settings.language;
    let (rect, response) = ui.allocate_exact_size(vec2(width, CHANNEL_CARD_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let radius = CornerRadius::same(RADIUS + 4);
    ui.painter().rect_filled(rect, radius, palette.panel);
    widgets::row_fill_radius(ui, palette, rect, &response, selected, radius);
    let hover = widgets::hover_fade(ui, &response);
    let border = widgets::mix(palette.outline, palette.secondary, hover * 0.45);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    if selected && state.cursor_moved {
        response.clone().scroll_to_me(None);
    }

    let inner = rect.shrink(14.0);
    let avatar_rect = Rect::from_min_size(inner.min, vec2(48.0, 48.0));
    let avatar_url = channel
        .avatar
        .as_deref()
        .or_else(|| {
            activity
                .latest_video
                .and_then(|v| v.channel_avatar.as_deref())
        })
        .or_else(|| {
            activity
                .last_watched
                .and_then(|v| v.channel_avatar.as_deref())
        });
    widgets::avatar(ui, palette, avatar_url, &channel.name, avatar_rect);

    let right_limit = paint_card_right_slot(
        ui,
        state,
        channel,
        activity,
        inner,
        avatar_rect,
        removable,
        actions,
    );

    let text_left = avatar_rect.right() + 12.0;
    let text_right = (right_limit - 8.0).max(text_left + 40.0);
    let verified = meta.is_some_and(|m| m.verified);
    let title_budget = (text_right - text_left - if verified { 20.0 } else { 0.0 }).max(24.0);
    let name_galley = single_line_galley(
        ui,
        &channel.name,
        theme::semibold(15.0),
        palette.text,
        title_budget,
    );
    let name_width = name_galley.size().x;
    let name_height = name_galley.rect.height();
    ui.painter().galley(
        pos2(text_left, inner.top() + 2.0),
        name_galley,
        palette.text,
    );

    if verified {
        let badge_rect = Rect::from_min_size(
            pos2(
                text_left + name_width + 5.0,
                inner.top() + 2.0 + (name_height - 14.0) * 0.5,
            ),
            vec2(14.0, 14.0),
        );
        paint_verified_badge(
            ui,
            palette,
            response.id.with("verified"),
            badge_rect,
            locale,
        );
    }

    let subline = meta
        .and_then(|m| m.handle.as_deref())
        .map(str::to_owned)
        .unwrap_or_else(|| tr(locale, "YouTube channel").into_owned());
    let handle_galley = single_line_galley(
        ui,
        &subline,
        theme::regular(12.5),
        palette.secondary,
        (text_right - text_left).max(24.0),
    );
    ui.painter().galley(
        pos2(text_left, inner.top() + 26.0),
        handle_galley,
        palette.secondary,
    );

    let stats_y = avatar_rect.bottom() + 9.0;
    let stats_line = channel_stats_line(meta, activity, locale);
    let bio_y = if let Some(stats) = &stats_line {
        let galley = single_line_galley(
            ui,
            stats,
            theme::medium(12.5),
            palette.text.gamma_multiply(0.86),
            inner.width(),
        );
        ui.painter()
            .galley(pos2(inner.left(), stats_y), galley, palette.text);
        stats_y + 20.0
    } else {
        avatar_rect.bottom() + 10.0
    };

    let strip_rect = Rect::from_min_size(
        pos2(inner.left(), inner.bottom() - 52.0),
        vec2(inner.width(), 52.0),
    );
    if let Some(desc) = meta.and_then(|m| m.description.as_deref())
        && bio_y + 16.0 <= strip_rect.top() - 4.0
    {
        let mut job = LayoutJob::default();
        job.append(
            desc,
            0.0,
            egui::TextFormat::simple(theme::regular(12.5), palette.secondary),
        );
        job.wrap.max_width = inner.width();
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        let bio_galley = ui.painter().layout_job(job);
        ui.painter()
            .galley(pos2(inner.left(), bio_y), bio_galley, palette.secondary);
    }

    let preview = activity
        .latest_video
        .map(|video| (video, true))
        .or_else(|| {
            (!state.settings.hide_watched)
                .then_some(activity.last_watched)
                .flatten()
                .map(|video| (video, false))
        });
    let preview_clicked =
        paint_card_preview_strip(ui, state, strip_rect, response.id, preview, actions);

    if response.clicked() && !preview_clicked {
        actions.push(Action::OpenChannel(channel.clone()));
    }
    channel_context_menu(&response, channel, meta, preview, actions, locale);
}

#[allow(
    clippy::too_many_arguments,
    reason = "Header right slot paints either the subscribe control or an activity pill and returns its left boundary"
)]
fn paint_card_right_slot(
    ui: &mut Ui,
    state: &State,
    channel: &Channel,
    activity: ChannelActivity<'_>,
    inner: Rect,
    avatar_rect: Rect,
    removable: bool,
    actions: &mut Vec<Action>,
) -> f32 {
    let palette = &state.palette;
    let locale = state.settings.language;
    if removable {
        let slot = Rect::from_min_max(
            pos2(avatar_rect.right() + 12.0, inner.top()),
            pos2(inner.right(), inner.top() + 32.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(slot)
                .layout(egui::Layout::right_to_left(egui::Align::Min)),
        );
        widgets::subscribe(
            &mut child,
            state,
            channel,
            widgets::ButtonStyle::Normal,
            actions,
        );
        return child.min_rect().left();
    }
    if activity.recent_count == 0 {
        return inner.right();
    }
    let is_live = activity.latest_video.is_some_and(|video| video.live);
    let label = if is_live {
        tr(locale, "Live").into_owned()
    } else {
        widgets::compact_count_label(
            activity.recent_count as u64,
            "{count} new",
            "{count} new",
            locale,
        )
    };
    let text_color = if is_live { palette.red } else { palette.blue };
    let galley = ui
        .painter()
        .layout_no_wrap(label, theme::semibold(11.5), text_color);
    let pad_x = 8.0;
    let pill_w = galley.size().x + 2.0 * pad_x + if is_live { 10.0 } else { 0.0 };
    let pill_h = 22.0;
    let pill_rect = Rect::from_min_size(
        pos2(inner.right() - pill_w, inner.top()),
        vec2(pill_w, pill_h),
    );
    let bg = if is_live {
        palette.red.gamma_multiply(0.14)
    } else {
        palette.blue.gamma_multiply(0.14)
    };
    ui.painter()
        .rect_filled(pill_rect, CornerRadius::same(11), bg);
    let mut text_x = pill_rect.left() + pad_x;
    if is_live {
        ui.painter()
            .circle_filled(pos2(text_x + 3.0, pill_rect.center().y), 3.0, palette.red);
        text_x += 10.0;
    }
    ui.painter().galley(
        pos2(text_x, pill_rect.center().y - galley.rect.height() * 0.5),
        galley,
        text_color,
    );
    pill_rect.left()
}

fn single_line_galley(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat::simple(font, color));
    job.wrap.max_width = max_width.max(16.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

fn paint_verified_badge(ui: &mut Ui, palette: &Palette, id: egui::Id, rect: Rect, locale: Locale) {
    let radius = rect.width() * 0.5;
    ui.painter()
        .circle_filled(rect.center(), radius, palette.blue.gamma_multiply(0.18));
    ui.painter().circle_stroke(
        rect.center(),
        radius,
        Stroke::new(1.0, palette.blue.gamma_multiply(0.45)),
    );
    Icon::Check
        .image(palette.blue, 9.0)
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(9.0, 9.0)));
    ui.interact(rect, id, Sense::hover())
        .on_hover_text(tr(locale, "Verified channel").as_ref());
}

fn channel_stats_line(
    meta: Option<&ChannelMeta>,
    activity: ChannelActivity<'_>,
    locale: Locale,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(subs) = meta.and_then(|m| m.subscribers) {
        parts.push(widgets::compact_count_label(
            subs,
            "{count} subscriber",
            "{count} subscribers",
            locale,
        ));
    }
    if let Some(videos) = meta.and_then(|m| m.videos) {
        parts.push(widgets::compact_count_label(
            videos,
            "{count} video",
            "{count} videos",
            locale,
        ));
    }
    if activity.watched_count > 0 {
        parts.push(widgets::compact_count_label(
            activity.watched_count as u64,
            "{count} watched",
            "{count} watched",
            locale,
        ));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn paint_card_preview_strip(
    ui: &mut Ui,
    state: &State,
    strip_rect: Rect,
    card_id: egui::Id,
    preview: Option<(&Video, bool)>,
    actions: &mut Vec<Action>,
) -> bool {
    let palette = &state.palette;
    let locale = state.settings.language;
    let radius = CornerRadius::same(RADIUS);

    let Some((video, from_feed)) = preview else {
        ui.painter()
            .rect_filled(strip_rect, radius, palette.surface.gamma_multiply(0.75));
        ui.painter().rect_stroke(
            strip_rect,
            radius,
            Stroke::new(1.0, palette.outline.gamma_multiply(0.75)),
            egui::StrokeKind::Inside,
        );
        let prompt = single_line_galley(
            ui,
            tr(locale, "Open channel").as_ref(),
            theme::medium(12.5),
            palette.secondary,
            (strip_rect.width() - 42.0).max(20.0),
        );
        let label_y = strip_rect.center().y - prompt.rect.height() * 0.5;
        ui.painter().galley(
            pos2(strip_rect.left() + 12.0, label_y),
            prompt,
            palette.secondary,
        );
        Icon::ChevronRight.image(palette.secondary, 14.0).paint_at(
            ui,
            Rect::from_center_size(
                pos2(strip_rect.right() - 16.0, strip_rect.center().y),
                vec2(14.0, 14.0),
            ),
        );
        return false;
    };

    let strip_resp = ui.interact(strip_rect, card_id.with("preview"), Sense::click());
    let accessible_label = widgets::video_accessible_label(state, video, locale);
    strip_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &accessible_label)
    });
    if strip_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = widgets::mix(
        palette.surface,
        palette.surface_hover,
        widgets::hover_fade(ui, &strip_resp),
    );
    ui.painter().rect_filled(strip_rect, radius, fill);
    ui.painter().rect_stroke(
        strip_rect,
        radius,
        Stroke::new(1.0, palette.outline),
        egui::StrokeKind::Inside,
    );

    let thumb_rect = Rect::from_min_size(strip_rect.min + vec2(5.0, 5.0), vec2(74.0, 42.0));
    widgets::thumbnail(
        ui,
        state,
        video,
        thumb_rect,
        widgets::watched(state, video),
        locale,
    );

    let text_left = thumb_rect.right() + 10.0;
    let text_w = (strip_rect.right() - text_left - 10.0).max(20.0);
    let display_title = state.display_title(video);
    let title_galley = single_line_galley(
        ui,
        display_title,
        theme::semibold(12.5),
        palette.text,
        text_w,
    );
    ui.painter().galley(
        pos2(text_left, strip_rect.top() + 7.0),
        title_galley,
        palette.text,
    );

    let prefix = tr(locale, if from_feed { "Latest" } else { "Last watched" });
    let detail = widgets::meta(video, locale);
    let meta_text = if detail.is_empty() {
        prefix.into_owned()
    } else {
        format!("{prefix} · {detail}")
    };
    let meta_galley = single_line_galley(
        ui,
        &meta_text,
        theme::regular(11.5),
        palette.secondary,
        text_w,
    );
    ui.painter().galley(
        pos2(text_left, strip_rect.top() + 26.0),
        meta_galley,
        palette.secondary,
    );

    if strip_resp.middle_clicked() || (strip_resp.clicked() && ui.input(|i| i.modifiers.command)) {
        actions.push(Action::OpenVideoTab(video.clone()));
    } else if strip_resp.clicked() {
        actions.push(Action::Open(video.clone()));
    }
    strip_resp.hovered().then(|| {
        let base = if state.dearrow_replacement_title(video).is_some() && !video.title.is_empty() {
            trf(
                locale,
                "Original title: {title}",
                &[("title", &video.title)],
            )
        } else {
            video.title.clone()
        };
        let hover = if video.is_members_only() {
            let badge = tr(locale, "Members only");
            if base.is_empty() {
                badge.into_owned()
            } else {
                format!("{base} — {badge}")
            }
        } else {
            base
        };
        strip_resp.clone().on_hover_text(hover);
    });
    strip_resp.clicked()
}

fn channel_context_menu(
    response: &egui::Response,
    channel: &Channel,
    meta: Option<&ChannelMeta>,
    preview: Option<(&Video, bool)>,
    actions: &mut Vec<Action>,
    locale: Locale,
) {
    let url = if channel.id.starts_with("UC") {
        format!("https://www.youtube.com/channel/{}", channel.id)
    } else if let Some(handle) = meta.and_then(|m| m.handle.as_deref()) {
        format!("https://www.youtube.com/{handle}")
    } else {
        format!("https://www.youtube.com/channel/{}", channel.id)
    };
    response.context_menu(|ui| {
        if ui.button(tr(locale, "Open channel").as_ref()).clicked() {
            actions.push(Action::OpenChannel(channel.clone()));
            ui.close();
        }
        if let Some((video, from_feed)) = preview {
            let label = if from_feed {
                tr(locale, "Open latest video")
            } else {
                tr(locale, "Last watched")
            };
            if ui.button(label.as_ref()).clicked() {
                actions.push(Action::Open(video.clone()));
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button(tr(locale, "Copy channel link").as_ref())
            .clicked()
        {
            ui.ctx().copy_text(url.clone());
            ui.close();
        }
        if ui.button(tr(locale, "Open in browser").as_ref()).clicked() {
            actions.push(Action::OpenUrl(url.clone()));
            ui.close();
        }
    });
}
