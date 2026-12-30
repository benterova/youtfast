//! libmpv: the player behind every video.
//!
//! [`Mpv`] owns the player and its state as the interface sees it; the
//! interface thread is the only one that reads its events. mpv resolves
//! YouTube links itself through its ytdl hook (yt-dlp), picks DASH streams,
//! decodes them (in hardware where it can) and keeps sound and picture in
//! step. [`VideoSurface`] draws its picture inside the egui window.

#![allow(
    unsafe_code,
    reason = "libmpv's client API is C; this crate is its safe wrapper"
)]

pub mod ffi;
mod memory;
mod render;

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::sync::Arc;

pub use memory::{configure_allocator, memory_pressure};
pub use render::{GetProcAddress, NativeDisplay, VideoSurface};

mod controls;
mod events;
mod formats;
mod loading;
mod tracks;

use events::PlaybackEvents;
pub use events::{Event, Failure};
pub use formats::set_smooth;
pub use loading::DirectLoad;
use loading::raw_options;
use tracks::Tracks;
pub use tracks::{LiveEdge, Status, Subtitle};

/// The streams mpv asks yt-dlp for. "Best" is bounded by the format sort
/// [`Mpv::set_max_resolution`] sets.
const FORMAT: &str = formats::VIDEO;
/// What yt-dlp is asked for in audio-only mode: best audio, falling back to
/// best combined stream.
const AUDIO_FORMAT: &str = "ba/b";
/// ffmpeg's options for the streams mpv opens. YouTube answers 403 for a
/// stream until the `available_at` time yt-dlp reports, a few seconds after
/// extraction (docs/youtube-api-format.md, YT-9). The ytdl hook of mpv 0.42
/// waits for that time; older libmpv, which distributions still ship, opens
/// the stream at once and gets the 403. Retrying a 403 after 0, 1, 3 and 7
/// seconds opens it once it is available; a 403 that never clears (an
/// expired link, a restricted video) surfaces about 11 seconds later.
const STREAM_OPTIONS: &str = "reconnect=1,reconnect_on_http_error=403,reconnect_delay_max=7";

/// Observed properties, by the id mpv hands back with each change.
const TIME_POS: u64 = 1;
const DURATION: u64 = 2;
const PAUSE: u64 = 3;
const BUFFERING: u64 = 4;
const MEDIA_TITLE: u64 = 5;
const VOLUME: u64 = 6;
const IDLE: u64 = 7;
const CACHED_UNTIL: u64 = 8;
const VIDEO_WIDTH: u64 = 9;
const VIDEO_HEIGHT: u64 = 10;
const FPS: u64 = 11;
const CODEC: u64 = 12;
const HWDEC: u64 = 13;
const SEEKABLE: u64 = 14;
const SPEED: u64 = 15;
const MUTE: u64 = 16;
const TRACKS: u64 = 17;
const EOF_REACHED: u64 = 18;
const VIDEO_ASPECT: u64 = 19;

#[derive(Debug)]
pub struct Error {
    code: c_int,
    during: &'static str,
}

impl Error {
    fn new(code: c_int, during: &'static str) -> Self {
        Self { code, during }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.code == 0 {
            // Not an mpv error code: the failure has no further detail.
            return write!(f, "{}", self.during);
        }
        // SAFETY: mpv_error_string returns a static string for any code.
        let text = unsafe { CStr::from_ptr(ffi::mpv_error_string(self.code)) };
        write!(f, "{}: {}", self.during, text.to_string_lossy())
    }
}

impl std::error::Error for Error {}

fn check(code: c_int, during: &'static str) -> Result<(), Error> {
    if code < 0 {
        Err(Error::new(code, during))
    } else {
        Ok(())
    }
}

/// The raw handle, shared with the render context so mpv outlives it.
pub struct Handle(*mut ffi::mpv_handle);

// SAFETY: the libmpv client API is thread-safe; the handle is an opaque
// pointer that is only freed in Drop, after every other owner is gone.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Handle {
    fn ptr(&self) -> *mut ffi::mpv_handle {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from mpv_create and is destroyed once.
        unsafe { ffi::mpv_terminate_destroy(self.0) };
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadId(u64);

pub struct Mpv {
    handle: Arc<Handle>,
    status: Status,
    /// The egui context mpv's wakeup callback repaints; freed in Drop.
    wakeup: *mut egui::Context,
    /// yt-dlp's last error, until the load it belongs to ends.
    ytdl_failure: Option<Failure>,
    /// The identity and lifecycle of the current requested file.
    playback_events: PlaybackEvents,
    load_id: LoadId,
    /// What [`Mpv::set_max_resolution`] last set.
    max_resolution: u32,
    /// The captions' languages yt-dlp is asked for (see [`raw_options`]).
    captions: Vec<String>,
    /// yt-dlp's `--cookies-from-browser`, when an account's browser is
    /// known: a video YouTube refuses signed out is tried again with it.
    cookies_from_browser: Option<String>,
    /// The active load asked yt-dlp for its quick route only.
    quick: bool,
    /// The video loaded last and where it started, for that retry.
    current: Option<(String, Option<f64>)>,
    /// The video loaded last went through the browser's session.
    signed_in: bool,
    /// mpv sits at the end of the video (`eof-reached`).
    at_end: bool,
    /// Only audio streams are requested and decoded.
    audio_only: bool,
    /// Mini-player / Picture-in-Picture is active (no main root window frames needed on idle).
    pip_open: bool,
    /// Resting in the warm/idle pool: unobserve `time-pos` and
    /// `demuxer-cache-time` so background prefetch does not wake ROOT, while
    /// discrete events such as `Event::Idle` still arrive.
    background: bool,
    /// The window is hidden or the screen locked: no picture is decoded and
    /// the position is read rarely.
    unseen: bool,
    /// `time-pos` and `demuxer-cache-time` are read on a timer instead of observed:
    /// without observing them per packet/change, mpv does not wake an entire frame
    /// just to nudge the seek/cache bars.
    position_polled: bool,
    /// The position is polled also while the picture is seen, and when it was read last.
    coarse_position: bool,
    position_read: Option<std::time::Instant>,
    /// When it was last asked how much of a live stream is kept.
    kept_read: Option<std::time::Instant>,
    live: bool,
    seeks_live: Option<bool>,
    /// [`Mpv::stop`] was called; emit [`Event::Idle`] and trim the C heap once
    /// mpv finishes tearing down any active file.
    stop_pending: bool,
    /// True between `MPV_EVENT_START_FILE` and `MPV_EVENT_END_FILE` /
    /// `MPV_EVENT_IDLE` so `stop_pending` waits for discrete teardown events
    /// instead of racing with demuxer/VO cleanup.
    file_started: bool,
    /// [`Mpv::hold`]: whether to be paused once it is let go.
    held: Cell<Option<bool>>,
}

/// `7.1.6-0+deb13u1` and `n8.0` are versions, `N-12345-gabc` is one of the newest.
fn seeks_in_live(version: &str) -> bool {
    let number = version.trim_start_matches('n');
    let major = number.split(['.', '-']).next().unwrap_or_default();
    major.parse::<u32>().is_ok_and(|major| major >= 8) || number.starts_with("N-")
}

#[test]
fn ffmpeg_seeks_in_live_streams_since_version_8() {
    assert!(!seeks_in_live("7.1.6-0+deb13u1"));
    assert!(!seeks_in_live("n7.1"));
    assert!(seeks_in_live("n8.0.1"));
    assert!(seeks_in_live("N-120000-gabcdef"));
    assert!(!seeks_in_live(""));
}

/// How often it is read how much of a live stream is kept.
const KEPT_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
/// How often the position is read while playing without a picture.
const POSITION_EVERY: std::time::Duration = std::time::Duration::from_millis(100);
/// The same while nobody can see it.
const POSITION_EVERY_UNSEEN: std::time::Duration = std::time::Duration::from_secs(1);

impl Mpv {
    /// Starts mpv with its video output set to the render API, so nothing
    /// shows until a [`VideoSurface`] draws it.
    /// `max_resolution` bounds the streams picked, as
    /// [`Mpv::set_max_resolution`] does; `volume` is where it starts.
    pub fn new(
        repaint: &egui::Context,
        max_resolution: u32,
        volume: f64,
        captions: Vec<String>,
    ) -> Result<Self, Error> {
        memory::configure_allocator();
        // SAFETY: plain constructor. It returns null when the locale's
        // LC_NUMERIC is not "C"; Rust programs keep "C" unless something
        // calls setlocale, which YouTFast does not.
        let ptr = unsafe { ffi::mpv_create() };
        if ptr.is_null() {
            return Err(Error::new(0, "creating mpv (is LC_NUMERIC \"C\"?)"));
        }
        let handle = Arc::new(Handle(ptr));
        let raw_options = raw_options(max_resolution, &captions);
        let volume = volume.clamp(0.0, 100.0);
        let initial_volume = volume_text(volume);
        let decoder = std::env::var("YOUTFAST_HWDEC").ok();
        let options: [(&CStr, &str); 28] = [
            (c"vo", "libmpv"),
            (c"hwdec", formats::decoder(decoder.as_deref())),
            (c"hwdec-codecs", "h264,hevc,vp9"),
            // Late pictures are dropped before they cost decoding.
            (c"framedrop", "decoder+vo"),
            // Pictures come when they are due, not 50 ms early: the thread that draws them also draws the page, and
            // must not wait for them. See `render::page_waits`.
            (
                c"video-timing-offset",
                if render::page_waits() { "0.05" } else { "0" },
            ),
            // What mpv's "fast" profile sets: the GPU's own bilinear scaling in one pass. The default filters cost a
            // small GPU several passes for every picture.
            (c"scale", "bilinear"),
            (c"dscale", "bilinear"),
            (c"dither", "no"),
            (c"correct-downscaling", "no"),
            (c"linear-downscaling", "no"),
            (c"sigmoid-upscaling", "no"),
            (c"hdr-compute-peak", "no"),
            (c"ytdl", "yes"),
            (c"ytdl-format", FORMAT),
            (c"ytdl-raw-options", &raw_options),
            (c"stream-lavf-o", STREAM_OPTIONS),
            // Stay on the last frame at the end instead of unloading.
            (c"keep-open", "yes"),
            (c"idle", "yes"),
            (c"osc", "no"),
            // YouTFast renders its own OSD; skip mpv's built-in seek bar.
            (c"osd-on-seek", "no"),
            (c"input-default-bindings", "no"),
            (c"terminal", "no"),
            // The name PipeWire and PulseAudio show in their mixers.
            (c"audio-client-name", "YouTFast"),
            // Default demuxer cache: up to 60s ahead (refilling below 30s),
            // capped at 150 MiB ahead and 50 MiB behind;
            // Settings::playback_buffer can switch this to the compact cap.
            (c"demuxer-max-bytes", "150MiB"),
            (c"demuxer-max-back-bytes", "50MiB"),
            (c"cache-secs", "60"),
            (c"demuxer-hysteresis-secs", "30"),
            (c"volume", &initial_volume),
        ];
        // For tests: mpv's own detailed log. It names the streams' addresses, so it is never on by default.
        if let Ok(path) = std::env::var("YOUTFAST_MPV_LOG")
            && let Ok(path) = CString::new(path)
        {
            // SAFETY: valid handle and NUL-terminated strings.
            unsafe { ffi::mpv_set_option_string(handle.ptr(), c"log-file".as_ptr(), path.as_ptr()) };
        }
        for (name, value) in options {
            let value = CString::new(value).expect("option values have no NUL");
            // SAFETY: valid handle and NUL-terminated strings.
            let code =
                unsafe { ffi::mpv_set_option_string(handle.ptr(), name.as_ptr(), value.as_ptr()) };
            if code < 0 {
                // Builds without Lua have no osc option, for example. None
                // of these is worth refusing to start over.
                log::warn!(
                    "mpv rejected option {}: {}",
                    name.to_string_lossy(),
                    Error::new(code, "setting an option")
                );
            }
        }
        // mpv's own interface scripts (statistics, console, menus, command
        // palette, conditional profiles) each start a Lua thread at
        // initialize; YouTFast draws its own interface and keeps only the
        // ytdl hook. Each option goes by mpv's current name, then the one
        // older releases used; a release without either lacks the script
        // too, so a rejection says nothing worth logging.
        for names in [
            &[c"load-stats-overlay"][..],
            &[c"load-console", c"load-osd-console"],
            &[c"load-select"],
            &[c"load-positioning"],
            &[c"load-context-menu"],
            &[c"load-commands"],
            &[c"load-auto-profiles"],
        ] {
            for name in names {
                // SAFETY: valid handle and NUL-terminated strings.
                if unsafe {
                    ffi::mpv_set_option_string(handle.ptr(), name.as_ptr(), c"no".as_ptr())
                } >= 0
                {
                    break;
                }
            }
        }
        // mpv watches the Wayland clipboard from a thread of its own, which
        // YouTFast has no use for. In mpv 0.40 that thread never closes the
        // pipe of an offer without UTF-8 text (a copied picture, say): it
        // then polls without waiting and takes a whole core until something
        // else is copied. Releases before 0.40 lack the option.
        // SAFETY: valid handle and NUL-terminated strings.
        let code = unsafe {
            ffi::mpv_set_option_string(handle.ptr(), c"clipboard-backends".as_ptr(), c"".as_ptr())
        };
        if code < 0 {
            log::debug!("mpv has no clipboard to switch off");
        }
        // SAFETY: valid handle, options set, not yet initialized.
        check(unsafe { ffi::mpv_initialize(handle.ptr()) }, "starting mpv")?;

        let observed = [
            (TIME_POS, c"time-pos", ffi::MPV_FORMAT_DOUBLE),
            (DURATION, c"duration", ffi::MPV_FORMAT_DOUBLE),
            (PAUSE, c"pause", ffi::MPV_FORMAT_FLAG),
            (BUFFERING, c"paused-for-cache", ffi::MPV_FORMAT_FLAG),
            (MEDIA_TITLE, c"media-title", ffi::MPV_FORMAT_STRING),
            (VOLUME, c"volume", ffi::MPV_FORMAT_DOUBLE),
            (IDLE, c"idle-active", ffi::MPV_FORMAT_FLAG),
            (CACHED_UNTIL, c"demuxer-cache-time", ffi::MPV_FORMAT_DOUBLE),
            (VIDEO_WIDTH, c"video-params/w", ffi::MPV_FORMAT_INT64),
            (VIDEO_HEIGHT, c"video-params/h", ffi::MPV_FORMAT_INT64),
            // After the autorotate filter, so a phone video's portrait shape
            // is what the watch page sees.
            (
                VIDEO_ASPECT,
                c"video-out-params/aspect",
                ffi::MPV_FORMAT_DOUBLE,
            ),
            (FPS, c"container-fps", ffi::MPV_FORMAT_DOUBLE),
            (CODEC, c"video-format", ffi::MPV_FORMAT_STRING),
            (HWDEC, c"hwdec-current", ffi::MPV_FORMAT_STRING),
            (SEEKABLE, c"seekable", ffi::MPV_FORMAT_FLAG),
            (SPEED, c"speed", ffi::MPV_FORMAT_DOUBLE),
            (MUTE, c"mute", ffi::MPV_FORMAT_FLAG),
            // A node; as a string mpv writes it as JSON.
            (TRACKS, c"track-list", ffi::MPV_FORMAT_STRING),
            // keep-open holds the last frame instead of ending the file, so
            // the end is this flag turning on, not an end-file event.
            (EOF_REACHED, c"eof-reached", ffi::MPV_FORMAT_FLAG),
        ];
        for (id, name, format) in observed {
            // SAFETY: valid handle and a static property name.
            let code =
                unsafe { ffi::mpv_observe_property(handle.ptr(), id, name.as_ptr(), format) };
            check(code, "observing a property")?;
        }
        // SAFETY: valid handle; the level is a static string.
        unsafe { ffi::mpv_request_log_messages(handle.ptr(), c"warn".as_ptr()) };

        let wakeup = Box::into_raw(Box::new(repaint.clone()));
        // SAFETY: the callback only asks egui for a repaint, and the context
        // outlives it: Drop removes the callback before freeing it.
        unsafe { ffi::mpv_set_wakeup_callback(handle.ptr(), Some(wake), wakeup.cast()) };

        Ok(Self {
            handle,
            status: Status {
                idle: true,
                volume,
                speed: 1.0,
                ..Status::default()
            },
            wakeup,
            ytdl_failure: None,
            playback_events: PlaybackEvents::default(),
            load_id: LoadId::default(),
            max_resolution,
            captions,
            cookies_from_browser: None,
            quick: false,
            current: None,
            signed_in: false,
            at_end: false,
            audio_only: false,
            pip_open: false,
            background: false,
            unseen: false,
            position_polled: false,
            coarse_position: false,
            position_read: None,
            kept_read: None,
            live: false,
            seeks_live: None,
            stop_pending: false,
            file_started: false,
            held: Cell::new(None),
        })
    }

    pub fn handle(&self) -> Arc<Handle> {
        Arc::clone(&self.handle)
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Opens `url` in place of the current video with per-file `options`.
    fn load_with(&mut self, url: &str, options: &str) -> Result<(), Error> {
        // The index argument (-1, ignored by "replace") came in mpv 0.38
        // (client API 2.3); older releases (such as Ubuntu 24.04's 0.37) take
        // per-file options directly as the third argument.
        // SAFETY: pure version query, thread-safe.
        let api = unsafe { ffi::mpv_client_api_version() };
        if api >= (2 << 16) | 3 {
            self.replace(&["loadfile", url, "replace", "-1", options])
        } else {
            self.replace(&["loadfile", url, "replace", options])
        }
    }

    pub fn load_id(&self) -> LoadId {
        self.load_id
    }

    fn replace(&mut self, args: &[&str]) -> Result<(), Error> {
        // Consume earlier observations before changing the file. Later queued
        // events still have to pass the playlist-id gate below.
        let _ = self.poll();
        self.playback_events = PlaybackEvents::default();
        self.load_id.0 += 1;
        self.ytdl_failure = None;
        self.at_end = false;
        self.status.idle = true;
        self.status.has_video = false;
        self.status.direct_stream = false;
        self.status.subtitles.clear();
        self.status.buffering = true;
        self.status.position = 0.0;
        self.status.duration = 0.0;
        self.status.cached_until = 0.0;
        self.status.live_edge = None;
        self.status.kept_from = None;
        self.status.fell_behind = false;
        self.status.seekable = false;
        self.stop_pending = false;
        self.command(args)?;
        // loadfile replace changes the playlist synchronously, while opening
        // and decoding happen later. IDs are unique for the mpv instance.
        // Missing identity fails closed: it cannot authorize a playback report.
        self.playback_events.expected = self
            .get_property("playlist/0/id")
            .and_then(|id| id.parse().ok());
        Ok(())
    }

    /// Whether only audio streams are requested and decoded.
    pub fn audio_only(&self) -> bool {
        self.audio_only
    }

    /// Sets whether to stream and decode only audio (`ba/b` and `vid=no`).
    pub fn set_audio_only(&mut self, audio_only: bool) -> Result<(), Error> {
        self.audio_only = audio_only;
        let format = if audio_only { AUDIO_FORMAT } else { FORMAT };
        let vid = if audio_only || self.unseen {
            "no"
        } else {
            "auto"
        };
        self.set_property("ytdl-format", format)?;
        self.set_property("vid", vid)?;
        self.set_position_polled(self.polled())
    }

    /// Tells mpv whether Picture-in-Picture is open so `time-pos` and
    /// `demuxer-cache-time` are polled instead of waking every change.
    pub fn set_pip_open(&mut self, pip_open: bool) -> Result<(), Error> {
        self.pip_open = pip_open;
        self.set_position_polled(self.polled())
    }

    /// Whether playback stops to wait when the data of a stream runs out.
    pub fn set_waits_for_data(&self, waits: bool) -> Result<(), Error> {
        self.set_property("cache-pause", if waits { "yes" } else { "no" })
    }

    /// Stops decoding pictures while the window is hidden or the screen is
    /// locked, and starts again after. The sound goes on.
    pub fn set_unseen(&mut self, unseen: bool) -> Result<(), Error> {
        if self.unseen == unseen {
            return Ok(());
        }
        self.unseen = unseen;
        if !self.audio_only {
            self.set_property("vid", if unseen { "no" } else { "auto" })?;
            // The pictures start again at the last key frame, seconds back. While the sound runs they catch up with it. A
            // paused video has the time to do it right: after a seek to the same place, mpv starts both together.
            if !unseen && self.resumes_together() {
                self.command(&["seek", "0", "relative+exact"])?;
            }
        }
        self.set_position_polled(self.polled())
    }

    /// Whether what plays is a live stream, of which it is then followed how much is kept.
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
        if !live {
            self.status.kept_from = None;
        }
    }

    /// Whether nothing plays that a seek would interrupt.
    pub fn resumes_together(&self) -> bool {
        self.status.paused && self.status.seekable && self.has_loaded_file()
    }

    pub fn unseen(&self) -> bool {
        self.unseen
    }

    fn polled(&self) -> bool {
        self.audio_only || self.pip_open || self.background || self.unseen || self.coarse_position
    }

    /// Reads the position ten times a second instead of with every picture. mpv reports each change, so a video asked
    /// for a frame of the interface for its picture and for its position: a slow device then loses pictures.
    pub fn set_coarse_position(&mut self, coarse: bool) -> Result<(), Error> {
        self.coarse_position = coarse;
        self.set_position_polled(self.polled())
    }

    /// Marks this player as resting in the background warm/idle pool so
    /// `time-pos` and `demuxer-cache-time` do not wake the root viewport.
    /// Discrete events (such as `Event::Idle`) keep waking normally.
    pub fn set_background(&mut self, background: bool) -> Result<(), Error> {
        self.background = background;
        self.set_position_polled(self.polled())
    }

    /// Switches `time-pos` and `demuxer-cache-time` between being observed
    /// (a wakeup per change) and being read by [`Mpv::poll`] every [`POSITION_EVERY`].
    fn set_position_polled(&mut self, polled: bool) -> Result<(), Error> {
        if self.position_polled == polled {
            return Ok(());
        }
        self.position_polled = polled;
        // SAFETY: valid handle; TIME_POS and CACHED_UNTIL were registered by
        // `new` with static property names.
        let code = unsafe {
            if polled {
                let first = ffi::mpv_unobserve_property(self.handle.ptr(), TIME_POS);
                let second = ffi::mpv_unobserve_property(self.handle.ptr(), CACHED_UNTIL);
                if first < 0 { first } else { second }
            } else {
                let first = ffi::mpv_observe_property(
                    self.handle.ptr(),
                    TIME_POS,
                    c"time-pos".as_ptr(),
                    ffi::MPV_FORMAT_DOUBLE,
                );
                if first < 0 {
                    first
                } else {
                    ffi::mpv_observe_property(
                        self.handle.ptr(),
                        CACHED_UNTIL,
                        c"demuxer-cache-time".as_ptr(),
                        ffi::MPV_FORMAT_DOUBLE,
                    )
                }
            }
        };
        check(code, "observing the position")
    }

    /// What decodes and how many pictures were lost, for measuring.
    pub fn stats(&self) -> String {
        [
            ("decoder", "hwdec-current"),
            ("codec", "video-codec"),
            ("width", "width"),
            ("height", "height"),
            ("fps", "container-fps"),
            ("dropped", "frame-drop-count"),
            ("dropped-decoder", "decoder-frame-drop-count"),
            ("late", "vo-delayed-frame-count"),
            ("position", "time-pos"),
            ("speed", "speed"),
            ("paused", "pause"),
            ("avsync", "avsync"),
            ("ahead", "demuxer-cache-duration"),
            ("waiting", "paused-for-cache"),
        ]
        .map(|(name, property)| {
            let value = self.get_property(property);
            format!(
                "{name}={}",
                value.as_deref().unwrap_or("-").replace(' ', "_")
            )
        })
        .join(" ")
    }

    fn get_double(&self, name: &CStr) -> Option<f64> {
        let mut value = 0.0_f64;
        // SAFETY: `self.handle.ptr()` is a valid initialized handle and `value`
        // matches `MPV_FORMAT_DOUBLE`.
        let code = unsafe {
            ffi::mpv_get_property(
                self.handle.ptr(),
                name.as_ptr(),
                ffi::MPV_FORMAT_DOUBLE,
                (&mut value as *mut f64).cast(),
            )
        };
        (code >= 0).then_some(value)
    }

    fn get_flag(&self, name: &CStr) -> Option<bool> {
        let mut value: c_int = 0;
        // SAFETY: `self.handle.ptr()` is a valid initialized handle and `value`
        // matches `MPV_FORMAT_FLAG`.
        let code = unsafe {
            ffi::mpv_get_property(
                self.handle.ptr(),
                name.as_ptr(),
                ffi::MPV_FORMAT_FLAG,
                (&mut value as *mut c_int).cast(),
            )
        };
        (code >= 0).then_some(value != 0)
    }

    fn get_property(&self, name: &str) -> Option<String> {
        let name = CString::new(name).expect("property names have no NUL");
        // SAFETY: valid handle and name; the result is mpv's to free.
        unsafe {
            let value = ffi::mpv_get_property_string(self.handle.ptr(), name.as_ptr());
            if value.is_null() {
                return None;
            }
            let text = CStr::from_ptr(value).to_string_lossy().into_owned();
            ffi::mpv_free(value.cast());
            Some(text)
        }
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), Error> {
        let paused = if self.held.get().is_some() {
            self.held.set(Some(paused));
            true
        } else {
            paused
        };
        self.set_property("pause", if paused { "yes" } else { "no" })
    }

    /// Keeps the player silent: whatever loads or asks to play stays paused until
    /// [`Mpv::let_go`], which then does what was asked for last.
    pub fn hold(&self) -> Result<(), Error> {
        if self.held.get().is_none() {
            self.held.set(Some(self.status.paused));
        }
        self.set_property("pause", "yes")
    }

    pub fn let_go(&self) -> Result<(), Error> {
        match self.held.take() {
            Some(paused) => self.set_paused(paused),
            None => Ok(()),
        }
    }

    pub fn held(&self) -> bool {
        self.held.get().is_some()
    }

    /// Whether the player is paused, or while it is held would be.
    pub fn wants_pause(&self) -> bool {
        self.held.get().unwrap_or(self.status.paused)
    }

    /// Seeks to `seconds` from the start. `exact` is for a released seek
    /// bar; while it is dragged, keyframes answer faster.
    pub fn seek_to(&self, seconds: f64, exact: bool) -> Result<(), Error> {
        let flags = if exact {
            "absolute+exact"
        } else {
            "absolute+keyframes"
        };
        self.command(&["seek", &format!("{seconds:.3}"), flags])
    }

    pub fn seek_by(&self, seconds: f64) -> Result<(), Error> {
        self.command(&["seek", &format!("{seconds:.3}"), "relative"])
    }

    pub fn set_volume(&self, volume: f64) -> Result<(), Error> {
        self.set_property("volume", &volume_text(volume))
    }

    fn command(&self, args: &[&str]) -> Result<(), Error> {
        let owned: Vec<CString> = args
            .iter()
            .map(|arg| CString::new(arg.replace('\0', "")).expect("NUL removed"))
            .collect();
        let mut pointers: Vec<*const c_char> = owned.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(std::ptr::null());
        // SAFETY: a NULL-terminated array of strings that outlive the call.
        check(
            unsafe { ffi::mpv_command(self.handle.ptr(), pointers.as_mut_ptr()) },
            "running a command",
        )
    }

    fn set_property(&self, name: &str, value: &str) -> Result<(), Error> {
        let name = CString::new(name).expect("property names have no NUL");
        let value = CString::new(value.replace('\0', "")).expect("NUL removed");
        // SAFETY: valid handle and NUL-terminated strings.
        check(
            unsafe {
                ffi::mpv_set_property_string(self.handle.ptr(), name.as_ptr(), value.as_ptr())
            },
            "setting a property",
        )
    }

    /// Whether this file is actively playing rather than waiting at its end.
    pub fn is_playing(&self) -> bool {
        self.playback_events.active
            && self.playback_events.loaded
            && !self.status.idle
            && !self.status.paused
            && !self.status.buffering
            && !self.at_end
    }

    /// Reads every pending event without waiting. Call once per frame on
    /// the interface thread; the wakeup callback asks for that frame.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let was_at_end = self.at_end;
        loop {
            // SAFETY: valid handle; a zero timeout never blocks, and the
            // event stays valid until the next mpv_wait_event call.
            let event = unsafe { &*ffi::mpv_wait_event(self.handle.ptr(), 0.0) };
            match event.event_id {
                ffi::MPV_EVENT_NONE => break,
                ffi::MPV_EVENT_START_FILE => {
                    // SAFETY: mpv documents start-file's payload as this struct.
                    let start = unsafe { &*(event.data as *const ffi::mpv_event_start_file) };
                    self.file_started = true;
                    self.playback_events.start(start.playlist_entry_id);
                    self.ytdl_failure = None;
                }
                ffi::MPV_EVENT_PROPERTY_CHANGE => {
                    // SAFETY: mpv documents data as mpv_event_property here.
                    let property = unsafe { &*(event.data as *const ffi::mpv_event_property) };
                    // SAFETY: data matches the format mpv reports.
                    if self.playback_events.active
                        || matches!(event.reply_userdata, VOLUME | PAUSE | SPEED | MUTE)
                    {
                        unsafe { self.apply_property(event.reply_userdata, property) };
                    }
                }
                ffi::MPV_EVENT_FILE_LOADED if self.playback_events.loaded() => {
                    self.status.idle = false;
                    self.ytdl_failure = None;
                    events.push(Event::Loaded(self.load_id));
                }
                ffi::MPV_EVENT_PLAYBACK_RESTART
                    if self.playback_events.active && self.playback_events.loaded =>
                {
                    self.playback_events.restart();
                    self.status.idle = false;
                    self.status.buffering = false;
                }
                ffi::MPV_EVENT_END_FILE => {
                    self.file_started = false;
                    // Return freed demuxer/decoder pages even for superseded
                    // loads (resolution switches and video changes).
                    memory::trim_heap();
                    // SAFETY: mpv documents data as mpv_event_end_file here.
                    let end = unsafe { &*(event.data as *const ffi::mpv_event_end_file) };
                    if !self.playback_events.current(end.playlist_entry_id) {
                        continue;
                    }
                    match end.reason {
                        ffi::MPV_END_FILE_REASON_EOF => events.push(Event::Finished),
                        ffi::MPV_END_FILE_REASON_ERROR => {
                            log::warn!("mpv could not play: {}", Error::new(end.error, "playback"));
                            let failure = Failure::from_playback(
                                end.error,
                                self.playback_events.loaded,
                                self.ytdl_failure.take(),
                            );
                            events.push(Event::Failed(self.load_id, failure));
                        }
                        _ => self.ytdl_failure = None,
                    }
                }
                ffi::MPV_EVENT_LOG_MESSAGE => {
                    // SAFETY: mpv documents data as mpv_event_log_message here.
                    let message = unsafe { &*(event.data as *const ffi::mpv_event_log_message) };
                    if log::log_enabled!(target: "mpv", log::Level::Warn) {
                        log::warn!(target: "mpv", "mpv reported a playback diagnostic");
                    }
                    if self.playback_events.active {
                        // SAFETY: both strings are valid for the event's lifetime.
                        let prefix = unsafe { CStr::from_ptr(message.prefix) }.to_bytes();
                        if prefix == b"ytdl_hook" {
                            // SAFETY: `message.text` is valid for the event's lifetime.
                            let text = unsafe { CStr::from_ptr(message.text) }.to_string_lossy();
                            self.ytdl_failure = Failure::after_ytdl(self.ytdl_failure, &text);
                        }
                    }
                }
                ffi::MPV_EVENT_IDLE => {
                    self.file_started = false;
                    // Discrete idle event (emitted after demuxer and VO teardown
                    // finish; never coalesced like `idle-active` property updates).
                    if self.stop_pending && self.playback_events.expected.is_none() {
                        self.stop_pending = false;
                        memory::trim_heap();
                        events.push(Event::Idle);
                    }
                }
                ffi::MPV_EVENT_SHUTDOWN => break,
                _ => {}
            }
        }
        if self.position_polled && !self.background && self.playback_events.active {
            // Also read while paused: a paused seek moves `time-pos`, and
            // nothing else reports it while the property is not observed.
            let playing = self.is_playing();
            let now = std::time::Instant::now();
            if !playing
                || !self.coarse_position
                || self.unseen
                || self
                    .position_read
                    .is_none_or(|at| now.duration_since(at) >= POSITION_EVERY)
            {
                self.position_read = Some(now);
                self.status.position = self.get_double(c"time-pos").unwrap_or(0.0);
                self.status.cached_until = self.get_double(c"demuxer-cache-time").unwrap_or(0.0);
            }
            if playing {
                // SAFETY: the boxed context lives until Drop.
                unsafe { &*self.wakeup }.request_repaint_after_for(
                    if self.unseen {
                        POSITION_EVERY_UNSEEN
                    } else {
                        POSITION_EVERY
                    },
                    egui::ViewportId::ROOT,
                );
            }
        }
        self.status.follow_live(std::time::SystemTime::now());
        if self.live
            && self.playback_events.active
            && self.kept_read.is_none_or(|at| at.elapsed() >= KEPT_EVERY)
        {
            self.kept_read = Some(std::time::Instant::now());
            // mpv says of every stream from yt-dlp that it can be sought in. FFmpeg before 8 cannot in a live one.
            let sought_in = self.seeks_live.unwrap_or_else(|| {
                let version = self.get_property("ffmpeg-version").unwrap_or_default();
                seeks_in_live(&version)
            });
            self.seeks_live = Some(sought_in);
            self.status.kept_from = (!sought_in)
                .then(|| self.get_property("demuxer-cache-state"))
                .flatten()
                .and_then(|state| tracks::first_kept(&state));
        }
        // If `stop()` ran while no file had started (already idle, or a quick
        // `load -> stop` cancelled the queued playlist entry before
        // `START_FILE`), no `MPV_EVENT_IDLE` will follow; confirm idle now.
        if self.stop_pending
            && !self.file_started
            && self.playback_events.expected.is_none()
            && self.get_property("filename").is_none()
            && self.get_flag(c"idle-active") == Some(true)
        {
            self.stop_pending = false;
            memory::trim_heap();
            events.push(Event::Idle);
        }
        let playing = self.is_playing();
        if self.playback_events.started(playing) {
            events.push(Event::Started);
        }
        if self.at_end && !was_at_end && !events.contains(&Event::Finished) {
            events.push(Event::Finished);
        }
        events
    }

    /// # Safety
    ///
    /// `property.data` must point at a value of `property.format`, as mpv
    /// guarantees for a property-change event.
    unsafe fn apply_property(&mut self, id: u64, property: &ffi::mpv_event_property) {
        // SAFETY (all four): the caller guarantees data matches format, and
        // each read checks the format first. MPV_FORMAT_NONE means the
        // property is unavailable, as duration is before a file loads.
        let double = (property.format == ffi::MPV_FORMAT_DOUBLE)
            .then(|| unsafe { *(property.data as *const f64) });
        let flag = (property.format == ffi::MPV_FORMAT_FLAG)
            .then(|| unsafe { *(property.data as *const c_int) != 0 });
        let integer = (property.format == ffi::MPV_FORMAT_INT64)
            .then(|| unsafe { *(property.data as *const i64) });
        let raw_string = (property.format == ffi::MPV_FORMAT_STRING).then(|| {
            // SAFETY: caller guarantees `property.data` points at a `*const c_char`.
            unsafe { CStr::from_ptr(*(property.data as *const *const c_char)) }.to_string_lossy()
        });
        if id == EOF_REACHED {
            self.at_end = flag.unwrap_or(false);
            return;
        }
        let status = &mut self.status;
        match id {
            TIME_POS => status.position = double.unwrap_or(0.0),
            DURATION => status.duration = double.unwrap_or(0.0),
            CACHED_UNTIL => status.cached_until = double.unwrap_or(0.0),
            VOLUME => status.volume = double.unwrap_or(status.volume),
            PAUSE => status.paused = flag.unwrap_or(false),
            BUFFERING => status.buffering = flag.unwrap_or(false),
            IDLE => status.idle = flag.unwrap_or(true),
            SEEKABLE => status.seekable = flag.unwrap_or(false),
            MEDIA_TITLE => status.title = raw_string.map(std::borrow::Cow::into_owned),
            VIDEO_WIDTH => status.video_width = integer.unwrap_or(0),
            VIDEO_HEIGHT => status.video_height = integer.unwrap_or(0),
            VIDEO_ASPECT => {
                status.video_aspect = double
                    .filter(|aspect| aspect.is_finite() && *aspect > 0.0)
                    .unwrap_or(0.0);
            }
            FPS => status.fps = double.unwrap_or(0.0),
            CODEC => status.codec = raw_string.map(std::borrow::Cow::into_owned),
            // "no" (or nothing) while the CPU decodes.
            HWDEC => {
                status.hwdec = raw_string
                    .as_deref()
                    .filter(|name| !name.is_empty() && *name != "no")
                    .map(str::to_owned);
            }
            SPEED => status.speed = double.unwrap_or(1.0),
            MUTE => status.muted = flag.unwrap_or(false),
            TRACKS => {
                let tracks = raw_string
                    .as_deref()
                    .map(Tracks::from_track_list)
                    .unwrap_or_default();
                status.has_video = tracks.has_video;
                status.subtitles = tracks.subtitles;
            }
            _ => {}
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: removing the callback first means mpv never calls it with
        // the context freed below.
        unsafe {
            ffi::mpv_set_wakeup_callback(self.handle.ptr(), None, std::ptr::null_mut());
            drop(Box::from_raw(self.wakeup));
        }
    }
}

/// mpv's volume value: 0 to 100, as a whole number.
fn volume_text(volume: f64) -> String {
    format!("{:.0}", volume.clamp(0.0, 100.0))
}

/// mpv's client-event wakeup: only the root viewport runs the app logic
/// that drains these events. This callback may run on any thread.
unsafe extern "C" fn wake(context: *mut c_void) {
    // SAFETY: the pointer is the boxed context Mpv::new registered.
    let context = unsafe { &*(context as *const egui::Context) };
    // With a delay egui draws once for the request, without one twice.
    context.request_repaint_after_for(
        std::time::Duration::from_nanos(1),
        egui::ViewportId::ROOT,
    );
}

#[cfg(test)]
mod tests;
