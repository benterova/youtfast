//! Watch later, Liked videos, Playlists, and single playlist pages.

use egui::{RichText, Ui, vec2};
use youtfast_i18n::{format as trf, gettext as tr};

use super::{
    CARD_WIDTH, controls, filtered_empty_state, library_video_toolbar, rows_listing,
    toolbar_summary, video_card_grid,
};
use crate::{results, widgets};
use youtfast_app::{Action, Page, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_core::model::{Listing, PlaylistSummary, Source};
use youtfast_storage::library::DevicePlaylist;

pub fn watch_later(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    results::panel(ui, |ui| {
        let total = state.watch_later_list().len();
        let visible = state.visible_watch_later();
        results::title(ui, state, tr(locale, "Watch later").as_ref(), Some(total));
        controls(ui, state, actions, |ui, actions| {
            library_video_toolbar(
                ui,
                state,
                &state.watch_later_query,
                "watch_later search",
                &visible,
                Action::SetWatchLaterQuery,
                actions,
            );
            crate::downloads::download_all_button(ui, state, &visible, actions);
        });
        if !visible.is_empty() {
            results::selection_bar(ui, state, actions);
        }
        match state.source() {
            Source::Account => match &state.account_watch_later {
                Listing::Idle => {}
                Listing::Loading => results::loading(ui, state, "videos"),
                Listing::Failed(error) => results::failed(ui, state, error, actions),
                Listing::Ready(videos) if videos.is_empty() => {
                    results::nothing(ui, state, tr(locale, "The account's Watch later").as_ref())
                }
                Listing::Ready(_) => video_card_grid(
                    ui,
                    state,
                    &visible,
                    !state.watch_later_query.trim().is_empty(),
                    Action::SetWatchLaterQuery(String::new()),
                    Some((
                        &state.watch_later_more_state,
                        state.watch_later_more.is_some(),
                    )),
                    actions,
                ),
            },
            Source::Device if state.library.watch_later().is_empty() => results::nothing(
                ui,
                state,
                tr(locale, "Save videos from their page").as_ref(),
            ),
            Source::Device => video_card_grid(
                ui,
                state,
                &visible,
                !state.watch_later_query.trim().is_empty(),
                Action::SetWatchLaterQuery(String::new()),
                None,
                actions,
            ),
        }
    });
}

pub fn liked(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    results::panel(ui, |ui| {
        let total = state.liked.items().len();
        let visible = state.visible_liked();
        results::title(
            ui,
            state,
            tr(locale, "Videos you liked").as_ref(),
            Some(total),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            library_video_toolbar(
                ui,
                state,
                &state.liked_query,
                "liked search",
                &visible,
                Action::SetLikedQuery,
                actions,
            );
        });
        ui.add_space(12.0);
        if !visible.is_empty() {
            results::selection_bar(ui, state, actions);
        }
        match &state.liked {
            Listing::Idle => {}
            Listing::Loading => results::loading(ui, state, "videos"),
            Listing::Failed(error) => results::failed(ui, state, error, actions),
            Listing::Ready(videos) if videos.is_empty() => {
                results::nothing(ui, state, tr(locale, "The account's liked videos").as_ref())
            }
            Listing::Ready(_) => video_card_grid(
                ui,
                state,
                &visible,
                !state.liked_query.trim().is_empty(),
                Action::SetLikedQuery(String::new()),
                Some((&state.liked_more_state, state.liked_more.is_some())),
                actions,
            ),
        }
    });
}

pub fn playlists(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = &state.palette;

    results::panel(ui, |ui| {
        let total = state.library.playlists().len() + state.playlists.items().len();
        let visible = state.visible_playlists();
        results::title(ui, state, tr(locale, "Playlists").as_ref(), Some(total));
        playlists_toolbar(ui, state, total, &visible, actions);
        if !visible.is_empty() {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    let gap = 16.0;
                    let (columns, width) =
                        widgets::grid_columns(ui.available_width(), CARD_WIDTH, gap, 5);
                    results::grid(ui, state, columns, Vec::new());
                    results::virtual_rows(
                        ui,
                        widgets::playlist_card_height(ui, width) + gap,
                        visible.len().div_ceil(columns),
                        state.cursor_moved.then_some(state.cursor / columns),
                        |ui, row| {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                let start = row * columns;
                                let end = (start + columns).min(visible.len());
                                for (offset, playlist) in visible[start..end].iter().enumerate() {
                                    let index = start + offset;
                                    let selected = state.is_cursor(index);
                                    let response = widgets::playlist_card(
                                        ui, palette, playlist, selected, width, locale,
                                    );
                                    if selected && state.cursor_moved {
                                        response.clone().scroll_to_me(None);
                                    }
                                    if response.clicked() {
                                        actions.push(Action::OpenPlaylist {
                                            id: playlist.id.clone(),
                                            name: playlist.name.clone(),
                                        });
                                    }
                                }
                            });
                            ui.add_space(gap);
                        },
                    );
                    if state.signed_in() {
                        match &state.playlists {
                            Listing::Loading => widgets::loading(ui, palette, "playlists", locale),
                            Listing::Failed(error) => {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(
                                            youtfast_i18n::message(locale, error).as_ref(),
                                        )
                                        .color(palette.red),
                                    );
                                    if crate::youtube_pause::request_button(ui, state, "Retry") {
                                        actions.push(Action::Refresh);
                                    }
                                });
                            }
                            _ => widgets::more_row(
                                ui,
                                state,
                                &state.playlists_more_state,
                                state.playlists_more.is_some(),
                                actions,
                            ),
                        }
                    }
                });
            return;
        }
        if state.signed_in() {
            match &state.playlists {
                Listing::Idle => return,
                Listing::Loading => {
                    results::loading(ui, state, "playlists");
                    return;
                }
                Listing::Failed(error) => {
                    results::failed(ui, state, error, actions);
                    return;
                }
                Listing::Ready(_) => {}
            }
        }
        if !state.playlists_query.trim().is_empty() && total > 0 {
            filtered_empty_state(
                ui,
                palette,
                tr(locale, "No playlists found").as_ref(),
                tr(locale, "Clear filter").as_ref(),
                || actions.push(Action::SetPlaylistsQuery(String::new())),
            );
            return;
        }
        if state.signed_in() {
            results::nothing(
                ui,
                state,
                tr(
                    locale,
                    "Create a playlist on this device or save one on your account",
                )
                .as_ref(),
            );
        } else {
            results::nothing(
                ui,
                state,
                tr(locale, "Create a playlist to save videos on this device").as_ref(),
            );
        }
    });
}

fn playlists_toolbar(
    ui: &mut Ui,
    state: &State,
    total: usize,
    visible: &[PlaylistSummary],
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;
    let palette = &state.palette;
    let new_open_id = ui.id().with("new-playlist-open");
    let new_name_id = ui.id().with("new-playlist-name");
    let new_input_id = ui.id().with("new-playlist-input");
    let mut creating = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(new_open_id))
        .unwrap_or(false);
    let mut draft = ui
        .ctx()
        .data(|d| d.get_temp::<String>(new_name_id))
        .unwrap_or_default();
    let has_capacity = state.library.can_create_playlist();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if total > 0 || !state.playlists_query.trim().is_empty() {
            let mut query = state.playlists_query.clone();
            widgets::search_field(
                ui,
                palette,
                &mut query,
                tr(locale, "Filter playlists").as_ref(),
                locale,
                widgets::SearchField::new(
                    egui::Id::new("playlists search"),
                    220.0_f32.min(ui.available_width()),
                ),
            );
            if query != state.playlists_query {
                actions.push(Action::SetPlaylistsQuery(query));
            }
        }
        if !creating {
            if ui
                .add_enabled_ui(has_capacity, |ui| {
                    widgets::icon_text_button(
                        ui,
                        palette,
                        Some(Icon::Plus),
                        tr(locale, "New playlist").as_ref(),
                        widgets::ButtonStyle::Primary,
                    )
                })
                .inner
                .clicked()
            {
                creating = true;
                draft.clear();
                ui.memory_mut(|m| m.request_focus(new_input_id));
            }
        } else {
            let response = ui
                .add_enabled_ui(has_capacity, |ui| {
                    widgets::text_input(
                        ui,
                        palette,
                        &mut draft,
                        widgets::TextInputConfig {
                            id: new_input_id,
                            width: 200.0,
                            hint: tr(locale, "Playlist name").as_ref(),
                            password: false,
                            monospace: false,
                            char_limit: None,
                        },
                    )
                })
                .inner;
            let can_create = has_capacity && !draft.trim().is_empty();
            let enter = response.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && can_create;
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape))
                && (response.has_focus() || response.lost_focus());
            let create_clicked = ui
                .add_enabled_ui(can_create, |ui| {
                    widgets::button(
                        ui,
                        palette,
                        tr(locale, "Create").as_ref(),
                        widgets::ButtonStyle::Primary,
                    )
                })
                .inner
                .clicked();
            if enter || create_clicked {
                actions.push(Action::CreatePlaylist(draft.trim().to_owned()));
                creating = false;
                draft.clear();
            } else if escape
                || widgets::button(
                    ui,
                    palette,
                    tr(locale, "Cancel").as_ref(),
                    widgets::ButtonStyle::Normal,
                )
                .clicked()
            {
                creating = false;
                draft.clear();
            }
        }
        if !has_capacity {
            ui.label(tr(locale, "No more device playlists can be created"));
        }
        if total > 0 || !state.playlists_query.trim().is_empty() {
            let summary = if !state.playlists_query.trim().is_empty() {
                Some(widgets::compact_count_label(
                    visible.len() as u64,
                    "{count} matching",
                    "{count} matching",
                    locale,
                ))
            } else {
                let sum_videos: u64 = visible.iter().filter_map(|p| p.videos).sum();
                (sum_videos > 0).then(|| widgets::video_count_label(sum_videos, locale))
            };
            if let Some(summary) = summary {
                toolbar_summary(ui, palette, &summary);
            }
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(new_open_id, creating);
        d.insert_temp(new_name_id, draft);
    });
    ui.add_space(12.0);
}

/// One playlist's videos.
pub fn page(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    results::panel(ui, |ui| {
        let Some(Page::Playlist { id, name }) = &state.page else {
            return;
        };
        let id = id.clone();
        let is_local = DevicePlaylist::is_local_id(&id);
        let details = state.playlist_details.as_ref();
        let title = details
            .filter(|details| !details.name.is_empty())
            .map(|details| details.name.as_str())
            .unwrap_or(name)
            .to_owned();
        let rename_open_id = ui.id().with(("local-playlist-rename-open", id.as_str()));
        let rename_draft_id = ui.id().with(("local-playlist-rename-draft", id.as_str()));
        let rename_input_id = ui.id().with(("local-playlist-rename-input", id.as_str()));
        let delete_confirm_id = ui.id().with(("local-playlist-delete", id.as_str()));
        let mut renaming = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(rename_open_id))
            .unwrap_or(false);
        let mut rename_draft = ui
            .ctx()
            .data(|d| d.get_temp::<String>(rename_draft_id))
            .unwrap_or_default();
        let mut deleting = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(delete_confirm_id))
            .unwrap_or(false);

        ui.horizontal_top(|ui| {
            if let Some(url) = details.and_then(|details| details.thumbnail.as_deref()) {
                let width = (ui.available_width() * 0.3).clamp(96.0, 240.0);
                ui.add(
                    youtfast_app::images::remote(ui, url)
                        .fit_to_exact_size(vec2(width, width * 9.0 / 16.0))
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS)),
                );
                ui.add_space(12.0);
            }
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(&title)
                        .font(theme::bold(24.0))
                        .color(state.palette.text),
                );
                if is_local {
                    let count = state.page_videos.items().len() as u64;
                    let metadata = format!(
                        "{} · {}",
                        tr(locale, "On this device"),
                        widgets::video_count_label(count, locale)
                    );
                    ui.label(RichText::new(metadata).color(state.palette.secondary));
                } else if let Some(details) = details {
                    let mut metadata = Vec::new();
                    if let Some(channel) = &details.channel {
                        metadata.push(channel.clone());
                    }
                    if let Some(count) = details.videos {
                        metadata.push(widgets::video_count_label(count, locale));
                    }
                    ui.label(RichText::new(metadata.join(" · ")).color(state.palette.secondary));
                    if !details.description.is_empty() {
                        egui::CollapsingHeader::new(tr(locale, "Description").as_ref()).show(
                            ui,
                            |ui| {
                                ui.label(
                                    egui::RichText::new(&details.description)
                                        .color(state.palette.secondary),
                                );
                            },
                        );
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    if !state.page_videos.items().is_empty() {
                        if widgets::button(
                            ui,
                            &state.palette,
                            tr(locale, "Play all").as_ref(),
                            widgets::ButtonStyle::Primary,
                        )
                        .clicked()
                        {
                            actions.push(Action::PlayPlaylist);
                        }
                        results::select_toggle(ui, state, actions);
                    }
                    crate::downloads::download_all_button(
                        ui,
                        state,
                        state.page_videos.items(),
                        actions,
                    );
                    if is_local {
                        if renaming {
                            let response = widgets::text_input(
                                ui,
                                &state.palette,
                                &mut rename_draft,
                                widgets::TextInputConfig {
                                    id: rename_input_id,
                                    width: 200.0,
                                    hint: tr(locale, "Playlist name").as_ref(),
                                    password: false,
                                    monospace: false,
                                    char_limit: None,
                                },
                            );
                            let can_save = !rename_draft.trim().is_empty();
                            let enter = response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                && can_save;
                            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape))
                                && (response.has_focus() || response.lost_focus());
                            let save_clicked = ui
                                .add_enabled_ui(can_save, |ui| {
                                    widgets::button(
                                        ui,
                                        &state.palette,
                                        tr(locale, "Save").as_ref(),
                                        widgets::ButtonStyle::Primary,
                                    )
                                })
                                .inner
                                .clicked();
                            if enter || save_clicked {
                                actions.push(Action::RenamePlaylist {
                                    id: id.clone(),
                                    name: rename_draft.trim().to_owned(),
                                });
                                renaming = false;
                            } else if escape
                                || widgets::button(
                                    ui,
                                    &state.palette,
                                    tr(locale, "Cancel").as_ref(),
                                    widgets::ButtonStyle::Normal,
                                )
                                .clicked()
                            {
                                renaming = false;
                            }
                        } else if deleting {
                            ui.label(
                                RichText::new(trf(locale, "Delete “{name}”?", &[("name", &title)]))
                                    .font(theme::medium(14.0))
                                    .color(state.palette.red),
                            );
                            if widgets::button(
                                ui,
                                &state.palette,
                                tr(locale, "Delete").as_ref(),
                                widgets::ButtonStyle::Primary,
                            )
                            .clicked()
                            {
                                actions.push(Action::DeletePlaylist(id.clone()));
                                deleting = false;
                            }
                            if widgets::button(
                                ui,
                                &state.palette,
                                tr(locale, "Cancel").as_ref(),
                                widgets::ButtonStyle::Normal,
                            )
                            .clicked()
                            {
                                deleting = false;
                            }
                        } else {
                            if widgets::icon_text_button(
                                ui,
                                &state.palette,
                                Some(Icon::Pencil),
                                tr(locale, "Rename").as_ref(),
                                widgets::ButtonStyle::Normal,
                            )
                            .clicked()
                            {
                                renaming = true;
                                rename_draft = title.clone();
                                ui.memory_mut(|m| m.request_focus(rename_input_id));
                            }
                            if widgets::icon_text_button(
                                ui,
                                &state.palette,
                                Some(Icon::Trash),
                                tr(locale, "Delete").as_ref(),
                                widgets::ButtonStyle::Normal,
                            )
                            .clicked()
                            {
                                deleting = true;
                            }
                        }
                    }
                });
            });
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(rename_open_id, renaming);
            d.insert_temp(rename_draft_id, rename_draft);
            d.insert_temp(delete_confirm_id, deleting);
        });
        ui.add_space(16.0);
        if !state.page_videos.items().is_empty() {
            results::selection_bar(ui, state, actions);
        }
        match &state.page_videos {
            Listing::Ready(videos) => {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        if videos.is_empty() {
                            results::nothing(
                                ui,
                                state,
                                tr(locale, "No videos in this playlist").as_ref(),
                            );
                        }
                        results::virtual_rows(
                            ui,
                            106.0,
                            videos.len(),
                            state.cursor_moved.then_some(state.cursor),
                            |ui, index| {
                                let video = &videos[index];
                                let playing = state
                                    .watching
                                    .as_ref()
                                    .is_some_and(|playing| playing.id == video.id);
                                let note = if playing {
                                    trf(
                                        locale,
                                        "{number} · Playing",
                                        &[("number", &(index + 1).to_string())],
                                    )
                                } else {
                                    format!("{}", index + 1)
                                };
                                if is_local && !state.is_selecting() {
                                    ui.horizontal(|ui| {
                                        let controls_width = 108.0;
                                        let row_width =
                                            (ui.available_width() - controls_width).max(120.0);
                                        let response = ui
                                            .allocate_ui_with_layout(
                                                vec2(row_width, 106.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    widgets::video_row(
                                                        ui,
                                                        state,
                                                        video,
                                                        Some(&note),
                                                        widgets::watched(state, video),
                                                        state.is_cursor(index) || playing,
                                                        locale,
                                                    )
                                                },
                                            )
                                            .inner;
                                        widgets::video_interactions_at(
                                            ui,
                                            &response,
                                            state,
                                            video,
                                            Some(index),
                                            actions,
                                        );
                                        ui.add_enabled_ui(index > 0, |ui| {
                                            if widgets::icon_button(
                                                ui,
                                                Icon::ChevronUp,
                                                16.0,
                                                tr(locale, "Move up").as_ref(),
                                            )
                                            .clicked()
                                            {
                                                actions.push(Action::MovePlaylistVideo {
                                                    playlist: id.clone(),
                                                    from: index,
                                                    to: index - 1,
                                                });
                                            }
                                        });
                                        ui.add_enabled_ui(index + 1 < videos.len(), |ui| {
                                            if widgets::icon_button(
                                                ui,
                                                Icon::ChevronDown,
                                                16.0,
                                                tr(locale, "Move down").as_ref(),
                                            )
                                            .clicked()
                                            {
                                                actions.push(Action::MovePlaylistVideo {
                                                    playlist: id.clone(),
                                                    from: index,
                                                    to: index + 1,
                                                });
                                            }
                                        });
                                        if widgets::icon_button(
                                            ui,
                                            Icon::Close,
                                            16.0,
                                            tr(locale, "Remove from playlist").as_ref(),
                                        )
                                        .clicked()
                                        {
                                            actions.push(Action::RemovePlaylistVideo {
                                                playlist: id.clone(),
                                                video_id: video.id.clone(),
                                            });
                                        }
                                    });
                                } else {
                                    let response = widgets::video_row(
                                        ui,
                                        state,
                                        video,
                                        Some(&note),
                                        widgets::watched(state, video),
                                        state.is_cursor(index) || playing,
                                        locale,
                                    );
                                    widgets::video_interactions_at(
                                        ui,
                                        &response,
                                        state,
                                        video,
                                        Some(index),
                                        actions,
                                    );
                                }
                            },
                        );
                        widgets::more_row(
                            ui,
                            state,
                            &state.page_more_state,
                            state.page_more.is_some(),
                            actions,
                        );
                    });
            }
            _ => rows_listing(
                ui,
                state,
                &state.page_videos,
                tr(locale, "No videos in this playlist").as_ref(),
                actions,
            ),
        }
    });
}

#[cfg(test)]
mod tests;
