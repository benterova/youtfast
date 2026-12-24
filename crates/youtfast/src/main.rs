//! YouTFast: YouTube, native and fast.
// Release builds open no console window on Windows, like Spotifast and ZapFast.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "demo")]
mod demo;

use youtfast_appearance::theme;
use youtfast_desktop::{diagnostics, instance};

use std::sync::Arc;

#[cfg(feature = "demo")]
use clap::Parser;

#[cfg(not(feature = "demo"))]
mod cli;
#[cfg(not(feature = "demo"))]
use cli::Cli;

#[cfg(feature = "demo")]
#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
struct Cli {
    /// Synthetic, offline UI; never opens account stores or the running instance.
    #[cfg(feature = "demo")]
    #[arg(long)]
    demo: bool,
    #[cfg(feature = "demo")]
    #[arg(long, default_value = "home")]
    demo_view: String,
    #[cfg(feature = "demo")]
    #[arg(long, default_value = "en", value_parser = ["en", "pt-BR"])]
    demo_language: String,
    #[cfg(feature = "demo")]
    #[arg(long)]
    demo_light: bool,
    #[cfg(feature = "demo")]
    #[arg(long, default_value = "1280x800")]
    demo_size: String,
    #[cfg(feature = "demo")]
    #[arg(long, default_value = "16:9", value_parser = ["16:9", "4:3", "21:9", "9:16"])]
    demo_aspect: String,
    #[cfg(feature = "demo")]
    #[arg(long)]
    demo_maximized: bool,
    #[cfg(feature = "demo")]
    #[arg(long)]
    demo_capture: Option<std::path::PathBuf>,
    /// A YouTube link to open, or something to search for.
    open: Option<String>,
    /// Log debug categories (private data stays redacted).
    #[arg(long)]
    verbose: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[cfg_attr(feature = "demo", derive(clap::Subcommand))]
enum Command {
    /// Asks the running copy to list its palettes again (the Omarchy hook
    /// calls this). Does nothing when YouTFast is not running.
    ReloadThemes,
}

fn main() -> eframe::Result {
    youtfast_mpv::configure_allocator();
    let cli = Cli::parse();
    #[cfg(feature = "demo")]
    if cli.demo {
        return demo::run(&cli);
    }
    // A command-line action for the running copy never opens a window.
    if matches!(cli.command, Some(Command::ReloadThemes)) {
        instance::send("reload-themes");
        return Ok(());
    }
    let filter = if cli.verbose {
        "info,youtfast=debug,mpv=debug"
    } else {
        "warn,youtfast=info,mpv=warn"
    };

    let options = eframe::NativeOptions {
        // The window comes back where it was, but not full screen: that belongs to a video, and none is shown yet.
        window_builder: Some(Box::new(|window| window.with_fullscreen(false))),
        viewport: egui::ViewportBuilder::default()
            .with_title("YouTFast")
            .with_app_id("youtfast")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([480.0, 360.0])
            .with_icon(app_icon(128)),
        // The video is drawn by libmpv's OpenGL renderer, so OpenGL it is.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // One running copy: a later launch hands its link or search to the
    // window already open and exits.
    let request = cli
        .open
        .as_deref()
        .map(|text| format!("open {text}"))
        .unwrap_or_else(|| "show".to_owned());
    let guard = match instance::launch(&request) {
        instance::Launch::Only(guard) => guard,
        instance::Launch::Handed => {
            log::info!("another copy is running; handed the request to it");
            return Ok(());
        }
        instance::Launch::Declined => {
            log::info!("another copy is running but declined the request");
            return Ok(());
        }
    };
    // The installed fonts for other scripts are looked for while the window
    // and its OpenGL context are made.
    let fonts = theme::SystemFonts::find(saved_settings().unwrap_or_default().interface_font);
    // Only the owning instance opens the rotating log, avoiding writers from
    // short-lived launcher processes racing with log rotation.
    if diagnostics::init(filter).is_err() {
        eprintln!("could not start logging");
    }
    // The app holds the instance guard for the run; the creator closure is
    // dropped as soon as it returns, so it cannot keep it.
    let guard = Arc::new(guard);
    let open = cli.open;
    // eframe makes the app once its OpenGL painter works; an OpenGL error
    // after that (a lost context) is not a missing OpenGL 2.0.
    let created = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let creating = created.clone();
    let result = eframe::run_native(
        "YouTFast",
        options,
        Box::new(move |cc| {
            creating.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok(Box::new(youtfast_app::App::new(
                cc,
                open,
                guard,
                fonts,
                youtfast_ui::frame,
            )?))
        }),
    );
    if let Err(error) = &result
        && !created.load(std::sync::atomic::Ordering::Relaxed)
        && needs_opengl(error)
    {
        // A release build has no console on Windows, nor from the Dock on
        // macOS: without this the window just never appears.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("YouTFast")
            .set_description(youtfast_i18n::message(saved_language(), NEEDS_OPENGL))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    result
}

const NEEDS_OPENGL: &str = "YouTFast needs OpenGL 2.0 or newer to draw its window. Update the graphics driver; in a virtual machine, turn on 3D acceleration.";

/// Whether the window could not get the OpenGL it draws with: no driver
/// (a virtual machine without 3D acceleration offers Windows' OpenGL 1.1)
/// or no usable configuration.
fn needs_opengl(error: &eframe::Error) -> bool {
    matches!(
        error,
        eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..)
    )
}

/// The settings as saved, read without moving or writing them, for what is
/// needed before the app loads them: `None` when they cannot be read.
fn saved_settings() -> Option<youtfast_storage::settings::Settings> {
    youtfast_storage::paths::Dirs::locate()
        .and_then(|dirs| std::fs::read(dirs.settings()).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// The interface language for a message shown before any window: English
/// when the settings cannot be read.
fn saved_language() -> youtfast_i18n::Locale {
    saved_settings().unwrap_or_default().language
}

/// The same pre-rendered artwork used by the desktop package.
fn app_icon(size: u32) -> egui::IconData {
    let png: &[u8] = match size {
        24 => include_bytes!(concat!(env!("OUT_DIR"), "/icon-24.png")),
        128 => include_bytes!(concat!(env!("OUT_DIR"), "/icon-128.png")),
        _ => return egui::IconData::default(),
    };
    let Ok(image) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return egui::IconData::default();
    };
    egui::IconData {
        rgba: image.into_rgba8().into_raw(),
        width: size,
        height: size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use youtfast_core::privacy::{UNTRUSTED_CERTIFICATE, safe_error};
    use youtfast_desktop::diagnostics::redact_log;

    #[test]
    fn controlled_keyring_errors_keep_their_recovery_instructions() {
        for message in [
            "The system keyring is locked. Unlock it to stay signed in.",
            "The system keyring is unavailable, so the session cannot be kept.",
            "The system keyring did not respond.",
            "This session is too large for the Windows Credential Manager (2560 bytes), so it cannot be kept there.",
            "yt-dlp is not installed for Python, so the browser cannot be read.",
        ] {
            assert_eq!(safe_error(message), message);
            assert_eq!(safe_error(&safe_error(message)), message);
        }
        assert_eq!(
            safe_error("private-profile python-secretstorage synthetic-secret"),
            "Install python-secretstorage, unlock the desktop keyring, and retry browser sign-in."
        );
    }

    #[test]
    fn logs_and_user_errors_never_echo_external_activity_or_credentials() {
        let sensitive = "video123456 private-account browser:private-profile https://youtube.com/watch?v=video123456 Cookie: SAPISID=synthetic-secret imported-title";
        for target in [
            "mpv",
            "youtfast_youtube::innertube::client",
            "reqwest",
            "youtfast::backend",
            "youtfast::app::watch",
            "egui_extras::loaders::http_loader",
        ] {
            for level in [
                log::Level::Info,
                log::Level::Warn,
                log::Level::Debug,
                log::Level::Trace,
            ] {
                let message = format!("loading the details of {sensitive} failed");
                use log::Log;
                #[derive(Default)]
                struct Capture(std::sync::Mutex<Vec<String>>);
                impl Log for Capture {
                    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
                        true
                    }
                    fn log(&self, record: &log::Record<'_>) {
                        let message = record.args().to_string();
                        self.0.lock().unwrap().push(
                            redact_log(record, &message)
                                .map_or(message, |redacted| redacted.into_owned()),
                        );
                    }
                    fn flush(&self) {}
                }
                let capture = Capture::default();
                capture.log(
                    &log::Record::builder()
                        .target(target)
                        .level(level)
                        .args(format_args!("{message}"))
                        .build(),
                );
                let redacted = capture.0.lock().unwrap()[0].clone();
                for secret in sensitive.split_whitespace() {
                    assert!(!redacted.contains(secret));
                }
                assert!(!redacted.is_empty());
            }
        }
        let controlled = redact_log(
            &log::Record::builder().target("youtfast::backend").build(),
            "could not save the library: synthetic-secret",
        )
        .unwrap();
        assert_eq!(controlled, "could not save the library");
        let error = safe_error(sensitive);
        assert!(error.contains("Sign in again"));
        assert!(
            !error.contains("synthetic-secret")
                && !error.contains("private-profile")
                && !error.contains("https://")
        );
    }

    #[test]
    fn startup_and_certificate_messages_are_kept_and_translated() {
        assert_eq!(safe_error(UNTRUSTED_CERTIFICATE), UNTRUSTED_CERTIFICATE);
        // The InnerTube client's message for a reqwest error, causes included.
        assert_eq!(
            safe_error(
                "http error: error sending request for url (https://www.youtube.com/youtubei/v1/search?prettyPrint=false): client error (Connect): invalid peer certificate: UnknownIssuer"
            ),
            UNTRUSTED_CERTIFICATE
        );
        for message in [UNTRUSTED_CERTIFICATE, NEEDS_OPENGL] {
            for locale in youtfast_i18n::Locale::ALL {
                let translated = youtfast_i18n::message(*locale, message);
                assert_eq!(
                    translated == message,
                    *locale == youtfast_i18n::Locale::English,
                    "{locale:?}"
                );
            }
        }
    }

    #[test]
    fn only_a_missing_opengl_explains_itself_at_startup() {
        assert!(needs_opengl(&eframe::Error::OpenGL(
            eframe::egui_glow::PainterError::from("egui_glow requires opengl 2.0+. ".to_owned())
        )));
        assert!(!needs_opengl(&eframe::Error::AppCreation(
            "could not safely load the settings".into()
        )));
    }

    #[test]
    fn the_icon_renders_at_both_sizes() {
        for size in [24, 128] {
            let icon = app_icon(size);
            assert_eq!(icon.rgba.len(), (size * size * 4) as usize);
            // The middle is the mark or the disc, never see-through.
            let middle = ((size / 2 * size + size / 2) * 4 + 3) as usize;
            assert_eq!(icon.rgba[middle], 255);
        }
    }
}
