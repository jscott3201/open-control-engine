//! `CDL.Integers.Stage`'s state validator over its whole domain for the check and condition
//! words: the equality `word 6 == (word 7 >= word 1 and (word 4 or not word 5))` that the
//! settled-state rule makes hold after every update (`docs/design/stage-settled-state.md`,
//! section 5), what it refuses, and what it cannot see.

use super::{Block, IntegerStage};
use crate::integers_stage_tests::{init_region, tick};

/// A one-frame-hold `Stage` after a firing frame at 1 s: `y = 2`, `tNext = 2 s`, both
/// thresholds 0.5, checks `true`, `true`, condition `false`.
fn after_a_firing() -> (IntegerStage, Vec<u64>) {
    let stage = IntegerStage {
        n: 2,
        hold_duration: 1.0,
        h: 0.01,
        pre_y_start: 0,
    };
    let mut region = init_region(&stage);
    tick(&stage, &mut region, 0.0, 0.0);
    tick(&stage, &mut region, 1.0, 0.6);
    let half = 0.5_f64.to_bits();
    assert_eq!(
        region,
        [2, 2.0_f64.to_bits(), half, half, 1, 1, 0, 1.0_f64.to_bits()]
    );
    (stage, region)
}

#[test]
fn the_condition_word_is_accepted_exactly_when_it_equals_the_condition_of_the_other_words() {
    let (stage, base) = after_a_firing();
    let t = 1.0_f64;
    let words = [0, 1, 2, u64::MAX];
    let next_event_times = [
        f64::NEG_INFINITY,
        -1.0,
        0.0,
        t.next_down(),
        t,
        t.next_up(),
        2.0,
        f64::MAX,
        f64::INFINITY,
        f64::NAN,
    ];
    let mut accepted = 0;
    for t_next in next_event_times {
        for check_upper in words {
            for check_lower in words {
                for condition in words {
                    let mut region = base.clone();
                    region[1] = t_next.to_bits();
                    region[4] = check_upper;
                    region[5] = check_lower;
                    region[6] = condition;
                    let canonical = [check_upper, check_lower, condition]
                        .iter()
                        .all(|word| *word <= 1);
                    let time_word = !t_next.is_nan() && t_next != f64::NEG_INFINITY;
                    let settled = t >= t_next && (check_upper == 1 || check_lower == 0);
                    let expected = canonical && time_word && (condition == 1) == settled;
                    let verdict = stage.validate_state(&region, t, t);
                    assert_eq!(
                        verdict.is_ok(),
                        expected,
                        "tNext {t_next:e} words {check_upper} {check_lower} {condition}: {verdict:?}"
                    );
                    if let Err(error) = verdict {
                        assert!(!error.is_empty());
                    }
                    accepted += usize::from(expected);
                }
            }
        }
    }
    // Eight finite or `+inf` times, four Boolean pairs each, one condition word per pair.
    assert_eq!(accepted, 8 * 4);
}

#[test]
fn the_condition_word_of_the_meaning_before_the_settled_rule_is_refused_after_a_firing() {
    // The single evaluation stored the condition it fired on, true, while `tNext` was already
    // the next hold's end: word 6 true with word 7 before word 1. Only that meaning writes it.
    let (stage, mut region) = after_a_firing();
    region[6] = 1;
    let error = stage.validate_state(&region, 1.0, 1.0).unwrap_err();
    assert!(error.contains("when-condition word"), "{error}");
}

#[test]
fn the_validator_cannot_see_a_stage_a_threshold_or_an_upper_check_under_a_false_lower_check() {
    // The equality reads words 1, 4, 5 and 7 only. A region edited in the other words, or in
    // word 4 while word 5 is false (the condition is then `t >= tNext` whatever word 4 holds),
    // is accepted: those edits cannot be told from a state the block writes without the input.
    let (stage, base) = after_a_firing();
    let mut edits: Vec<Vec<u64>> = Vec::new();
    for (word, value) in [
        (0, 1),
        (0, (-7_i64).cast_unsigned()),
        (2, 0.75_f64.to_bits()),
        (3, 0.0_f64.to_bits()),
    ] {
        let mut region = base.clone();
        region[word] = value;
        edits.push(region);
    }
    for check_upper in [0, 1] {
        let mut region = base.clone();
        region[4] = check_upper;
        region[5] = 0;
        edits.push(region);
    }
    for region in edits {
        stage
            .validate_state(&region, 1.0, 1.0)
            .unwrap_or_else(|error| panic!("{region:?}: {error}"));
    }
}

#[test]
fn every_state_written_across_firing_and_quiet_frames_is_accepted() {
    // Holds at, under and over the frame period, a zero hold, and the latches: the equality
    // holds after every update (the seeded sweep in `integers_stage_settled_tests.rs` checks it
    // at every frame of every trace as well).
    let inputs = [0.0, 0.6, 0.2, 0.6, -0.1, 0.8, 0.8, 0.3, 1.0, 0.0];
    for hold_duration in [0.0, 0.3, 1.0, 1.5, 2.0] {
        for pre_y_start in [0, 1, 2] {
            let stage = IntegerStage {
                n: 2,
                hold_duration,
                h: 0.01,
                pre_y_start,
            };
            let mut region = init_region(&stage);
            for (frame, u) in inputs.iter().enumerate() {
                let t = frame as f64;
                tick(&stage, &mut region, t, *u);
                stage.validate_state(&region, t, t).unwrap_or_else(|error| {
                    panic!("hold {hold_duration} start {pre_y_start} frame {frame}: {error}")
                });
            }
        }
    }
}
