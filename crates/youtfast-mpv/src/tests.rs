mod parsing;

#[test]
fn client_events_wake_root_from_a_child_pass() {
    let ctx = egui::Context::default();
    let child = egui::ViewportId::from_hash_of("pip-window");
    // egui's first pass (font texture, initial layout) asks for one more;
    // settle it so the assertions below only see the wake.
    for _ in 0..4 {
        if !ctx.has_requested_repaint_for(&egui::ViewportId::ROOT) {
            break;
        }
        let mut pass = ctx.run_ui(egui::RawInput::default(), |_| {});
        pass.textures_delta.clear();
    }
    let mut input = egui::RawInput {
        viewport_id: child,
        ..Default::default()
    };
    input.viewports.insert(child, egui::ViewportInfo::default());
    let _ = ctx.run_ui(input, |ui| {
        assert_eq!(ui.ctx().viewport_id(), child);
        assert!(!ctx.has_requested_repaint_for(&egui::ViewportId::ROOT));
        // SAFETY: the context stays live for the synchronous callback.
        unsafe { super::wake(std::ptr::from_ref(&ctx).cast_mut().cast()) };
        assert!(ctx.has_requested_repaint_for(&egui::ViewportId::ROOT));
    });
}

#[test]
fn replacement_ignores_old_events_until_its_own_load_started() {
    let mut gate = super::PlaybackEvents {
        expected: Some(2),
        ..Default::default()
    };
    assert!(!gate.started(true));
    gate.restart();
    assert!(!gate.started(true));
    gate.start(1);
    assert!(!gate.loaded());
    gate.restart();
    assert!(!gate.started(true));
    assert!(!gate.current(1));
    gate.start(2);
    assert!(!gate.started(true));
    assert!(gate.loaded());
    assert!(!gate.started(true));
    gate.restart();
    assert!(!gate.started(false));
    assert!(gate.started(true));
    assert!(!gate.started(true));
    assert!(!gate.current(1));
    assert!(gate.current(2));
    // Even a queued start from a superseded third load cannot qualify.
    gate.start(3);
    assert!(!gate.started(true));
    assert!(!gate.loaded());
    // An unreadable playlist id also fails closed.
    let mut unknown = super::PlaybackEvents::default();
    unknown.start(2);
    assert!(!unknown.loaded());
    assert!(!unknown.started(true));
}

use super::*;

/// Tests that open an mpv instance take turns: one of them counts the
/// process's Lua script threads, and every live instance adds its own.
static INSTANCE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn instance_turn() -> std::sync::MutexGuard<'static, ()> {
    INSTANCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Scripts start on threads of their own during initialize, and Linux
/// lists threads by name.
#[cfg(target_os = "linux")]
#[test]
fn of_mpvs_own_scripts_only_the_ytdl_hook_runs() {
    let _turn = instance_turn();
    let player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    let scripts: Vec<String> = std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| name.starts_with("lua/"))
        .collect();
    // An mpv built without Lua runs no script at all.
    assert!(
        scripts.is_empty() || scripts == ["lua/ytdl_hook"],
        "{scripts:?}"
    );
    drop(player);
}

#[test]
fn an_explicit_browser_session_load_uses_signed_in_mode_only_when_configured() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    player
        .load_with_browser_session("memory://synthetic", None, true)
        .unwrap();
    assert!(!player.signed_in);
    player.set_cookies_from_browser(Some("synthetic-browser".into()));
    player
        .load_with_browser_session("memory://synthetic", None, true)
        .unwrap();
    assert!(player.signed_in);
    assert!(!player.retry_signed_in().unwrap());
    player.load("memory://synthetic", None).unwrap();
    assert!(!player.signed_in);
}

#[test]
fn audio_only_mode_toggles_properties() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    assert!(!player.audio_only());
    player.set_audio_only(true).unwrap();
    assert!(player.audio_only());
    player.set_audio_only(false).unwrap();
    assert!(!player.audio_only());
    player.set_pip_open(true).unwrap();
    assert!(player.position_polled);
    player.set_background(true).unwrap();
    player.set_pip_open(false).unwrap();
    assert!(player.position_polled);
    player.set_background(false).unwrap();
    assert!(!player.position_polled);
    assert_eq!(player.get_property("osd-on-seek").as_deref(), Some("no"));
    assert_eq!(player.get_flag(c"idle-active"), Some(true));
    assert!(player.get_double(c"volume").is_some());
}

#[test]
fn buffer_limits_default_to_mpv_standard_and_update_at_runtime() {
    let _turn = instance_turn();
    let player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    assert_eq!(
        player
            .get_property("demuxer-max-bytes")
            .and_then(|v| v.parse::<u64>().ok()),
        Some(150 * 1024 * 1024),
    );
    assert_eq!(
        player
            .get_property("demuxer-max-back-bytes")
            .and_then(|v| v.parse::<u64>().ok()),
        Some(50 * 1024 * 1024),
    );
    assert_eq!(player.get_double(c"cache-secs"), Some(60.0));
    if let Some(hysteresis) = player.get_double(c"demuxer-hysteresis-secs") {
        assert_eq!(hysteresis, 30.0);
    }
    player.set_buffer_limits("50MiB", "20MiB").unwrap();
    player.set_cache_window(30, 15).unwrap();
    assert_eq!(
        player
            .get_property("demuxer-max-bytes")
            .and_then(|v| v.parse::<u64>().ok()),
        Some(50 * 1024 * 1024),
    );
    assert_eq!(
        player
            .get_property("demuxer-max-back-bytes")
            .and_then(|v| v.parse::<u64>().ok()),
        Some(20 * 1024 * 1024),
    );
    assert_eq!(player.get_double(c"cache-secs"), Some(30.0));
    if let Some(hysteresis) = player.get_double(c"demuxer-hysteresis-secs") {
        assert_eq!(hysteresis, 15.0);
    }
}

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Bytes of silence in [`silent_wav`]: half a second of 8 kHz, 16-bit
/// mono samples.
const SILENCE_BYTES: u32 = 8000;
const WAV_HEADER_BYTES: usize = 44;

/// A WAV file of silence: a stream ffmpeg opens without a network or a
/// video output.
fn silent_wav() -> Vec<u8> {
    let mut wav = Vec::with_capacity(WAV_HEADER_BYTES + SILENCE_BYTES as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + SILENCE_BYTES).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&8000u32.to_le_bytes()); // samples per second
    wav.extend_from_slice(&16000u32.to_le_bytes()); // bytes per second
    wav.extend_from_slice(&2u16.to_le_bytes()); // bytes per sample
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&SILENCE_BYTES.to_le_bytes());
    wav.resize(WAV_HEADER_BYTES + SILENCE_BYTES as usize, 0);
    wav
}

/// Ends the test server's accept loop when the test ends, also when an
/// assertion or `unwrap` unwinds first.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Reads a request up to the blank line that ends its headers.
fn read_request_head(client: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut buffer = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match client.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => head.extend_from_slice(&buffer[..n]),
        }
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// Answers 403 to the first `refusals` requests and the WAV to every
/// later one, until `stop` is set.
fn serve_after_refusals(listener: TcpListener, refusals: usize, stop: Arc<AtomicBool>) {
    let wav = silent_wav();
    let mut answered = 0;
    while !stop.load(Ordering::Relaxed) {
        let Ok((mut client, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        // Bounded, so a client that stalls cannot keep the test running.
        let timeout = Some(Duration::from_secs(5));
        client.set_nonblocking(false).unwrap();
        client.set_read_timeout(timeout).unwrap();
        client.set_write_timeout(timeout).unwrap();
        read_request_head(&mut client);
        // A client that hung up is ffmpeg's to report, not the server's.
        let _ = if answered < refusals {
            client.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
        } else {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                wav.len()
            );
            client
                .write_all(head.as_bytes())
                .and_then(|()| client.write_all(&wav))
        };
        answered += 1;
    }
}

/// YT-9: YouTube answers 403 for a stream until its `available_at`,
/// and libmpv before 0.42 opens it at once, through ffmpeg. A stream
/// refused twice (ffmpeg's first attempt and its immediate retry) must
/// load at the attempt that follows a second later. libmpv 0.42 opens
/// `http` with libcurl instead (its ytdl hook waits), so `lavf://` makes
/// every version take the ffmpeg path, which also keeps the hook's
/// yt-dlp fallback for `http` links out of the test.
#[test]
fn yt9_a_stream_refused_until_it_is_available_still_loads() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    // Test machines may have no sound device.
    player.set_property("ao", "null").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let stop = StopOnDrop(Arc::new(AtomicBool::new(false)));
    let server = {
        let stop = Arc::clone(&stop.0);
        std::thread::spawn(move || serve_after_refusals(listener, 2, stop))
    };

    player
        .load(&format!("lavf://http://{address}/stream.wav"), None)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let outcome = 'wait: loop {
        for event in player.poll() {
            match event {
                Event::Loaded(_) => break 'wait Ok(()),
                Event::Failed(_, failure) => break 'wait Err(format!("{failure:?}")),
                _ => {}
            }
        }
        if Instant::now() > deadline {
            break Err("no outcome within 20 seconds".to_owned());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    drop(player);
    drop(stop);
    server.join().unwrap();

    assert_eq!(outcome, Ok(()));
}

#[test]
fn a_paused_seek_moves_the_polled_position() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    player.set_property("ao", "null").unwrap();
    player.set_property("vo", "null").unwrap();
    // Audio-only and PiP read `time-pos` on a timer instead of observing it.
    player.set_pip_open(true).unwrap();
    player.load("av://lavfi:sine=duration=60", None).unwrap();
    player.set_paused(true).unwrap();

    let wait_for = |player: &mut Mpv, what: &str, done: &dyn Fn(&Mpv) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let _ = player.poll();
            if done(player) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{what} within 10 seconds: {:?}", player.status());
    };
    wait_for(&mut player, "no paused load", &|player| {
        player.has_loaded_file() && player.status().paused
    });

    player.seek_to(10.0, true).unwrap();
    wait_for(&mut player, "the paused seek was not reported", &|player| {
        (player.status().position - 10.0).abs() < 1.0
    });
    assert!(player.status().paused);
}

/// Run alone in a fresh test process; sample before reading the property again.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "local libmpv extraction-result memory measurement"]
fn ytdl_retention_probe() {
    let _turn = instance_turn();
    let player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    let stdout = "user-data/mpv/ytdl/json-subprocess-result/stdout";
    let json = format!(
        r#"{{"id":"fixture","description":"{}"}}"#,
        "x".repeat(4 << 20)
    );
    let bytes = json.len();
    player.set_property(stdout, &json).unwrap();
    drop(json);
    let taken = player.take_ytdl_json(player.load_id()).unwrap();
    assert_eq!(taken.len(), bytes);
    let start = std::time::Instant::now();
    let parsed: serde_json::Value = serde_json::from_str(&taken).unwrap();
    let parse_us = start.elapsed().as_micros();
    assert_eq!(parsed["id"], "fixture");
    drop((taken, parsed));
    let mem = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let retained_bytes = player.get_property(stdout).map_or(0, |s| s.len());
    for field in ["Rss:", "Pss:"] {
        println!("{}", mem.lines().find(|l| l.starts_with(field)).unwrap());
    }
    println!("stdout_bytes={bytes} retained_bytes={retained_bytes} parse_us={parse_us}");
}

#[test]
fn ytdl_result_is_consumed_once_and_only_for_its_load() {
    let _turn = instance_turn();
    let player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    let load = player.load_id();
    for json in [r#"{"id":"first"}"#, r#"{"id":"second"}"#] {
        player
            .set_property("user-data/mpv/ytdl/json-subprocess-result/stdout", json)
            .unwrap();
        assert!(
            player
                .take_ytdl_json(LoadId(load.0.wrapping_sub(1)))
                .is_none()
        );
        assert_eq!(player.take_ytdl_json(load).as_deref(), Some(json));
        assert!(player.take_ytdl_json(load).is_none());
    }
}

#[test]
fn stop_clears_ytdl_user_data_and_marks_idle() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    player.set_property("ao", "null").unwrap();
    player
        .set_property(
            "user-data/mpv/ytdl/json-subprocess-result/stdout",
            r#"{"id":"abc"}"#,
        )
        .unwrap();
    assert!(
        player
            .get_property("user-data/mpv/ytdl/json-subprocess-result")
            .is_some()
    );

    player.stop().unwrap();
    let mut reached_idle = false;
    for _ in 0..50 {
        if player.poll().contains(&Event::Idle) {
            reached_idle = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(reached_idle, "stop did not confirm Event::Idle");
    assert!(
        player
            .get_property("user-data/mpv/ytdl/json-subprocess-result")
            .is_none()
    );
    assert!(player.status().idle);
}

#[test]
fn immediate_load_then_stop_always_confirms_idle() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    player.set_property("ao", "null").unwrap();
    player.set_property("vo", "null").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let stop = StopOnDrop(Arc::new(AtomicBool::new(false)));
    let server = {
        let stop = Arc::clone(&stop.0);
        std::thread::spawn(move || serve_after_refusals(listener, 0, stop))
    };
    let url = format!("http://{address}/clip.wav");

    // Drain initial startup observations so `idle-active` starts observed
    // as `yes`, then rapidly `load` -> `stop` with zero delay. Even when
    // libmpv coalesces `idle-active` (`yes -> no -> yes`), `Event::Idle`
    // must still fire so the GL surface flushes `vo_libmpv`.
    for _ in 0..10 {
        let _ = player.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    for iteration in 0..20 {
        player.load(&url, None).unwrap();
        player.stop().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut confirmed = false;
        while Instant::now() < deadline {
            if player.poll().contains(&Event::Idle) {
                confirmed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            confirmed,
            "immediate load -> stop missed Event::Idle on iteration {iteration}"
        );
    }

    drop(player);
    drop(stop);
    server.join().unwrap();
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
#[ignore = "allocator/RSS measurement depends on the host glibc and memory environment"]
fn repeated_video_load_reload_stop_reclaims_rss_after_idle() {
    const CHILD_ENV: &str = "YOUTFAST_MPV_RSS_CHILD";
    // Run the RSS measurement in an isolated child process so allocations
    // and arenas from other tests in this binary cannot skew RssAnon.
    if std::env::var_os(CHILD_ENV).is_none() {
        let exe = std::env::current_exe().unwrap();
        let output = std::process::Command::new(exe)
            .args([
                "--exact",
                "tests::repeated_video_load_reload_stop_reclaims_rss_after_idle",
                "--nocapture",
                "--ignored",
            ])
            .env(CHILD_ENV, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated RSS child failed ({:?}):\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        return;
    }

    struct RemoveFileOnDrop(std::path::PathBuf);
    impl Drop for RemoveFileOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn rss_anon_kib() -> usize {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        status
            .lines()
            .find_map(|line| {
                line.strip_prefix("RssAnon:")
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|value| value.parse::<usize>().ok())
            })
            .expect("RssAnon present in /proc/self/status")
    }

    fn cached_bytes(player: &Mpv) -> u64 {
        player
            .get_property("demuxer-cache-state")
            .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
            .and_then(|state| state.get("total-bytes").and_then(serde_json::Value::as_u64))
            .unwrap_or(0)
    }

    // Write two ~45-50 MiB YUV4MPEG2 fixtures (1080p and 360p) under the
    // active target dir (unique per PID, removed on drop) using a single
    // reused frame buffer. Loading 1080p (3.11 MiB frames) then switching
    // to 360p (345 KiB frames, > 128 KiB threshold but < ratcheted 3.11 MiB
    // default) mirrors a resolution change and deterministically traps RSS
    // in glibc arenas when allocator tuning and trimming are absent.
    const TARGET_CACHED_BYTES: u64 = 40 * 1024 * 1024;
    fn write_y4m(path: &std::path::Path, width: usize, height: usize, frames: usize) {
        let header = format!("YUV4MPEG2 W{width} H{height} F30:1 Ip A1:1 C420jpeg\n");
        let frame_header = b"FRAME\n";
        let payload = width * height * 3 / 2;
        let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        file.write_all(header.as_bytes()).unwrap();
        let mut frame = vec![0u8; frame_header.len() + payload];
        frame[..frame_header.len()].copy_from_slice(frame_header);
        for (i, byte) in frame[frame_header.len()..].iter_mut().enumerate() {
            *byte = ((i & 0xFF) as u8) ^ 0x5A;
        }
        for _ in 0..frames {
            file.write_all(&frame).unwrap();
        }
        file.flush().unwrap();
    }

    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    let pid = std::process::id();
    let path_1080p = dir.join(format!("youtfast-mpv-rss-1080p-{pid}.y4m"));
    let path_360p = dir.join(format!("youtfast-mpv-rss-360p-{pid}.y4m"));
    let _cleanup_1080p = RemoveFileOnDrop(path_1080p.clone());
    let _cleanup_360p = RemoveFileOnDrop(path_360p.clone());
    write_y4m(&path_1080p, 1920, 1080, 16);
    write_y4m(&path_360p, 640, 360, 130);
    let str_1080p = path_1080p.to_str().unwrap().to_owned();
    let str_360p = path_360p.to_str().unwrap().to_owned();

    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    player.set_property("ao", "null").unwrap();
    player.set_property("vo", "null").unwrap();
    player.set_property("cache", "yes").unwrap();
    player.set_property("demuxer-readahead-secs", "60").unwrap();

    let wait_video_loaded = |player: &mut Mpv, expected_width: i64| {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut loaded = false;
        while Instant::now() < deadline {
            if player
                .poll()
                .iter()
                .any(|event| matches!(event, Event::Loaded(_)))
            {
                loaded = true;
            }
            if loaded && player.status().has_video && player.status().video_width == expected_width
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    };
    let wait_cached = |player: &mut Mpv| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let _ = player.poll();
            let bytes = cached_bytes(player);
            if bytes >= TARGET_CACHED_BYTES {
                return Some(bytes);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    };
    let wait_idle = |player: &mut Mpv| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if player.poll().contains(&Event::Idle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    };

    let baseline_rss_kib = rss_anon_kib();
    let mut active_rss = Vec::new();
    let mut idle_rss = Vec::new();
    for cycle in 0..4 {
        player.load(&str_1080p, Some(0.1)).unwrap();
        assert!(
            wait_video_loaded(&mut player, 1920),
            "cycle {cycle} 1080p load timed out"
        );
        assert!(
            wait_cached(&mut player).is_some(),
            "cycle {cycle} 1080p cache did not reach {TARGET_CACHED_BYTES} bytes"
        );
        player.reload(&str_360p, Some(0.1), true).unwrap();
        assert!(
            wait_video_loaded(&mut player, 640),
            "cycle {cycle} 360p reload timed out"
        );
        let buffered = wait_cached(&mut player).unwrap_or_else(|| {
            panic!(
                "cycle {cycle} 360p demuxer cache did not reach {} bytes (got {})",
                TARGET_CACHED_BYTES,
                cached_bytes(&player)
            )
        });
        assert!(buffered >= TARGET_CACHED_BYTES);
        active_rss.push(rss_anon_kib());

        player.stop().unwrap();
        assert!(
            wait_idle(&mut player),
            "cycle {cycle} stop timed out before confirming idle"
        );
        idle_rss.push(rss_anon_kib());
    }

    drop(player);

    for cycle in 0..4 {
        let surge = active_rss[cycle].saturating_sub(baseline_rss_kib);
        assert!(
            surge >= 30 * 1024,
            "cycle {cycle} did not fault buffered video into RssAnon: baseline={baseline_rss_kib} KiB active={active_rss:?} idle={idle_rss:?}"
        );
        assert!(
            idle_rss[cycle] <= baseline_rss_kib + 4 * 1024,
            "cycle {cycle} retained too much RssAnon after idle: baseline={baseline_rss_kib} KiB active={active_rss:?} idle={idle_rss:?}"
        );
    }

    let first_idle = idle_rss[0];
    let last_idle = *idle_rss.last().unwrap();
    assert!(
        last_idle <= first_idle + 2 * 1024,
        "idle RssAnon climbed across video load/reload/stop cycles: baseline={baseline_rss_kib} KiB active={active_rss:?} idle={idle_rss:?}"
    );
}

#[test]
fn a_quick_load_is_tried_once_more_by_every_route() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    assert!(!player.retry_thoroughly().unwrap(), "nothing was loaded");
    player.load("memory://synthetic", Some(3.0)).unwrap();
    let first = player.load_id();
    assert!(player.retry_thoroughly().unwrap());
    assert_ne!(player.load_id(), first);
    assert!(!player.retry_thoroughly().unwrap(), "only once");
    player.set_cookies_from_browser(Some("synthetic-browser".into()));
    player
        .load_with_browser_session("memory://synthetic", None, true)
        .unwrap();
    assert!(!player.retry_thoroughly().unwrap(), "signed in has all routes");
}

/// Whatever loads or asks to play while the player is held stays paused in mpv itself.
#[test]
fn a_held_player_never_plays_and_does_what_was_asked_last_afterwards() {
    let _turn = instance_turn();
    let mut player = Mpv::new(&egui::Context::default(), 1080, 0.0, Vec::new()).unwrap();
    let paused = |player: &Mpv| player.get_flag(c"pause") == Some(true);
    assert!(!paused(&player));
    player.hold().unwrap();
    assert!(paused(&player) && player.held() && !player.wants_pause());
    player
        .load("https://localhost.invalid/video", None)
        .unwrap();
    assert!(paused(&player), "a load");
    player
        .reload("https://localhost.invalid/video", Some(5.0), false)
        .unwrap();
    assert!(paused(&player), "a reload");
    let spec = DirectLoad {
        primary_url: "/nowhere.mp4",
        audio_url: None,
        user_agent: None,
        sub_files: &[],
        start: None,
        paused: false,
    };
    player.load_direct(&spec).unwrap();
    assert!(paused(&player), "a file");
    player.set_paused(false).unwrap();
    player.frame_step(true).unwrap();
    assert!(paused(&player), "a press on play");
    player.stop().unwrap();
    player.let_go().unwrap();
    assert!(!paused(&player) && !player.held());
    player.hold().unwrap();
    player.set_paused(true).unwrap();
    player.let_go().unwrap();
    assert!(paused(&player), "asked to stay paused meanwhile");
}
