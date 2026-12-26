//! The queue, Up next and related videos beside the video.

use crate::motion;

use super::{Action, Fetch, Icon, Locale, Sense, State, Stroke, Ui, Video, results, tr, widgets};

#[derive(Clone)]
pub(super) struct QueueDrag(pub(super) String);

/// The videos queued to play next. A handle, up/down buttons and an
/// inline remove control keep every action visible and keyboard reachable.
pub(super) fn queue(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    if !crate::tablet::on(ui.ctx()) {
        queue_rows(ui, state, actions);
        return;
    }
    let id = egui::Id::new("tablet-queue");
    motion::unfold(ui, id, state.queue.len(), |ui| {
        let start = ui.next_widget_position();
        motion::list(ui, id, start, |ui| queue_rows(ui, state, actions));
    });
}

fn queue_rows(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    if state.queue.is_empty() {
        return;
    }
    widgets::section(
        ui,
        &state.palette,
        &tr(locale, "Queue"),
        Some(state.queue.len()),
        |ui| {
            if widgets::confirm_clear(
                widgets::button(
                    ui,
                    &state.palette,
                    &tr(locale, "Clear"),
                    widgets::ButtonStyle::Normal,
                ),
                locale,
                "Queue",
            ) {
                actions.push(Action::ClearQueue);
            }
            for (index, video) in state.queue.iter().enumerate() {
                let row = ui
                    .push_id(&video.id, |ui| {
                        ui.horizontal_top(|ui| {
                            let tablet = crate::tablet::on(ui.ctx());
                            let beside = if tablet {
                                crate::tablet::TARGET + 8.0
                            } else {
                                36.0
                            };
                            let width = (ui.available_width() - beside).max(120.0);
                            let response = ui
                                .vertical(|ui| {
                                    ui.set_width(width);
                                    let watched = widgets::watched(state, video);
                                    widgets::video_row(
                                        ui, state, video, None, watched, false, locale,
                                    )
                                })
                                .inner;
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                // Three buttons for a finger are taller than the row; its menu moves it.
                                if !tablet {
                                    let handle = ui
                                        .add(
                                            Icon::More
                                                .image(state.palette.secondary, 16.0)
                                                .sense(Sense::drag()),
                                        )
                                        .on_hover_text(tr(locale, "Drag to reorder"));
                                    handle.dnd_set_drag_payload(QueueDrag(video.id.clone()));
                                    ui.add_enabled_ui(index > 0, |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            Icon::ChevronUp,
                                            14.0,
                                            &tr(locale, "Move up"),
                                        )
                                        .clicked()
                                        {
                                            actions.push(Action::MoveQueue {
                                                from: index,
                                                to: index - 1,
                                            });
                                        }
                                    });
                                    ui.add_enabled_ui(index + 1 < state.queue.len(), |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            Icon::ChevronDown,
                                            14.0,
                                            &tr(locale, "Move down"),
                                        )
                                        .clicked()
                                        {
                                            actions.push(Action::MoveQueue {
                                                from: index,
                                                to: index + 1,
                                            });
                                        }
                                    });
                                }
                                if widgets::icon_button(
                                    ui,
                                    Icon::Close,
                                    14.0,
                                    &tr(locale, "Remove from queue"),
                                )
                                .clicked()
                                {
                                    actions.push(Action::Dequeue(video.id.clone()));
                                }
                            });
                            response
                        })
                    })
                    .inner;
                let response = row.inner;
                if response.middle_clicked()
                    || (response.clicked() && ui.input(|i| i.modifiers.command))
                {
                    actions.push(Action::OpenVideoTab(video.clone()));
                } else if response.clicked() {
                    actions.push(Action::Open(video.clone()));
                }
                if row.response.dnd_hover_payload::<QueueDrag>().is_some() {
                    ui.painter().hline(
                        row.response.rect.x_range(),
                        row.response.rect.top(),
                        Stroke::new(2.0, state.palette.accent),
                    );
                }
                if let Some(payload) = row.response.dnd_release_payload::<QueueDrag>()
                    && let Some(from) = state.queue.iter().position(|video| video.id == payload.0)
                {
                    actions.push(Action::MoveQueue { from, to: index });
                }
                response.context_menu(|ui| {
                    if index > 0 && ui.button(tr(locale, "Move up")).clicked() {
                        actions.push(Action::MoveQueue {
                            from: index,
                            to: index - 1,
                        });
                        ui.close();
                    }
                    if index + 1 < state.queue.len() && ui.button(tr(locale, "Move down")).clicked()
                    {
                        actions.push(Action::MoveQueue {
                            from: index,
                            to: index + 1,
                        });
                        ui.close();
                    }
                    if ui.button(tr(locale, "Remove from queue")).clicked() {
                        actions.push(Action::Dequeue(video.id.clone()));
                        ui.close();
                    }
                });
            }
        },
    );
    ui.add_space(24.0);
}

pub(super) fn up_next(ui: &mut Ui, state: &State, large: bool, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let watching = state.watching.as_ref().map(|video| video.id.as_str());
    let next: Vec<&Video> = state
        .up_next
        .iter()
        .filter(|video| Some(video.id.as_str()) != watching && !video.title.is_empty())
        .collect();
    if next.is_empty() {
        return;
    }
    widgets::section(
        ui,
        &state.palette,
        &tr(locale, "Up next"),
        Some(next.len()),
        |ui| {
            ui.push_id("watch-up-next", |ui| {
                if large {
                    results::video_rows_large(ui, state, next, actions);
                } else {
                    results::video_rows(ui, state, next, actions);
                }
            });
        },
    );
}

/// The recommended videos the watch page sent with the details.
pub(super) fn related(ui: &mut Ui, state: &State, large: bool, actions: &mut Vec<Action>) {
    let locale: Locale = state.settings.language;
    let Fetch::Ready(details) = &state.details else {
        return;
    };
    let watching = state.watching.as_ref().map(|video| video.id.as_str());
    let related: Vec<&Video> = details
        .related
        .iter()
        .filter(|video| Some(video.id.as_str()) != watching)
        .collect();
    if related.is_empty() {
        return;
    }
    widgets::section(
        ui,
        &state.palette,
        &tr(locale, "Related"),
        Some(related.len()),
        |ui| {
            ui.push_id("watch-related", |ui| {
                if large {
                    results::video_rows_large(ui, state, related, actions);
                } else {
                    results::video_rows(ui, state, related, actions);
                }
            });
        },
    );
}
