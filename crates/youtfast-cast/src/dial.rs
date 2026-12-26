//! Local DIAL discovery and app lifecycle. Discovery only performs reads.
//! Samsung also advertises AirPlay when SSDP is filtered; that is a discovery
//! hint, never permission to send media through AirPlay or to launch an app.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent};
use quick_xml::events::Event;
use reqwest::{Client, Method};
use url::Url;

use super::{Device, Error, Protocol, local_address};

const ORIGIN: &str = "https://www.youtube.com";
const LIMIT: usize = 64 * 1024;

pub(super) fn valid_endpoint(endpoint: &Url, host: IpAddr) -> bool {
    local_address(host)
        && endpoint.scheme() == "http"
        && endpoint
            .host_str()
            .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
            == Some(host)
        && endpoint.username().is_empty()
        && endpoint.password().is_none()
        && endpoint.query().is_none()
        && endpoint.fragment().is_none()
        && endpoint.path().ends_with("/YouTube")
}

static HTTP: std::sync::LazyLock<Option<Client>> = std::sync::LazyLock::new(|| {
    reqwest::ClientBuilder::new()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(4))
        .build()
        .ok()
});

fn client() -> Result<Client, Error> {
    HTTP.clone().ok_or(Error::Unavailable)
}

async fn body(mut response: reqwest::Response) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Failed)? {
        if bytes.len() + chunk.len() > LIMIT {
            return Err(Error::InvalidResponse);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

struct AppInfo {
    state: String,
    screen: String,
    stop: Option<String>,
}

fn app_info(bytes: &[u8]) -> Result<AppInfo, Error> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut tag = String::new();
    let mut name = String::new();
    let mut info = AppInfo {
        state: String::new(),
        screen: String::new(),
        stop: None,
    };
    loop {
        match reader.read_event().map_err(|_| Error::InvalidResponse)? {
            Event::Start(element) | Event::Empty(element) => {
                tag.clear();
                tag.push_str(element.local_name().as_ref());
                if tag == "link" {
                    let mut relation = None;
                    let mut href = None;
                    for attribute in element.attributes() {
                        let attribute = attribute.map_err(|_| Error::InvalidResponse)?;
                        let value = attribute
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| Error::InvalidResponse)?
                            .into_owned();
                        match attribute.key.as_ref() {
                            "rel" => relation = Some(value),
                            "href" => href = Some(value),
                            _ => {}
                        }
                    }
                    if relation.as_deref() == Some("run") {
                        info.stop = href;
                    }
                }
            }
            Event::Text(text) => {
                let text =
                    quick_xml::escape::unescape(&text).map_err(|_| Error::InvalidResponse)?;
                match tag.as_str() {
                    "name" => name = text.into_owned(),
                    "state" => info.state = text.into_owned(),
                    "screenId" => info.screen = text.into_owned(),
                    _ => {}
                }
            }
            Event::End(_) => tag.clear(),
            Event::Eof => break,
            _ => {}
        }
    }
    if name != "YouTube"
        || !matches!(info.state.as_str(), "running" | "stopped" | "hidden")
        || info.screen.len() > 1024
    {
        return Err(Error::NoYouTube);
    }
    Ok(info)
}

async fn info(client: &Client, endpoint: &Url, host: IpAddr) -> Result<AppInfo, Error> {
    if !valid_endpoint(endpoint, host) {
        return Err(Error::InvalidRequest);
    }
    status(client, endpoint).await
}

/// The app's status at an endpoint [`valid_endpoint`] already accepted.
async fn status(client: &Client, endpoint: &Url) -> Result<AppInfo, Error> {
    let response = client
        .get(endpoint.clone())
        .header("Origin", ORIGIN)
        .send()
        .await
        .map_err(|_| Error::NotReachable)?;
    if !response.status().is_success() {
        return Err(Error::NoYouTube);
    }
    app_info(&body(response).await?)
}

pub(super) async fn find(host: IpAddr) -> Result<Device, Error> {
    if !local_address(host) {
        return Err(Error::InvalidRequest);
    }
    let client = client()?;
    // Asking the TV itself returns its real DIAL address (LG, Roku and others
    // use their own ports), and a reply from the address asked passes
    // stateful firewalls that drop replies to a multicast search.
    let socket = bind(None).await?;
    for location in search(&socket, SocketAddr::new(host, 1900), Duration::from_secs(2))
        .await
        .into_iter()
        .filter(|(source, _)| *source == host)
        .map(|(_, location)| location)
    {
        if let Ok((endpoint, name)) = described(&client, host, location).await {
            return Ok(device(host, endpoint, name));
        }
    }
    for (port, path) in [
        (8080, "/ws/apps/YouTube"),
        (8008, "/apps/YouTube"),
        (8060, "/dial/YouTube"),
    ] {
        let endpoint = endpoint(host, port, path)?;
        if info(&client, &endpoint, host).await.is_ok() {
            return Ok(device(host, endpoint, None));
        }
    }
    Err(Error::NoYouTube)
}

/// A TV's name for the list, without control characters.
fn clean(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn device(host: IpAddr, endpoint: Url, name: Option<String>) -> Device {
    Device {
        host,
        name: name.unwrap_or_else(|| "YouTube on TV".into()),
        protocol: Protocol::YouTube { endpoint },
    }
}

/// Follows a device description to its DIAL application URL and the TV's name.
async fn described(
    client: &Client,
    host: IpAddr,
    location: Url,
) -> Result<(Url, Option<String>), Error> {
    let response = client
        .get(location)
        .send()
        .await
        .map_err(|_| Error::Failed)?;
    let base = response
        .headers()
        .get("Application-URL")
        .and_then(|h| h.to_str().ok())
        .ok_or(Error::NoYouTube)?;
    let endpoint = Url::parse(&format!("{}/YouTube", base.trim_end_matches('/')))
        .map_err(|_| Error::InvalidResponse)?;
    let name = body(response)
        .await
        .ok()
        .and_then(|description| friendly_name(&description));
    info(client, &endpoint, host).await?;
    Ok((endpoint, name))
}

fn friendly_name(description: &[u8]) -> Option<String> {
    let mut reader = quick_xml::Reader::from_reader(description);
    let mut name = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) if element.local_name().as_ref() == "friendlyName" => {
                name = Some(String::new());
            }
            Event::Text(text) => {
                if let Some(name) = &mut name {
                    name.push_str(&text);
                }
            }
            // An entity such as `&amp;` comes apart from the text around it.
            Event::GeneralRef(entity) => {
                if let Some(name) = &mut name {
                    name.push_str(&format!("&{};", &*entity));
                }
            }
            Event::End(_) if name.is_some() => {
                return clean(&quick_xml::escape::unescape(&name?).ok()?);
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

fn endpoint(host: IpAddr, port: u16, path: &str) -> Result<Url, Error> {
    let mut url = Url::parse("http://localhost").map_err(|_| Error::InvalidRequest)?;
    url.set_ip_host(host).map_err(|_| Error::InvalidRequest)?;
    url.set_port(Some(port))
        .map_err(|_| Error::InvalidRequest)?;
    url.set_path(path);
    Ok(url)
}

/// The screen of a YouTube app the TV already shows, so a send joins it
/// instead of closing what is on screen.
pub(super) async fn running_screen(endpoint: &Url, host: IpAddr) -> Result<Option<String>, Error> {
    let app = info(&client()?, endpoint, host).await?;
    Ok((app.state == "running" && !app.screen.is_empty()).then_some(app.screen))
}

pub(super) async fn launch(endpoint: &Url, host: IpAddr) -> Result<String, Error> {
    let client = client()?;
    if !valid_endpoint(endpoint, host) {
        return Err(Error::InvalidRequest);
    }
    launch_at(&client, endpoint).await
}

/// [`launch`] at an endpoint [`valid_endpoint`] already accepted.
async fn launch_at(client: &Client, endpoint: &Url) -> Result<String, Error> {
    let app = status(client, endpoint).await?;
    // A previous remote can leave a queued video behind the TV's login screen.
    // Start a fresh receiver before creating our Lounge session. DIAL makes the
    // stop link optional: without one, the launch below reaches the running app.
    if app.state != "stopped" && app.stop.is_some() {
        stop_at(client, endpoint).await?;
        let mut stopped = false;
        for _ in 0..10 {
            if status(client, endpoint).await?.state == "stopped" {
                stopped = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        if !stopped {
            return Err(Error::Unconfirmed);
        }
    }
    let response = client
        .post(endpoint.clone())
        .header("Origin", ORIGIN)
        .header("Content-Type", "text/plain; charset=utf-8")
        // Samsung rejects an empty launch without an explicit length (411).
        .header("Content-Length", "0")
        .body("")
        .send()
        .await
        .map_err(|_| Error::Failed)?;
    #[cfg(test)]
    eprintln!("DIAL launch status: {}", response.status().as_u16());
    if !response.status().is_success() {
        return Err(Error::Failed);
    }
    // Starting a TV app can take considerably longer than a Cast receiver.
    for _ in 0..30 {
        if let Ok(app) = status(client, endpoint).await
            && !app.screen.is_empty()
        {
            return Ok(app.screen);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(Error::NotOpened)
}

pub(super) async fn stop(endpoint: &Url, host: IpAddr) -> Result<(), Error> {
    let client = client()?;
    if !valid_endpoint(endpoint, host) {
        return Err(Error::InvalidRequest);
    }
    stop_at(&client, endpoint).await
}

/// [`stop`] at an endpoint [`valid_endpoint`] already accepted.
async fn stop_at(client: &Client, endpoint: &Url) -> Result<(), Error> {
    let app = status(client, endpoint).await?;
    if app.state == "stopped" {
        return Ok(());
    }
    let base = Url::parse(&format!("{}/", endpoint.as_str())).map_err(|_| Error::InvalidRequest)?;
    let target = base
        .join(app.stop.as_deref().ok_or(Error::Unsupported)?)
        .map_err(|_| Error::InvalidRequest)?;
    if target.origin() != endpoint.origin()
        || !target.path().starts_with(base.path())
        || target.query().is_some()
        || target.fragment().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
    {
        return Err(Error::InvalidResponse);
    }
    let response = client
        .request(Method::DELETE, target)
        .header("Origin", ORIGIN)
        .header("Content-Length", "0")
        .send()
        .await
        .map_err(|_| Error::Failed)?;
    if !response.status().is_success() {
        return Err(Error::Failed);
    }
    Ok(())
}

struct Mdns(ServiceDaemon);
impl Drop for Mdns {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

/// Searches the network and reports each TV as it answers. One TV can come
/// more than once, by different ways; see [`super::add_device`].
pub(super) async fn discover(found: impl Fn(Device)) -> Result<(), Error> {
    let client = client()?;
    let (hosts, mut hints) = tokio::sync::mpsc::channel(32);
    let (locations, mut descriptions) = tokio::sync::mpsc::channel(32);
    let mut searches = tokio::task::JoinSet::new();
    let announced = tokio::spawn(async move { mdns_hosts(&hosts).await });
    let _stop = Abort(announced.abort_handle());
    for socket in ssdp_sockets().await {
        let locations = locations.clone();
        searches.spawn(async move {
            search_each(&socket, SSDP, Duration::from_secs(4), |host, location| {
                let _ = locations.try_send((host, location));
            })
            .await;
        });
    }
    drop(locations);
    let mut seen = HashSet::new();
    let mut tasks: tokio::task::JoinSet<Result<Device, Error>> = tokio::task::JoinSet::new();
    let (mut mdns, mut ssdp) = (true, true);
    while mdns || ssdp || !tasks.is_empty() {
        tokio::select! {
            hint = hints.recv(), if mdns => match hint {
                Some(Hint::Cast(device)) => found(device),
                Some(Hint::AirPlay(host, name)) => {
                    tasks.spawn(async move {
                        find(host).await.map(|mut device| {
                            device.name = name;
                            device
                        })
                    });
                }
                None => mdns = false,
            },
            description = descriptions.recv(), if ssdp => match description {
                Some((host, location)) => {
                    if seen.len() < 32 && seen.insert(location.clone()) {
                        let client = client.clone();
                        tasks.spawn(async move {
                            let (endpoint, name) = described(&client, host, location).await?;
                            Ok(device(host, endpoint, name))
                        });
                    }
                }
                None => ssdp = false,
            },
            Some(result) = tasks.join_next() => {
                if let Ok(Ok(device)) = result {
                    found(device);
                }
            }
        }
    }
    // Without either way to search, an empty list would be a lie.
    announced.await.unwrap_or(Err(Error::Unavailable))
}

/// The same TV at another address: a new lease from the router, or a list from
/// before the TV moved to another network. A name two TVs share decides nothing.
pub(super) async fn locate(device: &Device) -> Option<Device> {
    let found = std::sync::Mutex::new(Vec::new());
    let add = |device: Device| {
        if let Ok(mut found) = found.lock() {
            found.push(device);
        }
    };
    #[cfg(test)]
    if let Some(devices) = super::place::found() {
        devices.into_iter().for_each(&add);
        return same(device, &found.into_inner().unwrap());
    }
    discover(add).await.ok()?;
    same(device, &found.into_inner().ok()?)
}

fn same(device: &Device, found: &[Device]) -> Option<Device> {
    let mut hosts = HashSet::new();
    let mut named = found.iter().filter(|other| {
        other.name == device.name
            && std::mem::discriminant(&other.protocol) == std::mem::discriminant(&device.protocol)
            && hosts.insert(other.host)
    });
    let other = named.next()?;
    (named.next().is_none() && other.host != device.host).then(|| other.clone())
}

struct Abort(tokio::task::AbortHandle);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

enum Hint {
    Cast(Device),
    /// Samsung and LG announce AirPlay, and may have a YouTube DIAL endpoint.
    AirPlay(IpAddr, String),
}

async fn mdns_hosts(hints: &tokio::sync::mpsc::Sender<Hint>) -> Result<(), Error> {
    let daemon = Mdns(ServiceDaemon::new().map_err(|_| Error::Unavailable)?);
    let airplay = daemon
        .0
        .browse("_airplay._tcp.local.")
        .map_err(|_| Error::Unavailable)?;
    let cast = daemon
        .0
        .browse("_googlecast._tcp.local.")
        .map_err(|_| Error::Unavailable)?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut seen = HashSet::new();
    loop {
        let (event, is_cast) = tokio::select! {
            event = tokio::time::timeout_at(deadline, cast.recv_async()) => (event, true),
            event = tokio::time::timeout_at(deadline, airplay.recv_async()) => (event, false),
        };
        let Ok(Ok(event)) = event else { break };
        let ServiceEvent::ServiceResolved(info) = event else {
            continue;
        };
        if is_cast
            && (info.get_port() != super::castv2::PORT
                || !shows_video(info.get_property_val_str("ca")))
        {
            continue;
        }
        let name = info
            .get_property_val_str("fn")
            .or_else(|| info.get_property_val_str("model"))
            .and_then(clean);
        for host in info.get_addresses_v4() {
            let host = IpAddr::V4(host);
            if !local_address(host) || seen.len() >= 64 || !seen.insert((host, is_cast)) {
                continue;
            }
            let hint = if is_cast {
                Hint::Cast(Device {
                    host,
                    name: name.clone().unwrap_or_else(|| "Google Cast".into()),
                    protocol: Protocol::GoogleCast,
                })
            } else {
                Hint::AirPlay(host, name.clone().unwrap_or_else(|| "YouTube on TV".into()))
            };
            if hints.send(hint).await.is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The first bit of a Cast device's capabilities is a screen. Speakers lack it;
/// a device that does not say is listed.
fn shows_video(capabilities: Option<&str>) -> bool {
    capabilities
        .and_then(|bits| bits.parse::<u64>().ok())
        .is_none_or(|bits| bits & 1 == 1)
}

const SSDP: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(239, 255, 255, 250)), 1900);

/// One socket per local IPv4 interface: with a VPN or container bridge the
/// default route may not be the TV's network.
async fn ssdp_sockets() -> Vec<tokio::net::UdpSocket> {
    let mut addresses: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) if !interface.is_loopback() && local_address(IpAddr::V4(ip)) => Some(ip),
            _ => None,
        })
        .collect();
    // Home networks first: container bridges (172.16/12) can outnumber them.
    addresses.sort_by_key(|ip| {
        (
            !ip.octets().starts_with(&[192, 168]),
            ip.octets()[0] != 10,
            *ip,
        )
    });
    addresses.dedup();
    addresses.truncate(16);
    let mut sockets = Vec::new();
    for address in addresses {
        if let Ok(socket) = bind(Some(address)).await {
            sockets.push(socket);
        }
    }
    if sockets.is_empty()
        && let Ok(socket) = bind(None).await
    {
        sockets.push(socket);
    }
    sockets
}

async fn bind(interface: Option<Ipv4Addr>) -> Result<tokio::net::UdpSocket, Error> {
    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )
    .map_err(|_| Error::Unavailable)?;
    let address = interface.unwrap_or(Ipv4Addr::UNSPECIFIED);
    if let Some(interface) = interface {
        socket
            .set_multicast_if_v4(&interface)
            .map_err(|_| Error::Unavailable)?;
    }
    socket
        .set_multicast_ttl_v4(2)
        .map_err(|_| Error::Unavailable)?;
    socket
        .set_nonblocking(true)
        .map_err(|_| Error::Unavailable)?;
    socket
        .bind(&SocketAddr::new(IpAddr::V4(address), 0).into())
        .map_err(|_| Error::Unavailable)?;
    tokio::net::UdpSocket::from_std(socket.into()).map_err(|_| Error::Unavailable)
}

/// Everything a search finds in `wait`.
async fn search(
    socket: &tokio::net::UdpSocket,
    target: SocketAddr,
    wait: Duration,
) -> Vec<(IpAddr, Url)> {
    let mut found = Vec::new();
    search_each(socket, target, wait, |host, location| {
        found.push((host, location));
    })
    .await;
    found
}

/// Sends the search three times, since one lost datagram would hide a TV.
async fn search_each(
    socket: &tokio::net::UdpSocket,
    target: SocketAddr,
    wait: Duration,
    mut each: impl FnMut(IpAddr, Url),
) {
    let message = format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: {target}\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:dial-multiscreen-org:service:dial:1\r\n\r\n"
    );
    let start = tokio::time::Instant::now();
    let deadline = start + wait;
    let resend = [
        Duration::ZERO,
        Duration::from_millis(400),
        Duration::from_millis(1000),
    ];
    let mut sent = 0;
    let mut buffer = [0; 16 * 1024];
    let mut found = HashSet::new();
    loop {
        if sent < resend.len() && tokio::time::Instant::now() >= start + resend[sent] {
            let _ = socket.send_to(message.as_bytes(), target).await;
            sent += 1;
        }
        let until = resend
            .get(sent)
            .map_or(deadline, |delay| (start + *delay).min(deadline));
        match tokio::time::timeout_at(until, socket.recv_from(&mut buffer)).await {
            Ok(Ok((length, source))) => {
                if local_address(source.ip()) && found.len() < 32 {
                    for location in locations(&buffer[..length], source.ip()) {
                        if found.insert(location.clone()) {
                            each(source.ip(), location);
                        }
                    }
                }
            }
            Ok(Err(_)) if sent >= resend.len() => break,
            Ok(Err(_)) => {}
            Err(_) if tokio::time::Instant::now() >= deadline => break,
            Err(_) => {}
        }
    }
}

/// Description URLs of a search reply, only on the replying address.
fn locations(reply: &[u8], source: IpAddr) -> Vec<Url> {
    String::from_utf8_lossy(reply)
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            if !key.eq_ignore_ascii_case("location") {
                return None;
            }
            let location = Url::parse(value.trim()).ok()?;
            (location.scheme() == "http"
                && location.host_str().and_then(|h| h.parse::<IpAddr>().ok()) == Some(source)
                && location.username().is_empty()
                && location.password().is_none()
                && location.query().is_none()
                && location.fragment().is_none())
            .then_some(location)
        })
        .collect()
}

#[cfg(test)]
mod tests;
