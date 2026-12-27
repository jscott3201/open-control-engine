//! `expected!` refuses another variant and another value, so a test that uses it can fail.

use oce_api::{Engine, OcError, Value};

use crate::expected_error::expected;

/// A refused change of a parameter that no block has.
fn unknown_point(path: &str) -> Option<OcError> {
    let mut engine = Engine::new();
    let _ = engine
        .load_cxf(include_bytes!("fixtures/legacy_frame_add.jsonld"))
        .expect("the fixture loads");
    engine.halt().expect("a loaded engine stops");
    engine.set_param(path, Value::Real(1.0)).err()
}

#[test]
fn an_expected_error_compares_the_variant_and_each_named_field() {
    let refused = unknown_point("urn:test#gone");
    let path = |path: &str| {
        expected!(OcError::UnknownPoint {
            path: path.to_owned()
        })
    };
    assert_eq!(refused, path("urn:test#gone"));
    assert_ne!(refused, path("urn:test#other"));
    assert_eq!(refused, expected!(OcError::UnknownPoint {}));
    assert_ne!(refused, expected!(OcError::InputType {}));
    assert_ne!(None::<OcError>, expected!(OcError::UnknownPoint {}));

    let result: Result<(), OcError> = refused.map_or(Ok(()), Err);
    assert_eq!(result, path("urn:test#gone"));
    assert_ne!(result, path("urn:test#other"));
    assert_ne!(Ok::<(), OcError>(()), path("urn:test#gone"));
}

#[test]
fn an_expected_error_prints_what_it_expects() {
    let expected = expected!(OcError::InputNonFinite {
        path: "u".to_owned()
    });
    assert_eq!(
        format!("{expected:?}"),
        "OcError::InputNonFinite path: \"u\""
    );
}
