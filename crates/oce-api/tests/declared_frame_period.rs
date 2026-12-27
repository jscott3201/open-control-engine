//! A host declares its frame period (`docs/design/declared-frame-period.md` §1, §2 and §6; issue
//! #1314): what the period is a promise of, what a window does when a frame does not keep it, and
//! that a compiled program is the one the facade runs.
//!
//! The promise is that every two consecutive gaps between frames together last at least one
//! declared period. The program is one `MovingAverage` between a boundary input and output, so its
//! output is the window's own. A run without a period is the measure: at these stamps its ring
//! joins nothing. `oce-blocks`' `declared_period_histories.rs` holds the block to an unbounded
//! history over many more of them, and `library_rule_frame_period.rs` has whole fault rules.

// Shared helpers, declared once for this binary in its root `facade.rs`.
use crate::blob_corpus::{FIXTURES, fixture_bytes, golden};
use crate::blob_declared::{
    GOLDEN_FIXTURE, GOLDEN_SECONDS, WINDOWED, compiled_for, golden_path, period,
};
use crate::event_documents::{Blk, Doc, iri};
use crate::expected_error::expected;
use oce_api::{
    AssertEvent, Engine, EngineOptions, ExecutionMode, FramePeriod, RuntimeWarningCode, Value,
    inspect_blob,
};
use oce_graph::blob::{BlobError, CheckedExecutable, Executable};

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// The declared period of every run here, in seconds, and the slots it gives half an hour.
const PERIOD: f64 = 60.0;
const SLOTS: f64 = 61.0;
/// The inputs lie in `[-50, 50)`.
const RANGE: f64 = 100.0;

fn engine(execution_mode: ExecutionMode, frame_period: Option<FramePeriod>) -> Engine {
    let mut options = EngineOptions::default();
    options.execution_mode = execution_mode;
    options.frame_period = frame_period;
    Engine::with_options(options)
}

/// One window of half an hour, from the boundary input `u` to the boundary output `y`.
fn window() -> Vec<u8> {
    one_block("Reals.MovingAverage", ("delta", "1800.0"))
}

/// A block with one Real input, output and parameter, between a boundary input and output.
fn one_block(class: &'static str, (parameter, value): (&'static str, &'static str)) -> Vec<u8> {
    let mut document = Doc::default();
    document.blocks.push(Blk {
        name: "block",
        class,
        params: vec![(parameter, "Real", value)],
        ins: vec![("u", "Real")],
        outs: vec![("y", "Real")],
    });
    document.inputs.push(("u", "Real", vec!["block.u"]));
    document.outputs.push(("y", "Real"));
    document.wires.push(("block.y", "y"));
    document.bytes()
}

fn loaded(mode: ExecutionMode, frame_period: Option<FramePeriod>, document: &[u8]) -> Engine {
    let mut engine = engine(mode, frame_period);
    let _ = engine.load_cxf(document).unwrap();
    engine
}

/// The input of the frame at `t`, seeded by its time: neighbours have nothing in common.
fn input(t: f64) -> f64 {
    let mut bits = t.to_bits() ^ 0x9e37_79b9_7f4a_7c15;
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((bits ^ (bits >> 31)) >> 11) as f64 / (1u64 << 53) as f64 * RANGE - RANGE / 2.0
}

/// One frame of the facade: the output and the warnings.
fn frame(engine: &mut Engine, t: f64) -> (f64, Vec<AssertEvent>) {
    let path = iri("u");
    let plan = engine
        .prepare_frame(t, &[(path.as_str(), Value::Real(input(t)))])
        .unwrap();
    let frame = engine.execute_frame(plan).unwrap();
    let [(_, Value::Real(y))] = frame.outputs() else {
        panic!("one Real output: {:?}", frame.outputs());
    };
    (*y, frame.diagnostics().to_vec())
}

/// What a run showed: the output after every frame, and the time of each warning.
struct Run {
    outputs: Vec<f64>,
    warnings: Vec<f64>,
}

/// Run the window at `times`, and the program its engine compiles beside it: outputs, warnings and
/// refusals are the same frame by frame.
fn run(mode: ExecutionMode, frame_period: Option<FramePeriod>, times: &[f64]) -> Run {
    let mut engine = loaded(mode, frame_period, &window());
    let blob = engine.compile_blob().unwrap().bytes;
    let mut live = Executable::from_blob_declared(&blob, frame_period).unwrap();
    let mut checked = CheckedExecutable::from_blob_declared(&blob, frame_period).unwrap();
    let (warned_live, warned_checked) = (Warnings::default(), Warnings::default());
    let mut run = Run {
        outputs: Vec::new(),
        warnings: Vec::new(),
    };
    for &t in times {
        let (y, warnings) = frame(&mut engine, t);
        let values = [Value::Real(input(t))];
        live.execute_frame(t, &values, &warned_live).unwrap();
        checked.execute_frame(t, &values, &warned_checked).unwrap();
        for output in [live.output(0), checked.output(0)] {
            assert!(output.unwrap().bit_eq(&Value::Real(y)), "{mode:?} {t}");
        }
        assert_eq!(live.state_words(), checked.state_words(), "{mode:?} {t}");
        for warning in &warnings {
            assert_eq!(warning.code, RuntimeWarningCode::MovingAverageCoalesced);
            assert_eq!(warning.t.to_bits(), t.to_bits());
            assert!(
                warning.message.contains("declared frame period"),
                "{}",
                warning.message
            );
        }
        run.outputs.push(y);
        run.warnings
            .extend(warnings.iter().map(|warning| warning.t));
        for warned in [&warned_live, &warned_checked] {
            assert_eq!(*warned.0.borrow(), run.warnings, "{mode:?} {t}");
        }
    }
    run
}

/// The time of each warning a compiled program gave.
#[derive(Default)]
struct Warnings(std::cell::RefCell<Vec<f64>>);

impl oce_blocks::Diagnostics for Warnings {
    fn warn(
        &self,
        _block: &str,
        _block_index: u32,
        code: RuntimeWarningCode,
        _message: &str,
        t: f64,
    ) {
        assert_eq!(code, RuntimeWarningCode::MovingAverageCoalesced);
        self.0.borrow_mut().push(t);
    }
}

/// Frame `k` of the plan the period was declared for.
fn planned(k: u32) -> f64 {
    PERIOD * f64::from(k)
}

/// The planned frames from `k` on, enough of them to fill the window twice.
fn plan_from(k: u32) -> impl Iterator<Item = f64> {
    (k..k + 70).map(planned)
}

#[test]
fn the_options_choose_the_mode_and_the_period_and_a_load_changes_neither() {
    for mode in MODES {
        for frame_period in [None, Some(period(f64::from_bits(1))), Some(period(PERIOD))] {
            let mut engine = engine(mode, frame_period);
            // Before any load, after one, and after a second program and a refused one.
            assert_eq!(engine.execution_mode(), mode);
            assert_eq!(engine.declared_frame_period(), frame_period);
            for document in [window(), fixture_bytes(GOLDEN_FIXTURE), b"{}".to_vec()] {
                let _ = engine.load_cxf(&document);
                assert_eq!(engine.execution_mode(), mode);
                assert_eq!(engine.declared_frame_period(), frame_period);
            }
        }
        let plain = Engine::with_execution_mode(mode);
        assert_eq!(plain.execution_mode(), mode);
        assert_eq!(plain.declared_frame_period(), None);
    }
    let options = EngineOptions::default();
    assert_eq!(options.execution_mode, ExecutionMode::default());
    assert_eq!(options.frame_period, None);
    for plain in [Engine::new(), Engine::with_options(options)] {
        assert_eq!(plain.execution_mode(), Engine::new().execution_mode());
        assert_eq!(plain.declared_frame_period(), None);
    }
}

/// Histories a host with a frame a minute has on a good day and on a bad one. In each of them every
/// two consecutive gaps last a minute or more, so none of them changes a bit or warns.
#[test]
fn frames_that_keep_the_promise_give_the_outputs_of_an_engine_without_a_period() {
    let early = [planned(4) + 5.0];
    let histories: [(&str, Vec<f64>); 7] = [
        ("planned", plan_from(0).collect()),
        (
            // The first frame has no gap before it, so the second may follow it at any distance.
            "a second frame right after the first",
            [0.0, 0.001].into_iter().chain(plan_from(1)).collect(),
        ),
        (
            "a skipped frame",
            plan_from(0).take(12).chain(plan_from(13)).collect(),
        ),
        (
            "a frame between two planned ones",
            plan_from(0)
                .take(5)
                .chain(early)
                .chain(plan_from(5))
                .collect(),
        ),
        (
            "every tenth frame almost a period late",
            plan_from(0)
                .enumerate()
                .map(|(k, t)| if k % 10 == 9 { t + 59.0 } else { t })
                .collect(),
        ),
        (
            "nothing for longer than the window, then the plan again",
            plan_from(0).take(20).chain(plan_from(60)).collect(),
        ),
        (
            "a frame every 30 s, from a time that is no whole number",
            (0..140).map(|k| 0.1 + 30.0 * f64::from(k)).collect(),
        ),
    ];
    for (name, times) in histories {
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{name}");
        for mode in MODES {
            // The clock's zero does not matter: before it, at it and on a wall clock.
            for start in [-86_400.0, 0.0, 1.8e9] {
                let times: Vec<f64> = times.iter().map(|t| start + t).collect();
                let undeclared = run(mode, None, &times);
                let declared = run(mode, Some(period(PERIOD)), &times);
                for ((t, a), b) in times.iter().zip(&declared.outputs).zip(&undeclared.outputs) {
                    assert_eq!(a.to_bits(), b.to_bits(), "{name} from {start}: {t}");
                }
                assert!(declared.warnings.is_empty(), "{name} from {start}");
                assert!(undeclared.warnings.is_empty(), "{name} from {start}");
            }
        }
    }
}

/// Frames that come closer than the period allows. The window joins history points, says so once in
/// the run, at the first join, and goes on within the bound of the design note: half a slot's
/// share of the input's range.
#[test]
fn frames_that_break_the_promise_warn_once_and_keep_the_outputs_near() {
    let after =
        |k: u32, seconds: &[f64]| -> Vec<f64> { seconds.iter().map(|s| planned(k) + s).collect() };
    // The plan goes on a little late, so that the window's far end later lies on a frame of the
    // burst whose history point is gone. At the planned times it would lie on points that stay,
    // and the outputs would be the exact ones.
    let late = |k: u32, seconds: f64| plan_from(k).map(move |t| t + seconds);
    let histories: [(&str, Vec<f64>, f64); 5] = [
        (
            // The gaps before the third of them are 5 s and 5 s.
            "two early frames in one period",
            plan_from(0)
                .take(41)
                .chain(after(40, &[5.0, 10.0]))
                .chain(late(41, 5.0))
                .collect(),
            planned(40) + 10.0,
        ),
        (
            "right at the start",
            [0.0, 1.0, 2.0].into_iter().chain(late(1, 1.0)).collect(),
            2.0,
        ),
        (
            "a host three times as fast as it declared",
            (0..300).map(|k| 20.0 * f64::from(k)).collect(),
            40.0,
        ),
        (
            "a backlog after a pause, with stamps close together",
            plan_from(0)
                .take(40)
                .chain(after(50, &[0.0, 0.5, 1.0, 1.5, 2.0]))
                .chain(late(51, 1.0))
                .collect(),
            planned(50) + 1.0,
        ),
        (
            "two bursts, of which only the first is reported",
            plan_from(0)
                .take(41)
                .chain(after(40, &[1.0, 2.0, 3.0]))
                .chain(late(41, 2.0))
                .chain(after(110, &[3.0, 4.0, 5.0]))
                .chain(late(111, 4.0))
                .collect(),
            planned(40) + 2.0,
        ),
    ];
    for (name, times, first) in histories {
        for mode in MODES {
            let undeclared = run(mode, None, &times);
            assert!(undeclared.warnings.is_empty(), "{name}");
            let declared = run(mode, Some(period(PERIOD)), &times);
            assert_eq!(declared.warnings, [first], "{name}");
            let mut worst = 0.0f64;
            for ((&t, a), b) in times.iter().zip(&declared.outputs).zip(&undeclared.outputs) {
                if t < first {
                    assert_eq!(a.to_bits(), b.to_bits(), "{name}: {t}");
                }
                worst = worst.max((a - b).abs());
            }
            assert!(worst > 0.0, "{name}: joining history has to show");
            assert!(worst <= RANGE / (2.0 * SLOTS) + 1e-9, "{name}: {worst}");
        }
    }
}

/// What a host's clock may do (`docs/host-responsibilities.md`, "Time is host-supplied"), on the
/// longest common window. A day at a frame a minute has 2,881 slots, so its history points may not
/// come closer than 59.98 s in two gaps: a stamp that is off by a few hundredths of a second is
/// enough, once a frame lies between two planned ones.
#[test]
fn stamps_may_be_off_while_two_gaps_still_last_a_period() {
    let day = one_block("Reals.MovingAverage", ("delta", "86400.0"));
    // Two days and a bit. Each stamp is off its due time by its own share of `most`.
    let due = |k: u32| 1.8e9 + planned(k);
    let off = |k: u32, most: f64| due(k) + most * input(f64::from(k)) / (RANGE / 2.0);
    let frames = 0..3_200u32;
    let planned_only = |most: f64| -> Vec<f64> { frames.clone().map(|k| off(k, most)).collect() };
    // An extra frame `after` seconds behind the due time of one planned frame in `every`.
    let with_extra = |most: f64, every: u32, after: f64| -> Vec<f64> {
        let one = |k: u32| {
            let extra = (k % every == every / 2).then_some(due(k) + after);
            [Some(off(k, most)), extra].into_iter().flatten()
        };
        frames.clone().flat_map(one).collect()
    };
    // One extra frame just before a planned one and the next just after it, once in the run.
    let around_a_planned_one = |before: f64, after: f64| -> Vec<f64> {
        let one = |k: u32| {
            let early = (k == 1_600).then_some(due(k) - before);
            let late = (k == 1_600).then_some(due(k) + after);
            [early, Some(due(k)), late].into_iter().flatten()
        };
        frames.clone().flat_map(one).collect()
    };
    let minute = PERIOD;
    let histories: [(&str, f64, Vec<f64>, bool); 9] = [
        (
            "planned frames, off by 0.05 s",
            minute,
            planned_only(0.05),
            true,
        ),
        (
            "planned frames, off by 29.9 s",
            minute,
            planned_only(29.9),
            true,
        ),
        (
            "due stamps, an extra frame in every gap",
            minute,
            with_extra(0.0, 1, 25.0),
            true,
        ),
        (
            "due stamps, extra frames close to them",
            minute,
            with_extra(0.0, 1, 0.001),
            true,
        ),
        (
            "off by 0.05 s, with extra frames",
            minute,
            with_extra(0.05, 40, 25.0),
            false,
        ),
        (
            "the same, declared 0.1 s shorter",
            minute - 0.1,
            with_extra(0.05, 40, 25.0),
            true,
        ),
        (
            "the same in every gap",
            minute - 0.1,
            with_extra(0.05, 1, 25.0),
            true,
        ),
        (
            "two extra frames a period apart",
            minute,
            around_a_planned_one(20.0, 40.0),
            true,
        ),
        (
            "two extra frames 40 s apart",
            minute,
            around_a_planned_one(20.0, 20.0),
            false,
        ),
    ];
    let mode = ExecutionMode::Reference;
    for (name, declared, times, kept) in histories {
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{name}");
        let shortest = times.windows(3).map(|three| three[2] - three[0]);
        let shortest = shortest.fold(f64::INFINITY, f64::min);
        assert_eq!(shortest >= declared, kept, "{name}: {shortest}");
        let mut engines = [None, Some(period(declared))].map(|p| loaded(mode, p, &day));
        let (mut differ, mut warned) = (0, [0, 0]);
        for &t in &times {
            let [undeclared, declared] = engines.each_mut().map(|engine| frame(engine, t));
            differ += usize::from(undeclared.0.to_bits() != declared.0.to_bits());
            warned[0] += undeclared.1.len();
            warned[1] += declared.1.len();
        }
        assert_eq!(warned, [0, usize::from(!kept)], "{name}");
        assert_eq!(differ == 0, kept, "{name}: {differ}");
    }
}

/// The warning comes once in a run and again in the next one, because a fresh start is exact.
#[test]
fn a_fresh_start_warns_again() {
    for mode in MODES {
        let mut engine = loaded(mode, Some(period(PERIOD)), &window());
        for _ in 0..2 {
            let warned = (0..90)
                .filter(|&k| !frame(&mut engine, 20.0 * f64::from(k)).1.is_empty())
                .count();
            assert_eq!(warned, 1, "{mode:?}");
            let _ = engine.load_cxf(&window()).unwrap();
        }
    }
}

/// `compile_blob` passes the engine's own period, and the blob is the one the blocks of that period
/// give. Every catalog program is compared, because the encoder can only notice a period that does
/// not fit the blocks, which it cannot in a program without a window: 43 of the 46.
#[test]
fn a_compiled_program_records_the_period_of_its_engine() {
    let mut windowless = 0;
    for name in FIXTURES {
        let document = fixture_bytes(name);
        let undeclared = golden(name);
        for frame_period in [None, Some(period(GOLDEN_SECONDS)), Some(period(PERIOD))] {
            let engine = loaded(ExecutionMode::Checked, frame_period, &document);
            let blob = engine.compile_blob().unwrap();
            assert!(
                blob.bytes == compiled_for(&undeclared, frame_period),
                "{name} {frame_period:?}"
            );
            let summary = inspect_blob(&blob.bytes).unwrap();
            assert_eq!(summary.frame_period, frame_period, "{name}");
            assert_eq!(summary.decode_refusal, None, "{name}");
            assert_eq!(
                summary.content_id.as_ref(),
                Some(&blob.content_id),
                "{name}"
            );
            // The target asks for its own period and runs no program made for another one.
            let requested = Some(period(PERIOD));
            let refusal = Executable::from_blob_declared(&blob.bytes, requested).err();
            if frame_period == requested {
                assert_eq!(refusal, None, "{name}");
            } else {
                let mismatch = expected!(BlobError::FramePeriodMismatch {
                    recorded: frame_period,
                    requested,
                });
                assert_eq!(refusal, mismatch, "{name}");
            }
        }
        windowless += usize::from(!WINDOWED.contains(name));
    }
    assert_eq!(windowless, 43);
}

/// The one checked-in blob with a period (issue #1313) was written without a facade that declares
/// one. An engine that declares its period writes the same bytes.
#[test]
fn the_facade_writes_the_checked_in_blob_of_a_declared_period() {
    for mode in MODES {
        let engine = loaded(
            mode,
            Some(period(GOLDEN_SECONDS)),
            &fixture_bytes(GOLDEN_FIXTURE),
        );
        let written = engine.compile_blob().unwrap().bytes;
        assert!(written == std::fs::read(golden_path()).unwrap(), "{mode:?}");
    }
}

/// A tuned engine compiles for its own period too: the blob is that of an engine which loaded the
/// edited program. With one block there is nothing else to notice a lost period by, and without a
/// window the encoder cannot.
#[test]
fn an_engine_tuned_by_a_resume_compiles_for_its_period() {
    let programs = [
        ("Reals.MovingAverage", "delta", ["1800.0", "900.0"], 900.0),
        (
            "Discrete.UnitDelay",
            "samplePeriod",
            ["60.0", "120.0"],
            120.0,
        ),
        ("Reals.MultiplyByParameter", "k", ["2.0", "3.0"], 3.0),
    ];
    for mode in MODES {
        for frame_period in [None, Some(period(PERIOD))] {
            for (class, parameter, [loaded_with, tuned_to], value) in programs {
                let context = format!("{mode:?} {frame_period:?} {class}");
                let first = one_block(class, (parameter, loaded_with));
                let mut engine = loaded(mode, frame_period, &first);
                frame(&mut engine, 0.0);
                engine.halt().unwrap();
                engine
                    .set_param(&iri(&format!("block.{parameter}")), Value::Real(value))
                    .unwrap();
                let _ = engine.resume().unwrap();
                let tuned = engine.compile_blob().unwrap();
                let recorded = inspect_blob(&tuned.bytes).unwrap().frame_period;
                assert_eq!(recorded, frame_period, "{context}");
                let edited = one_block(class, (parameter, tuned_to));
                let edited = loaded(mode, frame_period, &edited).compile_blob().unwrap();
                assert!(tuned.bytes == edited.bytes, "{context}");
                assert!(Executable::from_blob_declared(&tuned.bytes, frame_period).is_ok());
            }
        }
    }
}

/// Every child of a seed compiles the program of the seed's engine.
#[test]
fn a_seeds_child_compiles_for_the_period_of_the_seed() {
    let declared = Some(period(PERIOD));
    let parent = loaded(ExecutionMode::Checked, declared, &window());
    let blob = parent.compile_blob().unwrap().bytes;
    let Ok(seed) = parent.into_run_seed() else {
        panic!("a fresh engine becomes a seed");
    };
    let child = seed.fresh_engine().unwrap();
    assert_eq!(child.declared_frame_period(), declared);
    assert_eq!(child.compile_blob().unwrap().bytes, blob);
}
