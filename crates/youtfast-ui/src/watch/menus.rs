//! The share, download and save menus.

use super::{
    Action, DownloadButtonState, DownloadQuality, Fetch, Icon, Locale, RichText, State, Status, Ui,
    Video, theme, tr, trf, util, widgets,
};

/// Share: the link, "Start at" the moment playing, copy, and each site's
/// share page.
pub(super) fn share_menu(
    ui: &mut Ui,
    state: &State,
    watching: &Video,
    status: Option<&Status>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let palette = &state.palette;
    let response = widgets::icon_text_button(
        ui,
        palette,
        Some(Icon::Share),
        &tr(locale, "Share"),
        widgets::ButtonStyle::Normal,
    );
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(260.0);
            let position = status.map_or(0.0, |status| status.position);
            let at = state.share_at_time.then_some(position as u64);
            let link = util::video_link(&watching.id, at);
            ui.label(
                RichText::new(&link)
                    .font(theme::regular(14.0))
                    .color(palette.text),
            );
            let mut start_at = state.share_at_time;
            if ui
                .checkbox(
                    &mut start_at,
                    RichText::new(trf(
                        locale,
                        "Start at {time}",
                        &[("time", &util::duration(position))],
                    ))
                    .font(theme::regular(14.0)),
                )
                .changed()
            {
                actions.push(Action::SetShareAtTime(start_at));
            }
            if widgets::button(
                ui,
                palette,
                &tr(locale, "Copy link"),
                widgets::ButtonStyle::Primary,
            )
            .clicked()
            {
                actions.push(Action::CopyLink(link.clone()));
                ui.close();
            }
            ui.separator();
            let title = state
                .details
                .ready()
                .map(|details| details.title.as_str())
                .filter(|title| !title.is_empty())
                .unwrap_or(&watching.title);
            for (site, url) in util::share_targets(&link, title) {
                if widgets::button(ui, palette, site, widgets::ButtonStyle::Normal).clicked() {
                    actions.push(Action::OpenUrl(url));
                    ui.close();
                }
            }
        });
}

/// Download: quality menu when downloads are enabled, or current transfer state.
pub(super) fn download_menu(
    ui: &mut Ui,
    state: &State,
    watching: &Video,
    actions: &mut Vec<Action>,
) {
    if !state.settings.downloads.enabled || watching.live {
        return;
    }
    let locale: Locale = state.settings.language;
    let palette = &state.palette;
    let button_state = state.download_button_state(&watching.id);
    let (icon, label, style) = match button_state {
        DownloadButtonState::Deleting => {
            ui.label(tr(locale, "Deleting…").as_ref());
            return;
        }
        DownloadButtonState::None | DownloadButtonState::Failed => (
            Icon::Download,
            tr(locale, "Download").into_owned(),
            widgets::ButtonStyle::Normal,
        ),
        DownloadButtonState::Queued => (
            Icon::Download,
            tr(locale, "Queued").into_owned(),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Waiting => (
            Icon::Download,
            tr(locale, "Waiting").into_owned(),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Downloading(Some(fraction)) => (
            Icon::Download,
            trf(
                locale,
                "Downloading {percent}%",
                &[("percent", &((fraction * 100.0).round() as u32).to_string())],
            ),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Downloading(None) => (
            Icon::Download,
            tr(locale, "Downloading…").into_owned(),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Merging => (
            Icon::Download,
            tr(locale, "Merging…").into_owned(),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Paused => (
            Icon::Download,
            tr(locale, "Paused").into_owned(),
            widgets::ButtonStyle::On,
        ),
        DownloadButtonState::Finished => (
            Icon::Check,
            tr(locale, "Downloaded").into_owned(),
            widgets::ButtonStyle::On,
        ),
    };
    let response = widgets::icon_text_button(ui, palette, Some(icon), &label, style);
    let ffmpeg_missing = state.download_tools.is_some_and(|tools| !tools.ffmpeg);
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(210.0);
            match button_state {
                DownloadButtonState::Deleting => {}
                DownloadButtonState::None | DownloadButtonState::Failed => {
                    for quality in DownloadQuality::CHOICES {
                        let enabled = !(quality.needs_ffmpeg() && ffmpeg_missing);
                        let mut choice =
                            ui.add_enabled(enabled, egui::Button::new(tr(locale, quality.label())));
                        if !enabled {
                            choice = choice.on_disabled_hover_text(tr(
                                locale,
                                "Install ffmpeg to merge video and audio.",
                            ));
                        }
                        if choice.clicked() {
                            actions.push(Action::Download {
                                video: watching.clone(),
                                quality: Some(quality),
                            });
                            ui.close();
                        }
                    }
                }
                DownloadButtonState::Finished => {
                    if ui.button(tr(locale, "Show in folder").as_ref()).clicked() {
                        actions.push(Action::ShowDownloadInFolder(watching.id.clone()));
                        ui.close();
                    }
                    if ui
                        .button(tr(locale, "See all downloads").as_ref())
                        .clicked()
                    {
                        actions.push(Action::VisitDownloads);
                        ui.close();
                    }
                }
                DownloadButtonState::Paused => {
                    if ui.button(tr(locale, "Resume").as_ref()).clicked() {
                        actions.push(Action::ResumeDownload(watching.id.clone()));
                        ui.close();
                    }
                    if ui.button(tr(locale, "Cancel").as_ref()).clicked() {
                        actions.push(Action::CancelDownload(watching.id.clone()));
                        ui.close();
                    }
                }
                DownloadButtonState::Queued
                | DownloadButtonState::Waiting
                | DownloadButtonState::Downloading(_)
                | DownloadButtonState::Merging => {
                    if ui.button(tr(locale, "Pause").as_ref()).clicked() {
                        actions.push(Action::PauseDownload(watching.id.clone()));
                        ui.close();
                    }
                    if ui.button(tr(locale, "Cancel").as_ref()).clicked() {
                        actions.push(Action::CancelDownload(watching.id.clone()));
                        ui.close();
                    }
                    if ui
                        .button(tr(locale, "See all downloads").as_ref())
                        .clicked()
                    {
                        actions.push(Action::VisitDownloads);
                        ui.close();
                    }
                }
            }
        });
}

/// Save: Watch later on this computer, device playlists, and, signed in, the
/// account's playlists, each a box to tick. The account's list is asked for
/// when the menu first opens.
pub(super) fn save_menu(ui: &mut Ui, state: &State, watching: &Video, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let palette = &state.palette;
    let local_watch_later = state.library.in_watch_later(&watching.id);
    let local_playlist = state.library.in_any_playlist(&watching.id);
    let account = state
        .save_targets
        .ready()
        .is_some_and(|targets| targets.iter().any(|target| target.saved));
    let saved_any = local_watch_later || local_playlist || account;
    let style = if saved_any {
        widgets::ButtonStyle::On
    } else {
        widgets::ButtonStyle::Normal
    };
    let (icon, label) = if saved_any {
        (Icon::BookmarkFilled, tr(locale, "Saved"))
    } else {
        (Icon::Bookmark, tr(locale, "Save"))
    };
    let response = widgets::icon_text_button(ui, palette, Some(icon), &label, style);
    let draft_id = ui.id().with(("save-new-playlist", watching.id.as_str()));
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(260.0);
            let mut on_device = local_watch_later;
            if ui
                .checkbox(
                    &mut on_device,
                    RichText::new(tr(locale, "Watch later on this computer"))
                        .font(theme::regular(14.0)),
                )
                .changed()
            {
                actions.push(Action::ToggleWatchLater(watching.clone()));
            }
            ui.separator();
            let has_capacity = state.library.can_create_playlist();
            let mut draft = ui
                .ctx()
                .data(|d| d.get_temp::<String>(draft_id))
                .unwrap_or_default();
            ui.horizontal(|ui| {
                let input = ui.add_enabled(
                    has_capacity,
                    egui::TextEdit::singleline(&mut draft)
                        .hint_text(tr(locale, "New playlist").as_ref())
                        .desired_width(150.0),
                );
                crate::typing::follow(ui, &input, false);
                let can_create = has_capacity && !draft.trim().is_empty();
                let enter = input.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && can_create;
                let clicked = ui
                    .add_enabled_ui(can_create, |ui| {
                        widgets::button(
                            ui,
                            palette,
                            tr(locale, "Create").as_ref(),
                            widgets::ButtonStyle::Normal,
                        )
                    })
                    .inner
                    .clicked();
                if enter || clicked {
                    actions.push(Action::CreatePlaylistWithVideo {
                        name: draft.trim().to_owned(),
                        video: watching.clone(),
                    });
                    draft.clear();
                }
            });
            ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
            if !has_capacity {
                ui.label(tr(locale, "No more device playlists can be created"));
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.4).min(320.0))
                .show(ui, |ui| {
                    for playlist in state.library.playlists() {
                        ui.horizontal(|ui| {
                            if let Some(saved) = widgets::device_playlist_checkbox(
                                ui,
                                playlist,
                                &watching.id,
                                locale,
                            ) {
                                actions.push(Action::SetSaved {
                                    playlist: playlist.id.clone(),
                                    saved,
                                });
                            }
                            ui.label(
                                RichText::new(tr(locale, "On this device"))
                                    .font(theme::regular(12.0))
                                    .color(palette.secondary),
                            );
                        });
                    }
                    if state.library.playlists().next().is_some() {
                        ui.separator();
                    }
                    if !state.signed_in() {
                        ui.label(
                            RichText::new(tr(locale, "Sign in to save to the account's playlists"))
                                .font(theme::regular(13.0))
                                .color(palette.secondary),
                        );
                        return;
                    }
                    match &state.save_targets {
                        Fetch::Idle => actions.push(Action::LoadSaveTargets),
                        Fetch::Loading => widgets::loading(ui, palette, "playlists", locale),
                        Fetch::Failed(error) => {
                            ui.label(
                                RichText::new(youtfast_i18n::message(locale, error))
                                    .font(theme::regular(14.0))
                                    .color(palette.red),
                            );
                        }
                        Fetch::Ready(targets) => {
                            for target in targets {
                                let mut saved = target.saved;
                                if ui
                                    .add_enabled(
                                        !state
                                            .save_pending
                                            .contains(&(watching.id.clone(), target.id.clone())),
                                        egui::Checkbox::new(
                                            &mut saved,
                                            RichText::new(&target.name).font(theme::regular(14.0)),
                                        ),
                                    )
                                    .changed()
                                {
                                    actions.push(Action::SetSaved {
                                        playlist: target.id.clone(),
                                        saved,
                                    });
                                }
                            }
                        }
                    }
                });
        });
}
