//! From a tap on a TV to the video on it. Each step has its own time limit and
//! a way on when the TV does not answer: a TV can be waking up, have a new
//! address, list a YouTube app that is gone, or close it meanwhile.

use std::cell::Cell;
use std::time::{Duration, Instant};

use youtfast_youtube::backoff::RequestGate;

use super::{Connected, Device, Error, Protocol, castv2, dial, lounge};

/// The whole way. A TV that is known to be opening YouTube may use all of it;
/// one that does not answer at all is given up sooner.
const DEADLINE: Duration = Duration::from_secs(30);
/// For a TV that does not answer to wake up, or be found at another address.
const REACH: Duration = Duration::from_secs(8);
/// For the next video on the TV in use, before connecting anew.
const REUSE: Duration = Duration::from_secs(6);

/// What is being waited for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The TV itself.
    Reaching,
    /// It did not answer: it may be waking up or have a new address.
    Searching,
    /// The YouTube app on the TV.
    Opening,
    /// YouTube's servers, which pass the video on to the TV.
    Joining,
}

/// Notes a stage in the local log: fixed words and a time, never a name, an
/// address or an identifier. `diagnostics::controlled` knows these words.
pub(super) fn note(what: &'static str, since: Instant) {
    log::info!("cast: {what} after {} ms", since.elapsed().as_millis());
}

pub(super) struct Start<'a> {
    pub videos: &'a [String],
    pub seconds: u32,
    /// Do not go on with the connection there is.
    pub fresh: bool,
    pub gate: &'a RequestGate,
    pub step: &'a dyn Fn(Step),
}

/// Connects to the TV and plays the videos there. `device` gets the address
/// the TV was found at.
pub(super) async fn start(
    device: &mut Device,
    connected: &mut Connected,
    start: Start<'_>,
) -> Result<(), Error> {
    let since = Instant::now();
    let now = Cell::new(Step::Reaching);
    let step = |step: Step| {
        if now.replace(step) != step {
            note(
                match step {
                    Step::Reaching => "reaching the TV",
                    Step::Searching => "searching for the TV again",
                    Step::Opening => "opening YouTube",
                    Step::Joining => "joining YouTube",
                },
                since,
            );
        }
        (start.step)(step);
    };
    step(Step::Reaching);
    let result = tokio::time::timeout(DEADLINE, run(device, connected, &start, &step))
        .await
        .unwrap_or(Err(match now.get() {
            Step::Reaching | Step::Searching => Error::NotReachable,
            Step::Opening => Error::NotOpened,
            Step::Joining => Error::Offline,
        }));
    note(
        match result {
            Ok(()) => "connected",
            Err(Error::NotReachable) => "TV not reachable",
            Err(Error::NotOpened | Error::NoYouTube) => "YouTube not opened",
            Err(Error::AppSilent) => "YouTube app silent",
            Err(Error::Offline) => "YouTube servers silent",
            Err(Error::NotLinked | Error::ConnectionExpired) => "screen refused",
            Err(_) => "start failed",
        },
        since,
    );
    result
}

async fn run(
    device: &mut Device,
    connected: &mut Connected,
    start: &Start<'_>,
    step: &dyn Fn(Step),
) -> Result<(), Error> {
    // The next video on the TV in use needs no new connection.
    if !start.fresh
        && !start.videos.is_empty()
        && let Ok(session) = super::session(connected, device)
        && session.healthy()
    {
        match tokio::time::timeout(REUSE, session.play(start.videos, start.seconds)).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(Error::YouTubePaused)) => return Err(Error::YouTubePaused),
            Ok(Err(_)) | Err(_) => {}
        }
    }
    *connected = None;
    let mut refused = 0;
    let session = loop {
        // A screen refused twice needs an app that asks YouTube for a new one.
        let screen = open(device, refused > 1, step).await?;
        step(Step::Joining);
        match lounge::Session::connect(&screen, start.gate).await {
            Ok(session) => break session,
            Err(Error::ConnectionExpired) if refused < 2 => {
                if matches!(device.protocol, Protocol::Linked { .. }) {
                    return Err(Error::NotLinked);
                }
                refused += 1;
            }
            Err(Error::ConnectionExpired) => return Err(Error::AppSilent),
            Err(error) => return Err(error),
        }
    };
    let (_, session) = connected.insert((device.clone(), session));
    // An app just opened may take a moment to join; what is sent before is lost.
    session.await_screen().await?;
    if start.videos.is_empty() {
        session.ask().await
    } else {
        session.play(start.videos, start.seconds).await?;
        // For the volume slider, which can wait.
        session.ask_soon();
        Ok(())
    }
}

/// The screen of the YouTube app on the TV, opened if need be.
async fn open(device: &mut Device, renew: bool, step: &dyn Fn(Step)) -> Result<String, Error> {
    match app(device, renew, step).await {
        Err(Error::NotReachable) => {}
        result => return result,
    }
    step(Step::Searching);
    *device = reach(device).await?;
    app(device, renew, step).await
}

async fn app(device: &Device, renew: bool, step: &dyn Fn(Step)) -> Result<String, Error> {
    match &device.protocol {
        Protocol::Linked { screen } => Ok(screen.clone()),
        Protocol::GoogleCast => {
            let opening = &|| step(Step::Opening);
            match castv2::open_youtube(device.host, renew, opening).await {
                // Many Cast TVs answer DIAL too.
                Err(Error::NoYouTube) => match dial::find(device.host).await?.protocol {
                    Protocol::YouTube { endpoint } => {
                        dial_app(&endpoint, device, renew, step).await
                    }
                    _ => Err(Error::NoYouTube),
                },
                result => result,
            }
        }
        Protocol::YouTube { endpoint } => dial_app(endpoint, device, renew, step).await,
    }
}

/// Joins a YouTube app already on screen, so the TV keeps what it shows;
/// otherwise (or when that screen refuses a session) launches it fresh.
async fn dial_app(
    endpoint: &url::Url,
    device: &Device,
    renew: bool,
    step: &dyn Fn(Step),
) -> Result<String, Error> {
    if let Some(screen) = dial::running_screen(endpoint, device.host).await?
        && !renew
    {
        return Ok(screen);
    }
    step(Step::Opening);
    dial::launch(endpoint, device.host).await
}

/// Waits for a TV that did not answer, and looks for it at other addresses and
/// for the other way to it.
async fn reach(device: &Device) -> Result<Device, Error> {
    if matches!(device.protocol, Protocol::Linked { .. }) {
        return Err(Error::NotReachable);
    }
    let pause = || tokio::time::sleep(Duration::from_millis(500));
    let wakes = async {
        loop {
            pause().await;
            let answers = match &device.protocol {
                Protocol::YouTube { endpoint } => {
                    dial::running_screen(endpoint, device.host).await.is_ok()
                }
                _ => castv2::answers(device.host).await,
            };
            if answers {
                return device.clone();
            }
        }
    };
    let moved = async {
        loop {
            if let Some(found) = dial::locate(device).await {
                return found;
            }
            pause().await;
        }
    };
    let other_way = async {
        if let Ok(found) = dial::find(device.host).await {
            // The better way first, if the TV is only waking up.
            tokio::time::sleep(Duration::from_secs(3)).await;
            return Device {
                name: device.name.clone(),
                ..found
            };
        }
        std::future::pending().await
    };
    tokio::time::timeout(REACH, async {
        tokio::select! {
            found = wakes => found,
            found = moved => found,
            found = other_way => found,
        }
    })
    .await
    .map_err(|_| Error::NotReachable)
}
