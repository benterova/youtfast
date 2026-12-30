//! Second attempts at a refused play: a cached stream falls back once to
//! yt-dlp, and a video YouTube refuses signed out retries with the browser's
//! session.

use super::{App, HashSet, Instant, Mpv, PlaybackRequest, mpv};
use youtfast_youtube::backoff::{RequestIntent, RequestPermit};

/// Parameters kept while a cached direct stream load is opening so a stale or
/// refused stream URL can fall back once to fresh yt-dlp extraction.
pub(crate) struct DirectFallback {
    pub(super) load: mpv::LoadId,
    pub(super) start: Option<f64>,
    pub(super) paused: bool,
}

impl DirectFallback {
    pub(crate) fn at_live_edge(load: mpv::LoadId) -> Self {
        Self {
            load,
            start: None,
            paused: false,
        }
    }

    pub(super) fn retry(
        self,
        player: &mut Mpv,
        url: &str,
        request: &mut PlaybackRequest,
    ) -> Result<(), mpv::Error> {
        player.load_with_browser_session(url, self.start, false)?;
        if self.paused
            && let Err(error) = player.set_paused(true)
        {
            log::warn!("mpv: {error}");
        }
        // It's the same admitted play attempt. Keep its permit and deadline.
        request.load = player.load_id();
        Ok(())
    }
}

pub(crate) fn take_bot_check_retry(
    bot_checked: &mut HashSet<String>,
    video: &str,
    permit: &RequestPermit,
    player: &Mpv,
) -> bool {
    permit.is_probe() && player.has_browser_session() && bot_checked.remove(video)
}

impl App {
    /// Which browser's session mpv's yt-dlp falls back on for a video
    /// YouTube refuses signed out; `None` forgets it.
    pub(crate) fn set_playback_cookies(&mut self, browser: Option<String>) {
        if browser.is_some() {
            log::debug!("signed-in playback retry enabled");
        }
        if let Some(player) = &mut self.player {
            player.set_cookies_from_browser(browser.clone());
        }
        for (_, slot) in self.warm_pool.slots_mut() {
            slot.player.set_cookies_from_browser(browser.clone());
        }
        self.playback_browser = browser;
    }

    pub(super) fn retry_signed_in_playback(
        &mut self,
        intent: RequestIntent,
        enable_captions: bool,
    ) -> bool {
        let Ok(request) = self
            .backend
            .begin_playback(intent == RequestIntent::UserInitiated)
        else {
            return false;
        };
        let Some(player) = &mut self.player else {
            return false;
        };
        let paused = player.wants_pause();
        let retried = player.retry_signed_in().unwrap_or_else(|error| {
            log::warn!("mpv: {error}");
            false
        });
        if retried
            && paused
            && let Err(error) = player.set_paused(true)
        {
            log::warn!("mpv: {error}");
        }
        self.playback_request = retried.then(|| {
            let mut request = PlaybackRequest::new(
                player.load_id(),
                request,
                Instant::now(),
                self.backend.context(),
            );
            request.enable_captions = enable_captions;
            request
        });
        retried
    }
}
