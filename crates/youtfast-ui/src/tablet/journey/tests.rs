use super::*;
use egui::pos2;

const WINDOW: Rect = Rect {
    min: egui::Pos2::ZERO,
    max: egui::Pos2 {
        x: 1280.0,
        y: 800.0,
    },
};
const VIDEO: Rect = Rect {
    min: egui::Pos2::ZERO,
    max: egui::Pos2 { x: 900.0, y: 506.0 },
};

fn mini() -> Rect {
    Rect::from_min_size(pos2(886.0, 572.0), vec2(380.0, 214.0))
}

fn scene(watch: Option<&str>, full: bool) -> Scene<'_> {
    Scene {
        window: WINDOW,
        whole: WINDOW,
        watch,
        full,
        video: VIDEO,
        mini: Some(mini()),
    }
}

struct Test {
    journey: Journey,
    now: f64,
}

impl Test {
    fn at(watch: Option<&str>, full: bool) -> Self {
        let mut test = Self {
            journey: Journey::default(),
            now: 10.0,
        };
        test.frame(watch, full);
        assert!(!test.journey.moving(), "the first page is just there");
        test
    }

    fn frame(&mut self, watch: Option<&str>, full: bool) -> Rect {
        self.now += 1.0 / 90.0;
        self.journey.arrive(&scene(watch, full), self.now);
        self.journey.step(self.now);
        self.journey.shown(16.0 / 9.0).0
    }

    fn rest(&mut self, watch: Option<&str>, full: bool) -> Rect {
        for _ in 0..90 {
            self.frame(watch, full);
        }
        assert!(!self.journey.moving(), "it arrives within a second");
        assert!(!self.journey.between_pages() && !self.journey.between_sizes());
        self.journey.shown(16.0 / 9.0).0
    }
}

fn near(a: Rect, b: Rect, most: f32) -> bool {
    (a.min - b.min).length() < most && (a.max - b.max).length() < most
}

#[test]
fn a_tapped_video_comes_from_its_picture() {
    let mut test = Test::at(None, false);
    let picture = Rect::from_min_size(pos2(120.0, 300.0), vec2(280.0, 158.0));
    test.journey.tapped = Some(Tapped {
        video: "a".to_owned(),
        rect: picture,
        at: test.now,
    });
    let first = test.frame(Some("a"), false);
    assert!(near(first, picture, 1.0), "{first:?}");
    let mut last = first.width();
    for _ in 0..10 {
        let width = test.frame(Some("a"), false).width();
        assert!(width >= last);
        last = width;
    }
    assert_eq!(test.rest(Some("a"), false), VIDEO);
}

#[test]
fn a_tap_long_ago_or_on_another_video_says_nothing() {
    for (video, ago) in [("b", 0.0), ("a", 5.0)] {
        let mut test = Test::at(None, false);
        test.journey.tapped = Some(Tapped {
            video: video.to_owned(),
            rect: Rect::from_min_size(pos2(1.0, 1.0), vec2(10.0, 10.0)),
            at: test.now - ago,
        });
        let first = test.frame(Some("a"), false);
        assert!(near(first, mini(), 1.0), "{video} {ago}: {first:?}");
    }
}

#[test]
fn the_video_lies_under_the_finger_that_pulls_it() {
    let mut test = Test::at(Some("a"), false);
    let start = 200.0;
    test.journey.grab(start);
    let grip = start / VIDEO.height();
    for by in [10.0, 80.0, 250.0, 120.0] {
        test.journey.follow(by);
        let video = test.frame(Some("a"), false);
        let under = video.top() + grip * video.height();
        assert!((under - (start + by)).abs() < 0.5, "{by}: {under}");
        assert!(!test.journey.moving(), "only the finger moves it");
    }
    test.journey.follow(5000.0);
    assert!(
        near(test.frame(Some("a"), false), mini(), 0.5),
        "no further than its corner"
    );
}

#[test]
fn a_little_pull_goes_back_a_long_or_quick_one_goes_on() {
    for (by, speed, landing) in [
        (60.0, Some(0.0), Landing::Back),
        (60.0, Some(1500.0), Landing::Mini),
        (300.0, Some(0.0), Landing::Mini),
        (300.0, Some(-3000.0), Landing::Back),
        (300.0, None, Landing::Back),
        (-60.0, Some(0.0), Landing::Back),
        (-116.0, Some(-1250.0), Landing::Full),
        (-300.0, Some(0.0), Landing::Full),
        (-300.0, None, Landing::Back),
    ] {
        let mut test = Test::at(Some("a"), false);
        test.journey.grab(200.0);
        test.journey.follow(by);
        assert_eq!(test.journey.release(speed), landing, "{by} {speed:?}");
        if landing == Landing::Back {
            assert_eq!(test.rest(Some("a"), false), VIDEO);
        }
    }
}

#[test]
fn from_full_screen_a_pull_down_leads_to_the_page_only() {
    let mut test = Test::at(Some("a"), true);
    assert_eq!(test.journey.shown(16.0 / 9.0).0, WINDOW);
    test.journey.grab(300.0);
    test.journey.follow(700.0);
    assert_eq!(test.journey.part.at, 0.0);
    assert_eq!(test.journey.release(Some(900.0)), Landing::Page);
    assert_eq!(test.rest(Some("a"), false), VIDEO);
}

#[test]
fn a_let_go_video_goes_on_without_a_jump() {
    let mut test = Test::at(Some("a"), false);
    test.journey.grab(200.0);
    test.journey.follow(300.0);
    let held = test.frame(Some("a"), false);
    assert_eq!(test.journey.release(Some(800.0)), Landing::Mini);
    let next = test.frame(None, false);
    assert!(near(held, next, 25.0), "{held:?} {next:?}");
    assert!(next.top() >= held.top());
    assert_eq!(test.rest(None, false), mini());
}

#[test]
fn a_way_can_be_turned_and_caught_at_any_time() {
    let mut test = Test::at(Some("a"), false);
    for _ in 0..8 {
        test.frame(None, false);
    }
    let there = test.journey.shown(16.0 / 9.0).0;
    // Opened again on its way to the corner.
    let next = test.frame(Some("a"), false);
    assert!(near(there, next, 60.0), "{there:?} {next:?}");
    let caught = test.frame(Some("a"), false);
    test.journey.grab(caught.center().y);
    test.journey.follow(0.0);
    let held = test.frame(Some("a"), false);
    assert!(near(caught, held, 0.5), "{caught:?} {held:?}");
    assert_eq!(test.journey.release(None), Landing::Back);
    assert_eq!(test.rest(Some("a"), false), VIDEO);
}

#[test]
fn a_long_frame_does_not_end_the_way_at_once() {
    let mut test = Test::at(Some("a"), false);
    test.frame(None, false);
    test.now += 2.0;
    test.frame(None, false);
    assert!(test.journey.moving() && test.journey.part.at < 0.7);
}

#[test]
fn theatre_mode_grows_from_the_place_of_the_video() {
    let mut test = Test::at(Some("a"), false);
    let theatre = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 684.0));
    let large = Scene {
        video: theatre,
        ..scene(Some("a"), false)
    };
    let mut last = VIDEO.width();
    for step in 0..90 {
        test.now += 1.0 / 90.0;
        test.journey.arrive(&large, test.now);
        test.journey.step(test.now);
        let width = test.journey.shown(16.0 / 9.0).0.width();
        assert!(
            width >= last && (step > 0 || width < 1000.0),
            "{step}: {width}"
        );
        last = width;
    }
    assert!(!test.journey.moving() && last == 1280.0);
}

#[test]
fn a_turned_window_moves_nothing() {
    let mut test = Test::at(Some("a"), false);
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 1280.0));
    let turned = Scene {
        window,
        video: Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 450.0)),
        ..scene(Some("a"), false)
    };
    test.journey.arrive(&turned, test.now);
    test.journey.step(test.now);
    assert!(!test.journey.moving());
}

#[test]
fn at_its_ends_the_page_looks_as_without_any_motion() {
    let test = Test::at(Some("a"), false);
    let look = test.journey.look();
    assert_eq!((look.ground, look.about, look.down), (1.0, 1.0, 0.0));
    assert_eq!((look.over, look.dark, look.mini), (1.0, 0.0, 0.0));
    let test = Test::at(None, false);
    assert_eq!(
        (test.journey.look().mini, test.journey.look().about),
        (1.0, 0.0)
    );
}

#[test]
fn the_shape_of_the_picture_stays() {
    assert_eq!(fit(WINDOW, 16.0 / 9.0).size(), vec2(1280.0, 720.0));
    assert_eq!(fit(WINDOW, 1.0).size(), vec2(800.0, 800.0));
    assert_eq!(fit(WINDOW, f32::NAN).size(), vec2(1280.0, 720.0));
}
