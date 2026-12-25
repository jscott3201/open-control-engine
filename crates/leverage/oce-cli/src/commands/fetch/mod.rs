//! Select one snapshot and verify it entirely in memory. Only the waiting
//! caller can publish: a late network or replay worker cannot write anything.
mod publish;
#[cfg(test)]
mod tests;
mod transport;

use super::Outcome;
use crate::{
    codes,
    report::{Facts, Report},
};
use oce_registry::{Index, MAX_INDEX_BYTES, Pair, Refusal, Selector, VerificationError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use transport::{Http, Transport};

const TRANSPORT: &str = "transport-error";
const DEADLINE: Duration = Duration::from_secs(120);
type Files = BTreeMap<String, Vec<u8>>;
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Exact library bundle selector.
    #[arg(value_name = "ID@CONTENT-ID")]
    selector: String,
    /// Use this full 40-digit lowercase commit instead of the newest stable tag.
    #[arg(long, value_name = "COMMIT")]
    rev: Option<String>,
    #[arg(help = "New destination directory (default: ./<ID>); its parent must exist")]
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
}

pub(super) fn meanings() -> Vec<(&'static str, &'static str)> {
    let mut rows = Refusal::MEANINGS.to_vec();
    rows.push((TRANSPORT, "Snapshot discovery or HTTPS transfer failed."));
    rows
}

#[derive(Debug)]
struct Error {
    code: &'static str,
    detail: String,
    at: String,
    cause: Option<&'static str>,
    diagnostics: Vec<&'static str>,
    miss: bool,
}
impl Error {
    fn new(code: &'static str, at: &str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            at: at.into(),
            cause: None,
            diagnostics: vec![],
            miss: false,
        }
    }
    fn registry(r: Refusal, at: &str) -> Self {
        Self {
            miss: r.exit_code() == 1,
            ..Self::new(r.code(), at, r.to_string())
        }
    }
    fn limit(at: &str) -> Self {
        Self::registry(Refusal::LimitExceeded, at)
    }
    fn write(e: impl std::fmt::Display) -> Self {
        Self::new(codes::WRITE_FAILED, "out", e.to_string())
    }
    fn target(path: &std::path::Path) -> Self {
        Self::new(
            codes::OUTPUT_NOT_A_FILE,
            "out",
            format!(
                "{}: expected a new destination under an existing directory.",
                path.display()
            ),
        )
    }
}
impl From<VerificationError> for Error {
    fn from(e: VerificationError) -> Self {
        // The rendering for a person shows the detail alone, so it repeats the cause and says what
        // to do about it.
        let mut error = Self::registry(e.refusal, &e.at);
        if let Some(cause) = e.cause {
            error.detail.push_str(&format!(" Cause: {cause}."));
        }
        if let Some(explanation) = e.explanation() {
            error.detail.push_str(&format!(" {explanation}"));
        }
        Self {
            cause: e.cause,
            diagnostics: e.diagnostic_codes,
            ..error
        }
    }
}

#[derive(Clone, Copy)]
struct Deadline(Instant);
impl Deadline {
    fn remaining(self) -> Result<Duration> {
        self.0
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| Error::limit("deadline"))
    }
}

pub(crate) fn run(args: Args) -> Outcome {
    let deadline = Deadline(Instant::now() + DEADLINE);
    execute(args, Http::new(), deadline)
}

fn execute(args: Args, http: impl Transport, deadline: Deadline) -> Outcome {
    let mut report = Report::new("fetch", Some(args.selector.clone()));
    match fetch(&args, http, deadline) {
        Ok(value) => report.set("fetch", value),
        Err(e) if e.miss => report.finding_raw(
            e.code,
            args.selector.split('@').next().unwrap_or_default(),
            &e.detail,
            "engine",
        ),
        Err(e) => report.error_at(
            e.code,
            e.detail,
            None,
            &Facts {
                cause: e.cause,
                diagnostic_codes: &e.diagnostics,
                ..Facts::about(&e.at)
            },
        ),
    }
    report.verdict(if report.has_errors() {
        "fetch refused"
    } else if report.has_error_finding() {
        "no matching stamped bundle"
    } else {
        "bundle verified and published"
    });
    Outcome::judged(report)
}

fn fetch(args: &Args, http: impl Transport, deadline: Deadline) -> Result<Value> {
    let selector = Selector::parse(&args.selector).map_err(|e| Error::registry(e, "selector"))?;
    let id = selector.pair().id.to_owned();
    if args.rev.as_deref().is_some_and(|s| !transport::commit(s)) {
        return Err(Error::new(
            Refusal::InvalidSelector.code(),
            "rev",
            "Expected 40 lowercase hexadecimal commit digits.",
        ));
    }
    let path = args
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(".").join(&id));
    let destination = publish::Destination::open(&path)?;
    let input = args.selector.clone();
    let rev = args.rev.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("oce-fetch".into())
        .spawn(move || {
            let _ = tx.send(acquire(&input, rev, http, deadline));
        })
        .map_err(|e| Error::new(TRANSPORT, "worker", super::directory::cause(&e)))?;
    let result = rx
        .recv_timeout(deadline.remaining()?)
        .map_err(|e| match e {
            std::sync::mpsc::RecvTimeoutError::Timeout => Error::limit("deadline"),
            _ => Error::new(TRANSPORT, "worker", "Fetch worker stopped."),
        })?;
    let (files, mut value) = result?;
    destination.publish(&files, deadline)?;
    value["path"] = json!(path.to_string_lossy());
    Ok(value)
}

fn acquire(
    input: &str,
    rev: Option<String>,
    http: impl Transport,
    deadline: Deadline,
) -> Result<(Files, Value)> {
    let selector = Selector::parse(input).map_err(|e| Error::registry(e, "selector"))?;
    let commit = match rev {
        Some(s) => s,
        None => transport::newest(&http, deadline)?,
    };
    let bytes = transport::raw(
        &http,
        deadline,
        &commit,
        "registry.json",
        MAX_INDEX_BYTES as u64,
        None,
    )?;
    let index = Index::read(&bytes).map_err(|e| Error::registry(e, "registry.json"))?;
    let target = index
        .resolve(&selector)
        .map_err(|e| Error::registry(e, "registry.json"))?;
    let mut files = Files::new();
    for file in target.files() {
        let path = format!("{}/{}", target.path(), file.path);
        let data = transport::raw(
            &http,
            deadline,
            &commit,
            &path,
            file.bytes,
            Some(&file.path),
        )?;
        if data.len() as u64 != file.bytes || format!("{:x}", Sha256::digest(&data)) != file.sha256
        {
            return Err(Error::registry(Refusal::FileMismatch, &file.path));
        }
        files.insert(file.path.clone(), data);
    }
    deadline.remaining()?;
    let verified = target.verify_detailed(&files)?;
    let pair = |p: Pair<'_>| json!({"id":p.id,"content_id":p.content_id});
    Ok((
        files,
        json!({
            "pair":pair(target.pair()),"bases":target.bases().iter().copied().map(pair).collect::<Vec<_>>(),
            "snapshot":{"commit":commit,"index_sha256":format!("{:x}",Sha256::digest(bytes))},
            "stamped_engine_version":verified.stamped_engine_version,
            "running_engine_version":verified.running_engine_version,
            "differing_catches":verified.differing_catches,
        }),
    ))
}
