//! The whole worker against [`stand_in::StandIn`]: what a tap on a TV leads to
//! in each state a TV can be in, and how long that takes.

use super::castv2::stand_in::{Announce, StandIn, Tv};
use super::*;
use std::time::Instant;

const VIDEO: &str = "abcdefghijk";

struct Remote {
    commands: tokio::sync::mpsc::Sender<Request>,
    replies: mpsc::Receiver<Reply>,
    tv: StandIn,
}

fn device(host: &str) -> Device {
    Device {
        host: host.parse().unwrap(),
        name: "Stand-in".into(),
        protocol: Protocol::GoogleCast,
    }
}

impl Remote {
    fn send(&self, request: Request) {
        self.commands.try_send(request).ok().unwrap();
    }

    fn start(&self, device: Device) {
        self.send(Request::Start {
            attempt: 1,
            fresh: false,
            device,
            videos: vec![VIDEO.into()],
            seconds: 42,
        });
    }

    /// The first reply `wanted` accepts, and how long it took.
    async fn wait<T>(
        &self,
        within: u64,
        mut wanted: impl FnMut(&Reply) -> Option<T>,
    ) -> Option<(T, Duration)> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(within) {
            while let Ok(reply) = self.replies.try_recv() {
                if let Some(found) = wanted(&reply) {
                    return Some((found, start.elapsed()));
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        None
    }

    async fn started(&self, within: u64) -> Result<Duration, Error> {
        let (result, took) = self
            .wait(within, |reply| match reply {
                Reply::Started { result, .. } => Some(*result),
                _ => None,
            })
            .await
            .unwrap_or_else(|| panic!("no answer within {within} s: this hangs"));
        result.map(|()| took)
    }

    async fn heard(&self, within: u64) -> Playback {
        self.wait(within, |reply| match reply {
            Reply::Playback(playback) if playback.playing && playback.position.is_some() => {
                Some(playback.clone())
            }
            _ => None,
        })
        .await
        .unwrap_or_else(|| panic!("the TV was not heard within {within} s"))
        .0
    }

    /// A tap leads to the video on the TV within `within` seconds.
    async fn plays(&self, name: &str, within: u64) {
        let start = Instant::now();
        let took = self.started(within).await;
        assert!(took.is_ok(), "{name}: {took:?}");
        let playback = self
            .heard(within.saturating_sub(start.elapsed().as_secs()).max(1))
            .await;
        assert_eq!(playback.video.as_deref(), Some(VIDEO), "{name}");
        assert_eq!(playback.position, Some(42.0), "{name}");
        eprintln!("TIME {name}: {} ms", start.elapsed().as_millis());
    }
}

async fn with(asleep: u64, set: impl FnOnce(&mut Tv), then: impl AsyncFnOnce(Remote)) {
    let tv = StandIn::start(Duration::from_secs(asleep)).await;
    set(&mut tv.tv());
    place::put(tv.port, &tv.lounge, vec![device("127.0.0.1")]);
    let (commands, incoming) = tokio::sync::mpsc::channel(QUEUE);
    let (outgoing, replies) = mpsc::channel();
    let outgoing = Outgoing {
        ctx: egui::Context::default(),
        outgoing,
    };
    let remote = Remote {
        commands,
        replies,
        tv,
    };
    let mut ending = Ending::default();
    tokio::select! {
        () = work(incoming, outgoing, RequestGate::default(), &mut ending) => {}
        () = then(remote) => {}
    }
}

/// A tap in the state `set` makes ends with the video on the TV.
async fn tap(name: &str, asleep: u64, within: u64, set: impl FnOnce(&mut Tv)) -> Vec<String> {
    let mut log = Vec::new();
    with(asleep, set, async |remote| {
        remote.start(device("127.0.0.1"));
        remote.plays(name, within).await;
        log = remote.tv.tv().log.clone();
    })
    .await;
    log
}

#[tokio::test]
async fn a_closed_app_is_opened() {
    let log = tap("app closed", 0, 5, |_| {}).await;
    assert_eq!(log.iter().filter(|entry| *entry == "LAUNCH").count(), 1);
}

#[tokio::test]
async fn an_open_app_is_joined_and_not_restarted() {
    let log = tap("app open", 0, 5, |tv| tv.open_app(Some(Instant::now()))).await;
    assert!(!log.iter().any(|entry| entry == "LAUNCH" || entry == "STOP"));
}

#[tokio::test]
async fn an_app_listed_but_gone_is_opened_again() {
    tap("app listed but gone", 0, 12, |tv| tv.open_app(None)).await;
}

#[tokio::test]
async fn an_app_that_a_launch_does_not_wake_is_closed_first() {
    let log = tap("app stuck", 0, 15, |tv| {
        tv.open_app(None);
        tv.launch_replaces = false;
    })
    .await;
    assert_eq!(log.iter().filter(|entry| *entry == "STOP").count(), 1);
}

#[tokio::test]
async fn an_app_closed_while_connecting_is_opened_again() {
    tap("app closed while connecting", 0, 10, |tv| {
        tv.open_app(Some(Instant::now()));
        tv.closes_when_asked = true;
    })
    .await;
}

#[tokio::test]
async fn a_launch_told_to_everybody_counts() {
    tap("launch told to everybody", 0, 8, |tv| {
        tv.announce = Announce::Broadcast;
    })
    .await;
}

#[tokio::test]
async fn a_launch_nobody_hears_of_is_found_by_asking() {
    tap("launch not told", 0, 8, |tv| tv.announce = Announce::Never).await;
}

#[tokio::test]
async fn a_sleeping_tv_gets_time_to_wake() {
    tap("TV asleep for 4 s", 4, 14, |_| {}).await;
}

#[tokio::test]
async fn a_slow_tv_still_gets_the_video() {
    tap("TV needs 18 s to open the app", 0, 28, |tv| {
        tv.opens_in = Duration::from_secs(12);
        tv.answers_in = Duration::from_secs(6);
    })
    .await;
}

#[tokio::test]
async fn a_refused_screen_is_asked_for_again() {
    tap("screen refused once", 0, 10, |tv| {
        tv.open_app(Some(Instant::now()));
        tv.refuse_screen = 1;
    })
    .await;
}

#[tokio::test]
async fn requests_without_an_answer_are_made_again() {
    tap("two requests to YouTube lost", 0, 14, |tv| tv.hang = 2).await;
}

#[tokio::test]
async fn a_tv_that_joins_late_does_not_miss_the_video() {
    with(
        0,
        |tv| {
            tv.open_app(Some(Instant::now()));
            tv.present = false;
        },
        async |remote| {
            remote.start(device("127.0.0.1"));
            tokio::time::sleep(Duration::from_secs(2)).await;
            remote.tv.tv().set_present(true);
            remote.plays("TV joins YouTube 2 s late", 8).await;
        },
    )
    .await;
}

#[tokio::test]
async fn a_tv_at_a_new_address_is_found_again() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.2"));
            remote.plays("address changed", 12).await;
        },
    )
    .await;
}

#[tokio::test]
async fn a_tv_that_never_answers_ends_with_an_error_and_a_retry_works() {
    with(
        0,
        |tv| tv.silent = true,
        async |remote| {
            remote.start(device("127.0.0.1"));
            assert!(remote.started(16).await.is_err());
            remote.tv.tv().silent = false;
            remote.start(device("127.0.0.1"));
            remote.plays("retry after a silent TV", 5).await;
        },
    )
    .await;
}

#[tokio::test]
async fn giving_up_and_choosing_again_starts_at_once() {
    with(
        0,
        |tv| tv.silent = true,
        async |remote| {
            remote.start(device("127.0.0.1"));
            tokio::time::sleep(Duration::from_millis(500)).await;
            remote.send(Request::Disconnect);
            remote.tv.tv().silent = false;
            remote.start(device("127.0.0.1"));
            remote.plays("cancelled and chosen again", 5).await;
        },
    )
    .await;
}

#[tokio::test]
async fn a_command_without_an_answer_does_not_hold_up_a_new_start() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.tv.tv().hang = 3;
            remote.send(Request::Control {
                device: device("127.0.0.1"),
                control: Control::Pause,
            });
            tokio::time::sleep(Duration::from_millis(300)).await;
            remote.tv.tv().hang = 0;
            remote.send(Request::Disconnect);
            remote.start(device("127.0.0.1"));
            remote.plays("start behind a stuck command", 5).await;
        },
    )
    .await;
}

#[tokio::test]
async fn a_forgotten_channel_is_opened_again_and_the_tv_heard() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            {
                let mut tv = remote.tv.tv();
                tv.forget_channels();
                tv.video = Some((VIDEO.into(), 300.0));
            }
            assert_eq!(remote.heard(8).await.position, Some(300.0));
        },
    )
    .await;
}

#[tokio::test]
async fn a_tv_that_is_away_for_a_moment_stays_connected() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.tv.tv().set_present(false);
            tokio::time::sleep(Duration::from_secs(2)).await;
            {
                let mut tv = remote.tv.tv();
                tv.video = Some((VIDEO.into(), 90.0));
                tv.set_present(true);
            }
            let ended = remote
                .wait(8, |reply| match reply {
                    Reply::Ended => Some(true),
                    Reply::Playback(playback) if playback.position == Some(90.0) => Some(false),
                    _ => None,
                })
                .await;
            assert_eq!(ended.map(|(ended, _)| ended), Some(false));
        },
    )
    .await;
}

#[tokio::test]
async fn a_tv_that_left_ends_the_connection() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.tv.tv().set_present(false);
            let ended = remote
                .wait(15, |reply| matches!(reply, Reply::Ended).then_some(()))
                .await;
            assert!(ended.is_some());
        },
    )
    .await;
}

#[tokio::test]
async fn an_app_started_anew_by_hand_ends_the_connection() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.tv.tv().set_present(false);
            tokio::time::sleep(Duration::from_secs(1)).await;
            {
                let mut tv = remote.tv.tv();
                tv.video = None;
                tv.set_present(true);
            }
            let ended = remote
                .wait(6, |reply| matches!(reply, Reply::Ended).then_some(()))
                .await;
            assert!(ended.is_some(), "the app shows a video that no TV plays");
        },
    )
    .await;
}

#[tokio::test]
async fn a_lost_connection_is_shown_and_comes_back_with_the_position() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            {
                let mut tv = remote.tv.tv();
                tv.forget_channels();
                tv.hang = 1000;
            }
            let lost = remote
                .wait(20, |reply| match reply {
                    Reply::Ended => Some(false),
                    Reply::Playback(playback) if playback.lost => Some(true),
                    _ => None,
                })
                .await;
            assert!(matches!(lost, Some((true, _))));
            {
                let mut tv = remote.tv.tv();
                tv.hang = 0;
                tv.video = Some((VIDEO.into(), 200.0));
            }
            let start = Instant::now();
            let back = remote.heard(20).await;
            assert_eq!((back.position, back.lost), (Some(200.0), false));
            eprintln!("TIME connection back: {} ms", start.elapsed().as_millis());
            let log = remote.tv.tv().log.clone();
            let sent = log.iter().filter(|entry| entry.starts_with("setPlaylist"));
            assert_eq!(sent.count(), 1, "the TV plays on untouched");
        },
    )
    .await;
}

impl Remote {
    fn join(&self) {
        self.send(Request::Start {
            attempt: 1,
            fresh: true,
            device: device("127.0.0.1"),
            videos: Vec::new(),
            seconds: 0,
        });
    }

    fn end(&self, videos: &[&str]) {
        self.send(Request::End {
            device: device("127.0.0.1"),
            videos: videos.iter().map(|id| (*id).to_owned()).collect(),
        });
    }

    async fn stopped(&self, within: u64) -> Result<Duration, Error> {
        let (result, took) = self
            .wait(within, |reply| match reply {
                Reply::Stopped(result) => Some(*result),
                _ => None,
            })
            .await
            .unwrap_or_else(|| panic!("the TV was not stopped within {within} s"));
        result.map(|()| took)
    }

    /// What only asks changes nothing on the TV.
    fn changed_nothing(&self) {
        let log = self.tv.tv().log.clone();
        let asks = ["getNowPlaying", "getVolume"];
        assert!(
            log.iter().all(|entry| asks.contains(&entry.as_str())),
            "{log:?}"
        );
    }
}

fn open_with(tv: &mut Tv, video: Option<(&str, f64)>) {
    tv.open_app(Some(Instant::now()));
    tv.video = video.map(|(id, at)| (id.to_owned(), at));
}

#[tokio::test]
async fn joining_hears_the_tvs_video_and_changes_nothing() {
    with(
        0,
        |tv| {
            open_with(tv, Some(("other_video", 77.0)));
            tv.company = true;
            tv.extra = serde_json::json!({"videoIds": "other_video,third_video"});
        },
        async |remote| {
            remote.join();
            assert!(remote.started(6).await.is_ok());
            let playback = remote.heard(3).await;
            assert_eq!(playback.video.as_deref(), Some("other_video"));
            assert_eq!(playback.position, Some(77.0));
            assert_eq!(playback.duration, Some(600.0));
            assert_eq!(playback.list, ["other_video", "third_video"]);
            assert!(playback.others && !playback.nothing && !playback.closed && !playback.ad);
            // The remote of the TV changes the video, then pauses it.
            {
                let mut tv = remote.tv.tv();
                tv.video = Some(("third_video".into(), 5.0));
                tv.extra = serde_json::json!({"state": "2"});
                tv.set_present(true);
            }
            remote.send(Request::Refresh);
            let paused = remote
                .wait(5, |reply| match reply {
                    Reply::Playback(playback)
                        if playback.video.as_deref() == Some("third_video") =>
                    {
                        Some(playback.playing || playback.waiting)
                    }
                    _ => None,
                })
                .await;
            assert_eq!(paused.map(|(playing, _)| playing), Some(false));
            remote.changed_nothing();
        },
    )
    .await;
}

#[tokio::test]
async fn joining_while_an_advertisement_runs_says_so() {
    with(
        0,
        |tv| {
            open_with(tv, Some(("other_video", 0.0)));
            tv.extra = serde_json::json!({"state": "1081"});
        },
        async |remote| {
            remote.join();
            assert!(remote.started(6).await.is_ok());
            assert!(remote.heard(3).await.ad);
            remote.changed_nothing();
        },
    )
    .await;
}

#[tokio::test]
async fn joining_a_tv_without_a_video_says_so() {
    with(
        0,
        |tv| open_with(tv, None),
        async |remote| {
            remote.join();
            assert!(remote.started(6).await.is_ok());
            let nothing = remote.wait(3, |reply| match reply {
                Reply::Playback(playback) if playback.nothing => Some(playback.closed),
                _ => None,
            });
            assert_eq!(nothing.await.map(|(closed, _)| closed), Some(false));
            remote.changed_nothing();
        },
    )
    .await;
}

#[tokio::test]
async fn joining_does_not_open_youtube_but_the_next_video_does() {
    with(
        0,
        |tv| tv.present = false,
        async |remote| {
            remote.join();
            let mut told = false;
            let started = remote.wait(12, |reply| match reply {
                Reply::Step { step, .. } => {
                    told |= *step == Step::NotOpen;
                    None
                }
                Reply::Started { result, .. } => Some(*result),
                _ => None,
            });
            assert_eq!(started.await.map(|(result, _)| result), Some(Ok(())));
            assert!(told);
            remote.changed_nothing();
            remote.start(device("127.0.0.1"));
            remote
                .plays("first video after joining a closed TV", 6)
                .await;
        },
    )
    .await;
}

#[tokio::test]
async fn the_end_stops_the_tv_at_once_and_an_undo_plays_on() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.end(&[VIDEO]);
            let took = remote.stopped(3).await.unwrap();
            assert!(remote.tv.tv().video.is_none());
            assert!(!remote.tv.tv().log.iter().any(|entry| entry == "STOP"));
            eprintln!("TIME stopped: {} ms", took.as_millis());
            remote.start(device("127.0.0.1"));
            remote.plays("undo", 4).await;
        },
    )
    .await;
}

#[tokio::test]
async fn an_undo_right_after_the_end_wins() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.end(&[VIDEO]);
            remote.start(device("127.0.0.1"));
            remote.plays("undo at once", 5).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            assert!(remote.tv.tv().video.is_some());
        },
    )
    .await;
}

#[tokio::test]
async fn the_end_arrives_when_the_connection_is_only_coming_back() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            {
                let mut tv = remote.tv.tv();
                tv.forget_channels();
                tv.hang = 1000;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
            remote.end(&[VIDEO]);
            tokio::time::sleep(Duration::from_secs(3)).await;
            assert!(remote.tv.tv().video.is_some());
            remote.tv.tv().hang = 0;
            let took = remote.stopped(15).await.unwrap();
            eprintln!("TIME stopped once back: {} ms", took.as_millis());
            assert!(remote.tv.tv().video.is_none());
        },
    )
    .await;
}

#[tokio::test]
async fn the_end_leaves_what_somebody_else_put_on_meanwhile() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            {
                let mut tv = remote.tv.tv();
                tv.forget_channels();
                tv.hang = 3;
                tv.video = Some(("other_video".into(), 1.0));
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
            remote.end(&[VIDEO]);
            assert!(remote.stopped(25).await.is_ok());
            let tv = remote.tv.tv();
            assert!(tv.video.is_some() && !tv.log.iter().any(|entry| entry == "stopVideo"));
        },
    )
    .await;
}

#[tokio::test]
async fn a_tv_that_does_not_stop_gets_its_app_closed() {
    with(
        0,
        |_| {},
        async |remote| {
            remote.start(device("127.0.0.1"));
            remote.plays("first start", 5).await;
            remote.tv.tv().ignores_stop = true;
            remote.end(&[VIDEO]);
            assert!(remote.stopped(8).await.is_ok());
            assert!(remote.tv.tv().app.is_none());
        },
    )
    .await;
}
