//! Video surface painting, loading spinner, gradient shade, and context menu.

use std::time::Duration;

use egui::{Color32, CornerRadius, Mesh, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};
use youtfast_i18n::{Locale, gettext as tr};

use youtfast_app::player::PictureStatus;
use youtfast_app::{Action, State};
use youtfast_appearance::theme;
use youtfast_core::util;
use youtfast_mpv::{Status, VideoSurface};

/// Repaint cadence for the buffering spinner (~30 fps instead of monitor rate).
const SPINNER_FRAME: Duration = Duration::from_millis(33);

/// The gradient behind them, taller than the strip.
const SHADE: f32 = 140.0;

pub(super) fn video_context_menu(
    response: &egui::Response,
    state: &State,
    status: &Status,
    actions: &mut Vec<Action>,
) {
    let locale: Locale = state.settings.language;
    let Some(video) = &state.watching else {
        return;
    };
    response.context_menu(|ui| {
        if ui.button(tr(locale, "Copy video URL")).clicked() {
            actions.push(Action::CopyLink(video.url()));
            ui.close();
        }
        if ui
            .button(tr(locale, "Copy video URL at current time"))
            .clicked()
        {
            actions.push(Action::CopyLink(util::video_link(
                &video.id,
                Some(status.position.max(0.0) as u64),
            )));
            ui.close();
        }
        let mut looping = state.playback_loop || video.short;
        if ui
            .add_enabled(
                !video.short,
                egui::Checkbox::new(&mut looping, tr(locale, "Loop video")),
            )
            .changed()
        {
            actions.push(Action::ToggleLoop);
        }
        if ui.button(tr(locale, "Open in browser")).clicked() {
            actions.push(Action::OpenUrl(video.url()));
            ui.close();
        }
    });
}

/// The picture, or the error over black, and the spinner while it opens or
/// waits for the network.
pub(crate) fn picture(
    ui: &mut Ui,
    rect: Rect,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
) {
    picture_rounded(ui, rect, CornerRadius::ZERO, state, status, surface);
}

/// Whether the player is still opening the selected video.
fn opening(status: &PictureStatus, waiting_for_frame: bool, audio_only: bool) -> bool {
    if audio_only {
        return false;
    }
    // The spinner lasts until the video's first frame, not merely until its
    // audio starts. A file with no video track never gets a frame, and a
    // failed renderer never will, so neither keeps it spinning.
    let waiting = waiting_for_frame && !status.paused && (status.idle || status.has_video);
    waiting || (!status.idle && (status.buffering || (status.position <= 0.0 && !status.paused)))
}

/// Inputs needed to draw the picture surface (video, audio-only cover, error,
/// or opening spinner) from either [`State`] or a detached PiP snapshot.
pub(super) struct PictureContent<'a> {
    pub locale: Locale,
    pub audio_only: bool,
    pub thumbnail: Option<&'a str>,
    pub player_error: Option<&'a str>,
    pub retry_hint: Option<&'a str>,
    pub demo_synthetic_images: bool,
    /// The size of the pictures while the video moves: [`VideoSurface::paint_held`].
    pub held: Option<egui::Vec2>,
    /// The still picture over a video that has none of its own yet, and how much of it is left.
    pub poster: Option<(egui::Image<'static>, f32)>,
    /// The TV that plays the video instead.
    pub tv: Option<&'a str>,
}

pub(crate) fn picture_rounded(
    ui: &mut Ui,
    rect: Rect,
    radius: CornerRadius,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
) {
    picture_held(ui, rect, radius, state, status, surface, None);
}

/// The still picture of the video that opens, until its first frame lies under it.
fn poster(
    ui: &Ui,
    state: &State,
    surface: Option<&VideoSurface>,
) -> Option<(egui::Image<'static>, f32)> {
    let video = state.watching.as_ref().filter(|_| state.tablet.on)?;
    let waiting = surface?.waiting_for_frame();
    let id = egui::Id::new("tablet-poster");
    let gone = crate::motion::since_change(ui.ctx(), id, waiting, crate::motion::IN);
    let left = if waiting { 1.0 } else { 1.0 - gone };
    (left > 0.0).then(|| (crate::widgets::video_thumbnail(ui, state, video), left))
}

/// The picture of a video on the move, `held` at one size while its place changes.
pub(crate) fn picture_held(
    ui: &mut Ui,
    rect: Rect,
    radius: CornerRadius,
    state: &State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    held: Option<egui::Vec2>,
) {
    let tv = state.cast.shown_tv(state.watching.as_ref());
    let thumbnail = state
        .watching
        .as_ref()
        .filter(|_| state.audio_only || tv.is_some())
        .map(|video| {
            state
                .dearrow_thumbnail_url(video)
                .filter(|url| youtfast_app::images::is_loaded(url))
                .unwrap_or_else(|| video.thumbnail())
        });
    let demo_synthetic_images = cfg!(feature = "demo")
        && ui.ctx().data(|d| {
            d.get_temp::<bool>(egui::Id::new("synthetic-picture"))
                .unwrap_or(true)
        })
        && ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::new("synthetic-images")))
            .unwrap_or(false);
    let retry_hint = state
        .player_error
        .as_ref()
        .and_then(|_| crate::youtube_pause::retry_hint(ui.ctx(), state, std::time::Instant::now()));
    picture_content(
        ui,
        rect,
        radius,
        PictureContent {
            locale: state.settings.language,
            audio_only: state.audio_only,
            thumbnail: thumbnail.as_deref(),
            player_error: state.player_error.as_deref(),
            retry_hint: retry_hint.as_deref(),
            demo_synthetic_images,
            held,
            poster: poster(ui, state, surface),
            tv,
        },
        status.map(PictureStatus::from).as_ref(),
        surface,
    );
}

pub(super) fn picture_content(
    ui: &mut Ui,
    rect: Rect,
    radius: CornerRadius,
    content: PictureContent<'_>,
    status: Option<&PictureStatus>,
    surface: Option<&VideoSurface>,
) {
    let locale = content.locale;
    ui.painter().rect_filled(rect, radius, Color32::BLACK);
    if let Some(tv) = content.tv {
        on_tv(ui, rect, radius, locale, content.thumbnail, tv);
        if status.is_some_and(|status| status.buffering) {
            let below = rect.center() + vec2(0.0, rect.height() * 0.3);
            waiting_dots(ui, below, (rect.height() / 40.0).clamp(3.0, 6.0));
        }
        return;
    }
    if content.audio_only {
        if let Some(thumbnail) = content.thumbnail {
            youtfast_app::images::remote(ui, thumbnail)
                .fit_to_exact_size(rect.size())
                .corner_radius(radius)
                .paint_at(ui, rect);
            ui.painter()
                .rect_filled(rect, radius, Color32::from_black_alpha(150));
            let badge_width = 130.0_f32.min(rect.width() - 16.0);
            if badge_width > 40.0 && rect.height() >= 40.0 {
                let badge_rect = Rect::from_center_size(rect.center(), vec2(badge_width, 32.0));
                ui.painter().rect_filled(
                    badge_rect,
                    CornerRadius::same(16),
                    Color32::from_black_alpha(180),
                );
                let text = tr(locale, "Audio only");
                let galley = ui.painter().layout_no_wrap(
                    text.into_owned(),
                    theme::medium(13.0),
                    Color32::WHITE,
                );
                ui.painter().galley(
                    badge_rect.center() - galley.size() / 2.0,
                    galley,
                    Color32::WHITE,
                );
            }
        }
    } else if content.player_error.is_none() {
        if let Some(surface) = surface {
            // Bars at the sides are not part of a held picture: its shape stays while that of its place changes.
            let place = match content.held {
                Some(size) => crate::tablet::journey::fit(rect, size.x / size.y.max(1.0)),
                None => rect,
            };
            surface.paint_held(ui, place, content.held);
        }
        if cfg!(feature = "demo") && surface.is_none() && content.demo_synthetic_images {
            youtfast_app::images::remote(ui, "demo")
                .fit_to_exact_size(rect.size())
                .corner_radius(radius)
                .paint_at(ui, rect);
        }
        if let Some((image, left)) = content.poster {
            let place = crate::tablet::journey::fit(rect, 16.0 / 9.0);
            image
                .fit_to_exact_size(place.size())
                .corner_radius(radius)
                .tint(Color32::WHITE.gamma_multiply(left))
                .paint_at(ui, place);
        }
    }
    if let Some(error) = content.player_error {
        let mut message = youtfast_i18n::message(locale, error).into_owned();
        if let Some(hint) = content.retry_hint {
            message.push('\n');
            message.push_str(hint);
        }
        let galley = ui.painter().layout(
            message,
            theme::regular(16.0),
            Color32::WHITE,
            (rect.width() - 32.0).max(1.0),
        );
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
    } else if status.is_some_and(|status| {
        opening(
            status,
            surface.is_none_or(VideoSurface::waiting_for_frame),
            content.audio_only,
        )
    }) {
        let size = (rect.height() / 6.0).clamp(20.0, 40.0);
        paint_buffering_spinner(
            ui,
            Rect::from_center_size(rect.center(), vec2(size, size)),
            Color32::WHITE,
        );
    }
}

/// The video's still picture with the name of the TV that plays it.
fn on_tv(
    ui: &mut Ui,
    rect: Rect,
    radius: CornerRadius,
    locale: Locale,
    thumbnail: Option<&str>,
    tv: &str,
) {
    if let Some(thumbnail) = thumbnail {
        youtfast_app::images::remote(ui, thumbnail)
            .fit_to_exact_size(rect.size())
            .corner_radius(radius)
            .paint_at(ui, rect);
    }
    ui.painter()
        .rect_filled(rect, radius, Color32::from_black_alpha(170));
    let small = rect.height() < 220.0;
    let (icon, font) = if small {
        (22.0, theme::medium(12.5))
    } else {
        (40.0, theme::semibold(17.0))
    };
    let text = youtfast_i18n::format(locale, "Playing on {tv}", &[("tv", tv)]);
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 24.0).max(10.0));
    let text = ui.painter().layout_job(job);
    // Above the middle, which the play button covers while the controls show.
    let middle = rect.top() + rect.height() * if small { 0.3 } else { 0.24 };
    let place = Rect::from_center_size(pos2(rect.center().x, middle), vec2(icon, icon));
    youtfast_appearance::icons::Icon::Cast
        .image(Color32::WHITE, icon)
        .paint_at(ui, place);
    ui.painter().galley(
        pos2(rect.center().x - text.size().x / 2.0, place.bottom() + 6.0),
        text,
        Color32::WHITE,
    );
}

/// The TV loads or shows an ad, which can take minutes: a light goes from dot to
/// dot twice a second, as a turning spinner would draw the page 30 times for that.
fn waiting_dots(ui: &Ui, middle: Pos2, radius: f32) {
    if !ui.is_rect_visible(Rect::from_center_size(middle, vec2(10.0, 2.0) * radius)) {
        return;
    }
    let steps = ui.input(|input| input.time) * 2.0;
    let left = (steps.floor() + 1.0 - steps) / 2.0;
    ui.ctx()
        .request_repaint_after(Duration::from_secs_f64(left.max(0.05)));
    for dot in 0..3 {
        let lit = steps as u64 % 3 == dot;
        let place = middle + vec2((dot as f32 - 1.0) * 4.0 * radius, 0.0);
        let color = Color32::from_white_alpha(if lit { 255 } else { 90 });
        ui.painter().circle_filled(place, radius, color);
    }
}

/// Draws the buffering spinner at ~30 fps while visible and skips repaints when
/// scrolled out of view (`egui::Spinner` calls `request_repaint()` every frame).
fn paint_buffering_spinner(ui: &Ui, rect: Rect, color: Color32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.ctx().request_repaint_after(SPINNER_FRAME);
    let radius = (rect.height().min(rect.width()) / 2.0) - 2.0;
    let n_points = (radius.round() as u32).clamp(8, 128);
    let time = ui.input(|i| i.time);
    let start_angle = time * std::f64::consts::TAU;
    let end_angle = start_angle + 240_f64.to_radians() * time.sin();
    let points: Vec<Pos2> = (0..n_points)
        .map(|i| {
            let t = i as f64 / n_points as f64;
            let angle = start_angle + (end_angle - start_angle) * t;
            let (sin, cos) = angle.sin_cos();
            rect.center() + radius * vec2(cos as f32, sin as f32)
        })
        .collect();
    ui.painter()
        .add(Shape::line(points, Stroke::new(3.0, color)));
}

/// Draws a thin playback progress bar along the bottom edge of `rect`.
pub(super) fn progress_strip(
    ui: &Ui,
    rect: Rect,
    bottom_radius: u8,
    position: f64,
    duration: f64,
    watching_live: bool,
    accent: Color32,
) -> Option<Action> {
    if duration <= 0.0 || !duration.is_finite() || watching_live {
        return None;
    }
    let hit = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 18.0), rect.max);
    let response = ui
        .interact(
            hit,
            ui.id().with("compact-seek"),
            egui::Sense::CLICK | egui::Sense::DRAG,
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let target = response
        .interact_pointer_pos()
        .filter(|_| {
            response.clicked()
                || response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary)
        })
        .map(|p| egui::remap_clamp(p.x, rect.x_range(), 0.0..=1.0));
    let fraction = target.unwrap_or((position / duration).clamp(0.0, 1.0) as f32);
    let thickness = if response.hovered() || response.dragged() {
        8.0
    } else {
        3.0
    };
    let track = Rect::from_min_max(pos2(rect.left(), rect.bottom() - thickness), rect.max);
    let track_radius = CornerRadius {
        nw: 0,
        ne: 0,
        sw: bottom_radius,
        se: bottom_radius,
    };
    ui.painter()
        .rect_filled(track, track_radius, Color32::from_white_alpha(45));
    let line = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - thickness),
        pos2(rect.left() + rect.width() * fraction, rect.bottom()),
    );
    ui.painter().rect_filled(
        line,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: bottom_radius,
            se: if fraction >= 0.99 { bottom_radius } else { 0 },
        },
        accent,
    );
    target.map(|fraction| Action::SeekFraction(f64::from(fraction)))
}

/// White text and icons, and hovers that read over any picture, whatever
/// the theme.
pub(crate) fn on_video_style(ui: &mut Ui) {
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(Color32::WHITE);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(36);
    visuals.widgets.inactive.bg_fill = Color32::from_white_alpha(70);
    visuals.widgets.hovered.bg_fill = Color32::WHITE;
    visuals.widgets.active.bg_fill = Color32::WHITE;
    visuals.selection.bg_fill = Color32::WHITE;
    visuals.slider_trailing_fill = true;
}

/// The gradient that keeps the controls readable over a bright picture.
pub(super) fn shade(ui: &Ui, rect: Rect) {
    let top = (rect.bottom() - SHADE).max(rect.top());
    let shade = Rect::from_min_max(pos2(rect.left(), top), rect.max);
    let mut mesh = Mesh::default();
    let clear = Color32::from_black_alpha(0);
    let dark = Color32::from_black_alpha(210);
    mesh.colored_vertex(shade.left_top(), clear);
    mesh.colored_vertex(shade.right_top(), clear);
    mesh.colored_vertex(shade.right_bottom(), dark);
    mesh.colored_vertex(shade.left_bottom(), dark);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spinner_covers_the_gap_before_the_first_frame() {
        const NO_FRAME_YET: bool = true;
        const FRAME_SHOWN: bool = false;
        const VIDEO: bool = false;
        const AUDIO_ONLY: bool = true;

        let idle = PictureStatus {
            idle: true,
            ..Default::default()
        };
        assert!(
            opening(&idle, NO_FRAME_YET, VIDEO),
            "a selected video with no frame yet is still opening"
        );
        assert!(
            !opening(&idle, FRAME_SHOWN, VIDEO),
            "a frame belonging to this load needs no spinner"
        );
        assert!(
            !opening(&idle, NO_FRAME_YET, AUDIO_ONLY),
            "audio-only mode never shows the opening spinner"
        );

        let buffering = PictureStatus {
            buffering: true,
            ..Default::default()
        };
        assert!(opening(&buffering, FRAME_SHOWN, VIDEO));

        let paused_at_start = PictureStatus {
            position: 0.0,
            paused: true,
            ..Default::default()
        };
        assert!(!opening(&paused_at_start, FRAME_SHOWN, VIDEO));

        let playing = PictureStatus {
            position: 3.0,
            has_video: true,
            ..Default::default()
        };
        assert!(!opening(&playing, FRAME_SHOWN, VIDEO));
        assert!(
            opening(&playing, NO_FRAME_YET, VIDEO),
            "the spinner lasts until the first frame, not just until audio starts"
        );

        let without_picture = PictureStatus {
            position: 3.0,
            has_video: false,
            ..Default::default()
        };
        assert!(
            !opening(&without_picture, NO_FRAME_YET, VIDEO),
            "a file with no video track must not spin forever"
        );
    }

    #[test]
    fn buffering_spinner_throttles_repaints_when_visible_and_stops_offscreen() {
        let buffering = PictureStatus {
            buffering: true,
            ..Default::default()
        };
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 360.0));
        let content = || PictureContent {
            held: None,
            poster: None,
            tv: None,
            locale: Locale::default(),
            audio_only: false,
            thumbnail: None,
            player_error: None,
            retry_hint: None,
            demo_synthetic_images: false,
        };
        let run_steady = |rect: Rect| {
            let ctx = egui::Context::default();
            let mut delay = Duration::ZERO;
            for pass in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(pass as f64 * 0.1),
                        ..Default::default()
                    },
                    |ui| {
                        picture_content(
                            ui,
                            rect,
                            CornerRadius::ZERO,
                            content(),
                            Some(&buffering),
                            None,
                        );
                    },
                );
                output.textures_delta.clear();
                delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            }
            delay
        };

        // Visible buffering player schedules a delayed repaint (~30 fps) rather
        // than an immediate (0ns) repaint at the monitor's max refresh rate.
        let visible_delay = run_steady(screen);
        assert!(
            visible_delay > Duration::ZERO && visible_delay <= SPINNER_FRAME,
            "expected throttled repaint delay, got {visible_delay:?}"
        );

        // Completely clipped/off-screen buffering player requests no repaint at all.
        let offscreen = Rect::from_min_size(pos2(0.0, -400.0), vec2(640.0, 360.0));
        assert_eq!(run_steady(offscreen), Duration::MAX);
    }
}
