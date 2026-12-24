//! Video thumbnails, list rows, grid cards, and card hover/menu interactions.

mod interactions;

pub(crate) use interactions::{
    device_playlist_checkbox, paint_selection_overlay, save_to_playlist_menu,
};
pub use interactions::{video_interactions, video_interactions_at};

use egui::text::LayoutJob;
use egui::{
    Color32, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2,
};
use youtfast_i18n::{Locale, format as trf, gettext as tr};

use super::{MEMBERS_GOLD, avatar, hover_fade, line, row_fill_radius, style_spec};
use youtfast_app::State;
use youtfast_appearance::theme::{self, Palette, RADIUS_SMALL};
use youtfast_core::model::Video;
use youtfast_core::util;

/// The duration (or LIVE) in the thumbnail's corner, YouTube's way.
fn badge(
    ui: &Ui,
    thumbnail: Rect,
    video: &Video,
    palette: &Palette,
    locale: Locale,
) -> Option<Rect> {
    let (text, fill, border) = if video.live {
        (tr(locale, "LIVE").into_owned(), palette.red, false)
    } else {
        let seconds = video.duration?;
        (
            util::duration(seconds),
            Color32::from_black_alpha(210),
            true,
        )
    };
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text, theme::semibold(12.0), Color32::WHITE);
    let size = galley.size() + vec2(10.0, 4.0);
    let rect = Rect::from_min_size(thumbnail.right_bottom() - size - vec2(6.0, 6.0), size);
    let radius = CornerRadius::same(RADIUS_SMALL + 1);
    painter.rect_filled(rect, radius, fill);
    if border {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, Color32::from_white_alpha(22)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(rect.min + vec2(5.0, 2.0), galley, Color32::WHITE);
    Some(rect)
}

/// The "Members only" mark in a thumbnail's lower left. The duration or LIVE
/// badge keeps the other corner; on a thumbnail too small for the label, a
/// gold star stands in so neither mark overflows or covers the other.
fn members_badge(ui: &Ui, thumbnail: Rect, duration: Option<Rect>, locale: Locale) {
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(
        tr(locale, "Members only").into_owned(),
        theme::semibold(11.0),
        MEMBERS_GOLD,
    );
    let size = galley.size() + vec2(10.0, 4.0);
    let left = thumbnail.left() + 6.0;
    let right = duration.map_or(thumbnail.right() - 6.0, |rect| rect.left() - 6.0);
    if left + size.x <= right {
        let rect = Rect::from_min_size(pos2(left, thumbnail.bottom() - size.y - 6.0), size);
        let radius = CornerRadius::same(RADIUS_SMALL + 1);
        painter.rect_filled(rect, radius, Color32::from_black_alpha(210));
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, Color32::from_white_alpha(22)),
            egui::StrokeKind::Inside,
        );
        painter.galley(rect.min + vec2(5.0, 2.0), galley, MEMBERS_GOLD);
    } else {
        compact_members_badge(ui, thumbnail);
    }
}

/// A small gold star in a thumbnail's upper left, for thumbnails too small
/// for the text mark. The lower right stays free for the duration.
fn compact_members_badge(ui: &Ui, thumbnail: Rect) {
    let center = pos2(thumbnail.left() + 9.5, thumbnail.top() + 9.5);
    let painter = ui.painter();
    painter.circle_filled(center, 5.5, Color32::from_black_alpha(210));
    let points: [Pos2; 10] = std::array::from_fn(|index| {
        let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::PI / 5.0;
        let radius = if index % 2 == 0 { 3.8 } else { 1.6 };
        center + vec2(angle.cos() * radius, angle.sin() * radius)
    });
    for index in 0..points.len() {
        painter.add(egui::Shape::convex_polygon(
            vec![center, points[index], points[(index + 1) % points.len()]],
            MEMBERS_GOLD,
            Stroke::NONE,
        ));
    }
}

/// Uses a community thumbnail only after egui has decoded and uploaded it.
pub(crate) fn video_thumbnail(ui: &Ui, state: &State, video: &Video) -> egui::Image<'static> {
    if let Some(url) = state.dearrow_thumbnail_url(video) {
        let (dearrow, status) = youtfast_app::images::remote_with_status(ui, &url);
        if matches!(status, Some(Ok(_)))
            && matches!(
                dearrow.load_for_size(ui.ctx(), egui::Vec2::ZERO),
                Ok(egui::load::TexturePoll::Ready { .. })
            )
        {
            return dearrow;
        }
    }
    const HEAD: &str = "https://i.ytimg.com/vi/";
    const TAIL: &str = "/mqdefault.jpg";
    let mut stack = [0u8; 96];
    let needed = HEAD.len() + video.id.len() + TAIL.len();
    if needed <= stack.len() {
        stack[..HEAD.len()].copy_from_slice(HEAD.as_bytes());
        let mid = HEAD.len() + video.id.len();
        stack[HEAD.len()..mid].copy_from_slice(video.id.as_bytes());
        stack[mid..needed].copy_from_slice(TAIL.as_bytes());
        if let Ok(url) = std::str::from_utf8(&stack[..needed]) {
            return youtfast_app::images::remote(ui, url);
        }
    }
    youtfast_app::images::remote(ui, &video.thumbnail())
}

/// The thumbnail, rounded, with its corner badge, and the part watched
/// (0..1) as YouTube's red bar along its bottom edge.
pub(crate) fn thumbnail(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    rect: Rect,
    watched: Option<f32>,
    locale: Locale,
) {
    let palette = &state.palette;
    if !ui.is_rect_visible(rect) {
        return;
    }
    LAST_THUMBNAIL.set(rect);
    let thumb_r = style_spec(ui).thumb_radius;
    let radius = CornerRadius::same(thumb_r);
    ui.painter().rect_filled(rect, radius, palette.surface);
    let mut image = video_thumbnail(ui, state, video).fit_to_exact_size(rect.size());
    if crate::tablet::on(ui.ctx()) {
        let ready = matches!(
            image.load_for_size(ui.ctx(), rect.size()),
            Ok(egui::load::TexturePoll::Ready { .. })
        );
        let part = crate::motion::arrival(ui.ctx(), Id::new(&video.id), ready);
        if ready && part < 1.0 {
            image = image.tint(Color32::WHITE.gamma_multiply(part));
        }
    }
    image.corner_radius(radius).paint_at(ui, rect);
    let hairline = thumbnail_hairline(palette);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, hairline),
        egui::StrokeKind::Inside,
    );
    let duration = badge(ui, rect, video, palette, locale);
    if video.is_members_only() {
        members_badge(ui, rect, duration, locale);
    }
    if let Some(watched) = watched.filter(|fraction| *fraction > 0.0) {
        let track = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 4.0), rect.right_bottom());
        ui.painter().rect_filled(
            track,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: thumb_r,
                se: thumb_r,
            },
            Color32::from_black_alpha(165),
        );
        let fraction = watched.clamp(0.0, 1.0);
        let played = Rect::from_min_size(track.min, vec2(track.width() * fraction, track.height()));
        ui.painter().rect_filled(
            played,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: thumb_r,
                se: if fraction >= 0.99 { thumb_r } else { 0 },
            },
            palette.accent,
        );
    }
}

thread_local! {
    /// Hands the most recently drawn video card/row's channel and avatar hit
    /// rects directly to [`video_interactions`] without locking `ctx.data`.
    static LAST_LINK_RECTS: std::cell::Cell<(Id, Option<Rect>, Option<Rect>)> =
        const { std::cell::Cell::new((Id::NULL, None, None)) };
    /// Where the most recent thumbnail was drawn, for [`video_interactions_at`], which follows its card.
    static LAST_THUMBNAIL: std::cell::Cell<Rect> = const { std::cell::Cell::new(Rect::NOTHING) };
}

/// The last thumbnail, if it lies in the card `card`.
fn thumbnail_in(card: Rect) -> Option<Rect> {
    Some(LAST_THUMBNAIL.get()).filter(|rect| card.expand(8.0).contains_rect(*rect))
}

fn record_link_rects(id: Id, channel_rect: Option<Rect>, avatar_rect: Option<Rect>) {
    LAST_LINK_RECTS.set((id, channel_rect, avatar_rect));
}

fn take_link_rects(id: Id) -> Option<(Option<Rect>, Option<Rect>)> {
    let (cached_id, channel, avatar) = LAST_LINK_RECTS.get();
    (cached_id == id).then(|| {
        LAST_LINK_RECTS.set((Id::NULL, None, None));
        (channel, avatar)
    })
}

/// The text YouTube puts beside or under a thumbnail: the title on up to
/// two lines, the channel, then `views · age` (and the note). Drawn from
/// `at`, `width` wide. Returns the channel link rect when drawn.
#[allow(
    clippy::too_many_arguments,
    reason = "Explicit language alongside drawing geometry, identity and presentation"
)]
fn video_text(
    ui: &Ui,
    state: &State,
    video: &Video,
    note: Option<&str>,
    at: Pos2,
    width: f32,
    locale: Locale,
) -> Option<Rect> {
    let palette = &state.palette;
    let painter = ui.painter();
    let lines = |text: &str, font: FontId, color: Color32, rows: usize| {
        let mut job = LayoutJob::default();
        job.append(text, 0.0, egui::TextFormat::simple(font, color));
        job.wrap.max_width = width;
        job.wrap.max_rows = rows;
        job.wrap.overflow_character = Some('…');
        painter.layout_job(job)
    };
    let mut y = at.y;
    let title = lines(
        state.display_title(video),
        theme::semibold(14.0),
        palette.text,
        2,
    );
    y += title.rect.height() + 5.0;
    painter.galley(at, title, palette.text);
    let mut channel_rect = None;
    if let Some(channel) = video.channel.as_deref().filter(|name| !name.is_empty()) {
        let galley = lines(channel, theme::regular(13.0), palette.secondary, 1);
        let height = galley.rect.height();
        if video.channel_id.is_some() {
            channel_rect = Some(Rect::from_min_size(
                pos2(at.x, y),
                vec2(galley.size().x, height),
            ));
        }
        painter.galley(pos2(at.x, y), galley, palette.secondary);
        y += height + 2.0;
    }
    let mut rest = meta(video, locale);
    if let Some(note) = note.filter(|note| !note.is_empty()) {
        if !rest.is_empty() {
            rest.push_str(" · ");
        }
        rest.push_str(note);
    }
    if !rest.is_empty() {
        let galley = lines(&rest, theme::regular(13.0), palette.secondary, 1);
        painter.galley(pos2(at.x, y), galley, palette.secondary);
    }
    channel_rect
}

/// The part of `video` watched (0..1), from its resume position.
pub fn watched(state: &State, video: &Video) -> Option<f32> {
    video
        .duration
        .and_then(|duration| {
            state
                .resume_position(&video.id)
                .map(|left| left / duration)
        })
        .map(|fraction| fraction as f32)
}

/// A video as a list row, the way YouTube's Up next column draws it: a
/// 168x94 thumbnail, the title on up to two lines, the channel, then
/// `views · age` and the note when there is one. `watched` is the part
/// watched (0..1). `selected` marks the keyboard's cursor.
pub fn video_row(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    note: Option<&str>,
    watched: Option<f32>,
    selected: bool,
    locale: Locale,
) -> Response {
    video_row_sized(
        ui,
        state,
        video,
        note,
        watched,
        selected,
        vec2(168.0, 94.0),
        locale,
    )
}

/// [`video_row`] with a larger thumbnail, as search results show them.
pub fn video_row_large(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    watched: Option<f32>,
    selected: bool,
    locale: Locale,
) -> Response {
    // Up to 360x202, and never more than half the row.
    let width = (ui.available_width() / 2.0).clamp(168.0, 360.0);
    let thumb = vec2(width, width * 9.0 / 16.0);
    video_row_sized(ui, state, video, None, watched, selected, thumb, locale)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Explicit language alongside thumbnail geometry and row presentation"
)]
fn video_row_sized(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    note: Option<&str>,
    watched: Option<f32>,
    selected: bool,
    thumb: egui::Vec2,
    locale: Locale,
) -> Response {
    let palette = &state.palette;
    let pad = 6.0;
    let (rect, mut response) = ui.allocate_exact_size(
        vec2(ui.available_width(), thumb.y + 2.0 * pad),
        Sense::click(),
    );
    if !ui.is_rect_visible(rect) {
        return response;
    }
    crate::motion::name(ui, Id::new(&video.id), rect.min);
    let spec = style_spec(ui);
    row_fill_radius(
        ui,
        palette,
        rect,
        &response,
        selected,
        CornerRadius::same(spec.card_radius),
    );
    let hover = hover_fade(ui, &response);
    let lift = vec2(0.0, -spec.hover_lift * hover);
    let thumb_rect = Rect::from_min_size(rect.min + vec2(pad, pad) + lift, thumb);
    thumbnail(ui, state, video, thumb_rect, watched, locale);
    let text_x = thumb_rect.right() + 12.0;
    let width = (rect.right() - text_x - pad - 34.0).max(20.0);
    let channel_rect = video_text(
        ui,
        state,
        video,
        note,
        pos2(text_x, thumb_rect.top() + 2.0),
        width,
        locale,
    );
    record_link_rects(response.id, channel_rect, None);
    if state.dearrow_replacement_title(video).is_some() && !video.title.is_empty() {
        response = response.on_hover_text(trf(
            locale,
            "Original title: {title}",
            &[("title", &video.title)],
        ));
    }
    response
}

pub fn video_card_height(ui: &Ui, width: f32) -> f32 {
    (width - 12.0) * 9.0 / 16.0 + 4.0 * line(ui) + 28.0
}

/// Accessible name for a video card or preview strip, including membership
/// status when marked.
pub(crate) fn video_accessible_label(state: &State, video: &Video, locale: Locale) -> String {
    let title = state.display_title(video);
    if !video.is_members_only() {
        return title.to_owned();
    }
    let badge = tr(locale, "Members only");
    if title.is_empty() {
        badge.into_owned()
    } else {
        format!("{title} — {badge}")
    }
}

/// A video as a card in a grid, the way YouTube's home draws it: the
/// thumbnail across the card's width, the text under it. `width` is the
/// card's.
pub fn video_card(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    watched: Option<f32>,
    selected: bool,
    width: f32,
    locale: Locale,
) -> Response {
    let palette = &state.palette;
    let pad = 6.0;
    let thumb = vec2(width - 2.0 * pad, (width - 2.0 * pad) * 9.0 / 16.0);
    // Room for two title lines, the channel and the meta line.
    let text = 2.0 * line(ui) + 2.0 * line(ui) + 10.0;
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(width, thumb.y + text + 3.0 * pad), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    crate::motion::name(ui, Id::new(&video.id), rect.min);
    let spec = style_spec(ui);
    row_fill_radius(
        ui,
        palette,
        rect,
        &response,
        selected,
        CornerRadius::same(spec.card_radius),
    );
    let hover = hover_fade(ui, &response);
    let lift = vec2(0.0, -spec.hover_lift * hover);
    let thumb_rect = Rect::from_min_size(rect.min + vec2(pad, pad) + lift, thumb);
    thumbnail(ui, state, video, thumb_rect, watched, locale);
    let avatar_rect = Rect::from_min_size(
        pos2(thumb_rect.left(), thumb_rect.bottom() + 10.0),
        vec2(36.0, 36.0),
    );
    avatar(
        ui,
        palette,
        video.channel_avatar.as_deref(),
        video.channel.as_deref().unwrap_or(""),
        avatar_rect,
    );
    let channel_rect = video_text(
        ui,
        state,
        video,
        None,
        pos2(thumb_rect.left() + 46.0, thumb_rect.bottom() + 10.0),
        (thumb.x - 78.0).max(20.0),
        locale,
    );
    record_link_rects(
        response.id,
        channel_rect,
        video.channel_id.is_some().then_some(avatar_rect),
    );
    if state.dearrow_replacement_title(video).is_some() && !video.title.is_empty() {
        response = response.on_hover_text(trf(
            locale,
            "Original title: {title}",
            &[("title", &video.title)],
        ));
    }
    response
}

pub(crate) fn thumbnail_hairline(palette: &Palette) -> Color32 {
    if palette.dark {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_black_alpha(16)
    }
}

/// The uv rect that crops a 16:9 thumbnail (`/mqdefault.jpg`) to 9:16, centered.
pub fn short_uv() -> Rect {
    // A 16:9 source's width fraction for 9:16 tall is (9/16) / (16/9) = 81/256.
    let width = (9.0 / 16.0) / (16.0 / 9.0);
    let left = (1.0 - width) / 2.0;
    Rect::from_min_max(pos2(left, 0.0), pos2(left + width, 1.0))
}

/// "1.2M views · 2 days ago", or "Live now".
pub(crate) fn meta(video: &Video, locale: Locale) -> String {
    if video.live {
        return tr(locale, "Live now").into_owned();
    }
    let mut meta = String::new();
    if let Some(count) = video.views {
        meta.push_str(&util::views(count, locale));
    }
    let published = video.published.as_deref().map(std::borrow::Cow::Borrowed);
    let published = published.or_else(|| {
        video
            .published_at
            .map(|at| std::borrow::Cow::Owned(util::ago(at, util::now(), locale)))
    });
    if let Some(published) = published {
        if video.views.is_some() {
            meta.push_str(" · ");
        }
        meta.push_str(&published);
    }
    meta
}

#[cfg(test)]
mod tests;
