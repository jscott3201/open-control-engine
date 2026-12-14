//! `CDL.Integers.Stage` stores its settled state (issue #874,
//! `docs/design/stage-settled-state.md`), at the facade: the facade beside the decoded blob, a
//! run repeated, capture and restore with a hold running, a snapshot whose condition word breaks
//! the state contract's equality, and a repeated timestamp. Then the checks that read the
//! parameters (issue #892): a snapshot whose condition word is true where the hold moves `tNext`
//! (the shape a 0.7.0 development build wrote), whose `tNext` is more than one hold after its
//! time, or whose stage or thresholds the block cannot write, each refused on the restore path
//! with the target left at its load state, and on the decoded blob's. A genuine positive-hold
//! latch on either clock sign refuses capture and restore while the engine runs on (#1051).
//!
//! The model is [`DOCUMENT`]: one `Stage` with `n = 2`, `holdDuration = 1 s` and the default
//! `h = 0.01`, from the boundary input `u` to the boundary output `y`, run here one frame a
//! second, so the hold is one frame. The block's rule, its literal event-iteration reference and
//! its state contract are pinned in `oce-blocks` (`integers_stage_settled_tests.rs`,
//! `integers_stage_state_tests.rs`); `engine_0_6_0_artefacts.rs` holds the snapshot release 0.6.0
//! wrote of this model.

use oce_api::{Engine, EngineStateError, EngineStateSnapshot, OcError, Value};
use oce_graph::blob::{Executable, StateWordsRefusal};

use crate::state_old_layout::snapshot_bytes::{reseal, restore_from_bytes};

/// One `Stage` (`n = 2`, `holdDuration = 1 s`) from `u` to `y`, as CXF JSON-LD.
pub(crate) const DOCUMENT: &str = r#"{
  "@context": {
    "S231": "http://data.ashrae.org/S231#",
    "base": "http://example.org#"
  },
  "@graph": [
    {
      "@id": "http://example.org#stage_settled",
      "@type": "S231:Block",
      "S231:label": "stage_settled",
      "S231:containsBlock": [{"@id": "http://example.org#stage_settled.sta"}],
      "S231:hasInput": [{"@id": "http://example.org#stage_settled.u"}],
      "S231:hasOutput": [{"@id": "http://example.org#stage_settled.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.sta",
      "@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Stage",
      "S231:label": "sta",
      "S231:hasParameter": [
        {"@id": "http://example.org#stage_settled.sta.n"},
        {"@id": "http://example.org#stage_settled.sta.holdDuration"}
      ],
      "S231:hasInput": [{"@id": "http://example.org#stage_settled.sta.u"}],
      "S231:hasOutput": [{"@id": "http://example.org#stage_settled.sta.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.sta.n",
      "S231:value": {"@value": "2", "@type": "http://www.w3.org/2001/XMLSchema#integer"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.holdDuration",
      "S231:value": {"@value": "1.0", "@type": "http://www.w3.org/2001/XMLSchema#double"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.u",
      "@type": "S231:RealInput",
      "S231:isOfDataType": {"@id": "S231:Real"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.y",
      "@type": "S231:IntegerOutput",
      "S231:isOfDataType": {"@id": "S231:Integer"},
      "S231:isConnectedTo": [{"@id": "http://example.org#stage_settled.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.u",
      "@type": "S231:RealInput",
      "S231:isOfDataType": {"@id": "S231:Real"},
      "S231:label": "stage_settled.u",
      "S231:isConnectedTo": [{"@id": "http://example.org#stage_settled.sta.u"}]
    },
    {
      "@id": "http://example.org#stage_settled.y",
      "@type": "S231:IntegerOutput",
      "S231:isOfDataType": {"@id": "S231:Integer"}
    }
  ]
}
"#;

const ROOT: &str = "http://example.org#stage_settled.";

/// One frame a second; `u` moves across the threshold at 0.5 at most frames.
const TRACE: [(f64, f64); 12] = [
    (0.0, 0.0),
    (1.0, 0.3),
    (2.0, 0.8),
    (3.0, 0.3),
    (4.0, 0.8),
    (5.0, 0.3),
    (6.0, 0.2),
    (7.0, 0.8),
    (8.0, 0.8),
    (9.0, 0.0),
    (10.0, 0.6),
    (11.0, 0.1),
];

/// `y` on [`TRACE`]: the settled rule's, which is the literal event iteration's. The engine
/// before issue #874's build gave 0 1 1 1 2 2 2 2 2 2 2 2: its stored condition was the firing
/// frame's, so after an event a one-frame hold behaved like a zero hold.
const SETTLED: [i64; 12] = [0, 1, 2, 1, 2, 1, 1, 2, 2, 1, 2, 1];

/// The block's eight state words after the firing frame at 2 s: `y = 2`, `tNext = 3`, both
/// thresholds at 0.5, both checks true against them, the condition false (`2 < 3`) and the
/// frame time. The engine before issue #874's build stored the firing condition, 1, in word 6.
const AFTER_THE_FIRING_AT_2_S: [u64; 8] = [
    2,
    0x4008_0000_0000_0000,
    0x3fe0_0000_0000_0000,
    0x3fe0_0000_0000_0000,
    1,
    1,
    0,
    0x4000_0000_0000_0000,
];

/// The model, loaded.
pub(crate) fn loaded() -> Engine {
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    engine.load_cxf(DOCUMENT.as_bytes()).expect("loads");
    engine
}

/// One frame at `t` with input `u`: the stage `y`.
pub(crate) fn frame(engine: &mut Engine, t: f64, u: f64) -> i64 {
    let input = format!("{ROOT}u");
    let prepared = engine
        .prepare_frame(t, &[(input.as_str(), Value::Real(u))])
        .expect("prepares");
    let done = engine.execute_frame(prepared).expect("executes");
    match done
        .outputs()
        .iter()
        .find(|(path, _)| *path == format!("{ROOT}y"))
        .map(|(_, value)| value.clone())
    {
        Some(Value::Integer(y)) => y,
        other => panic!("{other:?}"),
    }
}

/// The run of `frames` from load: `y` and the state words after each frame.
fn run(engine: &mut Engine, frames: &[(f64, f64)]) -> Vec<(i64, Vec<u64>)> {
    frames
        .iter()
        .map(|&(t, u)| (frame(engine, t, u), engine.state_words().to_vec()))
        .collect()
}

#[test]
fn a_one_frame_hold_follows_the_input_through_the_facade_and_the_decoded_blob() {
    let mut engine = loaded();
    let blob = engine.compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    assert_eq!(engine.state_words(), executable.state_words(), "at load");
    assert_eq!(executable.inputs().len(), 1);
    let mut ys = Vec::new();
    for (t, u) in TRACE {
        let y = frame(&mut engine, t, u);
        executable
            .execute_frame(t, &[Value::Real(u)], &oce_blocks::NoopDiagnostics)
            .expect("executes");
        let outputs: Vec<Value> = executable.output_values().cloned().collect();
        assert_eq!(outputs.len(), 1);
        assert!(outputs[0].bit_eq(&Value::Integer(y)), "t {t}");
        // The stage is the model's only stateful block: its eight words are the state.
        assert_eq!(engine.state_words(), executable.state_words(), "t {t}");
        assert_eq!(engine.state_words().len(), 8);
        assert_eq!(engine.state_words()[0], y as u64, "word 0 is y, t {t}");
        if t == 2.0 {
            assert_eq!(engine.state_words(), AFTER_THE_FIRING_AT_2_S);
        }
        ys.push(y);
    }
    assert_eq!(ys, SETTLED);
}

#[test]
fn a_run_repeated_is_bit_identical() {
    let (mut first, mut second) = (loaded(), loaded());
    let (a, b) = (run(&mut first, &TRACE), run(&mut second, &TRACE));
    assert_eq!(a, b);
    assert_eq!(
        first.state_snapshot().expect("captures").as_bytes(),
        second.state_snapshot().expect("captures").as_bytes()
    );
}

#[test]
fn a_capture_after_any_frame_restores_and_continues_bit_for_bit() {
    let whole = run(&mut loaded(), &TRACE);
    for capture in 0..TRACE.len() {
        let mut source = loaded();
        run(&mut source, &TRACE[..=capture]);
        let words = source.state_words();
        // Every frame but the one at 6 s starts a hold (the first frame's, then a firing; at
        // 8 s the block fires at the top stage and `y` stays 2), so all but one capture are
        // taken with the hold running: `tNext` past the frame time.
        let hold_running = f64::from_bits(words[1]) > f64::from_bits(words[7]);
        assert_eq!(hold_running, capture != 6, "frame {capture}");
        let bytes = source.state_snapshot().expect("captures").into_bytes();
        let snapshot = EngineStateSnapshot::from_bytes(&bytes).expect("decodes");
        let mut restored = loaded();
        restored.restore_state(&snapshot).expect("restores");
        assert_eq!(restored.state_words(), source.state_words());
        assert_eq!(
            restored.state_snapshot().expect("captures").as_bytes(),
            bytes.as_slice()
        );
        let rest = &TRACE[capture + 1..];
        assert_eq!(
            run(&mut restored, rest),
            whole[capture + 1..],
            "frame {capture}"
        );
        assert_eq!(
            run(&mut source, rest),
            whole[capture + 1..],
            "frame {capture}"
        );
    }
}

#[test]
fn a_snapshot_whose_condition_word_breaks_the_equality_is_refused() {
    let mut source = loaded();
    run(&mut source, &TRACE[..3]);
    assert_eq!(source.state_words(), AFTER_THE_FIRING_AT_2_S);
    let bytes = source.state_snapshot().expect("captures").into_bytes();
    let region: Vec<u8> = AFTER_THE_FIRING_AT_2_S
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    let found: Vec<usize> = (0..=bytes.len() - region.len())
        .filter(|&at| bytes[at..at + region.len()] == region[..])
        .collect();
    assert_eq!(found.len(), 1, "the stage's region is found once");
    let condition = found[0] + 6 * 8;
    let target_at_load = loaded().state_snapshot().unwrap().into_bytes();
    let restore = |word: u64| {
        let mut edited = bytes.clone();
        edited[condition..condition + 8].copy_from_slice(&word.to_le_bytes());
        reseal(&mut edited);
        let mut target = loaded();
        let result = restore_from_bytes(&mut target, &edited);
        if result.is_err() {
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                target_at_load.as_slice(),
                "a refused restore leaves the target at its load state"
            );
        }
        result
    };
    // The captured word restores; 1, the firing frame's condition the engine before issue
    // #874's build stored, is refused with the typed error that names the block and the word.
    restore(0).expect("the captured region restores");
    match restore(1) {
        Err(OcError::State(EngineStateError::InvalidBlockState { block, detail })) => {
            assert!(block.ends_with("stage_settled.sta"), "{block}");
            assert!(detail.contains("when-condition word"), "{detail}");
        }
        other => panic!("expected InvalidBlockState, got {other:?}"),
    }
    // A word outside the Boolean domain is refused by the domain check first.
    assert!(matches!(
        restore(2),
        Err(OcError::State(EngineStateError::InvalidBlockState { .. }))
    ));
}

#[test]
fn a_repeated_timestamp_keeps_the_hold_and_settles_on_its_own_sample() {
    let frames = [
        (0.0, 0.0),
        (1.0, 0.3),
        (2.0, 0.8),
        (2.0, 0.8),
        (2.0, 0.3),
        (2.0, 0.3),
        (3.0, 0.3),
        (3.0, 0.8),
    ];
    let mut engine = loaded();
    let ran = run(&mut engine, &frames);
    let ys: Vec<i64> = ran.iter().map(|(y, _)| *y).collect();
    // The equal timestamps are new transitions inside the hold: nothing fires until 3 s, and the
    // repeat at 3 s is inside the next hold.
    assert_eq!(ys, [0, 1, 2, 2, 2, 2, 1, 1]);
    // The same sample again leaves every word as it was.
    assert_eq!(ran[3].1, ran[2].1);
    assert_eq!(ran[2].1, AFTER_THE_FIRING_AT_2_S);
    // Another sample at the same instant moves only the two checks: below 0.5 - h, both fall.
    let mut moved = AFTER_THE_FIRING_AT_2_S;
    (moved[4], moved[5]) = (0, 0);
    assert_eq!(ran[4].1, moved);
    assert_eq!(ran[5].1, moved);
    // The decoded blob takes the same frames to the same words.
    let blob = loaded().compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    for (k, &(t, u)) in frames.iter().enumerate() {
        executable
            .execute_frame(t, &[Value::Real(u)], &oce_blocks::NoopDiagnostics)
            .expect("executes");
        assert_eq!(executable.state_words(), ran[k].1.as_slice(), "frame {k}");
    }
}

/// Restores, into a freshly loaded engine, `source`'s snapshot with the stage's eight words
/// replaced by `words` and the trailer recomputed. A refused restore must leave the target at its
/// load state; an accepted one holds exactly `words`.
fn restore_with_words(source: &Engine, words: [u64; 8]) -> Result<(), OcError> {
    let bytes = source.state_snapshot().expect("captures").into_bytes();
    let captured: Vec<u8> = source
        .state_words()
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    assert_eq!(captured.len(), 64, "the stage is the only stateful block");
    let found: Vec<usize> = (0..=bytes.len() - captured.len())
        .filter(|&at| bytes[at..at + captured.len()] == captured[..])
        .collect();
    assert_eq!(found.len(), 1, "the stage's region is found once");
    let mut edited = bytes;
    for (index, word) in words.iter().enumerate() {
        let at = found[0] + index * 8;
        edited[at..at + 8].copy_from_slice(&word.to_le_bytes());
    }
    reseal(&mut edited);
    let mut target = loaded();
    let at_load = target.state_snapshot().unwrap().into_bytes();
    let result = restore_from_bytes(&mut target, &edited);
    match &result {
        Err(_) => {
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                at_load.as_slice()
            );
            target
                .restore_state(&source.state_snapshot().unwrap())
                .expect("still fresh");
            assert_eq!(
                target.state_snapshot().unwrap().as_bytes(),
                source.state_snapshot().unwrap().as_bytes()
            );
        }
        Ok(()) => assert_eq!(target.state_words(), words),
    }
    result
}

/// The refusal must be `InvalidBlockState` on the stage, naming `rule`.
fn assert_refused_naming(result: Result<(), OcError>, rule: &str) {
    match result {
        Err(OcError::State(EngineStateError::InvalidBlockState { block, detail })) => {
            assert!(block.ends_with("stage_settled.sta"), "{block}");
            assert!(detail.contains(rule), "{detail}");
        }
        other => panic!("expected InvalidBlockState naming {rule:?}, got {other:?}"),
    }
}

/// The decoded blob, run over `frames`, refuses `words` and keeps its own.
fn assert_blob_refuses(frames: &[(f64, f64)], words: [u64; 8]) {
    let blob = loaded().compile_blob().expect("compiles").bytes;
    let mut executable = Executable::from_blob(&blob).expect("decodes");
    for &(t, u) in frames {
        executable
            .execute_frame(t, &[Value::Real(u)], &oce_blocks::NoopDiagnostics)
            .expect("executes");
    }
    let own = executable.state_words().to_vec();
    assert!(matches!(
        executable.restore_state_words(&words),
        Err(StateWordsRefusal::InvalidRegion { block: 0 })
    ));
    assert_eq!(executable.state_words(), own.as_slice());
}

#[test]
fn a_development_snapshot_left_with_its_condition_true_after_the_hold_is_refused() {
    // A 0.7.0 development build before issue #874's build never saw its condition fall after a
    // firing, so once the hold had run it stored word 6 true with word 7 at `tNext`: here stage 2,
    // both thresholds 0.5, at 5 s. The equality holds; a hold of 1 s moves `tNext`, and this
    // build never stores word 6 true there, so the restore refuses it. Run, it would keep stage 2
    // for good (`integers_stage_state_tests.rs`).
    let mut source = loaded();
    run(&mut source, &TRACE[..=5]);
    let captured: [u64; 8] = source.state_words().try_into().unwrap();
    assert_eq!(f64::from_bits(captured[7]), 5.0);
    restore_with_words(&source, captured).expect("the captured region restores");
    let half = 0.5_f64.to_bits();
    let development = [2, 5.0_f64.to_bits(), half, half, 0, 0, 1, 5.0_f64.to_bits()];
    assert_refused_naming(
        restore_with_words(&source, development),
        "true where the hold moves the next-event time",
    );
    assert_blob_refuses(&TRACE[..=5], development);
}

#[test]
fn a_snapshot_whose_next_event_time_is_past_one_hold_is_refused() {
    // After the firing at 2 s, `tNext = 3 s`: one hold after the snapshot's time. Later is a
    // hold the block never runs, and `+inf` freezes `y`. Earlier is accepted: a run that started
    // earlier writes it (`integers_stage_state_tests.rs`); with the upper check false, so that
    // the condition stays false whatever `tNext` is.
    let mut source = loaded();
    run(&mut source, &TRACE[..3]);
    assert_eq!(source.state_words(), AFTER_THE_FIRING_AT_2_S);
    for t_next in [3.0_f64, 2.5, 2.0, 1.0, -1e300] {
        let mut earlier = AFTER_THE_FIRING_AT_2_S;
        (earlier[1], earlier[4]) = (t_next.to_bits(), 0);
        restore_with_words(&source, earlier).expect("restores");
    }
    for t_next in [3.0_f64.next_up(), 4.0, 1e12, f64::MAX, f64::INFINITY] {
        let mut later = AFTER_THE_FIRING_AT_2_S;
        later[1] = t_next.to_bits();
        assert_refused_naming(
            restore_with_words(&source, later),
            "more than one hold after the previous time",
        );
        assert_blob_refuses(&TRACE[..3], later);
    }
}

#[test]
fn a_snapshot_whose_stage_or_thresholds_the_block_cannot_write_is_refused() {
    // After the firing at 2 s: stage 2 with both thresholds at 0.5. A stage outside `0..=2`
    // (and not `pre_y_start`, 0) is refused, and so are thresholds that are not the ones a
    // firing assigns with the stored stage: far apart they would freeze `y`. Stage 1 with its
    // own thresholds is accepted: without the input, nothing tells it from a run's.
    let mut source = loaded();
    run(&mut source, &TRACE[..3]);
    let with = |y: i64, upper: f64, lower: f64| {
        let mut words = AFTER_THE_FIRING_AT_2_S;
        (words[0], words[2], words[3]) = (y.cast_unsigned(), upper.to_bits(), lower.to_bits());
        words
    };
    for y in [3, -1, -7, i64::MAX] {
        let words = with(y, 0.5, 0.5);
        assert_refused_naming(
            restore_with_words(&source, words),
            "neither pre_y_start nor a stage in 0..=n",
        );
        assert_blob_refuses(&TRACE[..3], words);
    }
    for (y, upper, lower) in [
        (1, 0.5, 0.5),
        (2, 0.5, 0.0),
        (2, 0.5_f64.next_up(), 0.5),
        (2, 1e300, -1e300),
        (0, 0.0, 0.25),
        (0, -0.0, 0.5),
    ] {
        let words = with(y, upper, lower);
        assert_refused_naming(
            restore_with_words(&source, words),
            "thresholds are not the ones the block assigns",
        );
        assert_blob_refuses(&TRACE[..3], words);
    }
    for (y, upper, lower) in [(1, 0.5, 0.0), (0, 0.0, 0.5), (0, 0.0, 0.0)] {
        restore_with_words(&source, with(y, upper, lower)).expect("restores");
    }
}

const LATCH: &str = "positive hold cannot advance the next-event time";

#[test]
fn a_snapshot_latched_behind_a_far_past_next_event_time_is_refused() {
    // The deep review's regions (owner ruling of 2026-12-03 on issue #892): the condition word
    // true with `tNext = -f64::MAX`, which the hold cannot move, at a stored time it moves. Run,
    // `y` stays at 2, or at 0, for good whatever the input. Check 4 refuses both.
    let mut source = loaded();
    run(&mut source, &TRACE[..3]);
    let (far, half, two) = (f64::MIN.to_bits(), 0.5_f64.to_bits(), 2.0_f64.to_bits());
    for words in [
        [2, far, half, half, 1, 1, 1, two],
        [0, far, 0, half, 1, 1, 1, two],
    ] {
        assert_refused_naming(restore_with_words(&source, words), LATCH);
        assert_blob_refuses(&TRACE[..3], words);
    }
    // With the condition word false (upper check false, lower true) the same `tNext` restores:
    // the next frame whose input leaves the band fires.
    restore_with_words(&source, [2, far, half, half, 0, 1, 0, two]).expect("restores");
}

#[test]
fn an_initial_latch_fails_before_and_after_a_clock_jump() {
    let far = -1_152_921_504_606_846_976.0_f64;
    let mut engine = loaded();
    assert_eq!(frame(&mut engine, far, 0.3), 0);
    assert_eq!(
        engine.state_words()[1..],
        [far.to_bits(), 0, 0, 1, 1, 1, far.to_bits()]
    );
    assert_refused_naming(engine.state_snapshot().map(drop), LATCH);
    for (t, u) in [(0.0, 0.3), (1.0, 0.9), (2.0, -0.4), (3.0, 0.5)] {
        assert_eq!(frame(&mut engine, t, u), 0);
        assert_refused_naming(engine.state_snapshot().map(drop), LATCH);
    }
}

#[test]
fn a_latch_at_its_own_clock_cannot_be_captured() {
    // The genuine #904 trace: capture fails at the firing instant, without a jump.
    let far = -1e300_f64;
    let mut source = loaded();
    assert_eq!(frame(&mut source, far, 0.0), 0);
    assert_eq!(frame(&mut source, far, 0.8), 2);
    let half = 0.5_f64.to_bits();
    assert_eq!(
        source.state_words(),
        [2, far.to_bits(), half, half, 1, 1, 1, far.to_bits()]
    );
    assert_refused_naming(source.state_snapshot().map(drop), LATCH);
    for (k, u) in [0.0, -1.0, 0.3, 0.49, 0.51, 2.0, -0.5, 0.0]
        .into_iter()
        .enumerate()
    {
        assert_eq!(frame(&mut source, 1000.0 + k as f64, u), 2, "{u}");
        assert_eq!(source.state_words()[6], 1);
        assert_refused_naming(source.state_snapshot().map(drop), LATCH);
    }
}

#[test]
fn a_resealed_latch_fails_even_at_its_own_clock_on_either_sign() {
    for t in [
        -1e300_f64,
        1e300,
        9_007_199_254_740_992.0,
        -9_007_199_254_740_996.0,
    ] {
        let mut source = loaded();
        frame(&mut source, t, 0.0);
        let half = 0.5_f64.to_bits();
        let latch = [2, t.to_bits(), half, half, 1, 1, 1, t.to_bits()];
        assert_refused_naming(restore_with_words(&source, latch), LATCH);
        let mut multiple = latch;
        multiple[0] = 42;
        assert_refused_naming(restore_with_words(&source, multiple), LATCH);
        assert_eq!(frame(&mut source, t, 0.8), 2);
        assert_eq!(source.state_words(), latch);
        assert_refused_naming(source.checkpoint().map(drop), LATCH);
        assert_refused_naming(source.state_snapshot().map(drop), LATCH);
        assert_eq!(source.state_words(), latch);
    }
}

#[test]
fn four_weeks_offline_preserve_stage_edges_across_named_slot_and_blob_paths() {
    let start = 1_700_000_000.0;
    let end = start + 28.0 * 86_400.0;
    let mut live = loaded();
    let bytes = live.compile_blob().unwrap().bytes;
    let mut blob = Executable::from_blob(&bytes).unwrap();
    let mut checked = oce_graph::blob::CheckedExecutable::from_blob(&bytes).unwrap();
    for (t, u) in [(start, 0.0), (start + 1.0, 0.8)] {
        frame(&mut live, t, u);
        blob.execute_frame(t, &[Value::Real(0.0)], &oce_blocks::NoopDiagnostics)
            .unwrap();
        checked
            .execute_frame(t, &[Value::Real(0.0)], &oce_blocks::NoopDiagnostics)
            .unwrap();
    }
    assert_ne!(blob.state_words(), live.state_words());
    blob.restore_state_words(live.state_words()).unwrap();
    checked.restore_state_words(live.state_words()).unwrap();
    let snapshot = live.state_snapshot().unwrap();
    let mut named = loaded();
    named.restore_state(&snapshot).unwrap();
    let mut slotted = Engine::with_execution_mode(oce_api::ExecutionMode::Checked);
    slotted.load_cxf(DOCUMENT.as_bytes()).unwrap();
    slotted.restore_state(&snapshot).unwrap();
    let slots = slotted.frame_slots().unwrap();
    // The gap expires the old hold. No second firing until a full second
    // after resumption, even with a repeated time and a new threshold crossing.
    for (t, u, expected) in [
        (end + 1.0, 0.2, 1),
        (end + 1.0, 0.8, 1),
        (end + 1.5, 0.8, 1),
        (end + 2.0, 0.8, 2),
    ] {
        assert_eq!(frame(&mut live, t, u), expected);
        assert_eq!(frame(&mut named, t, u), expected);
        let values = [Value::Real(u)];
        let receipt = slotted.execute_slots(&slots, t, &values).unwrap();
        blob.execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
            .unwrap();
        checked
            .execute_frame(t, &values, &oce_blocks::NoopDiagnostics)
            .unwrap();
        for y in [receipt.output(0), blob.output(0), checked.output(0)] {
            assert!(y.unwrap().bit_eq(&Value::Integer(expected)));
        }
        for words in [
            named.state_words(),
            slotted.state_words(),
            blob.state_words(),
            checked.state_words(),
        ] {
            assert_eq!(words, live.state_words());
        }
        let bytes = live.state_snapshot().unwrap();
        for engine in [&named, &slotted] {
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                bytes.as_bytes()
            );
        }
    }
}

#[test]
fn infinite_deadline_is_not_a_latch_and_checked_restore_still_refuses_it() {
    let doc = DOCUMENT.replace("\"1.0\"", "\"1.7976931348623157e308\"");
    let mut source = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    source.load_cxf(doc.as_bytes()).unwrap();
    frame(&mut source, 4e307, 0.8);
    assert_eq!(source.state_words()[1], f64::INFINITY.to_bits());
    assert_eq!(source.state_words()[6], 0);
    let snapshot = source.state_snapshot().unwrap();
    let mut target = Engine::with_execution_mode(oce_api::ExecutionMode::Checked);
    target.load_cxf(doc.as_bytes()).unwrap();
    let before = target.state_snapshot().unwrap();
    assert!(
        matches!(target.restore_state(&snapshot), Err(OcError::State(
        EngineStateError::Numeric { fault, .. }
    )) if fault.kind == oce_api::NumericKind::PositiveInfinity)
    );
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
    let slots = target.frame_slots().unwrap();
    assert!(matches!(
        target.execute_slots(&slots, 4e307, &[Value::Real(0.8)]),
        Err(OcError::Numeric { .. })
    ));
    assert_eq!(
        target.state_snapshot().unwrap().as_bytes(),
        before.as_bytes()
    );
    assert_eq!(frame(&mut target, 0.0, 0.8), 0);
}

#[test]
fn a_middle_latch_can_recover_and_be_captured_again() {
    let t = 1_152_921_504_606_846_976.0;
    let mut engine = Engine::new();
    engine
        .load_cxf(DOCUMENT.replace("\"2\"", "\"3\"").as_bytes())
        .unwrap();
    assert_eq!(frame(&mut engine, t, 0.0), 0);
    assert_eq!(frame(&mut engine, t, 0.33), 1);
    assert_refused_naming(engine.checkpoint().map(drop), LATCH);
    assert_refused_naming(engine.state_snapshot().map(drop), LATCH);
    assert_eq!(frame(&mut engine, t, 0.1), 1);
    assert_eq!(&engine.state_words()[4..7], &[0, 1, 0]);
    engine.state_snapshot().unwrap();
    let good = engine.checkpoint().unwrap();
    assert_eq!(frame(&mut engine, t, 2.0), 3);
    engine.restore_checkpoint(&good).unwrap();
    assert_eq!(frame(&mut engine, t, 2.0), 3);
}
