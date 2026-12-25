//! What separates the engine from OpenModelica when `Stage`'s hold is not a whole number of
//! frames, and the two claims the owner's rulings of 2026-12-02 on issue #874 rest on, tested
//! on the two tools' outputs (`open_modelica_stage_off_grid.rs` holds the runs and the frame
//! comparison).
//!
//! **The explanation, as a check.** [`equations`] is `Stage.mo` written out. Evaluated in
//! continuous time with `u` held between frames (on a grid of tenths of a second, exact, with
//! the frame's new `u` taken before a hold that ends at the same instant) and iterated to a
//! fixed point, it gives OpenModelica's output at every frame of all 34 runs and fires at every
//! instant OpenModelica fires at, and at no other. Iterated to a fixed point at each frame
//! alone (the settled-state rule of `docs/design/stage-settled-state.md`, issue #874) it gives
//! the engine's output on every run and clock, asserted directly; evaluated once at each frame
//! it gives the engine before that build. What separates the engine from OpenModelica is then:
//!
//! 1. *The two holds have different lengths.* Each engine hold runs to the first frame at or
//!    after the expiry, less the tolerance; OpenModelica's is exact. Both fire again whenever a hold ends with the
//!    condition true, whether or not `y` changes (at the top stage it does not), so the two
//!    firing sequences have different periods and their phases walk against each other: the
//!    engine is ahead in some places and behind in others (`counterexample`, `top_stage`).
//! 2. *The expiry is seen late.* OpenModelica fires at the hold's end on the sample it holds;
//!    the engine fires at the first frame at or after it, on that frame's sample
//!    (`late_expiry`).
//!
//! *Clock arithmetic* was a third cause until issue #883's build: at 0.1 s frames every hold is
//! a whole number of frames, and `t + holdDuration` in `f64` can still land a few units in the
//! last place past the frame it names. Under the exact comparison `t >= tNext` it was the whole
//! of what separated the second pilot (`DVG-000017`, resolved). The block now compares by the
//! dwell-expiry rule (`docs/design/dwell-expiry-tolerance.md`), [`Expiry::Tolerant`] here, and
//! equals OpenModelica on all nine runs there on all three clocks; the same equations under
//! [`Expiry::Exact`] give the table the entry was registered with.
//!
//! Before issue #874's build a fourth cause governed most of the runs at holds up to the frame
//! period: *the single evaluation* (`DVG-000015`, resolved), under which, once the engine had
//! fired, such a hold stopped it from firing again while the condition stayed true. The figures
//! of that engine are kept beside today's where a test pins both.
//!
//! **The register.** Causes 1 and 2 are a hold off the frame grid: the 17 runs on 1 s frames
//! that differ are `DVG-000016`, an accepted and documented limit, registered on their rows in
//! `open_modelica_stage_off_grid.rs`. No run on the frame grid differs any more.
//! `every_difference_is_a_hold_off_the_frame_grid` shows it: a hold on the frame grid gives
//! OpenModelica's output on an exact clock and on the `f64` ones, and at 1 s frames the exact
//! clock gives the engine's.
//!
//! **The claims.** (a) The engine never fires, and so never changes `y`, sooner than
//! `holdDuration`, less the expiry tolerance, after its own last firing, nor before the first
//! hold has run: holds on every run and clock, by construction (`tNext = t_fire + holdDuration`,
//! and the tolerance is at most `1e-9 * holdDuration` plus four units in the last place), and
//! held exactly for the engine before issue #874's build. (b) *It is not always the later of the two.* Each engine change of `y` is set
//! beside OpenModelica's `y` ([`Beside`]): OpenModelica reaches the same stage in the same
//! frame interval, or is there already (the engine trails), or is not there (the engine leads,
//! or the two are at different stages for a while). The frames of each are pinned. The
//! measured times are observed, not bounds: where OpenModelica follows the engine to a stage it
//! does so less than `holdDuration` later on every 1 s run, but it has been at a stage the
//! engine arrives at for up to 4.5 s at a 2.5 s hold, and the two outputs differ for up to
//! eight frames in a row there, because after one differing firing the two sequences are
//! different sequences, not one sequence displaced. The accepted limit, as the owner adopted
//! it on 2026-12-04 with the expiry rule: "The engine never changes stage sooner than
//! `holdDuration`, less the expiry tolerance, after its own last change (the tolerance is at
//! most `1e-9 * holdDuration` plus four units in the last place of the larger of the frame time
//! and `tNext`, beside the rounding of `tNext` itself;
//! `docs/design/dwell-expiry-tolerance.md`). Against a Modelica tool, a hold that is not a
//! multiple of the frame period gives a different firing sequence; no bound on how far apart
//! the two are is claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames
//! at a 2.5 s hold on 1 s frames) are observations. A hold that is a multiple of the frame
//! period is the documented way to follow the tool, at any frame period whose instants the
//! host supplies to within a unit in the last place."
//!
//! **Issue #883.** At 0.1 s frames the hold's end can land a rounding past its frame;
//! OpenModelica finds the same instant within 1e-6 s and fires at the named frame every time,
//! and so does the engine, on every clock. Under the exact comparison it waited one more frame
//! there. The last test counts both, on today's table and on the kept one.
//!
//! In the `conformance` binary, which no per-PR job runs.

use crate::open_modelica_stage_exact_expiry::recorded_under_the_exact_expiry;
use crate::open_modelica_stage_off_grid::{
    Clock, Firing, Pilot, Run, Trace, WINDOW, differing_frames, engine_column, pilots,
};

/// How [`equations`] decides `time >= pre(tNext)`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Expiry {
    /// By the dwell-expiry rule of issue #883: the engine since that build.
    Tolerant,
    /// Exactly, as written: a Modelica tool in continuous time (it applies no early tolerance),
    /// and the engine before that build.
    Exact,
}

impl Expiry {
    /// Whether a hold of `hold` that ends at `t_next` has run at `time`. The rule is restated
    /// from the design note (`value >= target`, or short of it by at most
    /// `min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)` for a positive finite `d`), with the
    /// unit from `f64::next_up`, not read from the block.
    fn reached(self, time: f64, t_next: f64, hold: f64) -> bool {
        if time >= t_next || self == Expiry::Exact {
            return time >= t_next;
        }
        if !(hold > 0.0 && hold.is_finite()) {
            return false;
        }
        let scale = time.abs().max(t_next.abs());
        let gap = t_next - time;
        if !(gap.is_finite() && scale.is_finite() && scale < f64::MAX) {
            return false;
        }
        gap <= (1e-9 * hold + 4.0 * (scale.next_up() - scale)).min(hold / 4.0)
    }
}

/// How often [`equations`] evaluates at an instant.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Evaluation {
    /// Until no variable changes: Modelica's event iteration, and at frame instants the engine
    /// since issue #874's build.
    ToAFixedPoint,
    /// Once: the firing evaluation's condition and checks are what the next instant reads, as
    /// in the engine before that build.
    Once,
}

/// `Stage.mo`'s equations over `(time, u)` instants, in whatever unit `hold` is in: `y` after
/// each instant and whether the `when` fired there. The first instant is initialisation, where
/// the `when` does not fire. Nothing here reads a reference's `y`.
fn equations(
    trace: &Trace,
    hold: f64,
    instants: &[(f64, f64)],
    evaluation: Evaluation,
    expiry: Expiry,
) -> Vec<(f64, bool)> {
    let (n, h) = (trace.n, trace.hysteresis());
    let threshold = |stage: i64| (stage - 1) as f64 / n as f64;
    let (mut y, mut t_next) = (trace.pre_y_start, instants[0].0 + hold);
    let (mut upper, mut lower) = (0.0, 0.0);
    let (mut pre_check_upper, mut pre_check_lower) = (false, true);
    let mut pre_condition: Option<bool> = None;
    let mut out = Vec::with_capacity(instants.len());
    for &(time, u) in instants {
        let mut fired = false;
        let mut evaluations = 0;
        loop {
            evaluations += 1;
            assert!(evaluations <= 3, "no fixed point at {time}");
            let before = (pre_check_upper, pre_check_lower, pre_condition, y, t_next);
            let check_upper =
                !pre_check_upper && u > upper + h || pre_check_upper && u >= upper - h;
            let check_lower =
                !pre_check_lower && u > lower + h || pre_check_lower && u >= lower - h;
            let condition = expiry.reached(time, t_next, hold) && (check_upper || !check_lower);
            if pre_condition == Some(false) && condition {
                assert!(!fired, "two firings at {time}");
                fired = true;
                y = if u >= threshold(n) {
                    n
                } else {
                    (2..=n)
                        .filter(|i| u < threshold(*i) && u >= threshold(i - 1))
                        .map(|i| i - 1)
                        .sum()
                };
                t_next = time + hold;
                upper = threshold(if y == n { n } else { y + 1 });
                if y != 0 {
                    lower = threshold(y);
                }
            }
            pre_check_upper = check_upper;
            pre_check_lower = check_lower;
            pre_condition = Some(condition);
            let after = (pre_check_upper, pre_check_lower, pre_condition, y, t_next);
            if evaluation == Evaluation::Once || after == before {
                break;
            }
        }
        out.push((y as f64, fired));
    }
    out
}

/// One run with everything the tests below read of it.
struct Case<'a> {
    label: String,
    pilot: &'a Pilot,
    trace: &'a Trace,
    run: &'a Run,
    u: Vec<f64>,
    openmodelica: Vec<f64>,
    firings: Vec<Firing>,
}

fn for_each_run(mut check: impl FnMut(&Case<'_>, &dyn Fn(Clock) -> Vec<f64>)) {
    for pilot in pilots() {
        let reference = pilot.reference();
        let firings = pilot.firings();
        let recorded = pilot.recorded_engine();
        for trace in &pilot.traces {
            for run in &trace.runs {
                let column = format!("{}_s{}", trace.stem, run.tag());
                let last = *reference["time"].last().expect("a frame") + WINDOW;
                let case = Case {
                    label: format!("{} {} hold {}", pilot.stem, trace.stem, run.hold),
                    pilot: &pilot,
                    trace,
                    run,
                    u: reference[&format!("{}_u", trace.stem)].clone(),
                    openmodelica: reference[&column].clone(),
                    // The pilot runs one frame past the last; a firing there is not compared.
                    firings: firings
                        .get(&column)
                        .map(|list| {
                            list.iter()
                                .copied()
                                .filter(|firing| firing.time <= last)
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                check(&case, &|clock| {
                    recorded[&engine_column(trace, run, clock)].clone()
                });
            }
        }
    }
}

/// The frames at which an output changes.
pub(crate) fn changes(y: &[f64]) -> Vec<usize> {
    (1..y.len()).filter(|k| y[*k] != y[k - 1]).collect()
}

#[test]
fn the_pinned_equations_are_openmodelica_in_continuous_time_and_the_engine_settled_at_each_frame() {
    let (mut runs, mut single_evaluation, mut settled_differing) = (0, 0, Vec::new());
    let mut exact_differing = Vec::new();
    let mut latest: f64 = 0.0;
    let kept = recorded_under_the_exact_expiry();
    for_each_run(|case, engine| {
        let label = &case.label;
        let (hold, tenths) = (case.run.seconds(), f64::from(case.run.tenths()));
        // Continuous time on exact tenths of a second: u is the last frame's between frames.
        let per_frame = 10 / case.pilot.rate;
        let grid: Vec<(f64, f64)> = (0..=(case.pilot.frames - 1) * per_frame)
            .map(|tick| (tick as f64, case.u[tick / per_frame]))
            .collect();
        // The tool compares exactly; on whole tenths the rule gives the same answer, every gap
        // being a whole tenth or none.
        let continuous = equations(
            case.trace,
            tenths,
            &grid,
            Evaluation::ToAFixedPoint,
            Expiry::Exact,
        );
        assert_eq!(
            continuous,
            equations(
                case.trace,
                tenths,
                &grid,
                Evaluation::ToAFixedPoint,
                Expiry::Tolerant
            ),
            "{label}"
        );
        let at_frames: Vec<f64> = continuous.iter().step_by(per_frame).map(|v| v.0).collect();
        assert_eq!(at_frames, case.openmodelica, "{label}");
        let fired: Vec<usize> = (0..grid.len()).filter(|tick| continuous[*tick].1).collect();
        assert_eq!(fired.len(), case.firings.len(), "{label}");
        for (tick, firing) in fired.iter().zip(&case.firings) {
            // OpenModelica either finds a hold's end a little late, inside the window the frame
            // projection keeps, or takes it inside a frame's own event. Such a firing carries
            // the tool's sample instant, which can sit a few 1e-14 s before the decimal. Its
            // tNext is the firing's instant plus the hold.
            let late = firing.time - *tick as f64 / 10.0;
            assert!((-1e-12..WINDOW).contains(&late), "{label}: {firing:?}");
            latest = latest.max(late);
            assert_eq!((firing.u, firing.y), (grid[*tick].1, continuous[*tick].0));
            assert!((firing.t_next - firing.time - hold).abs() < 1e-9, "{label}");
        }
        // Settled at each frame, on each clock: the engine (the settled-state rule of issue
        // #874). Once a frame: the engine before that build.
        for clock in case.pilot.clocks {
            let frames: Vec<(f64, f64)> = case
                .pilot
                .instants(*clock)
                .into_iter()
                .zip(case.u.iter().copied())
                .collect();
            let outputs = |evaluation, expiry| -> Vec<f64> {
                equations(case.trace, hold, &frames, evaluation, expiry)
                    .iter()
                    .map(|v| v.0)
                    .collect()
            };
            let settled = outputs(Evaluation::ToAFixedPoint, Expiry::Tolerant);
            assert_eq!(settled, engine(*clock), "{label} {clock:?}");
            // The same equations under the exact comparison are the engine before issue #883's
            // build: the same output at 1 s frames, whose instants are exact, and the table
            // `DVG-000017` was registered with at 0.1 s frames.
            let exact = outputs(Evaluation::ToAFixedPoint, Expiry::Exact);
            if case.pilot.rate == 1 {
                assert_eq!(exact, settled, "{label}");
            } else {
                let column = engine_column(case.trace, case.run, *clock);
                assert_eq!(exact, kept[&column], "{label} {clock:?}");
            }
            if *clock == Clock::Table {
                let once = outputs(Evaluation::Once, Expiry::Exact);
                single_evaluation += usize::from(exact != once);
                settled_differing.push(differing_frames(&settled, &case.openmodelica).len());
                exact_differing.push(differing_frames(&exact, &case.openmodelica).len());
            }
        }
        runs += 1;
    });
    assert_eq!(runs, 34);
    // The latest OpenModelica finds a hold's end in the committed runs: 7.27e-8 s, at 19.8 s,
    // the last of the 66 firings in a row of `cycle` and `alternate` at a hold of three 0.1 s
    // frames. At a hold of one frame it takes every firing inside the frame's own event, within
    // 5e-14 s; 1.25.1 found those late too, the last of 199 in a row by 2.19e-7 s. The lateness
    // grows with the firings in a row; no projection past 66 is made here.
    assert!((7.2e-8..7.3e-8).contains(&latest), "{latest}");
    // The single evaluation of the engine before issue #874's build gave another output on 15
    // runs: the 14 whose hold is above 0 and at most the frame period, and `h_low` at 1.5 s (a
    // sample in a band right after an event).
    assert_eq!(single_evaluation, 15);
    // Frames where the engine differs from OpenModelica, per run in pilot order (the pins of
    // `open_modelica_stage_off_grid.rs`, derived here from the equations). First pilot: the
    // hold's phase and the late expiry; none at a hold of half a frame. Second pilot: none.
    #[rustfmt::skip]
    assert_eq!(settled_differing, [
        5, 0, 6, 10,   4, 0, 4, 15,   9,   10,   2, 0, 1, 4,   0, 6,   0, 4,   2, 0, 13, 16,
        0, 9, 0,
        0, 0, 0,   0, 0, 0,   0, 0, 0,
    ]);
    // Under the exact comparison the first pilot is the same and the second differed by clock
    // arithmetic alone, on the `k / 10` clock here: `DVG-000017`, resolved by issue #883's build.
    assert_eq!(exact_differing[..25], settled_differing[..25]);
    assert_eq!(exact_differing[25..], [25, 81, 0, 20, 56, 0, 1, 1, 0]);
}

/// Each run that differs from OpenModelica on the table's clock has one cause, the one its row
/// in `open_modelica_stage_off_grid.rs` records: a hold off the frame grid. [`equations`]
/// settled at each frame, with time counted in exact tenths of a second, give OpenModelica's
/// output on every run whose hold is a whole number of frames, and so does the engine on the
/// `f64` instants. Under the exact comparison it did not at one and three 0.1 s frames, where
/// the `f64` clock was the whole cause: the runs of `DVG-000017`, resolved by issue #883's
/// build, read here from the kept table. At 1 s frames the exact clock gives the engine's
/// output on every run, so each run there that differs does so by its hold off the grid alone:
/// the runs of `DVG-000016`.
#[test]
fn every_difference_is_a_hold_off_the_frame_grid() {
    let (mut on_the_grid, mut off_the_grid, mut clock) = (0, Vec::new(), Vec::new());
    let kept = recorded_under_the_exact_expiry();
    for_each_run(|case, engine| {
        let label = &case.label;
        let per_frame = 10 / case.pilot.rate;
        let exact_frames: Vec<(f64, f64)> = (0..case.pilot.frames)
            .map(|k| ((k * per_frame) as f64, case.u[k]))
            .collect();
        let tenths = f64::from(case.run.tenths());
        let on_exact_tenths = |expiry| -> Vec<f64> {
            equations(
                case.trace,
                tenths,
                &exact_frames,
                Evaluation::ToAFixedPoint,
                expiry,
            )
            .iter()
            .map(|v| v.0)
            .collect()
        };
        let exact = on_exact_tenths(Expiry::Exact);
        assert_eq!(exact, on_exact_tenths(Expiry::Tolerant), "{label}");
        let table = engine(Clock::Table);
        if case.pilot.rate == 1 {
            assert_eq!(
                exact, table,
                "{label}: the clock plays no part at 1 s frames"
            );
        }
        if case.run.on_the_frame_grid(case.pilot.rate) {
            assert_eq!(exact, case.openmodelica, "{label}");
            assert_eq!(table, case.openmodelica, "{label}");
            on_the_grid += 1;
            let column = engine_column(case.trace, case.run, Clock::Table);
            if case.pilot.rate == 10 && kept[&column] != case.openmodelica {
                clock.push(label.clone());
            }
        } else if table != case.openmodelica {
            assert_eq!(case.pilot.rate, 1, "{label}");
            off_the_grid.push(label.clone());
        }
    });
    // On the grid: `start_low` at 0 and 2 s on 1 s frames, and all nine on 0.1 s frames.
    assert_eq!(on_the_grid, 11);
    assert_eq!(off_the_grid.len(), 17);
    assert_eq!(
        clock,
        [
            "stage_tenth_frame cycle hold 0.1",
            "stage_tenth_frame cycle hold 0.3",
            "stage_tenth_frame alternate hold 0.1",
            "stage_tenth_frame alternate hold 0.3",
            "stage_tenth_frame top_stage hold 0.1",
            "stage_tenth_frame top_stage hold 0.3",
        ]
    );
}

/// One run's `(time, u)` frames on a clock and [`equations`] over them.
fn at_frames(
    case: &Case<'_>,
    clock: Clock,
    evaluation: Evaluation,
    expiry: Expiry,
) -> Vec<(f64, bool)> {
    let frames: Vec<(f64, f64)> = case
        .pilot
        .instants(clock)
        .into_iter()
        .zip(case.u.iter().copied())
        .collect();
    equations(case.trace, case.run.seconds(), &frames, evaluation, expiry)
}

/// Claim (a) on one output and the frames it fired at: nothing before the first hold has run,
/// and no firing sooner than the hold after the one before, each by the comparison `expiry`
/// names. Returns (firings, changes).
fn keeps_the_hold(
    label: &str,
    time: &[f64],
    hold: f64,
    run: &[(f64, bool)],
    expiry: Expiry,
) -> (usize, usize) {
    let fired: Vec<usize> = (0..run.len()).filter(|k| run[*k].1).collect();
    let y: Vec<f64> = run.iter().map(|v| v.0).collect();
    let moved = changes(&y);
    // A change of y is a firing, so the gaps between firings bound the gaps between changes.
    assert!(moved.iter().all(|k| run[*k].1), "{label}");
    if let Some(first) = fired.first() {
        assert!(
            expiry.reached(time[*first], time[0] + hold, hold),
            "{label}: frame {first}"
        );
    }
    for pair in fired.windows(2) {
        // The block's own comparison, and the elapsed time to within 1e-9 s (every hold here
        // is at most 2.5 s, so the tolerance is under 2.6e-9 s; at these holds, under 1e-9 s
        // wherever a firing is inside it).
        assert!(
            expiry.reached(time[pair[1]], time[pair[0]] + hold, hold),
            "{label}: {pair:?}"
        );
        assert!(time[pair[1]] - time[pair[0]] > hold - 1e-9, "{label}");
    }
    (fired.len(), moved.len())
}

#[test]
fn the_engine_never_fires_sooner_than_the_hold_less_the_tolerance_after_its_own_last_firing() {
    let (mut firings, mut engine_changes, mut tightest) = (0, 0, f64::INFINITY);
    let mut earliest = f64::INFINITY;
    let (mut before_firings, mut before_changes) = (0, 0);
    for_each_run(|case, engine| {
        let hold = case.run.seconds();
        for clock in case.pilot.clocks {
            let label = format!("{} {clock:?}", case.label);
            let time = case.pilot.instants(*clock);
            // The engine's firings are those of the equations settled at each frame, whose
            // output the first test holds equal to the engine's on every run and clock.
            let settled = at_frames(case, *clock, Evaluation::ToAFixedPoint, Expiry::Tolerant);
            let y: Vec<f64> = settled.iter().map(|v| v.0).collect();
            assert_eq!(y, engine(*clock), "{label}");
            let (fired, _) = keeps_the_hold(&label, &time, hold, &settled, Expiry::Tolerant);
            firings += fired;
            // The engine's own table, with no model: no two changes of y closer than the hold
            // less the tolerance, by the block's comparison, and none before the first hold has
            // run.
            let reached = |k: usize, since: usize| {
                Expiry::Tolerant.reached(time[k], time[since] + hold, hold)
            };
            let moved = changes(&engine(*clock));
            assert!(moved.iter().all(|k| reached(*k, 0)), "{label}");
            for pair in moved.windows(2) {
                assert!(reached(pair[1], pair[0]), "{label}: {pair:?}");
                tightest = tightest.min(time[pair[1]] - time[pair[0]] - hold);
                // How far inside the tolerance the block's own pair is, where it is.
                earliest = earliest.min(time[pair[1]] - (time[pair[0]] + hold));
            }
            engine_changes += moved.len();
            if case.label.ends_with("cycle hold 0.1") && *clock == Clock::Table {
                // At every frame from the first. Under the exact comparison it was 174, and
                // the engine before issue #874's build changed y at 29 frames.
                assert_eq!(moved.len(), 199);
            }
            // The engine before both builds, evaluated once a frame and compared exactly, kept
            // the hold exactly.
            let once = at_frames(case, *clock, Evaluation::Once, Expiry::Exact);
            let (fired, moved) = keeps_the_hold(&label, &time, hold, &once, Expiry::Exact);
            before_firings += fired;
            before_changes += moved;
        }
        // OpenModelica's firings are a hold apart too (found up to 1e-7 s late, so the gap
        // can read a hair short), and none comes before the first hold has run.
        if let Some(first) = case.firings.first() {
            assert!(first.time >= hold, "{}", case.label);
        }
        for pair in case.firings.windows(2) {
            assert!(pair[1].time - pair[0].time > hold - 1e-9, "{}", case.label);
        }
    });
    // Not a vacuous pass. The 2023 changes are the engine's; the 2760 firings are those of the
    // settled equations, which fire where y does not change too. (Under the exact comparison:
    // 1823 and 2570, the holds that waited a frame being fewer holds.)
    assert_eq!((firings, engine_changes), (2760, 2023));
    // The elapsed time between two engine changes is the hold to within the clock's rounding,
    // and where the block's own pair is inside the tolerance it is by one unit in the last
    // place of a time between 16 and 32 s (3.55e-15 s), on accumulated time: the tolerance is
    // used, and by that little.
    assert_eq!(tightest, -(2.0_f64.powi(-48)));
    assert_eq!(earliest, -(2.0_f64.powi(-48)));
    // The engine before both builds fired 931 times and changed y 661 times.
    assert_eq!((before_firings, before_changes), (931, 661));
}

/// How a change of `y` to a stage at a frame sits beside OpenModelica's `y`. Times are tenths
/// of a second.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Beside {
    /// OpenModelica reaches the stage in the same frame interval.
    Together,
    /// OpenModelica is there already and has been for this long: the change trails it.
    Later(u32),
    /// OpenModelica is elsewhere, did not move in this frame interval, and reaches the stage
    /// this much later, before the output leaves it: the change leads it.
    Sooner(u32),
    /// OpenModelica is elsewhere, did not move in this frame interval, and does not reach the
    /// stage before the output leaves it.
    Alone,
    /// OpenModelica moved in this frame interval, to another stage; it reaches this one this
    /// much later, or not before the output leaves it.
    Crossed(Option<u32>),
}

/// A change of `y`: its frame and how it sits beside OpenModelica.
type Placed = (usize, Beside);

/// Every change of `y` of one run set beside OpenModelica's output and firings.
fn beside(case: &Case<'_>, time: &[f64], y: &[f64]) -> Vec<(usize, Beside)> {
    let tool = &case.openmodelica;
    let tenths = |seconds: f64| (seconds * 10.0).round() as u32;
    let moved = changes(y);
    let mut out = Vec::with_capacity(moved.len());
    for (index, &k) in moved.iter().enumerate() {
        let stage = y[k];
        let how = if tool[k] == stage && tool[k - 1] != stage {
            Beside::Together
        } else if tool[k] == stage {
            // Since the first firing of OpenModelica's unbroken stay at this stage.
            let since = case
                .firings
                .iter()
                .rev()
                .skip_while(|firing| firing.time > time[k] + WINDOW)
                .take_while(|firing| firing.y == stage)
                .last()
                .map_or(time[0], |firing| firing.time);
            Beside::Later(tenths(time[k] - since))
        } else {
            let leaves = moved
                .get(index + 1)
                .map_or(time[time.len() - 1], |next| time[*next]);
            let follows = case
                .firings
                .iter()
                .find(|firing| firing.time > time[k] + WINDOW && firing.y == stage)
                .filter(|firing| firing.time <= leaves + WINDOW)
                .map(|firing| tenths(firing.time - time[k]));
            match (tool[k] == tool[k - 1], follows) {
                (true, Some(after)) => Beside::Sooner(after),
                (true, None) => Beside::Alone,
                (false, follows) => Beside::Crossed(follows),
            }
        };
        out.push((k, how));
    }
    out
}

/// The most frames in a row at which two outputs differ.
pub(crate) fn longest_apart(a: &[f64], b: &[f64]) -> usize {
    let (mut run, mut longest) = (0, 0);
    for (x, y) in a.iter().zip(b) {
        run = if x == y { 0 } else { run + 1 };
        longest = longest.max(run);
    }
    longest
}

/// Counts of [`Beside`] in the order together, later, sooner, alone, crossed; then the longest
/// `Later` and the longest time OpenModelica took to follow.
fn tally(found: &[(usize, Beside)]) -> ([usize; 5], u32, u32) {
    let (mut counts, mut later, mut follows) = ([0; 5], 0, 0);
    for (_, how) in found {
        match *how {
            Beside::Together => counts[0] += 1,
            Beside::Later(since) => {
                counts[1] += 1;
                later = later.max(since);
            }
            Beside::Sooner(after) => {
                counts[2] += 1;
                follows = follows.max(after);
            }
            Beside::Alone => counts[3] += 1,
            Beside::Crossed(after) => {
                counts[4] += 1;
                follows = follows.max(after.unwrap_or(0));
            }
        }
    }
    (counts, later, follows)
}

#[test]
fn an_engine_change_meets_trails_or_leads_openmodelica_at_the_pinned_frames() {
    use Beside::{Alone, Crossed, Later, Sooner};
    // 1 s frames, per run: changes that meet OpenModelica's, the longest run of frames at
    // which the two outputs differ, and every other change as (frame, how).
    #[rustfmt::skip]
    let pinned: &[(&str, usize, usize, &[Placed])] = &[
        ("cross hold 0.3", 8, 1, &[(5, Sooner(1)), (10, Sooner(2)), (19, Sooner(2)), (23, Sooner(2)), (24, Later(0)), (25, Sooner(2))]),
        ("cross hold 0.5", 14, 0, &[]),
        ("cross hold 1.5", 7, 2, &[(4, Later(10)), (17, Later(10)), (26, Later(25))]),
        ("cross hold 2.5", 3, 4, &[(3, Crossed(None)), (6, Later(35)), (15, Later(10)), (21, Later(45)), (24, Later(20))]),
        ("ramp hold 0.3", 12, 1, &[(13, Sooner(1)), (24, Sooner(2)), (27, Sooner(2)), (29, Alone)]),
        ("ramp hold 0.5", 16, 0, &[]),
        ("ramp hold 1.5", 9, 2, &[(4, Later(10)), (23, Crossed(None))]),
        ("ramp hold 2.5", 1, 6, &[(3, Crossed(None)), (6, Later(10)), (9, Later(10)), (15, Later(20)), (18, Sooner(5)), (24, Crossed(None))]),
        // `Later(0)`: OpenModelica left the stage between the two frames and came back at the
        // frame instant itself, so the engine meets its return.
        ("counterexample hold 0.3", 6, 1, &[(2, Sooner(2)), (3, Later(0)), (5, Sooner(1)), (8, Sooner(2)), (9, Later(0)), (10, Sooner(2)), (18, Sooner(2)), (21, Sooner(2)), (22, Later(0)), (24, Sooner(1)), (25, Later(0)), (26, Sooner(2)), (27, Later(0)), (28, Sooner(2))]),
        ("late_expiry hold 2.5", 2, 3, &[(3, Crossed(Some(20))), (6, Sooner(15)), (9, Sooner(10)), (22, Sooner(10)), (25, Sooner(5))]),
        ("top_stage hold 0.3", 4, 1, &[(11, Sooner(2)), (27, Sooner(2))]),
        ("top_stage hold 0.5", 6, 0, &[]),
        ("top_stage hold 1.5", 5, 1, &[(27, Sooner(5))]),
        ("top_stage hold 2.5", 2, 1, &[(12, Sooner(5)), (21, Later(10)), (24, Later(10)), (27, Sooner(10))]),
        ("h_low hold 0.5", 14, 0, &[]),
        // At frame 4 the engine before issue #874's build moved by the single evaluation (a
        // sample in the band right after an event); the engine and OpenModelica now wait,
        // armed, for u to leave the band (OpenModelica's hold ended at 3.5 s).
        ("h_low hold 1.5", 5, 1, &[(7, Sooner(10)), (14, Crossed(Some(10))), (16, Sooner(5)), (22, Sooner(10)), (24, Sooner(5)), (29, Later(15))]),
        ("h_high hold 0.5", 14, 0, &[]),
        ("h_high hold 1.5", 8, 2, &[(4, Sooner(10))]),
        ("eight hold 0.3", 24, 1, &[(21, Sooner(2)), (26, Sooner(2))]),
        ("eight hold 0.5", 26, 0, &[]),
        ("eight hold 1.5", 4, 3, &[(2, Crossed(None)), (4, Sooner(5)), (8, Crossed(Some(10))), (14, Crossed(None)), (16, Sooner(5)), (20, Crossed(None)), (22, Sooner(5)), (26, Crossed(None)), (28, Sooner(5))]),
        ("eight hold 2.5", 2, 8, &[(3, Crossed(None)), (6, Alone), (9, Sooner(10)), (12, Sooner(5)), (21, Alone), (24, Alone), (27, Sooner(5))]),
        ("start_low hold 0.0", 0, 0, &[]),
        ("start_low hold 1.5", 4, 2, &[(2, Sooner(10)), (4, Sooner(5)), (10, Sooner(5)), (17, Later(25)), (19, Later(10)), (25, Later(10))]),
        ("start_low hold 2.0", 10, 0, &[]),
    ];
    // 0.1 s frames, per clock over the nine runs: the counts, the longest `Later` and the
    // longest OpenModelica took to follow. Every hold is on the frame grid here, and every one
    // of the engine's 578 changes meets OpenModelica's, on each clock. Under the exact
    // comparison (the table `DVG-000017` keeps) clock arithmetic separated them: a firing one
    // frame late on an input that moves every frame sent the two outputs through different
    // stages for many frames.
    let counted = [
        (Clock::Table, ([452, 9, 9, 23, 0], 2, 2)),
        (Clock::Product, ([413, 35, 8, 50, 0], 72, 2)),
        (Clock::Sum, ([440, 20, 10, 65, 0], 152, 10)),
    ];
    let kept = recorded_under_the_exact_expiry();
    let (mut runs, mut total, mut trails) = (0, Vec::new(), [0; 3]);
    let mut per_clock = [Vec::new(), Vec::new(), Vec::new()];
    let mut per_clock_exact = [Vec::new(), Vec::new(), Vec::new()];
    for_each_run(|case, engine| {
        let name = format!("{} hold {}", case.trace.stem, case.run.hold);
        for (index, clock) in case.pilot.clocks.iter().enumerate() {
            let (time, y) = (case.pilot.instants(*clock), engine(*clock));
            let found = beside(case, &time, &y);
            if case.pilot.rate != 1 {
                per_clock[index].extend(found);
                let exact = &kept[&engine_column(case.trace, case.run, *clock)];
                per_clock_exact[index].extend(beside(case, &time, exact));
                continue;
            }
            let (_, together, apart, others) = pinned[runs];
            assert_eq!(pinned[runs].0, name);
            let rest: Vec<(usize, Beside)> = found
                .iter()
                .copied()
                .filter(|(_, how)| *how != Beside::Together)
                .collect();
            assert_eq!(rest, others, "{name}");
            assert_eq!(found.len() - rest.len(), together, "{name}");
            assert_eq!(longest_apart(&y, &case.openmodelica), apart, "{name}");
            // Observed, not proven: where OpenModelica follows, it is under a hold later.
            let (_, _, follows) = tally(&found);
            assert!(follows == 0 || follows < case.run.tenths(), "{name}");
            for (_, how) in &found {
                if let Beside::Later(since) = how {
                    trails[match since.cmp(&case.run.tenths()) {
                        std::cmp::Ordering::Greater => 0,
                        std::cmp::Ordering::Equal => 1,
                        std::cmp::Ordering::Less => 2,
                    }] += 1;
                }
            }
            if name == "h_low hold 1.5" {
                let last = case
                    .firings
                    .iter()
                    .rev()
                    .find(|f| f.time <= 4.0)
                    .expect("one");
                assert!((last.time, last.t_next) == (2.0, 3.5), "{last:?}");
            }
            total.extend(found);
            runs += 1;
        }
    });
    assert_eq!(runs, pinned.len());
    // Of 289 engine changes on the 1 s runs 206 meet OpenModelica's, 23 trail it (6 of them
    // at the frame instant OpenModelica returns to the stage), 48 lead it (44 where it then
    // follows, 4 where it does not) and 12 cross it. It has been at a stage the engine arrives
    // at for up to 4.5 s (at a 2.5 s hold: longer than the hold). The longest lead is 1.5 s
    // (`late_expiry`, frame 6); the longest it takes to follow at all is 2.0 s, after a
    // crossing (`late_expiry`, frame 3). Before issue #874's build: 142 changes, of which 87
    // met, 17 trailed, 26 led and 12 crossed; the maxima were the same.
    assert_eq!(tally(&total), ([206, 23, 44, 4, 12], 45, 20));
    let sooner = |found: &Placed| match found.1 {
        Beside::Sooner(after) => Some(after),
        _ => None,
    };
    assert_eq!(total.iter().filter_map(sooner).max(), Some(15));
    // Of the 23 trails 4 are longer than the hold, 1 equals it and 18 are shorter.
    assert_eq!(trails, [4, 1, 18]);
    for (((clock, expected), found), exact) in counted.iter().zip(&per_clock).zip(&per_clock_exact)
    {
        assert_eq!(tally(found), ([578, 0, 0, 0, 0], 0, 0), "{clock:?}");
        assert_eq!(
            tally(exact),
            *expected,
            "{clock:?} under the exact comparison"
        );
    }
}

#[test]
fn settled_at_each_frame_the_equations_are_the_engine_and_still_lead_and_trail() {
    // `equations` settled at each frame of the 1 s pilot, which the engine equals on every run
    // (the first test), by hold over the runs at that hold: the counts, the longest `Later`,
    // the longest OpenModelica took to follow, and the longest run of frames at which the
    // outputs differ. These figures were pinned on the equations before issue #874's build,
    // as a model of the engine after it; they did not move.
    let pinned = [
        ("0.0", ([0, 0, 0, 0, 0], 0, 0), 0),
        ("0.3", ([54, 6, 21, 1, 0], 0, 2), 1),
        ("0.5", ([90, 0, 0, 0, 0], 0, 0), 0),
        ("1.5", ([42, 8, 13, 0, 7], 25, 10), 3),
        ("2.0", ([10, 0, 0, 0, 0], 0, 0), 0),
        ("2.5", ([10, 9, 10, 3, 5], 45, 20), 8),
    ];
    let mut by_hold: Vec<(&str, Vec<Placed>, usize)> = pinned
        .iter()
        .map(|(hold, ..)| (*hold, Vec::new(), 0))
        .collect();
    let mut same_as_the_engine = 0;
    for_each_run(|case, engine| {
        if case.pilot.rate != 1 {
            return;
        }
        let time = case.pilot.instants(Clock::Table);
        let settled = at_frames(
            case,
            Clock::Table,
            Evaluation::ToAFixedPoint,
            Expiry::Tolerant,
        );
        let y: Vec<f64> = settled.iter().map(|v| v.0).collect();
        same_as_the_engine += usize::from(y == engine(Clock::Table));
        if case.label.ends_with("h_low hold 1.5") {
            // Without the single evaluation the output waits at frame 4 and moves at frame 5,
            // as OpenModelica does.
            assert_eq!(changes(&y)[..2], [2, 5]);
        }
        let entry = by_hold
            .iter_mut()
            .find(|(hold, ..)| *hold == case.run.hold)
            .expect("a pinned hold");
        entry.1.extend(beside(case, &time, &y));
        entry.2 = entry.2.max(longest_apart(&y, &case.openmodelica));
    });
    // The engine before issue #874's build was this at 13 of the 25 runs: those above the
    // frame period but `h_low` at 1.5 s, and the start below `-h` at hold 0.
    assert_eq!(same_as_the_engine, 25);
    for ((hold, found, apart), expected) in by_hold.iter().zip(pinned) {
        assert_eq!((*hold, tally(found), *apart), expected);
    }
}

#[test]
fn openmodelica_confirms_the_counterexample_the_late_expiry_and_the_start_below_the_band() {
    let [off_grid, _] = pilots();
    let reference = off_grid.reference();
    let firings = off_grid.firings();
    let recorded = off_grid.recorded_engine();
    let near = |list: &[Firing], instants: &[f64]| {
        assert!(list.len() >= instants.len());
        for (firing, instant) in list.iter().zip(instants) {
            // The firing at 1 s is inside the frame's own event, at the instant itself. Every
            // other is the end of a hold between frames, which OpenModelica finds after the
            // instant: by 2.3e-10 s to 2.2e-9 s on these, and none before it.
            assert!(
                (0.0..=2.2e-9).contains(&(firing.time - instant)),
                "{firing:?} near {instant}"
            );
        }
    };
    // The counterexample of the design note, section 2.3: n = 2, hold 0.3 s, u = 0, 0.6, 0.2,
    // 0.6. OpenModelica fires at 1, 1.3, 1.6, 1.9 and 2.2 s, so frame 2 (u = 0.2) falls inside
    // a hold and the output is 0 2 2 2, as the note's model said.
    assert_eq!(reference["counterexample_u"][..4], [0.0, 0.6, 0.2, 0.6]);
    assert_eq!(reference["counterexample_s03"][..4], [0.0, 2.0, 2.0, 2.0]);
    near(&firings["counterexample_s03"], &[1.0, 1.3, 1.6, 1.9, 2.2]);
    assert_eq!(firings["counterexample_s03"][4].y, 1.0);
    // The engine gives 0 2 1 2, as the note's section 2.3 says: it sees the expiry at 1.3 s
    // at the 2 s frame, on 0.2. (The engine before issue #874's build gave 0 2 2 2 for another
    // reason: its one evaluation kept the firing frame's condition, so after the event at 1 s
    // it never fired again.) The whole column: at a 0.3 s hold on 1 s frames each frame is past
    // the last hold, so from frame 1 the output is the stage of that frame's u (0.6 gives 2,
    // 0.2 gives 1), which the settled equations give too.
    assert_eq!(
        recorded["counterexample_e03"],
        [
            0.0, 2.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 1.0, 2.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 1.0,
            2.0, 1.0, 1.0, 2.0, 1.0, 2.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 1.0,
        ]
    );
    // The late expiry: n = 2, hold 2.5 s, u = 0.6, 0.6, 0.6, 0.2. OpenModelica fires at 2.5 s
    // on the 0.6 it holds: y = 2 at frame 3, and the next hold runs to 5 s. The engine sees
    // the expiry at frame 3, on 0.2: y = 1, and its next hold runs to 5.5 s.
    assert_eq!(reference["late_expiry_u"][..4], [0.6, 0.6, 0.6, 0.2]);
    assert_eq!(
        reference["late_expiry_s25"][..6],
        [0.0, 0.0, 0.0, 2.0, 2.0, 1.0]
    );
    near(&firings["late_expiry_s25"], &[2.5, 5.0, 7.5, 10.0]);
    assert_eq!(firings["late_expiry_s25"][0].u, 0.6);
    assert_eq!(
        recorded["late_expiry_e25"][..7],
        [0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0]
    );
    // A start below -h at holdDuration = 0: the output is pre_y_start at every frame, in
    // OpenModelica (which never fires) and in the engine, whatever u does afterwards.
    assert_eq!(reference["start_low_u"][..3], [-0.1, 0.3, 0.6]);
    assert_eq!(reference["start_low_s00"], [1.0; 30]);
    assert_eq!(recorded["start_low_e00"], [1.0; 30]);
    assert!(!firings.contains_key("start_low_s00"));
    // With a hold the same trace stages, in both: at the first frame at or after the hold.
    assert_eq!(reference["start_low_s20"][..5], [1.0, 1.0, 2.0, 2.0, 1.0]);
    assert_eq!(recorded["start_low_e20"], reference["start_low_s20"]);
    assert_eq!(reference["start_low_s15"][..5], [1.0, 1.0, 1.0, 2.0, 2.0]);
    assert_eq!(recorded["start_low_e15"][..5], [1.0, 1.0, 2.0, 2.0, 1.0]);
}

#[test]
fn openmodelica_fires_again_every_hold_at_the_top_stage_and_its_hold_walks_across_the_frames() {
    let [off_grid, _] = pilots();
    let reference = off_grid.reference();
    let firings = &off_grid.firings()["top_stage_s03"];
    // u is 0.8 from frame 1 to frame 10: the top stage of n = 2.
    assert_eq!(reference["top_stage_u"][1..11], [0.8; 10]);
    // The first firing is at the frame's own event at 1 s; then one every 0.3 s on the same
    // held sample, each with y = 2 already: 31 firings before u leaves at 11 s.
    let stay: Vec<&Firing> = firings.iter().filter(|f| f.time < 10.5).collect();
    assert_eq!(stay.len(), 32);
    assert_eq!(stay[0].time, 1.0);
    assert!(stay.iter().all(|f| f.u == 0.8 && f.y == 2.0));
    for pair in stay.windows(2) {
        assert!((pair[1].time - pair[0].time - 0.3).abs() < 1e-8);
    }
    // The hold's phase against the 1 s frames takes every tenth of a second in ten firings.
    let mut phases: Vec<u32> = stay[..10]
        .iter()
        .map(|f| ((f.time * 10.0).round() as u32) % 10)
        .collect();
    assert_eq!(phases, [0, 3, 6, 9, 2, 5, 8, 1, 4, 7]);
    phases.sort_unstable();
    assert_eq!(phases, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    // So when u leaves the top stage at 11 s, OpenModelica answers when the hold in progress
    // ends: at 11.2 s here, inside the frame, and y is 1 from frame 12.
    let answer = firings.iter().find(|f| f.y == 1.0).expect("a firing to 1");
    assert!((answer.time - 11.2).abs() < 1e-7 && answer.u == 0.2);
    assert_eq!(reference["top_stage_s03"][10..13], [2.0, 2.0, 1.0]);
}
