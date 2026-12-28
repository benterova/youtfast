use super::*;

fn video(id: &str) -> Video {
    Video::from_id(id.to_owned())
}

fn subtitle(id: i64, lang: &str, title: &str) -> mpv::Subtitle {
    mpv::Subtitle {
        id,
        lang: lang.to_owned(),
        title: title.to_owned(),
        selected: false,
    }
}

#[test]
fn previous_stays_inside_the_source_list() {
    let mut state = State {
        watching: Some(video("b")),
        up_next: vec![video("a"), video("b"), video("c")],
        ..State::default()
    };
    assert_eq!(state.previous_video(), Some(&state.up_next[0]));
    for watching in [Some(video("a")), Some(video("elsewhere")), None] {
        state.watching = watching;
        assert_eq!(state.previous_video(), None);
    }
}

#[test]
fn behind_a_locked_screen_only_chosen_videos_follow() {
    let mut state = State {
        watching: Some(video("a")),
        up_next: vec![video("a"), video("b")],
        ..State::default()
    };
    state.settings.autoplay = true;
    state.tablet.locked = true;
    assert!(state.autoplay_allowed(), "the list goes on");
    state.watching = Some(video("b"));
    assert!(!state.autoplay_allowed(), "a suggestion does not start");
    state.queue.push(video("c"));
    assert!(state.autoplay_allowed(), "the queue goes on");
    state.queue.clear();
    state.tablet.locked = false;
    assert!(state.autoplay_allowed(), "unlocked, suggestions follow");
}

#[test]
fn short_navigation_keeps_shorts_unless_the_user_explicitly_queued_a_video() {
    let mut a = video("short-a");
    a.short = true;
    let mut b = video("short-b");
    b.short = true;
    let long = video("long");
    let mut state = State {
        watching: Some(a.clone()),
        up_next: vec![a.clone(), long.clone(), b.clone()],
        ..State::default()
    };
    state.settings.autoplay = true;
    assert_eq!(state.next_video(), Some(&b));
    assert!(!state.autoplay_allowed());
    state.watching = Some(b.clone());
    assert_eq!(state.previous_video(), Some(&a));
    assert_eq!(state.next_video(), None);

    state.playing_playlist = Some("local-1".into());
    assert_eq!(state.previous_video(), Some(&long));
    state.watching = Some(a.clone());
    assert!(!state.loops_short(&a));
    assert!(state.autoplay_allowed());
    assert_eq!(state.next_video(), Some(&long));

    state.playing_playlist = None;
    state.queue.push(long.clone());
    assert_eq!(state.next_video(), Some(&long));
}

#[test]
fn queue_reordering_keeps_items_and_ignores_stale_indices() {
    let mut queue = vec![video("a"), video("b"), video("c")];
    reorder_queue(&mut queue, 0, 2);
    assert_eq!(
        queue
            .iter()
            .map(|video| video.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "c", "a"]
    );
    reorder_queue(&mut queue, 2, 0);
    let original = vec![video("a"), video("b"), video("c")];
    assert_eq!(queue, original);
    reorder_queue(&mut queue, 8, 0);
    reorder_queue(&mut queue, 0, 8);
    assert_eq!(queue, original);
}

#[test]
fn countdown_follows_queue_changes_and_cancels_when_autoplay_is_off() {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut state = State {
        watching: Some(video("current")),
        queue: vec![video("a"), video("b")],
        autoplay: Some((video("a"), deadline)),
        ..Default::default()
    };
    state.settings.autoplay = false;
    reorder_queue(&mut state.queue, 1, 0);
    state.refresh_autoplay();
    assert_eq!(
        state.autoplay.as_ref().map(|(v, at)| (v.id.as_str(), *at)),
        Some(("b", deadline))
    );

    state.queue.retain(|v| v.id != "b");
    state.refresh_autoplay();
    assert_eq!(
        state.autoplay.as_ref().map(|(v, _)| v.id.as_str()),
        Some("a")
    );

    state.queue.clear();
    state.refresh_autoplay();
    assert!(state.autoplay.is_none());
}

#[test]
fn countdown_uses_source_when_queue_cleared_and_autoplay_is_on() {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut state = State {
        watching: Some(video("current")),
        queue: vec![video("queued")],
        up_next: vec![video("current"), video("next")],
        autoplay: Some((video("queued"), deadline)),
        ..Default::default()
    };
    state.settings.autoplay = true;
    state.queue.clear();
    state.refresh_autoplay();
    assert_eq!(
        state.autoplay.as_ref().map(|(v, at)| (v.id.as_str(), *at)),
        Some(("next", deadline))
    );
}

#[test]
fn the_queue_goes_first_then_up_next_then_related() {
    let (a, b, c, r) = (video("a"), video("b"), video("c"), video("r"));
    let up_next = [a.clone(), b.clone(), c.clone()];
    let related = [b.clone(), r.clone()];
    let pick = |watching: &Video, queue: &[Video], up_next: &[Video], related: &[Video]| {
        State {
            watching: Some(watching.clone()),
            queue: queue.to_vec(),
            up_next: up_next.to_vec(),
            details: Fetch::Ready(youtfast_core::model::Details {
                related: related.to_vec(),
                ..Default::default()
            }),
            ..State::default()
        }
        .next_video()
        .map(|video| video.id.clone())
    };
    assert_eq!(
        pick(&b, std::slice::from_ref(&r), &up_next, &related),
        Some("r".into())
    );
    assert_eq!(pick(&b, &[], &up_next, &related), Some("c".into()));
    // The last of Up next goes on to the related videos.
    assert_eq!(pick(&c, &[], &up_next, &related), Some("b".into()));
    assert_eq!(pick(&b, &[], &[], &related), Some("r".into()));
    // Not in Up next (opened from a related video): Up next's first.
    assert_eq!(pick(&r, &[], &up_next, &[]), Some("a".into()));
    assert_eq!(pick(&a, &[], &[], &[]), None);
}

#[test]
fn captions_prefer_the_uploaders_then_the_automatic_then_a_translation() {
    let tracks = [
        subtitle(1, "en", "English"),
        subtitle(2, "pt-en", "Portuguese from English"),
        subtitle(3, "pt-orig", "Portuguese (Original)"),
        subtitle(4, "pt-BR", "Portuguese (Brazil)"),
    ];
    assert_eq!(pick_subtitle(&tracks, "pt"), Some(4));
    assert_eq!(pick_subtitle(&tracks[..3], "pt-BR"), Some(3));
    assert_eq!(pick_subtitle(&tracks[..2], "pt"), Some(2));
    assert_eq!(pick_subtitle(&tracks, "ja"), None);
}

#[test]
fn captions_are_asked_in_the_kept_then_desktop_language() {
    assert_eq!(
        languages(Some("pt-BR"), Some("de_DE.UTF-8")),
        ["pt", "de", "en"]
    );
    assert_eq!(languages(None, Some("C")), ["en"]);
    assert_eq!(languages(Some("en"), Some("en_US.UTF-8")), ["en"]);
}

#[test]
fn speeds_step_through_youtubes() {
    assert_eq!(step_speed(1.0, true), 1.25);
    assert_eq!(step_speed(2.0, true), 2.0);
    assert_eq!(step_speed(0.25, false), 0.25);
    // An odd speed steps from normal.
    assert_eq!(step_speed(1.1, false), 0.75);
    assert_eq!(speed_label(1.0), "1×");
    assert_eq!(speed_label(1.25), "1.25×");
    assert_eq!(speed_label(0.5), "0.5×");
}

#[test]
fn target_speed_follows_channel_then_global_then_normal_and_keeps_live_at_normal() {
    let mut state = State::default();
    let mut ch_a = video("vid_a000001");
    ch_a.channel_id = Some("UC_a".into());
    let mut ch_b = video("vid_b000001");
    ch_b.channel_id = Some("UC_b".into());
    let no_ch = video("vid_c000001");

    // Default is 1.0.
    assert_eq!(state.target_speed_for(&ch_a), 1.0);
    assert_eq!(state.target_speed_for(&no_ch), 1.0);

    // Global speed applies when channel has no override.
    state.settings.playback_speed = 1.5;
    assert_eq!(state.target_speed_for(&ch_a), 1.5);
    assert_eq!(state.target_speed_for(&no_ch), 1.5);

    // Per-channel speed overrides global speed (even back down to 1.0).
    state.settings.set_channel_speed("UC_a".into(), 1.0);
    assert_eq!(state.target_speed_for(&ch_a), 1.0);
    assert_eq!(state.target_speed_for(&ch_b), 1.5);

    // Live streams always start at 1.0 even with global and channel speeds.
    let mut live_a = ch_a.clone();
    live_a.live = true;
    assert_eq!(state.target_speed_for(&live_a), 1.0);
}

#[test]
fn recording_speed_updates_channel_or_global_and_ignores_live_edge() {
    let mut state = State::default();
    let mut ch_a = video("vid_a000001");
    ch_a.channel_id = Some("UC_a".into());
    let mut ch_b = video("vid_b000001");
    ch_b.channel_id = Some("UC_b".into());

    // Without per-channel remember, setting speed persists globally.
    state.watching = Some(ch_a.clone());
    assert!(!state.remembering_channel_speed());
    assert_eq!(state.record_speed(1.5, false), (1.5, true));
    assert_eq!(state.settings.playback_speed, 1.5);
    assert_eq!(state.settings.channel_speed("UC_a"), None);

    // Enabling remember stores the current speed for the channel.
    assert!(state.set_remember_channel_speed(true, 1.5));
    assert!(state.remembering_channel_speed());
    assert_eq!(state.settings.channel_speed("UC_a"), Some(1.5));

    // Changing speed while remembered updates the channel only, leaving global intact.
    assert_eq!(state.record_speed(1.75, false), (1.75, true));
    assert_eq!(state.settings.channel_speed("UC_a"), Some(1.75));
    assert_eq!(state.settings.playback_speed, 1.5);

    // Switching to another channel keeps global speed; changing it updates global only.
    state.watching = Some(ch_b.clone());
    assert!(!state.remembering_channel_speed());
    assert_eq!(state.target_speed_for(&ch_b), 1.5);
    assert_eq!(state.record_speed(1.25, false), (1.25, true));
    assert_eq!(state.settings.playback_speed, 1.25);
    assert_eq!(state.settings.channel_speed("UC_a"), Some(1.75));

    // Turning off per-channel remember removes the entry.
    state.watching = Some(ch_a.clone());
    assert!(state.set_remember_channel_speed(false, 1.75));
    assert!(!state.remembering_channel_speed());
    assert_eq!(state.settings.channel_speed("UC_a"), None);
    assert_eq!(state.target_speed_for(&ch_a), 1.25);

    // Live stream at the live edge stays at 1.0 and never overwrites stored speed.
    let mut live = ch_a.clone();
    live.live = true;
    state.watching = Some(live);
    assert_eq!(state.record_speed(1.75, true), (1.0, false));
    assert_eq!(state.settings.playback_speed, 1.25);
    assert!(!state.set_remember_channel_speed(true, 1.0));

    // Behind the live edge allows temporary speed-up without overwriting stored speed.
    assert_eq!(state.record_speed(1.5, false), (1.5, false));
    assert_eq!(state.settings.playback_speed, 1.25);

    let edge_status = mpv::Status {
        duration: 1000.0,
        position: 980.0,
        ..mpv::Status::default()
    };
    assert!(at_live_edge(true, &edge_status));
    assert!(!at_live_edge(false, &edge_status));
    let behind_status = mpv::Status {
        duration: 1000.0,
        position: 900.0,
        ..mpv::Status::default()
    };
    assert!(!at_live_edge(true, &behind_status));
}

#[test]
fn pip_window_size_matches_landscape_portrait_and_invalid_aspects() {
    assert_eq!(pip_window_size(16.0 / 9.0), [384.0, 216.0]);
    assert_eq!(pip_window_size(0.0), [384.0, 216.0]);
    assert_eq!(pip_window_size(f64::NAN), [384.0, 216.0]);
    let portrait = pip_window_size(9.0 / 16.0);
    assert_eq!(portrait[1], 384.0);
    assert!((portrait[0] - 240.0).abs() < 1e-3);
}

#[test]
fn pip_bridge_syncs_state_and_drains_actions() {
    let bridge = PipBridge::default();
    let mut state = State {
        watching: Some(video("aaaaaaaaaaa")),
        player_error: Some("Playback failed".into()),
        ..State::default()
    };
    let status = mpv::Status {
        paused: true,
        position: 12.0,
        duration: 60.0,
        ..mpv::Status::default()
    };
    assert!(bridge.sync(&state, Some(&status), false));
    assert!(!bridge.sync(&state, Some(&status), false));
    let snap = bridge.snapshot();
    assert!(!snap.audio_only);
    assert!(snap.thumbnail.is_none());
    state.settings.interface_style = theme::InterfaceStyle::Classic;
    assert!(!bridge.sync(&state, Some(&status), false));
    assert_eq!(bridge.snapshot().interface_style, snap.interface_style);
    state.applied_interface_style = theme::InterfaceStyle::Classic;
    assert!(bridge.sync(&state, Some(&status), false));
    assert_eq!(
        bridge.snapshot().interface_style,
        theme::InterfaceStyle::Classic
    );
    assert!(!bridge.sync(
        &state,
        Some(&mpv::Status {
            title: Some("Unpainted title".into()),
            ..status.clone()
        }),
        false,
    ));
    state.audio_only = true;
    assert!(bridge.sync(&state, Some(&status), false));
    let cover = bridge.snapshot().thumbnail.unwrap();
    assert_eq!(cover.as_ref(), video("aaaaaaaaaaa").thumbnail());
    assert!(!bridge.sync(&state, Some(&status), false));
    let steady = bridge.snapshot();
    assert!(Arc::ptr_eq(&cover, steady.thumbnail.as_ref().unwrap()));
    assert!(Arc::ptr_eq(
        snap.player_error.as_ref().unwrap(),
        steady.player_error.as_ref().unwrap(),
    ));
    state.watching = Some(video("bbbbbbbbbbb"));
    assert!(bridge.sync(&state, Some(&status), false));
    assert_eq!(
        bridge.snapshot().thumbnail.unwrap().as_ref(),
        video("bbbbbbbbbbb").thumbnail(),
    );
    assert_eq!(snap.status.as_ref().map(|s| s.position), Some(12.0));

    bridge.push_action(Action::TogglePause);
    bridge.push_action(Action::ReturnFromPip);
    assert_eq!(
        bridge.take_actions(),
        vec![Action::TogglePause, Action::ReturnFromPip]
    );
    assert!(bridge.take_actions().is_empty());
}

#[test]
fn pip_close_keeps_playback_paused_and_cancels_pending_autoplay() {
    let ctx = egui::Context::default();
    let mut player = Mpv::new(&ctx, 1080, 0.0, Vec::new()).unwrap();
    let bridge = PipBridge::default();
    let wait_for_pause = |player: &mut Mpv, paused| {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let _ = player.poll();
            if player.status().paused == paused {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "mpv pause state did not become {paused}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    for paused in [false, true] {
        player.set_paused(paused).unwrap();
        wait_for_pause(&mut player, paused);
        let mut state = State {
            autoplay: Some((video("aaaaaaaaaaa"), Instant::now())),
            ..State::default()
        };
        bridge.push_action(Action::TogglePause);
        bridge.push_action(Action::ClosePip);
        bridge.push_action(Action::TogglePause);
        for action in bridge.take_actions() {
            match action {
                Action::ClosePip => pause_closed_pip(&mut state, Some(&player)),
                Action::TogglePause => {
                    let toggled = !player.status().paused;
                    player.set_paused(toggled).unwrap();
                    wait_for_pause(&mut player, toggled);
                }
                _ => unreachable!("unexpected PiP action"),
            }
            if action == Action::ClosePip {
                wait_for_pause(&mut player, true);
            }
        }
        assert!(player.status().paused);
        assert!(state.autoplay.is_none());
    }
}

mod sponsorblock;
