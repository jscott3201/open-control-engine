//! Fixed-origin GETs. Never execute a URL supplied by a tag or Link header.
use super::{Deadline, Duration, Error, Result, TRANSPORT};
use serde::Deserialize;
use ureq::{
    Agent, Body,
    http::Response,
    tls::{RootCerts, TlsConfig},
};

const TAGS: &str = "https://api.github.com/repos/jscott3201/open-control-library/tags";
const RAW: &str = "https://raw.githubusercontent.com/jscott3201/open-control-library";
const TAG_BYTES: u64 = 1 << 20;
const TAG_COUNT: usize = 1024;
const PAGES: usize = 11;
const REQUEST: Duration = Duration::from_secs(30);

pub(super) type ResponseResult = std::result::Result<Response<Body>, ureq::Error>;
pub(super) trait Transport: Send + 'static {
    fn get(&self, url: &str, timeout: Duration) -> ResponseResult;
}
pub(super) struct Http(Agent);
#[test]
fn environment_proxies_are_ignored() {
    const CHILD: &str = "OCE_FETCH_PROXY_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        assert!(ureq::Proxy::try_from_env().is_some());
        assert!(Http::new().0.config().proxy().is_none());
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("environment_proxies_are_ignored")
        .env(CHILD, "1")
        .env("HTTPS_PROXY", "http://127.0.0.1:8080")
        .env("ALL_PROXY", "http://127.0.0.1:8080")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn requests_accept_only_identity_encoding() {
    let request = Http::new().request(TAGS, REQUEST);
    assert_eq!(
        request.headers_ref().unwrap()["Accept-Encoding"],
        "identity"
    );
}

#[test]
fn transport_failures_identify_the_failed_operation() {
    struct Failed(std::sync::Mutex<Option<ureq::Error>>);
    impl Transport for Failed {
        fn get(&self, _: &str, _: Duration) -> ResponseResult {
            Err(self.0.lock().unwrap().take().unwrap())
        }
    }
    use ureq::Error as E;
    for (error, detail) in [
        (E::StatusCode(403), "HTTP 403 (possible GitHub rate limit)"),
        (E::StatusCode(429), "HTTP 429 (possible GitHub rate limit)"),
        (E::StatusCode(404), "HTTP 404; expected 200."),
        (
            E::Io(std::io::ErrorKind::UnexpectedEof.into()),
            "Unexpected EOF",
        ),
        (E::HostNotFound, "DNS lookup failed"),
        (E::ConnectionFailed, "Connection failed"),
        (
            E::Tls("test"),
            "TLS handshake or certificate verification failed",
        ),
    ] {
        let http = Failed(std::sync::Mutex::new(Some(error)));
        let deadline = Deadline(std::time::Instant::now() + REQUEST);
        let failure = newest(&http, deadline).unwrap_err();
        assert_eq!((failure.code, failure.at.as_str()), (TRANSPORT, "tags"));
        assert!(failure.detail.contains(detail), "{failure:?}");
    }
}

#[cfg(test)]
#[test]
fn live_agent_enforces_https_and_request_policy() {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let http = Http::new();
    let cfg = http.0.config();
    assert_eq!(cfg.max_redirects(), 0);
    assert!(cfg.https_only());
    assert!(cfg.proxy().is_none());
    assert_eq!(cfg.timeouts().per_call, Some(Duration::from_secs(30)));
    assert_eq!(cfg.timeouts().global, Some(Duration::from_secs(30)));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let timeout = Duration::from_secs(2);
    assert!(matches!(
        http.get(&format!("http://{addr}/"), timeout),
        Err(ureq::Error::RequireHttpsOnly(_))
    ));
    // Windows retries refused connections. Close during the TLS handshake instead.
    let accepted = Arc::new(AtomicBool::new(false));
    let peer_accepted = Arc::clone(&accepted);
    let peer = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        peer_accepted.store(true, Ordering::Release);
        drop(stream);
    });
    let result = http.get(&format!("https://{addr}/"), timeout);
    let client_connected = accepted.load(Ordering::Acquire);
    if !client_connected {
        // Even an I/O error can precede the connection. Wake the peer before joining.
        std::net::TcpStream::connect_timeout(&addr, timeout).expect("unblock accept");
    }
    peer.join().unwrap();
    assert!(
        client_connected,
        "HTTPS probe never reached peer: {result:?}"
    );
    assert!(matches!(result, Err(ureq::Error::Io(_))), "{result:?}");
}
impl Http {
    pub(super) fn new() -> Self {
        #[allow(
            deprecated,
            reason = "Owner-selected ring provider (#990); no post-quantum key exchange"
        )]
        let provider = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::WebPki)
            .unversioned_rustls_crypto_provider(provider.into())
            .build();
        Self(
            Agent::config_builder()
                .tls_config(tls)
                .https_only(true)
                .proxy(None)
                .max_redirects(0)
                .timeout_global(Some(REQUEST))
                .timeout_per_call(Some(REQUEST))
                .user_agent("open-control-engine/oce-fetch")
                .build()
                .into(),
        )
    }

    fn request(
        &self,
        url: &str,
        timeout: Duration,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.0
            .get(url)
            .header("Accept-Encoding", "identity")
            .config()
            .timeout_global(Some(timeout))
            .build()
    }
}
impl Transport for Http {
    fn get(&self, url: &str, timeout: Duration) -> ResponseResult {
        self.request(url, timeout).call()
    }
}

fn status(at: &str, code: u16) -> Error {
    let hint = if matches!(code, 403 | 429) {
        " (possible GitHub rate limit)"
    } else {
        ""
    };
    Error::new(TRANSPORT, at, format!("HTTP {code}{hint}; expected 200."))
}

fn read(
    http: &impl Transport,
    deadline: Deadline,
    url: &str,
    at: &str,
    limit: u64,
    manifest_file: bool,
) -> Result<(Vec<u8>, String)> {
    let oversized = || {
        if manifest_file {
            Error::registry(oce_registry::Refusal::FileMismatch, at)
        } else {
            Error::limit(at)
        }
    };
    let failed = |e: ureq::Error| match e {
        ureq::Error::Timeout(_) => Error::limit(at),
        ureq::Error::BodyExceedsLimit(_) => oversized(),
        ureq::Error::StatusCode(code) => status(at, code),
        ureq::Error::HostNotFound => Error::new(TRANSPORT, at, "DNS lookup failed."),
        ureq::Error::ConnectionFailed => Error::new(TRANSPORT, at, "Connection failed."),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::TlsRequired => Error::new(
            TRANSPORT,
            at,
            "TLS handshake or certificate verification failed.",
        ),
        ureq::Error::Io(e) => match e.kind() {
            std::io::ErrorKind::TimedOut => Error::limit(at),
            std::io::ErrorKind::UnexpectedEof => {
                Error::new(TRANSPORT, at, "Unexpected EOF during HTTPS transfer.")
            }
            _ => Error::new(
                TRANSPORT,
                at,
                format!(
                    "HTTPS connection or transfer failed: {}",
                    super::super::directory::cause(&e)
                ),
            ),
        },
        _ => Error::new(TRANSPORT, at, "HTTPS protocol or body read failed."),
    };
    let mut res = http
        .get(url, deadline.remaining()?.min(REQUEST))
        .map_err(failed)?;
    if res.status() != 200 {
        return Err(status(at, res.status().as_u16()));
    }
    if res
        .headers()
        .get_all("content-encoding")
        .iter()
        .any(|h| !h.as_bytes().eq_ignore_ascii_case(b"identity"))
    {
        return Err(Error::new(
            TRANSPORT,
            at,
            "Expected HTTP 200 with identity encoding.",
        ));
    }
    let mut declared = None;
    for length in res.headers().get_all("content-length") {
        let n = length
            .to_str()
            .ok()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()) && declared.is_none())
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| Error::new(TRANSPORT, at, "Invalid Content-Length."))?;
        if n > limit {
            return Err(oversized());
        }
        declared = Some(n);
    }
    let links = if at == "tags" && !manifest_file {
        res.headers()
            .get_all("link")
            .iter()
            .map(|h| h.to_str())
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| bad_tags())?
            .join(",")
    } else {
        String::new()
    };
    let bytes = res
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(failed)?;
    deadline.remaining()?;
    if declared.is_some_and(|n| n > bytes.len() as u64) {
        return Err(Error::new(
            TRANSPORT,
            at,
            "Unexpected EOF before Content-Length.",
        ));
    }
    Ok((bytes, links))
}
pub(super) fn raw(
    http: &impl Transport,
    deadline: Deadline,
    commit: &str,
    path: &str,
    limit: u64,
    file: Option<&str>,
) -> Result<Vec<u8>> {
    read(
        http,
        deadline,
        &format!("{RAW}/{commit}/{path}"),
        file.unwrap_or(path),
        limit,
        file.is_some(),
    )
    .map(|r| r.0)
}
pub(super) fn commit(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// Numeric ordering without a machine-word ceiling or a semver dependency.
fn stable(name: &str) -> Option<[(usize, &str); 3]> {
    let mut parts = name.strip_prefix('v')?.split('.');
    let mut version = [(0, ""); 3];
    for part in &mut version {
        let s = parts.next()?;
        if s.is_empty()
            || (s.len() > 1 && s.starts_with('0'))
            || !s.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        *part = (s.len(), s);
    }
    parts.next().is_none().then_some(version)
}
fn bad_tags() -> Error {
    Error::new(
        TRANSPORT,
        "tags",
        "Invalid or incomplete GitHub tag listing.",
    )
}

// GitHub may return its numeric /repositories/<id>/tags alias. Validate
// the origin and page, then rebuild the URL from the named endpoint.
fn has_next(links: &str, page: usize) -> Result<bool> {
    let mut next = false;
    for part in links.split(',').filter(|_| !links.is_empty()) {
        let (url, rel) = part.trim().split_once(';').ok_or_else(bad_tags)?;
        let url = url
            .trim()
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .ok_or_else(bad_tags)?;
        match rel.trim() {
            "rel=\"prev\"" | "rel=\"last\"" | "rel=\"first\"" => continue,
            "rel=\"next\"" if !next => next = true,
            _ => return Err(bad_tags()),
        }
        let (base, query) = url.split_once('?').ok_or_else(bad_tags)?;
        let numeric = base
            .strip_prefix("https://api.github.com/repositories/")
            .and_then(|s| s.strip_suffix("/tags"))
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
        if !(base == TAGS || numeric)
            || !(query == format!("page={page}&per_page=100")
                || query == format!("per_page=100&page={page}"))
        {
            return Err(bad_tags());
        }
    }
    Ok(next)
}
#[derive(Deserialize)]
struct Tag {
    name: String,
    commit: Commit,
}
#[derive(Deserialize)]
struct Commit {
    sha: String,
}

pub(super) fn newest(http: &impl Transport, deadline: Deadline) -> Result<String> {
    let mut budget = TAG_BYTES;
    let mut count = 0;
    let mut best: Option<Tag> = None;
    for page in 1..=PAGES {
        let (bytes, links) = read(
            http,
            deadline,
            &format!("{TAGS}?per_page=100&page={page}"),
            "tags",
            budget,
            false,
        )?;
        budget -= bytes.len() as u64;
        let tags: Vec<Tag> = serde_json::from_slice(&bytes).map_err(|_| bad_tags())?;
        count += tags.len();
        if count > TAG_COUNT {
            return Err(Error::limit("tags"));
        }
        for tag in tags {
            if !commit(&tag.commit.sha) {
                return Err(bad_tags());
            }
            if let Some(version) = stable(&tag.name)
                && best.as_ref().and_then(|t| stable(&t.name)) < Some(version)
            {
                best = Some(tag);
            }
        }
        if !has_next(&links, page + 1)? {
            return best.map(|t| t.commit.sha).ok_or_else(|| {
                Error::new(TRANSPORT, "tags", "No stable library version tag found.")
            });
        }
        if budget == 0 || count == TAG_COUNT {
            return Err(Error::limit("tags"));
        }
    }
    Err(Error::limit("tags"))
}
