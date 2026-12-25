"""HTTP transport guardrails for the workspace's production Rust.

docs/ARCHITECTURE.md ("Network" invariants) and AGENTS.md fix how YouTFast
reaches the network: reqwest clients are built in three places only (the
public pool in youtfast-http, InnerTube's OS-verified builder, the plain DIAL
LAN client); the session's headers go out from the InnerTube client alone;
TLS is never weakened, except towards Google Cast devices on the local network,
which have no public certificate (SELF_SIGNED_CAST); public responses are read with a size bound. This
check flags code that steps outside those paths. It reads production code
only: comments, `#[cfg(test)]` items, `#[test]` functions, test-only module
files and the tests/, benches/ and examples/ directories are ignored.
"""

import re

from rust_scan import item_boundary, line, matching, production_files

# File -> (pattern on masked code, what it guarantees). Each file is the one
# place a kind of reqwest client is built; dropping a guarantee is an error.
ESTABLISHED = {
    "crates/youtfast-http/src/lib.rs": (
        (r"webpki_roots::TLS_SERVER_ROOTS", "the public pool trusts Mozilla's roots"),
        (r"\.with_root_certificates\(", "the public pool trusts Mozilla's roots"),
        (r"\.with_safe_default_protocol_versions\(", "TLS keeps rustls' safe protocol versions"),
        (r"\.tls_backend_preconfigured\(", "the public pool uses its own TLS configuration"),
        (r"\.referer\(\s*false\s*\)", "public requests send no Referer"),
        (r"\.redirect\(", "the caller chooses the redirect policy"),
        (r"\.timeout\(", "public requests have a total timeout"),
        (r"\.connect_timeout\(", "public requests have a connect timeout"),
        (r"\.read_timeout\(", "public requests have a read timeout"),
    ),
    "crates/youtfast-youtube/src/innertube.rs": (
        (r"\.with_platform_verifier\(", "InnerTube checks certificates with the OS verifier"),
        (r"\.with_safe_default_protocol_versions\(", "TLS keeps rustls' safe protocol versions"),
        (r"\.use_preconfigured_tls\(", "InnerTube uses the platform TLS configuration"),
        (r"\bis_sorry\b", "InnerTube stops at Google's /sorry redirect"),
    ),
    "crates/youtfast-cast/src/dial.rs": (
        (r"\.no_proxy\(\)", "LAN DIAL requests bypass proxies"),
        (r"Policy::none\(\)", "LAN DIAL requests follow no redirects"),
        (r"\.timeout\(", "LAN DIAL requests have a total timeout"),
        (r"\.connect_timeout\(", "LAN DIAL requests have a connect timeout"),
    ),
}

# The only file that may attach the signed-in session to a request.
SESSION_CLIENT = "crates/youtfast-youtube/src/innertube/client.rs"
# InnerTube answers come from Google over the OS-verified client, under its
# request timeout; they are read whole. Every other response is bounded.
WHOLE_BODY_ALLOWED = "crates/youtfast-youtube/src/innertube/"
# Automatic redirects: thumbnails (ARCHITECTURE.md) and InnerTube's builder,
# which wraps the default policy to stop at /sorry.
REDIRECTS_ALLOWED = {
    "crates/youtfast-youtube/src/thumbs.rs",
    "crates/youtfast-youtube/src/innertube.rs",
}

CONSTRUCTION = re.compile(
    r"\breqwest\s*::\s*(?:blocking\b|get\s*\(|Client\s*::\s*(?:new|builder|default)\s*\("
    r"|ClientBuilder\s*::\s*(?:new|default)\s*\()"
    r"|(?<![\w:])(?:ClientBuilder\s*::\s*(?:new|default)\s*\(|Client\s*::\s*(?:builder|new|default)\s*\(\s*\))"
)
DEFAULT_CLIENT = re.compile(r"\bdefault_client\s*\(\s*\)")
OTHER_CLIENT = re.compile(
    r"\b(ureq|hyper|hyper_util|isahc|attohttpc|surf|curl|minreq|awc|reqwest_middleware|http_req)\s*::"
)
WEAK_TLS = re.compile(
    r"\b(danger_accept_invalid_certs|danger_accept_invalid_hostnames|dangerous\s*\(\s*\)"
    r"|ServerCertVerifier|NoCertificateVerification|use_native_tls|tls_backend_native|native_tls"
    r"|https_only\s*\(\s*false)"
)
# Google Cast devices make their own certificate, so the Cast channel cannot use
# public roots. The one file that accepts it may do so only to local addresses,
# without reqwest, and nowhere else.
SELF_SIGNED_CAST = "crates/youtfast-cast/src/castv2.rs"
SELF_SIGNED_ALLOWED = re.compile(r"^(?:dangerous\b|ServerCertVerifier$)")
SELF_SIGNED_RULES = (
    (r"if\s+!\s*local_address\(host\)", "the Cast channel only opens local addresses"),
    (r"\bPORT: u16 = 8009\b", "the Cast channel only opens the Cast port"),
    (r"\.with_safe_default_protocol_versions\(", "TLS keeps rustls' safe protocol versions"),
)
COOKIE_JAR = re.compile(r"\.\s*(cookie_store|cookie_provider)\s*\(")
SESSION_HEADER_NAME = re.compile(
    r"\.\s*(?:header|insert|append)\s*\(\s*(?:::\s*)?(?:\w+\s*::\s*)*(COOKIE|AUTHORIZATION)\b"
)
SESSION_HEADER_TEXT = re.compile(
    r'\.\s*(?:header|insert|append)\s*\(\s*(?:r#*)?"(?i:cookie|authorization|x-goog-authuser)"'
)
SESSION_HEADER_MAP = re.compile(r"\.\s*(?:default_headers|headers)\s*\(\s*[^)\s]")
SESSION_AUTH = re.compile(r"\.\s*(bearer_auth|basic_auth)\s*\(")
FOLLOW_REDIRECTS = re.compile(r"\bPolicy\s*::\s*(limited|default)\s*\(")
WHOLE_BODY = re.compile(
    r"\.\s*(bytes|text|json)\s*(?:::\s*<[^()]*>)?\s*\(\s*\)\s*(?:\.\s*await\b|\)\s*\.\s*await\b)"
    r"|\.\s*(bytes_stream|copy_to|text_with_charset)\s*\("
)
CHUNK = re.compile(r"\.\s*chunk\s*\(\s*\)")
WHILE = re.compile(r"\bwhile\b")
LOOP = re.compile(r"\bloop\s*\{")
CONSUME = re.compile(r"\byoutfast_http\s*::\s*consume\s*\(")
LIMIT_CHECK = re.compile(r"(?i)[<>]=?\s*\(?\s*[\w.:]*(?:limit|max)|(?:limit|max)\w*\s*\)?\s*[<>]")
PLAIN_HTTP = re.compile(r'"http://(\[[^\]"]*\]|[^/"{:\s\[]+)')
LOCAL_HOSTS = re.compile(r"(?i)^(localhost|127(?:\.\d{1,3}){3}|\[::1\]|www\.w3\.org)$")


def _loop_body(code, start):
    """The `{…}` body of the loop whose header starts at `start`."""
    depth = 0
    for index in range(start, len(code)):
        char = code[index]
        if char in "([":
            depth += 1
        elif char in ")]":
            depth -= 1
        elif char == "{" and not depth:
            return index, matching(code, index)
    return len(code), len(code)


def check(root, sources):
    for path in ESTABLISHED:
        if path not in sources:
            yield (f"{path}:1: established HTTP client file is missing; update "
                   "tools/http_check.py ESTABLISHED with the client's new home")
    for path, text, clean, code in production_files(sources):
        yield from _construction(path, text, code)
        yield from _transport(path, text, clean, code)
        yield from _bounds(path, text, code)


def _construction(path, text, code):
    constructions = list(CONSTRUCTION.finditer(code))
    if path not in ESTABLISHED:
        for match in constructions:
            yield (f"{path}:{line(text, match.start())}: reqwest client built outside the "
                   "established transports; use youtfast_http::client/metadata for public "
                   "downloads or youtfast_youtube::innertube::http() for YouTube")
    elif len(constructions) > 1:
        for match in constructions[1:]:
            yield (f"{path}:{line(text, match.start())}: extra reqwest client built inside "
                   "established transport file; reuse the established builder instead")
    if path != SESSION_CLIENT:
        for match in DEFAULT_CLIENT.finditer(code):
            yield (f"{path}:{line(text, match.start())}: `default_client()` creates an independent "
                   "YouTube client without the shared RequestGate; use rp.public_client() or "
                   "rp.fresh_session()")
    for match in OTHER_CLIENT.finditer(code):
        yield (f"{path}:{line(text, match.start())}: HTTP client crate `{match[1]}` bypasses "
               "the workspace's reqwest transports; go through youtfast-http or innertube::http()")
    rules = ESTABLISHED.get(path, ())
    for pattern, guarantee in rules:
        if not re.search(pattern, code):
            yield (f"{path}:1: established HTTP client lost `{pattern}`: {guarantee}; "
                   "restore it or update tools/http_check.py with the reviewed replacement")


def _transport(path, text, clean, code):
    if path == SELF_SIGNED_CAST:
        for pattern, guarantee in SELF_SIGNED_RULES:
            if not re.search(pattern, code):
                yield (f"{path}:1: Cast channel lost `{pattern}`: {guarantee}")
        if "reqwest" in code:
            yield f"{path}:1: the Cast channel's certificate exception must not reach reqwest"
    for match in WEAK_TLS.finditer(code):
        if path == SELF_SIGNED_CAST and SELF_SIGNED_ALLOWED.search(match[1]):
            continue
        yield (f"{path}:{line(text, match.start())}: `{match[1]}` weakens or replaces TLS "
               "verification; keep rustls with the platform verifier or Mozilla roots")
    for match in COOKIE_JAR.finditer(code):
        yield (f"{path}:{line(text, match.start())}: `{match[1]}` keeps cookies in a reqwest "
               "jar; the session lives only in the InnerTube client's memory")
    if path != SESSION_CLIENT:
        for match in (*SESSION_HEADER_NAME.finditer(code), *SESSION_HEADER_TEXT.finditer(clean),
                      *SESSION_HEADER_MAP.finditer(code), *SESSION_AUTH.finditer(code)):
            yield (f"{path}:{line(text, match.start())}: session credentials attached outside "
                   f"{SESSION_CLIENT}; public and LAN requests carry no cookies or authorization")
    if path not in REDIRECTS_ALLOWED:
        for match in FOLLOW_REDIRECTS.finditer(code):
            yield (f"{path}:{line(text, match.start())}: redirect policy `{match[1]}` follows "
                   "redirects automatically; use Policy::none() and validate each destination")
    for match in PLAIN_HTTP.finditer(clean):  # a `"` starts a literal: code has no quotes
        if not LOCAL_HOSTS.match(match[1]):
            yield (f"{path}:{line(text, match.start())}: plaintext http:// URL to a remote host; "
                   "use https:// (plain HTTP is for loopback or validated LAN endpoints only)")


def _consume_span(path, code):
    """The body span of `youtfast_http::consume`, whose callers enforce the size check."""
    if path != "crates/youtfast-http/src/lib.rs":
        return None
    fn = re.search(r"\bfn\s+consume\b", code)
    if not fn:
        return None
    opening = item_boundary(code, fn.end())
    return (opening, matching(code, opening)) if opening >= 0 and code[opening] == "{" else None


def _bounds(path, text, code):
    if not path.startswith(WHOLE_BODY_ALLOWED):
        for match in WHOLE_BODY.finditer(code):
            reader = match[1] or match[2]
            yield (f"{path}:{line(text, match.start())}: `{reader}` reads a response without a "
                   "size bound; use youtfast_http::bounded or a chunk loop checked against a limit")
    for match in WHILE.finditer(code):
        opening, end = _loop_body(code, match.end())
        if CHUNK.search(code, match.end(), opening) and not LIMIT_CHECK.search(code, opening, end):
            yield (f"{path}:{line(text, match.start())}: response chunk loop without a size "
                   "check; compare the running length against a LIMIT/MAX constant before copying")
    consume_span = _consume_span(path, code)
    for match in LOOP.finditer(code):
        if consume_span and consume_span[0] <= match.start() < consume_span[1]:
            continue
        opening = match.end() - 1
        end = matching(code, opening)
        if CHUNK.search(code, opening, end) and not LIMIT_CHECK.search(code, opening, end):
            yield (f"{path}:{line(text, match.start())}: response chunk loop without a size "
                   "check; compare the running length against a LIMIT/MAX constant before copying")
    for match in CONSUME.finditer(code):
        end = matching(code, match.end() - 1)
        if not LIMIT_CHECK.search(code, match.end(), end):
            yield (f"{path}:{line(text, match.start())}: youtfast_http::consume without a size "
                   "check in its consumer; reject bytes beyond a LIMIT/MAX before writing them")
