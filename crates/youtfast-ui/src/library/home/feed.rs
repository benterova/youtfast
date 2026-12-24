//! Home's subscription feed: the day-grouped grid of cards under the chips and Shorts.

use egui::Ui;
use youtfast_i18n::gettext as tr;

use super::recommendations::for_you;
use super::shorts::shorts_shelf;
use super::{feed_card, feed_chips};
use crate::library::CARD_WIDTH;
use crate::{notifications, results, widgets};
use youtfast_app::{Action, State};
use youtfast_core::model::{FeedFilter, Listing};

/// The feed as YouTube's grid of cards, day-grouped, capped at
/// `feed_shown`, under the chips and the shorts shelf; the last card in
/// view asks for more.
pub(crate) fn feed_grid(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    if state.feed_filter == FeedFilter::ForYou {
        for_you(ui, state, actions);
        return;
    }
    if !matches!(state.feed, Listing::Ready(ref videos) if !videos.is_empty()) {
        shorts_shelf(ui, state, actions);
    }
    match &state.feed {
        Listing::Idle => {}
        Listing::Loading => results::loading(ui, state, "feed"),
        Listing::Failed(error) => results::failed(ui, state, error, actions),
        Listing::Ready(videos) if videos.is_empty() => results::nothing(
            ui,
            state,
            tr(locale, "Nothing from your subscriptions yet").as_ref(),
        ),
        Listing::Ready(_) => {
            let videos = state.visible_feed();
            feed_chips(ui, state, !videos.is_empty(), actions);
            if !videos.is_empty() {
                results::selection_bar(ui, state, actions);
            }
            let today = youtfast_core::util::Today::at(youtfast_core::util::now());
            let buckets: Vec<_> = videos
                .iter()
                .map(|video| today.bucket(video.published_at))
                .collect();
            let id = ui.make_persistent_id(egui::IdSalt::new("feed"));
            let area = egui::ScrollArea::vertical()
                .id_salt("feed")
                .auto_shrink(false);
            youtfast_app::touch::axis::show(ui, id, egui::Vec2b::new(false, true), area, |ui| {
                shorts_shelf(ui, state, actions);
                if videos.is_empty() {
                    results::nothing(
                        ui,
                        state,
                        tr(locale, "No video matches this filter").as_ref(),
                    );
                }
                let gap = 16.0;
                let (columns, width) =
                    widgets::grid_columns(ui.available_width(), CARD_WIDTH, gap, 5);
                let mut groups = Vec::new();
                // Runs of the same day, each a heading and its rows of
                // cards.
                let mut start = 0;
                while start < videos.len() {
                    groups.push(start);
                    let day = buckets[start];
                    let end = buckets[start..]
                        .iter()
                        .position(|bucket| *bucket != day)
                        .map_or(videos.len(), |offset| start + offset);
                    // The account's feed carries no dates: no heading.
                    let heading = notifications::capitalized(day, locale);
                    widgets::section(ui, &state.palette, &heading, None, |ui| {
                        let selected = (state.cursor_moved && (start..end).contains(&state.cursor))
                            .then(|| (state.cursor - start) / columns);
                        results::virtual_rows(
                            ui,
                            widgets::video_card_height(ui, width) + gap,
                            (end - start).div_ceil(columns),
                            selected,
                            |ui, row| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for index in (start + row * columns)
                                        ..(start + (row + 1) * columns).min(end)
                                    {
                                        feed_card(ui, state, &videos, index, width, actions);
                                    }
                                });
                                ui.add_space(gap);
                            },
                        );
                    });
                    ui.add_space(8.0);
                    start = end;
                }
                results::grid(ui, state, columns, groups);
                if state.feed_shown < state.feed.items().len() {
                    if widgets::button(
                        ui,
                        &state.palette,
                        &tr(locale, "Load more"),
                        widgets::ButtonStyle::Normal,
                    )
                    .clicked()
                    {
                        actions.push(Action::LoadMore);
                    }
                } else {
                    widgets::more_row(
                        ui,
                        state,
                        &state.feed_more_state,
                        state.feed_more.is_some(),
                        actions,
                    );
                }
            });
        }
    }
}
