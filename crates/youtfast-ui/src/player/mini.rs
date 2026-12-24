//! The floating corner miniplayer shown when navigating away from the watch page.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, UiBuilder, vec2};
use youtfast_i18n::{Locale, gettext as tr};

use super::surface::{on_video_style, picture_rounded, progress_strip, video_context_menu};
use super::{focused_control, keyboard_video_focus};
use youtfast_app::{Action, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_mpv::{Status, VideoSurface};

/// The mini player's widest, and the most of the window it takes.
const MINI_WIDTH: f32 = 360.0;
const MINI_SHARE: f32 = 0.4;

fn mini_control(response: egui::Response, id: egui::Id) -> bool {
    response.ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<egui::Id>>(id)
            .push(response.id);
    });
    response.clicked()
}

const MINI_RECT_ID: &str = "mini-player-shown-rect";

/// The miniplayer window's rectangle when it was drawn on the current frame.
pub(crate) fn active_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|data| data.get_temp::<(u64, Rect)>(egui::Id::new(MINI_RECT_ID)))
        .filter(|(frame, _)| *frame == ctx.cumulative_frame_nr())
        .map(|(_, rect)| rect)
}

/// Says that the video of another page is drawn in `rect`, so notices stay clear of it.
pub(crate) fn set_active_rect(ctx: &egui::Context, rect: Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(MINI_RECT_ID), (frame, rect)));
}

/// The corner player other pages show while a video is open: a rounded
/// video box with play, close and back-to-the-page over it on hover, and a
/// thin progress line along its bottom edge. A click on the picture goes
/// back to the watch page.
pub fn mini(
    ctx: &egui::Context,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let (Some(watching), Some(status)) = (&state.watching, status) else {
        return;
    };
    if status.idle {
        return;
    }
    let palette = &state.palette;
    let spec = state.applied_interface_style.spec();
    let width = (ctx.content_rect().width() * MINI_SHARE).clamp(220.0, MINI_WIDTH);
    let height = width * 9.0 / 16.0;
    let position = ctx.content_rect().right_bottom() - vec2(width + 20.0, height + 20.0);
    let frame = egui::Frame::new()
        .fill(Color32::BLACK)
        .corner_radius(CornerRadius::same(spec.mini_radius))
        .inner_margin(egui::Margin::same(spec.mini_frame_pad))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(150),
        });
    let shown = egui::Window::new(tr(locale, "Miniplayer"))
        .id(egui::Id::new("mini-player"))
        .title_bar(false)
        .frame(frame)
        .default_pos(position)
        .default_size(vec2(width, height))
        .min_width(200.0)
        .max_width((ctx.content_rect().width() - 32.0).max(200.0))
        .resizable([true, false])
        .collapsible(false)
        .show(ctx, |ui| {
            let width = ui.available_width().max(180.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let height = width * 9.0 / 16.0;
            let pic_r = spec
                .mini_radius
                .saturating_sub(spec.mini_frame_pad.max(0) as u8);
            let radius = CornerRadius::same(pic_r);
            let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::new("mini-video-keyboard-focus"), response.id)
            });
            picture_rounded(ui, rect, radius, state, Some(status), surface);
            video_context_menu(&response, state, status, actions);
            let mut control_clicked = false;
            let mini_controls = egui::Id::new("mini-player-control-focus");
            let keyboard_focus = keyboard_video_focus(&response);
            let controls_visible = ui.rect_contains_pointer(rect)
                || status.paused
                || keyboard_focus
                || focused_control(ctx, mini_controls);
            let overlay_fade =
                ctx.animate_bool(egui::Id::new("mini-player-overlay-fade"), controls_visible);
            if overlay_fade > 0.0 {
                ui.painter().rect_filled(
                    rect,
                    radius,
                    Color32::from_black_alpha((120.0 * overlay_fade) as u8),
                );
            }
            // The part played, along the picture's bottom edge.
            if let Some(action) = progress_strip(
                ui,
                rect,
                pic_r,
                status.position,
                status.duration,
                state.watching_live(),
                palette.accent,
            ) {
                control_clicked = true;
                actions.push(action);
            }
            if controls_visible {
                ctx.data_mut(|data| data.insert_temp(mini_controls, Vec::<egui::Id>::new()));
                let mut over = ui.new_child(UiBuilder::new().max_rect(rect));
                on_video_style(&mut over);
                let place = |size: f32, center: egui::Pos2| {
                    UiBuilder::new().max_rect(Rect::from_center_size(
                        center,
                        vec2(size + 12.0, size + 12.0),
                    ))
                };
                over.painter()
                    .circle_filled(rect.center(), 24.0, Color32::from_black_alpha(145));
                let (icon, hint) = if status.paused {
                    (Icon::Play, tr(locale, "Play"))
                } else {
                    (Icon::Pause, tr(locale, "Pause"))
                };
                if over
                    .scope_builder(place(32.0, rect.center()), |ui| {
                        mini_control(
                            crate::widgets::icon_button(ui, icon, 32.0, &hint),
                            mini_controls,
                        )
                    })
                    .inner
                {
                    control_clicked = true;
                    actions.push(Action::TogglePause);
                }
                let mute = rect.right_top() + vec2(-52.0, 20.0);
                let (icon, hint) =
                    super::controls::volume_icon(status.muted, status.volume, locale);
                if over
                    .scope_builder(place(18.0, mute), |ui| {
                        mini_control(
                            crate::widgets::icon_button(ui, icon, 18.0, &hint),
                            mini_controls,
                        )
                    })
                    .inner
                {
                    control_clicked = true;
                    actions.push(Action::ToggleMute);
                }
                if ui.rect_contains_pointer(rect) {
                    let title = Rect::from_min_max(
                        rect.left_top() + vec2(74.0, 5.0),
                        rect.right_top() + vec2(-74.0, 35.0),
                    );
                    over.put(
                        title,
                        egui::Label::new(
                            egui::RichText::new(state.display_title(watching))
                                .font(theme::medium(13.0))
                                .color(Color32::WHITE),
                        )
                        .truncate()
                        .selectable(false),
                    );
                }
                let previous = state.previous_video();
                let next = state.next_video();
                for (offset, available, icon, hint, action) in [
                    (
                        -64.0,
                        previous.is_some(),
                        Icon::ChevronLeft,
                        tr(locale, "Previous video"),
                        Action::PlayPrevious,
                    ),
                    (
                        64.0,
                        next.is_some() || state.playing_more.is_some(),
                        Icon::SkipForward,
                        tr(locale, "Next video"),
                        Action::PlayNext,
                    ),
                ] {
                    if available
                        && over
                            .scope_builder(place(22.0, rect.center() + vec2(offset, 0.0)), |ui| {
                                mini_control(
                                    crate::widgets::icon_button(ui, icon, 22.0, &hint),
                                    mini_controls,
                                )
                            })
                            .inner
                    {
                        control_clicked = true;
                        actions.push(action);
                    }
                }
                let corner = rect.right_top() + vec2(-20.0, 20.0);
                if over
                    .scope_builder(place(18.0, corner), |ui| {
                        mini_control(
                            crate::widgets::icon_button(
                                ui,
                                Icon::Close,
                                18.0,
                                &tr(locale, "Close and pause"),
                            ),
                            mini_controls,
                        )
                    })
                    .inner
                {
                    control_clicked = true;
                    actions.push(Action::CloseMiniPlayer);
                }
                let corner = rect.left_top() + vec2(20.0, 20.0);
                if over
                    .scope_builder(place(18.0, corner), |ui| {
                        mini_control(
                            crate::widgets::icon_button(
                                ui,
                                Icon::MiniPlayer,
                                18.0,
                                &tr(locale, "Back to the video"),
                            ),
                            mini_controls,
                        )
                    })
                    .inner
                {
                    control_clicked = true;
                    actions.push(Action::ReturnToWatch);
                }
                let pop_out = rect.left_top() + vec2(52.0, 20.0);
                if over
                    .scope_builder(place(18.0, pop_out), |ui| {
                        mini_control(
                            crate::widgets::icon_button(
                                ui,
                                Icon::ExternalLink,
                                18.0,
                                &tr(locale, "Picture-in-picture (p)"),
                            ),
                            mini_controls,
                        )
                    })
                    .inner
                {
                    control_clicked = true;
                    actions.push(Action::TogglePip);
                }
            }
            if spec.mini_frame_pad > 0 {
                ui.painter().rect_stroke(
                    rect.expand(1.5),
                    CornerRadius::same(theme::RADIUS),
                    Stroke::new(3.5, Color32::BLACK),
                    egui::StrokeKind::Middle,
                );
                ui.painter().rect_stroke(
                    rect.expand(3.0),
                    CornerRadius::same(spec.mini_radius),
                    Stroke::new(1.0, palette.outline),
                    egui::StrokeKind::Inside,
                );
            } else {
                ui.painter().rect_stroke(
                    rect,
                    radius,
                    Stroke::new(1.0, Color32::from_white_alpha(34)),
                    egui::StrokeKind::Inside,
                );
            }
            if !control_clicked && response.clicked() {
                actions.push(Action::ReturnToWatch);
            }
        });
    if let Some(inner) = shown {
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(MINI_RECT_ID), (frame, inner.response.rect))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;
    use youtfast_core::model::Video;

    #[test]
    fn keyboard_focus_reveals_and_keeps_miniplayer_controls() {
        let ctx = egui::Context::default();
        let state = State {
            view: youtfast_core::model::View::Home,
            watching: Some(Video::from_id("aaaaaaaaaaa".into())),
            ..State::default()
        };
        let status = Status {
            idle: false,
            paused: false,
            ..Status::default()
        };
        let mut actions = Vec::new();
        let mut draw = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| mini(ui.ctx(), &state, Some(&status), None, &mut actions),
            );
            output.textures_delta.clear();
        };
        draw(vec![]);
        let tab = || egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![tab()]);
        draw(vec![]);
        let video = ctx
            .data(|data| data.get_temp::<egui::Id>(egui::Id::new("mini-video-keyboard-focus")))
            .unwrap();
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(video));
        let controls = ctx
            .data(|data| data.get_temp::<Vec<egui::Id>>(egui::Id::new("mini-player-control-focus")))
            .expect("miniplayer controls are visible");
        assert!(!controls.is_empty());
        draw(vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        draw(vec![tab()]);
        draw(vec![]);
        assert!(focused_control(
            &ctx,
            egui::Id::new("mini-player-control-focus")
        ));
        draw(vec![]);
        assert!(focused_control(
            &ctx,
            egui::Id::new("mini-player-control-focus")
        ));
        draw(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(actions, vec![Action::TogglePause]);
    }

    #[test]
    fn mini_player_is_a_frameless_rounded_video_box() {
        fn has_text(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(_) => true,
                egui::Shape::Vec(shapes) => shapes.iter().any(has_text),
                _ => false,
            }
        }
        fn has_rounded_rect(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Rect(rect) => rect.corner_radius != CornerRadius::ZERO,
                egui::Shape::Vec(shapes) => shapes.iter().any(has_rounded_rect),
                _ => false,
            }
        }
        let mut video = Video::from_id("aaaaaaaaaaa".to_owned());
        video.title = "Hidden Title".to_owned();
        video.channel = Some("Hidden Channel".to_owned());
        let state = State {
            watching: Some(video),
            ..State::default()
        };
        let status = Status {
            duration: 120.0,
            position: 30.0,
            ..Status::default()
        };
        let ctx = egui::Context::default();
        youtfast_appearance::theme::install_fonts(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        let mut mini_shapes = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let mut actions = Vec::new();
                    mini(ui.ctx(), &state, Some(&status), None, &mut actions);
                },
            );
            mini_shapes = output.shapes.into_iter().map(|shape| shape.shape).collect();
            output.textures_delta.clear();
        }
        assert!(!mini_shapes.is_empty());
        assert!(mini_shapes.iter().all(|shape| !has_text(shape)));
        assert!(mini_shapes.iter().any(has_rounded_rect));
    }
}
