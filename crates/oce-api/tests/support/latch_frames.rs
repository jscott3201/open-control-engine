//! Shared scenario inputs and frame drivers.

use super::settled_rule_documents::{M, document};
use super::settled_rule_graphs::{Consumer, Graph, Level, Net, Op};
use oce_api::{Engine, Value};

/// `u = SampleTrigger(2 s)`, `clr = Not(SampleTrigger(2 s))` into a `Latch` and a `Toggle`.
pub(crate) fn negated_sample_clear() -> Graph {
    Graph {
        nets: vec![Net::Sample(2.0, 0.0), Net::Logic(Op::Not, vec![0])],
        consumers: vec![Consumer::Latch(0, 1), Consumer::Toggle(0, 1)],
    }
}

/// `u = Not(SampleTrigger(2 s, shift 0.5))`, `clr = Xor(SampleTrigger(2 s, shift 0.5), a)` into
/// a `Latch` and a `Toggle`.
pub(crate) fn sample_beside_a_level() -> Graph {
    Graph {
        nets: vec![
            Net::Sample(2.0, 0.5),
            Net::Logic(Op::Not, vec![0]),
            Net::Level(Level::A),
            Net::Logic(Op::Xor, vec![0, 2]),
        ],
        consumers: vec![Consumer::Latch(1, 3), Consumer::Toggle(1, 3)],
    }
}

pub(crate) const A: [bool; 10] = [
    false, true, true, false, false, true, false, true, true, false,
];

pub(crate) fn loaded(graph: &Graph) -> (Engine, Vec<String>) {
    let (text, outputs) = document(graph);
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(text.as_bytes()).expect("loads");
    (
        engine,
        outputs.iter().map(|name| format!("{M}.{name}")).collect(),
    )
}

/// One frame with host input `a`; the outputs in the document's order.
pub(crate) fn frame(engine: &mut Engine, outputs: &[String], t: f64, a: bool) -> Vec<bool> {
    let (pa, pb, pr) = (format!("{M}.a"), format!("{M}.b"), format!("{M}.r"));
    let prepared = engine
        .prepare_frame(
            t,
            &[
                (pa.as_str(), Value::Boolean(a)),
                (pb.as_str(), Value::Boolean(false)),
                (pr.as_str(), Value::Real(0.0)),
            ],
        )
        .expect("prepares");
    let done = engine.execute_frame(prepared).expect("executes");
    outputs
        .iter()
        .map(|path| {
            let value = done
                .outputs()
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, v)| v.clone())
                .expect("an output");
            matches!(value, Value::Boolean(true))
        })
        .collect()
}
