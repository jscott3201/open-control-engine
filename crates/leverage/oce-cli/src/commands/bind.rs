//! Offline binding: bounded reads, atomic envelope, and no implicit site authority.
use super::{Exit, Outcome, Report, Streams, input};
use crate::codes;
use serde::Serialize;
use std::ffi::OsString;
#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Offline binding request (oce/bind/v1).
    request: OsString,
    /// Exact subject CXF bytes.
    #[arg(long)]
    subject: OsString,
    /// Reviewed equipment index (oce/equipment/v1).
    #[arg(long)]
    index: OsString,
    /// Emit the JSON report (also the default).
    #[arg(long)]
    json: bool,
}
#[derive(Serialize)]
struct Envelope<'a> {
    command: &'static str,
    errors: Vec<()>,
    findings: Vec<serde_json::Value>,
    input: &'a str,
    ok: bool,
    result: oce_bind::Report,
    schema: &'static str,
    tool: &'static str,
}
fn evaluate(a: &Args, streams: &mut Streams) -> Result<oce_bind::Report, (&'static str, String)> {
    if [&a.request, &a.subject, &a.index]
        .iter()
        .filter(|p| input::is_stdin(p))
        .count()
        > 1
    {
        return Err((
            codes::STDIN_TWICE,
            "only one binding input can use stdin".into(),
        ));
    }
    let mut read = |path: &OsString, max, key: &'static str| {
        input::read_named(path, max, streams.stdin).map_err(|(code, d)| {
            if code == codes::INPUT_TOO_LARGE {
                ("binding-limit", key.to_string())
            } else {
                (code, d)
            }
        })
    };
    let r = read(&a.request, oce_bind::MAX_BYTES, "request-bytes")?;
    let s = read(&a.subject, oce_api::MAX_CXF_BYTES, "subject-bytes")?;
    let i = read(&a.index, oce_bind::MAX_BYTES, "index-bytes")?;
    oce_bind::bind(&r, &s, &i).map_err(|e| (e.code, e.detail.to_owned()))
}
pub(crate) fn run(a: &Args, streams: &mut Streams) -> Outcome {
    let path = input::display_name(&a.request);
    let blank = || Report::new("bind", Some(path.clone()));
    let mut report = blank();
    let result = match evaluate(a, streams) {
        Ok(r) => r,
        Err((c, d)) => {
            report.error(c, d, None);
            return Outcome::judged(report);
        }
    };
    for (key, d) in result.refusals() {
        report.finding_raw("binding-refused", key, d, "engine")
    }
    let ok = result.eligible();
    let mut obj = report.object(ok);
    let findings = match obj.remove("findings") {
        Some(serde_json::Value::Array(xs)) => xs,
        _ => vec![],
    };
    let env = Envelope {
        command: "bind",
        errors: vec![],
        findings,
        input: &path,
        ok,
        result,
        schema: crate::REPORT_SCHEMA,
        tool: "oce",
    };
    match oce_bind::encode(&env) {
        Ok(bytes) => Outcome::verdict(if ok { Exit::Yes } else { Exit::No }, report, bytes),
        Err(e) => {
            let mut error = blank();
            error.error(e.code, e.detail, None);
            Outcome::judged(error)
        }
    }
}
