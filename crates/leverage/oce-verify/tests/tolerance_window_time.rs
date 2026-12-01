//! Whether a tolerance window's verdict depends on how far its ticks lie from the clock's zero
//! (issue #827, the follow-up of #795; vectors note, "The time axis of a window", and the
//! window-time note, `docs/design/funnel-window-time.md`).
//!
//! Funnel's equality is `1e-10` relative to the largest `x` it is handed, and a window hands it
//! its ticks' times. In a commissioning run that made the time tolerance grow with the window's
//! distance from model time zero (issue #795: 100 s at `1e12`, where instants 10 s apart were one
//! point). A vector set cannot get there: its ticks are `k * step_s` for `k <= N` with
//! `N + 1 <= 2^24` ([`VerifyLimits::max_ticks`]), so a window's largest time is at most
//! `(2^24 - 1) step_s`, and funnel's equality spans at most `1e-10 (2^24 - 1)`, under two
//! thousandths, of a step, whatever `step_s` is: two ticks are never one point.
//!
//! Measured here, over windows at ticks `2^10`, `2^20` and the end of the longest clock against
//! the same windows moved to start at zero (what shifting them by their first tick would hand
//! the envelope): every self-enclosure outcome is the same, and so is every verdict but at a
//! tie, where rounding decides on either axis: a test value exactly on the band's edge (the
//! error within `1e-8` of the reference's largest change per tick of zero on both), and, under
//! `aligned-grid` with a decimal step, an x tolerance of exactly one step, whose rectangle ends
//! on the next tick. The distance from zero only changes the rounding of the ticks' times (about
//! `ε N` of a step). So a vector window is not shifted, and its `ltolx` keeps meaning a
//! tolerance on the time since the clock's zero; the vectors note states the bound.

use oce_verify::{CompareLimits, Envelope, ScenarioStatus, Series, Tolerances, VerifyLimits};

mod support;

/// The last tick of the longest clock a set may have.
const LAST_TICK: u32 = (1 << 24) - 1;

/// An error this close to zero on both axes, as a share of the reference's largest change from
/// one tick to the next (at least 1), is a test value on the band's edge: which side of it
/// rounding puts the value is no verdict on the trace.
const ON_THE_EDGE: f64 = 1e-8;

#[test]
fn funnels_equality_on_the_longest_clock_spans_under_two_thousandths_of_a_step() {
    assert_eq!(VerifyLimits::MAX.max_ticks, 1 << 24);
    let span = 1e-10 * f64::from(LAST_TICK);
    assert!((1.677e-3..1.678e-3).contains(&span), "{span}");
    // Against #795's commissioning case, 1e12 s in 10 s steps: there funnel's equality spans
    // `1e-10 * 1e12 / 10`, ten steps, so it is more than five thousand times this bound.
    let commissioning: f64 = std::hint::black_box(1e12) * 1e-10 / 10.0;
    assert!(commissioning >= 10.0 && commissioning / span > 5_000.0);
}

/// One window's two envelope calls: the self-enclosure call's outcome (an error code, or
/// whether any error is above zero) and the judgement's error at each tick.
struct Window {
    enclosure: Result<bool, &'static str>,
    errors: Result<Vec<f64>, &'static str>,
}

fn window(
    envelope: Envelope,
    x: &[f64],
    reference: &[f64],
    test: &[f64],
    tolerances: &Tolerances,
) -> Window {
    let limits = CompareLimits::default();
    let compare = |y: &[f64]| {
        envelope.compare(
            Series::new(x, reference),
            Series::new(x, y),
            tolerances,
            &limits,
        )
    };
    Window {
        enclosure: compare(reference)
            .map(|result| result.first_error_x.is_some())
            .map_err(|error| error.code()),
        errors: compare(test)
            .map(|result| result.errors_at_test().to_vec())
            .map_err(|error| error.code()),
    }
}

/// A seeded signal of `n` values: a random walk of unit steps, a staircase or spikes of 3.
fn signal(shape: usize, n: usize, random: &mut support::Sequence) -> Vec<f64> {
    let mut level = 0.0;
    (0..n)
        .map(|k| match shape {
            0 => {
                level += [-1.0, 0.0, 1.0][random.below(3)];
                level
            }
            1 => {
                if k % 7 == 0 {
                    level = f64::from(u32::try_from(random.below(5)).expect("small"));
                }
                level
            }
            _ => {
                if random.below(6) == 0 {
                    3.0
                } else {
                    0.0
                }
            }
        })
        .collect()
}

/// What the sweep found: windows compared; ticks whose verdict differs with a test value on the
/// band's edge, and with an x tolerance of exactly one step whose rectangle's edge falls on the
/// next tick (each decided by rounding, on either axis); and the largest change of an error that
/// is not such a tie.
#[derive(Debug, Default)]
struct Found {
    windows: u32,
    on_the_edge: u32,
    on_the_next_tick: u32,
    largest_change: f64,
}

#[test]
fn a_windows_verdict_far_from_zero_is_its_verdict_from_zero_but_at_a_tie() {
    let n = 48_u32;
    let length = usize::try_from(n).expect("fits");
    let mut random = support::Sequence(827);
    let mut found = Found::default();
    let mut next_tick_ties = std::collections::BTreeSet::new();
    for step in [1.0, 0.1, 60.0] {
        for first in [1_u32 << 10, 1 << 20, LAST_TICK - n] {
            // The clock's ticks, by multiply, and the same window moved to start at zero.
            let x: Vec<f64> = (first..first + n).map(|k| f64::from(k) * step).collect();
            let moved: Vec<f64> = x.iter().map(|t| t - x[0]).collect();
            for shape in 0..3 {
                let reference = signal(shape, length, &mut random);
                let scale = reference
                    .windows(2)
                    .map(|pair| (pair[1] - pair[0]).abs())
                    .fold(1.0, f64::max);
                // A trace one tick late, one with noise around the band, and one that never
                // leaves zero (for the spikes, every pulse missed).
                let late: Vec<f64> = (0..length)
                    .map(|k| reference[k.saturating_sub(1)])
                    .collect();
                let noisy: Vec<f64> = reference
                    .iter()
                    .map(|y| y + [-0.02, 0.0, 0.02][random.below(3)])
                    .collect();
                let flat = vec![0.0; length];
                for atolx in [0.0, 1e-4, 1e-3, 0.01, 0.3, 0.5, 1.0, 2.5] {
                    for (atoly, rtolx) in [(0.0, 0.0), (0.01, 0.0), (0.25, 0.0), (0.01, 0.02)] {
                        let tolerances = Tolerances {
                            atolx: atolx * step,
                            atoly,
                            rtolx,
                            ..Tolerances::ZERO
                        };
                        for envelope in [Envelope::Funnel, Envelope::AlignedGrid] {
                            for test in [&late, &noisy, &flat] {
                                let far = window(envelope, &x, &reference, test, &tolerances);
                                let near = window(envelope, &moved, &reference, test, &tolerances);
                                let what = format!(
                                    "{envelope:?} step {step} from tick {first} shape {shape} atolx {atolx} atoly {atoly} rtolx {rtolx}"
                                );
                                // The rectangle of an x tolerance of exactly one step ends on
                                // the next tick, where rounding decides which side it falls.
                                let one_step = atolx == 1.0;
                                if compare((&far, &near), scale, &mut found, one_step, &what) {
                                    next_tick_ties.insert(format!("{envelope:?} step {step}"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(found.windows, 3 * 3 * 3 * 8 * 4 * 2 * 3);
    // The measurement, pinned: ticks on a band edge change side both ways, by errors under
    // 1e-8 of the reference's largest change per tick; an x tolerance of one step decides
    // differently only under `aligned-grid` on the decimal step, whose ticks `k * 0.1` round;
    // no other error moves by as much.
    // Measured on 2026-12-01: 103 and 203 ticks of 5,184 windows' 248,832, and errors moved by
    // at most 5.1e-9 of a change per tick. The counts are pinned so that a change to either
    // envelope's arithmetic re-opens the measurement.
    assert_eq!((found.on_the_edge, found.on_the_next_tick), (103, 203));
    assert_eq!(
        next_tick_ties.into_iter().collect::<Vec<_>>(),
        ["AlignedGrid step 0.1"]
    );
    assert!(found.largest_change < ON_THE_EDGE, "{found:?}");
}

/// Fold one window's two outcomes into `found`, failing on any difference that is not a tie:
/// a test value on a band edge or, when `one_step`, a rectangle ending on the next tick.
/// `scale` is the reference's largest change per tick, at least 1. Whether a tick of the second
/// kind changed side.
fn compare(
    (far, near): (&Window, &Window),
    scale: f64,
    found: &mut Found,
    one_step: bool,
    what: &str,
) -> bool {
    found.windows += 1;
    assert_eq!(far.enclosure, near.enclosure, "self-enclosure: {what}");
    let mut next_tick = false;
    match (&far.errors, &near.errors) {
        (Ok(far), Ok(near)) => {
            for (a, b) in far.iter().zip(near) {
                let moved_side = (*a > 0.0) != (*b > 0.0);
                if moved_side && a.max(*b) < ON_THE_EDGE * scale {
                    found.on_the_edge += 1;
                } else if moved_side {
                    assert!(one_step, "{what}: {a:e} against {b:e}");
                    found.on_the_next_tick += 1;
                    next_tick = true;
                } else if !one_step {
                    found.largest_change = found.largest_change.max((a - b).abs() / scale);
                }
            }
        }
        (far, near) => assert_eq!(far.as_ref().err(), near.as_ref().err(), "{what}"),
    }
    next_tick
}

/// A set on a clock of `ticks` ticks of `step_s` whose one scenario holds `ahu.T` as `ahu_t`
/// (passed through to `ahu.y`) and one window on `ahu.y` over the last 512 ticks, `within` the
/// given tolerances of `of`.
fn late_window(step_s: u64, ticks: u64, ahu_t: &str, within: &str, of: &str) -> String {
    let horizon = (ticks - 1) * step_s;
    let from = horizon - 511 * step_s;
    support::set_on(
        &step_s.to_string(),
        &horizon.to_string(),
        &support::scenario(
            &format!(r#""ahu.T": {ahu_t}, "zone.T": 2.0, "n": 3, "b": true, "lim": 5.0"#),
            &format!(
                r#"{{"output": "ahu.y", "from_s": {from}, "to_s": {horizon}, "within": {within}, "of": {of}}}"#
            ),
        ),
    )
}

#[test]
fn late_in_a_long_clock_an_equal_trace_passes_and_an_unexpected_pulse_fails() {
    // 2^16 ticks, so the window's ticks are about 2^16 steps from zero, at a 1 s step and at a
    // 1e9 s step (its times near 6.6e13 s): funnel's equality is 6.6e-6 of a step on both.
    let ticks = 1_u64 << 16;
    for step_s in [1_u64, 1_000_000_000] {
        let from = (ticks - 512) * step_s;
        let (rise, fall) = ((ticks - 200) * step_s, (ticks - 195) * step_s);
        let pulse = format!(
            r#"[{{"t": 0, "value": 1.0}}, {{"t": {rise}, "value": 2.0}}, {{"t": {fall}, "value": 1.0}}]"#
        );
        let of = format!(
            r#"[{{"t": {from}, "value": 1.0}}, {{"t": {rise}, "value": 2.0}}, {{"t": {fall}, "value": 1.0}}]"#
        );
        let subject = support::subject("signals");
        for envelope in ["", r#""envelope": "aligned-grid", "#] {
            for within in [r#"{"atoly": 0.01}"#, r#"{"atoly": 0.01, "atolx": 0.5}"#] {
                let with = |text: String| text.replacen('{', &format!("{{{envelope}"), 1);
                let what = format!("{step_s} {envelope} {within}");
                let equal = with(late_window(step_s, ticks, &pulse, within, &of));
                let scenario = support::only_scenario(&support::receipt(&equal, &subject)).clone();
                assert_eq!(scenario.status, ScenarioStatus::Pass, "{what}");
                assert_eq!(scenario.instants.checked, 512, "{what}");
                // The expectation never sees the pulse: five ticks outside it.
                let missed = with(late_window(step_s, ticks, &pulse, within, "1.0"));
                let scenario = support::only_scenario(&support::receipt(&missed, &subject)).clone();
                assert_eq!(scenario.status, ScenarioStatus::Fail, "{what}");
                assert_eq!(scenario.instants.failed, 5, "{what}");
            }
        }
    }
}
