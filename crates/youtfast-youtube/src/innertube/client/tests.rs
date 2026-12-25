use super::*;

#[test]
fn one_load_spends_one_probe_authorization_across_client_clones() {
    let (rp, _proxy) = paused_client_with_local_proxy();
    rp.gate().elapse_pause();
    let user = rp.for_user_request();
    let child = user.public_client().clone();
    assert!(user.check_paused().is_ok());
    let first = child.begin_request().unwrap();
    assert!(first.is_probe());
    drop(first);
    assert_eq!(user.begin_request().err(), Some(Error::RateLimited));
    assert!(rp.for_user_request().begin_request().is_ok());
}

#[tokio::test]
async fn public_clients_and_fresh_sessions_share_the_pause_without_inheriting_cookies() {
    let (rp, proxy) = paused_client_with_local_proxy();
    *rp.cookie.write().unwrap() = Some("SAPISID=synthetic".into());
    *rp.visitor_data.write().unwrap() = Some("synthetic-visitor".into());
    let public = rp.public_client();
    let fresh = rp.fresh_session().unwrap();
    for client in [&public, &fresh] {
        assert!(client.cookie.read().unwrap().is_none());
        assert!(client.visitor_data.read().unwrap().is_none());
        assert_eq!(client.check_paused(), Err(Error::RateLimited));
    }
    assert_eq!(
        public
            .post_raw("search", &json!({"query":"synthetic"}), false, None)
            .await,
        Err(Error::RateLimited)
    );
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn an_open_circuit_prevents_recommendation_network_requests() {
    let (rp, proxy) = paused_client_with_local_proxy();
    // A recommendation would normally send an authenticated browse POST.
    *rp.cookie.write().unwrap() = Some("SAPISID=synthetic".into());
    assert_eq!(
        super::super::recommended(&rp).await.unwrap_err(),
        YOUTUBE_RATE_LIMITED
    );
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn an_open_circuit_prevents_rss_network_requests() {
    use crate::innertube::{RssCache, feed, rss};
    use youtfast_core::model::Channel;

    let (rp, proxy) = paused_client_with_local_proxy();
    let channel = Channel {
        id: "UCsynthetic".into(),
        ..Channel::default()
    };
    assert_eq!(
        rss::fetch(&rp, &channel.id).await.unwrap_err(),
        Error::RateLimited
    );
    assert_eq!(
        feed(&rp, vec![channel], false, &RssCache::default())
            .await
            .unwrap_err(),
        YOUTUBE_RATE_LIMITED
    );
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

fn paused_client_with_local_proxy() -> (Client, std::net::TcpListener) {
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let builder = reqwest::Client::builder()
        .timeout(Duration::from_millis(250))
        .proxy(reqwest::Proxy::all(format!("http://{}", proxy.local_addr().unwrap())).unwrap());
    let gate = RequestGate::default();
    gate.begin(RequestIntent::Background).unwrap().limited(None);
    (Client::with_gate(builder, gate).unwrap(), proxy)
}

async fn local_response(status: &str, headers: &str, body: &str) -> reqwest::Response {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let wire = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
        body.len()
    );
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        let _received = stream.read(&mut request).await.unwrap();
        stream.write_all(wire.as_bytes()).await.unwrap();
    });
    let response = super::super::http()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
        .get(format!("http://{addr}/"))
        .send()
        .await
        .unwrap();
    server.await.unwrap();
    response
}

#[tokio::test]
async fn innertube_http_429_sorry_redirect_and_bot_check_open_the_shared_circuit() {
    use crate::backoff::Status;
    use std::time::Instant;

    for (status, headers, body, delay) in [
        ("429 Too Many Requests", "Retry-After: 360\r\n", "", 360),
        (
            "302 Found",
            "Location: https://www.google.com/sorry/index?continue=synthetic\r\n",
            "",
            120,
        ),
        (
            "403 Forbidden",
            "",
            r#"{"error":{"message":"Sign in to confirm you're not a bot"}}"#,
            120,
        ),
        (
            "200 OK",
            "",
            r#"{"playabilityStatus":{"reason":"Sign in to confirm you're not a bot"}}"#,
            120,
        ),
    ] {
        let gate = RequestGate::default();
        let permit = gate.begin(RequestIntent::Background).unwrap();
        let response = local_response(status, headers, body).await;
        let before = Instant::now();
        assert_eq!(
            read_json(response, permit).await.unwrap_err(),
            Error::RateLimited
        );
        let Status::PausedUntil(until) = gate.status() else {
            panic!("circuit stayed closed")
        };
        assert!(until >= before + Duration::from_secs(delay));
    }
    let gate = RequestGate::default();
    let permit = gate.begin(RequestIntent::Background).unwrap();
    let response = local_response(
        "403 Forbidden",
        "",
        r#"{"error":{"message":"Invalid credentials"}}"#,
    )
    .await;
    assert!(super::super::is_signed_out(
        &read_json(response, permit).await.unwrap_err()
    ));
    assert_eq!(gate.status(), Status::Ready);
}

#[test]
fn retry_after_http_dates_use_the_supplied_wall_clock() {
    let now = "2015-10-21T07:20:00Z".parse().unwrap();
    assert_eq!(
        retry_after("Wed, 21 Oct 2015 07:28:00 GMT", now),
        Some(Duration::from_secs(480))
    );
    assert_eq!(
        retry_after("Wed, 21 Oct 2015 07:19:00 GMT", now),
        Some(Duration::ZERO)
    );
    assert_eq!(retry_after("invalid", now), None);
}

#[test]
fn sapisid_authorization_hashes_timestamp_secret_and_origin() {
    assert_eq!(
        sapisid_authorization("synthetic_sapisid", 1_700_000_000),
        "SAPISIDHASH 1700000000_81dcb38ee6356657bc05f8810e5d9260a2da2bfc"
    );
}

#[test]
fn extracts_sapisid_or_secure_3papisid() {
    assert_eq!(
        extract_sapisid("PREF=f6=400; SAPISID=abc/123; SID=xyz").as_deref(),
        Some("abc/123")
    );
    assert_eq!(
        extract_sapisid("PREF=f6=400; __Secure-3PAPISID=sec/456").as_deref(),
        Some("sec/456")
    );
    assert_eq!(extract_sapisid("PREF=f6=400"), None);
}

/// A connection that YouTube once answered on goes silent, as after the tablet's sleep.
#[tokio::test]
async fn a_question_lost_on_a_dead_connection_is_asked_again_on_a_new_one() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let opened = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = opened.clone();
    let server = tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
                // Every later question on this connection is read and never answered.
                while stream.read(&mut request).await.is_ok_and(|n| n > 0) {}
            });
        }
    });
    let builder = || super::super::http().no_proxy();
    let rp = Client::with_gate(builder(), RequestGate::default())
        .unwrap()
        .asking_again(builder())
        .unwrap();
    let url = format!("http://{addr}/");
    assert_eq!(rp.get_text(&url).await.unwrap(), "{}");
    let start = std::time::Instant::now();
    let answer = tokio::time::timeout(Duration::from_secs(12), rp.get_text(&url)).await;
    assert_eq!(answer.expect("an answer in time").unwrap(), "{}");
    assert!(start.elapsed() < FIRST_TRY + Duration::from_secs(2));
    assert_eq!(opened.load(Ordering::SeqCst), 2);
    server.abort();
}
