//! The desktop's media controls (MPRIS on Linux, where the panel's player
//! widget, the lock screen and `playerctl` read them): what is playing,
//! and the commands media keys and those panels send back.

use std::time::{Duration, Instant};

use fastframe_now_playing as np;

use crate::Action;
use crate::State;
use youtfast_mpv::Status;

/// A desktop command mapped onto what the app does with it.
#[derive(Debug, PartialEq)]
pub enum Effect {
    Action(Box<Action>),
    /// Brings the window forward.
    Raise,
    /// Closes the app.
    Quit,
}

impl Effect {
    fn action(action: Action) -> Self {
        Self::Action(Box::new(action))
    }
}

/// The controls' handle; the controls run on a thread of their own.
pub struct MediaControls {
    controls: np::NowPlaying,
    /// What the last state sent was built from, and when.
    sent: Option<(Inputs, Instant)>,
}

/// How long a state built from the same inputs is trusted: the position
/// moves on its own, and what the next and previous buttons offer depends
/// on lists that are costly to compare every frame.
const REFRESH: Duration = Duration::from_millis(500);

/// What decides the media state besides the position and the queue.
#[derive(Debug, PartialEq)]
struct Inputs {
    video: Option<(String, String)>,
    /// The TV that plays it.
    tv: Option<String>,
    status: Option<(Option<String>, bool, bool, u64, u64)>,
}

impl Inputs {
    fn of(state: &State, status: Option<&Status>) -> Self {
        Self {
            video: state
                .watching
                .as_ref()
                .map(|video| (video.id.clone(), video.title.clone())),
            tv: tv(state).map(str::to_owned),
            status: status.map(|status| {
                (
                    status.title.clone(),
                    status.paused,
                    status.idle,
                    status.duration.to_bits(),
                    status.volume.to_bits(),
                )
            }),
        }
    }

    /// [`Inputs::of`] equals `self`, without building it.
    fn same(&self, state: &State, status: Option<&Status>) -> bool {
        let video = match (&self.video, &state.watching) {
            (None, None) => true,
            (Some((id, title)), Some(video)) => *id == video.id && *title == video.title,
            _ => false,
        };
        let status = match (&self.status, status) {
            (None, None) => true,
            (Some((title, paused, idle, duration, volume)), Some(status)) => {
                *title == status.title
                    && *paused == status.paused
                    && *idle == status.idle
                    && *duration == status.duration.to_bits()
                    && *volume == status.volume.to_bits()
            }
            _ => false,
        };
        video && status && self.tv.as_deref() == tv(state)
    }
}

impl MediaControls {
    /// Starts the controls. On the main thread: macOS delivers the events
    /// there.
    pub fn start(ctx: &egui::Context) -> Self {
        let waker = ctx.clone();
        Self {
            controls: np::NowPlaying::start(np::App::new("youtfast", "YouTFast"), move || {
                waker.request_repaint()
            }),
            sent: None,
        }
    }

    /// What the desktop asked for since the last call.
    pub fn commands(&self, state: &State) -> Vec<Effect> {
        self.controls
            .commands()
            .iter()
            .filter_map(|command| effect(command, state))
            .collect()
    }

    /// Tells the desktop what is playing now.
    pub fn update(&mut self, state: &State, status: Option<&Status>) {
        // Building the state allocates its strings: while the inputs are
        // the same, the position and the queue can still change, which the
        // controls take at most twice a second. With nothing on screen, or
        // mpv idle, the state is empty whatever else changes, so repeated
        // frames skip updating altogether.
        let now = Instant::now();
        if let Some((inputs, at)) = &self.sent
            && !should_publish(inputs, *at, now, state, status)
        {
            return;
        }
        self.controls.update(media_state(state, status));
        self.sent = Some((Inputs::of(state, status), now));
    }

    /// Tells clients where playback is after a seek, so they jump.
    pub fn seeked(&self, position: f64) {
        self.controls
            .seeked(Duration::from_secs_f64(position.max(0.0)));
    }
}

/// What a desktop command becomes, or `None` when it does not apply now.
fn effect(command: &np::Command, state: &State) -> Option<Effect> {
    let action = match command {
        np::Command::Play => Action::SetPaused(false),
        np::Command::Pause | np::Command::Stop => {
            eprintln!("youtfast: paused from outside the app");
            Action::SetPaused(true)
        }
        np::Command::PlayPause => Action::TogglePause,
        np::Command::Next => Action::PlayNext,
        np::Command::Previous => Action::PlayPrevious,
        np::Command::SeekBy(ms) => Action::SeekBy(*ms as f64 / 1000.0),
        np::Command::SetPosition { track_id, position } => {
            // Only the video on screen can be sought.
            if state.watching.as_ref().is_none_or(|v| &v.id != track_id) {
                return None;
            }
            Action::SeekTo {
                seconds: position.as_secs_f64(),
                exact: true,
            }
        }
        np::Command::SetVolume(volume) => Action::SetVolume(volume.clamp(0.0, 1.0) * 100.0),
        np::Command::OpenUri(uri) if youtfast_core::links::video_id_from_link(uri).is_some() => {
            Action::Search(uri.clone())
        }
        np::Command::Raise => return Some(Effect::Raise),
        np::Command::Quit => return Some(Effect::Quit),
        _ => return None,
    };
    Some(Effect::action(action))
}

/// Whether the controls need a new state: the inputs changed, or the ones
/// left out of them (the position, the queue) may have since the last one.
fn should_publish(
    prev: &Inputs,
    sent_at: Instant,
    now: Instant,
    state: &State,
    status: Option<&Status>,
) -> bool {
    if !prev.same(state, status) {
        return true;
    }
    // `media_state` is empty then, whatever the position or the queue. A
    // paused video still moves with a seek, and the queue can change under it.
    let empty = state.watching.is_none() || status.is_none_or(|s| s.idle);
    !empty && now.duration_since(sent_at) >= REFRESH
}

/// The name of the TV that plays the video being watched.
fn tv(state: &State) -> Option<&str> {
    state.cast.shown_tv(state.watching.as_ref())
}

/// What the controls show, from the video being watched and mpv's status.
fn media_state(state: &State, status: Option<&Status>) -> np::State {
    let (Some(video), Some(status)) = (&state.watching, status) else {
        return np::State::default();
    };
    if status.idle {
        return np::State::default();
    }
    let title = Some(video.title.as_str())
        .filter(|title| !title.is_empty())
        .or(status.title.as_deref())
        .unwrap_or_default()
        .to_owned();
    np::State {
        playback: if status.paused {
            np::Playback::Paused
        } else {
            np::Playback::Playing
        },
        track: Some(np::Track {
            id: video.id.clone(),
            title,
            artists: video.channel.clone().into_iter().collect(),
            // COSMIC's lock screen pauses whatever plays without an album, taking it for a
            // video that nobody can see any more. On a TV it is still seen, so it must not get
            // that pause. A pause received here cannot tell who asked for it, and one somebody
            // wants has to reach the TV.
            album: tv(state)
                .map(|name| if name.trim().is_empty() { "TV" } else { name })
                .unwrap_or_default()
                .to_owned(),
            duration: (status.duration > 0.0).then(|| Duration::from_secs_f64(status.duration)),
            art_url: Some(video.thumbnail()),
            url: Some(video.url()),
            ..np::Track::default()
        }),
        position: Duration::from_secs_f64(status.position.max(0.0)),
        volume: Some(status.volume.clamp(0.0, 100.0) / 100.0),
        controls: np::Controls {
            next: state.next_video().is_some() || state.playing_more.is_some(),
            previous: state.previous_video().is_some(),
            seek: status.duration > 0.0,
            ..np::Controls::default()
        },
        ..np::State::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use youtfast_core::model::Video;

    fn watching() -> State {
        State {
            watching: Some(Video {
                title: "Video".into(),
                channel: Some("Channel".into()),
                ..Video::from_id("aaaaaaaaaaa".into())
            }),
            up_next: vec![
                Video::from_id("aaaaaaaaaaa".into()),
                Video::from_id("bbbbbbbbbbb".into()),
            ],
            ..State::default()
        }
    }

    fn playing() -> Status {
        Status {
            position: 42.0,
            duration: 300.0,
            volume: 40.0,
            ..Status::default()
        }
    }

    #[test]
    fn the_controls_show_the_video_being_watched() {
        let mut state = watching();
        let shown = media_state(&state, Some(&playing()));
        assert_eq!(shown.playback, np::Playback::Playing);
        let track = shown.track.unwrap();
        assert_eq!(track.id, "aaaaaaaaaaa");
        assert_eq!(track.title, "Video");
        assert_eq!(track.artists, ["Channel"]);
        assert_eq!(track.duration, Some(Duration::from_secs(300)));
        assert_eq!(
            track.url.as_deref(),
            Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
        );
        assert_eq!(shown.position, Duration::from_secs(42));
        assert_eq!(shown.volume, Some(0.4));
        assert!(shown.controls.next);
        assert!(shown.controls.seek);
        // Paused, and Up next ran out: the next control falls back to the
        // first related video the details brought.
        let mut status = playing();
        status.paused = true;
        state.up_next.pop();
        state.details = youtfast_core::model::Fetch::Ready(youtfast_core::model::Details {
            related: vec![Video::from_id("ccccccccccc".into())],
            ..youtfast_core::model::Details::default()
        });
        let shown = media_state(&state, Some(&status));
        assert_eq!(shown.playback, np::Playback::Paused);
        assert!(shown.controls.next);
        // And with no related videos either, Next greys out.
        state.details = youtfast_core::model::Fetch::Idle;
        let shown = media_state(&state, Some(&status));
        assert!(!shown.controls.next);
    }

    /// How the lock screen tells a video, which it pauses, from music.
    fn paused_at_lock(shown: &np::State) -> bool {
        shown.playback == np::Playback::Playing
            && shown
                .track
                .as_ref()
                .is_some_and(|track| track.album.trim().is_empty())
    }

    #[test]
    fn the_lock_screen_pauses_a_video_here_but_not_one_on_a_tv() {
        let mut state = watching();
        assert!(paused_at_lock(&media_state(&state, Some(&playing()))));
        let here = Inputs::of(&state, Some(&playing()));

        for (name, album) in [("Living room", "Living room"), (" ", "TV")] {
            state.cast = crate::cast::on_tv(state.watching.as_ref().unwrap(), name);
            let status = state.cast.status(state.watching.as_ref()).cloned();
            let shown = media_state(&state, status.as_ref());
            assert_eq!(shown.playback, np::Playback::Playing);
            assert_eq!(shown.track.as_ref().unwrap().album, album);
            assert!(!paused_at_lock(&shown));
        }
        assert!(
            !here.same(&state, Some(&playing())),
            "the desktop hears of the TV at once"
        );
        // Somebody's own pause still gets through while the TV plays.
        for (command, action) in [
            (np::Command::Pause, Action::SetPaused(true)),
            (np::Command::PlayPause, Action::TogglePause),
        ] {
            assert_eq!(effect(&command, &state), Some(Effect::action(action)));
        }

        // Another video open here than on the TV is one of this device again.
        state.watching = Some(Video::from_id("ccccccccccc".into()));
        assert!(paused_at_lock(&media_state(&state, Some(&playing()))));
    }

    #[test]
    fn nothing_playing_stops_the_controls() {
        let state = watching();
        let mut status = playing();
        status.idle = true;
        assert_eq!(media_state(&state, Some(&status)), np::State::default());
        assert_eq!(
            media_state(&State::default(), Some(&playing())),
            np::State::default()
        );
        assert_eq!(media_state(&state, None), np::State::default());
    }

    #[test]
    fn desktop_commands_become_actions() {
        let state = watching();
        let action = |command: &np::Command| effect(command, &state);
        assert_eq!(
            action(&np::Command::Play),
            Some(Effect::action(Action::SetPaused(false)))
        );
        assert_eq!(
            action(&np::Command::Pause),
            Some(Effect::action(Action::SetPaused(true)))
        );
        assert_eq!(
            action(&np::Command::Stop),
            Some(Effect::action(Action::SetPaused(true)))
        );
        assert_eq!(
            action(&np::Command::PlayPause),
            Some(Effect::action(Action::TogglePause))
        );
        assert_eq!(
            action(&np::Command::SeekBy(-10_000)),
            Some(Effect::action(Action::SeekBy(-10.0)))
        );
        assert_eq!(
            action(&np::Command::SetPosition {
                track_id: "aaaaaaaaaaa".into(),
                position: Duration::from_secs(60),
            }),
            Some(Effect::action(Action::SeekTo {
                seconds: 60.0,
                exact: true,
            }))
        );
        // A position for a track that has since changed is ignored.
        assert_eq!(
            action(&np::Command::SetPosition {
                track_id: "ccccccccccc".into(),
                position: Duration::from_secs(60),
            }),
            None
        );
        assert_eq!(
            action(&np::Command::SetVolume(0.5)),
            Some(Effect::action(Action::SetVolume(50.0)))
        );
        assert_eq!(
            action(&np::Command::Previous),
            Some(Effect::action(Action::PlayPrevious))
        );
        // A YouTube link opens; another URI does not.
        assert_eq!(
            action(&np::Command::OpenUri("https://youtu.be/ccccccccccc".into())),
            Some(Effect::action(Action::Search(
                "https://youtu.be/ccccccccccc".into()
            )))
        );
        assert_eq!(
            action(&np::Command::OpenUri("https://example.com".into())),
            None
        );
        assert_eq!(action(&np::Command::SetShuffle(true)), None);
        assert_eq!(action(&np::Command::Raise), Some(Effect::Raise));
        assert_eq!(action(&np::Command::Quit), Some(Effect::Quit));
    }

    #[test]
    fn next_and_previous_are_dispatched_to_the_shared_player_logic() {
        let mut state = watching();
        assert_eq!(
            effect(&np::Command::Next, &state),
            Some(Effect::action(Action::PlayNext))
        );
        state.up_next.pop();
        assert_eq!(
            effect(&np::Command::Next, &state),
            Some(Effect::action(Action::PlayNext))
        );
        state.watching = None;
        assert_eq!(
            effect(&np::Command::Next, &state),
            Some(Effect::action(Action::PlayNext))
        );
    }

    #[test]
    fn desktop_next_includes_the_queue_and_previous_matches_the_source() {
        let mut state = watching();
        state.up_next = vec![
            Video::from_id("before".into()),
            state.watching.clone().unwrap(),
        ];
        state.queue = vec![Video::from_id("queued".into())];
        let media = media_state(&state, Some(&playing()));
        assert!(media.controls.next);
        assert!(media.controls.previous);
        state.queue.clear();
        assert!(!media_state(&state, Some(&playing())).controls.next);
        state.up_next.remove(0);
        assert!(!media_state(&state, Some(&playing())).controls.previous);
        state.playing_more = Some(youtfast_youtube::innertube::More {
            ctoken: "next".into(),
            endpoint: youtfast_youtube::innertube::ContinuationEndpoint::Browse,
            visitor_data: None,
            authenticated: false,
            ours: true,
            owner: None,
        });
        assert!(media_state(&state, Some(&playing())).controls.next);
    }

    #[test]
    fn only_an_empty_state_skips_the_periodic_mpris_refresh() {
        let mut state = watching();
        state.up_next.pop();
        let mut paused = playing();
        paused.paused = true;
        let now = Instant::now();
        let past = now - Duration::from_secs(60);

        // Paused with nothing next, then a video is queued and the paused
        // video is sought: neither is in the inputs, so they reach the
        // controls on the next refresh, not before.
        let paused_inputs = Inputs::of(&state, Some(&paused));
        assert!(!media_state(&state, Some(&paused)).controls.next);
        state.up_next.push(Video::from_id("bbbbbbbbbbb".into()));
        paused.position = 30.0;
        assert!(paused_inputs.same(&state, Some(&paused)));
        assert!(!should_publish(
            &paused_inputs,
            now,
            now,
            &state,
            Some(&paused)
        ));
        assert!(should_publish(
            &paused_inputs,
            past,
            now,
            &state,
            Some(&paused)
        ));
        let shown = media_state(&state, Some(&paused));
        assert!(shown.controls.next);
        assert_eq!(shown.position, Duration::from_secs(30));

        let mut idle = playing();
        idle.idle = true;
        let idle_inputs = Inputs::of(&state, Some(&idle));
        assert!(!should_publish(
            &idle_inputs,
            past,
            now,
            &state,
            Some(&idle)
        ));

        let nothing_inputs = Inputs::of(&State::default(), None);
        assert!(!should_publish(
            &nothing_inputs,
            past,
            now,
            &State::default(),
            None
        ));

        let active = playing();
        let active_inputs = Inputs::of(&state, Some(&active));
        assert!(should_publish(
            &active_inputs,
            past,
            now,
            &state,
            Some(&active)
        ));
    }
}
