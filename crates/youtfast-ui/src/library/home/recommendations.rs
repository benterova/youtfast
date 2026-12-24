//! Home's For you tab: the recommendations grid and the panel that tunes them.

use egui::{Align, Color32, CornerRadius, Layout, RichText, Stroke, Ui, vec2};
use youtfast_i18n::gettext as tr;

use super::recommendation_fields::{
    recommendation_choice, recommendation_divider, recommendation_header_toggle,
    recommendation_hint, recommendation_subtoggle, recommendation_summary,
    recommendation_switch_row, recommendation_text_field,
};
use super::{feed_card, feed_chips};
use crate::library::CARD_WIDTH;
use crate::{results, widgets};
use youtfast_app::{Action, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, RADIUS};
use youtfast_core::model::{Fetch, Listing, Source};
use youtfast_storage::settings::{
    RecommendationChannels as Channels, RecommendationDuration as Duration,
    RecommendationPriority as Priority, RecommendationTopic, Recommendations,
};

/// For you as a grid of cards, under the chips and a line saying where it
/// comes from; the last card in view asks for the account's next page.
pub(super) fn for_you(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let visible = matches!(&state.for_you, Listing::Ready(_)).then(|| state.visible_feed());
    let can_select = visible.as_ref().is_some_and(|videos| !videos.is_empty());
    feed_chips(ui, state, can_select, actions);
    recommendation_controls(ui, state, actions);
    match &state.for_you {
        Listing::Idle => {}
        Listing::Loading => results::loading(ui, state, "recommendations"),
        Listing::Failed(error) => results::failed(ui, state, error, actions),
        Listing::Ready(videos) if videos.is_empty() => results::nothing(
            ui,
            state,
            tr(
                locale,
                if !state.has_local_for_you_inputs() {
                    "Watch a few videos or select topics to get recommendations"
                } else {
                    "No video matches this filter"
                },
            )
            .as_ref(),
        ),
        Listing::Ready(_) => {
            let source = if state.for_you_source == Some(Source::Account) {
                "Recommended by YouTube for your account"
            } else {
                "Ranked on this device"
            };
            ui.label(
                RichText::new(tr(locale, source).as_ref())
                    .font(theme::regular(13.0))
                    .color(state.palette.secondary),
            );
            ui.add_space(12.0);
            let videos = visible.unwrap_or_default();
            if !videos.is_empty() {
                results::selection_bar(ui, state, actions);
            }
            let id = ui.make_persistent_id(egui::IdSalt::new("feed"));
            let area = egui::ScrollArea::vertical()
                .id_salt("feed")
                .auto_shrink(false);
            youtfast_app::touch::axis::show(ui, id, egui::Vec2b::new(false, true), area, |ui| {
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
                results::grid(ui, state, columns, Vec::new());
                results::virtual_rows(
                    ui,
                    widgets::video_card_height(ui, width) + gap,
                    videos.len().div_ceil(columns),
                    state.cursor_moved.then_some(state.cursor / columns),
                    |ui, row| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for index in row * columns..((row + 1) * columns).min(videos.len()) {
                                feed_card(ui, state, &videos, index, width, actions);
                            }
                        });
                        ui.add_space(gap);
                    },
                );
                if state.for_you_more.is_some() || !matches!(state.for_you_more_state, Fetch::Idle)
                {
                    widgets::more_row(
                        ui,
                        state,
                        &state.for_you_more_state,
                        state.for_you_more.is_some(),
                        actions,
                    );
                }
            });
        }
    }
}

#[derive(Clone, Copy, Default)]
struct RecommendationPanelState {
    open: bool,
    custom_open: Option<bool>,
}

#[cfg(test)]
pub(crate) fn open_recommendation_panel(ctx: &egui::Context) {
    let panel_id = egui::Id::new("local recommendation settings panel");
    ctx.data_mut(|data| {
        data.insert_temp(
            panel_id,
            RecommendationPanelState {
                open: true,
                custom_open: Some(true),
            },
        );
    });
}

pub(super) fn recommendation_controls(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = &state.palette;
    let saved = &state.settings.recommendations;
    let defaults = Recommendations::default();

    let panel_id = egui::Id::new("local recommendation settings panel");
    let mut panel = ui
        .ctx()
        .data(|data| data.get_temp::<RecommendationPanelState>(panel_id))
        .unwrap_or_default();

    let text_id = panel_id.with("recommendation text draft");
    let saved_text = (saved.interests.clone(), saved.muted.clone());
    let (mut interests_draft, mut muted_draft) = ui
        .data_mut(|data| data.get_temp::<((String, String), (String, String))>(text_id))
        .filter(|(last_saved, _)| last_saved == &saved_text)
        .map_or_else(|| saved_text.clone(), |(_, draft)| draft);
    let text_dirty = interests_draft != saved.interests || muted_draft != saved.muted;
    let has_active_filters = *saved != defaults;

    let hairline = if palette.dark {
        Color32::from_white_alpha(20)
    } else {
        Color32::from_black_alpha(18)
    };

    egui::Frame::new()
        .fill(palette.panel)
        .corner_radius(CornerRadius::same(RADIUS + 4))
        .stroke(Stroke::new(1.0, hairline))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Header bar: accent pip, title, optional compact summary when collapsed,
            // plus Reset to defaults (when open) and chevron toggle on the right.
            ui.horizontal(|ui| {
                let header_title = tr(locale, "Local recommendation settings");
                let toggle_resp = recommendation_header_toggle(
                    ui,
                    palette,
                    header_title.as_ref(),
                    panel.open || has_active_filters,
                    panel.open,
                );
                if toggle_resp.clicked() {
                    panel.open = !panel.open;
                }

                if !panel.open && has_active_filters {
                    let summary = recommendation_summary(locale, saved);
                    if !summary.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(summary)
                                .font(theme::regular(12.5))
                                .color(palette.secondary),
                        );
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chevron = if panel.open {
                        Icon::ChevronUp
                    } else {
                        Icon::ChevronDown
                    };
                    if widgets::icon_button(ui, chevron, 16.0, header_title.as_ref()).clicked() {
                        panel.open = !panel.open;
                    }
                    if panel.open {
                        let can_reset = has_active_filters || text_dirty;
                        if ui
                            .add_enabled_ui(can_reset, |ui| {
                                widgets::button(
                                    ui,
                                    palette,
                                    tr(locale, "Reset to defaults").as_ref(),
                                    widgets::ButtonStyle::Normal,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            interests_draft.clear();
                            muted_draft.clear();
                            actions.push(Action::SetRecommendations(defaults.clone()));
                        }
                    }
                });
            });

            if !panel.open {
                return;
            }

            ui.add_space(10.0);
            recommendation_divider(ui, hairline);
            ui.add_space(12.0);

            if state.signed_in() {
                let mut prefer_local = saved.prefer_local;
                if recommendation_switch_row(
                    ui,
                    palette,
                    tr(
                        locale,
                        "Use local ranking instead of YouTube recommendations",
                    )
                    .as_ref(),
                    &mut prefer_local,
                ) {
                    let mut next = saved.clone();
                    next.prefer_local = prefer_local;
                    actions.push(Action::SetRecommendations(next));
                }
                ui.add_space(10.0);
                recommendation_divider(ui, hairline);
                ui.add_space(12.0);
            }

            let local_fallback = state.for_you_source == Some(Source::Device);
            let local_active = !state.signed_in() || saved.prefer_local || local_fallback;

            ui.add_enabled_ui(local_active, |ui| {
                // Topics section
                ui.label(
                    RichText::new(tr(locale, "Topics").as_ref())
                        .font(theme::semibold(12.5))
                        .color(palette.secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for &topic in RecommendationTopic::ALL {
                        let selected = saved.topics.contains(&topic);
                        if widgets::toggle_chip(
                            ui,
                            palette,
                            tr(locale, topic.label()).as_ref(),
                            selected,
                        )
                        .clicked()
                        {
                            let mut next = saved.clone();
                            next.toggle_topic(topic);
                            actions.push(Action::SetRecommendations(next));
                        }
                    }
                });
                if saved.topics.len() > Recommendations::MAX_PRESET_TOPIC_QUERIES {
                    ui.add_space(6.0);
                    recommendation_hint(
                        ui,
                        palette,
                        tr(
                            locale,
                            "The first four selected topics fetch videos from YouTube; additional topics boost matching titles locally.",
                        )
                        .as_ref(),
                    );
                }

                ui.add_space(14.0);

                // Ranking & duration segmented filters with clear stacked headings
                let mut next_choices = saved.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(18.0, 12.0);
                    recommendation_choice(
                        ui,
                        palette,
                        locale,
                        "Duration",
                        &mut next_choices.duration,
                        &[
                            (Duration::Any, "Any duration"),
                            (Duration::Short, "Under 4 minutes"),
                            (Duration::Medium, "4–20 minutes"),
                            (Duration::Long, "Over 20 minutes"),
                        ],
                    );
                    recommendation_choice(
                        ui,
                        palette,
                        locale,
                        "Channels",
                        &mut next_choices.channels,
                        &[
                            (Channels::Balanced, "Balanced"),
                            (Channels::Discover, "Discover new channels"),
                            (Channels::Familiar, "Favor familiar channels"),
                        ],
                    );
                    recommendation_choice(
                        ui,
                        palette,
                        locale,
                        "Ranking priority",
                        &mut next_choices.priority,
                        &[
                            (Priority::Balanced, "Balanced"),
                            (Priority::Recent, "Recent uploads"),
                            (Priority::FewerViews, "Fewer views"),
                        ],
                    );
                });
                if &next_choices != saved {
                    actions.push(Action::SetRecommendations(next_choices));
                }

                ui.add_space(8.0);
                recommendation_hint(
                    ui,
                    palette,
                    tr(
                        locale,
                        "Select a topic to fetch new videos that match this duration. History-based results are only filtered.",
                    )
                    .as_ref(),
                );

                ui.add_space(12.0);
                recommendation_divider(ui, hairline);
                ui.add_space(10.0);

                // Secondary custom interests & muted terms section
                let has_custom_text =
                    !saved.interests.trim().is_empty() || !saved.muted.trim().is_empty();
                let custom_open = *panel.custom_open.get_or_insert(has_custom_text);
                if recommendation_subtoggle(
                    ui,
                    palette,
                    tr(locale, "Custom interests & muted terms").as_ref(),
                    custom_open,
                )
                .clicked()
                {
                    panel.custom_open = Some(!custom_open);
                }

                if panel.custom_open.unwrap_or(false) {
                    ui.add_space(10.0);
                    let mut submit_text = false;
                    let avail = ui.available_width();
                    if avail >= 560.0 {
                        let col_gap = 16.0;
                        let col_w = ((avail - col_gap) / 2.0).floor();
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;
                            submit_text |= recommendation_text_field(
                                ui,
                                palette,
                                panel_id.with("custom-interests"),
                                tr(locale, "Custom interests (comma-separated)").as_ref(),
                                &mut interests_draft,
                                col_w,
                            );
                            submit_text |= recommendation_text_field(
                                ui,
                                palette,
                                panel_id.with("muted-terms"),
                                tr(locale, "Muted title terms (comma-separated)").as_ref(),
                                &mut muted_draft,
                                col_w,
                            );
                        });
                    } else {
                        submit_text |= recommendation_text_field(
                            ui,
                            palette,
                            panel_id.with("custom-interests"),
                            tr(locale, "Custom interests (comma-separated)").as_ref(),
                            &mut interests_draft,
                            avail,
                        );
                        ui.add_space(8.0);
                        submit_text |= recommendation_text_field(
                            ui,
                            palette,
                            panel_id.with("muted-terms"),
                            tr(locale, "Muted title terms (comma-separated)").as_ref(),
                            &mut muted_draft,
                            avail,
                        );
                    }

                    ui.add_space(12.0);
                    let mut next = saved.clone();
                    let search_without_history = recommendation_switch_row(
                        ui,
                        palette,
                        tr(
                            locale,
                            "Search YouTube for custom interests without watch history (signed out)",
                        )
                        .as_ref(),
                        &mut next.search_interests,
                    );
                    ui.add_space(6.0);
                    let search_with_history = recommendation_switch_row(
                        ui,
                        palette,
                        tr(
                            locale,
                            "Search YouTube for custom interests with watch history (signed out)",
                        )
                        .as_ref(),
                        &mut next.search_interests_with_history,
                    );

                    ui.add_space(10.0);
                    let text_dirty =
                        interests_draft != saved.interests || muted_draft != saved.muted;
                    let apply_clicked = ui
                        .horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let style = if text_dirty {
                                    widgets::ButtonStyle::Primary
                                } else {
                                    widgets::ButtonStyle::Normal
                                };
                                ui.add_enabled_ui(text_dirty, |ui| {
                                    widgets::button(
                                        ui,
                                        palette,
                                        tr(locale, "Apply").as_ref(),
                                        style,
                                    )
                                })
                                .inner
                                .clicked()
                            })
                            .inner
                        })
                        .inner;
                    if search_without_history
                        || search_with_history
                        || (submit_text && text_dirty)
                        || apply_clicked
                    {
                        next.interests = interests_draft.clone();
                        next.muted = muted_draft.clone();
                        actions.push(Action::SetRecommendations(next));
                    }
                }
            });
        });

    ui.data_mut(|data| {
        data.insert_temp(text_id, (saved_text, (interests_draft, muted_draft)));
    });
    ui.ctx().data_mut(|data| data.insert_temp(panel_id, panel));
    ui.add_space(12.0);
}
