//! Independent resolved-word expectations, including stateful classes with no numeric history.

use super::*;
use crate::numeric::{Fault, NonFinite};
use core::cell::Cell;
use oce_model::{EnumClassId, Value};

fn observation(class: &str, params: &ParamTable, words: &[u64]) -> Option<Fault> {
    let cell = Cell::new(None);
    observe_live_state(class, params, words, Probe::recording(&cell));
    cell.get()
}

fn assert_fields(class: &str, params: &ParamTable, words: &[u64], offsets: &[usize]) {
    assert_eq!(observation(class, params, words), None, "{class}");
    let mut changed = words.to_vec();
    for &i in offsets {
        changed[i] = f64::NEG_INFINITY.to_bits();
        assert_eq!(
            observation(class, params, &changed),
            Some(Fault {
                site: Site::State(i),
                kind: NonFinite::NegativeInfinity
            }),
            "{class} word {i}"
        );
        changed[i] = words[i];
    }
    let block = (crate::lookup(class).unwrap().make)(params);
    for i in (0..words.len()).filter(|i| !offsets.contains(i)) {
        // Try actual NaN and signed -1 bits wherever the proposed image remains
        // structurally admissible. Invalid ring counts cannot be passed to the scan.
        for bits in [f64::NAN.to_bits(), u64::MAX] {
            changed[i] = bits;
            if block.validate_state(&changed, 0.0, 0.0).is_ok() {
                assert_eq!(
                    observation(class, params, &changed),
                    None,
                    "{class} word {i}"
                );
            }
        }
        changed[i] = words[i];
        // Also cover the complement in the original layout, including protected
        // tags, sentinel clocks and both ring indices, without altering its geometry.
        let cell = Cell::new(None);
        observe_live_state(
            class,
            params,
            words,
            Probe::recording(&cell).with_nan_at_site(Site::State(i)),
        );
        assert_eq!(cell.get(), None, "{class} non-live word {i}");
    }
}

#[test]
fn every_registry_class_accounts_for_its_resolved_numeric_fields() {
    let mut entries = 0;
    let mut stateful = 0;
    for entry in crate::registry::all_entries() {
        entries += 1;
        let params = ParamTable::default();
        let block = (entry.make)(&params);
        let class = entry.class_path;
        let declared = super::validator(class).is_some();
        assert_eq!(declared, block.signature().stateful, "{class}");
        if !declared {
            continue;
        }
        stateful += 1;
        let mut words = vec![0; block.state_len()];
        block.init_state(&mut words, &params);
        assert_eq!(observation(class, &params, &words), None, "{class} seed");
        // Enable each occupied Real field in a small continuation. Boolean/integer tags
        // aren't mutated into invalid indices. Signed -1 is a legitimate integer value.
        let live: &[usize] = match class {
            "CDL.Discrete.FirstOrderHold" => {
                assert_fields(class, &params, &words, &[]);
                words[0] = 1;
                &[1, 3, 4, 5, 6]
            }
            "CDL.Discrete.Sampler" | "CDL.Discrete.ZeroOrderHold" => {
                words[3] = 1;
                &[0, 1]
            }
            "CDL.Discrete.UnitDelay" => {
                assert_fields(class, &params, &words, &[0, 1]);
                words[4] = 1;
                &[0, 1, 2]
            }
            "CDL.Discrete.TriggeredMax" => {
                words[2] = 1;
                &[0]
            }
            "CDL.Discrete.TriggeredSampler" => &[0],
            "CDL.Discrete.TriggeredMovingMean" => {
                words[2] = 1;
                &[0, 4]
            }
            "CDL.Integers.Change" | "CDL.Integers.OnCounter" => {
                words[0] = (-1i64).cast_unsigned();
                &[]
            }
            "CDL.Integers.Stage" => {
                words[7] = 0;
                &[1, 2, 3, 7]
            }
            "CDL.Logical.Proof" => {
                words.fill(0);
                for base in [0, 4, 8, 12] {
                    words[base + 2] = 1;
                }
                words[18] = 1;
                &[0, 1, 4, 5, 8, 9, 12, 13, 16, 17]
            }
            "CDL.Logical.Timer" => {
                words[2] = 1;
                words[1] = 0;
                &[0, 1]
            }
            "CDL.Logical.TrueDelay" => {
                words[1] = 0;
                words[2] = 1;
                &[0, 1]
            }
            "CDL.Logical.TimerAccumulating"
            | "CDL.Reals.IntegratorWithReset"
            | "CDL.Reals.Derivative"
            | "CDL.Reals.LimitSlewRate"
            | "CDL.Reals.PID"
            | "CDL.Reals.PIDWithReset" => {
                words[1] = 0;
                &[0, 1]
            }
            "CDL.Logical.TrueFalseHold" | "CDL.Logical.TrueHoldWithReset" => {
                words[0] = 1;
                words[2] = 0;
                &[1, 2]
            }
            "CDL.Logical.VariablePulse" => {
                words[4] = 0;
                &[0, 1, 3, 4]
            }
            "CDL.Reals.MovingAverage" => {
                words[2] = 0;
                &[0, 1, 2]
            }
            "CDL.Reals.Ramp" => {
                words[1] = 1;
                words[2] = 0;
                &[0, 2]
            }
            "CDL.Utilities.SunRiseSet" => {
                words.fill(0);
                words[3] = 1;
                &[0, 1, 2]
            }
            "CDL.Logical.Change"
            | "CDL.Logical.Edge"
            | "CDL.Logical.FallingEdge"
            | "CDL.Logical.Latch"
            | "CDL.Logical.Pre"
            | "CDL.Logical.Sources.SampleTrigger"
            | "CDL.Logical.Toggle"
            | "CDL.Reals.Greater"
            | "CDL.Reals.GreaterThreshold"
            | "CDL.Reals.Hysteresis"
            | "CDL.Reals.Less"
            | "CDL.Reals.LessThreshold" => &[],
            _ => panic!("unaccounted stateful class: {class}"),
        };
        assert_fields(class, &params, &words, live);
    }
    assert_eq!((entries, stateful), (136, 37));
}

#[test]
fn dormant_delay_and_slew_words_can_be_overwritten_without_becoming_live() {
    let params = ParamTable::default();
    let nan = f64::NAN.to_bits();
    for words in [[nan, 0, 0, 0], [nan, 0, 1, 1]] {
        assert_fields("CDL.Logical.TrueDelay", &params, &words, &[1]);
    }
    let mut proof = [0; 24];
    for base in [0, 4, 8, 12] {
        proof[base] = nan;
    }
    assert_fields("CDL.Logical.Proof", &params, &proof, &[1, 5, 9, 13, 17]);
    assert_fields("CDL.Logical.TrueHoldWithReset", &params, &[0, nan, 0], &[2]);
    let disabled = ParamTable {
        values: vec![("enable".into(), Value::Boolean(false))],
    };
    assert_fields("CDL.Reals.LimitSlewRate", &disabled, &[nan, 0], &[1]);
}

#[test]
fn only_occupied_cells_of_partial_wrapped_and_full_histories_are_live() {
    let params = ParamTable::default();
    let nan = f64::NAN.to_bits();
    let mean = "CDL.Discrete.TriggeredMovingMean";
    assert_fields(mean, &params, &[0, 0, 2, 2, 0, 0, nan], &[0, 4, 5]);
    assert_fields(mean, &params, &[0, 0, 3, 1, 0, 0, 0], &[0, 4, 5, 6]);
    let average = "CDL.Reals.MovingAverage";
    // Four physical slots. With head=3 and len=2, slots 3 and 0 are occupied.
    let words = [0, 0, 0, 3, 2, 0, 0, nan, nan, 0, 0, nan, nan, 0];
    assert_fields(average, &params, &words, &[0, 1, 2, 9, 13, 6, 10]);
}

#[test]
fn controller_mode_resolves_equal_width_layouts_and_dormant_derivatives() {
    for class in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        for (ordinal, clock, active) in [
            (1, None, &[][..]),
            (2, Some(1), &[0, 1]),
            (3, Some(0), &[0, 1]),
            (4, Some(1), &[0, 1, 2]),
        ] {
            let params = ParamTable {
                values: vec![(
                    "controllerType".into(),
                    Value::Enum {
                        class: EnumClassId::SIMPLE_CONTROLLER,
                        ordinal,
                    },
                )],
            };
            let block = (crate::lookup(class).unwrap().make)(&params);
            let mut words = vec![0; block.state_len()];
            block.init_state(&mut words, &params);
            if let Some(c) = clock {
                assert_eq!(words[c], crate::dynamics::PREV_T_UNSET);
                if ordinal >= 3 {
                    words[c + 1] = f64::NAN.to_bits();
                }
                assert_fields(
                    class,
                    &params,
                    &words,
                    if ordinal == 2 || ordinal == 4 {
                        &[0]
                    } else {
                        &[]
                    },
                );
                words.fill(0);
            }
            assert_fields(class, &params, &words, active);
        }
    }
}
