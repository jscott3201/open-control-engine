//! Cross-path continuation after a real gap, with independent output and state oracles.

use super::{Engine, ParamTable, Value, advance, assert_same_state, inputs, model};
use crate::ExecutionMode;
use oce_blocks::NoopDiagnostics;
use oce_graph::blob::{CheckedExecutable, Executable};
use oce_model::{Attrs, BoundaryOutput};

#[test]
fn four_weeks_offline_count_once_for_timer_and_integral_unless_reset() {
    let start = 1_700_000_000.0_f64;
    let gap = 28.0 * 86_400.0;
    for (class, initial, resumed, emitted, stored) in [
        // Timer stores its entry instant, not the elapsed duration.
        (
            "CDL.Logical.Timer",
            true,
            true,
            [gap, gap + 1.0],
            [start; 2],
        ),
        // Unit slope: the input of the last frame before the gap holds across it, and the first
        // frame after it adds the whole gap once.
        (
            "CDL.Reals.IntegratorWithReset",
            false,
            false,
            [gap, gap + 1.0],
            [gap, gap + 1.0],
        ),
        // A rising trigger replaces the integral with 1 and discards the gap.
        // A held trigger is not another reset: the next second adds one.
        (
            "CDL.Reals.IntegratorWithReset",
            false,
            true,
            [1.0, 2.0],
            [1.0, 2.0],
        ),
    ] {
        let mut graph = model(class, ParamTable::default());
        for (index, &source) in graph.blocks[0].outputs.iter().enumerate() {
            graph.boundary_outputs.push(BoundaryOutput {
                iri: format!("urn:test:offline:out:{index}").into(),
                source,
                attrs: Attrs::default_for(graph.connectors[source.0 as usize].value_type),
            });
        }
        let load = |mode| {
            let mut engine = Engine::with_execution_mode(mode);
            engine
                .build_model_in_memory(graph.clone(), Some("urn:test:offline"))
                .unwrap();
            engine
        };
        let mut live = load(ExecutionMode::Reference);
        let bytes = live.compile_blob().unwrap().bytes;
        let mut blob = Executable::from_blob(&bytes).unwrap();
        let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
        advance(&mut live, start, &inputs(&graph, initial)).unwrap();
        let snapshot = live.state_snapshot().unwrap();
        let mut named = load(ExecutionMode::Reference);
        let mut slotted = load(ExecutionMode::Checked);
        named.restore_state(&snapshot).unwrap();
        slotted.restore_state(&snapshot).unwrap();
        let slots = slotted.frame_slots().unwrap();
        let values = |flag| {
            inputs(&graph, flag)
                .into_iter()
                .map(|(_, v)| v)
                .collect::<Vec<_>>()
        };

        // Word import does not set the executable clock. Give both targets a
        // different history at that clock: inactive timer or a rising reset.
        for (t, flag) in [(start - 1.0, false), (start, !initial)] {
            let row = values(flag);
            blob.execute_frame(t, &row, &NoopDiagnostics).unwrap();
            checked.execute_frame(t, &row, &NoopDiagnostics).unwrap();
        }
        for words in [blob.state_words(), checked.state_words()] {
            assert_ne!(words, live.verification_words());
        }
        blob.restore_state_words(live.verification_words()).unwrap();
        checked
            .restore_state_words(live.verification_words())
            .unwrap();
        for words in [blob.state_words(), checked.state_words()] {
            assert_eq!(words, live.verification_words());
        }

        for step in 0..2 {
            let t = start + gap + step as f64;
            let entries = inputs(&graph, resumed);
            let row = values(resumed);
            let baseline = advance(&mut live, t, &entries).unwrap();
            let restored = advance(&mut named, t, &entries).unwrap();
            let receipt = slotted.execute_slots(&slots, t, &row).unwrap();
            blob.execute_frame(t, &row, &NoopDiagnostics).unwrap();
            checked.execute_frame(t, &row, &NoopDiagnostics).unwrap();

            let mut outputs = vec![Value::Real(emitted[step])];
            // The integrator stores its integral, the previous trigger and the held input, the
            // timer its entry time, the previous input and `passed`; neither stores a previous
            // time.
            let mut words = vec![stored[step].to_bits()];
            if class == "CDL.Logical.Timer" {
                outputs.push(Value::Boolean(true));
                words.extend([u64::from(resumed), 1]);
            } else {
                words.extend([u64::from(resumed), 1.0_f64.to_bits()]);
            }
            assert_eq!(baseline.outputs().len(), outputs.len());
            for (i, expected) in outputs.iter().enumerate() {
                let actual = &baseline.outputs()[i].1;
                assert!(actual.bit_eq(expected), "{class} step {step} output {i}");
                for other in [
                    &restored.outputs()[i].1,
                    receipt.output(i).unwrap(),
                    blob.output(i).unwrap(),
                    checked.output(i).unwrap(),
                ] {
                    assert!(other.bit_eq(actual), "{class} step {step} output {i}");
                }
            }
            assert_eq!(live.verification_words(), words, "{class} step {step}");
            assert_same_state(&live, &named, class);
            assert_same_state(&live, &slotted, class);
            assert_eq!(blob.state_words(), live.verification_words());
            assert_eq!(checked.state_words(), live.verification_words());
        }
    }
}
