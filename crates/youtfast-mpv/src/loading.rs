use super::{Error, LoadId, Mpv};

/// Pre-extracted direct media stream URLs or local files passed to
/// [`Mpv::load_direct`] without invoking `ytdl_hook`.
pub struct DirectLoad<'a> {
    pub primary_url: &'a str,
    pub audio_url: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub sub_files: &'a [String],
    pub start: Option<f64>,
    pub paused: bool,
}

impl Mpv {
    /// Opens a YouTube link (or anything else mpv plays) in place of the
    /// current video, from `start` seconds when given (where it was left).
    /// Below zero they count from the end: of a live stream, from its edge.
    /// It plays signed out: signed in, yt-dlp offers YouTube's web clients
    /// only, which hand out little more than one 360p stream without a PO
    /// token. [`Mpv::retry_signed_in`] covers what needs the session.
    pub fn load(&mut self, url: &str, start: Option<f64>) -> Result<(), Error> {
        self.load_with_browser_session(url, start, false)
    }

    pub fn has_browser_session(&self) -> bool {
        self.cookies_from_browser.is_some()
    }

    /// Whether this player holds a loaded, non-idle media file that can be
    /// paused in a warm tab slot and resumed immediately.
    pub fn has_loaded_file(&self) -> bool {
        self.playback_events.active && self.playback_events.loaded && !self.status.idle
    }

    /// Whether the active load used the configured browser session.
    pub fn is_signed_in(&self) -> bool {
        self.signed_in
    }

    /// Opens pre-extracted direct stream URLs without invoking `ytdl_hook`.
    /// Clears any stale `ytdl_hook` JSON so [`Mpv::take_ytdl_json`] will not report
    /// the previous video's metadata after this load finishes.
    pub fn load_direct(&mut self, spec: &DirectLoad<'_>) -> Result<(), Error> {
        self.current = None;
        self.signed_in = false;
        self.quick = false;
        self.clear_ytdl_result();
        let options = direct_load_options(&DirectLoad {
            paused: spec.paused || self.held(),
            ..*spec
        });
        self.load_with(spec.primary_url, &options)?;
        self.status.direct_stream = true;
        self.status.video_aspect = 0.0;
        self.set_paused(spec.paused)
    }

    /// Opens a fresh load using the configured browser session when requested.
    pub fn load_with_browser_session(
        &mut self,
        url: &str,
        start: Option<f64>,
        signed_in: bool,
    ) -> Result<(), Error> {
        let signed_in = signed_in && self.has_browser_session();
        self.load_by(url, start, signed_in, !signed_in)
    }

    fn load_by(
        &mut self,
        url: &str,
        start: Option<f64>,
        signed_in: bool,
        quick: bool,
    ) -> Result<(), Error> {
        self.quick = quick;
        self.current = Some((url.to_owned(), start));
        self.signed_in = signed_in && self.has_browser_session();
        match (
            start,
            self.cookies_from_browser
                .as_deref()
                .filter(|_| self.signed_in),
        ) {
            (start, Some(browser)) => self.load_with(
                url,
                &joined([start_option(start), Some(session_option(browser))]),
            )?,
            (start, None) => {
                let options = joined([start_option(start), quick.then(quick_option)]);
                self.load_with(url, &options)?;
            }
        }
        // Clear after `replace` drains earlier observations, so the previous
        // video's queued aspect cannot be applied to this load.
        self.status.video_aspect = 0.0;
        self.set_paused(false)
    }

    /// Loads the last video again through the browser's session, once,
    /// after YouTube refused it signed out (an age limit or a private video). False when there is no session or it was tried.
    pub fn retry_signed_in(&mut self) -> Result<bool, Error> {
        let (true, Some((url, start)), false) = (
            self.has_browser_session(),
            self.current.clone(),
            self.signed_in,
        ) else {
            return Ok(false);
        };
        self.load_with_browser_session(&url, start, true)?;
        Ok(true)
    }

    /// Loads the last video again by every route yt-dlp knows, once, after
    /// the quick one failed. False when that is not what failed.
    pub fn retry_thoroughly(&mut self) -> Result<bool, Error> {
        let (true, Some((url, start))) = (self.quick, self.current.clone()) else {
            return Ok(false);
        };
        self.load_by(&url, start, false, false)?;
        Ok(true)
    }

    /// Opens `url` again at `position`, keeping it paused or playing: how a
    /// new quality takes effect. mpv asks yt-dlp for the streams again,
    /// through the session when the video needed it.
    ///
    /// `position` as for [`Mpv::load`].
    pub fn reload(
        &mut self,
        url: &str,
        position: Option<f64>,
        paused: bool,
    ) -> Result<(), Error> {
        self.current = Some((url.to_owned(), position));
        let pause = if paused || self.held() { "yes" } else { "no" };
        let mut options = joined([start_option(position), Some(format!("pause={pause}"))]);
        if self.signed_in
            && let Some(browser) = &self.cookies_from_browser
        {
            options.push(',');
            options.push_str(&session_option(browser));
        } else if self.quick {
            options.push(',');
            options.push_str(&quick_option());
        }
        self.load_with(url, &options)
    }

    /// Opens the live stream that is open anew at its edge, from the address that yt-dlp found for it, which holds for
    /// hours. Asking yt-dlp again takes many times as long. False when no address is known.
    ///
    /// Of a stream that has ended in the meantime, only the last seconds play, not all of it from its beginning.
    pub fn open_live_again(&mut self) -> Result<bool, Error> {
        let Some(url) = self
            .has_loaded_file()
            .then(|| self.get_property("stream-open-filename"))
            .flatten()
            .filter(|url| !url.contains("youtube.com/watch"))
        else {
            return Ok(false);
        };
        let agent = self.get_property("user-agent").filter(|agent| !agent.is_empty());
        let aspect = self.status.video_aspect;
        let options = direct_load_options(&DirectLoad {
            primary_url: &url,
            audio_url: None,
            user_agent: agent.as_deref(),
            sub_files: &[],
            start: Some(-LIVE_DELAY),
            paused: self.held(),
        });
        self.load_with(&url, &options)?;
        self.status.video_aspect = aspect;
        self.set_paused(false)?;
        Ok(true)
    }

    /// What is known of the live stream's place no longer counts: the next load opens it at its edge.
    pub fn forget_live_place(&mut self) {
        self.status.live_edge = None;
        self.status.fell_behind = false;
        self.status.position = 0.0;
        self.status.duration = 0.0;
        self.status.cached_until = 0.0;
    }

    /// Unloads the video when its last tab closes and discards pending playback events.
    pub fn stop(&mut self) -> Result<(), Error> {
        self.replace(&["stop"])?;
        // Release ytdl_hook's cached extraction JSON (often several megabytes)
        // when no video is open. Missing properties on older mpv builds are harmless.
        self.clear_ytdl_result();
        self.stop_pending = true;
        self.status.video_aspect = 0.0;
        // Nothing left for a signed-in retry to reload.
        self.current = None;
        self.status.buffering = false;
        Ok(())
    }

    /// The browser whose YouTube session yt-dlp reads itself
    /// (`browser[+keyring][:profile]`) for a video refused signed out;
    /// `None` forgets it. The session never passes through a file.
    pub fn set_cookies_from_browser(&mut self, browser: Option<String>) {
        self.cookies_from_browser = browser;
    }

    fn clear_ytdl_result(&self) {
        let _ = self.command(&["del", "user-data/mpv/ytdl/json-subprocess-result"]);
    }

    /// Take the hook's extraction result once, on its matching `Loaded` event.
    pub fn take_ytdl_json(&self, load: LoadId) -> Option<String> {
        if load != self.load_id {
            return None;
        }
        if let Some(stdout) = self.get_property("user-data/mpv/ytdl/json-subprocess-result/stdout")
        {
            self.clear_ytdl_result();
            return Some(unquoted(stdout));
        }
        // Read as a whole, the result is JSON with yt-dlp's output inside.
        let result = self.get_property("user-data/mpv/ytdl/json-subprocess-result")?;
        self.clear_ytdl_result();
        let result: serde_json::Value = serde_json::from_str(&result).ok()?;
        result.get("stdout")?.as_str().map(str::to_owned)
    }
}

/// How far from the end a live stream is opened anew.
const LIVE_DELAY: f64 = 12.0;

/// Without a place to start, the option is left out: a live stream then opens at its edge. Zero would be the oldest part
/// that YouTube still has, up to hours ago.
fn start_option(start: Option<f64>) -> Option<String> {
    start.map(|start| format!("start={start:.3}"))
}

fn joined<const N: usize>(options: [Option<String>; N]) -> String {
    let options: Vec<String> = options.into_iter().flatten().collect();
    options.join(",")
}

#[test]
fn only_a_known_place_is_named_as_the_start() {
    let quick = || Some("ytdl=yes".to_owned());
    // YouTube's live streams begin up to hours ago; they open at their edge.
    assert_eq!(joined([start_option(None), quick()]), "ytdl=yes");
    assert_eq!(joined([start_option(None), None]), "");
    assert_eq!(joined([start_option(Some(12.5)), quick()]), "start=12.500,ytdl=yes");
    assert_eq!(joined([start_option(Some(-600.0))]), "start=-600.000");
}

/// yt-dlp's options for every load. The format sort bounds the streams to
/// `resolution`: `res` is a format's smaller side, and `res:1080` prefers
/// the largest at or below 1080. The captions are the uploader's and
/// YouTube's automatic ones in `captions`' languages (base codes, "pt"),
/// plus the automatic captions in the video's own language (`-orig`); mpv
/// opens a track only once it is shown. A list value goes in brackets, mpv's quoting, so its
/// commas stay inside it.
pub(super) fn raw_options(resolution: u32, captions: &[String]) -> String {
    let mut languages: Vec<String> = captions
        .iter()
        .filter(|lang| !lang.is_empty() && lang.chars().all(|c| c.is_ascii_alphanumeric()))
        // The language, a region ("pt-BR") and one translation into it
        // ("pt-en"), not the translations' own regions ("pt-PT-de-DE").
        .map(|lang| format!("{lang}(-[a-zA-Z0-9]+)?"))
        .collect();
    languages.push(".*-orig".to_owned());
    // A finished live stream's chat replay is listed as captions.
    languages.push("-live_chat".to_owned());
    format!(
        "format-sort=[{}],write-auto-subs=,sub-langs=[{}]",
        super::formats::sort(resolution),
        languages.join(",")
    )
}

/// The per-file option that adds the browser's session to yt-dlp's
/// options for one load. The value goes as `%length%value`, mpv's quoting
/// in a `loadfile` option list, so a comma in a profile's name cannot
/// split it.
fn session_option(browser: &str) -> String {
    let value = format!("cookies-from-browser={browser}");
    format!("ytdl-raw-options-append=%{}%{value}", value.len())
}

/// The client whose streams need no JavaScript puzzle solved. On a tablet
/// that saves about four seconds a video; what it does not have, yt-dlp's
/// own choice of clients gets on the second try.
const QUICK_CLIENT: &str = "visionos";

/// As [`super::STREAM_OPTIONS`], but a refused stream is tried again only once, a second later: this client's streams are
/// open at once or never, and then the second try with all clients should not come 11 seconds late.
const QUICK_STREAM_OPTIONS: &str = "reconnect=1,reconnect_on_http_error=403,reconnect_delay_max=1";

/// The per-file options that keep yt-dlp to [`QUICK_CLIENT`].
fn quick_option() -> String {
    let value = format!("extractor-args=youtube:player_client={QUICK_CLIENT}");
    format!(
        "ytdl-raw-options-append=%{}%{value},stream-lavf-o=%{}%{QUICK_STREAM_OPTIONS}",
        value.len(),
        QUICK_STREAM_OPTIONS.len()
    )
}

/// Formats per-file `loadfile` options for a direct stream load, length-quoting
/// URLs and headers with `%<len>%` so commas or `=` inside them stay intact.
fn direct_load_options(spec: &DirectLoad<'_>) -> String {
    let mut parts = vec![
        "ytdl=no".to_owned(),
        format!("pause={}", if spec.paused { "yes" } else { "no" }),
    ];
    if let Some(start) = spec.start.filter(|s| s.is_finite() && *s != 0.0) {
        parts.push(format!("start={start:.3}"));
    }
    if let Some(audio) = spec.audio_url {
        parts.push(format!("audio-file=%{}%{audio}", audio.len()));
    }
    if let Some(ua) = spec.user_agent {
        parts.push(format!("user-agent=%{}%{ua}", ua.len()));
    }
    for sub in spec.sub_files {
        if !sub.is_empty() {
            parts.push(format!("sub-files-append=%{}%{sub}", sub.len()));
        }
    }
    parts.join(",")
}

/// mpv hands a user-data string back JSON-encoded, quotes and escapes
/// included; yt-dlp's own JSON is an object, so a string is unwrapped.
fn unquoted(value: String) -> String {
    serde_json::from_str::<String>(&value).unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yt_dlp_output_is_read_through_mpv_quoting() {
        let json = r#"{"id": "abc", "formats": []}"#;
        let quoted = serde_json::to_string(json).unwrap();
        assert_eq!(unquoted(quoted), json);
        assert_eq!(unquoted(json.to_owned()), json);
    }

    #[test]
    fn direct_load_options_length_quote_urls_and_headers() {
        let subs = vec![
            "/downloads/My Video, Part 1 [dQw4w9WgXcQ].en.vtt".to_owned(),
            "/downloads/My Video, Part 1 [dQw4w9WgXcQ].pt-orig.vtt".to_owned(),
        ];
        let options = direct_load_options(&DirectLoad {
            primary_url: "https://video.example.invalid/stream?a=1,2",
            audio_url: Some("https://audio.example.invalid/a?x=1,2"),
            user_agent: Some("Mozilla/5.0 (X11; Linux, x86_64)"),
            sub_files: &subs,
            start: Some(42.5),
            paused: true,
        });
        assert!(options.contains("ytdl=no"));
        assert!(options.contains("pause=yes"));
        assert!(options.contains("start=42.500"));
        assert!(options.contains("audio-file=%37%https://audio.example.invalid/a?x=1,2"));
        assert!(options.contains("user-agent=%32%Mozilla/5.0 (X11; Linux, x86_64)"));
        assert!(options.contains(&format!("sub-files-append=%{}%{}", subs[0].len(), subs[0])));
        assert!(options.contains(&format!("sub-files-append=%{}%{}", subs[1].len(), subs[1])));

        let minimal = direct_load_options(&DirectLoad {
            primary_url: "https://video.example.invalid/s",
            audio_url: None,
            user_agent: None,
            sub_files: &[],
            start: Some(0.0),
            paused: false,
        });
        assert_eq!(minimal, "ytdl=no,pause=no");
    }
}
