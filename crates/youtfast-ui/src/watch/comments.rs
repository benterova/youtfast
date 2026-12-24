//! The comment list, its rows and replies.

use super::actions::text_link;
use super::{
    Action, Channel, CommentRow, Fetch, Heights, Icon, Locale, Rect, RichText, Sense, State, Ui,
    results, theme, tr, trf, util, vec2, widgets,
};

/// The comments section: one [`comment_row`] each, then the next page's
/// "Load more".
pub(super) fn comments(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let Fetch::Ready(details) = &state.details else {
        return;
    };
    if details.comments_token.is_none() && details.comment_count.is_none() {
        return;
    }
    // The tablet's panel has its own heading.
    if state.tablet.on {
        comment_list(ui, state, actions);
        return;
    }
    ui.add_space(24.0);
    let count = details
        .comment_count
        .map(|count| count as usize)
        .or_else(|| state.comments.ready().map(|rows| rows.len()));
    let title = match count {
        Some(1) => tr(locale, "1 comment").into_owned(),
        Some(count) => trf(
            locale,
            "{count} comments",
            &[("count", &util::thousands(count as u64))],
        ),
        None => tr(locale, "Comments").into_owned(),
    };
    widgets::section(ui, &state.palette, &title, None, |ui| {
        comment_list(ui, state, actions);
    });
}

fn comment_list(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    match &state.comments {
        Fetch::Idle => {}
        Fetch::Loading => widgets::loading(ui, &state.palette, "comments", locale),
        Fetch::Failed(error) => results::failed(ui, state, error, actions),
        Fetch::Ready(rows) => {
            if rows.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(tr(locale, "No comments yet"))
                            .font(theme::semibold(16.0))
                            .color(state.palette.text),
                    );
                    ui.label(
                        RichText::new(tr(locale, "Nobody has commented on this video."))
                            .font(theme::regular(14.0))
                            .color(state.palette.secondary),
                    );
                });
            }
            ui.add_space(8.0);
            let heights = Heights::for_pass(ui.ctx());
            comment_rows(ui, state, rows, 40.0, &heights, actions);
            // The tail row: the page on its way, a failed page's
            // retry, or the button.
            match &state.comments_more {
                Fetch::Loading => widgets::loading(ui, &state.palette, "comments", locale),
                Fetch::Failed(error) => {
                    ui.label(
                        RichText::new(youtfast_i18n::message(locale, error))
                            .font(theme::regular(14.0))
                            .color(state.palette.red),
                    );
                    if crate::youtube_pause::request_button(ui, state, "Retry") {
                        actions.push(Action::LoadMoreComments);
                    }
                }
                // A finger that reaches the end gets the next page without a tap.
                _ if state.tablet.on && state.comments_next.is_some() && may_go_on(state) => {
                    let (end, _) = ui.allocate_exact_size(vec2(1.0, 1.0), Sense::hover());
                    if ui.is_rect_visible(end.expand(600.0)) {
                        actions.push(Action::LoadMoreComments);
                    }
                }
                _ => {
                    if state.comments_next.is_some()
                        && crate::youtube_pause::request_button(ui, state, "Load more")
                    {
                        actions.push(Action::LoadMoreComments);
                    }
                }
            }
        }
    }
}

/// No pause because of too many requests.
fn may_go_on(state: &State) -> bool {
    use youtfast_youtube::backoff::RequestIntent;
    state
        .youtube_requests
        .allows(RequestIntent::Background, std::time::Instant::now())
}

/// The rows a long comment shows until "Read more".
pub(super) const COMMENT_ROWS: usize = 5;

pub(super) fn comment_rows(
    ui: &mut Ui,
    state: &State,
    rows: &[CommentRow],
    avatar: f32,
    heights: &Heights,
    actions: &mut Vec<Action>,
) {
    for comment in rows {
        comment_row_cached(ui, state, comment, avatar, heights, actions);
    }
}

/// One comment as on YouTube: the author's round avatar at the left;
/// beside it `@author  3 days ago`, the text (long ones cut to a few rows),
/// then the likes, the heart and the replies' toggle, and the replies under
/// it when open. `avatar` is the avatar's side: replies draw it smaller.
#[cfg(test)]
pub(super) fn comment_row(
    ui: &mut Ui,
    state: &State,
    comment: &CommentRow,
    avatar: f32,
    actions: &mut Vec<Action>,
) {
    let heights = Heights::for_pass(ui.ctx());
    comment_row_cached(ui, state, comment, avatar, &heights, actions);
}

pub(super) fn comment_row_cached(
    ui: &mut Ui,
    state: &State,
    comment: &CommentRow,
    avatar: f32,
    heights: &Heights,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let top = ui.next_widget_position();
    let width = ui.available_width();
    let closed =
        !state.comments_open.contains(&comment.id) && !state.replies.contains_key(&comment.id);
    // One entry per comment, replaced when the width changes. Its signature
    // covers what else decides the height without hashing the whole text.
    let key = egui::Id::new(("comment-layout", comment.id.as_str()));
    /// The text is open; the replies are, and have come.
    type Shape = (bool, Option<bool>);
    let unfold = egui::Id::new(("comment-unfold", comment.id.as_str()));
    let signature = if closed {
        comment_signature(
            comment,
            state.settings.language.native_name(),
            avatar,
            ui.text_style_height(&egui::TextStyle::Body),
        )
    } else {
        0
    };
    if closed
        && let Some(height) = heights.get(key, width, signature)
        && !ui.is_rect_visible(Rect::from_min_size(top, vec2(width, height)))
    {
        ui.allocate_exact_size(vec2(width, height), Sense::hover());
        return;
    }
    // YouTube's handles already start with `@`.
    let unknown_author = tr(locale, "someone");
    let author = comment
        .author
        .as_deref()
        .unwrap_or(&unknown_author)
        .trim_start_matches('@');
    let channel = comment.author_id.as_ref().map(|id| Channel {
        id: id.clone(),
        name: author.to_owned(),
        avatar: comment.author_avatar.clone(),
    });
    let palette = &state.palette;
    ui.horizontal_top(|ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(avatar, avatar), Sense::click());
        widgets::avatar(ui, palette, comment.author_avatar.as_deref(), author, rect);
        if let Some(channel) = &channel
            && response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            actions.push(Action::OpenChannel(channel.clone()));
        }
        ui.add_space(if avatar >= 40.0 { 12.0 } else { 8.0 });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            comment_header(ui, state, comment, author, channel.as_ref(), actions);
            let mut body = |ui: &mut Ui| {
                let open = state.comments_open.contains(&comment.id);
                let collapsed = !open
                    && widgets::spans_truncated(
                        ui,
                        ui.id().with(("comment", &comment.id)),
                        &comment.text,
                        COMMENT_ROWS,
                    );
                let max_rows = collapsed.then_some(COMMENT_ROWS);
                if let Some(action) =
                    widgets::rich_text(ui, palette, &comment.text, max_rows, locale)
                {
                    actions.push(action);
                }
                if (collapsed || open)
                    && text_link(
                        ui,
                        &if collapsed {
                            tr(locale, "Read more")
                        } else {
                            tr(locale, "Show less")
                        },
                        theme::semibold(13.0),
                        palette.text,
                    )
                    .clicked()
                {
                    actions.push(Action::ToggleCommentText(comment.id.clone()));
                }
                if let Some(url) = &comment.image {
                    comment_image(ui, url, locale);
                }
                comment_footer(ui, state, comment, actions);
                if let Some(replies) = state.replies.get(&comment.id) {
                    ui.add_space(4.0);
                    reply_column(ui, state, replies, actions);
                }
            };
            if state.tablet.on {
                let replies = state.replies.get(&comment.id);
                let shape: Shape = (
                    state.comments_open.contains(&comment.id),
                    replies.map(|replies| replies.ready().is_some()),
                );
                crate::motion::unfold(ui, unfold, shape, body);
            } else {
                body(ui);
            }
        });
    });
    ui.add_space(16.0);
    if closed && !crate::motion::unfolding::<Shape>(ui.ctx(), unfold) {
        let height = (ui.next_widget_position().y - top.y - ui.spacing().item_spacing.y).max(0.0);
        heights.record(key, width, signature, height);
    }
}

/// What besides the width decides a closed comment's height: the language,
/// the sizes it is laid out with and its fields. The text counts by shape
/// (spans and characters) rather than being hashed on every frame.
pub(super) fn comment_signature(
    comment: &CommentRow,
    language: &str,
    avatar: f32,
    body: f32,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (language, avatar.to_bits(), body.to_bits()).hash(&mut hasher);
    (
        &comment.author,
        &comment.published,
        comment.pinned,
        comment.by_owner,
        comment.hearted,
        comment.likes,
        comment.replies,
        &comment.image,
    )
        .hash(&mut hasher);
    comment.text.len().hash(&mut hasher);
    for span in &comment.text {
        (std::mem::discriminant(span), span.text().len()).hash(&mut hasher);
    }
    hasher.finish()
}

/// Reserve a stable box so loading an attachment does not move the comments.
/// Only visible attachments fetch, decode or schedule animation frames.
pub(super) fn comment_image(ui: &mut Ui, url: &str, locale: Locale) {
    let size = vec2(ui.available_width().min(320.0), 200.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        youtfast_app::images::attachment(ui, url, rect, locale);
    }
}

/// `@author  3 days ago`, then "Pinned" / "By the creator" in small
/// secondary text; the author opens their channel.
pub(super) fn comment_header(
    ui: &mut Ui,
    state: &State,
    comment: &CommentRow,
    author: &str,
    channel: Option<&Channel>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    ui.horizontal(|ui| {
        let response = text_link(
            ui,
            &format!("@{author}"),
            theme::semibold(13.0),
            state.palette.text,
        );
        if let Some(channel) = channel
            && response.clicked()
        {
            actions.push(Action::OpenChannel(channel.clone()));
        }
        ui.label(
            RichText::new(&comment.published)
                .font(theme::regular(12.0))
                .color(state.palette.secondary),
        );
    });
    match (comment.pinned, comment.by_owner) {
        (false, false) => {}
        (true, false) => {
            ui.label(
                RichText::new(tr(locale, "Pinned"))
                    .font(theme::regular(12.0))
                    .color(state.palette.secondary),
            );
        }
        (false, true) => {
            ui.label(
                RichText::new(tr(locale, "By the creator"))
                    .font(theme::regular(12.0))
                    .color(state.palette.secondary),
            );
        }
        (true, true) => {
            let text = format!(
                "{} · {}",
                tr(locale, "Pinned"),
                tr(locale, "By the creator")
            );
            ui.label(
                RichText::new(text)
                    .font(theme::regular(12.0))
                    .color(state.palette.secondary),
            );
        }
    }
}

/// Under the text: the likes, the creator's heart and the replies'
/// toggle.
pub(super) fn comment_footer(
    ui: &mut Ui,
    state: &State,
    comment: &CommentRow,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let likes = comment.likes.filter(|likes| *likes > 0);
    if likes.is_none() && !comment.hearted && comment.replies == 0 {
        return;
    }
    ui.horizontal(|ui| {
        if let Some(likes) = likes {
            ui.add(Icon::ThumbsUp.image(state.palette.secondary, 14.0));
            ui.label(
                RichText::new(util::compact(u64::from(likes)))
                    .font(theme::regular(12.0))
                    .color(state.palette.secondary),
            );
        }
        if comment.hearted {
            ui.label(
                RichText::new("♥")
                    .font(theme::regular(13.0))
                    .color(state.palette.red),
            )
            .on_hover_text(tr(locale, "Hearted by the creator"));
        }
        if comment.replies > 0 {
            let open = state.replies.contains_key(&comment.id);
            let label = if open {
                tr(locale, "Hide replies").into_owned()
            } else if comment.replies == 1 {
                tr(locale, "1 reply").into_owned()
            } else {
                trf(
                    locale,
                    "{count} replies",
                    &[("count", &comment.replies.to_string())],
                )
            };
            ui.add_space(8.0);
            let icon = if open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            };
            let toggle = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add(icon.image(state.palette.blue, 16.0));
                    ui.label(
                        RichText::new(label)
                            .font(theme::semibold(13.0))
                            .color(state.palette.blue),
                    );
                })
                .response;
            if ui
                .interact(
                    toggle.rect,
                    ui.id().with(("replies", &comment.id)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                actions.push(Action::ToggleReplies(comment.id.clone()));
            }
        }
    });
}

/// The replies, in the comment's text column under its footer. Laid out in
/// the parent's flow (horizontal_top, a gap, then a vertical): a child with
/// an unbounded height made egui's alignment NaN under the loading line.
pub(super) fn reply_column(
    ui: &mut Ui,
    state: &State,
    replies: &Fetch<Vec<CommentRow>>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    ui.horizontal_top(|ui| {
        ui.add_space(4.0);
        ui.vertical(|ui| match replies {
            Fetch::Idle | Fetch::Loading => widgets::loading(ui, &state.palette, "replies", locale),
            Fetch::Failed(error) => results::failed(ui, state, error, actions),
            Fetch::Ready(rows) => {
                let heights = Heights::for_pass(ui.ctx());
                comment_rows(ui, state, rows, 24.0, &heights, actions);
            }
        });
    });
}
