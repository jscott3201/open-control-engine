//! What separates the engine from OpenModelica when `Stage`'s hold is not a whole number of
//! frames, and the claim the owner's ruling of 2026-12-02 on issue #874 rests on, tested on the
//! two tools' outputs (`open_modelica_stage_off_grid.rs` holds the runs and the frame
//! comparison).
//!
//! **The explanation, as a check.** [`equations`] is `Stage.mo` written out. Evaluated in
//! continuous time with `u` held between frames (on a grid of tenths of a second, exact, with
//! the frame's new `u` taken before a hold that ends at the same instant) and iterated to a
//! fixed point, it gives OpenModelica's output at every frame of all 34 runs and fires at every
//! instant OpenModelica fires at, and at no other. Evaluated once at each frame it gives the
//! engine's output on every run and clock. So every difference of the frame comparison comes
//! from when and how often the same equations are evaluated, by three routes:
//!
//! 1. *The expiry is seen late.* OpenModelica fires at the hold's end on the sample it holds;
//!    the engine fires at the first frame at or after it, on that frame's sample, and counts
//!    the next hold from there (`late_expiry`).
//! 2. *OpenModelica fires again every hold while the condition stays true*, always at the top
//!    stage, and each firing restarts the hold, so its hold walks across the frame grid
//!    (`counterexample`, `top_stage`).
//! 3. *The single evaluation* of issue #874 (`DVG-000015`): once the engine has fired, a hold
//!    up to the frame period stops it from firing again while the condition stays true. It
//!    governs the engine's runs at holds of 0.3 and 0.5 s, and of one frame at 0.1 s frames.
//!
//! The equations settled at each frame (the rule of `docs/design/stage-settled-state.md`,
//! modelled here, not built) remove the third and leave the first two; the count of frames
//! where that model still differs from OpenModelica is pinned per run.
//!
//! **The claim.** (a) In the engine no two changes of `y` are closer than `holdDuration`, and
//! none comes before the first hold has run: holds on every run and clock. (b) An engine change
//! comes at the first frame at or after an OpenModelica firing: holds for most changes and
//! fails at the pinned frames, in two ways. *After the hold*: OpenModelica fired at least one
//! hold earlier and is already where the input sends it. *Inside a hold*: OpenModelica fired at
//! least a frame earlier and is still holding, so the engine changes `y` at a frame where
//! OpenModelica cannot, up to `holdDuration` less one frame period before OpenModelica's hold
//! ends. That second kind is what routes 1 and 2 predict (the two holds have different
//! phases), and it does not touch (a): the engine's own previous firing is a full hold back.
//! Whether it is acceptable is the owner's call; this file pins where it happens.
//!
//! **Issue #883.** At 0.1 s frames a hold of three or ten frames ends at `t + holdDuration`,
//! which in `f64` can land a few units in the last place past the frame it names. The engine's
//! comparison is exact, so it then waits one more frame; OpenModelica finds the same instant
//! within 1e-6 s and fires at the named frame every time. The last test counts both.
//!
//! In the `conformance` binary, which no per-PR job runs.

use crate::open_modelica_stage_off_grid::{
    Clock, Firing, Pilot, Run, Trace, WINDOW, differing_frames, engine_column, pilots,
};

/// How often [`equations`] evaluates at an instant.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Evaluation {
    /// Until no variable changes: Modelica's event iteration.
    ToAFixedPoint,
    /// Once: the firing evaluation's condition and checks are what the next instant reads.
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
            let condition = time >= t_next && (check_upper || !check_lower);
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
fn changes(y: &[f64]) -> Vec<usize> {
    (1..y.len()).filter(|k| y[*k] != y[k - 1]).collect()
}

#[test]
fn the_pinned_equations_are_openmodelica_in_continuous_time_and_the_engine_once_a_frame() {
    let (mut runs, mut single_evaluation, mut settled_differing) = (0, 0, Vec::new());
    let mut latest: f64 = 0.0;
    for_each_run(|case, engine| {
        let label = &case.label;
        let (hold, tenths) = (case.run.seconds(), f64::from(case.run.tenths()));
        // Continuous time on exact tenths of a second: u is the last frame's between frames.
        let per_frame = 10 / case.pilot.rate;
        let grid: Vec<(f64, f64)> = (0..=(case.pilot.frames - 1) * per_frame)
            .map(|tick| (tick as f64, case.u[tick / per_frame]))
            .collect();
        let continuous = equations(case.trace, tenths, &grid, Evaluation::ToAFixedPoint);
        let at_frames: Vec<f64> = continuous.iter().step_by(per_frame).map(|v| v.0).collect();
        assert_eq!(at_frames, case.openmodelica, "{label}");
        let fired: Vec<usize> = (0..grid.len()).filter(|tick| continuous[*tick].1).collect();
        assert_eq!(fired.len(), case.firings.len(), "{label}");
        for (tick, firing) in fired.iter().zip(&case.firings) {
            // OpenModelica finds each hold's end a little late and inside the window the frame
            // projection keeps; a firing inside a frame's own event carries the tool's sample
            // instant, which can sit a few 1e-14 s before the decimal. Its tNext is the
            // firing's instant plus the hold.
            let late = firing.time - *tick as f64 / 10.0;
            assert!((-1e-12..WINDOW).contains(&late), "{label}: {firing:?}");
            latest = latest.max(late);
            assert_eq!((firing.u, firing.y), (grid[*tick].1, continuous[*tick].0));
            assert!((firing.t_next - firing.time - hold).abs() < 1e-9, "{label}");
        }
        // Once a frame, on each clock: the engine.
        for clock in case.pilot.clocks {
            let frames: Vec<(f64, f64)> = case
                .pilot
                .instants(*clock)
                .into_iter()
                .zip(case.u.iter().copied())
                .collect();
            let once: Vec<f64> = equations(case.trace, hold, &frames, Evaluation::Once)
                .iter()
                .map(|v| v.0)
                .collect();
            assert_eq!(once, engine(*clock), "{label} {clock:?}");
            if *clock == Clock::Table {
                let settled: Vec<f64> =
                    equations(case.trace, hold, &frames, Evaluation::ToAFixedPoint)
                        .iter()
                        .map(|v| v.0)
                        .collect();
                single_evaluation += usize::from(settled != once);
                settled_differing.push(differing_frames(&settled, &case.openmodelica).len());
            }
        }
        runs += 1;
    });
    assert_eq!(runs, 34);
    // The latest OpenModelica found a hold's end: the lateness adds up from firing to firing.
    assert!((2.1e-7..2.3e-7).contains(&latest), "{latest}");
    // The single evaluation changes the engine's output on 15 runs: the 14 whose hold is above
    // 0 and at most the frame period, and `h_low` at 1.5 s (a sample in a band right after an
    // event).
    assert_eq!(single_evaluation, 15);
    // Frames where the equations settled at each frame still differ from OpenModelica, per run
    // in pilot order: what frame sampling alone leaves. At a hold of half a frame it is none.
    #[rustfmt::skip]
    assert_eq!(settled_differing, [
        5, 0, 6, 10,   4, 0, 4, 15,   9,   10,   2, 0, 1, 4,   0, 6,   0, 4,   2, 0, 13, 16,
        0, 9, 0,
        25, 81, 0,   20, 56, 0,   1, 1, 0,
    ]);
}

#[test]
fn the_engine_never_changes_its_output_sooner_than_the_hold() {
    let mut engine_changes = 0;
    for_each_run(|case, engine| {
        let hold = case.run.seconds();
        for clock in case.pilot.clocks {
            let label = format!("{} {clock:?}", case.label);
            let time = case.pilot.instants(*clock);
            let moved = changes(&engine(*clock));
            if let Some(first) = moved.first() {
                assert!(time[*first] >= time[0] + hold, "{label}: frame {first}");
            }
            for pair in moved.windows(2) {
                // The block's own comparison, and the elapsed time to within rounding.
                assert!(time[pair[1]] >= time[pair[0]] + hold, "{label}: {pair:?}");
                assert!(time[pair[1]] - time[pair[0]] > hold - 1e-9, "{label}");
            }
            engine_changes += moved.len();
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
    // Not a vacuous pass: this many changes of y were checked.
    assert_eq!(engine_changes, 661);
}

/// How an engine change at a frame sits against OpenModelica's firings.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Against {
    /// OpenModelica fired after the frame before and no later than this one.
    AtAFiring,
    /// OpenModelica's last firing is at least a frame back and its hold has this many tenths
    /// of a second left.
    InsideAHold(u32),
    /// OpenModelica's last firing is at least a frame and at least a hold back.
    AfterTheHold,
}

/// Every engine change of one run on one clock that is not at an OpenModelica firing.
fn off_a_firing(case: &Case<'_>, clock: Clock, engine: &[f64]) -> Vec<(usize, Against)> {
    let time = case.pilot.instants(clock);
    let (hold, period) = (case.run.seconds(), 1.0 / case.pilot.rate as f64);
    changes(engine)
        .into_iter()
        .filter_map(|k| {
            let last = case
                .firings
                .iter()
                .rev()
                .find(|firing| firing.time <= time[k] + WINDOW)
                .unwrap_or_else(|| panic!("{}: no firing by frame {k}", case.label));
            let since = time[k] - last.time;
            let against = if since < period - WINDOW {
                Against::AtAFiring
            } else if since < hold - WINDOW {
                // The engine is ahead of the end of OpenModelica's hold by less than the
                // hold less one frame.
                assert!(hold - since <= hold - period + WINDOW, "{}", case.label);
                Against::InsideAHold(((hold - since) * 10.0).round() as u32)
            } else {
                Against::AfterTheHold
            };
            (against != Against::AtAFiring).then_some((k, against))
        })
        .collect()
}

#[test]
fn an_engine_change_is_at_an_openmodelica_firing_or_at_a_pinned_frame() {
    use Against::{AfterTheHold as After, InsideAHold as Inside};
    // 1 s frames: every change that is not at a firing, as (frame, how). Runs not listed have
    // none: every hold of 0.3 and 0.5 s (where the engine changes at most four times), both
    // `h_high` runs, and `start_low` at 0 and 2 s.
    #[rustfmt::skip]
    let pinned: &[(&str, &[(usize, Against)])] = &[
        ("cross hold 1.5", &[(4, Inside(5)), (17, Inside(5)), (26, After)]),
        ("cross hold 2.5", &[(6, After), (15, Inside(15)), (21, Inside(5)), (24, Inside(5))]),
        ("ramp hold 1.5", &[(4, Inside(5))]),
        ("ramp hold 2.5", &[(6, Inside(15)), (9, Inside(15)), (15, Inside(5)), (18, Inside(5))]),
        ("late_expiry hold 2.5", &[(6, Inside(15)), (9, Inside(10)), (22, Inside(10)), (25, Inside(5))]),
        ("top_stage hold 1.5", &[(27, Inside(5))]),
        ("top_stage hold 2.5", &[(12, Inside(5)), (21, Inside(15)), (24, Inside(15)), (27, Inside(10))]),
        ("h_low hold 1.5", &[(4, After), (16, Inside(5)), (24, Inside(5))]),
        ("eight hold 1.5", &[(4, Inside(5)), (16, Inside(5)), (22, Inside(5)), (28, Inside(5))]),
        ("eight hold 2.5", &[(6, Inside(15)), (9, Inside(10)), (12, Inside(5)), (21, Inside(15)), (24, Inside(10)), (27, Inside(5))]),
        ("start_low hold 1.5", &[(4, Inside(5)), (10, Inside(5)), (17, After), (19, Inside(5)), (25, Inside(5))]),
    ];
    // 0.1 s frames: (run, clock, changes inside a hold, changes after the hold). Here a change
    // inside a hold is the frame the engine waited for after the hold's end landed one unit in
    // the last place past its frame: OpenModelica fired a frame earlier.
    #[rustfmt::skip]
    let counted: &[(&str, Clock, usize, usize)] = &[
        ("cycle hold 0.3", Clock::Table, 23, 0),
        ("cycle hold 0.3", Clock::Product, 49, 0),
        ("cycle hold 0.3", Clock::Sum, 44, 0),
        ("cycle hold 1.0", Clock::Sum, 17, 0),
        ("alternate hold 0.3", Clock::Table, 16, 0),
        ("alternate hold 0.3", Clock::Product, 40, 0),
        ("alternate hold 0.3", Clock::Sum, 10, 0),
        ("alternate hold 1.0", Clock::Product, 2, 0),
        ("alternate hold 1.0", Clock::Sum, 12, 0),
        ("top_stage hold 0.3", Clock::Table, 1, 0),
        ("top_stage hold 0.3", Clock::Product, 2, 0),
        ("top_stage hold 0.3", Clock::Sum, 2, 1),
        ("top_stage hold 1.0", Clock::Sum, 8, 0),
    ];
    let (mut seen, mut seen_counts) = (Vec::new(), Vec::new());
    for_each_run(|case, engine| {
        let name = format!("{} hold {}", case.trace.stem, case.run.hold);
        for clock in case.pilot.clocks {
            let found = off_a_firing(case, *clock, &engine(*clock));
            if found.is_empty() {
                continue;
            }
            if case.pilot.rate == 1 {
                let (_, frames) = pinned
                    .iter()
                    .find(|(run, _)| *run == name)
                    .unwrap_or_else(|| panic!("{name}: {found:?}"));
                assert_eq!(found, *frames, "{name}");
                seen.push(name.clone());
            } else {
                let inside = found
                    .iter()
                    .filter(|(_, how)| *how != Against::AfterTheHold)
                    .count();
                seen_counts.push((name.clone(), *clock, inside, found.len() - inside));
            }
        }
    });
    assert_eq!(seen.len(), pinned.len());
    assert_eq!(seen_counts.len(), counted.len());
    for (found, expected) in seen_counts.iter().zip(counted) {
        assert_eq!(
            (found.0.as_str(), found.1, found.2, found.3),
            *expected,
            "{found:?}"
        );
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
            // OpenModelica finds the hold's end a little late: under 1e-8 s on these.
            assert!(
                (0.0..1e-8).contains(&(firing.time - instant)),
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
    // The engine as it is gives 0 2 2 2 here too, for another reason: its one evaluation
    // keeps the firing frame's condition, so after the event at 1 s it never fires again
    // (issue #874's first finding, at any hold up to the frame period).
    assert_eq!(recorded["counterexample_e03"], {
        let mut stuck = vec![2.0; 30];
        stuck[0] = 0.0;
        stuck
    });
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

#[test]
fn at_a_tenth_of_a_second_the_engine_waits_a_frame_where_openmodelica_fires_at_the_named_one() {
    let [_, tenth] = pilots();
    let reference = tenth.reference();
    let recorded = tenth.recorded_engine();
    let firings = tenth.firings();
    let cycle = &tenth.traces[0];
    assert_eq!(cycle.stem, "cycle");
    // `cycle` puts u in another stage at every frame a hold can end on, so every firing
    // changes y and the frames between two changes are the hold as the tool counted it.
    let gaps = |y: &[f64]| -> Vec<usize> {
        changes(y)
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect()
    };
    let count = |gaps: &[usize], frames: usize| gaps.iter().filter(|gap| **gap == frames).count();
    // (hold, frames, clock, holds that ended at the named frame, holds one frame longer,
    // frame pairs k, k + frames of the clock with t(k) + hold > t(k + frames)).
    #[rustfmt::skip]
    let pinned = [
        ("0.3", 3, Clock::Table, 49, 12, 41),
        ("0.3", 3, Clock::Product, 48, 13, 39),
        ("0.3", 3, Clock::Sum, 22, 32, 123),
        ("1.0", 10, Clock::Table, 18, 0, 0),
        ("1.0", 10, Clock::Product, 18, 0, 5),
        ("1.0", 10, Clock::Sum, 6, 11, 121),
    ];
    for (hold, frames, clock, on_time, late, past) in pinned {
        let run = cycle.runs.iter().find(|run| run.hold == hold).expect(hold);
        let label = format!("hold {hold} {clock:?}");
        // OpenModelica: every hold ends at the frame it names, within 1e-6 s after it.
        let openmodelica = gaps(&reference[&format!("cycle_s{}", run.tag())]);
        assert!(openmodelica.iter().all(|gap| *gap == frames), "{label}");
        let list = &firings[&format!("cycle_s{}", run.tag())];
        assert!(list.len() > openmodelica.len(), "{label}");
        for firing in list {
            let frame = (firing.time * 10.0).round() / 10.0;
            assert!((0.0..WINDOW).contains(&(firing.time - frame)), "{firing:?}");
        }
        // The engine: the named frame, or one more.
        let engine = gaps(&recorded[&engine_column(cycle, run, clock)]);
        assert_eq!(
            (count(&engine, frames), count(&engine, frames + 1)),
            (on_time, late),
            "{label}: {engine:?}"
        );
        assert_eq!(engine.len(), on_time + late, "{label}");
        // The arithmetic behind it, over every frame pair of the run.
        let time = tenth.instants(clock);
        let seconds = run.seconds();
        let landing = (0..tenth.frames - frames)
            .filter(|k| time[*k] + seconds > time[k + frames])
            .count();
        assert_eq!(landing, past, "{label}");
    }
    // At a hold of one frame the engine as it is fires 29 times where OpenModelica fires 199
    // (the single evaluation), so that run shows nothing about the landing.
    assert_eq!(firings["cycle_s01"].len(), 199);
    assert_eq!(changes(&recorded["cycle_e01"]).len(), 29);
}
