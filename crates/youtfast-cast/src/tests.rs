use super::*;

fn cast(host: &str, name: &str) -> Device {
    Device {
        host: host.parse().unwrap(),
        name: name.into(),
        protocol: Protocol::GoogleCast,
    }
}

fn dial(host: &str, name: &str) -> Device {
    Device {
        protocol: Protocol::YouTube {
            endpoint: url::Url::parse(&format!("http://{host}:8008/apps/YouTube")).unwrap(),
        },
        ..cast(host, name)
    }
}

fn sponsor() -> youtfast_core::model::Segment {
    youtfast_core::model::Segment {
        category: "sponsor".into(),
        start: 10.0,
        end: 30.25,
        action: youtfast_core::model::SegmentAction::Skip,
    }
}

#[test]
fn automatic_skips_need_a_configured_skip_segment_around_the_position() {
    use youtfast_core::model::{
        SegmentAction, SponsorBehavior, SponsorCategories, SponsorCategory,
    };
    let categories = SponsorCategories::default();
    let target = |position, segment: &youtfast_core::model::Segment, categories| {
        sponsor_target(position, std::slice::from_ref(segment), categories)
    };
    assert_eq!(target(12.0, &sponsor(), &categories), Some(30.25));
    for position in [f64::NAN, f64::INFINITY, -1.0, 9.0, 29.0, 30.25] {
        assert_eq!(target(position, &sponsor(), &categories), None);
    }
    let mut intro = sponsor();
    intro.category = "intro".into();
    assert_eq!(target(12.0, &intro, &categories), None);
    let mut custom = categories;
    custom.set(SponsorCategory::Intro, SponsorBehavior::AutoSkip);
    assert_eq!(target(12.0, &intro, &custom), Some(30.25));
    let mut mute = sponsor();
    mute.action = SegmentAction::Mute;
    assert_eq!(target(12.0, &mute, &categories), None);
    let mut invalid = sponsor();
    invalid.end = f64::INFINITY;
    assert_eq!(target(12.0, &invalid, &categories), None);
}

#[test]
fn checks_are_spaced_by_the_time_to_the_next_segment() {
    let categories = youtfast_core::model::SponsorCategories::default();
    let mut later = sponsor();
    later.start = 100.0;
    later.end = 120.0;
    let segments = [sponsor(), later];
    assert_eq!(next_segment_in(0.0, &segments, &categories), Some(10.0));
    assert_eq!(next_segment_in(12.0, &segments, &categories), Some(88.0));
    assert_eq!(next_segment_in(130.0, &segments, &categories), None);
    assert_eq!(next_segment_in(f64::NAN, &segments, &categories), None);
}

#[test]
fn a_tv_found_by_both_ways_is_one_row_that_uses_google_cast() {
    let host = "192.168.1.20";
    for order in [[0, 1], [1, 0]] {
        let found = [cast(host, "Living room"), dial(host, "[TV] Samsung")];
        let mut devices = Vec::new();
        for index in order {
            add_device(&mut devices, found[index].clone());
        }
        assert_eq!(devices, [cast(host, "Living room")]);
    }
}

#[test]
fn the_list_is_sorted_keeps_linked_tvs_apart_and_takes_a_new_name() {
    let mut devices = Vec::new();
    add_device(&mut devices, cast("192.168.1.30", "Office"));
    add_device(&mut devices, linked("one".into(), "Bedroom".into()));
    add_device(&mut devices, linked("two".into(), "Kitchen".into()));
    add_device(&mut devices, linked("two".into(), "Attic".into()));
    add_device(&mut devices, dial("192.168.1.31", "Den"));
    add_device(&mut devices, dial("192.168.1.31", "Cellar"));
    let names: Vec<_> = devices.iter().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["Attic", "Bedroom", "Cellar", "Office"]);
}

#[test]
fn the_list_is_bounded() {
    let mut devices = Vec::new();
    for host in 1..=200 {
        add_device(&mut devices, cast(&format!("192.168.1.{host}"), "TV"));
    }
    assert_eq!(devices.len(), 128);
}

#[test]
fn linked_tvs_are_reached_without_a_local_address_and_others_still_need_one() {
    assert!(reachable(&linked("synthetic".into(), "TV".into())));
    assert!(reachable(&cast("192.168.1.20", "TV")));
    assert!(!reachable(&cast("8.8.8.8", "TV")));
}

#[test]
fn only_video_ids_are_sent() {
    assert!(video_id("abcdefghi-_"));
    for id in [
        "",
        "--help",
        "abcdefghij&",
        "https://example.com",
        "abcdefghij,",
    ] {
        assert!(!video_id(id), "{id}");
    }
}

#[test]
fn a_dragged_slider_replaces_only_its_own_kind() {
    assert!(Control::Volume(10).replaced_by(Control::Volume(20)));
    assert!(Control::SeekTo(10).replaced_by(Control::SeekTo(20)));
    assert!(!Control::SeekTo(10).replaced_by(Control::Volume(20)));
    assert!(!Control::Forward.replaced_by(Control::Forward));
}

#[tokio::test]
async fn commands_without_a_connected_tv_or_to_a_public_address_send_nothing() {
    let gate = RequestGate::default();
    let mut connected = None;
    let (outgoing, _replies) = mpsc::channel();
    let outgoing = Outgoing {
        ctx: egui::Context::default(),
        outgoing,
    };
    let mut start = async |device, video: &str| {
        let request = Request::Start {
            attempt: 1,
            fresh: false,
            device,
            videos: vec![video.into()],
            seconds: 0,
        };
        match execute(request, &mut connected, &gate, &outgoing).await {
            Reply::Started { result, .. } => result,
            _ => panic!("wrong reply"),
        }
    };
    let refused = Err(Error::InvalidRequest);
    assert_eq!(start(cast("8.8.8.8", "TV"), "abcdefghijk").await, refused);
    assert_eq!(
        start(cast("192.168.1.20", "TV"), "../../file").await,
        refused
    );
    let request = Request::Control {
        device: cast("192.168.1.20", "TV"),
        control: Control::Pause,
    };
    assert!(matches!(
        execute(request, &mut None, &gate, &outgoing).await,
        Reply::Controlled {
            result: Err(Error::ConnectionExpired),
            ..
        }
    ));
}

#[test]
fn the_worker_answers_and_stops_with_its_owner() {
    let worker = Worker::start(egui::Context::default(), RequestGate::default()).unwrap();
    worker.send(Request::Disconnect).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !worker
        .poll()
        .any(|reply| matches!(reply, Reply::Disconnected))
    {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Needs a silent listener at 192.168.7.9:8009, such as `nc -lk` in a network
/// namespace that has this address.
#[test]
#[ignore = "needs a network with a TV that never answers"]
fn a_tv_that_never_answers_can_be_given_up() {
    let worker = Worker::start(egui::Context::default(), RequestGate::default()).unwrap();
    worker
        .send(Request::Start {
            attempt: 1,
            fresh: false,
            device: cast("192.168.7.9", "Silent TV"),
            videos: vec!["abcdefghijk".into()],
            seconds: 0,
        })
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        worker
            .poll()
            .all(|reply| matches!(reply, Reply::Step { .. })),
        "the TV did not answer"
    );
    worker.send(Request::Disconnect).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let replies: Vec<_> = worker.poll().collect();
    assert!(matches!(replies[..], [Reply::Disconnected]));
}
