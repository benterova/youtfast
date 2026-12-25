use super::*;

#[test]
fn only_the_running_instance_link_can_stop_the_app() {
    let app = app_info(br#"<service><name>YouTube</name><state>running</state><link href="run" rel="run"/><link rel="help" href="help"/></service>"#).unwrap();
    assert_eq!(app.stop.as_deref(), Some("run"));
    let app = app_info(
        br#"<service><name>YouTube</name><state>running</state><link href="help"/></service>"#,
    )
    .unwrap();
    assert!(app.stop.is_none());
}

#[test]
fn dial_status_accepts_namespaces_and_never_treats_an_uninstalled_app_as_a_target() {
    let app = app_info(br#"<service xmlns="urn:dial-multiscreen-org:schemas:dial"><name>YouTube</name><state>running</state><link rel="run" href="run"/><additionalData><screenId>synthetic-screen</screenId></additionalData></service>"#).unwrap();
    assert_eq!(app.state, "running");
    assert_eq!(app.screen, "synthetic-screen");
    assert_eq!(app.stop.as_deref(), Some("run"));
    assert!(app_info(b"<service><name>Other</name><state>running</state></service>").is_err());
    assert!(
        app_info(b"<service><name>YouTube</name><state>installable</state></service>").is_err()
    );
    let app = app_info(b"<service><name>YouTube</name><state>stopped</state></service>").unwrap();
    assert!(app.screen.is_empty());
}

#[test]
fn endpoints_stay_on_the_selected_private_ip_without_credentials_or_redirects() {
    let host = "192.168.1.20".parse().unwrap();
    assert!(valid_endpoint(
        &Url::parse("http://192.168.1.20:8080/ws/apps/YouTube").unwrap(),
        host
    ));
    for url in [
        "http://example.com/apps/YouTube",
        "http://192.168.1.21/apps/YouTube",
        "http://synthetic@192.168.1.20/apps/YouTube",
        "http://192.168.1.20/apps/YouTube?token=synthetic",
        "file:///apps/YouTube",
    ] {
        assert!(!valid_endpoint(&Url::parse(url).unwrap(), host));
    }
    assert!(!valid_endpoint(
        &Url::parse("http://127.0.0.1/apps/YouTube").unwrap(),
        "127.0.0.1".parse().unwrap()
    ));
}

#[test]
fn search_replies_only_yield_plain_descriptions_on_the_replying_address() {
    let source: IpAddr = "192.168.1.20".parse().unwrap();
    let reply = b"HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nlocation: http://192.168.1.20:36866/description.xml\r\nST: urn:dial-multiscreen-org:service:dial:1\r\n\r\n";
    assert_eq!(
        locations(reply, source),
        [Url::parse("http://192.168.1.20:36866/description.xml").unwrap()]
    );
    for location in [
        "http://192.168.1.21:8060/dial/dd.xml",
        "https://192.168.1.20/description.xml",
        "http://synthetic@192.168.1.20/description.xml",
        "http://192.168.1.20/description.xml?token=synthetic",
    ] {
        let reply = format!("HTTP/1.1 200 OK\r\nLOCATION: {location}\r\n\r\n");
        assert!(locations(reply.as_bytes(), source).is_empty(), "{location}");
    }
}

#[test]
fn an_app_without_a_stop_link_is_still_a_target() {
    // DIAL makes the stop link optional; launch then skips the stop.
    let app = app_info(
            b"<service><name>YouTube</name><state>running</state><additionalData><screenId>synthetic</screenId></additionalData></service>",
        )
        .unwrap();
    assert!(app.stop.is_none());
    assert_eq!(app.screen, "synthetic");
}

use crate::fake_http::{Server, reply};

fn app_xml(state: &str, screen: &str, stop: Option<&str>) -> String {
    let link = stop
        .map(|href| format!(r#"<link rel="run" href="{href}"/>"#))
        .unwrap_or_default();
    format!(
        "<service><name>YouTube</name><state>{state}</state>{link}<additionalData><screenId>{screen}</screenId></additionalData></service>"
    )
}

fn app_endpoint(server: &Server) -> Url {
    Url::parse(&format!("{}/apps/YouTube", server.url)).unwrap()
}

/// `(method, path)` of each request the TV received.
fn calls(server: &Server) -> Vec<(String, String)> {
    server
        .requests()
        .into_iter()
        .map(|request| (request.method, request.path))
        .collect()
}

fn call(method: &str, path: &str) -> (String, String) {
    (method.to_owned(), path.to_owned())
}

#[tokio::test]
async fn launch_stops_a_running_app_and_returns_the_screen_of_the_fresh_one() {
    let server = Server::start(vec![
        reply(200, app_xml("running", "old-screen", Some("run"))),
        // `stop` reads the status again before following its link.
        reply(200, app_xml("running", "old-screen", Some("run"))),
        reply(200, ""),
        reply(200, app_xml("stopped", "", None)),
        reply(201, ""),
        reply(200, app_xml("running", "synthetic-screen", Some("run"))),
    ])
    .await;
    let screen = launch_at(&client().unwrap(), &app_endpoint(&server)).await;
    assert_eq!(screen, Ok("synthetic-screen".to_owned()));
    assert_eq!(
        calls(&server),
        [
            call("GET", "/apps/YouTube"),
            call("GET", "/apps/YouTube"),
            call("DELETE", "/apps/YouTube/run"),
            call("GET", "/apps/YouTube"),
            call("POST", "/apps/YouTube"),
            call("GET", "/apps/YouTube"),
        ]
    );
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .all(|request| request.header("Origin") == Some(ORIGIN))
    );
    for request in requests.iter().filter(|request| request.method != "GET") {
        assert_eq!(request.header("Content-Length"), Some("0"));
    }
}

#[tokio::test]
async fn launch_starts_a_stopped_app_without_stopping_it_first() {
    let server = Server::start(vec![
        reply(200, app_xml("stopped", "", Some("run"))),
        reply(201, ""),
        reply(200, app_xml("running", "synthetic-screen", Some("run"))),
    ])
    .await;
    let screen = launch_at(&client().unwrap(), &app_endpoint(&server)).await;
    assert_eq!(screen, Ok("synthetic-screen".to_owned()));
    assert_eq!(
        calls(&server),
        [
            call("GET", "/apps/YouTube"),
            call("POST", "/apps/YouTube"),
            call("GET", "/apps/YouTube"),
        ]
    );
}

#[tokio::test]
async fn launch_reaches_a_running_app_without_a_stop_link_directly() {
    let server = Server::start(vec![
        reply(200, app_xml("running", "", None)),
        reply(200, ""),
        reply(200, app_xml("running", "synthetic-screen", None)),
    ])
    .await;
    let screen = launch_at(&client().unwrap(), &app_endpoint(&server)).await;
    assert_eq!(screen, Ok("synthetic-screen".to_owned()));
    assert_eq!(
        calls(&server),
        [
            call("GET", "/apps/YouTube"),
            call("POST", "/apps/YouTube"),
            call("GET", "/apps/YouTube"),
        ]
    );
}

#[tokio::test]
async fn a_refused_launch_fails_without_waiting_for_a_screen() {
    let server = Server::start(vec![
        reply(200, app_xml("stopped", "", None)),
        reply(404, ""),
    ])
    .await;
    let screen = launch_at(&client().unwrap(), &app_endpoint(&server)).await;
    assert_eq!(screen, Err(Error::Failed));
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn stop_deletes_only_a_link_inside_the_app() {
    for href in [
        "http://127.0.0.2:9/apps/YouTube/run",
        "../Netflix/run",
        "run?instance=synthetic",
        "run#synthetic",
        "http://synthetic@{origin}/apps/YouTube/run",
    ] {
        let server = Server::start(vec![]).await;
        let origin = server.url.trim_start_matches("http://");
        let href = href.replace("{origin}", origin);
        server.push(reply(200, app_xml("running", "s", Some(&href))));
        let stopped = stop_at(&client().unwrap(), &app_endpoint(&server)).await;
        assert_eq!(stopped, Err(Error::InvalidResponse), "{href}");
        assert_eq!(calls(&server), [call("GET", "/apps/YouTube")], "{href}");
    }
}

#[tokio::test]
async fn stop_sends_nothing_to_a_stopped_app_and_needs_a_link_for_a_running_one() {
    let server = Server::start(vec![reply(200, app_xml("stopped", "", Some("run")))]).await;
    assert_eq!(
        stop_at(&client().unwrap(), &app_endpoint(&server)).await,
        Ok(())
    );
    assert_eq!(server.requests().len(), 1);

    let server = Server::start(vec![reply(200, app_xml("running", "s", None))]).await;
    assert_eq!(
        stop_at(&client().unwrap(), &app_endpoint(&server)).await,
        Err(Error::Unsupported)
    );
    assert_eq!(server.requests().len(), 1);

    let server = Server::start(vec![
        reply(200, app_xml("running", "s", Some("run"))),
        reply(403, ""),
    ])
    .await;
    assert_eq!(
        stop_at(&client().unwrap(), &app_endpoint(&server)).await,
        Err(Error::Failed)
    );
}

#[tokio::test]
async fn a_refused_or_oversized_status_is_not_a_youtube_app() {
    let server = Server::start(vec![reply(404, "")]).await;
    assert_eq!(
        status(&client().unwrap(), &app_endpoint(&server))
            .await
            .err(),
        Some(Error::NoYouTube)
    );
    let server = Server::start(vec![reply(200, vec![b' '; LIMIT + 1])]).await;
    assert_eq!(
        status(&client().unwrap(), &app_endpoint(&server))
            .await
            .err(),
        Some(Error::InvalidResponse)
    );
}

#[tokio::test]
async fn commands_for_a_tv_outside_the_private_network_send_nothing() {
    let server = Server::start(vec![]).await;
    let endpoint = app_endpoint(&server);
    let loopback: IpAddr = "127.0.0.1".parse().unwrap();
    let other: IpAddr = "192.168.1.20".parse().unwrap();
    for host in [loopback, other] {
        assert_eq!(launch(&endpoint, host).await, Err(Error::InvalidRequest));
        assert_eq!(stop(&endpoint, host).await, Err(Error::InvalidRequest));
        assert_eq!(
            running_screen(&endpoint, host).await,
            Err(Error::InvalidRequest)
        );
    }
    for host in ["127.0.0.1", "8.8.8.8"] {
        assert_eq!(
            find(host.parse().unwrap()).await.err(),
            Some(Error::InvalidRequest)
        );
    }
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn a_description_leads_only_to_an_app_on_the_described_tv() {
    let server = Server::start(vec![]).await;
    let base = server.url.clone();
    drop(server);
    // The description points at another address than the TV that sent it.
    let mut description = reply(200, "");
    description.extra = format!("Application-URL: {base}/apps/\r\n");
    let server = Server::start(vec![description, reply(200, "")]).await;
    let location = Url::parse(&format!("{}/description.xml", server.url)).unwrap();
    let tv: IpAddr = "192.168.1.20".parse().unwrap();
    assert_eq!(
        described(&client().unwrap(), tv, location.clone()).await,
        Err(Error::InvalidRequest)
    );
    assert_eq!(calls(&server), [call("GET", "/description.xml")]);
    // A description without an application URL names no app.
    assert_eq!(
        described(&client().unwrap(), tv, location).await,
        Err(Error::NoYouTube)
    );
}

#[tokio::test]
async fn a_search_is_sent_three_times_and_ignores_replies_from_outside_the_private_network() {
    let tv = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let target = tv.local_addr().unwrap();
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let answer = async {
        let mut queries = Vec::new();
        let mut buffer = [0; 2048];
        for _ in 0..3 {
            let (length, from) = tv.recv_from(&mut buffer).await.unwrap();
            queries.push(String::from_utf8_lossy(&buffer[..length]).into_owned());
            let reply = format!(
                "HTTP/1.1 200 OK\r\nLOCATION: http://{}/description.xml\r\n\r\n",
                target.ip()
            );
            tv.send_to(reply.as_bytes(), from).await.unwrap();
        }
        queries
    };
    let (found, queries) =
        tokio::join!(search(&socket, target, Duration::from_millis(1500)), answer);
    assert!(found.is_empty());
    assert_eq!(queries.len(), 3);
    for query in &queries {
        assert!(query.starts_with("M-SEARCH * HTTP/1.1\r\n"), "{query}");
        assert!(query.contains(&format!("HOST: {target}\r\n")), "{query}");
        assert!(
            query.contains("ST: urn:dial-multiscreen-org:service:dial:1\r\n"),
            "{query}"
        );
    }
}

#[tokio::test]
#[ignore = "manual authorized TV playback; set YOUTFAST_TEST_TV_IP"]
async fn live_youtube_dial_playback_and_controls() {
    let host: IpAddr = std::env::var("YOUTFAST_TEST_TV_IP")
        .unwrap()
        .parse()
        .unwrap();
    let found = std::sync::Mutex::new(Vec::new());
    discover(|device| found.lock().unwrap().push(device))
        .await
        .unwrap();
    eprintln!(
        "Discovery includes requested TV: {}",
        found
            .lock()
            .unwrap()
            .iter()
            .any(|device| device.host == host)
    );
    let device = find(host).await.unwrap();
    let Protocol::YouTube { endpoint } = device.protocol else {
        unreachable!()
    };
    let screen = launch(&endpoint, host).await.unwrap();
    let mut lounge = crate::lounge::Session::connect(
        &screen,
        &youtfast_youtube::backoff::RequestGate::default(),
    )
    .await
    .unwrap();
    lounge.play(&["jNQXAC9IVRw".into()], 0).await.unwrap();
    while !lounge.listen().await.unwrap().playing {}
    eprintln!("Requested video confirmed playing");
    lounge.control(super::super::Control::Pause).await.unwrap();
    eprintln!("Pause sent");
    lounge
        .control(super::super::Control::Forward)
        .await
        .unwrap();
    lounge.control(super::super::Control::Rewind).await.unwrap();
    eprintln!("Relative seeks sent");
    lounge
        .control(super::super::Control::VolumeDown)
        .await
        .unwrap();
    lounge
        .control(super::super::Control::VolumeUp)
        .await
        .unwrap();
    eprintln!("Volume controls sent and restored");
    lounge.control(super::super::Control::Play).await.unwrap();
    stop(&endpoint, host).await.unwrap();
    eprintln!("DIAL stop completed");
}

#[test]
fn speakers_are_not_listed_as_tvs_but_screens_and_unknown_devices_are() {
    assert!(shows_video(Some("4101")));
    assert!(shows_video(None));
    assert!(shows_video(Some("unreadable")));
    assert!(!shows_video(Some("2052")));
}

#[test]
fn a_description_names_the_tv_without_control_characters() {
    let named = |name: &str| {
        friendly_name(
            format!("<root><device><friendlyName>{name}</friendlyName></device></root>").as_bytes(),
        )
    };
    assert_eq!(
        named("Living\u{7}room &amp; TV").as_deref(),
        Some("Livingroom & TV")
    );
    assert_eq!(named(""), None);
    assert_eq!(friendly_name(b"<root><device>"), None);
}
