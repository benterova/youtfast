use super::*;
use egui::{Rect, pos2, vec2};

#[test]
fn direct_render_requires_an_unclipped_window_and_default_target() {
    let rect = Rect::from_min_size(pos2(0., 0.), vec2(800., 600.));
    let mut info = egui::PaintCallbackInfo {
        viewport: rect,
        clip_rect: rect,
        pixels_per_point: 1.5,
        screen_size_px: [1200, 900],
    };
    assert!(direct_destination(&info, 0));
    assert!(!direct_destination(&info, 1));
    info.clip_rect.min.y += 10.;
    assert!(!direct_destination(&info, 0));
    info.clip_rect = rect;
    info.viewport.min.x -= 1.;
    assert!(!direct_destination(&info, 0));
}

#[test]
fn direct_rendering_waits_for_a_quiet_interface() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut redraws = Redraws::default();
    // Video frames alone never make the interface busy.
    for ms in (0..=900).step_by(100) {
        assert!(!redraws.busy(true, at(ms)));
    }
    // Two interface repaints in a window are tolerated; a third is not.
    assert!(!redraws.busy(false, at(1000)));
    assert!(!redraws.busy(false, at(1100)));
    assert!(redraws.busy(false, at(1200)));
    // It stays busy through the next window and clears after a quiet one.
    assert!(redraws.busy(true, at(1900)));
    assert!(redraws.busy(true, at(2000)));
    assert!(redraws.busy(true, at(2900)));
    assert!(!redraws.busy(true, at(3000)));
    // A whole window without any paint clears it as well.
    for ms in [3100, 3200, 3300] {
        redraws.busy(false, at(ms));
    }
    assert!(redraws.busy(true, at(3400)));
    assert!(!redraws.busy(true, at(5000)));
}

#[test]
fn scrolling_clips_the_picture_without_resizing_the_video_framebuffer() {
    for scale in [1.0, 1.25, 2.0] {
        for top in [100.0, 0.0, -150.0, -400.0] {
            let info = egui::PaintCallbackInfo {
                viewport: Rect::from_min_size(pos2(100.0, top), vec2(640.0, 360.0)),
                clip_rect: Rect::from_min_max(pos2(80.0, 80.0), pos2(900.0, 700.0)),
                pixels_per_point: scale,
                screen_size_px: [(1000.0 * scale) as u32, (800.0 * scale) as u32],
            };
            let viewport = video_viewport(&info);
            assert_eq!(viewport.width_px, (640.0 * scale) as i32);
            assert_eq!(viewport.height_px, (360.0 * scale) as i32);
            assert_eq!(viewport.top_px, (top * scale).round() as i32);
            assert_eq!(
                viewport.from_bottom_px,
                ((800.0 - top - 360.0) * scale).round() as i32
            );
            // The toolbar remains outside the scissor, even if the video
            // itself has a negative top or is completely offscreen.
            assert_eq!(info.clip_rect_in_pixels().top_px, (80.0 * scale) as i32);
        }
    }
}

#[test]
fn hidden_frames_require_redraw_even_when_paused_but_never_revive_an_old_load() {
    let mut frame = Frame::default();
    // Before the new file loads, nothing may be skipped into NeedsRedraw.
    assert!(!frame.allowed());
    frame.skipped(true);
    assert!(!frame.allowed());
    assert!(!frame.visible());

    frame.allow();
    frame.skipped(false);
    frame.rendered(false);
    assert!(!frame.visible());
    frame.skipped(true);
    assert!(!frame.visible());
    frame.rendered(false);
    assert!(frame.visible());
    frame.skipped(false);
    assert!(!frame.visible());
    frame.forget();
    frame.allow();
    frame.rendered(false);
    assert!(!frame.visible());
}

#[test]
fn releasing_a_warm_target_redraws_paused_frames_without_reviving_unloaded_state() {
    let mut frame = Frame::default();
    // Waiting / Loaded never transition to NeedsRedraw when the target goes away.
    frame.target_released();
    assert!(!frame.allowed());
    assert!(!frame.visible());

    frame.allow();
    frame.target_released();
    frame.rendered(false);
    assert!(!frame.visible());

    // Once shown, dropping only the FBO moves to NeedsRedraw so promotion
    // redraws immediately even when paused (new_frame = false).
    frame.rendered(true);
    assert!(frame.visible());
    frame.target_released();
    assert!(frame.allowed());
    assert!(!frame.visible());
    assert!(frame.phase == Phase::NeedsRedraw);
    frame.rendered(false);
    assert!(frame.visible());
}

#[test]
fn only_a_frame_rendered_after_the_new_file_loads_is_shown() {
    let mut frame = Frame::default();
    frame.allow();
    frame.rendered(true);
    assert!(frame.visible());

    frame.forget();
    assert!(frame.discard_target());
    assert!(!frame.discard_target());
    // mpv can still deliver a frame of the previous file after loadfile.
    frame.rendered(true);
    assert!(
        !frame.visible(),
        "a frame from the old file must stay hidden"
    );

    // The new file loaded, but only its own frame may be shown: a resize
    // render before that frame does not count.
    frame.allow();
    frame.rendered(false);
    assert!(!frame.visible());
    frame.rendered(true);
    assert!(frame.visible());

    // A resize while the old picture is still in the target must not
    // revive it.
    frame.forget();
    frame.rendered(false);
    assert!(!frame.visible());
}

#[test]
fn a_redraw_request_does_not_count_as_the_new_videos_first_frame() {
    use ffi::{
        MPV_RENDER_FRAME_INFO_PRESENT, MPV_RENDER_FRAME_INFO_REDRAW, MPV_RENDER_FRAME_INFO_REPEAT,
    };
    assert!(new_picture(MPV_RENDER_FRAME_INFO_PRESENT));
    assert!(new_picture(
        MPV_RENDER_FRAME_INFO_PRESENT | MPV_RENDER_FRAME_INFO_REPEAT
    ));
    assert!(!new_picture(
        MPV_RENDER_FRAME_INFO_PRESENT | MPV_RENDER_FRAME_INFO_REDRAW
    ));
    assert!(!new_picture(0));
}

#[test]
fn repaint_target_routes_frames_to_active_viewport() {
    let pip = egui::ViewportId::from_hash_of("pip-window");
    let requested = Arc::new(Mutex::new(Vec::new()));
    for viewport in [None, Some(pip), Some(egui::ViewportId::ROOT)] {
        let ctx = egui::Context::default();
        let seen = Arc::clone(&requested);
        ctx.set_request_repaint_callback(move |info| {
            seen.lock().unwrap().push(info.viewport_id);
        });
        let target = RepaintTarget::new(ctx);
        target.set_viewport(viewport);
        target.request();
    }
    assert_eq!(
        *requested.lock().unwrap(),
        vec![egui::ViewportId::ROOT, pip, egui::ViewportId::ROOT]
    );
}

#[test]
fn frame_ready_falls_back_to_root_from_a_child_pass() {
    let ctx = egui::Context::default();
    let child = egui::ViewportId::from_hash_of("pip-window");
    // egui's first pass (font texture, initial layout) asks for one more;
    // settle it so the assertions below only see the target's request.
    for _ in 0..4 {
        if !ctx.has_requested_repaint_for(&egui::ViewportId::ROOT) {
            break;
        }
        let mut pass = ctx.run_ui(egui::RawInput::default(), |_| {});
        pass.textures_delta.clear();
    }
    let mut input = egui::RawInput {
        viewport_id: child,
        ..Default::default()
    };
    input.viewports.insert(child, egui::ViewportInfo::default());
    let target = RepaintTarget::new(ctx.clone());
    let _ = ctx.run_ui(input, |ui| {
        assert_eq!(ui.ctx().viewport_id(), child);
        assert!(!ctx.has_requested_repaint_for(&egui::ViewportId::ROOT));
        target.request();
        assert!(ctx.has_requested_repaint_for(&egui::ViewportId::ROOT));
    });
}

#[test]
fn release_if_idle_waits_for_confirmed_idle_before_flushing_renderer() {
    let _turn = crate::tests::instance_turn();
    let ctx = egui::Context::default();
    let mpv = crate::Mpv::new(&ctx, 1080, 0.0, Vec::new()).unwrap();
    let surface = VideoSurface::new(
        mpv.handle(),
        Arc::new(|_| std::ptr::null()),
        NativeDisplay::None,
        ctx.clone(),
    );

    let callback_count = |surface: &VideoSurface| -> usize {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            surface.release_if_idle(ui);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter(|shape| matches!(shape.shape, egui::Shape::Callback(_)))
            .count()
    };

    // Settle egui's initial layout/font passes so repaint assertions only
    // observe `release_renderer()`.
    for _ in 0..4 {
        if !ctx.has_requested_repaint_for(&egui::ViewportId::ROOT) {
            break;
        }
        let _ = callback_count(&surface);
    }

    // Fresh idle surface needs no GL cleanup pass.
    assert_eq!(callback_count(&surface), 0);

    // `forget()` alone (before mpv confirms idle, and with no target FBO)
    // does not prematurely schedule a renderer-release pass.
    surface.forget();
    assert_eq!(callback_count(&surface), 0);
    assert!(!ctx.has_requested_repaint_for(&egui::ViewportId::ROOT));

    // Once mpv confirms idle (`Event::Idle`), `release_renderer()` requests
    // a root repaint and arms the one-shot GL cleanup pass.
    surface.release_renderer();
    assert!(
        ctx.has_requested_repaint_for(&egui::ViewportId::ROOT),
        "release_renderer should wake the root viewport"
    );
    assert_eq!(callback_count(&surface), 1);

    // Once frames are allowed again (new video loaded), idle cleanup does not queue.
    surface.allow_frames();
    assert_eq!(callback_count(&surface), 0);
}

#[test]
fn a_video_on_the_move_keeps_the_size_of_its_pictures() {
    let held = Some(egui::vec2(900.0, 506.0));
    for place in [(1350, 759), (1000, 562), (480, 270)] {
        assert_eq!(drawn_size(held, 1.5, place), (1350, 759));
    }
    assert_eq!(drawn_size(None, 1.5, (480, 270)), (480, 270));
    assert_eq!(drawn_size(Some(egui::Vec2::ZERO), 1.5, (480, 270)), (1, 1));
}
