//! Frames of the classes that hold an exponential decay in their state, observed bit for bit in
//! every strict-bit cell.
//!
//! `CDL.Reals.Derivative`, `LimitSlewRate` and `Ramp` carry their state over an interval by the
//! exact response to the input held over it, which puts `expm1` into a value that every later frame
//! reads (issue #1213; decision D4 of `docs/design/block-wise-hold.md`). `functions.rs` observes the
//! function; this table observes the classes, as a document the engine loads and drives.
//!
//! They are not signals of `corpus.json`. That file is one capture, taken at one Git revision,
//! whose inventory the retained archives must match signal for signal; its oracle column is the
//! Tier-A goldens, and these classes' goldens may only be accepted after the cells agree here.
//!
//! `held_inputs.tsv` holds each frame with two words. `reference` is the exact continuous-time
//! answer rounded once, from `derive_held_inputs.py` beside it, which shares no code with the engine
//! or `libm`. `observed` is what the engine returned when the table was captured. Every cell must
//! return `observed` exactly, a NaN as a NaN, and `observed` may differ from `reference` by the
//! number of units its scenario states. The table is never re-blessed:
//! `OCE_STRICT_HELD_INPUTS_OUT` writes a capture to a new file and refuses an existing one.

use super::evidence;
use crate::block_harness::{self, B, BlockCase, Param, ParamValue, Port, R, SignalKind, case};
use oce_conformance::CombiTimeTable;

/// One model of the table and what its rows must show.
struct Scenario {
    model: BlockCase,
    /// What the state must be seen to do over some interval of the scenario, as the script names it.
    required: &'static [&'static str],
    frames: usize,
    /// How far an observation may lie from its reference, in units in the last place of the
    /// reference: the errors of the steps and of the arithmetic of the output, a few units over the
    /// whole scenario. A decay is computed as the distance covered from its start, so what is left of
    /// a large start after some time constants keeps the error of the start. `derivative-decay` emits
    /// such a remainder.
    units: u64,
}

const REAL_Y: &[Port] = &[Port { name: "y", kind: R }];
const DERIVATIVE_INPUTS: &[Port] = &[
    Port { name: "k", kind: R },
    Port { name: "T", kind: R },
    Port { name: "u", kind: R },
];
const LIMIT_SLEW_RATE_INPUTS: &[Port] = &[Port { name: "u", kind: R }];
const RAMP_INPUTS: &[Port] = &[
    Port { name: "u", kind: R },
    Port {
        name: "active",
        kind: B,
    },
];

const fn real(name: &'static str, value: &'static str) -> Param {
    Param {
        name,
        value: ParamValue::Real(value),
    }
}

const fn derivative(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(
        slug,
        "CDL.Reals.Derivative",
        "",
        DERIVATIVE_INPUTS,
        params,
        REAL_Y,
    )
}

const fn limit_slew_rate(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(
        slug,
        "CDL.Reals.LimitSlewRate",
        "",
        LIMIT_SLEW_RATE_INPUTS,
        params,
        REAL_Y,
    )
}

const fn ramp(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(slug, "CDL.Reals.Ramp", "", RAMP_INPUTS, params, REAL_Y)
}

const SCENARIOS: &[Scenario] = &[
    Scenario {
        model: derivative("derivative-decay", &[real("y_start", "0.25")]),
        required: &["start", "decay", "complete"],
        frames: 11,
        units: 32,
    },
    Scenario {
        model: derivative(
            "derivative-floored-time-constant",
            &[real("y_start", "0.0")],
        ),
        required: &["start", "steady", "decay", "complete"],
        frames: 7,
        units: 4,
    },
    Scenario {
        model: derivative("derivative-overflow", &[real("y_start", "0.0")]),
        required: &["start", "decay", "infinite", "complete", "nan"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-switch",
            &[
                real("raisingSlewRate", "0.7"),
                real("fallingSlewRate", "-0.3"),
                real("Td", "10.0"),
            ],
        ),
        required: &["start", "limited", "switch", "switch-complete", "decay"],
        frames: 12,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-lag",
            &[
                real("raisingSlewRate", "1.0"),
                real("fallingSlewRate", "-1.0"),
                real("Td", "10.0"),
            ],
        ),
        required: &["start", "decay", "complete"],
        frames: 8,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-extremes",
            &[
                real("raisingSlewRate", "1.0e307"),
                real("fallingSlewRate", "-2.0e307"),
                real("Td", "1.0"),
            ],
        ),
        required: &["start", "limited", "switch", "nan"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: ramp(
            "ramp-active",
            &[
                real("raisingSlewRate", "0.5"),
                real("fallingSlewRate", "-0.25"),
                real("Td", "2.0"),
            ],
        ),
        required: &["inactive", "reinitialised", "limited", "switch", "decay"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: ramp(
            "ramp-default-time-constant",
            &[
                real("raisingSlewRate", "1.0"),
                real("fallingSlewRate", "-1.0"),
                real("Td", "0.001"),
            ],
        ),
        required: &["limited", "switch", "decay", "complete", "nan"],
        frames: 12,
        units: 4,
    },
];

/// One frame of one scenario.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    scenario: String,
    /// What the exact solution did over the interval that ends at this frame.
    case: String,
    time: String,
    /// The class's inputs in connector order; a Boolean is a zero or a one.
    inputs: Vec<String>,
    reference: String,
    observed: String,
}

/// The table: its comment header, kept verbatim, and its rows in order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Table {
    comments: Vec<String>,
    rows: Vec<Row>,
}

const COLUMNS: &str = "scenario\tcase\ttime\tinputs\treference\tobserved";
const MAX_BYTES: usize = 64 * 1024;

fn read() -> Table {
    let path =
        evidence::root().join("crates/oce-conformance/tests/fixtures/strict_bits/held_inputs.tsv");
    let text = std::fs::read_to_string(path).expect("pinned frame table must exist");
    load(&text).expect("valid pinned frame table")
}

fn load(text: &str) -> Result<Table, String> {
    let table = parse(text)?;
    validate(&table)?;
    Ok(table)
}

/// Parses the canonical text and refuses anything [`encode`] would not write back byte for byte.
fn parse(text: &str) -> Result<Table, String> {
    if text.len() > MAX_BYTES {
        return Err("bounded table".into());
    }
    let body = text.strip_suffix('\n').ok_or("missing final newline")?;
    let mut lines = body.split('\n');
    let mut comments = Vec::new();
    let columns = loop {
        let line = lines.next().ok_or("missing column line")?;
        match line.strip_prefix("# ") {
            Some(comment) => comments.push(comment.to_owned()),
            None => break line,
        }
    };
    if columns != COLUMNS {
        return Err(format!("column line {columns:?}"));
    }
    let mut rows = Vec::new();
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        let [scenario, case, time, inputs, reference, observed] = fields[..] else {
            return Err(format!("row {line:?} needs six fields"));
        };
        rows.push(Row {
            scenario: scenario.to_owned(),
            case: case.to_owned(),
            time: time.to_owned(),
            inputs: inputs.split(',').map(str::to_owned).collect(),
            reference: reference.to_owned(),
            observed: observed.to_owned(),
        });
    }
    let table = Table { comments, rows };
    if encode(&table) != text {
        return Err("noncanonical table encoding".into());
    }
    Ok(table)
}

fn encode(table: &Table) -> String {
    let mut text = String::new();
    for comment in &table.comments {
        text.push_str(&format!("# {comment}\n"));
    }
    text.push_str(COLUMNS);
    text.push('\n');
    for row in &table.rows {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            row.scenario,
            row.case,
            row.time,
            row.inputs.join(","),
            row.reference,
            row.observed
        ));
    }
    text
}

/// The units in the last place between two values of the same sign; a NaN is no distance from a NaN.
/// `None` for a NaN against a number, an infinity against anything else, and across a sign.
fn units_apart(reference: f64, observed: f64) -> Option<u64> {
    if reference.is_nan() && observed.is_nan() {
        return Some(0);
    }
    let (r, o) = (reference.to_bits(), observed.to_bits());
    if r == o {
        return Some(0);
    }
    (reference.is_finite() && observed.is_finite() && r >> 63 == o >> 63).then(|| r.abs_diff(o))
}

/// The rows of each scenario, which must be every scenario of [`SCENARIOS`] in order.
fn by_scenario(table: &Table) -> Result<Vec<&[Row]>, String> {
    let groups: Vec<&[Row]> = table
        .rows
        .chunk_by(|a, b| a.scenario == b.scenario)
        .collect();
    let names: Vec<&str> = groups
        .iter()
        .map(|rows| rows[0].scenario.as_str())
        .collect();
    let expected: Vec<&str> = SCENARIOS.iter().map(|s| s.model.slug).collect();
    if names != expected {
        return Err(format!("scenario order {names:?}"));
    }
    Ok(groups)
}

fn validate(table: &Table) -> Result<(), String> {
    for (scenario, rows) in SCENARIOS.iter().zip(by_scenario(table)?) {
        let name = scenario.model.slug;
        if rows.len() != scenario.frames {
            return Err(format!("{name}: {} frames", rows.len()));
        }
        for case in scenario.required {
            if !rows.iter().any(|row| row.case == *case) {
                return Err(format!("{name}: required case {case} missing"));
            }
        }
        let mut previous = f64::NEG_INFINITY;
        for row in rows {
            let at = format!("{name} at {}", row.time);
            let time = evidence::value(&row.time).map_err(|e| format!("{at}: time {e}"))?;
            if !time.is_finite() || time <= previous {
                return Err(format!("{at}: time does not increase"));
            }
            previous = time;
            if row.inputs.len() != scenario.model.inputs.len() {
                return Err(format!("{at}: {} inputs", row.inputs.len()));
            }
            for (word, port) in row.inputs.iter().zip(scenario.model.inputs) {
                let value = evidence::value(word).map_err(|e| format!("{at}: input {e}"))?;
                let boolean = [0.0_f64.to_bits(), 1.0_f64.to_bits()].contains(&value.to_bits());
                if port.kind == SignalKind::Boolean && !boolean {
                    return Err(format!("{at}: {} is not a Boolean", port.name));
                }
            }
            let reference =
                evidence::value(&row.reference).map_err(|e| format!("{at}: reference {e}"))?;
            let observed =
                evidence::value(&row.observed).map_err(|e| format!("{at}: observed {e}"))?;
            if units_apart(reference, observed).is_none_or(|units| units > scenario.units) {
                return Err(format!(
                    "{at}: observed {} is more than {} units from reference {}",
                    row.observed, scenario.units, row.reference
                ));
            }
        }
    }
    Ok(())
}

/// Drives one scenario's times and inputs through the facade, in Reference execution, and returns
/// the output of every frame.
fn drive(model: &BlockCase, rows: &[Row]) -> Vec<f64> {
    let value = |word: &String| evidence::value(word).unwrap();
    let mut names = vec!["time".to_owned()];
    names.extend(model.inputs.iter().map(|port| port.name.to_owned()));
    names.push(model.outputs[0].name.to_owned());
    let frames = CombiTimeTable {
        name: "tab1".into(),
        n_rows: rows.len(),
        n_cols: names.len(),
        data: rows
            .iter()
            .flat_map(|row| {
                std::iter::once(&row.time)
                    .chain(&row.inputs)
                    .chain(std::iter::once(&row.observed))
                    .map(value)
            })
            .collect(),
        col_names: Some(names),
    };
    let run =
        block_harness::drive_case_with_external_reference(model, "strict-bit-held-inputs", &frames);
    let times: Vec<u64> = run.trace.times.iter().map(|t| t.to_bits()).collect();
    let expected: Vec<u64> = rows.iter().map(|row| value(&row.time).to_bits()).collect();
    assert_eq!(times, expected, "{}: every row is one frame", model.slug);
    run.trace
        .column(&block_harness::output_point(model, 0))
        .unwrap()
        .values
        .clone()
}

/// The table with `observed` replaced by this process's bits, raw NaN payloads included.
fn capture(table: &Table) -> Table {
    let observed = SCENARIOS
        .iter()
        .zip(by_scenario(table).unwrap())
        .flat_map(|(scenario, rows)| drive(&scenario.model, rows));
    let mut captured = table.clone();
    for (row, value) in captured.rows.iter_mut().zip(observed) {
        row.observed = evidence::word(value);
    }
    captured
}

/// The rows of `pinned` that `captured` does not reproduce: exact bits, a NaN matching any NaN.
fn mismatches(pinned: &Table, captured: &Table) -> Vec<usize> {
    (0..pinned.rows.len())
        .filter(|i| !evidence::equal(&pinned.rows[*i].observed, &captured.rows[*i].observed))
        .collect()
}

#[test]
fn this_cell_returns_every_pinned_frame_of_the_held_input_classes() {
    let table = read();
    let captured = capture(&table);
    let mismatches = mismatches(&table, &captured);
    assert!(
        mismatches.is_empty(),
        "adjudicate before any claim changes; never re-bless: {:#?}",
        mismatches
            .iter()
            .map(|i| format!(
                "{:?}: this cell {}",
                table.rows[*i], captured.rows[*i].observed
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn capture_held_input_frames_without_reblessing_the_reference() {
    let table = read();
    let first = capture(&table);
    // Raw bits, NaN payloads included, repeat within one process.
    assert_eq!(first, capture(&table), "same-process repeat drift");
    if let Some(path) = std::env::var_os("OCE_STRICT_HELD_INPUTS_OUT") {
        let path = evidence::root().join(path);
        assert!(
            !path.exists(),
            "never overwrite the pinned table or a capture"
        );
        std::fs::write(path, encode(&first)).unwrap();
    }
}

#[test]
fn a_one_unit_change_to_any_pinned_frame_is_reported() {
    let table = read();
    let captured = capture(&table);
    for (i, row) in table.rows.iter().enumerate() {
        let observed = evidence::value(&row.observed).unwrap();
        // One unit toward zero for a finite non-zero word, the other zero for a zero, the largest
        // finite value for an infinity and an infinity for a NaN: each is a different word.
        let changed = if observed.is_nan() {
            f64::INFINITY
        } else if observed.is_infinite() {
            f64::MAX.copysign(observed)
        } else if observed == 0.0 {
            -observed
        } else {
            f64::from_bits(observed.to_bits() - 1)
        };
        let mut mutated = table.clone();
        mutated.rows[i].observed = evidence::word(changed);
        assert_eq!(
            mismatches(&mutated, &captured),
            [i],
            "{row:?}: mutation escaped or spread"
        );
    }
}

/// The state is carried by the input of the frame before: a changed input shows from the next frame
/// on, in this table's own frames, and not in the output of its own frame. (`Derivative` reads its
/// own `u` in the output as well, so the two limiters show it alone.)
#[test]
fn a_limiter_frame_shows_a_changed_input_only_from_the_next_frame_on() {
    let table = read();
    for (scenario, rows) in SCENARIOS.iter().zip(by_scenario(&table).unwrap()) {
        let class = scenario.model.class_path;
        if class == "CDL.Reals.Derivative" {
            continue;
        }
        let original = drive(&scenario.model, rows);
        let moving = rows
            .iter()
            .position(|row| row.case == "limited" || row.case == "decay")
            .expect("the state moves somewhere in every scenario");
        // The interval ends at `moving`; the frame before it supplied its input. The opposite
        // target makes the state go the other way.
        let supplied = moving - 1;
        let mut changed = rows.to_vec();
        let u = evidence::value(&rows[supplied].inputs[0]).unwrap();
        changed[supplied].inputs[0] = evidence::word(-u);
        let moved = drive(&scenario.model, &changed);
        let first = (0..rows.len())
            .find(|i| original[*i].to_bits() != moved[*i].to_bits())
            .unwrap();
        assert_eq!(first, moving, "{}", scenario.model.slug);
    }
}

#[test]
fn the_table_rules_refuse_a_drifted_answer_and_lost_coverage() {
    let table = read();
    let text = encode(&table);
    assert_eq!(load(&text).unwrap(), table);
    let refuse = |mutate: &dyn Fn(&mut Table), expected: &str| {
        let mut mutated = table.clone();
        mutate(&mut mutated);
        let error = load(&encode(&mutated)).unwrap_err();
        assert!(error.contains(expected), "{error}");
    };
    let decay = table.rows.iter().position(|r| r.case == "decay").unwrap();
    let reference = evidence::value(&table.rows[decay].reference).unwrap();
    let far = f64::from_bits(reference.to_bits() + SCENARIOS[0].units + 1);
    refuse(
        &|t| t.rows[decay].observed = evidence::word(far),
        "more than 32 units",
    );
    refuse(
        &|t| t.rows[decay].observed = evidence::word(f64::NAN),
        "more than 32 units",
    );
    refuse(
        &|t| t.rows[decay].observed = evidence::word(-reference),
        "more than 32 units",
    );
    refuse(&|t| t.rows[decay].observed = "finite:0".into(), "observed");
    refuse(
        &|t| {
            t.rows
                .iter_mut()
                .filter(|r| r.case == "switch")
                .for_each(|r| r.case = "decay".into());
        },
        "limit-slew-rate-switch: required case switch missing",
    );
    refuse(
        &|t| drop(t.rows.remove(decay)),
        "derivative-decay: 10 frames",
    );
    refuse(
        &|t| t.rows.retain(|r| r.scenario != "ramp-active"),
        "scenario order",
    );
    refuse(&|t| t.rows.reverse(), "scenario order");
    refuse(&|t| t.rows.swap(1, 2), "time does not increase");
    refuse(&|t| drop(t.rows[0].inputs.pop()), "2 inputs");
    let ramp = table
        .rows
        .iter()
        .position(|r| r.scenario == "ramp-active")
        .unwrap();
    refuse(
        &|t| t.rows[ramp].inputs[1] = evidence::word(2.0),
        "active is not a Boolean",
    );
    // Broken encodings.
    assert!(load(text.trim_end()).is_err());
    assert!(load(&text.replacen("\n", "\n\n", 1)).is_err());
    assert!(load(&text.replacen('\t', " ", 1)).is_err());
    assert!(load(&text.replacen("\tfinite:4", "\tFINITE:4", 1)).is_err());
}
