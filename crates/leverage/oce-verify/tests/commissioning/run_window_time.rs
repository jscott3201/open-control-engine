//! The comparison on seconds since the window's start (issue #795; design note
//! `docs/design/funnel-window-time.md`, ruled by the owner on 2026-11-28). Funnel's equality is
//! relative to the largest `x` it is handed, so on recorded model seconds its time tolerance
//! grew with the window's distance from zero: a trend equal to the engine failed at `1e12` s. Here:
//!
//! - **Wherever the window lies** (0, 1, 1e6, 1.7e9 and 1e12 s), on both paths and both
//!   envelopes, a trend equal to the engine passes, a step one second past `atolx` fails, and an
//!   unlogged pulse of 0.01 to 0.5 s fails.
//! - **At a power-of-two offset** every case is the case at zero, figure for figure with its
//!   times moved, and its bound curves (the `--bounds` files) byte for byte: the
//!   `_far_from_zero` cases of the change-of-value fixture and the grid oracle case at 2^40,
//!   which `derive_run.py` also derives.
//! - **The edges**: windows crossing zero, ending at zero, of one instant, starting at `-0.0`; a
//!   window whose shifts round, whose instants are still reported as recorded; the corner snap
//!   in decimal epoch seconds, one representable time past its radius, and at `ltolx` 3 and
//!   `rtolx` 1.5; and a window of infinite length, refused before any replay.

use oce_verify::{CommissionOptions, CommissionRun, OutputReport, OutputStatus};

use super::run_change_of_value::{CASES, case_inputs, case_spec_text, report};
use super::run_receipts::{check_oracle_case, oracle_run_at};
use super::{code_of, commission, curves_named, loaded};

/// Where the windows are moved to: zero, one second, a million, epoch seconds and `1e12`.
const OFFSETS: [f64; 5] = [0.0, 1.0, 1e6, 1.7e9, 1e12];

/// A CSV file whose first column is the time, with `offset` added to every time.
pub(super) fn later(bytes: &[u8], offset: f64) -> Vec<u8> {
    if offset == 0.0 {
        return bytes.to_vec();
    }
    let text = std::str::from_utf8(bytes).expect("UTF-8");
    let mut lines = text.lines();
    let mut out = format!("{}\n", lines.next().expect("a header"));
    for line in lines {
        let (time, rest) = line.split_once(',').expect("a time and its cells");
        let time: f64 = time.parse().expect("a time in seconds");
        out.push_str(&format!("{},{rest}\n", time + offset));
    }
    out.into_bytes()
}

/// A run of change-of-value case `case` with every time `offset` later and the window from
/// `offset` to `offset + length` (the cases' own is 0 to 30 s), `edits` to its spec and its
/// files `replaced` (before they are moved), under `options`.
fn run_later(
    case: &str,
    (offset, length): (f64, f64),
    edits: &[(&str, &str)],
    replaced: &[(&str, &[u8])],
    options: &CommissionOptions,
) -> CommissionRun {
    let start = format!(r#""start": {offset},"#);
    let stop = format!(r#""stop": {}"#, offset + length);
    let mut all = vec![
        (r#""start": 0,"#, start.as_str()),
        (r#""stop": 30"#, stop.as_str()),
    ];
    all.extend_from_slice(edits);
    let spec = loaded(&case_spec_text(case, &all));
    let files: Vec<(&str, Vec<u8>)> = ["main.csv", "limit.csv", "outputs.csv", "fan.csv"]
        .into_iter()
        .map(|name| {
            let own = || {
                super::support::fixture_bytes(&format!(
                    "commissioning/run/change_of_value/{case}/{name}"
                ))
            };
            let bytes = replaced
                .iter()
                .find(|(path, _)| *path == name)
                .map_or_else(own, |(_, bytes)| bytes.to_vec());
            (name, later(&bytes, offset))
        })
        .collect();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    commission(&spec, &case_inputs(case, &files), options)
        .unwrap_or_else(|error| panic!("{case} at {offset}: {} {error}", error.code()))
}

/// [`run_later`] over the cases' own 30 s window.
fn run_moved(
    case: &str,
    offset: f64,
    edits: &[(&str, &str)],
    replaced: &[(&str, &[u8])],
    options: &CommissionOptions,
) -> CommissionRun {
    run_later(case, (offset, 30.0), edits, replaced, options)
}

/// The three ways an output is compared: by change of value (always the funnel), and on a
/// half-second grid under each envelope, as spec edits after `"model": "Plant",`.
const PATHS: [&str; 3] = [
    r#""model": "Plant","#,
    r#""model": "Plant", "sampling": 0.5,"#,
    r#""model": "Plant", "sampling": 0.5, "envelope": "aligned-grid","#,
];

#[test]
fn a_trend_equal_to_the_engine_passes_wherever_the_window_lies() {
    // The false fail of issue #795. Before the shift, measured on 2026-12-01, `exact_steps` at
    // 1e12 s failed under the funnel: its setpoint for 19 s by change of value and for 25.5 s on
    // the half-second grid (funnel's equality there is 100 s wide, so instants 10 s apart were
    // one point); `aligned-grid` has no such equality and passed.
    for offset in OFFSETS {
        for path in PATHS {
            let run = run_moved(
                "exact_steps",
                offset,
                &[(r#""model": "Plant","#, path)],
                &[],
                &CommissionOptions::default(),
            );
            for name in ["TSet", "enOut", "limOut", "nOut"] {
                let output = report(&run, name);
                assert_eq!(output.status, OutputStatus::Pass, "{offset} {path} {name}");
                assert_eq!(output.exceedance_time_s, 0.0, "{offset} {path} {name}");
            }
        }
    }
}

#[test]
fn a_step_one_second_past_the_time_tolerance_fails_for_the_same_time_wherever_it_lies() {
    // The engine steps at 10 s, the trend logs it at 12 s, `atolx` 1 s.
    let outputs = b"time,Setpoint,Enabled,Staged,Limited\n0,21,true,1,50\n12,22,true,1,50\n";
    for path in PATHS {
        let mut at_zero = None;
        for offset in OFFSETS {
            let run = run_moved(
                "late_step",
                offset,
                &[(r#""model": "Plant","#, path)],
                &[("outputs.csv", outputs)],
                &CommissionOptions::default(),
            );
            let set = report(&run, "TSet");
            assert_eq!(set.status, OutputStatus::Fail, "{offset} {path}");
            let figures = (set.exceedance_time_s, set.worst.map(|w| w.t - offset));
            assert_eq!(*at_zero.get_or_insert(figures), figures, "{offset} {path}");
        }
    }
}

#[test]
fn an_unlogged_pulse_of_a_hundredth_to_half_a_second_fails_wherever_it_lies() {
    // The engine's setpoint is 1 K higher from 10 s for `width`; the trend never logs it.
    // `atolx` 1 ms. Before the shift, measured on 2026-12-01, a pulse of 0.01 or 0.1 s at epoch
    // seconds passed (funnel's equality was 0.17 s wide there, so its two ends were one
    // instant), and every pulse at 1e12 s failed for 10 s, whatever its width.
    for width in ["0.01", "0.05", "0.1", "0.25", "0.5"] {
        let main = format!(
            "time,Supply Temp,Offset,Enable,Stage\n0,20,1,true,1\n10,21,1,true,1\n1{width},20,1,true,1\n30,20,1,true,1\n"
        );
        for offset in OFFSETS {
            let run = run_moved(
                "unlogged_pulse",
                offset,
                &[(r#""atolx": 1,"#, r#""atolx": 0.001,"#)],
                &[("main.csv", main.as_bytes())],
                &CommissionOptions::default(),
            );
            let set = report(&run, "TSet");
            assert_eq!(set.status, OutputStatus::Fail, "{width} s at {offset}");
            let worst = set.worst.expect("failed");
            assert!(worst.exceedance > 0.9, "{width} s at {offset}: {worst:?}");
            assert!(set.exceedance_time_s > 0.0, "{width} s at {offset}");
        }
    }
}

/// `later`'s figures are `earlier`'s with every time `offset` later, bit for bit, and so is
/// every exceedance; the bound curves, on seconds since the window's start, are equal.
fn assert_moved(earlier: &CommissionRun, later: &CommissionRun, offset: f64, what: &str) {
    let moved = |t: f64| (t + offset).to_bits();
    let outputs = |run: &CommissionRun| super::body_of(&run.receipt).outputs.clone();
    let (before, after) = (outputs(earlier), outputs(later));
    assert_eq!(before.len(), after.len(), "{what}");
    for (a, b) in before.iter().zip(&after) {
        assert_figures(a, b, offset, &format!("{what} {}", a.output));
    }
    assert_eq!(earlier.curves.len(), later.curves.len(), "{what}");
    for (a, b) in earlier.curves.iter().zip(&later.curves) {
        let x: Vec<u64> = a.errors.x().iter().map(|t| moved(*t)).collect();
        let x_later: Vec<u64> = b.errors.x().iter().map(|t| t.to_bits()).collect();
        assert_eq!(x, x_later, "{what} {}", a.output);
        let y: Vec<u64> = a.errors.y().iter().map(|e| e.to_bits()).collect();
        let y_later: Vec<u64> = b.errors.y().iter().map(|e| e.to_bits()).collect();
        assert_eq!(y, y_later, "{what} {}", a.output);
        assert_eq!(
            a.bounds.is_some(),
            b.bounds.is_some(),
            "{what} {}: the bounds",
            a.output
        );
        if let (Some(a), Some(b)) = (&a.bounds, &b.bounds) {
            for (a, b) in [
                (&a.reference, &b.reference),
                (&a.test, &b.test),
                (&a.lower, &b.lower),
                (&a.upper, &b.upper),
            ] {
                // Gap markers are NaNs; compare their bits too.
                let bits = |curve: &oce_verify::Curve| {
                    curve
                        .points()
                        .map(|(x, y)| (x.to_bits(), y.to_bits()))
                        .collect::<Vec<_>>()
                };
                assert_eq!(bits(a), bits(b), "{what}: the bounds");
                assert_eq!(a.to_csv(), b.to_csv(), "{what}: the --bounds files");
            }
        }
    }
}

fn assert_figures(a: &OutputReport, b: &OutputReport, offset: f64, what: &str) {
    let moved = |t: Option<f64>| t.map(|t| (t + offset).to_bits());
    let bits = |t: Option<f64>| t.map(f64::to_bits);
    assert_eq!(a.status, b.status, "{what}");
    assert_eq!(
        (a.compared, a.masked, a.uncovered),
        (b.compared, b.masked, b.uncovered),
        "{what}"
    );
    assert_eq!(
        moved(a.worst.map(|w| w.t)),
        bits(b.worst.map(|w| w.t)),
        "{what}"
    );
    assert_eq!(
        bits(a.worst.map(|w| w.exceedance)),
        bits(b.worst.map(|w| w.exceedance)),
        "{what}"
    );
    assert_eq!(
        moved(a.first_exceedance_t),
        bits(b.first_exceedance_t),
        "{what}"
    );
    assert_eq!(
        a.exceedance_time_s.to_bits(),
        b.exceedance_time_s.to_bits(),
        "{what}"
    );
    assert_eq!(moved(a.last_sample_t), bits(b.last_sample_t), "{what}");
    assert_eq!(a.half_width, b.half_width, "{what}");
    assert_eq!(a.half_height, b.half_height, "{what}");
    let intervals = |o: &OutputReport, by: f64| -> Vec<(u64, u64)> {
        o.masked_intervals
            .iter()
            .map(|i| ((i.from + by).to_bits(), (i.to + by).to_bits()))
            .collect()
    };
    assert_eq!(intervals(a, offset), intervals(b, 0.0), "{what}");
    let masked = |o: &OutputReport, by: f64| -> Vec<(u64, u64)> {
        o.masked_exceedance
            .iter()
            .map(|e| ((e.t + by).to_bits(), e.exceedance.to_bits()))
            .collect()
    };
    assert_eq!(masked(a, offset), masked(b, 0.0), "{what}");
}

#[test]
fn a_case_at_a_power_of_two_offset_is_the_case_at_zero_figure_for_figure() {
    let mut options = CommissionOptions::default();
    options.bounds = true;
    let far: Vec<&str> = CASES
        .iter()
        .copied()
        .filter(|case| case.ends_with("_far_from_zero"))
        .collect();
    assert_eq!(far.len(), 5);
    for case in far {
        let base = case.strip_suffix("_far_from_zero").expect("a suffix");
        let at_zero = super::run_change_of_value::run_case_with(base, &options);
        let moved = super::run_change_of_value::run_case_with(case, &options);
        let offset = super::body_of(&moved.receipt).time.window_start.value();
        assert!(
            offset == 2.0_f64.powi(30) || offset == 2.0_f64.powi(40),
            "{case}"
        );
        assert_moved(&at_zero, &moved, offset, case);
    }
    // The grid oracle case at 2^40, which derive_run.py derives too, under each envelope.
    for envelope in ["funnel", "aligned-grid"] {
        let offset = 2.0_f64.powi(40);
        let at_zero = oracle_run_at(envelope, 0.0, &options);
        let moved = oracle_run_at(envelope, offset, &options);
        check_oracle_case(&format!("{envelope} at {offset}"), &moved);
        assert_moved(&at_zero, &moved, offset, envelope);
    }
}

#[test]
fn windows_crossing_zero_ending_at_zero_or_of_one_instant_are_the_window_moved() {
    // Whole seconds, so every shift is exact even where `start` is below the window's length.
    let options = CommissionOptions::default();
    let at_zero = run_moved("late_step", 0.0, &[], &[], &options);
    for offset in [-15.0, -30.0, -1e6] {
        let moved = run_moved("late_step", offset, &[], &[], &options);
        assert_moved(&at_zero, &moved, offset, &format!("late_step at {offset}"));
    }
    // A window of one instant, `start` equal to `stop`, at zero and far from zero: one instant
    // per output, each passing.
    for offset in [0.0, 1.7e9] {
        let run = run_later("exact_steps", (offset, 0.0), &[], &[], &options);
        for name in ["TSet", "enOut", "limOut", "nOut"] {
            let output = report(&run, name);
            assert_eq!(
                (output.status, output.compared),
                (OutputStatus::Pass, 1),
                "{name}"
            );
        }
    }
}

#[test]
fn a_window_starting_at_minus_zero_is_not_shifted_and_runs_as_one_at_zero() {
    let options = CommissionOptions::default();
    let at_zero = run_moved("late_step", 0.0, &[], &[], &options);
    let minus = run_moved(
        "late_step",
        0.0,
        &[(r#""start": 0,"#, r#""start": -0.0,"#)],
        &[],
        &options,
    );
    // The spec reader reads a time of `-0.0` as `+0.0`, and the comparison skips the shift for
    // either sign besides (owner ruling 4): every figure and every instant is the run at zero's,
    // bit for bit.
    assert_moved(&at_zero, &minus, 0.0, "a start of -0.0");
    let set = report(&minus, "TSet");
    assert_eq!(set.status, OutputStatus::Fail);
    assert_eq!(set.exceedance_time_s, 2.0);
}

#[test]
fn an_instant_whose_shift_rounds_is_still_reported_at_its_recorded_time() {
    // A window from -0.7 s: 0.1 - (-0.7) rounds to 0.7999999999999999, and -0.7 plus that is
    // not 0.1. The engine and the trend both step at 0.1, so 0.1 is a series instant, and it is
    // reported exactly as recorded.
    assert_ne!(-0.7 + (0.1 - -0.7), 0.1);
    let main = "time,Supply Temp,Offset,Enable,Stage\n-0.7,20,1,true,1\n0.1,21,1,true,1\n10.1,21,1,true,1\n29.3,21,1,true,1\n";
    let limit = "time,Limit\n-0.7,50\n0.1,50\n10.1,50\n29.3,50\n";
    let outputs = "time,Setpoint,Enabled,Staged,Limited\n-0.7,21,true,1,50\n0.1,22,true,1,50\n";
    let spec = loaded(&case_spec_text(
        "late_step",
        &[
            (r#""start": 0,"#, r#""start": -0.7,"#),
            (r#""stop": 30"#, r#""stop": 29.3"#),
        ],
    ));
    let files: [(&str, &[u8]); 3] = [
        ("main.csv", main.as_bytes()),
        ("limit.csv", limit.as_bytes()),
        ("outputs.csv", outputs.as_bytes()),
    ];
    let run = commission(
        &spec,
        &case_inputs("late_step", &files),
        &CommissionOptions::default(),
    )
    .expect("runs");
    let set = report(&run, "TSet");
    assert_eq!(set.status, OutputStatus::Pass);
    let x: Vec<u64> = curves_named(&run, "TSet")
        .errors
        .x()
        .iter()
        .map(|t| t.to_bits())
        .collect();
    for recorded in [-0.7_f64, 0.1, 10.1, 29.3] {
        assert!(
            x.contains(&recorded.to_bits()),
            "{recorded} is reported as recorded: {x:?}"
        );
    }
}

#[test]
fn a_step_exactly_at_its_time_tolerance_in_decimal_epoch_seconds_passes() {
    // The engine steps at 1700000000.1, the trend logs it at 1700000000.4, `atolx` 0.3: on the
    // shifted axis the corner misses the instant by the parse of the decimal times, about 2e-7 s,
    // which the radius's `2.5 ε m` term holds (owner ruling 5). `derive_run.py` derives it too.
    let run = super::run_change_of_value::run_case("step_at_its_tolerance_in_epoch_seconds");
    let set = report(&run, "TSet");
    assert_eq!(set.status, OutputStatus::Pass, "{set:?}");
    assert_eq!(set.compared, 6);
}

#[test]
fn a_step_one_representable_time_past_the_shifted_snap_radius_fails() {
    // At 2^30 s one unit in the last place is 2^-22 s and the radius for a 30 s window with
    // `atolx` 1 is `4 ε 31 + 2.5 ε (2^30 + 30)`, about 2.5 units. The engine steps at 5 s; a
    // trend two units past the corner (6 s) is snapped and passes, three units past fails, for
    // the stretch from the corner to the trend's step.
    let offset = 2.0_f64.powi(30);
    let ulp = 2.0_f64.powi(-22);
    let radius = 4.0 * f64::EPSILON * 31.0 + 2.5 * f64::EPSILON * (offset + 30.0);
    assert!(2.0 * ulp < radius && radius < 3.0 * ulp);
    let main =
        "time,Supply Temp,Offset,Enable,Stage\n0,20,1,true,1\n5,21,1,true,1\n30,21,1,true,1\n";
    let limit = "time,Limit\n0,50\n30,50\n";
    let edits = [(r#""maxAge": 5"#, r#""maxAge": 100"#)];
    let mut options = CommissionOptions::default();
    options.bounds = true;
    for (units, status) in [(2.0, OutputStatus::Pass), (3.0, OutputStatus::Fail)] {
        // Written relative to zero; `later` adds the offset, exactly.
        let logged = 6.0 + units * ulp;
        let outputs = format!(
            "time,Setpoint,Enabled,Staged,Limited\n0,21,true,1,50\n{logged},22,true,1,50\n"
        );
        let files: [(&str, &[u8]); 3] = [
            ("main.csv", main.as_bytes()),
            ("limit.csv", limit.as_bytes()),
            ("outputs.csv", outputs.as_bytes()),
        ];
        let run = run_moved("late_step", offset, &edits, &files, &options);
        let set = report(&run, "TSet");
        assert_eq!(set.status, status, "{units} units past");
        // The lower bound's corner about 6 s into the window, as the funnel computed it on the
        // shifted axis, which the `--bounds` files hold.
        let bounds = curves_named(&run, "TSet").bounds.clone().expect("kept");
        let corner = bounds
            .lower
            .x()
            .iter()
            .copied()
            .find(|x| (x - 6.0).abs() < 1e-9)
            .expect("a lower corner about 6 s in");
        assert!((logged - corner).abs() <= radius || status == OutputStatus::Fail);
        if status == OutputStatus::Fail {
            assert!(logged - corner > radius);
            assert_eq!(set.first_exceedance_t, Some(offset + corner));
            assert_eq!(set.exceedance_time_s, logged - corner);
        }
    }
}

/// One case of a step exactly at its `ltolx` or `rtolx` tolerance, every time written in
/// decimal as a logger writes it: the tolerance (as spec members), the window's ends, the
/// engine's step and the trend's.
struct AtTolerance {
    tolerance: &'static str,
    window: (&'static str, &'static str),
    step: &'static str,
    logged: &'static str,
}

const AT_TOLERANCE: [AtTolerance; 8] = [
    // `ltolx` 3, the engine stepping 0.1 s into the window: the corner is 0.1 + 3 * 0.1 = 0.4 s.
    // The parse of `.1` rounds down and of `.4` up, so the trend's step lies about 4.8e-7 s past
    // the corner as computed: only the radius's `2.5 ε m` term holds it.
    AtTolerance {
        tolerance: r#""atolx": 0, "ltolx": 3,"#,
        window: ("1700000000", "1700000030"),
        step: "1700000000.1",
        logged: "1700000000.4",
    },
    // `rtolx` 0.1 of a 33 s window: 3.3 s, so the step at 0.1 s has its corner at 3.4 s, which
    // the parse puts about 1.9e-7 s before the trend's step.
    AtTolerance {
        tolerance: r#""atolx": 0, "rtolx": 0.1,"#,
        window: ("1700000000", "1700000033"),
        step: "1700000000.1",
        logged: "1700000003.4",
    },
    // The review's probes: `ltolx` 3 from 0.7 s (corner 2.8 s), from a start just below 2^30
    // and from one just below 2^31, the step at 2^31 and the trend past it; `rtolx` 0.1 with
    // decimal window ends; and `rtolx` 1.5, which puts every corner outside the window.
    AtTolerance {
        tolerance: r#""atolx": 0, "ltolx": 3,"#,
        window: ("1700000000", "1700000030"),
        step: "1700000000.7",
        logged: "1700000002.8",
    },
    AtTolerance {
        tolerance: r#""atolx": 0, "ltolx": 3,"#,
        window: ("1073741823.9", "1073741853.9"),
        step: "1073741824",
        logged: "1073741824.3",
    },
    AtTolerance {
        tolerance: r#""atolx": 0, "ltolx": 3,"#,
        window: ("2147483647.3", "2147483677.3"),
        step: "2147483648",
        logged: "2147483650.1",
    },
    AtTolerance {
        tolerance: r#""atolx": 0, "rtolx": 0.1,"#,
        window: ("1700000000.1", "1700000030.1"),
        step: "1700000010.1",
        logged: "1700000013.1",
    },
    AtTolerance {
        tolerance: r#""atolx": 0, "rtolx": 0.1,"#,
        window: ("2147483647.3", "2147483677.3"),
        step: "2147483657.3",
        logged: "2147483660.3",
    },
    AtTolerance {
        tolerance: r#""atolx": 0, "rtolx": 1.5,"#,
        window: ("1700000000.1", "1700000030.1"),
        step: "1700000010.1",
        logged: "1700000029.1",
    },
];

#[test]
fn a_step_at_its_ltolx_or_rtolx_tolerance_in_decimal_epoch_seconds_passes() {
    // Owner ruling 5's radius, `4 ε (L' + w) + 2.5 ε m`, holds a corner the inputs put on an
    // instant while `ltolx <= 3` and `rtolx <= 1.5`: the edges of its proof, with every time a
    // decimal far from zero, so the parse of each costs half a unit in the last place there.
    // Every case is run and every failure named, so a mutation shows which cases each term
    // holds: without the `2.5 ε m` term the first two fail (the run is in GitHub #840).
    let mut failed = Vec::new();
    for case in AT_TOLERANCE {
        let (start, stop) = case.window;
        let main = format!(
            "time,Supply Temp,Offset,Enable,Stage\n{start},20,1,true,1\n{},21,1,true,1\n{stop},21,1,true,1\n",
            case.step
        );
        let limit = format!("time,Limit\n{start},50\n{stop},50\n");
        let outputs = format!(
            "time,Setpoint,Enabled,Staged,Limited\n{start},21,true,1,50\n{},22,true,1,50\n",
            case.logged
        );
        let start_edit = format!(r#""start": {start},"#);
        let stop_edit = format!(r#""stop": {stop}"#);
        let spec = loaded(&case_spec_text(
            "late_step",
            &[
                (r#""start": 0,"#, &start_edit),
                (r#""stop": 30"#, &stop_edit),
                (r#""atolx": 1,"#, case.tolerance),
                (r#""maxAge": 5"#, r#""maxAge": 100"#),
            ],
        ));
        let files: [(&str, &[u8]); 3] = [
            ("main.csv", main.as_bytes()),
            ("limit.csv", limit.as_bytes()),
            ("outputs.csv", outputs.as_bytes()),
        ];
        let what = format!(
            "{} from {start}: {} to {}",
            case.tolerance, case.step, case.logged
        );
        let run = commission(
            &spec,
            &case_inputs("late_step", &files),
            &CommissionOptions::default(),
        )
        .unwrap_or_else(|error| panic!("{what}: {} {error}", error.code()));
        let set = report(&run, "TSet");
        if set.status != OutputStatus::Pass {
            failed.push(format!(
                "{what}: {} from {:?} for {} s",
                set.status.as_str(),
                set.first_exceedance_t,
                set.exceedance_time_s
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_window_of_infinite_length_is_refused_before_any_replay_and_none_for_its_distance() {
    // Ruling 9: refused by the spec reader, so no run, and no replay, can start.
    let window = |start: &str, stop: &str| {
        String::from_utf8(super::run_file("spec.json"))
            .expect("UTF-8")
            .replace(
                r#""window": { "start": 0, "stop": 30 },"#,
                &format!(r#""window": {{ "start": {start}, "stop": {stop} }},"#),
            )
    };
    assert_eq!(code_of(&window("-1.7e308", "1.7e308")), "invalid-window");
    assert_eq!(code_of(&window("-1.7e308", "-1.6e308")), "loaded");
    assert_eq!(code_of(&window("1.0e16", "1.00000000000864e16")), "loaded");
}
