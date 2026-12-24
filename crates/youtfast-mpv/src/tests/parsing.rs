use super::*;

#[test]
fn reads_why_yt_dlp_failed() {
    let failure = |line| Failure::from_ytdl(line);
    assert_eq!(
        failure(
            "ERROR: [youtube] W0jPTqIo5oE: Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser"
        ),
        Some(Failure::BotCheck)
    );
    assert_eq!(
        failure(
            "ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate"
        ),
        Some(Failure::AgeRestricted)
    );
    assert_eq!(
        failure("ERROR: [youtube] abc: Private video. Sign in if you've been granted access"),
        Some(Failure::Unavailable)
    );
    assert_eq!(
        failure("ERROR: [youtube] abc: Video unavailable"),
        Some(Failure::Unavailable)
    );
    assert_eq!(
        failure("ERROR: [youtube] abc: nsig extraction failed"),
        Some(Failure::Extraction)
    );
    assert_eq!(
        failure("WARNING: [youtube] abc: HTTP Error 429: Too Many Requests"),
        None
    );
}

#[test]
fn stream_access_errors_are_classified_without_retaining_diagnostics() {
    assert_eq!(
        Failure::from_ytdl("ERROR: HTTP Error 403: Forbidden https://example.invalid/private"),
        Some(Failure::Forbidden)
    );
    assert_eq!(
        Failure::from_ytdl("ERROR: HTTP Error 429: Too Many Requests"),
        Some(Failure::RateLimited)
    );
}

#[test]
fn playback_failures_distinguish_loading_from_interruption() {
    assert_eq!(
        Failure::from_playback(ffi::MPV_ERROR_LOADING_FAILED, false, None),
        Failure::Loading
    );
    assert_eq!(
        Failure::from_playback(ffi::MPV_ERROR_LOADING_FAILED, true, None),
        Failure::Interrupted
    );
    assert_eq!(
        Failure::from_playback(-20, true, Some(Failure::YtdlFailed)),
        Failure::Interrupted
    );
    assert_eq!(
        Failure::from_playback(
            ffi::MPV_ERROR_LOADING_FAILED,
            false,
            Some(Failure::BotCheck)
        ),
        Failure::BotCheck
    );
    for (code, expected) in [
        (ffi::MPV_ERROR_AO_INIT_FAILED, Failure::AudioOutput),
        (ffi::MPV_ERROR_VO_INIT_FAILED, Failure::VideoOutput),
        (ffi::MPV_ERROR_UNKNOWN_FORMAT, Failure::UnknownFormat),
    ] {
        assert_eq!(Failure::from_playback(code, true, None), expected);
    }
}

/// The lines mpv's ytdl hook logs when yt-dlp hands back nothing; mpv
/// then opens the watch page itself and ends with an unknown format.
#[test]
fn a_failed_yt_dlp_run_is_not_reported_as_a_stream_format() {
    let ended = |lines: &[&str]| {
        let diagnostic = lines
            .iter()
            .fold(None, |previous, line| Failure::after_ytdl(previous, line));
        Failure::from_playback(ffi::MPV_ERROR_UNKNOWN_FORMAT, false, diagnostic)
    };
    assert_eq!(
        ended(&[
            "Subprocess failed: init",
            "",
            "youtube-dl failed: not found or not enough permissions",
        ]),
        Failure::YtdlMissing
    );
    assert_eq!(
        ended(&[
            "ERROR: [youtube] abc: Requested format is not available",
            "youtube-dl failed: unexpected error occurred",
        ]),
        Failure::YtdlFailed
    );
    // A crash prints no ERROR line, only the hook's summary.
    assert_eq!(
        ended(&[
            "Traceback (most recent call last):",
            "youtube-dl failed: unexpected error occurred",
        ]),
        Failure::YtdlFailed
    );
    // The summary keeps the cause yt-dlp named.
    assert_eq!(
        ended(&[
            "ERROR: [youtube] abc: Sign in to confirm you\u{2019}re not a bot.",
            "youtube-dl failed: unexpected error occurred",
        ]),
        Failure::BotCheck
    );
    assert_eq!(ended(&[]), Failure::UnknownFormat);
}

#[test]
fn yt_dlp_is_asked_for_the_captions_languages() {
    assert_eq!(
        raw_options(1080, &["pt".to_owned(), "en".to_owned()]),
        "format-sort=[res:1080,fps:60,vcodec:h264],write-auto-subs=,sub-langs=[pt(-[a-zA-Z0-9]+)?,en(-[a-zA-Z0-9]+)?,.*-orig,-live_chat]"
    );
    // Nothing that could close the brackets gets in.
    assert_eq!(
        raw_options(720, &["e]n".to_owned(), String::new(), "pt-BR".to_owned()]),
        "format-sort=[res:720,fps:60,vcodec:h264],write-auto-subs=,sub-langs=[.*-orig,-live_chat]"
    );
}

#[test]
fn captions_tracks_are_read_from_the_track_list() {
    let json = r#"[
        {"id": 1, "type": "video", "selected": true},
        {"id": 1, "type": "sub", "lang": "en", "title": "English", "selected": false},
        {"id": 2, "type": "sub", "lang": "pt-orig", "selected": true}
    ]"#;
    assert_eq!(
        Tracks::from_track_list(json).subtitles,
        vec![
            Subtitle {
                id: 1,
                lang: "en".to_owned(),
                title: "English".to_owned(),
                selected: false,
            },
            Subtitle {
                id: 2,
                lang: "pt-orig".to_owned(),
                title: "pt-orig".to_owned(),
                selected: true,
            },
        ]
    );
    assert!(Tracks::from_track_list("not json").subtitles.is_empty());
}

#[test]
fn the_track_list_says_whether_the_file_has_a_picture() {
    let video = Tracks::from_track_list(
        r#"[{"id": 1, "type": "video", "selected": true}, {"id": 2, "type": "audio", "selected": true}]"#,
    );
    assert!(video.has_video);
    assert!(video.subtitles.is_empty());

    let audio = Tracks::from_track_list(r#"[{"id": 2, "type": "audio"}]"#);
    assert!(!audio.has_video);

    let deselected = Tracks::from_track_list(
        r#"[{"id": 1, "type": "video", "selected": false}, {"id": 2, "type": "audio", "selected": true}]"#,
    );
    assert!(
        !deselected.has_video,
        "a deselected video track cannot produce a picture"
    );

    let cover_art = Tracks::from_track_list(
        r#"[{"id": 1, "type": "video", "selected": true, "albumart": true}]"#,
    );
    assert!(!cover_art.has_video, "cover art is not a video picture");

    assert!(!Tracks::from_track_list("not json").has_video);
}
