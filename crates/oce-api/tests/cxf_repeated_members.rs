//! A CXF document that writes a member twice in one object is refused by `Engine::load_cxf` with
//! the reader's `malformed-document` diagnostics, and nothing is loaded (issues #898 and #899).
//!
//! The documents are `oce-cxf`'s `connector_attrs` fixture with a repeat written into it; the
//! expected diagnostics are stated here, not taken from the engine.

use oce_api::{Engine, OcError};
use oce_cxf::CxfError;
use oce_diag::DiagCode;

const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/connector_attrs.jsonld");
const PORT: &str = "http://example.org#A.con.y";

/// `MODEL` with `from`, found once, replaced by `to`.
fn edited(from: &str, to: &str) -> Vec<u8> {
    assert_eq!(MODEL.matches(from).count(), 1, "{from}");
    MODEL.replace(from, to).into_bytes()
}

/// The code, subject and message of every diagnostic `document` is refused with by a fresh
/// engine, which loads the unedited model afterwards: the refusal left nothing behind.
fn refused(document: &[u8]) -> Vec<(DiagCode, Option<String>, String)> {
    let mut engine = Engine::new();
    let error = engine.load_cxf(document).expect_err("refused");
    assert!(
        matches!(
            error,
            OcError::Cxf {
                source: CxfError::Validation { .. },
                ..
            }
        ),
        "{error:?}"
    );
    let parsed = match oce_cxf::parse_document(document) {
        Err(CxfError::Validation { diagnostics, .. }) => diagnostics,
        other => panic!("the parse refuses it: {:?}", other.map(|_| ())),
    };
    assert_eq!(error.diagnostics(), parsed.as_slice());
    let _ = engine.load_cxf(MODEL.as_bytes()).expect("the model loads");
    parsed
        .iter()
        .map(|d| {
            (
                d.code,
                d.subject.as_deref().map(str::to_owned),
                d.message.clone(),
            )
        })
        .collect()
}

#[test]
fn a_context_term_bound_twice_is_refused_by_the_facade() {
    // The issue's probe: `lo` bound to `max` then `min`, written on the port with 5.0, which
    // loaded as the port's `min`.
    let document = edited(
        r#""base": "http://example.org#""#,
        r#""base": "http://example.org#", "lo": "http://data.ashrae.org/S231#max", "lo": "http://data.ashrae.org/S231#min""#,
    );
    let document = String::from_utf8(document)
        .expect("text")
        .replace(r#""S231:min": 0.0,"#, r#""lo": 5.0,"#);
    assert_eq!(
        refused(document.as_bytes()),
        [(
            DiagCode::MalformedDocument,
            Some("lo".to_owned()),
            "a map of the `@context` binds the term `lo` 2 times; a map may bind a term once, and \
             a repeat would silently keep only one of the bindings"
                .to_owned()
        )]
    );
}

#[test]
fn a_member_written_twice_in_a_value_is_refused_by_the_facade() {
    let document = edited(
        r#""S231:unit": "K","#,
        r#""S231:unit": "K", "note": {"by": "a", "by": "b"},"#,
    );
    assert_eq!(
        refused(&document),
        [(
            DiagCode::MalformedDocument,
            Some(PORT.to_owned()),
            "an object in the value of the node's key `note` writes the key `by` 2 times; an \
             object may write a key once, and a repeat would silently keep only one of the values"
                .to_owned()
        )]
    );
}

#[test]
fn a_modeled_key_written_twice_is_still_the_parse_error_it_was() {
    let document = edited(
        r#""S231:unit": "K","#,
        r#""S231:unit": "K", "S231:unit": "K","#,
    );
    let error = Engine::new().load_cxf(&document).expect_err("refused");
    let OcError::Cxf {
        source: CxfError::Json { source: parse, .. },
        ..
    } = &error
    else {
        panic!("a parse error: {error:?}");
    };
    assert!(
        parse.to_string().starts_with("duplicate field `S231:unit`"),
        "{parse}"
    );
    assert!(error.diagnostics().is_empty());
}
