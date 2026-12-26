//! The login session around the app: whether the screen is locked, and keeping the screen on while a video plays.
//!
//! Both run on threads of their own, so a slow bus never holds a frame. Without logind (a test, another system) the
//! screen counts as unlocked and nothing else changes.

use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

const LOGIN: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SEAT: &str = "org.freedesktop.login1.Seat";
const SESSION: &str = "org.freedesktop.login1.Session";
const SAVER: &str = "org.freedesktop.ScreenSaver";

pub struct Session {
    locked: Arc<AtomicBool>,
    awake: Sender<bool>,
    asked: bool,
}

impl Session {
    /// `wake` is called when the screen locks or unlocks.
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let locked = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(wake);
        let (seen, waker) = (locked.clone(), wake.clone());
        spawn("session lock", move || {
            if let Err(error) = watch(&seen, &*waker) {
                log::info!("the screen lock is not watched: {error}");
            }
        });
        if let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
            let seen = locked.clone();
            spawn("lock marker", move || {
                if let Err(error) = watch_marker(&folder, || this_session(&folder), &seen, &*wake) {
                    log::info!("the lock screen's marker is not watched: {error}");
                }
            });
        }
        let (awake, asked) = channel();
        spawn("keep awake", move || keep_awake(&asked));
        Self {
            locked,
            awake,
            asked: false,
        }
    }

    pub fn locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }

    /// The user touched the window, so no lock screen covers it, whatever was announced.
    pub fn touched(&self) {
        self.locked.store(false, Ordering::Relaxed);
    }

    /// Keeps the screen on from now on, or no longer.
    pub fn keep_awake(&mut self, on: bool) {
        if self.asked != on {
            self.asked = on;
            // The thread is gone only when the process ends.
            let _ = self.awake.send(on);
        }
    }
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(run) {
        log::warn!("could not start the {name} thread: {error}");
    }
}

fn watch(locked: &AtomicBool, wake: &impl Fn()) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let manager = Proxy::new(&bus, LOGIN, "/org/freedesktop/login1", MANAGER)?;
    // The user's session on the screen, also when the app was started by the user's systemd.
    let path: OwnedObjectPath = manager.call("GetSession", &("auto",))?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(LOGIN)?
        .path(path.as_ref())?
        .interface(SESSION)?
        .build();
    let signals = MessageIterator::for_match_rule(rule, &bus, None)?;
    let session = Proxy::new(&bus, LOGIN, &path, SESSION)?;
    if session.get_property::<bool>("LockedHint").unwrap_or(false) {
        locked.store(true, Ordering::Relaxed);
        wake();
    }
    for signal in signals {
        let signal = signal?;
        let header = signal.header();
        let Some(now) = lock_change(header.member().map(|name| name.as_str())) else {
            continue;
        };
        if locked.swap(now, Ordering::Relaxed) != now {
            wake();
        }
    }
    Ok(())
}

/// Follows the file COSMIC's lock screen keeps while it is up. After the passcode it removes the file and opens the
/// desktop but asks logind for nothing, so no `Unlock` signal comes: only this tells that the screen is free again.
/// `session` says which session is on the screen now.
fn watch_marker(
    folder: &Path,
    session: impl Fn() -> Option<String>,
    locked: &AtomicBool,
    wake: &impl Fn(),
) -> std::io::Result<()> {
    use rustix::fs::inotify;
    let events = inotify::init(inotify::CreateFlags::CLOEXEC)?;
    inotify::add_watch(
        &events,
        folder,
        inotify::WatchFlags::CREATE | inotify::WatchFlags::DELETE,
    )?;
    let set = |now: bool| {
        if locked.swap(now, Ordering::Relaxed) != now {
            wake();
        }
    };
    if has_marker(folder, &session) {
        set(true);
    }
    let mut buffer = [std::mem::MaybeUninit::uninit(); 4096];
    let mut reader = inotify::Reader::new(events, &mut buffer);
    loop {
        let event = reader.next()?;
        let name = event.file_name().map(|name| name.to_bytes());
        if name.is_some_and(is_marker)
            || event.events().contains(inotify::ReadFlags::QUEUE_OVERFLOW)
        {
            set(has_marker(folder, &session));
        }
    }
}

/// Whether the lock screen of this session is up. A session that ended while it was locked leaves its file behind, so
/// the others do not count. When nobody can tell which session this is, any file does.
fn has_marker(folder: &Path, session: impl Fn() -> Option<String>) -> bool {
    let Ok(files) = std::fs::read_dir(folder) else {
        return false;
    };
    let markers: Vec<_> = files
        .flatten()
        .map(|file| file.file_name())
        .filter(|name| is_marker(name.as_bytes()))
        .collect();
    !markers.is_empty()
        && session().is_none_or(|id| {
            let own = format!("cosmic-greeter-{id}.lock");
            markers.iter().any(|name| name.as_bytes() == own.as_bytes())
        })
}

/// `cosmic-greeter-<session>.lock`
fn is_marker(name: &[u8]) -> bool {
    name.starts_with(b"cosmic-greeter-") && name.ends_with(b".lock")
}

/// The number of the session on the screen when it is this user's (the owner of `folder`), otherwise of the one this
/// app belongs to.
fn this_session(folder: &Path) -> Option<String> {
    let user = std::fs::metadata(folder).ok()?.uid();
    on_screen(user)
        .inspect_err(|error| log::debug!("logind does not name the session: {error}"))
        .ok()
        .flatten()
        .or_else(|| std::env::var("XDG_SESSION_ID").ok())
        .filter(|id| !id.is_empty())
}

fn on_screen(user: u32) -> zbus::Result<Option<String>> {
    let bus = Connection::system()?;
    let seat = Proxy::new(&bus, LOGIN, "/org/freedesktop/login1/seat/seat0", SEAT)?;
    if let Ok((id, path)) = seat.get_property::<(String, OwnedObjectPath)>("ActiveSession")
        && !id.is_empty()
        && Proxy::new(&bus, LOGIN, &path, SESSION)?
            .get_property::<(u32, OwnedObjectPath)>("User")
            .is_ok_and(|(owner, _)| owner == user)
    {
        return Ok(Some(id));
    }
    let manager = Proxy::new(&bus, LOGIN, "/org/freedesktop/login1", MANAGER)?;
    let path: OwnedObjectPath = manager.call("GetSession", &("auto",))?;
    Proxy::new(&bus, LOGIN, &path, SESSION)?
        .get_property("Id")
        .map(Some)
}

/// What a signal of the session says about the lock.
fn lock_change(signal: Option<&str>) -> Option<bool> {
    match signal? {
        "Lock" => Some(true),
        "Unlock" => Some(false),
        _ => None,
    }
}

/// Holds logind's idle lock, which stops the system from suspending, and the desktop's own (`org.freedesktop.
/// ScreenSaver`): `cosmic-idle`, which turns the screen off, asks only that one.
fn keep_awake(asked: &Receiver<bool>) {
    let mut held: Option<(Option<OwnedFd>, Option<Saver>)> = None;
    for on in asked {
        if !on {
            if let Some((_, Some(saver))) = held.take()
                && let Err(error) = saver.release()
            {
                log::debug!("the screen saver was not released: {error}");
            }
        } else if held.is_none() {
            let idle = idle_lock()
                .inspect_err(|error| log::info!("no idle lock from logind: {error}"))
                .ok();
            let saver = Saver::hold()
                .inspect_err(|error| log::info!("no idle lock from the desktop: {error}"))
                .ok();
            held = Some((idle, saver));
        }
    }
}

fn idle_lock() -> zbus::Result<OwnedFd> {
    let bus = Connection::system()?;
    Proxy::new(&bus, LOGIN, "/org/freedesktop/login1", MANAGER)?
        .call("Inhibit", &("idle", "YouTFast", "A video plays", "block"))
}

struct Saver {
    /// The desktop ends the lock when this connection closes, so a crash cannot leave the screen on.
    bus: Connection,
    cookie: u32,
}

impl Saver {
    fn hold() -> zbus::Result<Self> {
        let bus = Connection::session()?;
        let cookie = Self::proxy(&bus)?.call("Inhibit", &("YouTFast", "A video plays"))?;
        Ok(Self { bus, cookie })
    }

    fn release(self) -> zbus::Result<()> {
        Self::proxy(&self.bus)?.call("UnInhibit", &(self.cookie,))
    }

    fn proxy(bus: &Connection) -> zbus::Result<Proxy<'_>> {
        Proxy::new(bus, SAVER, "/org/freedesktop/ScreenSaver", SAVER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lock_signals_count() {
        assert_eq!(lock_change(Some("Lock")), Some(true));
        assert_eq!(lock_change(Some("Unlock")), Some(false));
        assert_eq!(lock_change(Some("PauseDevice")), None);
        assert_eq!(lock_change(None), None);
    }
    #[test]
    fn the_lock_screens_marker_says_when_the_passcode_opened_the_desktop() {
        let folder = std::env::temp_dir().join(format!("youtfast-marker-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let locked = Arc::new(AtomicBool::new(false));
        let (seen, watched) = (locked.clone(), folder.clone());
        let (woken, wakes) = channel();
        spawn("marker test", move || {
            let _ = watch_marker(&watched, || Some("1".into()), &seen, &|| {
                woken.send(()).unwrap()
            });
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        let wait = || {
            wakes
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        };
        let marker = folder.join("cosmic-greeter-1.lock");
        std::fs::write(folder.join("wayland-1.lock"), "").unwrap();
        std::fs::write(folder.join("cosmic-greeter-57.lock"), "").unwrap();
        std::fs::write(&marker, "").unwrap();
        wait();
        assert!(locked.load(Ordering::Relaxed));
        std::fs::remove_file(&marker).unwrap();
        wait();
        assert!(!locked.load(Ordering::Relaxed));
        assert!(wakes.try_recv().is_err(), "other files do not count");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_marker_left_by_an_ended_session_does_not_lock() {
        let folder = std::env::temp_dir().join(format!("youtfast-stale-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mark = |id| folder.join(format!("cosmic-greeter-{id}.lock"));
        let now = |id: &str| Some(id.to_owned());
        assert!(!has_marker(&folder, || None));
        std::fs::write(mark(1), "").unwrap();
        assert!(!has_marker(&folder, || now("57")), "left by session 1");
        assert!(!has_marker(&folder, || now("11")));
        assert!(has_marker(&folder, || now("1")));
        assert!(has_marker(&folder, || None), "nobody knows the session");
        std::fs::write(mark(57), "").unwrap();
        assert!(has_marker(&folder, || now("57")));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!has_marker(&folder, || now("57")));
    }

    #[test]
    fn a_touch_proves_the_screen_is_free() {
        let session = Session {
            locked: Arc::new(AtomicBool::new(true)),
            awake: channel().0,
            asked: false,
        };
        session.touched();
        assert!(!session.locked());
    }
}
