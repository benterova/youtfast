//! The video pane, the details under it, the description and chapters.

use super::actions::{text_link, video_actions};
use super::comments::comments;
use super::{
    Action, Align, Channel, Fetch, Layout, Locale, Mode, Rect, RichText, Sense, State, Status, Ui,
    Video, VideoSurface, player, theme, tr, trf, util, vec2, widgets,
};

/// The video, `size` large, centred in the column with its controls over it.
/// Theater mode passes the whole content width and lets mpv letterbox the
/// picture inside it.
pub(super) fn video_pane(
    ui: &mut Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    size: egui::Vec2,
    actions: &mut Vec<Action>,
) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
    let rect = Rect::from_center_size(row.center(), size);
    player::player(ui, rect, state, status, surface, Mode::Page, actions);
    ui.add_space(16.0);
    rect.bottom() <= ui.clip_rect().top()
}

/// Under the video, as on YouTube: the title, the channel's line with the
/// actions, the description, chapters and comments.
pub(super) fn about_video(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    details(ui, state, watching, status, actions);
    comments(ui, state, actions);
}

/// [`about_video`] without the comments.
pub(super) fn details(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let palette = state.palette;
    // A video opened from a link has no title until mpv reads it.
    let loading = tr(locale, "Loading…");
    let original_title = Some(watching.title.as_str())
        .filter(|title| !title.is_empty())
        .or_else(|| status.and_then(|status| status.title.as_deref()))
        .unwrap_or(&loading);
    let dearrow_title = state.dearrow_title_by_id(&watching.id);
    let display_title = dearrow_title.unwrap_or(original_title);
    let title_response = ui.label(
        RichText::new(display_title)
            .font(theme::bold(20.0))
            .color(palette.text),
    );
    if let Some(dearrow) = dearrow_title
        && dearrow != original_title
        && original_title != loading.as_ref()
    {
        title_response.on_hover_text(trf(
            locale,
            "Original title: {title}",
            &[("title", original_title)],
        ));
    }
    let members_only = state
        .details
        .ready()
        .and_then(|details| details.members_only)
        .unwrap_or_else(|| watching.is_members_only());
    if members_only {
        ui.add_space(6.0);
        widgets::label_pill(
            ui,
            &palette,
            &tr(locale, "Members only"),
            widgets::MEMBERS_GOLD,
        );
    }
    ui.add_space(12.0);
    channel_line(ui, state, watching, status, actions);
    ui.add_space(16.0);
    if !state.tablet.on {
        more_details(ui, state, watching, status, actions);
        return;
    }
    let shape = (state.description_open, state.details.ready().is_some());
    let id = egui::Id::new(("tablet-details", &watching.id));
    crate::motion::unfold(ui, id, shape, |ui| {
        more_details(ui, state, watching, status, actions);
    });
}

/// The description and what comes with it.
fn more_details(
    ui: &mut Ui,
    state: &mut State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    description(ui, state, watching, actions);
    // On the tablet these open with the description, as on YouTube.
    if state.tablet.on && !state.description_open && has_description(state) {
        return;
    }
    crate::extras::transcript(ui, state, status, actions);
    chapters(ui, state, status, actions);
}

/// YouTube's line under the title: the channel's round avatar, name and
/// subscribers with the Subscribe pill, then the rating, Share and Save at
/// the right. Filled from the watch page's details when they arrive; the
/// spinner or the error until then.
pub(super) fn channel_line(
    ui: &mut Ui,
    state: &State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let palette = &state.palette;
    let details = state.details.ready();
    let channel = match details {
        Some(details) => Some(Channel {
            id: details.channel.id.clone(),
            name: details.channel.name.clone(),
            avatar: details.channel.avatar.clone(),
        }),
        None => watching.channel_id.clone().map(|id| Channel {
            id,
            name: watching.channel.clone().unwrap_or_default(),
            avatar: None,
        }),
    };
    let avatar = 40.0;
    let mut wrapped = false;
    ui.horizontal(|ui| {
        let name = channel
            .as_ref()
            .map(|channel| channel.name.clone())
            .or_else(|| watching.channel.clone())
            .unwrap_or_default();
        let (rect, response) = ui.allocate_exact_size(vec2(avatar, avatar), Sense::click());
        widgets::avatar(
            ui,
            palette,
            channel
                .as_ref()
                .and_then(|channel| channel.avatar.as_deref()),
            &name,
            rect,
        );
        if let Some(channel) = &channel
            && response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            actions.push(Action::OpenChannel(channel.clone()));
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if text_link(ui, &name, theme::semibold(15.0), palette.text).clicked()
                && let Some(channel) = &channel
            {
                actions.push(Action::OpenChannel(channel.clone()));
            }
            match &state.details {
                Fetch::Ready(details) => {
                    if let Some(count) = details.subscribers {
                        ui.label(
                            RichText::new(trf(
                                locale,
                                "{count} subscribers",
                                &[("count", &util::compact(count))],
                            ))
                            .font(theme::regular(13.0))
                            .color(palette.secondary),
                        );
                    }
                }
                Fetch::Failed(_) => {}
                _ => widgets::spinner(ui, 13.0),
            }
        });
        ui.add_space(8.0);
        if let Some(channel) = &channel {
            widgets::subscribe(ui, state, channel, widgets::ButtonStyle::Primary, actions);
        }
        // The actions sit at the right while they fit; under it otherwise.
        let needed = 360.0;
        if ui.available_width() >= needed {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                video_actions(ui, state, watching, status, true, actions);
            });
        } else {
            wrapped = true;
        }
    });
    if wrapped {
        ui.horizontal(|ui| video_actions(ui, state, watching, status, false, actions));
    }
    if let Fetch::Failed(error) = &state.details {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(youtfast_i18n::message(locale, error))
                    .font(theme::regular(14.0))
                    .color(palette.red),
            );
            if crate::youtube_pause::request_button(ui, state, "Retry") {
                actions.push(Action::Refresh);
            }
        });
    }
}

fn has_description(state: &State) -> bool {
    let details = state.details.ready();
    details.is_some_and(|details| !details.description.is_empty())
}

/// The description card, YouTube's grey box: `views · published` on its
/// first line, then the text collapsed to three rows with "more".
/// Expanded, the counts are exact and the date is added.
pub(super) fn description(ui: &mut Ui, state: &State, watching: &Video, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let details = state.details.ready();
    let open = state.description_open;
    let views = details.map(|details| details.views).or(watching.views);
    // A live stream's count is of the people watching it now.
    let live = watching.live;
    let views = views.map(|views| {
        if live {
            trf(
                locale,
                "{count} watching now",
                &[("count", &util::thousands(views))],
            )
        } else if open {
            trf(
                locale,
                "{count} views",
                &[("count", &util::thousands(views))],
            )
        } else {
            util::views(views, locale)
        }
    });
    let published = match details {
        Some(details) => match (&details.published, &details.published_date) {
            (Some(ago), Some(date)) if open => Some(format!("{ago} ({date})")),
            (Some(ago), _) => Some(ago.clone()),
            (None, date) => date.clone(),
        },
        None => watching.published.clone(),
    };
    let head = [views, published]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let spans = details.map(|details| details.description.as_slice());
    if head.is_empty() && spans.is_none_or(|spans| spans.is_empty()) {
        return;
    }
    // For a finger the whole closed card opens, and its first line says so: one line of text is enough then.
    let tablet = state.tablet.on;
    let rows = if tablet { 1 } else { 3 };
    let card = ui.scope(|ui| {
        widgets::card(ui, &state.palette, |ui| {
            if tablet && !open {
                // The card is the button, so the line needs no height of one.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal(|ui| {
                    let bold = |text: &str| {
                        RichText::new(text)
                            .font(theme::semibold(14.0))
                            .color(state.palette.text)
                    };
                    ui.label(bold(&head));
                    ui.label(bold(&tr(locale, "...more")));
                });
            } else if !head.is_empty() {
                ui.label(
                    RichText::new(head)
                        .font(theme::semibold(14.0))
                        .color(state.palette.text),
                );
            }
            if state.offline_details {
                ui.label(
                    RichText::new(tr(locale, "Offline: showing saved details").as_ref())
                        .font(theme::regular(12.5))
                        .color(state.palette.secondary),
                );
                ui.add_space(4.0);
            }
            let Some(spans) = spans.filter(|spans| !spans.is_empty()) else {
                return;
            };
            let collapsed =
                !open && widgets::spans_truncated(ui, ui.id().with("description"), spans, rows);
            let max_rows = if collapsed { Some(rows) } else { None };
            if let Some(action) = widgets::rich_text(ui, &state.palette, spans, max_rows, locale) {
                actions.push(action);
            }
            if open || (collapsed && !tablet) {
                let label = if collapsed {
                    tr(locale, "...more")
                } else {
                    tr(locale, "Show less")
                };
                if text_link(ui, &label, theme::semibold(14.0), state.palette.text).clicked() {
                    actions.push(Action::ToggleDescription);
                }
            }
        })
    });
    if tablet && !open {
        let id = ui.id().with("open-description");
        let response = ui.interact(card.response.rect, id, Sense::click());
        let pressed = widgets::press_fade(ui, &response);
        if pressed > 0.0 {
            let shade = state.palette.text.gamma_multiply(0.07 * pressed);
            ui.painter().rect_filled(response.rect, 12.0, shade);
        }
        if response.clicked() {
            actions.push(Action::ToggleDescription);
        }
    }
}

/// The chapters section: `00:00  Intro` rows, the current one selected.
pub(super) fn chapters(
    ui: &mut Ui,
    state: &State,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let Fetch::Ready(details) = &state.details else {
        return;
    };
    if details.chapters.is_empty() {
        return;
    }
    let position = status.map(|status| status.position).unwrap_or(0.0);
    // The chapter the playhead is in: the last one that has started.
    let current = details
        .chapters
        .iter()
        .rposition(|chapter| f64::from(chapter.seconds) <= position);
    ui.add_space(24.0);
    widgets::section(
        ui,
        &state.palette,
        &tr(locale, "Chapters"),
        Some(details.chapters.len()),
        |ui| {
            for (index, chapter) in details.chapters.iter().enumerate() {
                let time = util::duration(f64::from(chapter.seconds));
                let parts = [
                    (time.as_str(), state.palette.secondary),
                    ("  ", state.palette.text),
                    (chapter.name.as_str(), state.palette.text),
                ];
                if widgets::row(ui, &state.palette, Some(index) == current, &parts).clicked() {
                    actions.push(Action::SeekTo {
                        seconds: f64::from(chapter.seconds),
                        exact: true,
                    });
                }
            }
        },
    );
}
