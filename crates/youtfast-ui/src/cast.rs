//! Choosing a TV, and its remote. Once connected the player's own controls and
//! the media keys steer the TV as well.

use crate::widgets;
use egui::RichText;
use youtfast_app::Action;
use youtfast_app::State;
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_appearance::theme::Palette;
use youtfast_cast::{Action as CastAction, Control, Device, Protocol, Step};
use youtfast_i18n::{gettext as tr, message};

/// The digits of a TV code.
const CODE: usize = 12;

pub fn show(ctx: &egui::Context, state: &mut State, actions: &mut Vec<Action>) {
    let mut open = state.cast.open
        && !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let locale = state.settings.language;
    let width = (ctx.content_rect().width() - 48.0).clamp(240.0, 420.0);
    // egui pins a non-resizable window at its remembered height, a
    // ScrollArea absorbs overflow instead of growing it, and the app
    // restores that height from its saved state, so a default-sized
    // window silently clipped the TV-code section even after an update.
    // Floor the picker at the height its full content needs in every
    // language instead; short viewports clamp the window and scroll.
    const PICKER_HEIGHT: f32 = 620.0;
    let height = (ctx.content_rect().height() - 100.0).max(120.0);
    let connected = state.cast.session.is_some();
    let floor = if connected {
        // Its buttons are taller for a finger.
        crate::tablet::target(ctx, 28.0) * 4.0 + 220.0
    } else {
        PICKER_HEIGHT
    };
    egui::Window::new(tr(locale, "Cast to TV"))
        // The remote is much smaller than the picker.
        .id(egui::Id::new(if connected {
            "cast-remote"
        } else {
            "cast-to-tv"
        }))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(width)
        .max_width(width)
        .default_height(floor)
        .min_height(floor)
        .max_height(height)
        .default_pos(ctx.content_rect().center() - egui::vec2(width / 2.0, 150.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| body(ui, state, actions));
        });
    // A button in it may have closed it.
    state.cast.open &= open;
}

fn note(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::regular(12.5))
            .color(palette.secondary),
    );
}

fn body(ui: &mut egui::Ui, state: &mut State, actions: &mut Vec<Action>) {
    let palette = state.palette;
    let locale = state.settings.language;
    ui.set_max_width((ui.ctx().content_rect().width() - 72.0).clamp(216.0, 396.0));
    if let Some(error) = state.cast.error {
        ui.colored_label(palette.accent, message(locale, error.message()));
        if state.cast.can_retry() {
            ui.add_space(4.0);
            retry(ui, &palette, locale, actions);
        }
        ui.add_space(8.0);
    }
    if state.cast.session.is_some() {
        remote(ui, state, actions);
    } else {
        picker(ui, state, actions);
    }
}

/// Tries the same TV once more, from the beginning.
fn retry(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: youtfast_i18n::Locale,
    actions: &mut Vec<Action>,
) {
    let label = tr(locale, "Retry");
    if widgets::button(ui, palette, &label, widgets::ButtonStyle::Primary).clicked() {
        actions.push(Action::Cast(CastAction::Retry));
    }
}

fn waiting(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(
            RichText::new(text)
                .font(theme::medium(13.5))
                .color(palette.text),
        );
    });
}

fn picker(ui: &mut egui::Ui, state: &mut State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = state.palette;
    let raised = widgets::on_card(&palette);
    let cast = &mut state.cast;
    if cast.starting() {
        let doing = match cast.step {
            None | Some(Step::Reaching) => tr(locale, "Waiting for the TV…"),
            Some(Step::Searching) => tr(locale, "The TV does not answer. Looking for it again…"),
            Some(Step::Opening) => tr(locale, "Opening YouTube on the TV…"),
            Some(Step::Joining | Step::NotOpen) => tr(locale, "Connecting to YouTube on the TV…"),
        };
        waiting(ui, &palette, &doing);
        ui.add_space(4.0);
        if cast.slow() {
            let why = if cast.step == Some(Step::Joining) {
                tr(
                    locale,
                    "YouTube's servers are slow to answer. Check the internet connection of this device, or try again.",
                )
            } else {
                tr(
                    locale,
                    "This takes longer than usual. Check that the TV is on and what it shows, or try again.",
                )
            };
            note(ui, &palette, &why);
            ui.add_space(8.0);
            retry(ui, &palette, locale, actions);
        }
        ui.add_space(4.0);
        if widgets::button(
            ui,
            &palette,
            &tr(locale, "Cancel"),
            widgets::ButtonStyle::Normal,
        )
        .clicked()
        {
            actions.push(Action::Cast(CastAction::Disconnect));
        }
        return;
    }
    match state.watching.as_ref().filter(|_| !cast.joins) {
        Some(video) => {
            note(ui, &palette, &tr(locale, "Send the current video:"));
            ui.add(
                egui::Label::new(
                    RichText::new(&video.title)
                        .font(theme::semibold(14.0))
                        .color(palette.text),
                )
                .truncate(),
            );
        }
        None => note(
            ui,
            &palette,
            &tr(locale, "Choose a TV. The videos you open then play there."),
        ),
    }
    ui.add_space(8.0);
    ui.add_enabled_ui(!cast.busy(), |ui| {
        widgets::card(ui, &palette, |ui| {
            for device in &cast.devices {
                tv_row(ui, &raised, locale, device, actions);
                ui.add_space(6.0);
            }
            if cast.scanning() {
                waiting(ui, &palette, &tr(locale, "Searching for TVs…"));
            } else {
                if cast.searched && cast.devices.is_empty() && cast.error.is_none() {
                    note(
                        ui,
                        &palette,
                        &tr(
                            locale,
                            "No TVs found. Turn the TV on, check that it is on the same network, or link it with a code below.",
                        ),
                    );
                    ui.add_space(6.0);
                }
                if widgets::button(
                    ui,
                    &raised,
                    &tr(locale, "Search for TVs"),
                    widgets::ButtonStyle::Normal,
                )
                .clicked()
                {
                    actions.push(Action::Cast(CastAction::Scan));
                }
            }
        });
        ui.add_space(10.0);
        // Works for any YouTube app (Apple TV, consoles, another network).
        widgets::card(ui, &palette, |ui| {
            ui.label(
                RichText::new(tr(locale, "Link a TV with a code"))
                    .font(theme::medium(13.5))
                    .color(palette.text),
            );
            note(
                ui,
                &palette,
                &tr(
                    locale,
                    "On the TV, open YouTube, then Settings, then Link with TV code. A linked TV stays in the list.",
                ),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let id = egui::Id::new("cast-code-input");
                let field = widgets::text_input(
                    ui,
                    &palette,
                    &mut cast.code,
                    widgets::TextInputConfig {
                        id,
                        width: 180.0,
                        hint: "123 456 789 012",
                        password: false,
                        monospace: true,
                        char_limit: None,
                    },
                );
                if field.changed() {
                    group_code(ui.ctx(), id, &mut cast.code);
                }
                let whole = cast.code.chars().filter(char::is_ascii_digit).count() == CODE;
                let entered =
                    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let link = widgets::button(
                    ui,
                    &raised,
                    &tr(locale, "Link TV"),
                    if whole {
                        widgets::ButtonStyle::Primary
                    } else {
                        widgets::ButtonStyle::Normal
                    },
                );
                if link.clicked() || entered {
                    // A code that is refused stays, to be corrected.
                    let code = if whole {
                        std::mem::take(&mut cast.code)
                    } else {
                        cast.code.clone()
                    };
                    actions.push(Action::Cast(CastAction::Link(code)));
                }
            });
        });
        ui.add_space(10.0);
        widgets::card(ui, &palette, |ui| {
            ui.label(
                RichText::new(tr(locale, "Find a TV by IP address"))
                    .font(theme::medium(13.5))
                    .color(palette.text),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let field = widgets::text_input(
                    ui,
                    &palette,
                    &mut cast.address,
                    widgets::TextInputConfig {
                        id: egui::Id::new("cast-ip-input"),
                        width: 180.0,
                        hint: "192.168.1.10",
                        password: false,
                        monospace: true,
                        char_limit: None,
                    },
                );
                let entered =
                    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if widgets::button(
                    ui,
                    &raised,
                    &tr(locale, "Find TV"),
                    widgets::ButtonStyle::Normal,
                )
                .clicked()
                    || entered
                {
                    actions.push(Action::Cast(CastAction::FindYouTube(cast.address.clone())));
                }
            });
        });
    });
    ui.add_space(8.0);
    note(
        ui,
        &palette,
        &tr(locale, "The TV uses its YouTube app and account."),
    );
}

/// One TV: the whole row chooses it. A linked one can be forgotten.
fn tv_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: youtfast_i18n::Locale,
    device: &Device,
    actions: &mut Vec<Action>,
) {
    let linked = matches!(device.protocol, Protocol::Linked { .. });
    let height = crate::tablet::target(ui.ctx(), 40.0);
    ui.horizontal(|ui| {
        let forget = if linked { height + 6.0 } else { 0.0 };
        let size = egui::vec2((ui.available_width() - forget).max(60.0), height);
        let (rect, row) = ui.allocate_exact_size(size, egui::Sense::click());
        row.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &device.name)
        });
        let row = row.on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if row.hovered() || row.has_focus() {
            palette.surface_hover
        } else {
            palette.surface
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(10), fill);
        let icon = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            egui::vec2(20.0, 20.0),
        );
        Icon::Cast.image(palette.text, 20.0).paint_at(ui, icon);
        let mut job = egui::text::LayoutJob::simple_singleline(
            device.name.clone(),
            theme::medium(14.0),
            palette.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 54.0).max(10.0));
        let name = ui.painter().layout_job(job);
        ui.painter().galley(
            egui::pos2(rect.left() + 42.0, rect.center().y - name.size().y / 2.0),
            name,
            palette.text,
        );
        if row.clicked() {
            actions.push(Action::Cast(CastAction::Start(device.clone())));
        }
        if linked
            && widgets::icon_button(ui, Icon::Close, 16.0, &tr(locale, "Forget this TV")).clicked()
        {
            actions.push(Action::Cast(CastAction::Forget(device.clone())));
        }
    });
}

/// Shows a TV code in threes, as the TV does, with the cursor kept at its digit.
fn group_code(ctx: &egui::Context, id: egui::Id, code: &mut String) {
    let mut edit = egui::TextEdit::load_state(ctx, id);
    let at = edit
        .as_ref()
        .and_then(|edit| edit.cursor.char_range())
        .map_or(usize::MAX, |range| usize::from(range.primary.index));
    let before = code
        .chars()
        .take(at)
        .filter(char::is_ascii_digit)
        .count()
        .min(CODE);
    let digits: Vec<char> = code
        .chars()
        .filter(char::is_ascii_digit)
        .take(CODE)
        .collect();
    *code = digits
        .chunks(3)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(edit) = &mut edit {
        let cursor = egui::text::CCursor::new(before + before.saturating_sub(1) / 3);
        edit.cursor
            .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
        egui::TextEdit::store_state(ctx, id, edit.clone());
    }
}

fn remote(ui: &mut egui::Ui, state: &mut State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = state.palette;
    let raised = widgets::on_card(&palette);
    let busy = state.cast.busy();
    let Some(session) = &state.cast.session else {
        return;
    };
    let tall = crate::tablet::target(ui.ctx(), 28.0);
    let command = |ui: &mut egui::Ui, label: &'static str, strong: bool| {
        let (font, color, fill) = if strong {
            (theme::semibold(13.0), palette.window, palette.text)
        } else {
            (theme::medium(13.0), palette.text, raised.surface)
        };
        let button = egui::Button::new(
            RichText::new(tr(locale, label).as_ref())
                .font(font)
                .color(color),
        )
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(14))
        .min_size(egui::vec2(0.0, tall));
        ui.add(button).clicked()
    };
    let when_free = |ui: &mut egui::Ui, label: &'static str, strong: bool| {
        ui.add_enabled_ui(!busy, |ui| command(ui, label, strong))
            .inner
    };
    // Leaving the TV works at any time, also while it is asked to stop.
    ui.scope(|ui| {
        widgets::card(ui, &palette, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&session.device.name)
                        .font(theme::semibold(14.5))
                        .color(palette.text),
                );
                let (label, color) = if session.lost {
                    ("Reconnecting to the TV…", palette.warning)
                } else if session.video.is_none() {
                    ("Connected", palette.green)
                } else if !session.confirmed {
                    ("Loading on the TV…", palette.warning)
                } else if session.stopped {
                    ("No video on the TV", palette.secondary)
                } else if session.status.paused {
                    ("Paused on the TV", palette.secondary)
                } else {
                    ("Playing on the TV", palette.green)
                };
                widgets::status_pill(ui, &tr(locale, label), color);
            });
            match &session.video {
                Some(video) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&video.title)
                                .font(theme::regular(12.5))
                                .color(palette.secondary),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&video.title);
                    if session.slow() {
                        note(
                            ui,
                            &palette,
                            &tr(
                                locale,
                                "The TV has not started the video. Open YouTube on the TV or answer what it asks, or try again.",
                            ),
                        );
                        ui.add_space(4.0);
                        retry(ui, &palette, locale, actions);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                        let toggle = if session.status.paused {
                            ("Play", Control::Play)
                        } else {
                            ("Pause", Control::Pause)
                        };
                        for (label, control) in [
                            toggle,
                            ("−10 s on TV", Control::Rewind),
                            ("+10 s on TV", Control::Forward),
                        ] {
                            if when_free(ui, label, false) {
                                actions.push(Action::Cast(CastAction::Control(control)));
                            }
                        }
                    });
                }
                None => note(ui, &palette, &tr(locale, session.shows())),
            }
            if session.closed {
                // Nothing there to steer.
                ui.add_space(4.0);
                if command(ui, "Disconnect", false) {
                    actions.push(Action::Cast(CastAction::Disconnect));
                }
                return;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                for (label, control) in [
                    ("TV volume −", Control::VolumeDown),
                    ("TV volume +", Control::VolumeUp),
                ] {
                    if when_free(ui, label, false) {
                        actions.push(Action::Cast(CastAction::Control(control)));
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                if when_free(ui, "Stop on TV", true) {
                    actions.push(Action::Cast(CastAction::Control(Control::Stop)));
                }
                if command(ui, "Disconnect; keep TV playing", false) {
                    actions.push(Action::Cast(CastAction::Disconnect));
                }
            });
        });
        ui.add_space(8.0);
        note(
            ui,
            &palette,
            &tr(
                locale,
                "The player's controls and the media keys steer the TV too.",
            ),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use youtfast_cast::{Device, Error, Reply, Request};
    use youtfast_core::model::Video;
    use youtfast_i18n::Locale;

    fn device() -> Device {
        Device {
            protocol: youtfast_cast::Protocol::GoogleCast,
            host: "192.168.1.20".parse().unwrap(),
            name: "Living room TV".into(),
        }
    }

    fn fixture() -> State {
        let mut state = State {
            watching: Some(Video::from_id("abcdefghijk".into())),
            ..Default::default()
        };
        state.cast.prepare(CastAction::Open, None, 0.0, 0);
        state.cast.finish(Reply::Found(device()));
        state.cast.finish(Reply::Scanned(Ok(())));
        state.cast.open = true;
        state
    }

    fn render(
        ctx: &egui::Context,
        state: &mut State,
        size: egui::Vec2,
        events: Vec<egui::Event>,
        actions: &mut Vec<Action>,
    ) -> Vec<(String, egui::Pos2)> {
        if !ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::new("cast-test-fonts"))
                .unwrap_or(false)
        }) {
            youtfast_appearance::theme::install_fonts(ctx);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("cast-test-fonts"), true));
        }
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| show(ui.ctx(), state, actions),
        );
        let text = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some((
                        text.galley.text().to_owned(),
                        text.pos + text.galley.size() / 2.0,
                    ))
                } else {
                    None
                }
            })
            .collect();
        output.textures_delta.clear();
        text
    }

    fn click(ctx: &egui::Context, state: &mut State, at: egui::Pos2, actions: &mut Vec<Action>) {
        for pressed in [true, false] {
            render(
                ctx,
                state,
                egui::vec2(900.0, 800.0),
                vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                actions,
            );
        }
    }

    #[test]
    fn enter_submits_only_the_focused_picker_field() {
        for (field, expected) in [
            ("cast-ip-input", CastAction::FindYouTube("192.0.2.1".into())),
            (
                "cast-code-input",
                CastAction::Link("123 456 789 012".into()),
            ),
        ] {
            let ctx = egui::Context::default();
            let mut state = fixture();
            let mut actions = Vec::new();
            let size = egui::vec2(900., 800.);
            state.cast.address = "192.0.2.1".into();
            state.cast.code = "123 456 789 012".into();
            render(&ctx, &mut state, size, vec![], &mut actions);
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(field)));
            render(&ctx, &mut state, size, vec![], &mut actions);
            render(
                &ctx,
                &mut state,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                &mut actions,
            );
            assert_eq!(actions, vec![Action::Cast(expected)]);
        }
    }

    #[test]
    fn escape_dismisses_picker_without_remote_actions() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        state.cast.open = true;
        let mut actions = Vec::new();
        render(
            &ctx,
            &mut state,
            egui::vec2(900., 800.),
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut actions,
        );
        assert!(!state.cast.open);
        assert!(actions.is_empty());
    }

    #[test]
    fn selecting_a_rendered_tv_sends_the_current_video_and_disables_duplicate_commands() {
        let ctx = egui::Context::default();
        let mut state = fixture();
        let mut actions = Vec::new();
        render(
            &ctx,
            &mut state,
            egui::vec2(900.0, 800.0),
            vec![],
            &mut actions,
        );
        let labels = render(
            &ctx,
            &mut state,
            egui::vec2(900.0, 800.0),
            vec![],
            &mut actions,
        );
        let at = labels
            .iter()
            .find(|(text, _)| text == "Living room TV")
            .unwrap()
            .1;
        click(&ctx, &mut state, at, &mut actions);
        assert_eq!(actions, vec![Action::Cast(CastAction::Start(device()))]);
        let Action::Cast(action) = actions.remove(0) else {
            unreachable!()
        };
        assert!(matches!(
            state.cast.prepare(action, state.watching.as_ref(), 84.0, 7),
            Some(Request::Start { seconds: 84, .. })
        ));
        click(&ctx, &mut state, at, &mut actions);
        assert!(actions.is_empty());
    }

    #[test]
    fn rendered_remote_controls_target_the_tv_and_distinguish_stop_from_disconnect() {
        for (label, expected) in [
            ("Pause", CastAction::Control(Control::Pause)),
            ("+10 s on TV", CastAction::Control(Control::Forward)),
            ("TV volume +", CastAction::Control(Control::VolumeUp)),
            ("Stop on TV", CastAction::Control(Control::Stop)),
            ("Disconnect; keep TV playing", CastAction::Disconnect),
        ] {
            let ctx = egui::Context::default();
            let mut state = fixture();
            state
                .cast
                .prepare(CastAction::Start(device()), state.watching.as_ref(), 0.0, 1);
            state.cast.finish(Reply::Started {
                attempt: 1,
                device: device(),
                video: Some("abcdefghijk".into()),
                result: Ok(()),
            });
            state.cast.open = true;
            let mut actions = Vec::new();
            render(
                &ctx,
                &mut state,
                egui::vec2(900.0, 800.0),
                vec![],
                &mut actions,
            );
            let labels = render(
                &ctx,
                &mut state,
                egui::vec2(900.0, 800.0),
                vec![],
                &mut actions,
            );
            let at = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("missing {label}"))
                .1;
            click(&ctx, &mut state, at, &mut actions);
            assert_eq!(actions, vec![Action::Cast(expected)]);
        }
    }

    #[test]
    fn an_empty_search_renders_recovery_in_both_themes_and_languages() {
        for locale in [Locale::English, Locale::PortugueseBrazil] {
            for light in [false, true] {
                for error in [None, Some(Error::Unavailable)] {
                    let ctx = egui::Context::default();
                    let mut state = fixture();
                    state.settings.language = locale;
                    state.palette = if light {
                        youtfast_appearance::theme::Palette::light()
                    } else {
                        youtfast_appearance::theme::Palette::dark()
                    };
                    youtfast_appearance::theme::apply(&ctx, &state.palette);
                    state.cast.devices.clear();
                    state.cast.error = error;
                    let mut actions = Vec::new();
                    let size = egui::vec2(480.0, 650.0);
                    render(&ctx, &mut state, size, vec![], &mut actions);
                    let labels = render(&ctx, &mut state, size, vec![], &mut actions);
                    let empty = "No TVs found. Turn the TV on, check that it is on the same network, or link it with a code below.";
                    let expected = error.map_or(empty, Error::message);
                    for label in ["Search for TVs", expected] {
                        assert!(
                            labels
                                .iter()
                                .any(|(text, _)| text == message(locale, label).as_ref()),
                            "missing {label} for error={error:?}"
                        );
                    }
                    assert!(actions.is_empty());
                }
            }
        }
    }

    #[test]
    fn a_code_is_shown_in_threes_and_stops_at_twelve_digits() {
        let ctx = egui::Context::default();
        for (typed, shown) in [
            ("1", "1"),
            ("1234", "123 4"),
            ("123-456 789012", "123 456 789 012"),
            ("1234567890123", "123 456 789 012"),
            ("abc", ""),
        ] {
            let mut code = typed.to_owned();
            group_code(&ctx, egui::Id::new("code"), &mut code);
            assert_eq!(code, shown);
        }
    }

    #[test]
    fn typing_a_code_digit_by_digit_keeps_the_order() {
        let ctx = egui::Context::default();
        let mut state = fixture();
        let mut actions = Vec::new();
        let size = egui::vec2(900.0, 800.0);
        render(&ctx, &mut state, size, vec![], &mut actions);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("cast-code-input")));
        render(&ctx, &mut state, size, vec![], &mut actions);
        for digit in "123456789012".chars() {
            let typed = vec![egui::Event::Text(digit.to_string())];
            render(&ctx, &mut state, size, typed, &mut actions);
        }
        assert_eq!(state.cast.code, "123 456 789 012");
    }

    #[test]
    fn the_code_box_stays_in_sight_when_the_keyboard_takes_half_the_screen() {
        for (before, after) in [((1280.0, 800.0), 428.0), ((800.0, 1280.0), 908.0)] {
            for id in ["cast-code-input", "cast-ip-input"] {
                let ctx = egui::Context::default();
                let mut state = fixture();
                let mut actions = Vec::new();
                let (wide, high) = before;
                for _ in 0..3 {
                    render(
                        &ctx,
                        &mut state,
                        egui::vec2(wide, high),
                        vec![],
                        &mut actions,
                    );
                }
                ctx.memory_mut(|m| m.request_focus(egui::Id::new(id)));
                render(
                    &ctx,
                    &mut state,
                    egui::vec2(wide, high),
                    vec![],
                    &mut actions,
                );
                let mut labels = Vec::new();
                for _ in 0..4 {
                    labels = render(
                        &ctx,
                        &mut state,
                        egui::vec2(wide, after),
                        vec![],
                        &mut actions,
                    );
                }
                let button = if id == "cast-ip-input" {
                    "Find TV"
                } else {
                    "Link TV"
                };
                // What the scroll area clips is not painted.
                let at = labels.iter().find(|(text, _)| text == button);
                let at = at
                    .unwrap_or_else(|| panic!("{button} is out of sight at {after}"))
                    .1;
                assert!(at.y < after - 10.0, "{button} at {at} of {after}");
                assert!(ctx.memory(|m| m.has_focus(egui::Id::new(id))));
            }
        }
    }

    #[test]
    fn a_linked_tv_can_be_forgotten_and_a_start_cancelled() {
        let ctx = egui::Context::default();
        let mut state = fixture();
        let tv = youtfast_cast::linked("synthetic".into(), "Attic TV".into());
        state.cast.devices = vec![tv.clone()];
        let mut actions = Vec::new();
        let size = egui::vec2(900.0, 800.0);
        let find = |labels: &[(String, egui::Pos2)], label: &str| {
            labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("missing {label}"))
                .1
        };
        render(&ctx, &mut state, size, vec![], &mut actions);
        let labels = render(&ctx, &mut state, size, vec![], &mut actions);
        click(&ctx, &mut state, find(&labels, "Attic TV"), &mut actions);
        assert_eq!(actions, [Action::Cast(CastAction::Start(tv.clone()))]);
        actions.clear();
        state
            .cast
            .prepare(CastAction::Start(tv), state.watching.as_ref(), 0.0, 1);
        render(&ctx, &mut state, size, vec![], &mut actions);
        let labels = render(&ctx, &mut state, size, vec![], &mut actions);
        click(&ctx, &mut state, find(&labels, "Cancel"), &mut actions);
        assert_eq!(actions, [Action::Cast(CastAction::Disconnect)]);
    }

    #[test]
    fn a_failed_start_offers_a_retry_and_a_pending_stop_can_be_left() {
        let ctx = egui::Context::default();
        let mut state = fixture();
        let size = egui::vec2(900.0, 800.0);
        let mut actions = Vec::new();
        let mut press = |state: &mut State, label: &str| {
            actions.clear();
            render(&ctx, state, size, vec![], &mut actions);
            render(&ctx, state, size, vec![], &mut actions);
            let labels = render(&ctx, state, size, vec![], &mut actions);
            let at = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("missing {label}"))
                .1;
            click(&ctx, state, at, &mut actions);
            actions.clone()
        };
        let start = |state: &mut State, attempt, result| {
            let action = if attempt == 1 {
                CastAction::Start(device())
            } else {
                CastAction::Retry
            };
            let video = state.watching.clone();
            state.cast.prepare(action, video.as_ref(), 0.0, 1);
            state.cast.finish(Reply::Started {
                attempt,
                device: device(),
                video: Some("abcdefghijk".into()),
                result,
            });
        };
        start(&mut state, 1, Err(Error::NotReachable));
        assert_eq!(
            press(&mut state, "Retry"),
            [Action::Cast(CastAction::Retry)]
        );
        start(&mut state, 2, Ok(()));
        state.cast.open = true;
        let stop = CastAction::Control(Control::Stop);
        state.cast.prepare(stop, None, 0.0, 1);
        assert!(state.cast.busy());
        assert_eq!(
            press(&mut state, "Disconnect; keep TV playing"),
            [Action::Cast(CastAction::Disconnect)]
        );
    }

    #[test]
    fn link_tv_stays_clickable_without_scrolling_at_typical_sizes() {
        // The app's own faces decide the real line heights; without them
        // the test fonts are short enough to hide the clipped section.
        for locale in [
            Locale::English,
            Locale::PortugueseBrazil,
            Locale::Spanish,
            Locale::French,
            Locale::German,
            Locale::Italian,
        ] {
            let ctx = egui::Context::default();
            youtfast_appearance::theme::install_fonts(&ctx);
            let mut state = fixture();
            state.settings.language = locale;
            state.palette = youtfast_appearance::theme::Palette::dark();
            youtfast_appearance::theme::apply(&ctx, &state.palette);
            state.cast.devices.clear();
            state.watching.as_mut().unwrap().title =
                "Travel around the world — a native experience for watching and discovering".into();
            let mut actions = Vec::new();
            render(
                &ctx,
                &mut state,
                egui::vec2(1280.0, 800.0),
                vec![],
                &mut actions,
            );
            let labels = render(
                &ctx,
                &mut state,
                egui::vec2(1280.0, 800.0),
                vec![],
                &mut actions,
            );
            // egui culls clipped widgets from the tessellation, so a
            // scrolled-out TV-code button has no painted label at all.
            let Some(at) = labels
                .iter()
                .find(|(text, _)| text == tr(locale, "Link TV").as_ref())
                .map(|(_, at)| *at)
            else {
                panic!("the TV-code section is clipped for {locale:?}");
            };
            // The dialog's own rect is the visible region: a label below it
            // is behind the scroll, which is what the reported dialog did.
            let rect = ctx.memory(|memory| memory.area_rect(egui::Id::new("cast-to-tv")));
            assert!(
                rect.is_some_and(|rect| at.y + 10.0 < rect.bottom() - 24.0 && at.y > rect.top()),
                "the TV-code section is clipped behind the scroll for {locale:?}"
            );
            click(&ctx, &mut state, at, &mut actions);
            assert!(
                actions
                    .iter()
                    .any(|action| matches!(action, Action::Cast(CastAction::Link(_)))),
                "the TV-code button does not respond for {locale:?}"
            );
        }
    }

    #[test]
    fn stop_on_tv_is_clickable_without_scrolling_at_the_minimum_window_size() {
        let ctx = egui::Context::default();
        let mut state = fixture();
        state.settings.language = Locale::PortugueseBrazil;
        state.watching.as_mut().unwrap().title =
            "Travel around the world — a native experience for watching and discovering".into();
        state
            .cast
            .prepare(CastAction::Start(device()), state.watching.as_ref(), 0.0, 1);
        state.cast.finish(Reply::Started {
            attempt: 1,
            device: device(),
            video: Some("abcdefghijk".into()),
            result: Ok(()),
        });
        state.cast.open = true;
        let size = egui::vec2(480.0, 360.0);
        let mut actions = Vec::new();
        render(&ctx, &mut state, size, vec![], &mut actions);
        let labels = render(&ctx, &mut state, size, vec![], &mut actions);
        let at = labels
            .iter()
            .find(|(text, _)| text == "Parar na TV")
            .unwrap()
            .1;
        assert!(at.y < 340.0);
        for pressed in [true, false] {
            render(
                &ctx,
                &mut state,
                size,
                vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut actions,
            );
        }
        assert_eq!(
            actions,
            vec![Action::Cast(CastAction::Control(Control::Stop))]
        );
    }
}
