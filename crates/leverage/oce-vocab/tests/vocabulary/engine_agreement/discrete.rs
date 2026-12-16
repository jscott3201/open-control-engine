//! Hand-derived traces for the Discrete notes. A boundary Boolean is a level, not an
//! upstream event pulse. All inputs are supplied even on frames expected to hold.

use super::{NoteKind, Value, assert_real, boolean, class_vocab, frame, loaded, real};

/// Tie each trace to the distinguishing claim served to authors, not just a note count.
fn pitfall(path: &str, claim: &str) {
    let class = class_vocab(path).expect("a Discrete class");
    let note = class
        .notes
        .iter()
        .find(|note| note.kind == NoteKind::Pitfall)
        .expect("the Discrete pitfall");
    assert!(note.text.contains(claim), "{path}: {}", note.text);
}

#[test]
fn the_two_holds_emit_the_old_sample_at_the_edge_but_diverge_between_edges() {
    pitfall(
        "CDL.Discrete.FirstOrderHold",
        "y is 2 at 1 s and 5 at 1.5 s",
    );
    let period = [("samplePeriod", real(1.0))];
    let mut first = loaded("CDL.Discrete.FirstOrderHold", &period);
    let mut zero = loaded("CDL.Discrete.ZeroOrderHold", &period);
    // The first slope is +6 per second, the next -4. Off-grid inputs are decoys.
    for (time, u, linear, held) in [
        (0.0, 2.0, 2.0, 2.0),
        (0.5, -40.0, 2.0, 2.0),
        (1.0, 8.0, 2.0, 2.0),
        (1.5, 99.0, 5.0, 8.0),
        (2.0, 4.0, 8.0, 8.0),
        (2.5, -99.0, 6.0, 4.0),
    ] {
        let inputs = [("u", real(u))];
        assert_real(&frame(&mut first, time, &inputs, "y"), linear);
        assert_real(&frame(&mut zero, time, &inputs, "y"), held);
    }
}

#[test]
fn only_a_rise_after_initialization_captures_the_input_or_compares_its_magnitude() {
    pitfall(
        "CDL.Discrete.TriggeredSampler",
        "holds y_start until trigger goes false and then true",
    );
    pitfall("CDL.Discrete.TriggeredMax", "If u is -2 then, y becomes 2");
    for initial in [false, true] {
        let mut sampler = loaded("CDL.Discrete.TriggeredSampler", &[("y_start", real(7.0))]);
        let mut max = loaded("CDL.Discrete.TriggeredMax", &[]);
        // The first rise distinguishes max(-8, abs(-2)) from max(abs(-8), abs(-2)).
        // A smaller magnitude on the second rise must replace the sample but not the max.
        for (t, trigger, u, sample, maximum) in [
            (0.0, initial, -8.0, 7.0, -8.0),
            (1.0, initial, 99.0, 7.0, -8.0),
            (2.0, false, 40.0, 7.0, -8.0),
            (3.0, true, -2.0, -2.0, 2.0),
            (4.0, true, 20.0, -2.0, 2.0),
            (5.0, false, -30.0, -2.0, 2.0),
            (6.0, true, 1.0, 1.0, 2.0),
        ] {
            let inputs = [("u", real(u)), ("trigger", boolean(trigger))];
            assert_real(&frame(&mut sampler, t, &inputs, "y"), sample);
            assert_real(&frame(&mut max, t, &inputs, "y"), maximum);
        }
    }
}

#[test]
fn the_mean_counts_the_initial_sample_once_and_evicts_it_only_when_full() {
    pitfall("CDL.Discrete.TriggeredMovingMean", "gives means 6, 4 and 9");
    for initial in [false, true] {
        for (n, expected) in [
            (1, [6.0, 6.0, 6.0, 2.0, 2.0, 2.0, 16.0]),
            (2, [6.0, 6.0, 6.0, 4.0, 4.0, 4.0, 9.0]),
            // A duplicate initial sample would give (6 + 6 + 2) / 3 instead of 4.
            (3, [6.0, 6.0, 6.0, 4.0, 4.0, 4.0, 8.0]),
        ] {
            let mut mean = loaded(
                "CDL.Discrete.TriggeredMovingMean",
                &[("n", Value::Integer(n))],
            );
            let frames = [
                (initial, 6.0),
                (initial, 80.0),
                (false, -40.0),
                (true, 2.0),
                (true, 99.0),
                (false, 30.0),
                (true, 16.0),
            ];
            for (time, ((trigger, u), want)) in frames.into_iter().zip(expected).enumerate() {
                let inputs = [("u", real(u)), ("trigger", boolean(trigger))];
                assert_real(&frame(&mut mean, time as f64, &inputs, "y"), want);
            }
        }
    }
}
