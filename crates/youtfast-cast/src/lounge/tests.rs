use super::*;

#[tokio::test]
async fn lounge_429_honors_retry_after_and_subsequent_requests_do_not_connect() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use youtfast_youtube::backoff::Status as GateStatus;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let gate = RequestGate::default();
    let client = youtfast_youtube::innertube::http()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let started = std::time::Instant::now();
    let serve = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut data = [0; 1024];
        assert_ne!(socket.read(&mut data).await.unwrap(), 0);
        socket.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 180\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
    };
    let (first, ()) = tokio::join!(fetch(&gate, client.post(&url)), serve);
    assert_eq!(first, Err(Error::YouTubePaused));
    assert!(
        matches!(gate.status(), GateStatus::PausedUntil(until) if until >= started + Duration::from_secs(180))
    );
    assert_eq!(
        fetch(&gate, client.post(&url)).await,
        Err(Error::YouTubePaused)
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(20), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn tv_codes_are_checked_before_any_request() {
    for code in [
        "",
        "12345",
        "1234 5678 9012 3",
        "abcd efgh ijkl",
        "1234-5678-901x",
    ] {
        assert_eq!(
            link(code, &RequestGate::default()).await.err(),
            Some(Error::InvalidCode),
            "{code}"
        );
    }
}

#[test]
fn a_linked_screen_needs_an_id_and_keeps_a_clean_name() {
    let (id, name) =
            screen(br#"{"screen":{"screenId":"synthetic-screen","name":"Living\nroom TV","loungeToken":"synthetic"}}"#)
                .unwrap();
    assert_eq!(id, "synthetic-screen");
    assert_eq!(name, "Livingroom TV");
    let (_, name) = screen(br#"{"screen":{"screenId":"synthetic-screen"}}"#).unwrap();
    assert_eq!(name, "YouTube on TV");
    assert_eq!(screen(br#"{"screen":{}}"#), Err(Error::InvalidCode));
    assert_eq!(screen(b"not json"), Err(Error::InvalidResponse));
}

#[test]
fn browser_channel_reads_multiple_packets_and_rejects_non_protocol_data() {
    let values =
        packets(b"42\n[[0,[\"c\",\"synthetic-sid\"]]]\n15\n[[1,[\"S\",\"synthetic-gsid\"]]]\n")
            .unwrap();
    assert_eq!(values.len(), 2);
    assert_eq!(values[1][0][1][0], "S");
    assert!(packets(b"arbitrary error [private diagnostic]").is_err());
    assert!(packets(b"42\n[[broken").is_err());
}

#[test]
fn sponsor_target_requires_content_playback_and_suppresses_advertisements() {
    let categories = youtfast_core::model::SponsorCategories::default();
    let segment = youtfast_core::model::Segment {
        category: "sponsor".into(),
        start: 10.0,
        end: 30.0,
        action: youtfast_core::model::SegmentAction::Skip,
    };
    let mut status = Status {
        video: Some("abcdefghijk".into()),
        state: Some(1),
        seconds: Some(12.0),
        ..Default::default()
    };
    assert_eq!(
        status.sponsor_target("abcdefghijk", std::slice::from_ref(&segment), &categories),
        Some(30.0)
    );
    for state in [-1, 0, 2, 3, 1081, 1082] {
        status.state = Some(state);
        assert_eq!(
            status.sponsor_target("abcdefghijk", std::slice::from_ref(&segment), &categories),
            None
        );
    }
    status.state = Some(1);
    status.ad = true;
    assert_eq!(
        status.sponsor_target("abcdefghijk", std::slice::from_ref(&segment), &categories),
        None
    );
    status.ad = false;
    assert_eq!(
        status.sponsor_target("another_one", std::slice::from_ref(&segment), &categories),
        None
    );
    status.seconds = None;
    assert_eq!(
        status.sponsor_target("abcdefghijk", &[segment], &categories),
        None
    );
}

#[test]
fn playback_confirmation_requires_an_actual_tv_event_not_just_a_successful_post() {
    let client = youtfast_youtube::innertube::http().build().unwrap();
    let mut session = Session {
        base: BASE.to_owned(),
        gate: RequestGate::default(),
        client,
        screen: String::new(),
        token: String::new(),
        id: "synthetic".into(),
        sid: String::new(),
        gsid: String::new(),
        rid: 1,
        offset: 0,
        aid: 0,
        status: Status::default(),
        failures: 0,
        ask_first: false,
        sent: None,
        send_again: false,
        away: Duration::ZERO,
        lost: false,
    };
    session
        .read(b"[[0,[\"c\",\"synthetic\"]],[1,[\"S\",\"synthetic\"]],[2,[\"noop\"]]]")
        .unwrap();
    assert!(session.status.video.is_none());
    session.read(br#"[[3,["nowPlaying",{"videoId":"abcdefghijk","state":"1","currentTime":"12.5"}]],[4,["onVolumeChanged",{"volume":"65"}]]]"#).unwrap();
    assert_eq!(session.status.video.as_deref(), Some("abcdefghijk"));
    assert_eq!(session.status.state, Some(1));
    assert_eq!(session.status.seconds, Some(12.5));
    assert_eq!(session.status.volume, Some(65.0));
    session
        .read(br#"[[5,["adPlaying",{"adState":"1081","currentTime":"1"}]]]"#)
        .unwrap();
    assert!(session.status.ad);
    assert_eq!(session.status.seconds, Some(12.5));
    session
        .read(br#"[[6,["onAdStateChange",{"adState":"1082"}]]]"#)
        .unwrap();
    assert!(!session.status.ad);
    session
        .read(br#"[[7,["nowPlaying",{"videoId":"another_one"}]]]"#)
        .unwrap();
    assert!(session.status.seconds.is_none());
    assert!(session.status.state.is_none());
    assert_eq!(session.aid, 7);
    assert_eq!(number(&serde_json::json!("NaN")), None);
}

use crate::fake_http::{Request, Server, reply};

const TOKEN: &str = r#"{"screens":[{"loungeToken":"synthetic-token"}]}"#;
const CHANNEL: &str = r#"[[0,["c","synthetic-sid"]],[1,["S","synthetic-gsid"]]]"#;

/// A session with an open channel, talking to `server`.
fn session_at(server: &Server) -> Session {
    Session {
        base: server.url.clone(),
        gate: RequestGate::default(),
        client: youtfast_youtube::innertube::http()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap(),
        screen: "synthetic-screen".into(),
        token: "old-token".into(),
        id: "synthetic".into(),
        sid: "old-sid".into(),
        gsid: "old-gsid".into(),
        rid: 5,
        offset: 3,
        aid: 0,
        status: Status::default(),
        failures: 0,
        ask_first: false,
        sent: None,
        send_again: false,
        away: Duration::ZERO,
        lost: false,
    }
}

/// The command each request sent (`req0__sc`), or its path for the rest.
fn commands(requests: &[Request]) -> Vec<String> {
    requests
        .iter()
        .map(|request| request.field("req0__sc").unwrap_or(request.path.clone()))
        .collect()
}

#[tokio::test]
async fn binding_takes_a_lounge_token_then_opens_a_channel_with_it() {
    let server = Server::start(vec![reply(200, TOKEN), reply(200, CHANNEL)]).await;
    let mut session = session_at(&server);
    assert_eq!(session.bind().await, Ok(()));
    assert_eq!(session.token, "synthetic-token");
    assert_eq!(session.sid, "synthetic-sid");
    assert_eq!(session.gsid, "synthetic-gsid");
    assert_eq!((session.rid, session.offset), (1, 0));
    let requests = server.requests();
    assert_eq!(requests[0].path, "/pairing/get_lounge_token_batch");
    assert_eq!(
        requests[0].field("screen_ids").as_deref(),
        Some("synthetic-screen")
    );
    assert_eq!(requests[1].path, "/bc/bind");
    assert_eq!(requests[1].param("RID"), Some("1"));
    assert_eq!(requests[1].param("loungeIdToken"), Some("synthetic-token"));
    assert_eq!(requests[1].param("device"), Some("REMOTE_CONTROL"));
    assert!(requests.iter().all(|request| request.method == "POST"
        && request.header("Origin") == Some("https://www.youtube.com")));
}

#[tokio::test]
async fn binding_needs_a_token_and_both_session_ids() {
    let server = Server::start(vec![reply(200, r#"{"screens":[{}]}"#)]).await;
    assert_eq!(
        session_at(&server).bind().await,
        Err(Error::ConnectionExpired)
    );
    assert_eq!(server.requests().len(), 1);

    let server = Server::start(vec![
        reply(200, TOKEN),
        reply(200, r#"[[0,["c","synthetic-sid"]]]"#),
    ])
    .await;
    assert_eq!(
        session_at(&server).bind().await,
        Err(Error::InvalidResponse)
    );
}

#[tokio::test]
async fn an_expired_channel_is_bound_again_and_the_command_sent_once_more() {
    let server = Server::start(vec![
        reply(404, ""),
        reply(200, TOKEN),
        reply(200, CHANNEL),
        reply(200, ""),
    ])
    .await;
    let mut session = session_at(&server);
    assert_eq!(session.control(Control::Pause).await, Ok(()));
    let requests = server.requests();
    assert_eq!(
        commands(&requests),
        [
            "pause",
            "/pairing/get_lounge_token_batch",
            "/bc/bind",
            "pause"
        ]
    );
    assert_eq!(requests[0].param("SID"), Some("old-sid"));
    assert_eq!(requests[0].field("ofs").as_deref(), Some("4"));
    assert_eq!(requests[3].param("SID"), Some("synthetic-sid"));
    assert_eq!(requests[3].param("gsessionid"), Some("synthetic-gsid"));
    assert_eq!(requests[3].param("RID"), Some("2"));
    assert_eq!(requests[3].field("ofs").as_deref(), Some("1"));
}

#[tokio::test]
async fn a_server_error_is_a_failed_command_and_is_not_retried() {
    let server = Server::start(vec![reply(500, "")]).await;
    assert_eq!(
        session_at(&server).control(Control::Play).await,
        Err(Error::Failed)
    );
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn volume_steps_by_ten_from_what_the_tv_reports_within_its_range() {
    for (control, reported, expected) in [
        (Control::VolumeUp, "95", "100"),
        (Control::VolumeDown, "5", "0"),
        (Control::VolumeUp, "40", "50"),
    ] {
        let report = format!(r#"[[1,["onVolumeChanged",{{"volume":"{reported}"}}]]]"#);
        let server = Server::start(vec![reply(200, report), reply(200, "")]).await;
        let mut session = session_at(&server);
        assert_eq!(session.control(control).await, Ok(()));
        let requests = server.requests();
        assert_eq!(commands(&requests), ["getVolume", "setVolume"]);
        assert_eq!(requests[1].field("req0_volume").as_deref(), Some(expected));
        assert_eq!(requests[1].field("req0_muted").as_deref(), Some("false"));
        assert_eq!(
            session.status.volume,
            Some(expected.parse::<f64>().unwrap())
        );
    }
}

#[tokio::test]
async fn a_silent_tv_falls_back_to_the_last_volume_it_reported_or_none() {
    // getVolume, then three polls without events.
    let silent = || (0..4).map(|_| reply(200, "")).collect::<Vec<_>>();
    let server = Server::start(silent()).await;
    let mut session = session_at(&server);
    assert_eq!(
        session.control(Control::VolumeUp).await,
        Err(Error::VolumeUnavailable)
    );
    assert_eq!(server.requests().len(), 4);
    assert!(
        commands(&server.requests())
            .iter()
            .all(|command| command != "setVolume")
    );

    let server = Server::start(silent()).await;
    server.push(reply(200, ""));
    let mut session = session_at(&server);
    session.status.volume = Some(40.0);
    assert_eq!(session.control(Control::VolumeDown).await, Ok(()));
    let requests = server.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[4].field("req0_volume").as_deref(), Some("30"));
}

#[tokio::test]
async fn seeking_moves_ten_seconds_from_the_tv_position_but_not_before_the_start() {
    for (control, expected) in [(Control::Rewind, "0"), (Control::Forward, "14")] {
        let server = Server::start(vec![
            reply(
                200,
                r#"[[1,["nowPlaying",{"videoId":"abcdefghijk","state":"1","currentTime":"4"}]]]"#,
            ),
            reply(200, ""),
        ])
        .await;
        let mut session = session_at(&server);
        assert_eq!(session.control(control).await, Ok(()));
        let requests = server.requests();
        assert_eq!(commands(&requests), ["getNowPlaying", "seekTo"]);
        assert_eq!(requests[1].field("req0_newTime").as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn a_poll_asks_for_the_events_after_the_last_one_seen() {
    let server = Server::start(vec![reply(200, r#"[[8,["noop"]]]"#)]).await;
    let mut session = session_at(&server);
    session.aid = 7;
    assert_eq!(session.poll().await, Ok(()));
    let request = &server.requests()[0];
    assert_eq!(request.param("AID"), Some("7"));
    assert_eq!(request.param("RID"), Some("rpc"));
    assert_eq!(
        request.query.iter().filter(|(key, _)| key == "RID").count(),
        1
    );
    assert_eq!(request.param("TYPE"), Some("xmlhttp"));
    assert_eq!(session.aid, 8);
}

#[tokio::test]
async fn play_sends_the_video_with_the_ones_after_it() {
    let server = Server::start(vec![reply(200, "")]).await;
    let mut session = session_at(&server);
    session.status.volume = Some(40.0);
    let videos = ["abcdefghijk".to_owned(), "another_one".to_owned()];
    assert_eq!(session.play(&videos, 30).await, Ok(()));
    let requests = server.requests();
    assert_eq!(commands(&requests), ["setPlaylist"]);
    let field = |name| requests[0].field(name);
    assert_eq!(field("req0_videoId").as_deref(), Some("abcdefghijk"));
    assert_eq!(
        field("req0_videoIds").as_deref(),
        Some("abcdefghijk,another_one")
    );
    assert_eq!(field("req0_currentTime").as_deref(), Some("30"));
    // What the TV said about the last video is not about this one.
    assert_eq!(session.status.video, None);
    assert_eq!(session.status.volume, Some(40.0));
}

#[tokio::test]
async fn listening_reports_each_change_once_and_a_position_only_when_told() {
    let server = Server::start(vec![
        reply(200, r#"[[1,["noop"]]]"#),
        reply(
            200,
            r#"[[2,["nowPlaying",{"videoId":"abcdefghijk","state":"1","currentTime":"12.5","duration":"90"}]]]"#,
        ),
        reply(200, r#"[[3,["onVolumeChanged",{"volume":"65"}]]]"#),
        reply(200, r#"[[4,["loungeScreenDisconnected",{}]]]"#),
    ])
    .await;
    let mut session = session_at(&server);
    let playing = Playback {
        video: Some("abcdefghijk".into()),
        playing: true,
        position: Some(12.5),
        duration: Some(90.0),
        ..Playback::default()
    };
    assert_eq!(session.listen().await, Some(playing.clone()));
    assert_eq!(
        session.listen().await,
        Some(Playback {
            position: None,
            volume: Some(65.0),
            ..playing
        })
    );
    assert_eq!(session.listen().await, None);
    assert_eq!(server.requests().len(), 4);
}

#[tokio::test]
async fn an_expired_channel_is_bound_again_while_listening_and_asked_for_news() {
    let server = Server::start(vec![
        reply(400, ""),
        reply(200, TOKEN),
        reply(200, CHANNEL),
        reply(200, ""),
        reply(200, r#"[[1,["onVolumeChanged",{"volume":"20"}]]]"#),
    ])
    .await;
    let mut session = session_at(&server);
    assert_eq!(session.listen().await.unwrap().volume, Some(20.0));
    assert_eq!(
        commands(&server.requests())[1..],
        [
            "/pairing/get_lounge_token_batch",
            "/bc/bind",
            "getNowPlaying",
            "getVolume"
        ]
    );
}

/// The network is not back at once after a sleep, and the channel expired.
#[tokio::test]
async fn after_a_sleep_the_tv_is_only_asked_what_it_plays() {
    let server = Server::start(vec![
        reply(500, ""),
        reply(404, ""),
        reply(200, TOKEN),
        reply(200, CHANNEL),
        reply(200, ""),
        reply(200, ""),
        reply(
            200,
            r#"[[2,["nowPlaying",{"videoId":"abcdefghijk","state":"1","currentTime":"1800"}]]]"#,
        ),
    ])
    .await;
    let mut session = session_at(&server);
    session.failures = FAILURES - 1;
    session.refresh();
    let heard = session.listen().await.unwrap();
    assert!(heard.playing);
    assert_eq!(heard.position, Some(1800.0));
    assert_eq!(
        commands(&server.requests()),
        [
            "getNowPlaying",
            "getNowPlaying",
            "/pairing/get_lounge_token_batch",
            "/bc/bind",
            "getNowPlaying",
            "getVolume",
            "/bc/bind",
        ],
        "neither a pause nor a goodbye"
    );
    assert!(
        server
            .requests()
            .iter()
            .all(|request| request.field("TYPE").is_none())
    );

    // A pause somebody wants still gets there.
    server.push(reply(200, ""));
    assert_eq!(session.control(Control::Pause).await, Ok(()));
    assert_eq!(commands(&server.requests()).last().unwrap(), "pause");
}

/// While this device sleeps or the worker ends, nothing is sent.
#[tokio::test]
async fn dropping_the_session_tells_the_tv_nothing() {
    let server = Server::start(vec![reply(200, r#"[[1,["noop"]]]"#)]).await;
    let mut session = session_at(&server);
    let listened = tokio::time::timeout(Duration::from_millis(300), session.listen()).await;
    assert!(listened.is_err());
    drop(session);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        server
            .requests()
            .iter()
            .all(|request| request.param("RID") == Some("rpc")),
        "only polls"
    );
}

#[tokio::test]
async fn seeking_and_volume_go_straight_to_the_value() {
    let server = Server::start(vec![reply(200, ""), reply(200, "")]).await;
    let mut session = session_at(&server);
    assert_eq!(session.control(Control::SeekTo(75)).await, Ok(()));
    assert_eq!(session.control(Control::Volume(35)).await, Ok(()));
    let requests = server.requests();
    assert_eq!(commands(&requests), ["seekTo", "setVolume"]);
    assert_eq!(requests[0].field("req0_newTime").as_deref(), Some("75"));
    assert_eq!(requests[1].field("req0_volume").as_deref(), Some("35"));
}

#[tokio::test]
async fn leaving_ends_only_this_device_in_the_session() {
    let server = Server::start(vec![reply(200, "")]).await;
    assert_eq!(session_at(&server).leave().await, Ok(()));
    let requests = server.requests();
    assert_eq!(requests[0].field("TYPE").as_deref(), Some("terminate"));
    assert_eq!(requests[0].field("req0__sc"), None);
}

#[tokio::test]
async fn a_sponsor_is_skipped_from_fresh_telemetry_only_while_skipping_is_enabled() {
    let categories = youtfast_core::model::SponsorCategories::default();
    let segments = [youtfast_core::model::Segment {
        category: "sponsor".into(),
        start: 10.0,
        end: 30.0,
        action: youtfast_core::model::SegmentAction::Skip,
    }];
    let playing =
        r#"[[1,["nowPlaying",{"videoId":"abcdefghijk","state":"1","currentTime":"12"}]]]"#;
    for enabled in [true, false] {
        let server = Server::start(vec![reply(200, playing), reply(200, "")]).await;
        let mut session = session_at(&server);
        // A stale position must not decide the skip.
        session.status.seconds = Some(50.0);
        let sponsor = session
            .skip_sponsor(
                "abcdefghijk",
                &segments,
                &categories,
                &std::sync::atomic::AtomicBool::new(enabled),
            )
            .await;
        let requests = server.requests();
        if enabled {
            assert_eq!(sponsor.unwrap().skipped, Some(30.0));
            assert_eq!(commands(&requests), ["getNowPlaying", "seekTo"]);
            assert_eq!(requests[1].field("req0_newTime").as_deref(), Some("30"));
            assert_eq!(session.status.seconds, None);
        } else {
            assert_eq!(sponsor, Ok(Sponsor::default()));
            assert_eq!(commands(&requests), ["getNowPlaying"]);
        }
    }
}
