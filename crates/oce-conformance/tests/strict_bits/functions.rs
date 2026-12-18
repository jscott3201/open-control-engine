//! The pinned maths functions no block calls yet, observed bit for bit in every strict-bit cell.
//!
//! `expm1` and `log1p` joined `oce-blocks`' `math` module ahead of the classes that will call them
//! (issue #1209; decision D3 of `docs/design/block-wise-hold.md`). Until a block calls them there is
//! no block signal to put in `corpus.json`; those signals come with the classes (decision D4). This
//! table observes the functions themselves. `oce_blocks::math::{expm1, log1p}` re-export
//! `libm::{expm1, log1p}` (a `use`, not a wrapper), the very items called here, so these are the
//! bits a block calling `math::expm1` gets.
//!
//! `functions.tsv` holds each input with two words. `reference` is the correctly rounded value,
//! from `derive_functions.py` beside it, which computes with Python's `decimal` and shares no code
//! with the engine or `libm`. `observed` is what the pinned `libm` 0.2.16 returned when the table
//! was captured. Every cell must return `observed` exactly, a NaN as a NaN (the cross-cell rule of
//! the corpus), and `observed` may differ from `reference` by one unit in the last place at most,
//! which the error bound of the `libm` sources (below one unit) allows. The table is never
//! re-blessed: `OCE_STRICT_FUNCTIONS_OUT` writes a capture to a new file and refuses an existing
//! one, as the corpus capture does.

use super::evidence;
use std::path::PathBuf;

/// A function the table observes, named as `libm` and C name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Function {
    /// `e^x - 1`.
    Expm1,
    /// `ln(1 + x)`.
    Log1p,
}

impl Function {
    const ALL: [Self; 2] = [Self::Expm1, Self::Log1p];

    fn name(self) -> &'static str {
        match self {
            Self::Expm1 => "expm1",
            Self::Log1p => "log1p",
        }
    }

    fn parse(name: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|function| function.name() == name)
            .ok_or_else(|| format!("unknown function {name:?}"))
    }

    /// The pinned implementation: the item `oce_blocks::math` re-exports.
    pub(super) fn evaluate(self, x: f64) -> f64 {
        match self {
            Self::Expm1 => libm::expm1(x),
            Self::Log1p => libm::log1p(x),
        }
    }
}

/// One input of one function with its reference and its pinned observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub function: Function,
    /// Why the input is in the table: a special value, a side of a branch threshold, a spread.
    pub case: String,
    pub input: String,
    pub reference: String,
    pub observed: String,
}

/// The table: its comment header, kept verbatim, and its rows in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Table {
    pub comments: Vec<String>,
    pub rows: Vec<Row>,
}

const COLUMNS: &str = "function\tcase\tinput\treference\tobserved";
const MAX_BYTES: usize = 64 * 1024;
const MAX_ROWS_PER_FUNCTION: usize = 256;

/// Inputs every function's rows must hold: both zeros, both infinities and the smallest
/// subnormals. A NaN input is required separately (any payload).
const REQUIRED_INPUTS: [u64; 6] = [
    0,
    1 << 63,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    1,
    (1 << 63) | 1,
];

/// The cases that put an input on each side of a branch threshold of the pinned sources
/// (`libm` 0.2.16 `src/math/expm1.rs` and `src/math/log1p.rs`); `derive_functions.py` finds each
/// threshold. A table that loses one fails, so a regenerated table keeps the coverage.
const THRESHOLD_CASES: [(Function, &[&str]); 2] = [
    (
        Function::Expm1,
        &[
            "below-2^-54-returns-x",
            "at-2^-54-polynomial",
            "half-ln2-unreduced",
            "half-ln2-reduced",
            "k1-reduced-below-quarter",
            "k1-reduced-at-quarter",
            "one-and-half-ln2-fixed-k",
            "one-and-half-ln2-rounded-k",
            "k-19",
            "k-20",
            "below-56-ln2",
            "at-56-ln2",
            "k-56",
            "k-57",
            "k-1023",
            "k-1024",
            "overflow-threshold",
            "overflow-above-threshold",
        ],
    ),
    (
        Function::Log1p,
        &[
            "minus-one",
            "below-minus-one",
            "above-minus-one",
            "below-2^-53-returns-x",
            "at-2^-53-polynomial",
            "sqrt2-minus-1-exact-f",
            "sqrt2-minus-1-reduced",
            "negative-exact-f",
            "negative-reduced",
            "k-1",
            "k-2",
            "k-53",
            "k-54",
        ],
    ),
];

pub(super) fn path() -> PathBuf {
    evidence::root().join("crates/oce-conformance/tests/fixtures/strict_bits/functions.tsv")
}

pub(super) fn read() -> Table {
    let text = std::fs::read_to_string(path()).expect("pinned function table must exist");
    load(&text).expect("valid pinned function table")
}

/// [`parse`], then [`validate`].
pub(super) fn load(text: &str) -> Result<Table, String> {
    let table = parse(text)?;
    validate(&table)?;
    Ok(table)
}

/// Parses the canonical text: `# ` comment lines, the column line, then one tab-separated row per
/// line, each line ending in a newline. Refuses anything else, including a table whose bytes are
/// not exactly what [`encode`] writes back.
pub(super) fn parse(text: &str) -> Result<Table, String> {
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
        let [function, case, input, reference, observed] = fields[..] else {
            return Err(format!("row {line:?} needs five fields"));
        };
        rows.push(Row {
            function: Function::parse(function)?,
            case: case.to_owned(),
            input: input.to_owned(),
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

pub(super) fn encode(table: &Table) -> String {
    let mut text = String::new();
    for comment in &table.comments {
        text.push_str(&format!("# {comment}\n"));
    }
    text.push_str(COLUMNS);
    text.push('\n');
    for row in &table.rows {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            row.function.name(),
            row.case,
            row.input,
            row.reference,
            row.observed
        ));
    }
    text
}

/// True when `observed` is `reference` or one of its two neighbours of the same sign: a NaN only
/// for a NaN, an infinity only for itself, and a zero only for a zero of its own sign or the
/// smallest subnormal of that sign.
pub(super) fn within_one_unit(reference: f64, observed: f64) -> bool {
    if reference.is_nan() || observed.is_nan() {
        return reference.is_nan() && observed.is_nan();
    }
    if reference.is_infinite() || observed.is_infinite() {
        return reference.to_bits() == observed.to_bits();
    }
    let (r, o) = (reference.to_bits(), observed.to_bits());
    r >> 63 == o >> 63 && r.abs_diff(o) <= 1
}

/// The table's rules: canonical words, known cases, rows grouped by function in [`Function::ALL`]
/// order, each input once per function, the required inputs and threshold cases present, and every
/// observation within one unit of its reference.
pub(super) fn validate(table: &Table) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut order = 0;
    for row in &table.rows {
        let position = Function::ALL
            .iter()
            .position(|function| *function == row.function)
            .unwrap();
        if position < order {
            return Err(format!(
                "{}: rows out of function order",
                row.function.name()
            ));
        }
        order = position;
        let at = format!("{}({})", row.function.name(), row.input);
        if row.case.is_empty()
            || !row
                .case
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'^')
        {
            return Err(format!("{at}: case name {:?}", row.case));
        }
        let input = evidence::value(&row.input).map_err(|e| format!("{at}: input {e}"))?;
        let reference =
            evidence::value(&row.reference).map_err(|e| format!("{at}: reference {e}"))?;
        let observed = evidence::value(&row.observed).map_err(|e| format!("{at}: observed {e}"))?;
        if !seen.insert((position, input.to_bits())) {
            return Err(format!("{at}: duplicate input"));
        }
        if !within_one_unit(reference, observed) {
            return Err(format!(
                "{at}: observed {} is more than one unit from reference {}",
                row.observed, row.reference
            ));
        }
    }
    for function in Function::ALL {
        let rows: Vec<&Row> = table
            .rows
            .iter()
            .filter(|row| row.function == function)
            .collect();
        let name = function.name();
        if rows.is_empty() || rows.len() > MAX_ROWS_PER_FUNCTION {
            return Err(format!("{name}: {} rows", rows.len()));
        }
        let inputs: Vec<f64> = rows
            .iter()
            .map(|row| evidence::value(&row.input).unwrap())
            .collect();
        for bits in REQUIRED_INPUTS {
            if !inputs.iter().any(|x| x.to_bits() == bits) {
                return Err(format!("{name}: required input {bits:016x} missing"));
            }
        }
        if !inputs.iter().any(|x| x.is_nan()) {
            return Err(format!("{name}: a NaN input is required"));
        }
        let (_, cases) = THRESHOLD_CASES
            .iter()
            .find(|(owner, _)| *owner == function)
            .unwrap();
        for case in *cases {
            if !rows.iter().any(|row| row.case == *case) {
                return Err(format!("{name}: threshold case {case} missing"));
            }
        }
    }
    Ok(())
}

/// The rows whose observation `evaluate` does not reproduce, with the word it returned: exact bits,
/// a NaN matching any NaN (the corpus's cross-cell rule).
pub(super) fn mismatches(
    table: &Table,
    evaluate: impl Fn(Function, f64) -> f64,
) -> Vec<(usize, String)> {
    table
        .rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let input = evidence::value(&row.input).unwrap();
            let actual = evidence::word(evaluate(row.function, input));
            (!evidence::equal(&row.observed, &actual)).then_some((i, actual))
        })
        .collect()
}

/// The table with `observed` replaced by this process's bits, raw NaN payloads included.
pub(super) fn capture(table: &Table) -> Table {
    let mut captured = table.clone();
    for row in &mut captured.rows {
        let input = evidence::value(&row.input).unwrap();
        row.observed = evidence::word(row.function.evaluate(input));
    }
    captured
}

#[test]
fn pinned_function_table_is_canonical_and_within_one_unit_of_its_decimal_reference() {
    // read() refuses a table that breaks a rule of validate(); the counts pin its size, so a row
    // cannot go missing without a deliberate change here.
    let table = read();
    let count = |function| {
        table
            .rows
            .iter()
            .filter(|row| row.function == function)
            .count()
    };
    assert_eq!((count(Function::Expm1), count(Function::Log1p)), (96, 82));
}

#[test]
fn this_cell_returns_every_pinned_function_word() {
    let table = read();
    let mismatches = mismatches(&table, Function::evaluate);
    assert!(
        mismatches.is_empty(),
        "adjudicate before any claim changes; never re-bless: {:#?}",
        mismatches
            .iter()
            .map(|(i, actual)| {
                let row = &table.rows[*i];
                format!(
                    "{}({}) [{}]: pinned {}, this cell {actual}",
                    row.function.name(),
                    row.input,
                    row.case,
                    row.observed
                )
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn capture_function_bits_without_reblessing_the_reference() {
    let table = read();
    let first = capture(&table);
    let second = capture(&table);
    // Raw bits, NaN payloads included, repeat within one process.
    assert_eq!(first, second, "same-process repeat drift");
    if let Some(path) = std::env::var_os("OCE_STRICT_FUNCTIONS_OUT") {
        let path = evidence::root().join(path);
        assert!(
            !path.exists(),
            "never overwrite the pinned table or a capture"
        );
        std::fs::write(path, encode(&first)).unwrap();
    }
}

#[test]
fn a_one_unit_change_to_any_pinned_function_word_is_reported() {
    let table = read();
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
        let reported = mismatches(&mutated, Function::evaluate);
        assert_eq!(
            reported.iter().map(|(at, _)| *at).collect::<Vec<_>>(),
            [i],
            "{}({}): mutation escaped or spread",
            row.function.name(),
            row.input
        );
        assert!(evidence::equal(&reported[0].1, &row.observed));
    }
}

#[test]
fn the_table_rules_refuse_drift_beyond_one_unit_and_lost_coverage() {
    let table = read();
    let text = encode(&table);
    let refuse = |mutated: Table, expected: &str| {
        let error = validate(&mutated).unwrap_err();
        assert!(error.contains(expected), "{error}");
    };
    let first_finite = table
        .rows
        .iter()
        .position(|row| row.input.starts_with("finite:") && row.reference.starts_with("finite:"))
        .unwrap();
    let reference = evidence::value(&table.rows[first_finite].reference).unwrap();
    // Two units from the reference.
    let mut mutated = table.clone();
    mutated.rows[first_finite].observed = evidence::word(f64::from_bits(reference.to_bits() + 2));
    refuse(mutated, "more than one unit");
    // A NaN observed for a finite reference, and a zero of the other sign.
    let mut mutated = table.clone();
    mutated.rows[first_finite].observed = evidence::word(f64::NAN);
    refuse(mutated, "more than one unit");
    let zero = table
        .rows
        .iter()
        .position(|row| row.input == "+zero:0000000000000000")
        .unwrap();
    let mut mutated = table.clone();
    mutated.rows[zero].observed = "-zero:8000000000000000".into();
    refuse(mutated, "more than one unit");
    // A duplicated input, a lost required input and a lost threshold case.
    let mut mutated = table.clone();
    let duplicate = mutated.rows[first_finite].clone();
    mutated.rows.insert(first_finite, duplicate);
    refuse(mutated, "duplicate input");
    let mut mutated = table.clone();
    mutated.rows.remove(zero);
    refuse(mutated, "required input 0000000000000000 missing");
    let mut mutated = table.clone();
    mutated.rows.retain(|row| row.case != "k-1024");
    refuse(mutated, "threshold case k-1024 missing");
    // Rows out of function order.
    let mut mutated = table.clone();
    mutated.rows.reverse();
    refuse(mutated, "out of function order");
    // Noncanonical words, an unknown function and broken encodings are refused on load.
    assert!(load(&text.replacen("\tfinite:", "\tfinite:0x", 1)).is_err());
    assert!(load(&text.replacen("\tfinite:3", "\tFINITE:3", 1)).is_err());
    assert!(load(&text.replacen("\t", " ", 1)).is_err());
    assert!(load(&text.replacen("\n", "\n\n", 1)).is_err());
    assert!(load(text.trim_end()).is_err());
    assert!(load(&text.replacen("\nexpm1\t", "\nexp\t", 1)).is_err());
    assert_eq!(load(&text).unwrap(), table);
}

#[test]
fn one_unit_means_a_neighbour_of_the_same_sign() {
    let one = 1.0_f64;
    let up = f64::from_bits(one.to_bits() + 1);
    let down = f64::from_bits(one.to_bits() - 1);
    assert!(within_one_unit(one, one) && within_one_unit(one, up) && within_one_unit(one, down));
    assert!(!within_one_unit(one, f64::from_bits(one.to_bits() + 2)));
    assert!(within_one_unit(0.0, f64::from_bits(1)));
    assert!(!within_one_unit(0.0, -0.0) && !within_one_unit(-0.0, f64::from_bits(1)));
    assert!(!within_one_unit(f64::MAX, f64::INFINITY));
    assert!(within_one_unit(f64::INFINITY, f64::INFINITY));
    assert!(within_one_unit(f64::NAN, -f64::NAN) && !within_one_unit(f64::NAN, 0.0));
}
