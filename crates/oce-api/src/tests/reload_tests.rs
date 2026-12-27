//! Ordinary reload refusal preserves the complete owned run image; the engine has no external
//! effects to compensate.
//! No independent transaction oracle exists: comparisons are same-engine before/after controls.
//! Private caches use transient Debug comparisons, never checked-in layout/debug goldens.

use super::*;

const MODEL: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const LOOP: &[u8] = include_bytes!("fixtures/analog_warning_algebraic_loop.jsonld");
const UNITS: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/invalid/unit_mismatch.jsonld");
const DISPLAY: &str =
    include_str!("../../../oce-cxf/tests/fixtures/invalid/display_unit_divergence.jsonld");

fn bits(value: &Value) -> String {
    match value {
        Value::Real(value) => format!("Real:{:016x}", value.to_bits()),
        value => format!("{value:?}"),
    }
}

// Exhaustive destructuring makes new Engine fields require an explicit preservation decision.
// Model identity plus its full content, block allocation identity, all caches and bitwise
// numeric images are compared. This does not inspect trait-object implementation layouts.
fn image(engine: &Engine) -> Vec<String> {
    let Engine {
        frame_period,
        cxf_byte_limit,
        non_finite_input_policy,
        checked,
        model,
        schedule,
        blocks,
        state,
        prev_t,
        skipped,
        frame_tainted,
        model_id,
        semantic_warnings,
        program,
        params,
        mode,
        params_dirty,
        io,
        loaded,
        durable_restore_ready,
        frame_generation,
        accepted_frame_sequence,
        // Scratch for the latest slot frame's warnings, observable only through a live borrow.
        slot_warnings: _,
    } = engine;
    vec![
        format!(
            "{frame_period:?} {cxf_byte_limit} {non_finite_input_policy:?} {:?}",
            engine.execution_mode()
        ),
        format!(
            "checked workspace installed: {}",
            checked.as_ref().is_some_and(|w| w.candidate.is_some())
        ),
        format!("{:p}", Arc::as_ptr(frame_generation)),
        format!("{accepted_frame_sequence}"),
        format!("{:p} {model:?} {model_id:?}", Arc::as_ptr(model)),
        format!("{schedule:?}"),
        format!(
            "{:?}",
            blocks
                .iter()
                .map(|block| &**block as *const dyn Block)
                .collect::<Vec<_>>()
        ),
        format!("{:?}", state.values.iter().map(bits).collect::<Vec<_>>()),
        format!("{:?} {:?} {:?}", state.words, state.slots, state.slot_of),
        format!("{:?}", state.scratch.iter().map(bits).collect::<Vec<_>>()),
        format!(
            "{} {:?} {}",
            state.t.to_bits(),
            prev_t.map(f64::to_bits),
            skipped.to_bits()
        ),
        format!("{semantic_warnings:?}"),
        format!("{:?} {program:?}", program.as_ref().map(Arc::as_ptr)),
        format!("{params:?} {mode:?} {params_dirty}"),
        format!(
            "{:?}",
            params
                .iter()
                .map(|(p, v, a)| (p, bits(&v), format!("{a:?}")))
                .collect::<Vec<_>>()
        ),
        format!("{io:?}"),
        format!("{loaded} {durable_restore_ready} {frame_tainted}"),
    ]
}

fn prepared(state: u8) -> Engine {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MODEL).unwrap();
    if state > 0 {
        for time in [0.0, 2.0] {
            let plan = engine
                .prepare_frame(
                    time,
                    &[("http://example.org#MinLoop.uSet", Value::Real(-0.0))],
                )
                .unwrap();
            engine.execute_frame(plan).unwrap();
        }
        assert!(!engine.state.words.is_empty());
        assert!(!engine.durable_restore_ready);
    }
    if state > 1 {
        engine.halt().unwrap();
        engine
            .set_param("http://example.org#MinLoop.con.k", Value::Real(3.0))
            .unwrap();
        assert!(engine.params_dirty);
    }
    engine
}

fn terminal(error: &OcError) -> &OcError {
    if matches!(error, OcError::LoadContext { .. }) {
        std::error::Error::source(error)
            .unwrap()
            .downcast_ref()
            .unwrap()
    } else {
        error
    }
}

fn structural_refusal() -> Vec<u8> {
    let mut doc: serde_json::Value = serde_json::from_str(DISPLAY).unwrap();
    let node = doc["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|node| node["@id"] == "http://example.org#U.con")
        .unwrap();
    node.as_object_mut().unwrap().remove("S231:hasParameter");
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn load_refusals_preserve_fresh_advanced_and_dirty_run_images() {
    let structural = structural_refusal();
    let oversize = vec![b'?'; crate::MAX_CXF_BYTES + 1];
    for state in 0..3 {
        for (bytes, stage) in [
            (oversize.as_slice(), DiagnosticStage::Import),
            (b"{".as_slice(), DiagnosticStage::Import),
            (
                b"{\"@context\":{},\"@graph\":[]}".as_slice(),
                DiagnosticStage::Import,
            ),
            (UNITS, DiagnosticStage::AttributeUnification),
            (structural.as_slice(), DiagnosticStage::Validation),
            (LOOP, DiagnosticStage::Schedule),
        ] {
            for receipt in [false, true] {
                let mut engine = prepared(state);
                let before = image(&engine);
                let error = if receipt {
                    let failure = engine.load_cxf_with_receipt(bytes).unwrap_err();
                    assert_eq!(failure.stage(), stage);
                    failure.into_error()
                } else {
                    engine.load_cxf(bytes).unwrap_err()
                };
                match stage {
                    DiagnosticStage::Import if bytes.len() > crate::MAX_CXF_BYTES => {
                        assert!(matches!(error, OcError::CxfTooLarge { .. }))
                    }
                    DiagnosticStage::Import => assert!(matches!(error, OcError::Cxf { .. })),
                    DiagnosticStage::AttributeUnification | DiagnosticStage::Validation => {
                        assert!(matches!(terminal(&error), OcError::Validate { .. }))
                    }
                    DiagnosticStage::Schedule => {
                        assert!(matches!(terminal(&error), OcError::Build { .. }))
                    }
                    _ => unreachable!(),
                }
                assert_eq!(image(&engine), before, "{stage:?} state={state}");
            }
        }
    }
}

#[test]
fn private_build_tail_refusals_preserve_the_run_image() {
    // Import refuses unknown classes earlier; on the internal build seam the load refuses one for
    // having no content id, before any block is instantiated (issue #817). Projection rejects an
    // empty durable block identity, which the content id names in full.
    for projection in [false, true] {
        let mut engine = prepared(2);
        let before = image(&engine);
        let mut model = (*engine.model).clone();
        if projection {
            model.blocks[0].instance_iri = Some(Arc::from(""));
        } else {
            model.blocks[0].class_iri = Arc::from("unregistered:class");
        }
        let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Validation);
        let error = engine
            .build_validated_model_in_memory(model, None, vec![], &mut capture)
            .unwrap_err();
        let failure = OperationFailure::new(error, capture);
        if projection {
            assert_eq!(failure.stage(), DiagnosticStage::Projection);
            assert!(
                matches!(failure.error(), OcError::Load { detail }
                    if detail.starts_with("model projection failed: ")),
                "{:?}",
                failure.error()
            );
        } else {
            assert_eq!(failure.stage(), DiagnosticStage::Validation);
            assert!(
                matches!(
                    failure.error(),
                    OcError::ContentId { source: crate::ContentIdError::UnregisteredClass { class_path } }
                        if class_path == "unregistered:class"
                ),
                "{:?}",
                failure.error()
            );
        }
        assert_eq!(image(&engine), before);
    }
}

#[test]
fn successful_reload_replaces_model_bound_caches_but_not_host_policy() {
    let mut engine = prepared(2);
    let old_model = Arc::clone(&engine.model);
    engine.set_cxf_byte_limit(64 * 1024).unwrap();
    // A non-default policy makes a reset to the default during reload observable.
    engine.set_non_finite_input_policy(crate::NonFiniteInputPolicy::Admit);
    let (report, loaded) = engine.load_cxf(ANALOG_WARNING.as_bytes()).unwrap();
    let mut fresh = Engine::new();
    let (fresh_report, fresh_loaded) = fresh.load_cxf(ANALOG_WARNING.as_bytes()).unwrap();
    // The returned plain data is a function of the bytes alone, never of the replaced model.
    assert_eq!(report.model_id, fresh_report.model_id);
    assert_eq!(report.warnings, fresh_report.warnings);
    assert_eq!(
        serde_json::to_vec(&loaded.model).unwrap(),
        serde_json::to_vec(&fresh_loaded.model).unwrap()
    );
    assert_eq!(loaded.io.to_vec(), fresh_loaded.io.to_vec());
    assert_eq!(loaded.diagnostics, fresh_loaded.diagnostics);
    assert!(!Arc::ptr_eq(&old_model, &engine.model));
    assert_eq!(engine.model_id, fresh.model_id);
    assert_eq!(
        format!("{:?}", engine.schedule),
        format!("{:?}", fresh.schedule)
    );
    assert_eq!(engine.blocks.len(), fresh.blocks.len());
    assert_eq!(engine.state.words, fresh.state.words);
    assert_eq!(
        engine.state.values.iter().map(bits).collect::<Vec<_>>(),
        fresh.state.values.iter().map(bits).collect::<Vec<_>>()
    );
    assert_eq!(
        engine.state_snapshot().unwrap().as_bytes(),
        fresh.state_snapshot().unwrap().as_bytes()
    );
    assert_eq!(engine.io.to_vec(), fresh.io.to_vec());
    assert_eq!(engine.params.len(), fresh.params.len());
    assert_eq!(
        engine
            .params
            .iter()
            .map(|(p, v, _)| (p, bits(&v)))
            .collect::<Vec<_>>(),
        fresh
            .params
            .iter()
            .map(|(p, v, _)| (p, bits(&v)))
            .collect::<Vec<_>>()
    );
    assert_eq!(engine.semantic_warnings, fresh.semantic_warnings);
    assert_eq!(engine.mode, RunMode::Running);
    assert!(!engine.params_dirty);
    assert_eq!(engine.prev_t, None);
    assert!(engine.loaded && engine.durable_restore_ready);
    assert_eq!(engine.cxf_byte_limit(), 64 * 1024);
    assert_eq!(
        engine.non_finite_input_policy(),
        crate::NonFiniteInputPolicy::Admit
    );
    assert!(matches!(
        engine.get_output("http://example.org#MinLoop.yAlarm"),
        Err(OcError::UnknownPoint { .. })
    ));
    let definitions = engine.input_definitions().unwrap();
    assert_eq!(definitions.len(), 1);
    for input in &definitions {
        assert!(!input.path.contains("MinLoop"));
    }
    // Exercise rebuilt frame bindings.
    let plan = engine
        .prepare_frame(0.0, &[(definitions[0].path.as_str(), Value::Real(4.0))])
        .unwrap();
    let frame = engine.execute_frame(plan).unwrap();
    assert!(
        frame
            .outputs()
            .iter()
            .all(|(path, _)| !path.contains("MinLoop"))
    );
}

#[test]
fn configuration_refusal_preserves_an_advanced_run_and_its_limit() {
    let mut engine = prepared(1);
    engine.set_cxf_byte_limit(64 * 1024).unwrap();
    let before = image(&engine);
    assert!(matches!(
        engine.set_cxf_byte_limit(usize::MAX),
        Err(OcError::CxfByteLimitTooLarge { .. })
    ));
    assert_eq!(image(&engine), before);
}
