//! Local application diagnostics. Every record passes the privacy redactor
//! before reaching stderr or the bounded, owner-only log files.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 2 * 1024 * 1024;

pub fn init(filter: &str) -> Result<(), log::SetLoggerError> {
    let file = directories::ProjectDirs::from("", "", "youtfast").and_then(|dirs| {
        let state = dirs.state_dir().unwrap_or_else(|| dirs.data_local_dir());
        Rotating::open(state.join("logs"), MAX_BYTES).ok()
    });
    if file.is_none() {
        eprintln!("YouTFast could not open its local diagnostic log.");
    }
    let mut builder = logger(
        &std::env::var("RUST_LOG").unwrap_or_else(|_| filter.to_owned()),
        file,
    );
    builder.try_init()?;
    log::info!(
        "Starting youtfast {} on {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    Ok(())
}

/// What a log record may show: the message itself when the application
/// wrote it with a controlled text, a fixed category otherwise.
pub fn redact_log(
    record: &log::Record<'_>,
    message: &str,
) -> Option<std::borrow::Cow<'static, str>> {
    let startup = format!(
        "Starting youtfast {} on {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if record.target() == "youtfast" && message == startup {
        return None;
    }
    if record.target().starts_with("youtfast") && controlled(message) {
        return None;
    }
    let category = if record.target() == "mpv" {
        "mpv reported a playback diagnostic"
    } else if record.target().starts_with("youtfast") {
        [
            "could not save the library",
            "could not save the settings",
            "could not save the recommendation cache",
            "the backend has stopped",
            "loading comments failed",
            "search suggestions failed",
            "loading the rating",
            "loading the save menu",
            "loading the details",
            "loading Search failed: The request timed out",
            "loading Search failed: YouTube is limiting requests",
            "loading Search failed: no answer from the backend",
            "loading Search failed",
            "a request to YouTube failed; trying a new connection",
            "YouTube did not answer; trying a new connection",
            "loading",
            "rating",
            "saving",
            "the SponsorBlock lookup stopped",
            "the DeArrow lookup stopped",
            "DeArrow could not be reached",
            "DeArrow answered",
            "the desktop notification failed",
            "a seed's related videos failed",
            "a seed's lookup stopped",
            "the account has no recommendations",
            "the account's recommendations failed",
            "signed in",
            "sign-in failed",
            "renewing the session",
            "videos will play signed out",
            "could not start mpv",
            "the alerts check failed",
            "refused signed out",
            "opening video",
            "signed-in playback retry enabled",
            "quality set",
            "mpv",
            "reading browser cookies failed",
            "could not restrict",
            "the library file was unreadable",
            "the settings file was unreadable",
            "another copy is running",
            "no running copy answered",
            "could not reach the running copy",
            "could not start the video renderer",
            "could not make the video framebuffer",
            "video renderer left",
            "could not read yt-dlp's answer",
            "a feed task failed",
            "a shorts task failed",
            "update check failed",
            "update installation failed",
            "updated youtfast",
            "pending update helper failed",
            "relaunch helper failed",
            "device sync listener failed",
            "device sync failed",
        ]
        .into_iter()
        .find(|prefix| message.starts_with(prefix))
        .unwrap_or("application diagnostic (private detail omitted)")
    } else {
        "dependency diagnostic (private detail omitted)"
    };
    Some(std::borrow::Cow::Borrowed(category))
}

fn logger(filter: &str, file: Option<Rotating>) -> env_logger::Builder {
    let mut builder = env_logger::Builder::new();
    builder.parse_filters(filter);
    builder.target(env_logger::Target::Pipe(Box::new(Output { file })));
    builder.format(|out, record| {
        let raw = record.args().to_string();
        let message = redact_log(record, &raw).map_or(raw, |redacted| redacted.into_owned());
        writeln!(
            out,
            "[{} {} {}] {}",
            out.timestamp(),
            record.level(),
            if record.target().starts_with("youtfast") {
                "youtfast"
            } else if record.target() == "mpv" {
                "mpv"
            } else {
                "dependency"
            },
            message
        )
    });
    builder
}

struct Output {
    file: Option<Rotating>,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(bytes);
        if let Some(file) = &mut self.file
            && file.write_all(bytes).is_err()
        {
            self.file = None;
            eprintln!("YouTFast stopped writing its diagnostic log.");
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.file {
            let _ = file.flush();
        }
        Ok(())
    }
}

struct Rotating {
    path: PathBuf,
    file: Option<File>,
    length: u64,
    limit: u64,
}

fn regular(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            Err(io::Error::other("Non-regular diagnostic target"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn open_file(path: &Path) -> io::Result<File> {
    regular(path)?;
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

impl Rotating {
    fn open(dir: PathBuf, limit: u64) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let path = dir.join("youtfast.log");
        regular(&path)?;
        // Windows append handles lack the write access `set_len` needs, so an
        // oversized log is capped through its own handle before appending.
        if std::fs::metadata(&path).is_ok_and(|metadata| metadata.len() > limit) {
            OpenOptions::new().write(true).open(&path)?.set_len(limit)?;
        }
        let file = open_file(&path)?;
        let length = file.metadata()?.len().min(limit);
        Ok(Self {
            path,
            file: Some(file),
            length,
            limit,
        })
    }
}

impl Write for Rotating {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // The redactor produces short messages, including for external payloads.
        let bytes = &bytes[..bytes.len().min(self.limit as usize)];
        if self.length + bytes.len() as u64 > self.limit {
            let previous = self.path.with_extension("log.1");
            regular(&previous)?;
            // Close before renaming for Windows as well as Unix.
            drop(self.file.take());
            if previous.exists() {
                std::fs::remove_file(&previous)?;
            }
            std::fs::rename(&self.path, &previous)?;
            self.file = Some(open_file(&self.path)?);
            self.length = 0;
        }
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("Diagnostic output closed"))?
            .write_all(bytes)?;
        self.length += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("Diagnostic output closed"))?
            .flush()
    }
}

/// How a connection to a TV went: one of these texts and a time, nothing else.
fn cast(message: &str) -> bool {
    message
        .strip_prefix("cast: ")
        .and_then(|rest| rest.strip_suffix(" ms"))
        .and_then(|rest| rest.split_once(" after "))
        .is_some_and(|(what, time)| {
            (1..=9).contains(&time.len())
                && time.bytes().all(|digit| digit.is_ascii_digit())
                && [
                    "reaching the TV",
                    "searching for the TV again",
                    "opening YouTube",
                    "joining YouTube",
                    "connected",
                    "TV not reachable",
                    "YouTube not opened",
                    "YouTube app silent",
                    "YouTube servers silent",
                    "screen refused",
                    "start failed",
                    "connection lost",
                    "connection back",
                    "TV stopped",
                    "TV not stopped",
                    "YouTube is not open",
                ]
                .contains(&what)
        })
}

/// These exact codes are safe to preserve even under verbose logging. Never
/// accept a prefix: an appended dependency error could carry a signed URL.
pub fn controlled(message: &str) -> bool {
    cast(message)
        || matches!(
            message,
            "history: playback report failed"
                | "image: download failed"
                | "image: HTTP access denied"
                | "image: unavailable"
                | "image: rate limited"
                | "image: server error"
                | "image: response too large"
                | "image: invalid data"
                | "image: cache repaired"
                | "animation: cached"
                | "animation: streaming"
                | "animation: preview only"
                | "animation: invalid data"
                | "animation: memory budget reached"
                | "animation: worker unavailable"
                | "animation: decode budget reached"
                | "image: source refresh failed"
                | "image: source refreshed"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cast_stages_are_logged_only_as_fixed_words_and_a_time() {
        assert!(controlled("cast: connected after 940 ms"));
        for other in [
            "cast: connected",
            "cast: connected to 192.168.1.20 after 9 ms",
            "cast: Living room after 9 ms",
            "cast: connected after token ms",
            "cast: connected after 9 ms token",
        ] {
            assert!(!controlled(other), "{other}");
        }
    }

    #[test]
    fn logs_rotate_without_growing_past_the_two_file_budget() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .join("target")
            .join(format!("diagnostic-rotation-{}", std::process::id()));
        let mut log = Rotating::open(dir.clone(), 64).unwrap();
        for _ in 0..50 {
            log.write_all(b"controlled diagnostic\n").unwrap();
        }
        drop(log);
        assert!(std::fs::metadata(dir.join("youtfast.log")).unwrap().len() <= 64);
        assert!(std::fs::metadata(dir.join("youtfast.log.1")).unwrap().len() <= 64);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_oversized_existing_log_is_capped_and_still_appended() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .join("target")
            .join(format!("diagnostic-oversized-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("youtfast.log"), [b'x'; 200]).unwrap();
        let mut log = Rotating::open(dir.clone(), 64).unwrap();
        assert_eq!(log.length, 64);
        log.write_all(b"next\n").unwrap();
        drop(log);
        assert_eq!(std::fs::read(dir.join("youtfast.log")).unwrap(), b"next\n");
        assert_eq!(
            std::fs::metadata(dir.join("youtfast.log.1")).unwrap().len(),
            64
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn diagnostic_codes_never_accept_appended_private_data() {
        assert!(controlled("animation: streaming"));
        assert!(controlled("history: playback report failed"));
        assert!(!controlled(
            "history: playback report failed synthetic-private-url"
        ));
        assert!(!controlled(
            "animation: streaming https://example.invalid/signed?secret=x"
        ));
    }
    #[test]
    fn persisted_records_are_redacted_before_writing_and_owner_only() {
        use log::Log;
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .join("target")
            .join(format!("diagnostic-privacy-{}", std::process::id()));
        let file = Rotating::open(dir.clone(), 1024).unwrap();
        let logger = logger("trace", Some(file)).build();
        logger.log(
            &log::Record::builder()
                .target("youtfast::images")
                .level(log::Level::Warn)
                .args(format_args!("image: HTTP access denied"))
                .build(),
        );
        logger.log(
            &log::Record::builder()
                .target("https://private.invalid/signed?secret=synthetic")
                .level(log::Level::Warn)
                .args(format_args!("cookie=synthetic account=synthetic"))
                .build(),
        );
        logger.flush();
        drop(logger);
        let content = std::fs::read_to_string(dir.join("youtfast.log")).unwrap();
        assert!(content.contains("image: HTTP access denied"));
        for private in ["synthetic", "private.invalid", "cookie="] {
            assert!(!content.contains(private));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(dir.join("youtfast.log"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
