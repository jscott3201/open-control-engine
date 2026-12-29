//! A resolved instance input constrains admitted frames; an output declaration does not clamp.

use crate::support::{
    codes,
    cxf::{identity, load_clean},
};
use oce_api::Value;
use oce_author::{EmitOptions, emit, parse_text, print_text, validate_author_side};

const ABS: &str = "sequence S\nderived_from none\nin u : Real\nout y : Real\nblock abs = CDL.Reals.Abs\nu -> abs.u\nabs.y -> y\n";

#[test]
fn input_overrides_change_the_id_and_admitted_frames_only_output_overrides_leave_them_intact() {
    let engine = |line: &str, bounded_port: Option<&str>| {
        let model = parse_text(&format!("{ABS}{line}")).unwrap();
        let bytes = emit(&model, &EmitOptions::new()).unwrap();
        let doc = crate::support::edit::Document::parse(std::str::from_utf8(&bytes).unwrap());
        for port in ["u", "y", "abs.u", "abs.y"] {
            let node = doc.node(&format!("{}.{port}", doc.root()));
            let max = node.get("S231:max");
            if bounded_port == Some(port) {
                assert_eq!(max.expect("the override is emitted")["@value"], "2.0");
            } else {
                assert!(max.is_none(), "unexpected maximum on {port}");
            }
        }
        load_clean(&bytes)
    };
    let mut plain = engine("", None);
    let input = engine("port abs.u @max 2\n", Some("abs.u"));
    let mut output = engine("port abs.y @max 2\n", Some("abs.y"));
    assert_ne!(identity(&plain), identity(&input));
    assert_eq!(identity(&plain), identity(&output));
    let path = input.input_definitions().unwrap()[0].path.clone();
    assert!(input.prepare_frame(0., &[(&path, Value::Real(2.))]).is_ok());
    assert!(matches!(
        input.prepare_frame(0., &[(&path, Value::Real(3.))]),
        Err(oce_api::OcError::InputDomain { path: rejected, .. }) if rejected == path
    ));
    for engine in [&mut plain, &mut output] {
        let frame = engine
            .prepare_frame(0., &[(&path, Value::Real(3.))])
            .unwrap();
        let complete = engine.execute_frame(frame).unwrap();
        let Value::Real(value) = complete.outputs()[0].1 else {
            panic!("expected the Real output of Abs");
        };
        assert_eq!(value.to_bits(), 3.0_f64.to_bits());
    }
}

#[test]
fn overrides_resolve_forward_and_keep_their_order_at_the_owning_block() {
    let source = ABS.replace(
        "block abs",
        "port abs.y @max 1\nport abs.u @min 0\nblock abs",
    );
    let model = parse_text(&source).unwrap();
    assert!(validate_author_side(&model).is_empty());
    let text = print_text(&model).unwrap();
    assert!(text.contains("block abs = CDL.Reals.Abs\nport abs.y @max 1\nport abs.u @min 0\n"));
}

#[test]
fn an_inexact_integer_on_both_real_ports_reaches_stage_one_unrounded() {
    use crate::support::{edit::Document, imported};
    use oce_author::Bound;

    let bytes = emit(&parse_text(ABS).unwrap(), &EmitOptions::new()).unwrap();
    let mut doc = Document::parse(std::str::from_utf8(&bytes).unwrap());
    let large = (1_i64 << 53) + 1;
    for port in ["u", "abs.u"] {
        doc.put(&format!("{}.{port}", doc.root()), "S231:max", large.into());
    }
    let model = imported(&doc.bytes());
    assert_eq!(model.inputs[0].max, Some(Bound::Integer(large)));
    assert_eq!(model.blocks[0].ports[0].max, Some(Bound::Integer(large)));
    assert_eq!(
        codes(&validate_author_side(&model)),
        [
            ("invalid-bound", "u".into()),
            ("invalid-bound", "abs.u".into())
        ]
    );
}

#[test]
fn printing_refuses_an_override_that_would_move_to_a_different_block() {
    let mut model = parse_text(&format!("{ABS}port abs.u @min 0\n")).unwrap();
    let mut other = model.blocks[0].clone();
    other.ports.clear();
    model.blocks.insert(0, other);
    assert!(matches!(
        print_text(&model),
        Err(oce_author::PrintError::Unspellable { subject, .. }) if subject == "abs"
    ));
}

#[test]
fn port_override_errors_point_to_the_named_instance_port() {
    for (line, code, subject) in [
        ("port abs.missing @min 0", "unknown-port", "abs.missing"),
        ("port abs.u", "invalid-bound", "abs.u"),
        (
            "port abs.u @max 1\nport abs.u @min 0",
            "duplicate-name",
            "abs.u",
        ),
        ("port abs.u @min 2 @max 1", "crossed-bounds", "abs.u"),
        ("port abs.u @min 9007199254740993", "invalid-bound", "abs.u"),
    ] {
        let sequence = parse_text(&format!("{ABS}{line}\n")).unwrap();
        assert_eq!(
            codes(&validate_author_side(&sequence)),
            [(code, subject.into())]
        );
        assert!(emit(&sequence, &EmitOptions::new()).is_err());
    }
    for (class, bound) in [
        ("CDL.Logical.Not", "@max 1"),
        ("CDL.Integers.Abs", "@min 0.5"),
        ("CDL.Integers.Abs", "@max 2147483648"),
    ] {
        let source =
            format!("sequence S\nderived_from none\nblock b = {class}\nport b.y {bound}\n");
        let findings = validate_author_side(&parse_text(&source).unwrap());
        assert_eq!(codes(&findings), [("invalid-bound", "b.y".into())]);
        assert!(
            findings[0].detail.contains("port"),
            "{}",
            findings[0].detail
        );
    }
    let mut model = parse_text(&format!("{ABS}port abs.u @min 0\n")).unwrap();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        model.blocks[0].ports[0].min = Some(oce_author::Bound::Real(value));
        assert_eq!(
            codes(&validate_author_side(&model)),
            [("non-finite-bound", "abs.u".into())],
            "{value}"
        );
    }
}

#[test]
fn overrides_use_the_configured_interface_even_on_an_inactive_block() {
    let text = "sequence S\nderived_from none\nparam active : Boolean = false\nblock sum = CDL.Reals.MultiSum(nin = 2, k = [1, 1]) @if \"active\"\nport sum.u_2 @min 0\n";
    let model = parse_text(text).unwrap();
    assert!(validate_author_side(&model).is_empty());
    let model = parse_text(&text.replace("sum.u_2", "sum.u_3")).unwrap();
    assert_eq!(
        codes(&validate_author_side(&model)),
        [("unknown-port", "sum.u_3".into())]
    );
    for invalid in ["sum", "sum.u_2.y", "sum .u2", "sum. u2"] {
        assert!(
            parse_text(&text.replace("sum.u_2", invalid)).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn conflicting_output_bounds_point_to_the_override_in_the_authored_text() {
    use crate::support::edit::Document;
    use oce_api::{DiagnosticSubject, Engine};
    use oce_author::{Location, Origin, validate_text};

    let base = ABS.replace("out y : Real", "out y : Real @max 1");
    let source = format!("{base}port abs.y @max 2\n");
    let bytes = emit(&parse_text(&base).unwrap(), &EmitOptions::new()).unwrap();
    let mut direct = Document::parse(std::str::from_utf8(&bytes).unwrap());
    let raw = format!("{}.abs.y", direct.root());
    direct.put(&raw, "S231:max", 2.into());
    let mut engine = Engine::new();
    let refusal = engine
        .load_cxf_with_receipt(&direct.bytes())
        .expect_err("conflicting declarations");
    let keys = refusal.diagnostics();
    assert!(
        keys.records()
            .iter()
            .any(|r| r.key().code() == "bound-mismatch"
                && r.key().subject() == &DiagnosticSubject::Opaque(raw.clone()))
    );
    let findings = validate_text(&source).unwrap().findings;
    assert_eq!(codes(&findings), [("bound-mismatch", "abs.y".into())]);
    assert_eq!(
        (findings[0].origin, findings[0].span),
        (Origin::Engine, Some(Location::new(8, 6)))
    );
}
