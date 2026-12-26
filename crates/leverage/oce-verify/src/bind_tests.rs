//! The boundary refusals, over synthetic definitions. No CXF document the engine loads has an
//! Enum or a String boundary port today (the importer refuses a non-scalar pass-through as
//! `non-subset-construct`, and no elementary block takes or gives an Enum signal), so the two
//! codes are pinned here, with an Enum class identity taken from the facade's table. Also the
//! receipt's spelling of an engine version, over constructed versions, since this build's own is
//! only one value.

use oce_api::{EngineVersion, InputDefinition, ValueType};

use super::{boundary, engine_version};

#[test]
fn a_non_pristine_bind_engine_is_setup_failure_at_the_document() {
    let bytes = include_bytes!("../tests/fixtures/subjects/signals.cxf.json");
    let (engine, _) = super::load(bytes, oce_api::ExecutionMode::Reference).unwrap();
    let _live_slots = engine.frame_slots().unwrap();
    let Err(error) = super::Document::new(engine, "subject", bytes) else {
        panic!("outstanding slots must prevent seed creation");
    };
    assert_eq!(error.code(), "replay-failed");
    assert_eq!(error.cause(), Some("engine-setup"));
    assert_eq!(error.subject(), "subject");
}

#[test]
fn an_engine_version_is_spelled_major_minor_patch_in_plain_decimal() {
    // Decision 33, amended 2026-11-12 (issue #593): every component in decimal, with no padding,
    // no `v` and no pre-release or build suffix, at zero, past one digit and at `u16::MAX`.
    let version = |major, minor, patch| EngineVersion {
        major,
        minor,
        patch,
    };
    for (spelled, expected) in [
        (version(0, 5, 0), "0.5.0"),
        (version(0, 10, 0), "0.10.0"),
        (version(1, 0, 0), "1.0.0"),
        (version(0, 0, 0), "0.0.0"),
        (version(u16::MAX, 0, 0), "65535.0.0"),
        (version(0, u16::MAX, 0), "0.65535.0"),
        (version(0, 0, u16::MAX), "0.0.65535"),
        (version(u16::MAX, u16::MAX, u16::MAX), "65535.65535.65535"),
    ] {
        assert_eq!(engine_version(spelled), expected, "{spelled:?}");
    }
}

fn input(path: &str, value_type: ValueType) -> InputDefinition {
    InputDefinition::new(path, value_type, None, None)
}

fn simple_controller() -> ValueType {
    ValueType::Enum(
        oce_api::enumeration("CDL.Types.SimpleController")
            .and_then(|class| class.id)
            .expect("the facade knows the CDL enumeration"),
    )
}

fn code(
    inputs: &[InputDefinition],
    outputs: &[(&str, ValueType)],
) -> Option<(&'static str, String)> {
    let paths: Vec<String> = outputs.iter().map(|(path, _)| (*path).to_owned()).collect();
    let types: Vec<ValueType> = outputs.iter().map(|(_, value_type)| *value_type).collect();
    boundary(inputs, &paths, &types).err().map(|error| {
        assert_eq!(error.subject(), "subject");
        (error.code(), error.path().unwrap_or_default().to_owned())
    })
}

#[test]
fn real_integer_and_boolean_ports_bind() {
    let inputs = [
        input("urn:x#top.b", ValueType::Boolean),
        input("urn:x#top.n", ValueType::Integer),
        input("urn:x#top.u", ValueType::Real),
    ];
    let outputs = [
        ("urn:x#top.y", ValueType::Real),
        ("urn:x#top.z", ValueType::Boolean),
    ];
    assert_eq!(code(&inputs, &outputs), None);
    assert_eq!(code(&[], &[]), None);
}

#[test]
fn an_enum_input_or_output_is_enum_port_unsupported() {
    assert_eq!(
        code(
            &[input("urn:x#top.mode", simple_controller())],
            &[("urn:x#top.y", ValueType::Real)]
        ),
        Some(("enum-port-unsupported", "urn:x#top.mode".to_owned()))
    );
    assert_eq!(
        code(
            &[input("urn:x#top.u", ValueType::Real)],
            &[("urn:x#top.mode", simple_controller())]
        ),
        Some(("enum-port-unsupported", "urn:x#top.mode".to_owned()))
    );
}

#[test]
fn a_string_input_or_output_is_unsupported_port_type() {
    assert_eq!(
        code(&[input("urn:x#top.label", ValueType::String)], &[]),
        Some(("unsupported-port-type", "urn:x#top.label".to_owned()))
    );
    assert_eq!(
        code(&[], &[("urn:x#top.label", ValueType::String)]),
        Some(("unsupported-port-type", "urn:x#top.label".to_owned()))
    );
}

#[test]
fn inputs_are_judged_in_slot_order_before_any_output() {
    let inputs = [
        input("urn:x#top.a", ValueType::Real),
        input("urn:x#top.b", ValueType::String),
        input("urn:x#top.c", simple_controller()),
    ];
    let outputs = [("urn:x#top.0", simple_controller())];
    assert_eq!(
        code(&inputs, &outputs),
        Some(("unsupported-port-type", "urn:x#top.b".to_owned()))
    );
    assert_eq!(
        code(&inputs[2..], &outputs),
        Some(("enum-port-unsupported", "urn:x#top.c".to_owned()))
    );
}
