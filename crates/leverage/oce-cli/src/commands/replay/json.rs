//! Serialize directly into a capped buffer. In particular, never expand the dense columns or
//! snapshots into a second trace of JSON values. Only a complete document reaches stdout.

use std::io::{self, Write};

use oce_api::{ExecutionMode, NonFiniteInputPolicy, Value};
use oce_replay::{
    DuplicateTime, MissingPolicy, OnRefusal, RefusalCause, TimeBase, Trace, TraceColumn,
};
use serde::{Serialize, Serializer, ser::SerializeMap};
use serde_json::json;

use crate::{MAX_CHECK_REPORT_BYTES, report::Report};

struct Buffer(Vec<u8>);

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_CHECK_REPORT_BYTES - self.0.len() {
            return Err(io::Error::other("report too large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Serialize)]
struct Envelope<'a> {
    #[serde(flatten)]
    report: serde_json::Map<String, serde_json::Value>,
    trace: Columns<'a>,
}

pub(super) fn encode(report: &Report, ok: bool, trace: &Trace) -> Option<Vec<u8>> {
    let mut bytes = Buffer(Vec::new());
    let envelope = Envelope {
        report: report.object(ok),
        trace: Columns(trace),
    };
    serde_json::to_writer_pretty(&mut bytes, &envelope).ok()?;
    bytes.write_all(b"\n").ok()?;
    Some(bytes.0)
}

/// A lazy sequence: at most one sparse row or column descriptor is built at a time.
struct Rows<I>(I);

impl<I: Iterator + Clone> Serialize for Rows<I>
where
    I::Item: Serialize,
{
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.clone())
    }
}

#[derive(Serialize)]
struct Column<'a> {
    kind: &'static str,
    path: &'a str,
    values: Cells<'a>,
}

fn column((path, cells): &(String, TraceColumn)) -> Column<'_> {
    let kind = match cells {
        TraceColumn::Real(_) => "Real",
        TraceColumn::Integer(_) => "Integer",
        TraceColumn::Boolean(_) => "Boolean",
        TraceColumn::Enum(_) => "Enum",
    };
    Column {
        kind,
        path,
        values: Cells(cells),
    }
}

struct Cells<'a>(&'a TraceColumn);

impl Serialize for Cells<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            TraceColumn::Real(v) => s.collect_seq(v.iter().map(|&x| real(x))),
            TraceColumn::Integer(v) => v.serialize(s),
            TraceColumn::Boolean(v) => s.collect_seq(v.iter().map(|&x| x != 0)),
            TraceColumn::Enum(v) => v.serialize(s),
        }
    }
}

fn real(x: f64) -> serde_json::Value {
    if x.is_finite() {
        json!(x)
    } else {
        json!(format!("0x{:016x}", x.to_bits()))
    }
}

fn policy(p: &MissingPolicy) -> serde_json::Value {
    match p {
        MissingPolicy::Refuse => json!("refuse"),
        MissingPolicy::SkipFrame => json!("skip"),
        MissingPolicy::HoldLast { max_age } => json!({"hold": max_age}),
        MissingPolicy::Fallback(value) => {
            let cell = match value {
                Value::Real(x) => real(*x),
                Value::Integer(x) => json!(x),
                Value::Boolean(x) => json!(x),
                Value::Enum { ordinal, .. } => json!(ordinal),
                Value::String(x) => json!(x),
            };
            json!({"fallback":cell})
        }
    }
}

#[derive(Serialize)]
struct Snapshot<'a> {
    bytes: &'a [u8],
    frame: u64,
}

struct Columns<'a>(&'a Trace);

impl Serialize for Columns<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let trace = self.0;
        let meta = trace.meta();
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("diagnostics", &Rows(trace.diagnostics().iter().map(|d| json!({
            "block": d.block, "block_index": d.block_index, "code": d.code.as_str(),
            "frame": d.frame, "instance_path": d.instance_path, "level": d.level.canonical_tag(),
            "message": d.message, "time": d.time,
        }))))?;
        map.serialize_entry(
            "duplicate_time",
            match meta.duplicate_time {
                DuplicateTime::Allow => "allow",
                DuplicateTime::Refuse => "refuse",
            },
        )?;
        map.serialize_entry(
            "execution_mode",
            match meta.execution_mode {
                ExecutionMode::Checked => "checked",
                ExecutionMode::Reference => "reference",
                // Non-exhaustive facade enum: never label a future mode as Reference.
                _ => "unknown",
            },
        )?;
        map.serialize_entry("ignored_columns", &meta.ignored_columns)?;
        map.serialize_entry(
            "input_definitions",
            &Rows(meta.inputs.iter().map(|d| {
                json!({
                    "enum_class": d.enum_class, "kind": d.kind.tag(), "path": d.path, "policy": policy(&d.policy),
                })
            })),
        )?;
        map.serialize_entry(
            "inputs",
            &trace.inputs().map(|v| Rows(v.iter().map(column))),
        )?;
        let l = meta.limits;
        map.serialize_entry("limits", &json!({
            "max_rows": l.max_rows, "max_columns": l.max_columns, "max_cell_bytes": l.max_cell_bytes,
            "max_source_bytes": l.max_source_bytes, "max_steps": l.max_steps, "max_frames": l.max_frames,
            "max_trace_bytes": l.max_trace_bytes,
        }))?;
        map.serialize_entry(
            "non_finite",
            match meta.non_finite {
                NonFiniteInputPolicy::Admit => "admit",
                NonFiniteInputPolicy::Refuse => "refuse",
                // Non-exhaustive facade enum: do not claim refusal for a new policy.
                _ => "unknown",
            },
        )?;
        map.serialize_entry(
            "on_refusal",
            match meta.on_refusal {
                OnRefusal::Stop => "stop",
                OnRefusal::RecordAndContinue => "continue",
            },
        )?;
        map.serialize_entry("origin", &meta.origin.as_ref().map(|o| o.as_str()))?;
        map.serialize_entry("outputs", &Rows(trace.outputs().iter().map(column)))?;
        map.serialize_entry(
            "refusals",
            &Rows(trace.refusals().iter().map(|r| match &r.cause {
                RefusalCause::MissingInput { slot, path, .. } => {
                    json!({"frame":r.frame, "cause":"missing-input", "slot":slot, "path":path})
                }
                RefusalCause::Engine { refusal, .. } => {
                    json!({"frame":r.frame, "cause":"engine", "tag":refusal.tag()})
                }
                // `tests/public_errors_and_reports.rs` holds that every cause is named above.
                _ => json!({"frame":r.frame, "cause":"unknown"}),
            })),
        )?;
        map.serialize_entry("snapshot_at", &meta.snapshot_at)?;
        map.serialize_entry("snapshot_every", &meta.snapshot_every)?;
        map.serialize_entry(
            "snapshots",
            &Rows(trace.snapshots().iter().map(|(frame, state)| Snapshot {
                frame: *frame,
                bytes: state.as_bytes(),
            })),
        )?;
        map.serialize_entry("status", trace.status())?;
        map.serialize_entry("substitution_mask", &trace.substitution_mask())?;
        map.serialize_entry(
            "time_base",
            &match meta.time {
                TimeBase::Recorded => json!("recorded"),
                TimeBase::Grid { t0, step } => json!({"t0":t0,"step":step}),
            },
        )?;
        map.serialize_entry("times", trace.times())?;
        map.end()
    }
}
