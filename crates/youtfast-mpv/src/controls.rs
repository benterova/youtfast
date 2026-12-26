use super::{Error, Mpv, Tracks, loading::raw_options};

impl Mpv {
    /// Recent compressed stream rate, in bits per second, when reported by mpv.
    pub fn stream_bitrate(&self) -> Option<f64> {
        let video = self.get_double(c"video-bitrate")?;
        let audio = self.get_double(c"audio-bitrate").unwrap_or_default();
        let rate = video + audio;
        (rate.is_finite() && rate > 0.0).then_some(rate)
    }

    /// Sets how much video mpv keeps buffered ahead and behind in memory.
    pub fn set_buffer_limits(&self, ahead: &str, back: &str) -> Result<(), Error> {
        self.set_property("demuxer-max-bytes", ahead)?;
        self.set_property("demuxer-max-back-bytes", back)
    }

    /// Bounds how many seconds ahead mpv prefetches (`cache-secs`) and the
    /// remaining-buffer floor before prefetching resumes
    /// (`demuxer-hysteresis-secs`).
    pub fn set_cache_window(&self, cache_secs: u32, hysteresis_secs: u32) -> Result<(), Error> {
        let cache = cache_secs.to_string();
        let hysteresis = hysteresis_secs.to_string();
        self.set_property("cache-secs", &cache)?;
        if let Err(error) = self.set_property("demuxer-hysteresis-secs", &hysteresis) {
            // Older libmpv releases may lack hysteresis; cache-secs still holds.
            log::debug!("mpv rejected demuxer-hysteresis-secs: {error}");
        }
        Ok(())
    }

    /// Bounds the streams of the next video loaded to `resolution` (720 for
    /// 720p), by its smaller side, so a vertical video is judged like
    /// YouTube labels it. Below that, yt-dlp picks the best.
    pub fn set_max_resolution(&mut self, resolution: u32) -> Result<(), Error> {
        self.max_resolution = resolution;
        self.set_property("ytdl-raw-options", &raw_options(resolution, &self.captions))
    }

    /// The captions' languages yt-dlp offers from the next video loaded,
    /// besides the original language's automatic captions.
    pub fn set_caption_languages(&mut self, languages: Vec<String>) -> Result<(), Error> {
        if languages == self.captions {
            return Ok(());
        }
        self.captions = languages;
        self.set_property(
            "ytdl-raw-options",
            &raw_options(self.max_resolution, &self.captions),
        )
    }

    /// Reads tracks after an explicit captions request, independent of when
    /// the asynchronous track-list observation reaches the caller.
    pub fn refresh_subtitles(&mut self) {
        let tracks = self
            .get_property("track-list")
            .as_deref()
            .map(Tracks::from_track_list)
            .unwrap_or_default();
        self.status.subtitles = tracks.subtitles;
    }

    /// Shows the captions track `id` (from [`crate::Status::subtitles`]), or none.
    pub fn set_subtitle(&self, id: Option<i64>) -> Result<(), Error> {
        match id {
            Some(id) => self.set_property("sid", &id.to_string()),
            None => self.set_property("sid", "no"),
        }
    }

    /// Caption appearance stays within mpv's subtitle renderer: no extra
    /// image downloads or text rendering on the interface thread.
    pub fn set_caption_style(&self, scale: f64, background: bool) -> Result<(), Error> {
        let scale = if scale.is_finite() {
            scale.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.set_property("sub-scale", &format!("{scale:.2}"))?;
        self.set_property(
            "sub-back-color",
            if background { "#C0000000" } else { "#00000000" },
        )?;
        self.set_property(
            "sub-border-style",
            if background {
                "background-box"
            } else {
                "outline-and-shadow"
            },
        )
    }

    /// 0.25 to 2, as YouTube offers.
    pub fn set_speed(&self, speed: f64) -> Result<(), Error> {
        self.set_property("speed", &format!("{:.2}", speed.clamp(0.25, 2.0)))
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), Error> {
        self.set_property("mute", if muted { "yes" } else { "no" })
    }

    /// One frame ahead or back, pausing: the `.` and `,` keys.
    pub fn frame_step(&self, forward: bool) -> Result<(), Error> {
        // mpv plays for a moment to get there.
        if self.held() {
            return Ok(());
        }
        self.command(&[if forward {
            "frame-step"
        } else {
            "frame-back-step"
        }])
    }

    /// Plays the video over and over, as Shorts do, from the next load on.
    pub fn set_looping(&self, looping: bool) -> Result<(), Error> {
        self.set_property("loop-file", if looping { "inf" } else { "no" })
    }
}
