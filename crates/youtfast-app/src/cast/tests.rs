use super::*;
use youtfast_cast::Sponsor;

fn device() -> Device {
    Device {
        protocol: youtfast_cast::Protocol::GoogleCast,
        host: "192.168.1.20".parse().unwrap(),
        name: "Living room".into(),
    }
}

fn ready() -> State {
    State {
        devices: vec![device()],
        searched: true,
        ..Default::default()
    }
}

/// What the TV says while it plays.
fn plays(video: &str) -> Playback {
    Playback {
        video: Some(video.into()),
        playing: true,
        ..Playback::default()
    }
}

/// Connected, with the TV playing the video at `seconds`.
fn connected(video: &Video, seconds: f64) -> State {
    let mut state = ready();
    state.prepare(Action::Start(device()), Some(video), seconds, 1);
    state.finish(Reply::Started {
        attempt: 1,
        device: device(),
        video: Some(video.id.clone()),
        result: Ok(()),
    });
    assert_eq!(state.finish(Reply::Playback(plays(&video.id))), None);
    state
}

fn monitoring() -> State {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 0.0);
    state.receive_segments(
        &video.id,
        &[Segment {
            category: "sponsor".into(),
            start: 10.0,
            end: 30.0,
            action: SegmentAction::Skip,
        }],
    );
    state
}

#[test]
fn sponsor_checks_are_opt_in_bounded_and_do_not_consume_remote_replies() {
    let mut state = monitoring();
    let categories = SponsorCategories::default();
    let now = Instant::now();
    assert!(state.sponsor_request(false, categories, now).is_none());
    assert!(matches!(
        state.sponsor_request(true, categories, now),
        Some(Request::CheckSponsor { .. })
    ));
    assert!(!state.busy());
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(3))
            .is_none()
    );
    assert!(matches!(
        state.prepare(Action::Control(Control::Pause), None, 0.0, 1),
        Some(Request::Control { .. })
    ));
    state.finish(Reply::SponsorChecked(Ok(Sponsor::default())));
    state.finish(Reply::Controlled {
        control: Control::Pause,
        result: Ok(()),
    });
    assert!(!state.busy());
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(1))
            .is_none()
    );
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(3))
            .is_some()
    );
    state.finish(Reply::SponsorChecked(Ok(Sponsor {
        skipped: Some(30.0),
        next_in: None,
    })));
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(10))
            .is_none()
    );
}

#[test]
fn monitoring_ignores_other_videos_live_unconfirmed_and_disconnected_sessions() {
    let now = Instant::now();
    let categories = SponsorCategories::default();
    let mut state = monitoring();
    state.receive_segments("another_one", &[]);
    assert_eq!(state.sponsor_segments.len(), 1);
    state.session.as_mut().unwrap().confirmed = false;
    assert!(state.sponsor_request(true, categories, now).is_none());
    state.session.as_mut().unwrap().confirmed = true;
    state.session.as_mut().unwrap().video.as_mut().unwrap().live = true;
    assert!(state.sponsor_request(true, categories, now).is_none());
    state.session.as_mut().unwrap().video.as_mut().unwrap().live = false;
    state.prepare(Action::Disconnect, None, 0.0, 1);
    assert!(state.sponsor_request(true, categories, now).is_none());
    state.finish(Reply::Disconnected);
    assert!(state.sponsor_request(true, categories, now).is_none());
}

#[test]
fn cast_policy_change_cancels_pending_check_and_resets_schedule() {
    use youtfast_core::model::SponsorCategory;
    let mut state = monitoring();
    let mut categories = SponsorCategories::default();
    let now = Instant::now();
    let request = state.sponsor_request(true, categories, now);
    let Some(Request::CheckSponsor { enabled, .. }) = request else {
        panic!("missing initial SponsorBlock check");
    };
    categories.set(SponsorCategory::Sponsor, SponsorBehavior::Ignore);
    state.sponsor_policy_changed();
    assert!(!enabled.load(Ordering::Relaxed));
    assert!(state.sponsor_request(true, categories, now).is_none());
    state.finish(Reply::SponsorChecked(Ok(Sponsor {
        skipped: None,
        next_in: Some(60.0),
    })));
    assert!(state.sponsor_check_at.is_none());
    assert!(state.sponsor_request(true, categories, now).is_none());

    categories.set(SponsorCategory::Sponsor, SponsorBehavior::AutoSkip);
    state.sponsor_policy_changed();
    let Some(Request::CheckSponsor {
        enabled: new_enabled,
        ..
    }) = state.sponsor_request(true, categories, now)
    else {
        panic!("policy change should allow an immediate fresh check");
    };
    assert!(new_enabled.load(Ordering::Relaxed));
    assert!(!enabled.load(Ordering::Relaxed));
}

#[test]
fn cast_skips_only_auto_skip_skip_segments() {
    use youtfast_core::model::SponsorCategory;
    let mut state = monitoring();
    state.receive_segments(
        "abcdefghijk",
        &[
            Segment {
                category: "sponsor".into(),
                start: 5.0,
                end: 10.0,
                action: SegmentAction::Mute,
            },
            Segment {
                category: "intro".into(),
                start: 15.0,
                end: 25.0,
                action: SegmentAction::Skip,
            },
        ],
    );
    let now = Instant::now();
    let defaults = SponsorCategories::default();
    assert!(state.sponsor_request(true, defaults, now).is_none());

    let mut custom = defaults;
    custom.set(SponsorCategory::Intro, SponsorBehavior::AutoSkip);
    assert!(matches!(
        state.sponsor_request(true, custom, now),
        Some(Request::CheckSponsor { ref segments, .. }) if segments.len() == 1 && segments[0].category == "intro"
    ));
}

#[test]
fn a_tv_code_links_like_a_search_and_adds_the_linked_tv() {
    let mut state = State::default();
    assert!(matches!(
        state.prepare(Action::Link("123456789012".into()), None, 0.0, 0),
        Some(Request::Link(code)) if code == "123456789012"
    ));
    assert!(state.scanning());
    let linked = Device {
        host: std::net::Ipv4Addr::UNSPECIFIED.into(),
        name: "Living room".into(),
        protocol: youtfast_cast::Protocol::Linked {
            screen: "synthetic".into(),
        },
    };
    let tv = LinkedTv {
        screen: "synthetic".into(),
        name: "Living room".into(),
    };
    assert_eq!(
        state.finish(Reply::Devices(Ok(vec![linked.clone()]))),
        Some(Outcome::Linked(tv.clone()))
    );
    assert_eq!(state.devices, std::slice::from_ref(&linked));
    // The next run knows it without a code, until it is forgotten.
    let mut state = State::default();
    state.remember(&[tv]);
    assert_eq!(state.devices, std::slice::from_ref(&linked));
    assert!(
        state
            .prepare(Action::Forget(linked), None, 0.0, 0)
            .is_none()
    );
    assert!(state.devices.is_empty());
}

#[test]
fn sponsor_checks_wait_longer_when_the_next_segment_is_far() {
    let mut state = monitoring();
    let categories = SponsorCategories::default();
    let now = Instant::now();
    assert!(state.sponsor_request(true, categories, now).is_some());
    state.finish(Reply::SponsorChecked(Ok(Sponsor {
        skipped: None,
        next_in: Some(60.0),
    })));
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(9))
            .is_none()
    );
    assert!(
        state
            .sponsor_request(true, categories, now + Duration::from_secs(10))
            .is_some()
    );
    state.finish(Reply::SponsorChecked(Ok(Sponsor {
        skipped: None,
        next_in: Some(0.5),
    })));
    let at = now + Duration::from_secs(10);
    assert!(
        state
            .sponsor_request(true, categories, at + Duration::from_secs(1))
            .is_none()
    );
    assert!(
        state
            .sponsor_request(true, categories, at + Duration::from_secs(2))
            .is_some()
    );
}

#[test]
fn a_search_lists_tvs_as_they_answer_and_drops_the_ones_that_are_gone() {
    let mut state = ready();
    state.remember(&[LinkedTv {
        screen: "synthetic".into(),
        name: "Attic".into(),
    }]);
    assert!(matches!(
        state.prepare(Action::Open, None, 0.0, 1),
        Some(Request::Scan)
    ));
    assert!(state.open && state.scanning());
    assert!(state.prepare(Action::Scan, None, 0.0, 1).is_none());
    let mut other = device();
    other.host = "192.168.1.21".parse().unwrap();
    other.name = "Office".into();
    state.finish(Reply::Found(other.clone()));
    let names =
        |state: &State| -> Vec<String> { state.devices.iter().map(|tv| tv.name.clone()).collect() };
    assert_eq!(names(&state), ["Attic", "Living room", "Office"]);
    state.finish(Reply::Scanned(Ok(())));
    assert!(!state.scanning());
    assert_eq!(names(&state), ["Attic", "Office"]);
    assert!(matches!(
        state.prepare(Action::Scan, None, 0.0, 1),
        Some(Request::Scan)
    ));
    state.finish(Reply::Scanned(Err(Error::Unavailable)));
    assert_eq!(names(&state), ["Attic", "Office"]);
}

#[test]
fn a_tv_can_be_chosen_while_the_search_goes_on() {
    let mut state = State::default();
    state.prepare(Action::Open, None, 0.0, 1);
    state.finish(Reply::Found(device()));
    let video = Video::from_id("abcdefghijk".into());
    assert!(matches!(
        state.prepare(Action::Start(device()), Some(&video), 0.0, 1),
        Some(Request::Start { .. })
    ));
    // The search cut short neither ends the start nor empties the list.
    state.finish(Reply::Scanned(Ok(())));
    assert!(state.starting());
    assert_eq!(state.devices, [device()]);
}

#[test]
fn sending_requires_a_discovered_device_and_deduplicates_clicks() {
    let mut state = ready();
    let video = Video::from_id("abcdefghijk".into());
    let mut other = device();
    other.host = "192.168.1.21".parse().unwrap();
    assert!(
        state
            .prepare(Action::Start(other), Some(&video), 12.0, 2)
            .is_none()
    );
    assert!(matches!(
        state.prepare(Action::Start(device()), Some(&video), 84.9, 2),
        Some(Request::Start { seconds: 84, videos, .. }) if videos == ["abcdefghijk"]
    ));
    assert!(
        state
            .prepare(Action::Start(device()), Some(&video), 12.0, 2)
            .is_none()
    );
    assert!(state.session.is_none());
}

#[test]
fn a_tv_joined_without_a_video_takes_the_next_one_opened() {
    let mut state = ready();
    assert!(matches!(
        state.prepare(Action::Start(device()), None, 0.0, 2),
        Some(Request::Start { videos, .. }) if videos.is_empty()
    ));
    let joined = Reply::Started {
        attempt: 1,
        device: device(),
        video: None,
        result: Ok(()),
    };
    assert_eq!(state.finish(joined), None);
    assert!(state.session.as_ref().unwrap().status.idle);
    let video = Video::from_id("abcdefghijk".into());
    let Some(Request::Start {
        videos, seconds, ..
    }) = state.send(&video, 42.7, vec!["another_one".into()])
    else {
        panic!("not sent");
    };
    assert_eq!((videos.len(), seconds), (2, 42));
    let status = state.status(Some(&video)).unwrap();
    assert!(status.buffering && !status.idle);
}

#[test]
fn the_handoff_names_the_original_playback_generation_for_local_pause() {
    let mut state = ready();
    let video = Video::from_id("abcdefghijk".into());
    state.open = true;
    state.prepare(Action::Start(device()), Some(&video), 84.0, 41);
    // The caller compares both id and generation, even after reopening
    // this same id. The currently open video is never substituted here.
    let pause = state.finish(Reply::Started {
        attempt: 1,
        device: device(),
        video: Some(video.id.clone()),
        result: Ok(()),
    });
    assert_eq!(
        pause,
        Some(Outcome::HandOff {
            video: video.id.clone(),
            generation: 41
        })
    );
    assert!(!state.open, "the picker is done");
    assert!(!state.session.as_ref().unwrap().confirmed);
    state.finish(Reply::Playback(plays(&video.id)));
    assert!(state.session.as_ref().unwrap().confirmed);
}

#[test]
fn a_failed_start_leaves_local_playback_alone_and_can_be_retried() {
    let mut state = ready();
    let mut video = Video::from_id("abcdefghijk".into());
    video.live = true;
    // Live starts at its edge.
    assert!(matches!(
        state.prepare(Action::Start(device()), Some(&video), 5000.0, 1),
        Some(Request::Start { seconds: 0, .. })
    ));
    let failed = Reply::Started {
        attempt: 1,
        device: device(),
        video: Some(video.id.clone()),
        result: Err(Error::TimedOut),
    };
    assert_eq!(state.finish(failed), None);
    assert!(state.session.is_none() && !state.busy());
    assert_eq!(state.error, Some(Error::TimedOut));
    assert!(state.open, "what plays here again needs a reason on screen");
    assert!(
        state
            .prepare(Action::Start(device()), Some(&video), 0.0, 1)
            .is_some()
    );
}

#[test]
fn stop_ends_the_session_only_once_the_tv_did_it() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 30.0);
    for result in [Err(Error::Failed), Ok(())] {
        assert!(matches!(
            state.prepare(Action::Control(Control::Stop), None, 0.0, 2),
            Some(Request::Control {
                control: Control::Stop,
                ..
            })
        ));
        assert!(state.session.is_some());
        let outcome = state.finish(Reply::Controlled {
            control: Control::Stop,
            result,
        });
        assert_eq!(state.session.is_none(), result.is_ok());
        assert_eq!(outcome.is_some(), result.is_ok());
    }
}

#[test]
fn the_tv_moves_its_position_only_while_it_plays() {
    let mut video = Video::from_id("abcdefghijk".into());
    video.duration = Some(100.0);
    let mut state = connected(&video, 30.0);
    let session = state.session.as_mut().unwrap();
    let start = session.at;
    let after = |seconds| start + Duration::from_secs(seconds);
    session.tick(after(5));
    assert!((session.status.position - 35.0).abs() < 0.1);
    let said = |playing, waiting, ad| Playback {
        playing,
        waiting,
        ad,
        ..plays("abcdefghijk")
    };
    for (playback, paused, buffering) in [
        (said(false, false, false), true, false),
        (said(false, true, false), false, true),
        (said(true, false, true), false, true),
    ] {
        session.hear(&playback, after(5));
        assert_eq!(session.status.paused, paused);
        assert_eq!(session.status.buffering, buffering);
        session.tick(after(9));
        session.at = after(5);
        assert!((session.status.position - 35.0).abs() < 0.1);
    }
    session.hear(&plays("abcdefghijk"), after(5));
    session.tick(after(500));
    assert_eq!(session.status.position, 100.0);
}

#[test]
fn a_command_shows_at_once_and_older_news_does_not_undo_it() {
    let mut video = Video::from_id("abcdefghijk".into());
    video.duration = Some(600.0);
    let mut state = connected(&video, 30.0);
    for control in [Control::SeekTo(300), Control::Volume(80)] {
        assert!(
            state
                .prepare(Action::Control(control), None, 0.0, 1)
                .is_some()
        );
        assert!(!state.busy(), "the next command does not wait");
    }
    let session = state.session.as_mut().unwrap();
    let old = Playback {
        position: Some(31.0),
        volume: Some(20.0),
        ..plays("abcdefghijk")
    };
    let now = session.at;
    session.hear(&old, now);
    assert!(session.status.position >= 300.0);
    assert_eq!(session.status.volume, 80.0);
    session.hear(&old, now + SETTLE * 2);
    assert_eq!(session.status.position, 31.0);
    assert_eq!(session.status.volume, 20.0);
}

#[test]
fn the_app_follows_the_tv_to_another_video_but_not_back_to_the_last_one() {
    let first = Video::from_id("abcdefghijk".into());
    let second = Video::from_id("another_one".into());
    let mut state = connected(&first, 0.0);
    state.send(&second, 0.0, Vec::new());
    // The TV still shows the first one for a moment.
    assert_eq!(state.finish(Reply::Playback(plays(&first.id))), None);
    assert!(!state.session.as_ref().unwrap().confirmed);
    assert_eq!(state.finish(Reply::Playback(plays(&second.id))), None);
    assert!(state.session.as_ref().unwrap().confirmed);
    assert_eq!(
        state.finish(Reply::Playback(plays("third_video"))),
        Some(Outcome::Follow("third_video".into()))
    );
}

#[test]
fn a_tv_that_leaves_gives_its_position_back() {
    let mut video = Video::from_id("abcdefghijk".into());
    video.duration = Some(600.0);
    let mut state = connected(&video, 120.0);
    let Some(Outcome::Back {
        video: back,
        position,
        duration,
    }) = state.finish(Reply::Ended)
    else {
        panic!("nothing given back");
    };
    assert_eq!((back.id, duration), (video.id.clone(), 600.0));
    assert!((120.0..121.0).contains(&position));
    assert!(state.status(Some(&video)).is_none());
}

#[test]
fn after_a_sleep_the_tv_is_asked_and_never_told_to_pause() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 30.0);
    let (start, wall) = (Instant::now(), SystemTime::now());
    let secs = Duration::from_secs;
    assert!(state.after_sleep(start, wall).is_none(), "first look");
    // Awake, however long the window was hidden, both clocks go on alike.
    let hour = secs(3600);
    assert!(state.after_sleep(start + hour, wall + hour).is_none());
    // Asleep, only the one on the wall does.
    let (now, later) = (start + hour + secs(1), wall + hour * 2);
    assert!(matches!(
        state.after_sleep(now, later),
        Some(Request::Refresh)
    ));
    assert!(state.after_sleep(now + secs(1), later + secs(1)).is_none());
    // A clock put back is no sleep.
    assert!(state.after_sleep(now + secs(2), wall).is_none());
    let shown = state.status(Some(&video)).unwrap();
    assert!(!shown.paused, "the TV played on");
    assert_eq!(state.finish(Reply::Refreshed), None);

    // The answer sets the true state and position.
    let heard = Playback {
        playing: false,
        position: Some(1800.0),
        ..plays(&video.id)
    };
    assert_eq!(state.finish(Reply::Playback(heard)), None);
    let shown = state.status(Some(&video)).unwrap();
    assert!(shown.paused);
    assert_eq!(shown.position, 1800.0);

    // Without a TV there is nobody to ask.
    let mut alone = ready();
    alone.after_sleep(start, wall);
    assert!(alone.after_sleep(start, wall + hour).is_none());
}

#[test]
fn a_wanted_pause_goes_to_the_tv() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 0.0);
    assert!(matches!(
        state.prepare(Action::Control(Control::Pause), Some(&video), 0.0, 1),
        Some(Request::Control {
            control: Control::Pause,
            ..
        })
    ));
    assert!(state.status(Some(&video)).unwrap().paused);
}

#[test]
fn the_controls_show_the_tv_only_for_the_video_it_plays() {
    let video = Video::from_id("abcdefghijk".into());
    let state = connected(&video, 0.0);
    assert!(state.status(Some(&video)).is_some());
    assert!(
        state
            .status(Some(&Video::from_id("another_one".into())))
            .is_none()
    );
    assert!(state.status(None).is_none());
}

#[test]
fn the_tv_gets_the_queue_then_what_autoplay_would_play() {
    let videos: Vec<_> = (0..60)
        .map(|index| Video::from_id(format!("video{index:06}")))
        .collect();
    let mut state = super::super::State {
        watching: Some(videos[2].clone()),
        up_next: videos.clone(),
        queue: vec![videos[50].clone(), videos[4].clone()],
        ..Default::default()
    };
    state.settings.autoplay = true;
    let after = state.after_this();
    assert_eq!(
        after[..4],
        ["video000050", "video000004", "video000003", "video000005"]
    );
    assert_eq!(after.len(), AFTER);
    state.settings.autoplay = false;
    assert_eq!(state.after_this(), ["video000050", "video000004"]);
    state.playback_loop = true;
    assert!(state.after_this().is_empty());
}

#[test]
fn disconnect_is_local_never_sends_a_stop_and_cancels_a_start() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = ready();
    state.prepare(Action::Start(device()), Some(&video), 0.0, 1);
    for mut state in [state, connected(&video, 0.0)] {
        assert!(matches!(
            state.prepare(Action::Disconnect, None, 0.0, 2),
            Some(Request::Disconnect)
        ));
        assert!(!state.busy());
        assert!(state.session.is_none());
        // An answer that was already on its way.
        let late = Reply::Started {
            attempt: 1,
            device: device(),
            video: Some(video.id.clone()),
            result: Ok(()),
        };
        assert_eq!(state.finish(late), None);
        assert_eq!(state.finish(Reply::Disconnected), None);
        assert!(state.session.is_none());
    }
}

#[test]
fn confirmed_handoff_cancels_countdown_and_blocks_same_frame_or_late_eof() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = super::super::State {
        watching: Some(video.clone()),
        autoplay: Some((
            Video::from_id("another_one".into()),
            std::time::Instant::now(),
        )),
        playing_waiting: Some(super::super::PlaylistAdvance::Autoplay),
        ..Default::default()
    };
    state.settings.autoplay = true;
    assert!(state.accept_cast_handoff(&video.id, 7, 7));
    assert!(state.autoplay.is_none());
    assert!(state.playing_waiting.is_none());
    // Both the EOF handler and start_autoplay use this gate, including
    // delayed playlist replies. Stopping/disconnecting the TV does not
    // silently resume this computer's playback or autoplay.
    assert!(!state.cast.allows_local_autoplay(7));
    state.cast.prepare(Action::Disconnect, None, 0.0, 7);
    assert!(!state.cast.allows_local_autoplay(7));
    assert!(state.settings.autoplay);
    assert!(state.cast.allows_local_autoplay(8));
    state.cast.resume_local_playback();
    assert!(state.cast.allows_local_autoplay(7));
}

#[test]
fn stale_handoff_preserves_a_new_playback_and_its_countdown_even_for_the_same_id() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = super::super::State {
        watching: Some(video.clone()),
        autoplay: Some((
            Video::from_id("another_one".into()),
            std::time::Instant::now(),
        )),
        ..Default::default()
    };
    assert!(!state.accept_cast_handoff(&video.id, 7, 8));
    assert!(state.autoplay.is_some());
    assert!(state.cast.allows_local_autoplay(8));
    assert!(!state.accept_cast_handoff("differentid", 8, 8));
    assert!(state.autoplay.is_some());
}

/// The answer to the try before must not end or complete this one.
#[test]
fn a_retry_starts_clean_and_ignores_answers_to_the_try_before() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = ready();
    state.prepare(Action::Start(device()), Some(&video), 30.0, 1);
    state.finish(Reply::Step {
        attempt: 1,
        step: Step::Opening,
    });
    assert_eq!(state.step, Some(Step::Opening));
    let Some(Request::Start { attempt, fresh, .. }) =
        state.prepare(Action::Retry, Some(&video), 30.0, 1)
    else {
        panic!("not tried again");
    };
    assert_eq!((attempt, fresh, state.step), (2, true, None));
    let answer = |attempt, result| Reply::Started {
        attempt,
        device: device(),
        video: Some(video.id.clone()),
        result,
    };
    for late in [
        answer(1, Err(Error::NotReachable)),
        answer(1, Ok(())),
        Reply::Step {
            attempt: 1,
            step: Step::Joining,
        },
    ] {
        assert_eq!(state.finish(late), None);
        assert!(state.starting() && state.error.is_none() && state.step.is_none());
    }
    state.finish(answer(2, Err(Error::NotReachable)));
    assert!(state.can_retry());
    assert!(
        state
            .prepare(Action::Retry, Some(&video), 30.0, 1)
            .is_some()
    );
    assert!(state.finish(answer(3, Ok(()))).is_some());
    assert!(state.session.is_some() && !state.can_retry());
}

#[test]
fn a_retry_replaces_a_connection_whose_video_never_showed() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 30.0);
    assert!(matches!(
        state.prepare(Action::Retry, Some(&video), 30.0, 1),
        Some(Request::Start {
            fresh: true,
            seconds: 30,
            ..
        })
    ));
    assert!(state.session.is_none() && state.starting());
}

#[test]
fn a_tv_found_at_a_new_address_is_used_there() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 30.0);
    state.send(&video, 0.0, Vec::new());
    let mut moved = device();
    moved.host = "192.168.1.77".parse().unwrap();
    state.finish(Reply::Started {
        attempt: 2,
        device: moved.clone(),
        video: Some(video.id.clone()),
        result: Ok(()),
    });
    assert_eq!(state.session.unwrap().device, moved);
}

#[test]
fn a_video_that_does_not_reach_the_tv_comes_back_with_a_message() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 30.0);
    state.send(&video, 50.0, Vec::new());
    let back = state.finish(Reply::Started {
        attempt: 2,
        device: device(),
        video: Some(video.id.clone()),
        result: Err(Error::NotReachable),
    });
    assert!(matches!(back, Some(Outcome::Back { position, .. }) if position >= 50.0));
    assert!(state.can_retry() && state.open);
}

/// Connected without a video of this device, with the TV showing `playback`.
fn joined(playback: Playback) -> (State, Option<Outcome>) {
    let mut state = ready();
    state.prepare(Action::Start(device()), None, 0.0, 7);
    state.finish(Reply::Started {
        attempt: 1,
        device: device(),
        video: None,
        result: Ok(()),
    });
    let outcome = state.finish(Reply::Playback(playback));
    (state, outcome)
}

#[test]
fn closing_the_mini_player_stops_what_was_sent_from_here() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 0.0);
    state.list = vec![video.id.clone(), "second_one_".into()];
    let request = state.end(&video, 33.0);
    assert!(matches!(
        request,
        Some(Request::End { videos, .. }) if videos == [video.id.clone(), "second_one_".into()]
    ));
    assert!(state.session.is_none() && !state.busy());
    let ended = state.ended.as_ref().unwrap();
    assert!(ended.stopped);
    assert_eq!(ended.position, 33.0);
    assert_eq!(ended.notice().1, "Undo");
    assert!(state.end(&video, 33.0).is_none(), "nothing on a TV now");
}

#[test]
fn closing_the_mini_player_stops_a_video_still_on_its_way() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = ready();
    state.prepare(Action::Start(device()), Some(&video), 5.0, 1);
    assert!(matches!(
        state.end(&video, 5.0),
        Some(Request::End { videos, .. }) if videos == [video.id.clone()]
    ));
    assert!(!state.starting());
}

#[test]
fn closing_the_mini_player_leaves_a_video_from_elsewhere_playing() {
    let (mut state, outcome) = joined(plays("other_video"));
    assert_eq!(outcome, Some(Outcome::Follow("other_video".into())));
    let video = Video::from_id("other_video".into());
    let session = state.session.as_mut().unwrap();
    session.show(Some(video.clone()), 0.0, Instant::now());
    assert!(!session.ours);
    assert!(matches!(state.end(&video, 1.0), Some(Request::Disconnect)));
    assert_eq!(state.ended.as_ref().unwrap().notice().1, "Stop on TV");
}

#[test]
fn what_another_remote_chose_is_no_longer_from_here() {
    let video = Video::from_id("abcdefghijk".into());
    for (next, others, ours) in [
        ("second_one_", true, true),
        ("third_video", false, true),
        ("third_video", true, false),
    ] {
        let mut state = connected(&video, 0.0);
        state.list = vec![video.id.clone(), "second_one_".into()];
        let outcome = state.finish(Reply::Playback(Playback {
            others,
            ..plays(next)
        }));
        assert_eq!(outcome, Some(Outcome::Follow(next.into())));
        assert_eq!(state.session.unwrap().ours, ours, "{next} {others}");
    }
}

#[test]
fn a_tv_joined_without_a_video_says_what_it_shows_once() {
    let (mut state, outcome) = joined(Playback {
        nothing: true,
        ..Playback::default()
    });
    assert_eq!(outcome, None);
    assert!(state.tell().unwrap().contains("shows no video"));
    assert_eq!(state.tell(), None);

    let mut state = ready();
    state.prepare(Action::Start(device()), None, 0.0, 7);
    state.finish(Reply::Step {
        attempt: 1,
        step: Step::NotOpen,
    });
    state.finish(Reply::Started {
        attempt: 1,
        device: device(),
        video: None,
        result: Ok(()),
    });
    assert!(state.tell().unwrap().contains("not open"));
}

#[test]
fn a_tv_whose_video_ended_shows_it_as_stopped_and_not_between_two_videos() {
    let video = Video::from_id("abcdefghijk".into());
    let mut state = connected(&video, 10.0);
    let session = state.session.as_mut().unwrap();
    let now = Instant::now();
    let nothing = Playback {
        nothing: true,
        ..Playback::default()
    };
    session.hear(&nothing, now);
    session.hear(&nothing, now + Duration::from_secs(2));
    session.tick(now + Duration::from_secs(2));
    assert!(!session.stopped && session.ticks());
    session.hear(&plays(&video.id), now + Duration::from_secs(2));
    session.tick(now + Duration::from_secs(20));
    assert!(!session.stopped);
    session.hear(&nothing, now + Duration::from_secs(20));
    session.tick(now + Duration::from_secs(24));
    assert!(session.stopped && session.status.paused);
}
