//! Which streams yt-dlp picks and how mpv decodes them on the tablet.
//!
//! The Venus chip of the Snapdragon 695 decodes H.264, HEVC and 8 bit VP9 up to 1920 points a side. It has no
//! AV1, which the processor could only decode slowly and hot, so AV1 is never asked for. H.264 comes first at the same
//! size and frame rate: it is also the cheapest to decode without the chip.

use std::sync::atomic::{AtomicBool, Ordering};

/// The best video the chip decodes with the best sound, a single file it decodes, then anything but AV1 (a link of
/// another site may not say its codec: the `?` lets those through).
pub(super) const VIDEO: &str = "bv*[vcodec~='^(avc1|h264|vp0?9)'][dynamic_range=?SDR][width<=?1920][height<=?1920]+ba/\
b[vcodec~='^(avc1|h264|vp0?9)'][width<=?1920][height<=?1920]/\
bv*[vcodec!^=?av01]+ba/b[vcodec!^=?av01]";

/// The largest smaller side asked for. More would leave the chip and be scaled down to the screen's 1200 lines.
pub(super) const MOST: u32 = 1080;

/// Up to 60 frames a second, or up to 30 to save power.
static SMOOTH: AtomicBool = AtomicBool::new(true);

/// Whether videos may come with 60 frames a second. Counts from the next [`super::Mpv::set_max_resolution`].
pub fn set_smooth(on: bool) {
    SMOOTH.store(on, Ordering::Relaxed);
}

/// yt-dlp's order of preference: the size at or below `resolution`, then the frame rate, then H.264.
pub(super) fn sort(resolution: u32) -> String {
    order(resolution, SMOOTH.load(Ordering::Relaxed))
}

fn order(resolution: u32, smooth: bool) -> String {
    let fps = if smooth { 60 } else { 30 };
    format!("res:{},fps:{fps},vcodec:h264", resolution.min(MOST))
}

/// mpv's `hwdec`. `vaapi` hands the decoded picture to OpenGL as a dmabuf, without a copy; `vaapi-copy` is there for
/// an OpenGL that cannot take it. The processor decodes what neither can. `v4l2m2m` is left out on purpose: FFmpeg
/// opens every video node to find the decoder, the cameras' too, and copies each picture. `wanted` comes from
/// `YOUTFAST_HWDEC`, for measuring.
pub(super) fn decoder(wanted: Option<&str>) -> &'static str {
    const KNOWN: [&str; 5] = ["no", "vaapi", "vaapi-copy", "v4l2m2m-copy", "auto-safe"];
    wanted
        .and_then(|wanted| KNOWN.into_iter().find(|known| *known == wanted))
        .unwrap_or("vaapi,vaapi-copy")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn av1_is_never_asked_for() {
        for choice in VIDEO.split('/') {
            let video = choice.split('+').next().unwrap();
            assert!(
                video.contains("[vcodec~='^(avc1|h264|vp0?9)']")
                    || video.contains("[vcodec!^=?av01]"),
                "{choice} could be AV1"
            );
        }
        // HDR is 10 bit VP9, which the chip does not take.
        assert!(VIDEO.starts_with("bv*") && VIDEO.contains("[dynamic_range=?SDR]"));
    }

    #[test]
    fn size_comes_before_frame_rate_and_codec() {
        assert_eq!(order(1080, true), "res:1080,fps:60,vcodec:h264");
        assert_eq!(order(720, false), "res:720,fps:30,vcodec:h264");
        assert_eq!(
            order(2160, true),
            "res:1080,fps:60,vcodec:h264",
            "more than the chip decodes"
        );
    }

    #[test]
    fn the_decoder_can_be_chosen_only_from_the_known_ones() {
        assert_eq!(decoder(None), "vaapi,vaapi-copy");
        assert_eq!(decoder(Some("no")), "no");
        assert_eq!(decoder(Some("v4l2m2m-copy")), "v4l2m2m-copy");
        assert_eq!(decoder(Some("anything")), "vaapi,vaapi-copy");
    }
}
