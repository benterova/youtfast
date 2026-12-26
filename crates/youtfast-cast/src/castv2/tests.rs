use super::*;

/// The TV's end of a channel, driven by a script.
struct Tv(Channel<tokio::io::DuplexStream>);

impl Tv {
    async fn heard(&mut self) -> (String, Value) {
        self.0.next().await.unwrap()
    }

    async fn says(&mut self, namespace: &str, value: Value) {
        self.0.send(SENDER, namespace, &value).await.unwrap();
    }

    /// The receiver's status in answer to the request just heard.
    async fn answers(&mut self, request: &Value, applications: Value) {
        self.says(
            CONTROL,
            json!({"type": "RECEIVER_STATUS", "requestId": request["requestId"],
                "status": {"applications": applications}}),
        )
        .await;
    }
}

async fn pair() -> (Channel<tokio::io::DuplexStream>, Tv) {
    let (ours, theirs) = tokio::io::duplex(LIMIT);
    let channel = Channel::open(ours).await.unwrap();
    let mut tv = Tv(Channel {
        stream: theirs,
        request: 0,
        unread: Vec::new(),
    });
    let (namespace, value) = tv.heard().await;
    assert_eq!(
        (namespace.as_str(), &value["type"]),
        (CONNECTION, &json!("CONNECT"))
    );
    (channel, tv)
}

fn youtube() -> Value {
    json!([{"appId": YOUTUBE, "transportId": "web-1", "sessionId": "session-1"}])
}

#[test]
fn messages_have_the_bytes_chromium_defines_and_read_back() {
    let message = Message {
        source: "a".into(),
        destination: "b".into(),
        namespace: "c".into(),
        payload: "{}".into(),
    };
    assert_eq!(
        message.encode(),
        [
            8, 0, 18, 1, b'a', 26, 1, b'b', 34, 1, b'c', 40, 0, 50, 2, b'{', b'}'
        ]
    );
    // Longer than one length byte can say.
    let long = Message {
        payload: "x".repeat(5000),
        ..message
    };
    assert_eq!(Message::decode(&long.encode()), Ok(long));
}

#[test]
fn broken_messages_are_refused_and_unknown_fields_skipped() {
    for broken in [
        &[18, 5, b'a'][..],
        &[18],
        &[0xff; 11],
        &[18, 1, 0xff],
        &[11],
    ] {
        assert_eq!(Message::decode(broken), Err(Error::InvalidResponse));
    }
    let known = Message::decode(&[72, 1, 58, 2, 0xff, 0xfe, 18, 1, b'a']).unwrap();
    assert_eq!(known.source, "a");
}

#[tokio::test]
async fn an_open_youtube_is_joined_without_a_launch_and_pings_are_answered() {
    let (mut channel, mut tv) = pair().await;
    let (screen, ()) = tokio::join!(channel.open_youtube(false, &|| {}), async {
        let (_, request) = tv.heard().await;
        assert_eq!(request["type"], "GET_STATUS");
        tv.says(HEARTBEAT, json!({"type": "PING"})).await;
        // An answer to somebody else's question.
        tv.says(CONTROL, json!({"type": "RECEIVER_STATUS", "requestId": 0}))
            .await;
        tv.answers(&request, youtube()).await;
        let (namespace, value) = tv.heard().await;
        assert_eq!(
            (namespace.as_str(), &value["type"]),
            (CONNECTION, &json!("CONNECT"))
        );
        let (namespace, value) = tv.heard().await;
        assert_eq!(namespace, MDX);
        assert_eq!(value["type"], "getMdxSessionStatus");
        tv.says(
            MDX,
            json!({"type": "mdxSessionStatus", "data": {"screenId": "synthetic-screen"}}),
        )
        .await;
    });
    assert_eq!(screen.as_deref(), Ok("synthetic-screen"));
}

#[tokio::test]
async fn a_tv_without_youtube_open_launches_it_and_waits_for_its_transport() {
    let (mut channel, mut tv) = pair().await;
    let (screen, ()) = tokio::join!(channel.open_youtube(false, &|| {}), async {
        let (_, request) = tv.heard().await;
        tv.answers(
            &request,
            json!([{"appId": "CC1AD845", "transportId": "web-0", "sessionId": "s"}]),
        )
        .await;
        let (_, request) = tv.heard().await;
        assert_eq!(
            (&request["type"], &request["appId"]),
            (&json!("LAUNCH"), &json!(YOUTUBE))
        );
        tv.answers(&request, json!([{"appId": YOUTUBE}])).await;
        tv.answers(&json!({"requestId": 0}), youtube()).await;
        tv.heard().await;
        tv.heard().await;
        tv.says(
            MDX,
            json!({"type": "mdxSessionStatus", "data": {"screenId": "s"}}),
        )
        .await;
    });
    assert_eq!(screen.as_deref(), Ok("s"));
}

#[tokio::test(start_paused = true)]
async fn youtube_is_asked_again_until_it_listens() {
    let (mut channel, mut tv) = pair().await;
    let (screen, ()) = tokio::join!(channel.open_youtube(false, &|| {}), async {
        let (_, request) = tv.heard().await;
        tv.answers(&request, youtube()).await;
        tv.heard().await;
        for _ in 0..3 {
            assert_eq!(tv.heard().await.0, MDX);
        }
        tv.says(
            MDX,
            json!({"type": "mdxSessionStatus", "data": {"screenId": "late"}}),
        )
        .await;
    });
    assert_eq!(screen.as_deref(), Ok("late"));
}

#[tokio::test]
async fn a_tv_that_refuses_youtube_says_so() {
    let (mut channel, mut tv) = pair().await;
    let (screen, ()) = tokio::join!(channel.open_youtube(false, &|| {}), async {
        let (_, request) = tv.heard().await;
        tv.answers(&request, json!([])).await;
        let (_, request) = tv.heard().await;
        tv.says(
            CONTROL,
            json!({"type": "LAUNCH_ERROR", "requestId": request["requestId"]}),
        )
        .await;
    });
    assert_eq!(screen, Err(Error::NoYouTube));
}

#[tokio::test]
async fn closing_stops_only_youtube() {
    let (mut channel, mut tv) = pair().await;
    let (closed, ()) = tokio::join!(channel.close_youtube(), async {
        let (_, request) = tv.heard().await;
        tv.answers(
            &request,
            json!([{"appId": "Other", "transportId": "t", "sessionId": "s"}]),
        )
        .await;
    });
    assert_eq!(closed, Ok(()));
    let (closed, ()) = tokio::join!(channel.close_youtube(), async {
        let (_, request) = tv.heard().await;
        assert_eq!(request["type"], "GET_STATUS", "the other app was stopped");
        tv.answers(&request, youtube()).await;
        let (_, request) = tv.heard().await;
        assert_eq!(
            (&request["type"], &request["sessionId"]),
            (&json!("STOP"), &json!("session-1"))
        );
        tv.answers(&request, json!([])).await;
    });
    assert_eq!(closed, Ok(()));
}

#[tokio::test]
async fn volume_is_sent_as_a_level_and_unmutes() {
    let (mut channel, mut tv) = pair().await;
    let (set, ()) = tokio::join!(channel.set_volume(Volume::To(35)), async {
        for expected in [json!({"level": 0.35}), json!({"muted": false})] {
            let (_, request) = tv.heard().await;
            assert_eq!(request["volume"], expected);
            tv.answers(&request, json!([])).await;
        }
    });
    assert_eq!(set, Ok(35));
}

#[tokio::test]
async fn a_volume_step_starts_from_what_the_tv_has() {
    for (level, step, expected) in [(0.4, 10, 50), (0.95, 10, 100), (0.05, -10, 0)] {
        let (mut channel, mut tv) = pair().await;
        let (set, ()) = tokio::join!(channel.set_volume(Volume::By(step)), async {
            let (_, request) = tv.heard().await;
            tv.says(
                CONTROL,
                json!({"type": "RECEIVER_STATUS", "requestId": request["requestId"],
                    "status": {"volume": {"level": level}}}),
            )
            .await;
            for _ in 0..2 {
                let (_, request) = tv.heard().await;
                tv.answers(&request, json!([])).await;
            }
        });
        assert_eq!(set, Ok(expected));
    }
}

#[tokio::test]
async fn oversized_and_closed_channels_end_the_wait() {
    let (mut channel, mut tv) = pair().await;
    tv.0.stream
        .write_all(&u32::MAX.to_be_bytes())
        .await
        .unwrap();
    assert_eq!(channel.next().await, Err(Error::InvalidResponse));
    let (mut channel, tv) = pair().await;
    drop(tv);
    assert_eq!(channel.next().await, Err(Error::Failed));
}

#[tokio::test]
async fn only_local_addresses_are_dialled() {
    assert_eq!(
        open_youtube("8.8.8.8".parse().unwrap(), false, &|| {}).await,
        Err(Error::InvalidRequest)
    );
}

/// Against a real TV: `YOUTFAST_TEST_TV=192.168.1.20 cargo test -p youtfast-cast
/// real_chromecast -- --ignored`. It opens YouTube on it, and nothing else.
#[tokio::test]
#[ignore = "needs a Chromecast on the network"]
async fn a_real_chromecast_opens_youtube_and_names_its_screen() {
    let host = std::env::var("YOUTFAST_TEST_TV").unwrap().parse().unwrap();
    assert!(!open_youtube(host, false, &|| {}).await.unwrap().is_empty());
}
