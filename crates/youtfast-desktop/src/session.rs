//! The login session around the app: whether the screen is locked, and keeping the screen on while a video plays.
//!
//! Both run on threads of their own, so a slow bus never holds a frame. Without logind (a test, another system) the
//! screen counts as unlocked and nothing else changes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

const LOGIN: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const SAVER: &str = "org.freedesktop.ScreenSaver";

pub struct Session {
    locked: Arc<AtomicBool>,
    awake: Sender<bool>,
    asked: bool,
}

impl Session {
    /// `wake` is called when the screen locks or unlocks.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let locked = Arc::new(AtomicBool::new(false));
        let seen = locked.clone();
        spawn("session lock", move || {
            if let Err(error) = watch(&seen, &wake) {
                log::info!("the screen lock is not watched: {error}");
            }
        });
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
}
