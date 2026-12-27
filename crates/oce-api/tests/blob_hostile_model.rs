//! Hostile compiled-schedule blob models (GitHub #400): well-framed blobs whose classes,
//! instances, parameters, connectors or connections are wrong, and what the encoder and the facade
//! refuse. Every one is a typed refusal naming the index it concerns; positive controls show each
//! hand-built model decodes when correct.

// Shared helpers, declared once for this binary in its root `facade.rs`:
// `support/blob_image.rs` and `support/blob_models.rs`.
use crate::blob_image;
use crate::blob_models;
use crate::expected_error::expected;

use blob_image::{Image, VType, Val};
use blob_models::{adder, chain, class, delay, input, inst, refusal};
use oce_api::{Engine, EngineStateError, OcError, Value};
use oce_graph::blob::{
    BlobError, BlobSource, ConnectionFault, ConnectorFault, EncodeFault, InstanceField,
    OutputFault, decode, encode,
};
use oce_graph::{EvalContext, eval_tick};

#[test]
fn the_hand_built_models_decode_and_tick() {
    for image in [chain(), adder(), delay()] {
        let bytes = image.to_bytes();
        let decoded = decode(&bytes).unwrap();
        assert!(encode(&decoded.source()).unwrap() == bytes, "re-encode");
    }
    let bytes = chain().to_bytes();
    let mut decoded = decode(&bytes).unwrap();
    let mut ctx = EvalContext {
        model: &decoded.model,
        schedule: &decoded.schedule,
        blocks: &decoded.blocks,
        diagnostics: &oce_blocks::NoopDiagnostics,
        state: &mut decoded.state,
        // The frame driver's first frame is the initial one (issue #800).
        initial: true,
        step: 0.0,
        skipped: 0.0,
    };
    eval_tick(&mut ctx, 0.0);
    assert_eq!(
        decoded.state.values[2].as_real().unwrap().to_bits(),
        1.5f64.to_bits()
    );
}

#[test]
fn unknown_classes_and_hash_mismatches_name_the_class() {
    let mut unknown = chain();
    unknown.classes[0].0 = b"CDL.Reals.Abz".to_vec();
    assert_eq!(
        refusal(&unknown),
        expected!(BlobError::UnknownClass { class: 0 })
    );

    let mut mismatch = chain();
    let expected = mismatch.classes[1].1;
    mismatch.classes[1].1 ^= 1;
    assert_eq!(
        refusal(&mismatch),
        expected!(BlobError::ClassSignatureMismatch {
            class: 1,
            expected,
            found: expected ^ 1
        })
    );

    let mut unused = chain();
    unused.classes.insert(1, class("CDL.Reals.Add"));
    unused.instances[0].class = 2;
    assert_eq!(
        refusal(&unused),
        expected!(BlobError::UnusedClass { class: 1 })
    );
}

#[test]
fn an_instance_that_disagrees_with_its_constructed_block_is_refused() {
    let block = 1;
    let cases: Vec<(InstanceField, Image)> = vec![
        (InstanceField::ClassIndex, {
            let mut i = chain();
            i.instances[1].class = 2;
            i
        }),
        (InstanceField::Kind, {
            let mut i = chain();
            i.instances[1].kind = 1;
            i
        }),
        (InstanceField::StateLen, {
            let mut i = delay();
            i.instances[1].state_len += 1;
            i
        }),
        (InstanceField::StateCrc, {
            let mut i = chain();
            i.instances[1].state_crc = 7;
            i
        }),
        (InstanceField::InputArity, {
            let mut i = chain();
            i.connectors = 4;
            i.instances[1].inputs = vec![1, 3];
            i
        }),
        (InstanceField::OutputArity, {
            let mut i = chain();
            i.instances[1].outputs = vec![];
            i
        }),
    ];
    for (field, image) in cases {
        assert_eq!(
            refusal(&image),
            expected!(BlobError::InstanceMismatch { block, field }),
            "{field:?}"
        );
    }
}

#[test]
fn parameter_defects_are_refused() {
    let mut duplicate = chain();
    duplicate.instances[0].params = vec![
        (b"k".to_vec(), Val::real(1.0)),
        (b"j".to_vec(), Val::real(1.0)),
        (b"k".to_vec(), Val::real(2.0)),
    ];
    assert_eq!(
        refusal(&duplicate),
        expected!(BlobError::DuplicateParameter {
            block: 0,
            parameter: 2
        })
    );
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut non_finite = chain();
        non_finite.instances[0].params[0].1 = Val::real(x);
        assert_eq!(
            refusal(&non_finite),
            expected!(BlobError::NonFiniteParameter {
                block: 0,
                parameter: 0
            })
        );
    }
    let mut unknown = chain();
    unknown.instances[0].params[0].1 = Val::Enum(b"CDL.Types.NotAType".to_vec(), 1);
    assert!(matches!(
        refusal(&unknown),
        BlobError::UnknownEnumClass { .. }
    ));
    // A known class spelled by its unqualified or fully qualified name is not the canonical path.
    let mut spelled = chain();
    spelled.instances[0].params[0].1 = Val::Enum(
        b"Buildings.Controls.OBC.CDL.Types.SimpleController".to_vec(),
        1,
    );
    assert!(matches!(
        refusal(&spelled),
        BlobError::UnknownEnumClass { .. }
    ));
    for ordinal in [0u32, 5, u32::MAX] {
        let mut range = chain();
        range.instances[0].params[0].1 = Val::Enum(b"CDL.Types.SimpleController".to_vec(), ordinal);
        assert!(
            matches!(refusal(&range), BlobError::EnumOrdinalOutOfRange { ordinal: o, .. } if o == ordinal),
            "{ordinal}"
        );
    }
    // An ordinal inside its enumeration decodes as a value; on the Real `k` of a constant it is
    // still not a value the parameter admits, so the blob is refused for its kind rather than
    // built on the constant's default (issue #734).
    let mut in_range = chain();
    in_range.instances[0].params[0].1 = Val::Enum(b"CDL.Types.SimpleController".to_vec(), 4);
    assert_eq!(
        refusal(&in_range),
        expected!(BlobError::ParameterKindMismatch {
            block: 0,
            parameter: 0
        })
    );
}

#[test]
fn a_parameter_of_a_kind_its_class_does_not_admit_is_refused_by_the_decoder() {
    // Every value here reached the constructor before, whose reader fell back to a default: the
    // constant ran as `k = 0`, not as the value the blob carried.
    for (value, parameter) in [
        (Val::Boolean(1), 0),
        (Val::Integer((1 << 53) + 1), 0),
        (Val::Integer(i64::MIN), 0),
        (Val::Str(b"1.5".to_vec()), 0),
    ] {
        let mut image = chain();
        image.instances[0].params[0].1 = value;
        assert_eq!(
            refusal(&image),
            expected!(BlobError::ParameterKindMismatch {
                block: 0,
                parameter
            })
        );
    }
    // The kinds the parameter admits decode: a Real, and an Integer exact as a Real.
    for value in [Val::real(-1.5), Val::Integer(-3), Val::Integer(1 << 53)] {
        let mut image = chain();
        image.instances[0].params[0].1 = value;
        let bytes = image.to_bytes();
        decode(&bytes).unwrap();
    }
}

/// One `CalendarTime` whose `zerTim` is written `value`, its six outputs claimed in order.
fn calendar(value: Val) -> Image {
    let mut image = Image::new();
    image.classes = vec![class("CDL.Reals.Sources.CalendarTime")];
    image.connectors = 6;
    let zero_time = Value::Enum {
        class: oce_api::EnumClassId::ZERO_TIME,
        ordinal: 11,
    };
    image.instances = vec![inst(
        0,
        "CDL.Reals.Sources.CalendarTime",
        &[("zerTim", zero_time)],
        &[],
        &[0, 1, 2, 3, 4, 5],
    )];
    image.instances[0].params[0].1 = value;
    image.schedule = vec![0];
    image
}

#[test]
fn an_enumeration_parameter_in_a_blob_is_a_qualified_member_or_refused() {
    // Ruling R2 (issue #734): a 0.6.0 blob written before it could carry an ordinal or a string
    // on an enumeration parameter, which the reader decoded; this build refuses it rather than
    // read it with another meaning.
    decode(&calendar(Val::Enum(b"CDL.Types.ZeroTime".to_vec(), 11)).to_bytes()).unwrap();
    for value in [
        Val::Integer(11),
        Val::Str(b"NY2017".to_vec()),
        Val::Str(b"Buildings.Controls.OBC.CDL.Types.ZeroTime.NY2017".to_vec()),
        Val::Enum(b"CDL.Types.Smoothness".to_vec(), 2),
    ] {
        assert_eq!(
            refusal(&calendar(value)),
            expected!(BlobError::ParameterKindMismatch {
                block: 0,
                parameter: 0
            })
        );
    }
}

#[test]
fn connector_ids_must_cover_the_arena_exactly_once() {
    let mut duplicated = chain();
    duplicated.instances[1].inputs = vec![0];
    assert_eq!(
        refusal(&duplicated),
        expected!(BlobError::InvalidConnector {
            connector: 0,
            fault: ConnectorFault::Duplicated
        })
    );
    let mut out_of_range = chain();
    out_of_range.instances[1].inputs = vec![3];
    assert_eq!(
        refusal(&out_of_range),
        expected!(BlobError::InvalidConnector {
            connector: 3,
            fault: ConnectorFault::OutOfRange
        })
    );
    let mut missing = chain();
    missing.connectors = 4;
    assert_eq!(
        refusal(&missing),
        expected!(BlobError::InvalidConnector {
            connector: 3,
            fault: ConnectorFault::Missing
        })
    );
}

#[test]
fn connections_must_be_typed_output_to_input_edges_between_blocks() {
    let cases: Vec<(ConnectionFault, Image)> = vec![
        (ConnectionFault::OutOfRange, {
            let mut i = chain();
            i.connections = vec![(9, 1)];
            i
        }),
        (ConnectionFault::ProducerNotOutput, {
            let mut i = chain();
            i.connections = vec![(1, 1)];
            i
        }),
        (ConnectionFault::ConsumerNotInput, {
            let mut i = chain();
            i.connections = vec![(0, 2)];
            i
        }),
        (ConnectionFault::KindMismatch, {
            let mut i = Image::new();
            i.classes = vec![
                class("CDL.Logical.Not"),
                class("CDL.Reals.Sources.Constant"),
            ];
            i.connectors = 3;
            i.instances = vec![
                inst(1, "CDL.Reals.Sources.Constant", &[], &[], &[0]),
                inst(0, "CDL.Logical.Not", &[], &[1], &[2]),
            ];
            i.schedule = vec![0, 1];
            i.connections = vec![(0, 1)];
            i
        }),
        (ConnectionFault::SameBlock, {
            let mut i = delay();
            i.connections = vec![(2, 1)];
            i
        }),
        (ConnectionFault::ConsumerIsInputTarget, {
            let mut i = chain();
            i.inputs = vec![input("urn:test:u", VType::Real, &[1])];
            i
        }),
        (ConnectionFault::MultipleDrivers, {
            let mut i = adder();
            i.inputs.clear();
            i.connections = vec![(0, 1), (0, 1), (0, 2)];
            i
        }),
    ];
    for (fault, image) in cases {
        let error = refusal(&image);
        assert!(
            matches!(error, BlobError::InvalidConnection { fault: f, .. } if f == fault),
            "{fault:?}: {error:?}"
        );
    }
}

#[test]
fn every_input_connector_needs_a_driver_or_a_boundary_input() {
    let mut undriven = chain();
    undriven.connections.clear();
    assert_eq!(
        refusal(&undriven),
        expected!(BlobError::UndrivenInput { connector: 1 })
    );
}

#[test]
fn the_encoder_refuses_what_it_cannot_represent() {
    let bytes = chain().to_bytes();
    let decoded = decode(&bytes).unwrap();

    let mut outputs = decoded.outputs.clone();
    outputs.push(outputs[0].clone());
    let duplicate = BlobSource {
        outputs: &outputs,
        ..decoded.source()
    };
    assert_eq!(
        encode(&duplicate).err(),
        expected!(BlobError::InvalidOutput {
            output: 1,
            fault: OutputFault::DuplicatePath
        })
    );

    let mut model = decoded.model.clone();
    model.blocks[0].params.values[0].1 = Value::Real(f64::NAN);
    let non_finite = BlobSource {
        model: &model,
        ..decoded.source()
    };
    assert_eq!(
        encode(&non_finite).err(),
        expected!(BlobError::Unencodable {
            index: 0,
            fault: EncodeFault::NonFiniteParameter
        })
    );

    let mut model = decoded.model.clone();
    model.blocks[1].id = oce_model::BlockId(5);
    let sparse = BlobSource {
        model: &model,
        ..decoded.source()
    };
    assert_eq!(
        encode(&sparse).err(),
        expected!(BlobError::Unencodable {
            index: 1,
            fault: EncodeFault::IdNotDense
        })
    );

    let adder_bytes = adder().to_bytes();
    let adder = decode(&adder_bytes).unwrap();
    let mut inputs = adder.inputs.clone();
    inputs.push(inputs[0].clone());
    let duplicate_input = BlobSource {
        inputs: &inputs,
        ..adder.source()
    };
    assert_eq!(
        encode(&duplicate_input).err(),
        expected!(BlobError::Unencodable {
            index: 1,
            fault: EncodeFault::DuplicateInputPath
        })
    );
}

#[test]
fn the_facade_refuses_to_compile_without_a_model_or_with_pending_edits() {
    let engine = Engine::new();
    assert!(matches!(
        engine.compile_blob(),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
    let mut engine = Engine::new();
    let _ = engine
        .load_cxf(include_bytes!(
            "../../oce-cxf/tests/fixtures/minimal_loop.jsonld"
        ))
        .unwrap();
    let clean = engine.compile_blob().unwrap();
    let advanced = {
        let mut engine = Engine::new();
        let _ = engine
            .load_cxf(include_bytes!(
                "../../oce-cxf/tests/fixtures/minimal_loop.jsonld"
            ))
            .unwrap();
        let frame = engine
            .prepare_frame(
                0.0,
                &[("http://example.org#MinLoop.uSet", Value::Real(1.0))],
            )
            .unwrap();
        engine.execute_frame(frame).unwrap();
        engine.compile_blob().unwrap()
    };
    assert_eq!(advanced, clean, "executed frames do not change the blob");
    engine.halt().unwrap();
    engine
        .set_param("http://example.org#MinLoop.con.k", Value::Real(3.0))
        .unwrap();
    assert!(matches!(
        engine.compile_blob(),
        Err(OcError::State {
            source: EngineStateError::PendingParameterEdits,
            ..
        })
    ));
    let _ = engine.resume().unwrap();
    let edited = engine.compile_blob().unwrap();
    assert_ne!(edited.bytes, clean.bytes, "a resumed edit changes the blob");
}
