#![forbid(unsafe_code)]
//! Offline `oce/bind/v1` decisions. No file access, conversions or signal computation.
//! A completed report can contain refusals. See [`Report::prepare`] for live use.
use oce_api::Engine;
use serde::Serialize;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    sync::Arc,
};
mod assignment;
mod equipment;
mod live;
mod local;
mod provided;
mod recipe;
mod site;
mod wire;
pub use live::Plan;
type S = Arc<str>;
type Result<T> = std::result::Result<T, Error>;
/// Maximum request or index bytes, independently.
pub const MAX_BYTES: usize = 4 << 20;
/// Maximum encoded report, including final newline.
pub const MAX_REPORT: usize = 32 << 20;
/// Reviewed equipment index, including the trailing LF.
pub const INDEX_SHA256: &str = "4c862d90558179af2cd6eb06cd6d9bb59ea7885bc4aab7301ca918e74c1ab7b4";
/// JSON Schema (draft 2020-12) of the `oce/bind/v1` request that [`bind`] reads. With the
/// fixtures in `tests/requests` it is what a request writer relies on, in any language. The
/// reader also checks what a schema cannot state, and its row types are private:
///
/// ```compile_fail,E0603
/// use oce_bind::wire::Request;
/// ```
pub const REQUEST_SCHEMA: &str = include_str!("../schema/request.schema.json");
/// Atomic refusal. Codes and details are stable machine strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Error {
    /// Exchange error category.
    pub code: &'static str,
    /// First failed check.
    pub detail: &'static str,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}
impl std::error::Error for Error {}
fn invalid(detail: &'static str) -> Error {
    Error {
        code: "invalid-request",
        detail,
    }
}
fn limit(detail: &'static str) -> Error {
    Error {
        code: "binding-limit",
        detail,
    }
}
const LARGE: Error = Error {
    code: "report-too-large",
    detail: "report-bytes",
};
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
/// Offline evidence. Serializes as the exchange result object, without CLI envelope.
#[must_use = "the report can hold refused inputs: read `eligible()` and `refusals()`"]
#[derive(Debug, Serialize)]
pub struct Report {
    bundle: S,
    direction: &'static str,
    eligible: bool,
    root: S,
    rows: Vec<Row>,
    scenario: S,
    #[serde(skip)]
    request_hash: String,
}
#[derive(Debug, Serialize)]
struct Row {
    candidates: Vec<S>,
    claims: Vec<Json>,
    decision: &'static str,
    facts: Arc<Set<S>>,
    input: S,
    leads: Vec<S>,
    reasons: Set<(&'static str, Option<S>)>,
    selected: Option<Json>,
    sources: Arc<Set<S>>,
}
impl Report {
    /// True only if every required input has a justified joint selection or rests on the
    /// host's declaration. A row's `decision` tells the two apart.
    pub fn eligible(&self) -> bool {
        self.eligible
    }
    /// Refused input IRIs and decision strings in report order. An input that the host
    /// provides, with the decision `provided`, is not refused.
    pub fn refusals(&self) -> impl Iterator<Item = (&str, &'static str)> {
        self.rows
            .iter()
            .filter(|r| r.selected.is_none())
            .map(|r| (r.input.as_ref(), r.decision))
    }
}
struct Buffer(Vec<u8>);
impl std::io::Write for Buffer {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if b.len() > MAX_REPORT - self.0.len() {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
/// Pretty JSON with one final LF. Returns `report-too-large` before publishing any bytes.
pub fn encode(value: &impl Serialize) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut b = Buffer(vec![]);
    serde_json::to_writer_pretty(&mut b, value).map_err(|_| LARGE)?;
    b.write_all(b"\n").map_err(|_| LARGE)?;
    Ok(b.0)
}
/// Evaluate the request against these exact CXF and equipment bytes. Invalid inputs
/// and exhausted budgets return errors, never a partial decision set.
pub fn bind(request: &[u8], subject: &[u8], index: &[u8]) -> Result<Report> {
    let (r, idx, engine) = wire::read(request, subject, index)?;
    let mut site = site::Site::new(&r, &idx);
    let mut rows = assignment::solve(&engine, &r, &mut site)?;
    rows.sort_by(|a, b| a.input.cmp(&b.input));
    let report = Report {
        bundle: r.bundle,
        direction: "in",
        eligible: rows.iter().all(|x| x.selected.is_some()),
        root: r.root,
        rows,
        scenario: r.scenario,
        request_hash: hash(request),
    };
    encode(&report)?;
    Ok(report)
}
