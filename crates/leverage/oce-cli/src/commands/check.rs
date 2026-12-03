//! `oce check`: the load report a vector set or a commissioning spec binds to (check note
//! `docs/design/check.md`; GitHub issue #574).
//!
//! Steps 1 to 5 are `oce id`'s, through its own functions ([`super::id`]): the form
//! (`--from`, else the name), `--namespace` beside CXF refused, the bounded read, an authored
//! file's parse, emission and both validation stages, and the load in a fresh engine. So for any
//! arguments both verbs take, `check` exits `0` exactly when `id` does, and `content_id` is the
//! line `id` prints without its line feed. Then the report is collected from one
//! `Engine::topology()` call (the two boundary tables and the block count), `Engine::params()`
//! and `Engine::content_id()`:
//!
//! - `content_id`; `block_count`, `Topology::blocks.len()` (authored elementary blocks, no
//!   reserved lowering block);
//! - `inputs`, `Topology::boundary_inputs` in its order (the order of
//!   `Engine::input_definitions()`): `path`, `type`, `enumeration`, `min`, `max`, `unit`,
//!   `quantity`, `display_unit`;
//! - `outputs`, `Topology::boundary_outputs` sorted by `path` bytes: `path`, `driver_path`,
//!   `type`, `enumeration`, `unit`, `quantity`, `display_unit`;
//! - `parameters`, `ParamTable::iter()` sorted by `path` bytes with a stable sort, so two rows
//!   of one path keep their entry order: `path`, `type`, `enumeration`, `value`, `min`, `max`;
//! - `load_warnings`, the load's warning codes in load order, at most
//!   `oce_verify::MAX_LOAD_WARNINGS`, and `load_warnings_total`, the count before the cap: the
//!   vector receipt's two keys.
//!
//! A value is `{kind, value}` in `oce catalog`'s spelling (`catalog::value_json`), never JSON
//! `null`; a key the facade has no value for is `null`.
//!
//! **Exit** `0` with the load keys; `1` for a text or wire file with an error finding, with
//! `validate`'s report (`findings`, `stages`) and no load keys; `2` for every refusal, a CXF
//! document the engine refuses (`not-loadable`, with its codes) and a report over its bound. A
//! text or wire file whose only findings are warnings (stage 2's `stage-zero-hold`, decision 14
//! as amended for issue #879) loads: exit `0`, with `findings` and `stages` beside the load
//! keys, and the engine's warnings in `load_warnings`.
//!
//! **The bound** (ruling 8). The report spells every parameter path, and a document can spell a
//! long IRI once under a `@context` prefix that many rows then repeat, so what one run prints is
//! held to [`MAX_CHECK_REPORT_BYTES`]. The bound is enforced while the report is built: the
//! report without its rows is measured, then each row is spelled and its exact share of the
//! printed bytes added before the next is read. The first row that passes the bound ends the
//! collection, everything built is dropped, and the report carries one error,
//! `report-too-large`, and no load keys. Nothing reaches stdout before that decision.
//!
//! What the bound holds exactly is the bytes printed, never more than the bound. Memory is a
//! small multiple of them and is measured, not pinned: the rows are held as `serde_json` values
//! while they are collected, and the report is written from those values, so a run holds the
//! rows, their spelling and the document as printed at once. Measured on the bound test's
//! document in a debug build: 110 MB of peak resident memory for a report of 32 MiB, and 54 MB
//! for the run refused one byte past it.

use std::cmp::Ordering;

use oce_api::{Engine, LoadReport, Topology, Value as EngineValue};
use oce_verify::MAX_LOAD_WARNINGS;
use serde_json::{Value, json};

use super::catalog::{enumeration_of, value_json};
use super::catalog_params::type_name;
use super::id::{self, Stop};
use super::{Outcome, report_for};
use crate::report::Report;
use crate::{CheckArgs, Streams, codes};

/// The most bytes `oce check` prints: 32 MiB, four times `oce_api::MAX_CXF_BYTES` (check note,
/// ruling 8). A report that would be larger is refused as `report-too-large`, exit `2`.
pub const MAX_CHECK_REPORT_BYTES: usize = 32 * 1024 * 1024;

/// The command keys a loaded document's report carries, every one dropped from a report over
/// its bound.
const LOAD_KEYS: [&str; 7] = [
    "block_count",
    "content_id",
    "inputs",
    "load_warnings",
    "load_warnings_total",
    "outputs",
    "parameters",
];

/// Run `check`.
pub(crate) fn run(args: &CheckArgs, streams: &mut Streams<'_>) -> Outcome {
    let mut report = report_for("check", &args.file);
    report.set("form", Value::Null);
    let form = match id::form_of(&args.file, args.from) {
        Ok(form) => form,
        Err((code, detail)) => {
            report.error(code, detail, None);
            return refused(report);
        }
    };
    report.set("form", Value::from(id::form_name(form)));
    let namespace = args.namespace.as_deref();
    let cxf = match id::document(&args.file, namespace, form, streams, &mut report) {
        Ok(cxf) => cxf,
        // `validate`'s answer: the findings and `stages` are in the report.
        Err(Stop::Findings { .. }) => {
            report.verdict("error findings: the sequence does not load");
            return Outcome::judged(report);
        }
        Err(Stop::Refused) => return refused(report),
    };
    let loaded = id::load(&cxf).and_then(|(engine, load)| {
        id::content_id(&engine).map(|content_id| (engine, load, content_id))
    });
    drop(cxf);
    let (engine, load, content_id) = match loaded {
        Ok(loaded) => loaded,
        Err(refusal) => {
            refusal.record(&mut report);
            return refused(report);
        }
    };
    let loaded = Loaded {
        engine: &engine,
        load: &load,
        content_id,
    };
    match collect(&mut report, loaded, MAX_CHECK_REPORT_BYTES) {
        Ok(collected) => {
            report.verdict(format!(
                "{}; the report is {} bytes",
                collected.verdict, collected.bytes
            ));
            Outcome::judged(report)
        }
        Err(table) => {
            report.error(
                codes::REPORT_TOO_LARGE,
                format!(
                    "the load report passes the {MAX_CHECK_REPORT_BYTES} bytes `oce check` \
                     prints while listing {table}; nothing of it is printed"
                ),
                None,
            );
            refused(report)
        }
    }
}

/// A run that answered nothing: exit `2`, the report on stdout.
fn refused(mut report: Report) -> Outcome {
    report.verdict("refused");
    Outcome::judged(report)
}

/// What the load gave the report: the engine, its load report and the model's content id.
struct Loaded<'a> {
    engine: &'a Engine,
    load: &'a LoadReport,
    content_id: String,
}

/// What [`collect`] set: the human verdict, and the bytes the report is printed in.
#[derive(Debug)]
struct Collected {
    verdict: String,
    bytes: usize,
}

/// Set the load keys on `report`, holding the report as printed at exit `0` to `bound` bytes.
/// When a row would pass the bound, every load key is dropped again and the name of the table
/// it belongs to is returned.
fn collect(
    report: &mut Report,
    loaded: Loaded<'_>,
    bound: usize,
) -> Result<Collected, &'static str> {
    let collected = fill(report, loaded, bound);
    if collected.is_err() {
        for key in LOAD_KEYS {
            report.unset(key);
        }
    }
    collected
}

/// [`collect`], leaving the keys part-set when a row passes the bound.
fn fill(report: &mut Report, loaded: Loaded<'_>, bound: usize) -> Result<Collected, &'static str> {
    let Loaded {
        engine,
        load,
        content_id,
    } = loaded;
    let topology = engine.topology();
    let total = load.warnings.len();
    report.set("content_id", Value::from(content_id));
    report.set("block_count", Value::from(topology.blocks.len()));
    report.set("load_warnings_total", Value::from(total));
    for key in ["inputs", "outputs", "parameters", "load_warnings"] {
        report.set(key, Value::Array(Vec::new()));
    }
    // The report with every table empty, as it is printed at exit 0.
    let mut budget = Budget {
        spent: report.to_json(true).len(),
        bound,
    };
    if budget.spent > bound {
        return Err("the report's own keys");
    }
    let inputs = inputs(&topology, &mut budget).map_err(|Exceeded| "inputs")?;
    let mut outputs = outputs(&topology, &mut budget).map_err(|Exceeded| "outputs")?;
    let mut parameters = parameters(engine, &mut budget).map_err(|Exceeded| "parameters")?;
    let mut warnings = Rows::new(&mut budget);
    for warning in load.warnings.iter().take(MAX_LOAD_WARNINGS) {
        warnings
            .push(Value::from(warning.code.as_str()))
            .map_err(|Exceeded| "load_warnings")?;
    }
    let warnings = warnings.items;
    outputs.sort_by(by_path);
    parameters.sort_by(by_path);
    let verdict = format!(
        "loads: {} block(s), {} input(s), {} output(s), {} parameter(s), {total} load warning(s)",
        topology.blocks.len(),
        inputs.len(),
        outputs.len(),
        parameters.len(),
    );
    report.set("inputs", Value::Array(inputs));
    report.set("outputs", Value::Array(outputs));
    report.set("parameters", Value::Array(parameters));
    report.set("load_warnings", Value::Array(warnings));
    Ok(Collected {
        verdict,
        bytes: budget.spent,
    })
}

/// One row per boundary input, in the topology's order.
fn inputs(topology: &Topology, budget: &mut Budget) -> Result<Vec<Value>, Exceeded> {
    let mut rows = Rows::new(budget);
    for input in &topology.boundary_inputs {
        rows.push(json!({
            "display_unit": label(input.display_unit.as_deref()),
            "enumeration": enumeration_of(input.value_type),
            "max": input.max.as_ref().map_or(Value::Null, value_json),
            "min": input.min.as_ref().map_or(Value::Null, value_json),
            "path": &*input.path,
            "quantity": label(input.quantity.as_deref()),
            "type": type_name(input.value_type),
            "unit": label(input.unit.as_deref()),
        }))?;
    }
    Ok(rows.items)
}

/// One row per declared boundary output, in the topology's order (sorted by the caller).
fn outputs(topology: &Topology, budget: &mut Budget) -> Result<Vec<Value>, Exceeded> {
    let mut rows = Rows::new(budget);
    for output in &topology.boundary_outputs {
        rows.push(json!({
            "display_unit": label(output.display_unit.as_deref()),
            "driver_path": &*output.driver_path,
            "enumeration": enumeration_of(output.value_type),
            "path": &*output.path,
            "quantity": label(output.quantity.as_deref()),
            "type": type_name(output.value_type),
            "unit": label(output.unit.as_deref()),
        }))?;
    }
    Ok(rows.items)
}

/// One row per parameter-table row, in entry order (sorted by the caller). Each path is spelled
/// by `ParamTable::iter` as it is handed over, and the bound is checked before the next.
fn parameters(engine: &Engine, budget: &mut Budget) -> Result<Vec<Value>, Exceeded> {
    let mut rows = Rows::new(budget);
    for (path, value, attrs) in engine.params().iter() {
        rows.push(json!({
            "enumeration": enumeration_of(attrs.value_type),
            "max": static_bound(attrs.max),
            "min": static_bound(attrs.min),
            "path": path,
            "type": type_name(attrs.value_type),
            "value": value_json(&value),
        }))?;
    }
    Ok(rows.items)
}

/// A parameter's static bound (`ParamAttrs::min`, `max`, an `f64` whatever the parameter's
/// type) as a Real value, `null` where the class's rules give none.
fn static_bound(bound: Option<f64>) -> Value {
    bound.map_or(Value::Null, |bound| value_json(&EngineValue::Real(bound)))
}

/// A label as loaded, `null` where unset.
fn label(text: Option<&str>) -> Value {
    text.map_or(Value::Null, Value::from)
}

/// A row's `path`.
fn path_of(row: &Value) -> &str {
    row.get("path").and_then(Value::as_str).unwrap_or("")
}

/// Two rows in the order of their `path` bytes.
fn by_path(left: &Value, right: &Value) -> Ordering {
    path_of(left).as_bytes().cmp(path_of(right).as_bytes())
}

/// The report would pass its bound.
#[derive(Debug, PartialEq, Eq)]
struct Exceeded;

/// The bytes of the report as printed so far, and its bound.
#[derive(Debug)]
struct Budget {
    spent: usize,
    bound: usize,
}

/// The rows of one top-level array of the report, each charged to the budget as it is added.
struct Rows<'b> {
    items: Vec<Value>,
    budget: &'b mut Budget,
}

impl<'b> Rows<'b> {
    fn new(budget: &'b mut Budget) -> Self {
        Self {
            items: Vec::new(),
            budget,
        }
    }

    /// Charge `row` to the budget and keep it, or refuse it: a refused row is dropped and the
    /// budget is spent past its bound, so nothing more is added.
    fn push(&mut self, row: Value) -> Result<(), Exceeded> {
        let cost = element_bytes(&row).saturating_add(separator_bytes(self.items.is_empty()));
        self.budget.spent = self.budget.spent.saturating_add(cost);
        if self.budget.spent > self.budget.bound {
            return Err(Exceeded);
        }
        self.items.push(row);
        Ok(())
    }
}

/// What an element adds to a top-level array of the report beside its own bytes, as
/// `serde_json`'s pretty writer prints it with two-space indentation: the first turns `[]` into
/// `[`, a line feed and four spaces before it, and a line feed and two spaces before `]` (8 bytes
/// in all); each later one a comma, a line feed and four spaces (6).
fn separator_bytes(first: bool) -> usize {
    if first { 8 } else { 6 }
}

/// The bytes `row` takes as an element of a top-level array of the report: its pretty spelling,
/// each line after the first indented four spaces more than standalone, as the array nests it.
/// A row that cannot be spelled (never expected of a `Value`) costs everything, so it is refused.
fn element_bytes(row: &Value) -> usize {
    serde_json::to_string_pretty(row).map_or(usize::MAX, |text| {
        let lines_after_the_first = text.bytes().filter(|&b| b == b'\n').count();
        text.len().saturating_add(4 * lines_after_the_first)
    })
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
