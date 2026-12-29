//! The first probe past the sequence budget ends every stage-1 route.

use oce_author::{
    EmitError, EmitOptions, Origin, Severity, emit, emit_validated, from_wire_str, parse_text,
    to_wire_string, validate, validate_author_side, validate_text, validate_text_author_side,
};

#[test]
fn both_sides_count_and_all_routes_report_the_first_excess_port() {
    let mut text = String::from(
        "sequence seq\nderived_from none\n\
        block sum = CDL.Reals.MultiSum(nin = 32767)\n\
        block rep = CDL.Routing.RealScalarReplicator(nout = 32767)\n",
    );
    assert!(
        validate_text_author_side(&text)
            .unwrap()
            .findings
            .is_empty()
    );
    text += "block cross = CDL.Reals.MultiSum(nin = 0)\nblock late = CDL.Reals.Unknown\n";
    let seq = parse_text(&text).unwrap();
    let expected = validate_author_side(&seq);
    assert_eq!(expected.len(), 1);
    let f = &expected[0];
    assert_eq!(f.code, "resource-limit-exceeded");
    assert_eq!(f.subject, "cross");
    assert_eq!(f.origin, Origin::Author);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(
        f.detail,
        "block `cross`: resolved inputs and outputs total 65537 scalar ports through this block (limit 65536)"
    );
    assert_eq!(validate(&seq), expected);
    assert_eq!(
        validate(&from_wire_str(&to_wire_string(&seq).unwrap()).unwrap()),
        expected
    );
    let options = EmitOptions::new();
    assert!(
        matches!(emit(&seq, &options), Err(EmitError::Invalid { findings: fs, .. }) if fs == expected)
    );
    assert!(
        matches!(emit_validated(&seq, &options), Err(EmitError::Invalid { findings: fs, .. }) if fs == expected)
    );
    let mut located = validate_text(&text).unwrap().findings;
    assert_eq!(located, validate_text_author_side(&text).unwrap().findings);
    assert_eq!(located[0].span.take().unwrap().line, 5);
    assert_eq!(located, expected);
}

#[test]
fn discarded_ports_still_count_and_previous_findings_survive_in_order() {
    let seq = parse_text(
        "sequence seq\nderived_from none\n\
        block bad = CDL.Reals.MultiSum(nin = -1)\n\
        block withheld = CDL.Reals.MultiSum(nin = 65535, bogus = 1)\n\
        block cross = CDL.Reals.Abs\n\
        block late = CDL.Reals.MultiSum(nin = -1)\n",
    )
    .unwrap();
    let findings = validate_author_side(&seq);
    assert_eq!(findings, validate_author_side(&seq));
    assert_eq!(
        findings
            .iter()
            .map(|f| (f.code, f.subject.as_str()))
            .collect::<Vec<_>>(),
        [
            ("parameter-out-of-range", "bad.nin"),
            ("unknown-parameter", "withheld.bogus"),
            ("resource-limit-exceeded", "cross"),
        ]
    );
    assert!(findings[2].detail.contains("65538 scalar ports"));
}
