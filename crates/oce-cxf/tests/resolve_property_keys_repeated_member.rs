//! A term whose `@value`, `@type` or `@id` is written twice, on a node that also writes a
//! modeled key by its IRI (GitHub #882): refused there as it is on any other node.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};

const CONNECTOR_ATTRS: &str = include_str!("fixtures/connector_attrs.jsonld");
const S231_NS: &str = "http://data.ashrae.org/S231#";
const SOURCE_PORT: &str = "http://example.org#A.con.y";

/// The diagnostics `doc` is refused with.
fn refusal(doc: &[u8]) -> Vec<Diagnostic> {
    match import_cxf(doc, &ResolveOptions::default()) {
        Err(CxfError::Validation(diagnostics)) => diagnostics,
        other => panic!("the document is refused: {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_term_with_a_repeated_member_is_refused_with_or_without_an_alias_beside_it() {
    // A term whose `@value`, `@type` or `@id` is written twice is no typed literal and no IRI
    // node, and is refused. Until GitHub #882 the same term loaded when its node also wrote any
    // modeled key by its IRI: renaming that key re-read the whole node from what it writes,
    // where the term has each member once.
    let string = "http://www.w3.org/2001/XMLSchema#string";
    let cases = [
        (
            "unit",
            r#""S231:unit": "K","#.to_owned(),
            format!(r#""S231:unit": {{"@value":"K","@value":"K","@type":"{string}"}},"#),
        ),
        (
            "quantity",
            format!(
                r#""S231:quantity": {{ "@value": "ThermodynamicTemperature", "@type": "{string}" }},"#
            ),
            format!(
                r#""S231:quantity": {{"@value":"ThermodynamicTemperature","@type":"{string}","@type":"{string}"}},"#
            ),
        ),
        (
            "displayUnit",
            r#""S231:displayUnit": { "@id": "unit:DEG_C" },"#.to_owned(),
            r#""S231:displayUnit": {"@id":"unit:DEG_C","@id":"unit:DEG_C"},"#.to_owned(),
        ),
    ];
    let min = r#""S231:min": 0.0,"#;
    let aliased = format!(r#"{min} "{S231_NS}label": "o","#);
    assert_eq!(CONNECTOR_ATTRS.matches(min).count(), 1);
    // The alias alone changes nothing about a well-formed term.
    let well_formed = CONNECTOR_ATTRS.replacen(min, &aliased, 1);
    assert!(import_cxf(well_formed.as_bytes(), &ResolveOptions::default()).is_ok());
    for (term, authored, repeated) in &cases {
        assert_eq!(
            CONNECTOR_ATTRS.matches(authored.as_str()).count(),
            1,
            "{term}"
        );
        let plain = CONNECTOR_ATTRS.replacen(authored.as_str(), repeated, 1);
        let with_alias = plain.replacen(min, &aliased, 1);
        let expected =
            format!("S231:{term} is not a string, typed literal, or IRI node — malformed term");
        for document in [&plain, &with_alias] {
            let diagnostics = refusal(document.as_bytes());
            assert_eq!(diagnostics.len(), 1, "{term}: {diagnostics:?}");
            assert_eq!(diagnostics[0].code, DiagCode::MalformedDocument);
            assert_eq!(diagnostics[0].message, expected);
            assert_eq!(diagnostics[0].subject.as_deref(), Some(SOURCE_PORT));
        }
    }
}
