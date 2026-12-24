//! The like/dislike pill and the action row under the video.

use crate::motion::{Change, Mark};

use super::menus::{download_menu, save_menu, share_menu};
use super::{
    Action, Color32, CornerRadius, Fetch, Icon, Locale, Palette, Rating, Rect, Response, RichText,
    Sense, State, Status, Stroke, Ui, Video, pos2, theme, tr, util, vec2,
};

/// The rating, Share and Save, in that order as read;
/// `right_to_left` when the caller's layout runs that way.
pub(super) fn video_actions(
    ui: &mut Ui,
    state: &State,
    watching: &Video,
    status: Option<&Status>,
    right_to_left: bool,
    actions: &mut Vec<Action>,
) {
    if right_to_left {
        download_menu(ui, state, watching, actions);
        save_menu(ui, state, watching, actions);
        share_menu(ui, state, watching, status, actions);
        rating_buttons(ui, state, actions);
    } else {
        rating_buttons(ui, state, actions);
        share_menu(ui, state, watching, status, actions);
        save_menu(ui, state, watching, actions);
        download_menu(ui, state, watching, actions);
    }
}

/// One pill as on YouTube: like (with the count) and dislike, a thin rule
/// between them. The account's rating fills its half; a click on it takes
/// it back. The count moves with the rating given here. Without an
/// account the pill only shows the count.
pub(super) fn rating_buttons(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let palette = &state.palette;
    let rating = state.rating.ready().copied();
    let likes = state
        .details
        .ready()
        .and_then(|details| details.likes)
        .map(|likes| {
            let now = i64::from(rating == Some(Rating::Like));
            let before = i64::from(state.rating_base == Rating::Like);
            (i64::from(likes) + now - before).max(0) as u64
        });
    let enabled = state.signed_in()
        && rating.is_some()
        && state
            .watching
            .as_ref()
            .is_some_and(|video| !state.rating_pending.contains(&video.id));
    let hint = if !state.signed_in() {
        tr(locale, "Sign in to rate videos")
    } else if matches!(state.rating, Fetch::Failed(_)) {
        tr(locale, "Your rating could not be read")
    } else {
        std::borrow::Cow::Borrowed("")
    };
    let liked = rating == Some(Rating::Like);
    let disliked = rating == Some(Rating::Dislike);
    // Only what a finger switches on swells, not a rating that arrives.
    let video = state.watching.as_ref().map(|video| &video.id);
    let swell = |name: &str, on: bool| {
        if !state.tablet.on {
            return 1.0;
        }
        let id = egui::Id::new((name, video, rating.is_some()));
        crate::motion::pop(ui.ctx(), id, on)
    };
    let swell = (
        swell("tablet-like", liked),
        swell("tablet-dislike", disliked),
    );
    let (like, dislike) = rating_pill(
        ui,
        palette,
        likes.map(util::compact),
        liked,
        disliked,
        enabled,
        swell,
    );
    // Disabled halves only hover, with the reason as their hint.
    let hover = |response: Response, on_text: &str, off_text: &str, on: bool| {
        if enabled {
            response.on_hover_text(if on { on_text } else { off_text })
        } else if hint.is_empty() {
            response
        } else {
            response.on_hover_text(&*hint)
        }
    };
    if hover(
        like,
        &tr(locale, "Liked"),
        &tr(locale, "I like this"),
        liked,
    )
    .clicked()
    {
        actions.push(Action::Rate(if liked {
            Rating::None
        } else {
            Rating::Like
        }));
    }
    if hover(
        dislike,
        &tr(locale, "Disliked"),
        &tr(locale, "I dislike this"),
        disliked,
    )
    .clicked()
    {
        actions.push(Action::Rate(if disliked {
            Rating::None
        } else {
            Rating::Dislike
        }));
    }
}

/// Draws the rating pill: a rounded `surface` pill split in a like half
/// (thumb and count) and a dislike half, each with its own hover and its
/// own click; the given rating's half is filled `surface_active` with a
/// bold count. Returns the two halves' responses.
pub(super) fn rating_pill(
    ui: &mut Ui,
    palette: &Palette,
    count: Option<String>,
    liked: bool,
    disliked: bool,
    enabled: bool,
    swell: (f32, f32),
) -> (Response, Response) {
    let height = crate::tablet::target(ui.ctx(), 34.0);
    let icon = 18.0;
    let pad = 14.0;
    let font = if liked {
        theme::semibold(14.0)
    } else {
        theme::medium(14.0)
    };
    let galley = count.map(|count| ui.painter().layout_no_wrap(count, font, palette.text));
    let like_width =
        pad + icon + galley.as_ref().map_or(0.0, |galley| 6.0 + galley.size().x) + 12.0;
    let dislike_width = 12.0 + icon + pad;
    let (rect, _) = ui.allocate_exact_size(
        vec2(like_width + 1.0 + dislike_width, height),
        Sense::hover(),
    );
    let like_rect = Rect::from_min_size(rect.min, vec2(like_width, height));
    let dislike_rect = Rect::from_min_max(pos2(rect.right() - dislike_width, rect.top()), rect.max);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let cursor = if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    };
    let like = ui
        .interact(like_rect, ui.id().with("like"), sense)
        .on_hover_cursor(cursor);
    let dislike = ui
        .interact(dislike_rect, ui.id().with("dislike"), sense)
        .on_hover_cursor(cursor);
    let radius = (height / 2.0) as u8;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(radius), palette.surface);
    let half = |response: &Response, on: bool, corners: CornerRadius| {
        let fill = if on {
            Some(palette.surface_active)
        } else if enabled && response.hovered() {
            Some(palette.surface_hover)
        } else {
            None
        };
        if let Some(fill) = fill {
            painter.rect_filled(response.rect, corners, fill);
        }
    };
    half(
        &like,
        liked,
        CornerRadius {
            nw: radius,
            sw: radius,
            ne: 0,
            se: 0,
        },
    );
    half(
        &dislike,
        disliked,
        CornerRadius {
            nw: 0,
            sw: 0,
            ne: radius,
            se: radius,
        },
    );
    painter.vline(
        like_rect.right() + 0.5,
        (rect.top() + 8.0)..=(rect.bottom() - 8.0),
        Stroke::new(1.0, palette.outline),
    );
    let tint = if enabled {
        palette.text
    } else {
        palette.secondary
    };
    let icon_rect = |left: f32| {
        Rect::from_center_size(pos2(left + icon / 2.0, rect.center().y), vec2(icon, icon))
    };
    // The picture keeps its size and only what is painted grows, so that no other one is made.
    let thumb = |picture: Icon, rect: Rect, swell: f32| {
        let mark = Mark::new(ui);
        picture.image(tint, icon).paint_at(ui, rect);
        mark.change(ui.ctx(), &Change::sized(rect.center(), swell));
    };
    thumb(Icon::ThumbsUp, icon_rect(like_rect.left() + pad), swell.0);
    if let Some(galley) = galley {
        let pos = pos2(
            like_rect.left() + pad + icon + 6.0,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(pos, galley, tint);
    }
    let down = icon_rect(dislike_rect.left() + 12.0);
    thumb(Icon::ThumbsDown, down, swell.1);
    (like, dislike)
}

/// A plain clickable label (YouTube's "more" and "Show less").
pub(super) fn text_link(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) -> Response {
    let mark = Mark::new(ui);
    let response = ui.add(
        egui::Label::new(RichText::new(text).font(font).color(color))
            .sense(Sense::click())
            .selectable(false),
    );
    if crate::tablet::on(ui.ctx()) && response.is_pointer_button_down_on() {
        mark.change(ui.ctx(), &Change::fade(0.55));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
