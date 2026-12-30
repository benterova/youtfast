use std::time::SystemTime;

/// Further behind the edge of a live stream than this counts as behind it, in seconds. A stream normally plays some 10
/// to 25 seconds behind its newest part.
const LIVE_BEHIND: f64 = 35.0;
/// Closer than this it is live again. Between the two it stays what it was, so that the button does not flicker.
const LIVE_AGAIN: f64 = 25.0;

/// Where the newest part of a live stream ends. The player knows only what it has loaded, and it stops loading while it
/// is paused; the stream goes on, a second each second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveEdge {
    opened: SystemTime,
    /// The furthest known end, in seconds on the clock of the file, and when it was seen.
    end: f64,
    at: SystemTime,
}

impl LiveEdge {
    fn now(&self, now: SystemTime) -> f64 {
        // The clock of the wall, not `Instant`, which stands still while the tablet sleeps.
        self.end + now.duration_since(self.at).unwrap_or_default().as_secs_f64()
    }
}

/// What the interface shows about the current video.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Seconds played.
    pub position: f64,
    /// Length in seconds, or zero until mpv knows it (and for live streams).
    pub duration: f64,
    /// Seconds of the video already downloaded ahead.
    pub cached_until: f64,
    /// Only means something for a live stream.
    pub live_edge: Option<LiveEdge>,
    /// Where what is kept of a stream begins that can only be sought in as far as it is loaded: with older FFmpeg
    /// libraries every live stream. `None` for all others.
    pub kept_from: Option<f64>,
    /// The live stream was left behind; see [`Status::behind_live`].
    pub fell_behind: bool,
    pub paused: bool,
    /// Waiting for the network, at the start or after a seek.
    pub buffering: bool,
    /// Nothing is loaded.
    pub idle: bool,
    /// The loaded file has a video track; false before one loads and for
    /// audio-only files.
    pub has_video: bool,
    /// A seek can land: false while nothing is loaded and while a video
    /// is still opening.
    pub seekable: bool,
    pub title: Option<String>,
    /// 0 to 100.
    pub volume: f64,
    /// The decoded picture's size in pixels, or zero before the first frame.
    pub video_width: i64,
    pub video_height: i64,
    /// The displayed picture's width/height, after rotation and aspect
    /// correction, or zero before the first frame, after [`crate::Mpv::load`] or
    /// after `stop`; a reload or signed-in retry keeps the previous aspect.
    pub video_aspect: f64,
    /// Frames per second the file declares, or zero when unknown.
    pub fps: f64,
    /// The video codec, as mpv names it: "vp9", "av1", "h264".
    pub codec: Option<String>,
    /// The hardware decoder in use ("vaapi", "nvdec"), or `None` while the
    /// CPU decodes.
    pub hwdec: Option<String>,
    /// The playback speed, 1 at normal speed.
    pub speed: f64,
    pub muted: bool,
    /// The captions the video offers, as yt-dlp handed them to mpv.
    pub subtitles: Vec<Subtitle>,
    /// This file bypassed yt-dlp; captions require a reload through the hook.
    pub direct_stream: bool,
}

impl Status {
    pub fn captions_available(&self) -> bool {
        !self.subtitles.is_empty() || (self.direct_stream && !self.idle)
    }
}

/// A captions track of the video playing.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtitle {
    /// mpv's track id, for `sid`.
    pub id: i64,
    /// The language code yt-dlp gave ("en", "pt-BR", "en-orig").
    pub lang: String,
    /// The name to show ("English", "English (auto-generated)").
    pub title: String,
    pub selected: bool,
}

/// What mpv's `track-list` says about the loaded file.
#[derive(Default)]
pub(super) struct Tracks {
    pub(super) subtitles: Vec<Subtitle>,
    pub(super) has_video: bool,
}

impl Tracks {
    /// The tracks in mpv's `track-list`, which it hands over as JSON.
    pub(super) fn from_track_list(json: &str) -> Self {
        let Ok(serde_json::Value::Array(tracks)) = serde_json::from_str(json) else {
            return Self::default();
        };
        Self {
            has_video: tracks.iter().any(|track| {
                track["type"] == "video"
                    && track["selected"].as_bool().unwrap_or(false)
                    && !track["albumart"].as_bool().unwrap_or(false)
            }),
            subtitles: tracks
                .iter()
                .filter(|track| track["type"] == "sub")
                .filter_map(|track| {
                    let id = track["id"].as_i64()?;
                    let lang = track["lang"].as_str().unwrap_or_default().to_owned();
                    let title = track["title"]
                        .as_str()
                        .filter(|title| !title.is_empty())
                        .map_or_else(|| lang.clone(), str::to_owned);
                    Some(Subtitle {
                        id,
                        lang,
                        title,
                        selected: track["selected"].as_bool().unwrap_or(false),
                    })
                })
                .collect(),
        }
    }
}

impl Status {
    /// The end of what is known of a live stream, on the clock of the file.
    pub fn live_end(&self) -> f64 {
        self.live_end_at(SystemTime::now())
    }

    fn live_end_at(&self, now: SystemTime) -> f64 {
        let loaded = self.duration.max(self.cached_until);
        self.live_edge
            .map_or(loaded, |edge| loaded.max(edge.now(now)))
    }

    /// The oldest part of a live stream that can still be played. How far back that is was known when it opened.
    pub fn live_start(&self) -> f64 {
        if let Some(from) = self.kept_from {
            return from;
        }
        self.live_edge.map_or(0.0, |edge| {
            let passed = edge.at.duration_since(edge.opened).unwrap_or_default();
            let kept = edge.end - passed.as_secs_f64();
            (self.live_end() - kept).max(0.0)
        })
    }

    /// How many seconds a live stream plays behind its newest part, if that is more than usual.
    pub fn behind_live(&self) -> Option<f64> {
        self.behind_live_at(SystemTime::now())
    }

    fn behind_live_at(&self, now: SystemTime) -> Option<f64> {
        let end = self.live_end_at(now);
        let behind = end - self.position;
        let most = if self.fell_behind {
            LIVE_AGAIN
        } else {
            LIVE_BEHIND
        };
        (end > 0.0 && behind > most).then_some(behind)
    }

    /// Call after the position and what is loaded were read.
    pub(crate) fn follow_live(&mut self, now: SystemTime) {
        let loaded = self.duration.max(self.cached_until);
        // Before the first picture the position says nothing.
        if loaded <= 0.0 || self.position <= 0.0 || self.idle {
            return;
        }
        let edge = self.live_edge.get_or_insert(LiveEdge {
            opened: now,
            end: loaded,
            at: now,
        });
        if loaded > edge.now(now) {
            edge.end = loaded;
            edge.at = now;
        }
        self.fell_behind = self.behind_live_at(now).is_some();
    }
}

/// The start of the oldest range in mpv's `demuxer-cache-state`.
pub(crate) fn first_kept(state: &str) -> Option<f64> {
    let state: serde_json::Value = serde_json::from_str(state).ok()?;
    let ranges = state.get("seekable-ranges")?.as_array()?;
    let starts = ranges.iter().filter_map(|range| range.get("start")?.as_f64());
    starts.reduce(f64::min)
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use std::time::Duration;

    struct Stream {
        status: Status,
        opened: SystemTime,
    }

    impl Stream {
        /// One that keeps an hour and was opened 12 seconds behind its edge.
        fn open() -> Self {
            let mut stream = Self {
                status: Status::default(),
                opened: SystemTime::now(),
            };
            stream.at(0.0, 3588.0, 3600.0);
            stream
        }

        fn at(&mut self, passed: f64, position: f64, loaded: f64) -> Option<f64> {
            let now = self.opened + Duration::from_secs_f64(passed);
            self.status.position = position;
            self.status.cached_until = loaded;
            self.status.follow_live(now);
            self.status.behind_live_at(now)
        }
    }

    #[test]
    fn a_stream_that_plays_on_is_live() {
        let mut stream = Stream::open();
        for second in 1..600 {
            let passed = f64::from(second);
            // Its parts come five seconds at a time.
            let loaded = 3600.0 + f64::from(second / 5 * 5);
            assert_eq!(stream.at(passed, 3588.0 + passed, loaded), None);
        }
    }

    #[test]
    fn after_a_pause_it_is_behind_though_nothing_more_was_loaded() {
        let mut stream = Stream::open();
        // Paused for ten minutes, the player loaded one minute.
        assert!(stream.at(600.0, 3588.0, 3660.0).unwrap() > 600.0);
        // It plays on and gets close to the end of what it had loaded: not live.
        let behind = stream.at(640.0, 3628.0, 3660.0).unwrap();
        assert!((behind - 612.0).abs() < 1.0, "{behind}");
        // At the edge it is live again.
        assert_eq!(stream.at(645.0, 4230.0, 4245.0), None);
    }

    #[test]
    fn seeking_back_is_behind_and_the_edge_stays_known() {
        let mut stream = Stream::open();
        let behind = stream.at(10.0, 1800.0, 1860.0).unwrap();
        assert!((behind - 1810.0).abs() < 1.0);
    }

    #[test]
    fn it_does_not_flicker_between_live_and_behind() {
        let mut stream = Stream::open();
        assert_eq!(stream.at(10.0, 3580.0, 3610.0), None); // 30 s: not yet
        assert!(stream.at(10.0, 3570.0, 3610.0).is_some()); // 40 s
        assert!(stream.at(10.0, 3580.0, 3610.0).is_some()); // 30 s: still
        assert_eq!(stream.at(10.0, 3590.0, 3610.0), None);
    }

    #[test]
    fn a_stream_that_is_not_sought_in_begins_where_it_is_kept() {
        let mut stream = Stream::open();
        stream.status.kept_from = Some(3500.0);
        assert_eq!(stream.status.live_start(), 3500.0);
        let state = r#"{"cache-end":10.5,"seekable-ranges":[{"start":8.0,"end":9.0},{"start":3.5,"end":7.0}]}"#;
        assert_eq!(first_kept(state), Some(3.5));
        assert_eq!(first_kept("{}"), None);
    }

    #[test]
    fn what_can_be_played_moves_along() {
        let mut stream = Stream::open();
        stream.at(1.0, 3589.0, 3601.0);
        assert!(stream.status.live_start() < 5.0);
        stream.opened -= Duration::from_secs(1000);
        stream.status.live_edge.as_mut().unwrap().opened -= Duration::from_secs(1000);
        stream.status.live_edge.as_mut().unwrap().at -= Duration::from_secs(1000);
        assert!((stream.status.live_start() - 1000.0).abs() < 5.0);
    }
}
