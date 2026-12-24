//! Drawing mpv's picture inside the egui window.
//!
//! mpv renders with OpenGL into a framebuffer of ours, sized to the video's
//! rectangle in physical pixels, and an egui_glow paint callback blits that
//! framebuffer onto the window. Everything here runs on the GL thread inside
//! the callback, with eframe's context current: the render context is made
//! on the first draw and freed in [`VideoSurface::destroy`], from
//! `App::on_exit`, where the context is current too.
//!
//! The framebuffer keeps its last picture between egui frames: a frame egui
//! draws for another reason (a hover, a tooltip) only blits it again; mpv
//! renders when it says a new frame is due, or when the size changes. Opening
//! another video deletes the target and holds the blit until mpv loads that
//! file and draws a frame that is not a redraw.

use std::ffi::{CStr, c_int, c_void};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui_glow;
use eframe::glow::{self, HasContext};

use super::{Handle, ffi};

mod gl;

use gl::{RenderContext, Target, framebuffer, restore};

/// eframe's lookup of OpenGL functions, which mpv's renderer needs.
pub type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

/// The windowing system's display, which lets mpv hand hardware-decoded
/// frames to OpenGL without copying them back through the CPU.
#[derive(Clone, Copy, Debug)]
pub enum NativeDisplay {
    None,
    /// A `wl_display*`.
    Wayland(*mut c_void),
    /// An Xlib `Display*`.
    X11(*mut c_void),
}

#[derive(Clone)]
pub struct VideoSurface {
    inner: Arc<Mutex<Inner>>,
}

/// How far the selected video has got towards a picture in the target.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    /// mpv has not loaded the selected file; nothing it renders may be shown.
    #[default]
    Waiting,
    /// The file loaded; its first new frame has not been rendered yet.
    Loaded,
    /// The target holds a picture from the selected file.
    Shown,
    /// mpv retains a frame from this load, but the target is out of date.
    NeedsRedraw,
}

/// Whether the target holds a frame that may be shown for the selected video.
#[derive(Default)]
struct Frame {
    phase: Phase,
    /// The target still holds the previous video's picture; delete it before
    /// the next draw so no later render can bring those pixels back. Set
    /// apart from `phase`: the new file can load before that draw.
    discard: bool,
}

impl Frame {
    /// A new load started: the target still holds the previous video.
    fn forget(&mut self) {
        self.phase = Phase::Waiting;
        self.discard = true;
    }

    /// mpv loaded the selected file: its frames may be shown now.
    fn allow(&mut self) {
        if self.phase == Phase::Waiting {
            self.phase = Phase::Loaded;
        }
    }

    fn allowed(&self) -> bool {
        self.phase != Phase::Waiting
    }

    fn discard_target(&mut self) -> bool {
        std::mem::take(&mut self.discard)
    }

    /// mpv rendered into the target. A frame from the previous file (or a
    /// resize-only render before the new file loaded) must not make the
    /// target visible.
    fn rendered(&mut self, new_frame: bool) {
        if self.phase == Phase::NeedsRedraw || (self.phase == Phase::Loaded && new_frame) {
            self.phase = Phase::Shown;
        }
    }

    fn skipped(&mut self, new_frame: bool) {
        if self.visible() || (self.phase == Phase::Loaded && new_frame) {
            self.phase = Phase::NeedsRedraw;
        }
    }

    /// The offscreen target was deleted while mpv keeps its frame (warm slot).
    fn target_released(&mut self) {
        if self.phase == Phase::Shown {
            self.phase = Phase::NeedsRedraw;
        }
    }

    fn visible(&self) -> bool {
        self.phase == Phase::Shown
    }
}

/// Repaints without a new video frame, within one [`REDRAW_WINDOW`], that
/// make direct rendering dearer than blitting the offscreen copy.
const BUSY_REDRAWS: u8 = 3;
const REDRAW_WINDOW: Duration = Duration::from_secs(1);

/// Counts repaints that bring no new video frame. Direct rendering runs
/// mpv's whole render again for each of them, because the window's back
/// buffer is not preserved; the offscreen target only blits its picture.
#[derive(Default)]
struct Redraws {
    window: Option<Instant>,
    count: u8,
    busy: bool,
}

impl Redraws {
    /// Records one visible paint. Busy from the paint that makes interface
    /// repaints frequent until a whole window passes without them.
    fn busy(&mut self, new_frame: bool, now: Instant) -> bool {
        match self.window {
            Some(start) if now.duration_since(start) < REDRAW_WINDOW => {}
            start => {
                // The window that ended decides, unless no paint came for a
                // whole window after it.
                self.busy = self.count >= BUSY_REDRAWS
                    && start.is_some_and(|start| now.duration_since(start) < REDRAW_WINDOW * 2);
                self.window = Some(now);
                self.count = 0;
            }
        }
        if !new_frame {
            self.count = self.count.saturating_add(1);
            self.busy |= self.count >= BUSY_REDRAWS;
        }
        self.busy
    }
}

/// Where [`frame_ready`] requests the next egui frame: the root window by
/// default, or a pop-out viewport while that viewport paints the surface.
struct RepaintTarget {
    ctx: egui::Context,
    viewport: Mutex<Option<egui::ViewportId>>,
}

impl RepaintTarget {
    fn new(ctx: egui::Context) -> Self {
        Self {
            ctx,
            viewport: Mutex::new(None),
        }
    }

    fn set_viewport(&self, viewport: Option<egui::ViewportId>) {
        let mut current = self.viewport.lock().unwrap_or_else(PoisonError::into_inner);
        *current = viewport.filter(|&id| id != egui::ViewportId::ROOT);
    }

    fn request(&self) {
        let viewport = *self.viewport.lock().unwrap_or_else(PoisonError::into_inner);
        // Not at once but after a moment: egui draws twice for a request without a delay. Each picture then took two
        // refreshes of the screen, and a 90 Hz screen showed 45 of 60 pictures a second.
        self.ctx.request_repaint_after_for(
            Duration::from_nanos(1),
            viewport.unwrap_or(egui::ViewportId::ROOT),
        );
    }

    fn request_root(&self) {
        self.ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

struct Inner {
    mpv: Arc<Handle>,
    get_proc_address: GetProcAddress,
    display: NativeDisplay,
    repaint: Arc<RepaintTarget>,
    // Paint callbacks execute after layout: even an inline callback queued
    // before the mini knows whether a visible destination owns this pass.
    visible_pass: Option<(egui::ViewportId, u64)>,
    render: Option<RenderContext>,
    target: Option<Target>,
    frame: Frame,
    redraws: Redraws,
    /// The libmpv build did not answer `NEXT_FRAME_INFO`; fall back to its
    /// update flag instead (logged once).
    frame_info_missing: bool,
    /// Creating the renderer failed once; the error is logged and the
    /// surface stays black rather than retrying every frame.
    failed: bool,
    /// mpv confirmed idle after a stop; run one no-draw `render()` pass on
    /// the GL thread so `vo_libmpv` applies its teardown reconfiguration and
    /// releases internal video and scaler textures.
    pending_renderer_release: bool,
}

// SAFETY: the raw pointers (the display, the render context) are opaque
// handles. They are only dereferenced by mpv, on the GL thread, inside the
// paint callback or destroy, and the mutex serializes those.
unsafe impl Send for Inner {}

impl VideoSurface {
    pub fn new(
        mpv: Arc<Handle>,
        get_proc_address: GetProcAddress,
        display: NativeDisplay,
        repaint: egui::Context,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                mpv,
                get_proc_address,
                display,
                repaint: Arc::new(RepaintTarget::new(repaint)),
                visible_pass: None,
                render: None,
                target: None,
                frame: Frame::default(),
                redraws: Redraws::default(),
                frame_info_missing: false,
                failed: false,
                pending_renderer_release: false,
            })),
        }
    }

    /// Routes mpv frame-ready repaints to `viewport` (or the root viewport
    /// when `None`).
    pub fn set_viewport(&self, viewport: Option<egui::ViewportId>) {
        let repaint = Arc::clone(
            &self
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .repaint,
        );
        repaint.set_viewport(viewport);
    }

    /// Queues the video into `rect` of the current egui frame.
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect) {
        self.paint_held(ui, rect, None);
    }

    /// Like [`Self::paint`], for a video on the move: mpv goes on drawing pictures of the size `held`, in points, and
    /// they are scaled into `rect`. Without that every step would need another framebuffer and other scalers in mpv.
    pub fn paint_held(&self, ui: &egui::Ui, rect: egui::Rect, held: Option<egui::Vec2>) {
        let inner = Arc::clone(&self.inner);
        let pass = (ui.ctx().viewport_id(), ui.ctx().cumulative_pass_nr());
        let clip = ui.clip_rect().intersect(ui.ctx().content_rect());
        let visible = rect.intersect(clip).is_positive();
        {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            if visible {
                inner.visible_pass = Some(pass);
            }
            inner.repaint.set_viewport(Some(pass.0));
        }
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.draw(&info, painter.gl(), pass, !visible, held);
        });
        ui.painter().add(egui::PaintCallback {
            // A fully offscreen viewport can be culled by egui_glow. Queue
            // the no-draw service callback inside the scroll pane instead.
            rect: if visible { rect } else { clip },
            callback: Arc::new(callback),
        });
    }

    /// Whether libmpv is still waiting for its first OpenGL render context.
    pub fn renderer_pending(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.render.is_none() && !inner.failed
    }

    /// Creates the render context in a paint callback without drawing video.
    /// Fast local loads need it before mpv opens the video output.
    pub fn prepare_renderer(&self, ui: &egui::Ui) {
        if !self.renderer_pending() {
            return;
        }
        let inner = Arc::clone(&self.inner);
        let callback = egui_glow::CallbackFn::new(move |_, _| {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.ensure_renderer();
        });
        let rect = egui::Rect::from_min_size(ui.ctx().content_rect().min, egui::vec2(1.0, 1.0));
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(callback),
        });
    }

    /// A new video is opening or playback stopped: the framebuffer still holds
    /// the old picture.
    pub fn forget(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.frame.forget();
    }

    /// Arms a one-shot no-draw GL pass after mpv confirms idle so `vo_libmpv`
    /// applies its teardown reconfiguration and frees its internal video
    /// textures without waiting for another video to open.
    pub fn release_renderer(&self) {
        let repaint = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.frame.allowed() {
                return;
            }
            inner.pending_renderer_release = true;
            Arc::clone(&inner.repaint)
        };
        repaint.request_root();
    }

    /// Deletes only the offscreen RGBA8 framebuffer on the GL thread while a
    /// paused player rests in the warm pool. Keeps the mpv `RenderContext`
    /// alive and preserves the loaded frame state so promoting the tab back
    /// redraws immediately on the next paint, even while paused. No-op once
    /// the target is already gone.
    pub fn release_target(&self, ui: &egui::Ui) {
        let has_target = self
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .target
            .is_some();
        if !has_target {
            return;
        }
        let pass = (ui.ctx().viewport_id(), ui.ctx().cumulative_pass_nr());
        let inner = Arc::clone(&self.inner);
        let callback = egui_glow::CallbackFn::new(move |_info, painter| {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.visible_pass == Some(pass) {
                return;
            }
            if let Some(old) = inner.target.take() {
                // SAFETY: called from the egui_glow paint callback with the GL
                // context current.
                unsafe { old.delete(painter.gl()) };
                inner.frame.target_released();
            }
        });
        let rect = egui::Rect::from_min_size(ui.ctx().content_rect().min, egui::vec2(1.0, 1.0));
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(callback),
        });
    }

    /// Error, timeout or audio-only presentation: invalidate the picture
    /// and delete its target on the GL thread. This does not signal mpv idle.
    pub fn discard_picture(&self, ui: &egui::Ui) {
        let needs_cleanup = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.frame.allowed() || inner.target.is_some() {
                inner.frame.forget();
            }
            !inner.frame.allowed() && (inner.target.is_some() || inner.pending_renderer_release)
        };
        if needs_cleanup {
            self.schedule_idle_cleanup(ui);
        }
    }

    /// When no video is playing, schedules a single lightweight GL pass to
    /// delete the offscreen framebuffer and, once mpv has confirmed idle,
    /// run a `SKIP_RENDERING` pass so `vo_libmpv` releases its internal video
    /// textures. No-op once clean.
    pub fn release_if_idle(&self, ui: &egui::Ui) {
        let needs_cleanup = {
            let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            !inner.frame.allowed() && (inner.target.is_some() || inner.pending_renderer_release)
        };
        if needs_cleanup {
            self.schedule_idle_cleanup(ui);
        }
    }

    fn schedule_idle_cleanup(&self, ui: &egui::Ui) {
        let inner = Arc::clone(&self.inner);
        let callback = egui_glow::CallbackFn::new(move |_info, painter| {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.frame.allowed() {
                inner.pending_renderer_release = false;
                return;
            }
            let release_renderer = std::mem::take(&mut inner.pending_renderer_release);
            let gl = painter.gl();
            // SAFETY: called from the egui_glow paint callback with the GL
            // context current.
            unsafe {
                if let Some(old) = inner.target.take() {
                    old.delete(gl);
                }
                inner.frame.discard_target();
                if release_renderer && let Some(render) = inner.render.as_ref() {
                    let previous_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                    let previous_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
                    let _ = ffi::mpv_render_context_update(render.ptr);
                    if let Err(error) = render.skip_render(false) {
                        log::debug!("mpv idle render pass: {error}");
                    }
                    restore(gl, previous_draw, previous_read);
                }
            }
            crate::memory::trim_heap();
        });
        // egui_glow skips PaintCallbacks whose rect is not positive, so use a
        // 1x1 rect at the viewport origin; the callback draws no pixels.
        let rect = egui::Rect::from_min_size(ui.ctx().content_rect().min, egui::vec2(1.0, 1.0));
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(callback),
        });
    }

    /// mpv loaded the selected file: its frames may be shown now.
    pub fn allow_frames(&self) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .frame
            .allow();
    }

    /// Whether the current video's first frame is still to come, and the
    /// renderer can still draw it.
    pub fn waiting_for_frame(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        matches!(inner.frame.phase, Phase::Waiting | Phase::Loaded) && !inner.failed
    }

    /// Frees the renderer and the framebuffer. Call with the GL context
    /// current, before the [`super::Mpv`] it draws is dropped.
    pub fn destroy(&self, gl: &glow::Context) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(render) = inner.render.take() {
            // SAFETY: the caller has the context current.
            unsafe { render.free() };
        }
        if let Some(target) = inner.target.take() {
            // SAFETY: as above.
            unsafe { target.delete(gl) };
        }
    }
}

impl Inner {
    fn ensure_renderer(&mut self) {
        if self.render.is_none() && !self.failed {
            // SAFETY: called from the paint callback, context current.
            match unsafe {
                RenderContext::new(
                    &self.mpv,
                    &self.get_proc_address,
                    self.display,
                    &self.repaint,
                )
            } {
                Ok(render) => self.render = Some(render),
                Err(error) => {
                    log::error!("could not start the video renderer: {error}");
                    self.failed = true;
                }
            }
            self.repaint.request_root();
        }
    }

    fn draw(
        &mut self,
        info: &egui::PaintCallbackInfo,
        gl: &glow::Context,
        pass: (egui::ViewportId, u64),
        clipped: bool,
        held: Option<egui::Vec2>,
    ) {
        if clipped && self.visible_pass == Some(pass) {
            return;
        }
        self.pending_renderer_release = false;
        self.ensure_renderer();
        if self.failed {
            return;
        }
        if clipped {
            // mpv retains the source picture. A fully hidden surface needs
            // no second, viewport-sized copy, even when paused.
            if let Some(old) = self.target.take() {
                // SAFETY: the owning GL context is current for this callback.
                unsafe { old.delete(gl) };
                self.frame.target_released();
            }
            let Some(render) = self.render.as_ref() else {
                return;
            };
            // SAFETY: same GL paint callback as the visible render. A skip
            // consumes mpv's next frame but retains it for a later redraw.
            unsafe {
                let frame_due =
                    ffi::mpv_render_context_update(render.ptr) & ffi::MPV_RENDER_UPDATE_FRAME != 0;
                if self.frame.allowed() && frame_due {
                    let first = self.frame.phase == Phase::Loaded
                        && render
                            .next_frame_info()
                            .is_none_or(|f| new_picture(f.flags));
                    let draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                    let read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
                    match render.skip_render(page_waits()) {
                        Ok(()) => self.frame.skipped(first),
                        Err(error) => log::warn!("mpv could not skip a frame: {error}"),
                    }
                    restore(gl, draw, read);
                }
            }
            return;
        }
        // egui's viewport_in_pixels clamps to the screen. A scrolling video
        // still needs its full framebuffer and destination, otherwise mpv
        // changes the aspect ratio as the picture leaves the window.
        let viewport = video_viewport(info);
        let clip = info.clip_rect_in_pixels();
        let (width, height) = (viewport.width_px, viewport.height_px);
        if width <= 0 || height <= 0 || clip.width_px <= 0 || clip.height_px <= 0 {
            return;
        }
        let (drawn_width, drawn_height) = drawn_size(held, info.pixels_per_point, (width, height));
        // SAFETY: GL calls on the context egui_glow made current for this
        // callback. egui_glow restores its own state after the callback;
        // the framebuffer bindings are restored here because the blit's
        // destination is whatever egui was drawing into.
        unsafe {
            let previous_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let previous_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);

            if self.frame.discard_target()
                && let Some(old) = self.target.take()
            {
                old.delete(gl);
            }
            if !self.frame.allowed() {
                // Drain notifications as before, but don't allocate a black
                // framebuffer while the extractor is resolving the stream.
                if let Some(render) = self.render.as_ref() {
                    ffi::mpv_render_context_update(render.ptr);
                }
                return;
            }
            let Some(render) = self.render.as_ref() else {
                return;
            };
            let frame_due =
                ffi::mpv_render_context_update(render.ptr) & ffi::MPV_RENDER_UPDATE_FRAME != 0;
            // The first frame of each load must pass the offscreen visibility
            // gate. Once shown, a full, unclipped default framebuffer can be
            // rendered directly. The back buffer is not preserved, so a direct
            // picture is rendered again on every repaint: while the interface
            // repaints between frames, the offscreen target's blit is cheaper.
            // Never overwrite adjacent egui content.
            let busy = self.redraws.busy(frame_due, Instant::now());
            if self.frame.visible()
                && !busy
                && held.is_none()
                && direct_destination(info, previous_draw)
            {
                let destination = ffi::mpv_opengl_fbo {
                    fbo: 0,
                    w: width,
                    h: height,
                    internal_format: 0,
                };
                if render.render(destination, frame_due && page_waits()).is_ok() {
                    if let Some(old) = self.target.take() {
                        old.delete(gl);
                    }
                    restore(gl, previous_draw, previous_read);
                    return;
                }
                self.frame.target_released();
            }
            let resized = self
                .target
                .as_ref()
                .is_none_or(|target| target.width != drawn_width || target.height != drawn_height);
            if resized {
                if let Some(old) = self.target.take() {
                    old.delete(gl);
                }
                match Target::new(gl, drawn_width, drawn_height) {
                    Ok(target) => self.target = Some(target),
                    Err(error) => {
                        log::error!("could not make the video framebuffer: {error}");
                        restore(gl, previous_draw, previous_read);
                        return;
                    }
                }
            }
            let Some(target) = self.target.as_ref() else {
                return;
            };
            let stale = self.frame.phase == Phase::NeedsRedraw;
            if frame_due || resized || stale {
                // SAFETY: called from the render callback.
                let next = render.next_frame_info();
                if frame_due && next.is_none() && !self.frame_info_missing {
                    self.frame_info_missing = true;
                    log::warn!("mpv did not report the next frame; using its update flag instead");
                }
                let destination = ffi::mpv_opengl_fbo {
                    fbo: target.framebuffer.0.get() as c_int,
                    w: target.width,
                    h: target.height,
                    internal_format: glow::RGBA8 as c_int,
                };
                match render.render(destination, frame_due && page_waits()) {
                    Ok(()) => self
                        .frame
                        .rendered(next.map_or(frame_due, |frame| new_picture(frame.flags))),
                    Err(error) => {
                        log::warn!("mpv could not draw a frame: {error}");
                        if resized {
                            // The target was just recreated and nothing drew
                            // into it: blitting would show undefined pixels.
                            restore(gl, previous_draw, previous_read);
                            return;
                        }
                    }
                }
            }
            if !self.frame.visible() {
                // The target holds the previous video, or the new one has not
                // drawn a frame yet: leave the black backing egui drew instead
                // of blitting it.
                restore(gl, previous_draw, previous_read);
                return;
            }

            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.framebuffer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, framebuffer(previous_draw));
            // libmpv changes GL state, including the scissor test. Reinstate
            // egui's clip before the blit so video cannot cover the toolbar.
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
            );
            gl.blit_framebuffer(
                0,
                0,
                drawn_width,
                drawn_height,
                viewport.left_px,
                viewport.from_bottom_px,
                viewport.left_px + width,
                viewport.from_bottom_px + height,
                glow::COLOR_BUFFER_BIT,
                if (drawn_width, drawn_height) == (width, height) {
                    glow::NEAREST
                } else {
                    glow::LINEAR
                },
            );
            restore(gl, previous_draw, previous_read);
        }
    }
}

/// Whether drawing a picture waits until it is due. While it waits the whole page stands still, so scrolling would only move
/// as often as the video has pictures. Off; `YOUTFAST_PAGE_WAITS=1` brings it back to compare.
pub(crate) fn page_waits() -> bool {
    static WAITS: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("YOUTFAST_PAGE_WAITS").is_some());
    *WAITS
}

/// The size of the pictures mpv draws, in pixels: that of the place on the screen, or `held` points.
fn drawn_size(held: Option<egui::Vec2>, scale: f32, place: (i32, i32)) -> (i32, i32) {
    held.map_or(place, |size| {
        let size = (size * scale).round();
        (size.x.max(1.0) as i32, size.y.max(1.0) as i32)
    })
}

/// Whether the video covers the whole default framebuffer, unclipped, so mpv
/// can draw into it without touching egui's other content.
fn direct_destination(info: &egui::PaintCallbackInfo, draw: i32) -> bool {
    let viewport = video_viewport(info);
    let clip = info.clip_rect_in_pixels();
    let full = |rect: egui::epaint::ViewportInPixels| {
        rect.left_px == 0
            && rect.from_bottom_px == 0
            && rect.width_px == info.screen_size_px[0] as i32
            && rect.height_px == info.screen_size_px[1] as i32
    };
    draw == 0 && full(viewport) && full(clip)
}

/// Whether mpv is about to render a new picture, not redraw the previous one.
/// The previous one can still be the video that was just replaced.
fn new_picture(flags: u64) -> bool {
    flags & ffi::MPV_RENDER_FRAME_INFO_PRESENT != 0
        && flags & ffi::MPV_RENDER_FRAME_INFO_REDRAW == 0
}

fn video_viewport(info: &egui::PaintCallbackInfo) -> egui::epaint::ViewportInPixels {
    let rect = info.viewport;
    let scale = info.pixels_per_point;
    let left_px = (rect.left() * scale).round() as i32;
    let top_px = (rect.top() * scale).round() as i32;
    let width_px = (rect.width() * scale).round() as i32;
    let height_px = (rect.height() * scale).round() as i32;
    egui::epaint::ViewportInPixels {
        left_px,
        top_px,
        from_bottom_px: info.screen_size_px[1] as i32 - top_px - height_px,
        width_px,
        height_px,
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Freeing GL objects needs the context current, which a drop cannot
        // promise. destroy() runs at exit; anything left is the OS's to free.
        // The framebuffer is left the same way: Target has no Drop of its own.
        if let Some(render) = self.render.take() {
            log::debug!("video renderer left for the process exit");
            std::mem::forget(render);
        }
    }
}

#[cfg(test)]
mod tests;
