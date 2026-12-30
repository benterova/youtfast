//! Where the watch page puts the video, what is about it, and the lists. Everything comes from the size of the window,
//! so turning the tablet or splitting the screen needs nothing else.

use egui::{Rect, Vec2, pos2, vec2};

/// The narrowest window with a column beside the video, and a rail instead of the bottom bar.
const WIDE: f32 = 1000.0;
/// The column with the suggestions or the comments.
const SIDE: f32 = 380.0;
/// The most of the height the video takes when something lies under it.
const TALL: f32 = 0.6;
/// What stays visible under the video in theatre mode: the title and the first line about it.
const UNDER_THEATRE: f32 = 116.0;

pub fn wide(window: Vec2) -> bool {
    window.x >= WIDE && window.x > window.y
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    pub video: Rect,
    /// The part about the video and, without a column, the lists too.
    pub about: Rect,
    /// The column with the lists.
    pub side: Option<Rect>,
    /// The video scrolls away with the page: theatre mode.
    pub scrolls: bool,
}

pub fn watch(window: Rect, theatre: bool) -> Watch {
    let size = window.size();
    if !wide(size) {
        let height = (size.x * 9.0 / 16.0).min(size.y * TALL).round();
        let video = Rect::from_min_size(window.min, vec2(size.x, height));
        let about = Rect::from_min_max(video.left_bottom(), window.max);
        return Watch {
            video,
            about,
            side: None,
            scrolls: false,
        };
    }
    let split = window.right() - SIDE;
    if theatre {
        let height = (size.x * 9.0 / 16.0).min(size.y - UNDER_THEATRE).round();
        let video = Rect::from_min_size(window.min, vec2(size.x, height));
        let about = Rect::from_min_max(video.left_bottom(), pos2(split, window.bottom()));
        let side = Rect::from_min_max(pos2(split, video.bottom()), window.max);
        return Watch {
            video,
            about,
            side: Some(side),
            scrolls: true,
        };
    }
    let width = size.x - SIDE;
    let height = (width * 9.0 / 16.0).min(size.y * 0.72).round();
    let video = Rect::from_min_size(window.min, vec2(width, height));
    let about = Rect::from_min_max(video.left_bottom(), pos2(split, window.bottom()));
    let side = Rect::from_min_max(pos2(split, window.top()), window.max);
    Watch {
        video,
        about,
        side: Some(side),
        scrolls: false,
    }
}

/// The places of the video and of the chat beside it on the whole screen. Without a chat, or room for one, the video has
/// all of it.
pub fn whole(window: Rect, chat: bool) -> (Rect, Option<Rect>) {
    if !chat || !wide(window.size()) {
        return (window, None);
    }
    let split = window.right() - SIDE;
    let video = Rect::from_min_max(window.min, pos2(split, window.bottom()));
    let chat = Rect::from_min_max(pos2(split, window.top()), window.max);
    (video, Some(chat))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, theatre: bool) -> Watch {
        watch(Rect::from_min_size(egui::Pos2::ZERO, vec2(x, y)), theatre)
    }

    #[test]
    fn landscape_has_a_large_video_and_one_column() {
        let watch = at(1280.0, 800.0, false);
        assert_eq!(watch.video.size(), vec2(900.0, 506.0));
        assert_eq!(watch.side.unwrap().width(), 380.0);
        assert_eq!(watch.side.unwrap().height(), 800.0);
        assert!(watch.about.height() > 280.0 && !watch.scrolls);
    }

    #[test]
    fn theatre_takes_the_whole_width() {
        let watch = at(1280.0, 800.0, true);
        assert_eq!(watch.video.width(), 1280.0);
        assert_eq!(watch.video.height(), 684.0);
        assert!(watch.scrolls);
    }

    #[test]
    fn the_chat_does_not_cover_a_video_on_the_whole_screen() {
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0));
        let (video, chat) = whole(window, true);
        assert_eq!((video.width(), chat.unwrap().left()), (900.0, 900.0));
        assert_eq!(whole(window, false), (window, None));
        let upright = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 1280.0));
        assert_eq!(whole(upright, true), (upright, None));
    }

    #[test]
    fn portrait_and_a_split_half_stack() {
        for (x, y) in [(800.0, 1280.0), (640.0, 800.0)] {
            for theatre in [false, true] {
                let watch = at(x, y, theatre);
                assert_eq!(watch.video.size(), vec2(x, x * 9.0 / 16.0));
                assert_eq!(watch.side, None);
                assert!(watch.about.height() > 400.0);
            }
        }
        // The keyboard or a flat split leaves less height.
        let flat = at(1280.0, 400.0, false);
        assert!(flat.about.height() > 100.0);
        assert!(at(800.0, 640.0, false).about.height() > 240.0);
    }
}
