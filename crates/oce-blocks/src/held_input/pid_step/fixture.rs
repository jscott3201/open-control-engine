//! The fixture of the PID step, and how an error against it is measured.
//!
//! `tests/fixtures/held_input/pid_step.jsonl` is the output of
//!
//! ```text
//! python3 tools/pid-held-input-step/fuzz.py --cases 100 --jobs 1 --fixtures <file>
//! ```
//!
//! byte for byte, with the script's fixed seed (1207): the named regression cases, then 100 random
//! cases of each stratum, 2,239 lines. (`--jobs 1` fixes the order of the lines within a stratum;
//! with more jobs they are the same lines in another order. The random draws go through the
//! platform's `log10` and `pow`, so another platform may draw other inputs. The file holds the
//! inputs, so nothing here depends on that.)
//!
//! Each row holds its inputs as the sixteen hex digits of their bit patterns, and the two states
//! after the step from `oracle.py`: exact rationals, decimal exponentials and the textbook closed
//! forms, which share no code and no reformulation with the listing, as decimals of 41 digits.
//! They are read here as the nearest doubles, so an error below about `1e-16` of its scale is the
//! rounding of the reference and not a measurement.

use serde_json::Value;

use super::integer_products::Magnitude;
use super::{PidStates, PidStepParameters, pid_step};

const ROWS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/held_input/pid_step.jsonl"
));

/// The bound on an integrator state's error, relative to [`Row::integrator_scale`] (section 8 of
/// the note).
pub(super) const INTEGRATOR_TOLERANCE: f64 = 1e-11;
/// The bound on a filter state's error, relative to the largest of the error and the filter states.
pub(super) const FILTER_TOLERANCE: f64 = 1e-13;

/// What the exact response of a row is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Exact {
    /// An ordinary integrator state.
    Ordinary(f64),
    /// An integrator state beyond the double range: the infinity of its sign.
    BeyondRange(f64),
    /// Rule R: a term of the block is not representable, and the integrator state is a NaN. The
    /// file holds no states for such a row.
    RuleR,
}

/// One step of the fixture. Every row has the integral part.
#[derive(Clone, Debug)]
pub(super) struct Row {
    /// The name of a regression case, or of the row's stratum.
    pub(super) case: String,
    pub(super) parameters: PidStepParameters,
    pub(super) e: f64,
    pub(super) states: PidStates,
    pub(super) h: f64,
    pub(super) exact: Exact,
    /// The exact filter state, for a row with the derivative part outside rule R.
    pub(super) filter: Option<f64>,
}

fn read(line: &str) -> Row {
    let row: Value = serde_json::from_str(line).expect("a JSON object");
    let text = |key: &str| {
        row[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key} of {row}"))
    };
    let word = |key: &str| {
        assert_eq!(text(key).len(), 16, "{key} of {row}");
        f64::from_bits(u64::from_str_radix(text(key), 16).expect("16 hex digits"))
    };
    // A decimal beyond the double range reads as the infinity of its sign.
    let decimal = |key: &str| text(key).parse::<f64>().expect("a decimal");
    let with_d = row["with_d"].as_bool().expect("with_d");
    let exact = match text("status") {
        "ok" => Exact::Ordinary(decimal("x_i_exact")),
        "unrepresentable" => Exact::BeyondRange(decimal("x_i_exact")),
        "term beyond range" => Exact::RuleR,
        other => panic!("status {other}"),
    };
    Row {
        case: text("case").to_owned(),
        parameters: PidStepParameters {
            with_i: true,
            with_d,
            k: word("k"),
            ti: word("ti"),
            td: word("td"),
            ni: word("ni"),
            nd: word("nd"),
            y_min: word("y_min"),
            y_max: word("y_max"),
        },
        e: word("e"),
        states: PidStates {
            x_i: word("x_i"),
            x_d: word("x_d"),
        },
        h: word("h"),
        exact,
        filter: (with_d && exact != Exact::RuleR).then(|| decimal("x_d_exact")),
    }
}

/// Every row, in the file's order.
pub(super) fn rows() -> impl Iterator<Item = Row> {
    ROWS.lines().map(read)
}

/// The row of a named regression case.
pub(super) fn named(case: &str) -> Row {
    rows()
        .find(|row| row.case == case)
        .unwrap_or_else(|| panic!("no row named {case}"))
}

/// `|a - b|` of two finite doubles, whose difference may be beyond the double range.
fn distance(a: f64, b: f64) -> Magnitude {
    let difference = a - b;
    if difference.is_finite() {
        Magnitude::of(difference)
    } else {
        Magnitude::of(0.5 * a - 0.5 * b).times(Magnitude::of(2.0))
    }
}

/// `|got - want| / scale`, or `|got - want|` for a zero scale, which only zero terms have.
fn relative(got: f64, want: f64, scale: Magnitude) -> f64 {
    let distance = distance(got, want);
    if scale.is_zero() {
        distance.to_double()
    } else {
        distance.over(scale).to_double()
    }
}

impl Row {
    pub(super) fn run(&self) -> PidStates {
        pid_step(&self.parameters, self.e, self.states, self.h)
    }

    /// Section 6 of the note: the size of the block's own terms for the step, which is what an
    /// error of the integrator state is measured against. The largest of the state at the start and
    /// the end, the proportional and derivative terms, the two limits, and the smaller of the
    /// excess the output settles to and the ramp over the step.
    pub(super) fn integrator_scale(&self, end: f64) -> Magnitude {
        let p = &self.parameters;
        let e = Magnitude::of(self.e);
        let k = Magnitude::of(p.k);
        let y_p = k.times(e);
        let d0 = if p.with_d {
            k.times(Magnitude::of(p.nd))
                .times(distance(self.e, self.states.x_d))
        } else {
            Magnitude::ZERO
        };
        let settled = y_p.times(Magnitude::of(p.ni));
        let ramp = y_p.times(Magnitude::of(self.h)).over(Magnitude::of(p.ti));
        [self.states.x_i, end, p.y_min, p.y_max]
            .map(Magnitude::of)
            .into_iter()
            .chain([y_p, d0, settled.min(ramp)])
            .max()
            .unwrap()
    }

    /// The error of an integrator state against `want`, relative to the scale of the step.
    pub(super) fn integrator_error(&self, got: f64, want: f64) -> f64 {
        relative(got, want, self.integrator_scale(want))
    }

    /// The error of a filter state against `want`, relative to the largest of the error and the
    /// filter states. A state within one subnormal spacing of `want` counts as exact.
    pub(super) fn filter_error(&self, got: f64, want: f64) -> f64 {
        if (got - want).abs() <= f64::from_bits(1) {
            return 0.0;
        }
        let scale = [self.e, self.states.x_d, want]
            .map(Magnitude::of)
            .into_iter()
            .max()
            .unwrap();
        relative(got, want, scale)
    }

    /// Runs the row, holds both states to section 11 of the note, and returns their errors.
    pub(super) fn assert_agrees(&self) -> (f64, f64) {
        let PidStates { x_i, x_d } = self.run();
        let integrator = match self.exact {
            Exact::RuleR => {
                assert!(x_i.is_nan(), "rule R: {x_i:e} in {self:?}");
                0.0
            }
            Exact::BeyondRange(infinity) => {
                assert!(infinity.is_infinite());
                assert_eq!(x_i, infinity, "beyond the range: {self:?}");
                0.0
            }
            Exact::Ordinary(want) => {
                assert!(x_i.is_finite(), "{x_i:e}, exact {want:e}, in {self:?}");
                self.integrator_error(x_i, want)
            }
        };
        assert!(
            integrator <= INTEGRATOR_TOLERANCE,
            "x_I {x_i:e}: error {integrator:e} of the scale, in {self:?}"
        );
        let filter = self.filter.map_or(0.0, |want| {
            assert!(x_d.is_finite(), "{x_d:e}, exact {want:e}, in {self:?}");
            self.filter_error(x_d, want)
        });
        assert!(
            filter <= FILTER_TOLERANCE,
            "x_D {x_d:e}: error {filter:e} of the scale, in {self:?}"
        );
        if !self.parameters.with_d {
            assert_eq!(x_d.to_bits(), self.states.x_d.to_bits());
        }
        (integrator, filter)
    }
}
