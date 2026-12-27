//! How long a state snapshot is, as a host sees it: one number for a loaded program, known before
//! any capture, and what [`EngineCheckpoint::write_snapshot`] does with a buffer of any length
//! (issue #1261).

use oce_api::{Engine, EngineCheckpoint, EngineStateError, EngineStateSnapshot, Value};

use crate::content_id_corpus::{corpus, fixture_bytes, load};

const WINDOW: &[u8] = include_bytes!("fixtures/moving_window_count.jsonld");
const DELTA: &str = "urn:engine-test:moving_window.rate.delta";

/// One frame at `time` with every input at its lower bound, or at zero without one.
fn frame(engine: &mut Engine, time: f64) {
    let inputs: Vec<(String, Value)> = engine
        .input_definitions()
        .unwrap()
        .into_iter()
        .map(|input| {
            let value = input.min.unwrap_or_else(|| input.value_type.zero_value());
            (input.path, value)
        })
        .collect();
    let pairs: Vec<_> = inputs
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect();
    let prepared = engine.prepare_frame(time, &pairs).unwrap();
    engine.execute_frame(prepared).unwrap();
}

/// The length of a snapshot of `engine` now, which every call that names it agrees on.
fn length(engine: &Engine, context: &str) -> usize {
    let promised = engine.state_snapshot_len().unwrap();
    let checkpoint = engine.checkpoint().unwrap();
    assert_eq!(checkpoint.snapshot_len(), promised, "{context}");
    let snapshot = engine.state_snapshot().unwrap();
    assert_eq!(snapshot.as_bytes().len(), promised, "{context}");
    let mut buffer = vec![0; promised];
    assert_eq!(checkpoint.write_snapshot(&mut buffer).unwrap(), promised);
    assert_eq!(buffer, snapshot.as_bytes(), "{context}");
    promised
}

#[test]
fn the_length_is_one_number_for_a_loaded_program() {
    for name in corpus() {
        let mut engine = load(&fixture_bytes(&name));
        let loaded = length(&engine, &name);
        for count in [1, 2, 25] {
            for time in 0..count {
                frame(&mut engine, engine_time(count, time));
            }
            assert_eq!(
                length(&engine, &name),
                loaded,
                "{name}: {count} more frames"
            );
        }
        // Neither a pause nor a continuation of the state moves it.
        let snapshot = engine.state_snapshot().unwrap();
        engine.halt().unwrap();
        assert_eq!(engine.state_snapshot_len().unwrap(), loaded, "{name}");
        let _ = engine.resume().unwrap();
        let mut target = load(&fixture_bytes(&name));
        target.restore_state(&snapshot).unwrap();
        assert_eq!(length(&target, &name), loaded, "{name}: restored");
    }
}

/// Times that go on from one run of [`frame`]s to the next: 0, then 10 and 11, then 200 to 224.
fn engine_time(count: u32, time: u32) -> f64 {
    let start = match count {
        1 => 0,
        2 => 10,
        _ => 200,
    };
    f64::from(start + time)
}

#[test]
fn a_parameter_that_sizes_a_block_moves_the_length_at_the_resume() {
    let mut engine = load(WINDOW);
    let hour = length(&engine, "one hour");
    engine.halt().unwrap();
    engine.set_param(DELTA, Value::Real(900.0)).unwrap();
    assert!(
        matches!(
            engine.state_snapshot_len(),
            Err(oce_api::OcError::State {
                source: EngineStateError::PendingParameterEdits,
                ..
            })
        ),
        "the staged edit is of a program that is not there yet"
    );
    let _ = engine.resume().unwrap();
    // The window's ring takes four words for each second, and never less than 4,096.
    assert_eq!(length(&engine, "900 s"), hour - (4 * 3_600 - 4_096) * 8);
    frame(&mut engine, 0.0);
    let short = length(&engine, "900 s, one frame");
    engine.halt().unwrap();
    engine.set_param(DELTA, Value::Real(899.0)).unwrap();
    let _ = engine.resume().unwrap();
    assert_eq!(length(&engine, "899 s"), short, "the ring stays");
}

#[test]
fn a_length_needs_a_loaded_program() {
    assert!(matches!(
        Engine::new().state_snapshot_len(),
        Err(oce_api::OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
}

/// Write `checkpoint` into the first `given` bytes of `buffer`.
fn write(checkpoint: &EngineCheckpoint, buffer: &mut [u8], given: usize) -> Option<usize> {
    match checkpoint.write_snapshot(&mut buffer[..given]) {
        Ok(written) => Some(written),
        Err(EngineStateError::BufferTooSmall {
            needed,
            given: found,
            ..
        }) => {
            assert_eq!((needed, found), (checkpoint.snapshot_len(), given));
            None
        }
        Err(other) => panic!("{given} bytes: {other:?}"),
    }
}

#[test]
fn a_short_buffer_stays_as_it_was_and_a_longer_one_is_written_only_in_front() {
    let mut engine = load(&fixture_bytes("vav_single_zone"));
    for run in 0..2 {
        if run == 1 {
            frame(&mut engine, 0.0);
        }
        let checkpoint = engine.checkpoint().unwrap();
        let expected = engine.state_snapshot().unwrap().into_bytes();
        let needed = expected.len();
        for short in (0..needed).rev().step_by(97).chain([0, 1, needed - 1]) {
            let mut buffer = vec![0xa5; needed + 64];
            assert_eq!(write(&checkpoint, &mut buffer, short), None);
            assert!(buffer.iter().all(|byte| *byte == 0xa5), "{short} bytes");
        }
        for long in [0, 1, 63] {
            let mut buffer = vec![0xa5; needed + 64];
            assert_eq!(
                write(&checkpoint, &mut buffer, needed + long),
                Some(needed),
                "{long} bytes more"
            );
            assert_eq!(buffer[..needed], expected);
            assert!(buffer[needed..].iter().all(|byte| *byte == 0xa5));
            EngineStateSnapshot::from_bytes(&buffer[..needed]).unwrap();
        }
    }
}

#[test]
fn one_buffer_serves_programs_of_every_length() {
    let engines: Vec<Engine> = ["cooling_only_controller", "vav_single_zone"]
        .iter()
        .map(|name| load(&fixture_bytes(name)))
        .chain([load(WINDOW)])
        .collect();
    let longest = engines
        .iter()
        .map(|engine| engine.state_snapshot_len().unwrap())
        .max()
        .unwrap();
    let mut buffer = vec![0; longest];
    let mut kept = engines[0].checkpoint().unwrap();
    for engine in engines.iter().chain(engines.iter().rev()) {
        engine.checkpoint_into(&mut kept).unwrap();
        let written = kept.write_snapshot(&mut buffer).unwrap();
        assert_eq!(
            buffer[..written],
            *engine.state_snapshot().unwrap().as_bytes()
        );
    }
}
