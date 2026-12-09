//! Force a real allocation refusal during checked construction, in an isolated test process.

use std::alloc::System;

use cap::Cap;
use oce_api::{CheckedLoadError, Engine, ExecutionMode, OcError};

#[allow(
    dead_code,
    reason = "only the one-block document builder is needed here"
)]
#[path = "support/parameter_documents.rs"]
mod parameter_documents;

#[global_allocator]
static HEAP: Cap<System> = Cap::new(System, usize::MAX);

#[test]
fn one_word_arena_fits_but_checked_load_refuses_without_replacing_the_running_model() {
    use parameter_documents::{Shape, document, value};
    let bytes = document(
        &Shape {
            class: "CDL.Discrete.TriggeredMovingMean",
            inputs: &[("u", "Real"), ("trigger", "Boolean")],
            output: "Real",
        },
        &[value("n", "131068")],
        &[],
    );
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = Engine::with_execution_mode(mode);
        engine
            .load_cxf(include_bytes!("fixtures/assertion_model.jsonld"))
            .unwrap();
        let before = engine.state_snapshot().unwrap();
        // 131,072 words = 1 MiB. There is ample space for CXF and the live image but
        // never two word arenas. Set the cap relative to the harness's current footprint.
        HEAP.set_limit(HEAP.allocated() + 1536 * 1024).unwrap();
        let result = engine.load_cxf(bytes.as_bytes());
        HEAP.set_limit(usize::MAX).unwrap();
        if mode == ExecutionMode::Checked {
            assert!(
                matches!(
                    result,
                    Err(OcError::CheckedLoad {
                        reason: CheckedLoadError::Reservation,
                        subject: None
                    })
                ),
                "{result:?}"
            );
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        } else {
            result.unwrap();
            assert_eq!(engine.state_words().len(), 131072);
        }
    }
}
