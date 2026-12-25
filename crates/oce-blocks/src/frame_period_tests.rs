//! Tests for the declared frame period: the values it refuses, and what building a block with it
//! may change in each registered class.

use oce_model::{ParamTable, Value};

use super::{FramePeriod, FramePeriodError};
use crate::{Block, class_signature_hash, lookup, registry};

const WINDOW: &str = "CDL.Reals.MovingAverage";

#[test]
fn zero_negative_nan_and_infinite_periods_are_refused_with_their_reason() {
    use FramePeriodError::{NotFinite, NotPositive};
    let payload_nan = f64::from_bits(0xfff8_0000_dead_beef);
    for (seconds, reason) in [
        (0.0, NotPositive),
        (-0.0, NotPositive),
        (-f64::from_bits(1), NotPositive),
        (-60.0, NotPositive),
        (f64::MIN, NotPositive),
        (f64::NAN, NotFinite),
        (payload_nan, NotFinite),
        (f64::INFINITY, NotFinite),
        (f64::NEG_INFINITY, NotFinite),
    ] {
        assert_eq!(FramePeriod::from_seconds(seconds), Err(reason), "{seconds}");
    }
    // The reason reads as a sentence, through the standard error trait.
    let text = |error: FramePeriodError| {
        let error: &dyn core::error::Error = &error;
        error.to_string()
    };
    assert_eq!(
        text(NotFinite),
        "the frame period must be a finite number of seconds"
    );
    assert_eq!(
        text(NotPositive),
        "the frame period must be greater than zero seconds"
    );
}

#[test]
fn every_other_period_is_kept_bit_for_bit() {
    for seconds in [f64::from_bits(1), 1e-9, 0.2, 1.0, 60.0, 1e12, f64::MAX] {
        let period = FramePeriod::from_seconds(seconds).unwrap();
        assert_eq!(period.seconds().to_bits(), seconds.to_bits());
        assert_eq!(period, period);
    }
    let sixty = FramePeriod::from_seconds(60.0).unwrap();
    assert_ne!(
        sixty,
        FramePeriod::from_seconds(60.0f64.next_up()).unwrap(),
        "one unit in the last place apart is another period"
    );
}

/// A content id does not cover the period, so a host that caches compiled programs adds the
/// declared period, or that there is none, to its key.
#[test]
fn a_declared_period_is_part_of_a_cache_key() {
    let period = |seconds| Some(FramePeriod::from_seconds(seconds).unwrap());
    let mut programs = std::collections::HashMap::new();
    for (program, declared) in [None, period(10.0), period(60.0)].into_iter().enumerate() {
        assert_eq!(programs.insert(("content id", declared), program), None);
    }
    assert_eq!(programs[&("content id", None)], 0);
    assert_eq!(programs[&("content id", period(10.0))], 1);
    assert_eq!(programs[&("content id", period(60.0))], 2);
    assert!(!programs.contains_key(&("content id", period(60.0f64.next_up()))));
}

/// Everything a loader reads from an instance, but the state.
fn description(block: &dyn Block) -> String {
    let signature = block.resolved_signature();
    let feedthrough: Vec<bool> = (0..signature.outputs.len())
        .flat_map(|output| (0..signature.inputs.len()).map(move |input| (input, output)))
        .map(|(input, output)| block.feeds_through(input, output))
        .collect();
    format!(
        "{signature:?} {:?} {feedthrough:?} {} {}",
        block.kind(),
        block.constructed_words(),
        block.state_contract_revision()
    )
}

fn seeded_state(block: &dyn Block, params: &ParamTable) -> Vec<u64> {
    let mut words = vec![0xdead; block.state_len()];
    block.init_state(&mut words, params);
    words
}

/// Over the whole registry: a declared period leaves the ports, kind, feedthrough, constructed
/// words, state contract revision and initial state of every class alone, but for the length of
/// the window's region.
///
/// It holds [`Block::declare_frame_period`]'s rule only in part. It runs no frame, so it does not
/// see outputs, coefficients or warnings that depend on the period, and it builds each class from
/// its default parameters, for four periods. A class that starts to use the period needs a test of
/// its own that two periods of one state length give the same block.
#[test]
fn a_declared_period_changes_only_the_state_length_of_the_window_class() {
    let params = ParamTable::default();
    let mut classes = 0;
    for entry in registry::all_entries() {
        let class = entry.class_path;
        let made = (entry.make)(&params);
        let state = seeded_state(made.as_ref(), &params);
        let undeclared = entry.build(&params, None);
        assert_eq!(
            description(undeclared.as_ref()),
            description(made.as_ref()),
            "{class}"
        );
        assert_eq!(seeded_state(undeclared.as_ref(), &params), state, "{class}");
        for seconds in [f64::from_bits(1), 1.0, 60.0, f64::MAX] {
            let period = FramePeriod::from_seconds(seconds).unwrap();
            let declared = entry.build(&params, Some(period));
            assert_eq!(
                description(declared.as_ref()),
                description(made.as_ref()),
                "{class}, {seconds} s"
            );
            let declared_state = seeded_state(declared.as_ref(), &params);
            if class == WINDOW && seconds >= 1.0 {
                // The constructor's 1 s window: the floor of 8 slots and 4 spare ones.
                assert_eq!(declared_state, [0; 6 + 2 * 12], "{seconds} s");
            } else {
                assert_eq!(declared_state, state, "{class}, {seconds} s");
            }
        }
        classes += 1;
    }
    assert!(classes > 100, "the whole registry, not {classes} classes");
}

#[test]
fn a_built_window_takes_its_length_from_its_parameter_and_its_period() {
    let params = ParamTable {
        values: vec![("delta".into(), Value::Real(1800.0))],
    };
    let entry = lookup(WINDOW).unwrap();
    let period = FramePeriod::from_seconds(60.0).unwrap();
    assert_eq!(entry.build(&params, None).state_len(), 6 + 2 * 3604);
    assert_eq!(entry.build(&params, Some(period)).state_len(), 6 + 2 * 65);
}

#[test]
fn the_window_class_keeps_the_signature_hash_that_stored_blobs_carry() {
    let pinned = include_str!("../../oce-api/tests/fixtures/blob/class_signatures.tsv")
        .lines()
        .find_map(|line| line.strip_suffix(&format!("\t{WINDOW}")))
        .expect("the fixture pins the window class");
    let hash = class_signature_hash(WINDOW).unwrap();
    assert_eq!(format!("{hash:016x}"), pinned);
}
