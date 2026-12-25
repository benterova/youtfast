import unittest
from pathlib import Path

import http_check

PUBLIC = """
pub fn client(timeout: Duration, read: Duration, redirects: Policy) -> Option<Client> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions().ok()?
        .with_root_certificates(roots).with_no_client_auth();
    Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(redirects)
        .referer(false)
        .timeout(timeout)
        .connect_timeout(timeout)
        .read_timeout(read)
        .build()
        .ok()
}
"""
INNERTUBE = """
pub fn http() -> reqwest::ClientBuilder {
    let default_redirects = reqwest::redirect::Policy::default();
    let builder = reqwest::ClientBuilder::new().redirect(reqwest::redirect::Policy::custom(move |a| {
        if client::is_sorry(a.url()) { a.stop() } else { default_redirects.redirect(a) }
    }));
    builder.use_preconfigured_tls(config())
}
fn config() -> rustls::ClientConfig {
    builder.with_safe_default_protocol_versions().with_platform_verifier()
}
"""
DIAL = """
static HTTP: LazyLock<Option<Client>> = LazyLock::new(|| {
    reqwest::ClientBuilder::new()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(4))
        .build()
        .ok()
});
"""
SESSION = """
fn request(&self, cookie: &str) -> RequestBuilder {
    self.http.post(URL).header("Cookie", cookie).header("Authorization", auth)
}
async fn read(response: Response) -> Result<Value, Error> {
    let bytes = response.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}
"""
FEATURE = "crates/youtfast-youtube/src/feature.rs"


def run(**extra):
    sources = {
        "crates/youtfast-http/src/lib.rs": PUBLIC,
        "crates/youtfast-youtube/src/innertube.rs": INNERTUBE,
        "crates/youtfast-cast/src/dial.rs": DIAL,
        "crates/youtfast-youtube/src/innertube/client.rs": SESSION,
    }
    sources.update(extra.get("files", {}))
    return list(http_check.check(Path("."), sources))


def feature(code):
    return run(files={FEATURE: code})


class EstablishedTests(unittest.TestCase):
    def test_established_transports_pass(self):
        self.assertEqual(run(), [])

    def test_dropping_a_guarantee_is_reported(self):
        weakened = PUBLIC.replace(".referer(false)", "")
        diagnostics = run(files={"crates/youtfast-http/src/lib.rs": weakened})
        self.assertEqual(len(diagnostics), 1)
        self.assertIn("crates/youtfast-http/src/lib.rs:1:", diagnostics[0])
        self.assertIn("Referer", diagnostics[0])

    def test_a_guarantee_only_in_a_comment_does_not_count(self):
        commented = DIAL.replace(".no_proxy()", "// .no_proxy()")
        self.assertTrue(any("bypass proxies" in d
                            for d in run(files={"crates/youtfast-cast/src/dial.rs": commented})))

    def test_a_moved_transport_is_reported(self):
        sources = {"crates/youtfast-http/src/lib.rs": PUBLIC,
                   "crates/youtfast-youtube/src/innertube.rs": INNERTUBE,
                   "crates/youtfast-youtube/src/innertube/client.rs": SESSION}
        diagnostics = list(http_check.check(Path("."), sources))
        self.assertEqual(diagnostics, [
            "crates/youtfast-cast/src/dial.rs:1: established HTTP client file is missing; update "
            "tools/http_check.py ESTABLISHED with the client's new home"])


class CastCertificateTests(unittest.TestCase):
    CAST = """const PORT: u16 = 8009;
impl ServerCertVerifier for SelfSigned {}
fn f(host: IpAddr) {
    if !local_address(host) { return; }
    let c = b.with_safe_default_protocol_versions().dangerous().with_custom_certificate_verifier(v);
}
"""

    def test_only_the_cast_channel_accepts_a_devices_own_certificate(self):
        path = "crates/youtfast-cast/src/castv2.rs"
        self.assertEqual(run(files={path: self.CAST}), [])
        for other in (FEATURE, "crates/youtfast-cast/src/lounge.rs"):
            self.assertEqual(len(run(files={other: self.CAST})), 2)

    def test_the_cast_channel_stays_local_and_away_from_reqwest(self):
        path = "crates/youtfast-cast/src/castv2.rs"
        for change in (self.CAST.replace("if !local_address(host) { return; }", ""),
                       self.CAST.replace("8009", "443"),
                       self.CAST + "use reqwest::Url;\n",
                       self.CAST + "fn g() { b.danger_accept_invalid_certs(true); }\n"):
            with self.subTest(change=change[-60:]):
                self.assertEqual(len(run(files={path: change})), 1)


class ConstructionTests(unittest.TestCase):
    def test_new_clients_outside_the_transports_are_reported(self):
        for code in ("let c = reqwest::Client::new();",
                     "let c = reqwest::Client::default();",
                     "let c = reqwest::Client::builder().build();",
                     "let c = ClientBuilder::new().build();",
                     "let c = ClientBuilder::default().build();",
                     "let c = Client::new();",
                     "let c = Client::default();",
                     "let body = reqwest::get(url).await;",
                     "let c = reqwest::blocking::Client::new();"):
            with self.subTest(code=code):
                diagnostics = feature(f"fn f() {{\n    {code}\n}}\n")
                self.assertEqual(len(diagnostics), 1)
                self.assertTrue(diagnostics[0].startswith(f"{FEATURE}:2: reqwest client built"))

    def test_extra_client_in_established_file_and_default_client_are_reported(self):
        extra = DIAL + "\nfn extra() { let _ = reqwest::Client::new(); }\n"
        diagnostics = run(files={"crates/youtfast-cast/src/dial.rs": extra})
        self.assertEqual(len(diagnostics), 1)
        self.assertIn("extra reqwest client", diagnostics[0])
        dc = feature("fn f() { let _ = innertube::Client::default_client(); }\n")
        self.assertEqual(len(dc), 1)
        self.assertIn("RequestGate", dc[0])

    def test_wrappers_and_established_builders_are_allowed(self):
        self.assertEqual(feature("""
fn f() {
    let rp = innertube::Client::new(innertube::http());
    let lounge = youtfast_youtube::innertube::http().redirect(Policy::none()).build();
    let public = youtfast_http::client(timeout, timeout, Policy::none());
}
"""), [])

    def test_other_http_crates_are_reported(self):
        diagnostics = feature("fn f() { let r = ureq::get(url).call(); }\n")
        self.assertEqual(len(diagnostics), 1)
        self.assertIn("`ureq`", diagnostics[0])

    def test_tests_comments_and_test_only_modules_are_ignored(self):
        diagnostics = run(files={
            FEATURE: """
// let c = reqwest::Client::new();
#[cfg(test)]
mod tests {
    #[test]
    fn local() { let c = reqwest::Client::builder().danger_accept_invalid_certs(true); }
}
""",
            "crates/youtfast-cast/src/lib.rs": "#[cfg(test)]\nmod fake_http;\n",
            "crates/youtfast-cast/src/fake_http.rs": "fn f() { reqwest::Client::new(); }\n",
            "crates/youtfast-cast/tests/cast.rs": "fn f() { reqwest::Client::new(); }\n",
        })
        self.assertEqual(diagnostics, [])

    def test_a_test_only_module_is_resolved_beside_a_non_root_file(self):
        sources = {
            "crates/youtfast-app/src/watch.rs": "#[cfg(test)]\nmod bench;\n",
            "crates/youtfast-app/src/watch/bench.rs": "",
            "crates/youtfast-app/src/bench.rs": "",
        }
        included = {path for path, *_ in http_check.production_files(sources)}
        self.assertNotIn("crates/youtfast-app/src/watch/bench.rs", included)
        self.assertIn("crates/youtfast-app/src/bench.rs", included)


class TransportTests(unittest.TestCase):
    def test_weakened_tls_is_reported_everywhere(self):
        for code in (".danger_accept_invalid_certs(true)", ".danger_accept_invalid_hostnames(true)",
                     "config.dangerous().set_certificate_verifier(v)", ".use_native_tls()",
                     "impl ServerCertVerifier for Anything {}", ".https_only(false)"):
            with self.subTest(code=code):
                self.assertEqual(len(feature(f"fn f() {{ builder{code}; }}\n")), 1)

    def test_cookie_jars_are_reported(self):
        self.assertIn("jar", feature("fn f() { builder.cookie_store(true); }\n")[0])

    def test_session_headers_only_leave_from_the_innertube_client(self):
        for code in ('.header("cookie", value)', '.header(r"cookie", value)',
                     '.header("X-Goog-AuthUser", "0")',
                     ".header(::reqwest::header::COOKIE, value)",
                     ".header(reqwest::header::AUTHORIZATION, value)", ".header(COOKIE, value)",
                     ".insert(COOKIE, value)", '.insert("authorization", value)',
                     ".headers(map)", ".default_headers(map)",
                     ".bearer_auth(token)"):
            with self.subTest(code=code):
                diagnostics = feature(f"fn f() {{ request{code}; }}\n")
                self.assertEqual(len(diagnostics), 1)
                self.assertIn("session credentials", diagnostics[0])

    def test_ordinary_headers_are_allowed(self):
        self.assertEqual(feature('fn f() { request.header("User-Agent", AGENT).header("Accept", "x"); let _ = resp.headers(); }\n'), [])

    def test_automatic_redirects_are_limited_to_thumbnails(self):
        code = "fn f() { youtfast_http::client(t, t, Policy::limited(10)); }\n"
        self.assertEqual(len(feature(code)), 1)
        self.assertEqual(run(files={"crates/youtfast-youtube/src/thumbs.rs": code}), [])

    def test_plaintext_urls_to_remote_hosts_are_reported(self):
        diagnostics = feature('const API: &str = "http://api.example.com/v1";\n')
        self.assertEqual(len(diagnostics), 1)
        self.assertIn("plaintext", diagnostics[0])
        self.assertNotIn("api.example.com", diagnostics[0])

    def test_loopback_lan_templates_and_scheme_checks_are_allowed(self):
        self.assertEqual(feature("""
fn f(host: &str) -> bool {
    let a = Url::parse("http://localhost");
    let b = format!("http://127.0.0.1:{port}/start");
    let c = format!("http://[::1]:{port}/");
    let d = format!("http://{host}/apps/YouTube");
    let e = b"<svg xmlns=\\"http://www.w3.org/2000/svg\\"/>";
    host.starts_with("http://")
}
"""), [])


class BoundTests(unittest.TestCase):
    def test_whole_body_reads_are_reported_outside_innertube(self):
        for code in ("response.bytes().await", "response.text()\n        .await",
                     "response.json::<Value>().await", "response.bytes_stream()",
                     "tokio::time::timeout(d, response.bytes()).await",
                     'response.text_with_charset("utf-8").await'):
            with self.subTest(code=code):
                diagnostics = feature(f"async fn f() {{\n    {code};\n}}\n")
                self.assertEqual(len(diagnostics), 1)
                self.assertIn("size bound", diagnostics[0])

    def test_loop_chunk_reads_need_a_limit_outside_consume(self):
        unbounded = """
async fn body(mut response: Response) {
    loop {
        match response.chunk().await {
            Ok(Some(c)) => out.extend_from_slice(&c),
            _ => break,
        }
    }
}
"""
        self.assertEqual(len(feature(unbounded)), 1)
        bounded = unbounded.replace("out.extend", "if out.len() > MAX { break; }\n            out.extend")
        self.assertEqual(feature(bounded), [])
        consume_src = PUBLIC + "\npub fn consume(mut r: Response) { loop { match r.chunk().await { _ => break } } }\n"
        self.assertEqual(run(files={"crates/youtfast-http/src/lib.rs": consume_src}), [])

    def test_innertube_reads_and_string_bytes_are_allowed(self):
        self.assertEqual(run(files={
            "crates/youtfast-youtube/src/innertube/rss.rs": "async fn f() { r.text().await?; }\n",
            FEATURE: "fn f(s: &str) -> bool { s.bytes().all(|b| b.is_ascii()) }\n",
        }), [])

    def test_chunk_loops_need_a_limit(self):
        unbounded = """
async fn body(mut response: Response) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() { Error::TimedOut } else { Error::Failed }
    })? {
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
"""
        diagnostics = feature(unbounded)
        self.assertEqual(len(diagnostics), 1)
        self.assertTrue(diagnostics[0].startswith(f"{FEATURE}:4: response chunk loop"))
        bounded = unbounded.replace("bytes.extend", "if bytes.len() + chunk.len() > LIMIT { return Err(Error::Big); }\n        bytes.extend")
        self.assertEqual(feature(bounded), [])
        remaining = unbounded.replace("bytes.extend", "if chunk.len() > MAX - bytes.len() { return Err(Error::Big); }\n        bytes.extend")
        self.assertEqual(feature(remaining), [])

    def test_a_single_chunk_read_is_not_a_loop(self):
        self.assertEqual(feature("async fn f() { if let Ok(Some(c)) = r.chunk().await { use_it(c); } }\n"), [])

    def test_consume_needs_a_limit_in_its_consumer(self):
        unbounded = "fn f() { youtfast_http::consume(response, E, |chunk| writer.write_all(chunk)); }\n"
        self.assertIn("consume without a size check", feature(unbounded)[0])
        bounded = ("fn f() { youtfast_http::consume(response, E, |chunk| { total += chunk.len();"
                   " if total > max_bytes { return Err(E); } writer.write_all(chunk) }); }\n")
        self.assertEqual(feature(bounded), [])


if __name__ == "__main__":
    unittest.main()
