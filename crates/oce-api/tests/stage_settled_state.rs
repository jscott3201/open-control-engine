//! `CDL.Integers.Stage` stores its settled state (issue #874,
//! `docs/design/stage-settled-state.md`), at the facade: the facade beside the decoded blob, a
//! run repeated, capture and restore with a hold running, a snapshot whose condition word breaks
//! the state contract's equality, and a repeated timestamp.
//!
//! The model is [`DOCUMENT`]: one `Stage` with `n = 2`, `holdDuration = 1 s` and the default
//! `h = 0.01`, from the boundary input `u` to the boundary output `y`, run here one frame a
//! second, so the hold is one frame. The block's rule, its literal event-iteration reference and
//! its state contract are pinned in `oce-blocks` (`integers_stage_settled_tests.rs`,
//! `integers_stage_state_tests.rs`); `engine_0_6_0_artefacts.rs` holds the snapshot release 0.6.0
//! wrote of this model.

use oce_api::{Engine, EngineStateError, EngineStateSnapshot, OcError, Value};
use oce_graph::blob::Executable;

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
    let mut engine = Engine::new();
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
