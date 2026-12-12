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
                .timeout_per_call(Some(REQUEST))
                .user_agent("open-control-engine/oce-fetch")
                .build()
                .into(),
        )
    }
}
impl Transport for Http {
    fn get(&self, url: &str, timeout: Duration) -> ResponseResult {
        self.0
            .get(url)
            .header("Accept-Encoding", "identity")
            .config()
            .timeout_global(Some(timeout))
            .build()
            .call()
    }
}

fn read(
    http: &impl Transport,
    deadline: Deadline,
    url: &str,
    at: &str,
    limit: u64,
) -> Result<(Vec<u8>, String)> {
    let failed = |e: ureq::Error| match e {
        ureq::Error::Timeout(_) | ureq::Error::BodyExceedsLimit(_) => Error::limit(at),
        _ => Error::new(TRANSPORT, at, "HTTPS request or body read failed."),
    };
    let mut res = http
        .get(url, deadline.remaining()?.min(REQUEST))
        .map_err(failed)?;
    if res.status() != 200
        || res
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
    if let Some(length) = res.headers().get("content-length") {
        let n = length
            .to_str()
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| Error::new(TRANSPORT, at, "Invalid Content-Length."))?;
        if n > limit {
            return Err(Error::limit(at));
        }
    }
    let links = res
        .headers()
        .get_all("link")
        .iter()
        .map(|h| h.to_str())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| bad_tags())?
        .join(",");
    let bytes = res
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(failed)?;
    deadline.remaining()?;
    Ok((bytes, links))
}
pub(super) fn raw(
    http: &impl Transport,
    deadline: Deadline,
    commit: &str,
    path: &str,
    limit: u64,
) -> Result<Vec<u8>> {
    read(
        http,
        deadline,
        &format!("{RAW}/{commit}/{path}"),
        path,
        limit,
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
            return best.map(|t| t.commit.sha).ok_or_else(bad_tags);
        }
        if budget == 0 || count == TAG_COUNT {
            return Err(Error::limit("tags"));
        }
    }
    Err(Error::limit("tags"))
}
