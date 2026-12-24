//! The Playback group: autoplay, mini player, buffer, speeds, SponsorBlock and DeArrow.

use egui::{RichText, Ui};
use youtfast_i18n::{gettext as tr, interpolate, ngettext};

use crate::settings::{CONTROL_WIDTH, combo_width, setting_row, switch_row};
use crate::widgets;
use youtfast_app::{Action, State};
use youtfast_appearance::theme;
use youtfast_core::model::{SponsorBehavior, SponsorCategory};
use youtfast_storage::settings::PlaybackBuffer;

/// The Playback group: autoplay, scrolling mini player, video buffer, SponsorBlock.
pub(crate) fn playback(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = &state.palette;
    widgets::section(ui, palette, &tr(locale, "Playback"), None, |ui| {
        widgets::card(ui, palette, |ui| {
            let autoplay = state.settings.autoplay;
            if switch_row(
                ui,
                palette,
                &tr(locale, "Autoplay"),
                &tr(
                    locale,
                    "At the end of a video, the next one starts after a countdown: first the queue, then the source list, then related videos.",
                ),
                autoplay,
                &tr(locale, "Autoplay"),
            ) {
                actions.push(Action::SetAutoplay(!autoplay));
            }
            ui.add_space(12.0);
            let smooth = state.settings.smooth;
            if switch_row(
                ui,
                palette,
                &tr(locale, "60 frames a second"),
                &tr(locale, "Smoother sport and games. Off saves power."),
                smooth,
                &tr(locale, "60 frames a second"),
            ) {
                actions.push(Action::SetSmooth(!smooth));
            }
            ui.add_space(12.0);
            let scroll_miniplayer = state.settings.scroll_miniplayer;
            if !crate::tablet::on(ui.ctx())
                && switch_row(
                    ui,
                    palette,
                    &tr(locale, "Miniplayer while scrolling"),
                    &tr(
                        locale,
                        "Keep the video visible when scrolling down to the comments.",
                    ),
                    scroll_miniplayer,
                    &tr(locale, "Miniplayer while scrolling"),
                )
            {
                actions.push(Action::SetScrollMiniplayer(!scroll_miniplayer));
            }
            ui.add_space(12.0);
            let buffer_choices = [
                (PlaybackBuffer::Standard, "Large — up to 60s (150 / 50 MiB)"),
                (PlaybackBuffer::Compact, "Small — up to 30s (50 / 20 MiB)"),
            ];
            let current_buffer = state.settings.playback_buffer;
            let buffer_description = match current_buffer {
                PlaybackBuffer::Standard => {
                    "Large buffers up to 60s ahead (capped at 150 MiB ahead, 50 MiB back) for smoother playback on unstable connections and quick nearby seeks. Small buffers up to 30s ahead (50 / 20 MiB) for lower RAM and data use."
                }
                PlaybackBuffer::Compact => {
                    "Small buffers up to 30s ahead (capped at 50 MiB ahead, 20 MiB back) to keep RAM and data usage low when skipping videos, re-downloading sooner on longer seeks. Large buffers up to 60s ahead (150 / 50 MiB)."
                }
            };
            let buffer_width = combo_width(
                ui,
                buffer_choices.iter().map(|(_, label)| tr(locale, label)),
            );
            setting_row(
                ui,
                palette,
                &tr(locale, "Video buffer"),
                &tr(locale, buffer_description),
                buffer_width.max(CONTROL_WIDTH),
                |ui| {
                    egui::ComboBox::from_id_salt("playback-buffer")
                        .width(buffer_width)
                        .selected_text(tr(
                            locale,
                            buffer_choices
                                .iter()
                                .find(|(choice, _)| *choice == current_buffer)
                                .unwrap()
                                .1,
                        ))
                        .show_ui(ui, |ui| {
                            for (choice, label) in buffer_choices {
                                if ui
                                    .selectable_label(current_buffer == choice, tr(locale, label))
                                    .clicked()
                                {
                                    actions.push(Action::SetPlaybackBuffer(choice));
                                    ui.close();
                                }
                            }
                        });
                },
            );
            ui.add_space(12.0);
            let sponsorblock = state.settings.sponsorblock;
            if switch_row(
                ui,
                palette,
                &tr(locale, "Skip sponsors (SponsorBlock)"),
                &tr(
                    locale,
                    "Skips sponsors and offers to skip intros, credits and other segments marked by the SponsorBlock community. Requests to sponsor.ajay.app use a hash prefix matching thousands of videos.",
                ),
                sponsorblock,
                "SponsorBlock",
            ) {
                actions.push(Action::SetSponsorBlock(!sponsorblock));
            }
            if sponsorblock {
                let behavior_width = combo_width(
                    ui,
                    SponsorBehavior::ALL
                        .iter()
                        .map(|behavior| tr(locale, behavior.label())),
                );
                let styled = widgets::style_spec(ui).hairline_dividers;
                let sub = ui.horizontal(|ui| {
                    if styled {
                        ui.add_space(12.0);
                    }
                    ui.vertical(|ui| {
                        for category in SponsorCategory::ALL {
                            ui.add_space(6.0);
                            let current = state.settings.sponsorblock_categories.get(category);
                            let name = tr(locale, category.display_name());
                            crate::settings::row(
                                ui,
                                behavior_width.max(CONTROL_WIDTH),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        if styled {
                                            let (dot_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(10.0, 18.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_rect.center(),
                                                4.5,
                                                sponsor_category_color(category),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(name.as_ref())
                                                .font(theme::medium(13.5))
                                                .color(palette.text),
                                        );
                                    });
                                },
                                |ui| {
                                    egui::ComboBox::from_id_salt((
                                        "sponsorblock-category",
                                        category,
                                    ))
                                    .width(behavior_width)
                                    .selected_text(tr(locale, current.label()))
                                    .show_ui(ui, |ui| {
                                        for behavior in SponsorBehavior::ALL {
                                            if ui
                                                .selectable_label(
                                                    current == behavior,
                                                    tr(locale, behavior.label()),
                                                )
                                                .clicked()
                                            {
                                                actions.push(Action::SetSponsorCategory(
                                                    category, behavior,
                                                ));
                                                ui.close();
                                            }
                                        }
                                    });
                                },
                            );
                        }
                    });
                });
                if styled {
                    let rect = sub.response.rect;
                    ui.painter().vline(
                        rect.left() + 4.0,
                        (rect.top() + 4.0)..=(rect.bottom() - 4.0),
                        egui::Stroke::new(2.0, widgets::hairline_color(palette)),
                    );
                }
            }
            widgets::hairline_divider(ui, palette);
            let dearrow_titles = state.settings.dearrow_titles;
            if switch_row(
                ui,
                palette,
                &tr(locale, "Community titles (DeArrow)"),
                &tr(
                    locale,
                    "Replaces clickbait video titles with community titles from DeArrow. Requests to sponsor.ajay.app send only the first four hex digits of a hash of the video ID, not the full ID; hover a replaced title to see the original.",
                ),
                dearrow_titles,
                &tr(locale, "Community titles (DeArrow)"),
            ) {
                actions.push(Action::SetDeArrowTitles(!dearrow_titles));
            }
            ui.add_space(12.0);
            let dearrow_thumbnails = state.settings.dearrow_thumbnails;
            if switch_row(
                ui,
                palette,
                &tr(locale, "Community thumbnails (DeArrow — sends video ID)"),
                &tr(
                    locale,
                    "Replaces video thumbnails with community thumbnails from DeArrow. Sends each video's ID directly to dearrow-thumb.ajay.app; thumbnails stay in memory only and are never saved to disk.",
                ),
                dearrow_thumbnails,
                &tr(locale, "Community thumbnails (DeArrow — sends video ID)"),
            ) {
                actions.push(Action::SetDeArrowThumbnails(!dearrow_thumbnails));
            }
            ui.add_space(12.0);
            let channel_count = state.settings.channel_speeds.len();
            let card = widgets::on_card(palette);
            let count_text = if channel_count == 0 {
                tr(locale, "No channel speeds saved.").into_owned()
            } else {
                let template = ngettext(
                    locale,
                    "{count} channel saved.",
                    "{count} channels saved.",
                    channel_count.min(u32::MAX as usize) as u32,
                );
                interpolate(&template, &[("count", &channel_count.to_string())])
            };
            setting_row(
                ui,
                palette,
                &tr(locale, "Per-channel playback speeds"),
                &count_text,
                CONTROL_WIDTH,
                |ui| {
                    ui.add_enabled_ui(channel_count > 0, |ui| {
                        if widgets::confirm_clear(
                            widgets::button(
                                ui,
                                &card,
                                &tr(locale, "Clear"),
                                widgets::ButtonStyle::Normal,
                            ),
                            locale,
                            "Per-channel playback speeds",
                        ) {
                            actions.push(Action::ClearChannelSpeeds);
                        }
                    });
                },
            );
        });
    });
}

fn sponsor_category_color(category: SponsorCategory) -> egui::Color32 {
    match category {
        SponsorCategory::Sponsor => egui::Color32::from_rgb(0x30, 0xd1, 0x58),
        SponsorCategory::Selfpromo => egui::Color32::from_rgb(0xff, 0xd6, 0x0a),
        SponsorCategory::Interaction => egui::Color32::from_rgb(0xbf, 0x5a, 0xf2),
        SponsorCategory::Intro => egui::Color32::from_rgb(0x5a, 0xc8, 0xfa),
        SponsorCategory::Outro => egui::Color32::from_rgb(0x0a, 0x84, 0xff),
        SponsorCategory::Preview => egui::Color32::from_rgb(0x64, 0xd2, 0xff),
        SponsorCategory::MusicOfftopic => egui::Color32::from_rgb(0xff, 0x9f, 0x0a),
        SponsorCategory::Filler => egui::Color32::from_rgb(0xac, 0x8e, 0x68),
    }
}
