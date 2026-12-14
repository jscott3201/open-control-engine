//! Each refusal the enumeration check raises names the parameter node and says exactly what it
//! said when every refusal was built before it was raised (issue #799): one case for each way a
//! G36 enumeration's value is refused and each way a typing IRI is.

use crate::resolve::ResolverDiagnostics;
use oce_diag::{DiagCode, Diagnostic};
use oce_expr::{EvalResult, Scope};
use oce_model::{EnumClassId, Value};

use super::validate_enumeration_parameter_value;
use crate::dto::{CxfValue, Node};

/// The G36 enumeration the G36 cases declare.
const VENTILATION: &str = "Buildings.Controls.OBC.ASHRAE.G36.Types.VentilationStandard";

/// A scope where the name `other` holds a `CoolingCoil` value and nothing else is bound.
struct OneName;

impl Scope for OneName {
    fn lookup(&self, name: &str) -> Option<&EvalResult> {
        static COOLING_COIL: EvalResult = EvalResult::Scalar(Value::Enum {
            class: EnumClassId::G36_COOLING_COIL,
            ordinal: 1,
        });
        (name == "other").then_some(&COOLING_COIL)
    }
}

/// What the check raises for the node `urn:g.e` typed by `type_iri` whose value is `value`.
fn raised(type_iri: &str, value: CxfValue) -> Vec<Diagnostic> {
    let node: Node = serde_json::from_value(serde_json::json!({
        "@id": "urn:g.e",
        "S231:isOfDataType": { "@id": type_iri },
    }))
    .expect("a node");
    let mut diags = ResolverDiagnostics::new();
    validate_enumeration_parameter_value(
        &node,
        &value,
        &OneName,
        &mut Default::default(),
        &mut Default::default(),
        |_, _| None,
        &mut diags,
    );
    let (listed, closing) = diags.into_list().0.into_parts();
    assert!(closing.is_none());
    listed
}

#[test]
fn shared_reference_is_prepared_once_but_looks_up_each_owners_binding() {
    use crate::scope_chain::{ParamScope, ScopeFrame};
    use crate::sibling_bindings::SiblingBindings;
    let node: Node = serde_json::from_value(serde_json::json!({
        "@id":"urn:g.e", "S231:isOfDataType":{"@id":VENTILATION}
    }))
    .unwrap();
    for name in ["mode".to_owned(), "mode".repeat(16384)] {
        let value = expr(&name);
        let mut names = super::Names::default();
        let enclosing = ScopeFrame::root();
        // Two independent passes over the same shared declaration.
        for _ in 0..2 {
            let mut cache = super::Preparations::default();
            for class in [
                EnumClassId::G36_VENTILATION_STANDARD,
                EnumClassId::G36_COOLING_COIL,
                EnumClassId::G36_VENTILATION_STANDARD,
            ] {
                let mut table = SiblingBindings::default();
                table.push(name.as_str().into(), Value::Enum { class, ordinal: 1 });
                let scope = ParamScope::with_enclosing(&enclosing, &table);
                let mut classes = super::SiblingClasses::default();
                let mut diags = ResolverDiagnostics::new();
                oce_expr::with_eval_budget(0, || {
                    validate_enumeration_parameter_value(
                        &node,
                        &value,
                        &scope,
                        &mut cache,
                        &mut names,
                        |names, key| classes.lookup(names, key, &table),
                        &mut diags,
                    )
                });
                let (listed, _) = diags.into_list().0.into_parts();
                if class == EnumClassId::G36_VENTILATION_STANDARD {
                    assert!(listed.is_empty(), "{listed:?}");
                } else {
                    assert_eq!(listed.len(), 1);
                    assert_eq!(listed[0].code, DiagCode::TypeMismatch);
                }
            }
            assert_eq!(cache.count, 1);
        }
    }
}

#[test]
fn later_non_enum_sibling_shadows_the_indexed_enum_at_both_widths() {
    use crate::scope_chain::{ParamScope, ScopeFrame};
    use crate::sibling_bindings::SiblingBindings;
    let node: Node = serde_json::from_value(serde_json::json!({
        "@id":"urn:g.e", "S231:isOfDataType":{"@id":VENTILATION}
    }))
    .unwrap();
    for name in ["mode".to_owned(), "mode".repeat(256)] {
        let value = expr(&name);
        let mut table = SiblingBindings::default();
        let mut names = super::Names::default();
        let mut classes = super::SiblingClasses::default();
        let mut cache = super::Preparations::default();
        let mut diags = ResolverDiagnostics::new();
        for (expected, binding) in [
            Value::Enum {
                class: EnumClassId::G36_VENTILATION_STANDARD,
                ordinal: 1,
            },
            Value::Integer(1),
        ]
        .into_iter()
        .enumerate()
        {
            table.push(name.as_str().into(), binding);
            validate_enumeration_parameter_value(
                &node,
                &value,
                &ParamScope::with_enclosing(&ScopeFrame::root(), &table),
                &mut cache,
                &mut names,
                |names, key| classes.lookup(names, key, &table),
                &mut diags,
            );
            assert_eq!(diags.len(), expected);
        }
        assert_eq!(diags[0].code, DiagCode::UnknownEnumLiteral);
        assert_eq!(cache.count, 1);
    }
}

#[test]
fn shared_qualified_text_is_classified_once_without_spending_parse_fuel() {
    let node: Node = serde_json::from_value(serde_json::json!({
        "@id":"urn:g.e", "S231:isOfDataType":{"@id":VENTILATION}
    }))
    .unwrap();
    for suffix in ["", " "] {
        let value = expr(&format!("{VENTILATION}.{}{suffix}", "x".repeat(65536)));
        let mut cache = super::Preparations::default();
        let mut names = super::Names::default();
        let mut diags = ResolverDiagnostics::new();
        oce_expr::with_eval_budget(13, || {
            for _ in 0..64 {
                validate_enumeration_parameter_value(
                    &node,
                    &value,
                    &OneName,
                    &mut cache,
                    &mut names,
                    |_, _| panic!("qualified text is not a reference"),
                    &mut diags,
                );
            }
            assert_eq!(oce_expr::eval_fuel_remaining(), Some(13));
        });
        assert_eq!(cache.count, 1);
        let (listed, _) = diags.into_list().0.into_parts();
        assert_eq!(listed.len(), 64);
        assert!(listed.iter().all(|d| d.code == DiagCode::UnknownEnumLiteral
            && d.message.contains(&"x".repeat(100)) == suffix.is_empty()));
    }
}

/// The one refusal `code` with `message` on the node `urn:g.e`, stated by hand.
fn on_the_node(code: DiagCode, message: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::error(code, message).with_subject("urn:g.e".to_owned())]
}

/// A G36 value written as the expression `text`.
fn expr(text: &str) -> CxfValue {
    CxfValue::Expr(text.to_owned())
}

#[test]
fn a_qualified_enum_reference_keeps_the_member_after_byte_sixty_four() {
    let reference = format!("{VENTILATION}.notAMember");
    assert_eq!(reference.len(), 70);
    assert_eq!(
        raised(
            &format!("http://example.org#{VENTILATION}"),
            expr(&reference)
        ),
        on_the_node(
            DiagCode::UnknownEnumLiteral,
            &format!("unknown G36 enum literal `{reference}`"),
        )
    );
}

#[test]
fn every_g36_value_refusal_names_the_node_and_says_exactly_what_it_said() {
    let declared = format!("http://example.org#{VENTILATION}");
    let t = declared.as_str();
    let cases: Vec<(CxfValue, DiagCode, String)> = vec![
        (
            CxfValue::Int(1),
            DiagCode::EnumIntegerStandin,
            "G36 enum parameters require canonical enum literals, not numeric stand-ins".into(),
        ),
        (
            CxfValue::Bool(true),
            DiagCode::UnknownEnumLiteral,
            "G36 enum parameter value is not a canonical enum literal".into(),
        ),
        (
            expr("Buildings.Controls.OBC.ASHRAE.G36.Types.DemandLimitLevels.cooling0"),
            DiagCode::EnumIntegerStandin,
            "G36 integer constants cannot stand in for enum literals".into(),
        ),
        (
            expr("other"),
            DiagCode::TypeMismatch,
            format!("G36 enum parameter reference `other` does not match declared type `{t}`"),
        ),
        (
            expr("nothing"),
            DiagCode::UnknownEnumLiteral,
            "G36 enum literal `nothing` is not fully qualified".into(),
        ),
        (
            expr(&"a".repeat(90)),
            DiagCode::UnknownEnumLiteral,
            format!(
                "G36 enum literal `{}…` is not fully qualified",
                "a".repeat(61)
            ),
        ),
        (
            expr("Foo.Bar.baz"),
            DiagCode::TypeMismatch,
            format!("`Foo.Bar.baz` is not a literal of `{t}`"),
        ),
        (
            expr("Buildings.Controls.OBC.ASHRAE.G36.Types.Nope.x"),
            DiagCode::UnknownEnumType,
            format!("`Buildings.Controls.OBC.ASHRAE.G36.Types.Nope.x` is not a literal of `{t}`"),
        ),
        (
            expr("Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil.DXCoil"),
            DiagCode::TypeMismatch,
            format!(
                "G36 enum literal `Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil.DXCoil` \
                 does not match declared type `{t}`"
            ),
        ),
        (
            expr(&format!("{VENTILATION}.nope")),
            DiagCode::UnknownEnumLiteral,
            format!("unknown G36 enum literal `{VENTILATION}.nope`"),
        ),
    ];
    for (value, code, message) in cases {
        assert_eq!(
            raised(t, value.clone()),
            on_the_node(code, &message),
            "{value:?}"
        );
    }
    // A member of the declared enumeration, and a bare name holding one, raise nothing.
    assert!(raised(t, expr(&format!("{VENTILATION}.ASHRAE62_1"))).is_empty());
}

#[test]
fn every_typing_iri_refusal_names_the_node_and_says_exactly_what_it_said() {
    assert_eq!(
        raised("http://example.org#ZeroTime", CxfValue::Int(1)),
        on_the_node(
            DiagCode::UnknownEnumType,
            "enumeration `ZeroTime` is not written under its canonical class path; write \
             `Buildings.Controls.OBC.CDL.Types.ZeroTime`"
        )
    );
    let unknown_cdl = raised(
        "http://example.org#Buildings.Controls.OBC.CDL.Types.ZeroTim",
        CxfValue::Int(1),
    );
    assert_eq!(
        unknown_cdl,
        on_the_node(
            DiagCode::UnknownEnumType,
            "unknown CDL enumeration type `Buildings.Controls.OBC.CDL.Types.ZeroTim`; the CDL \
             enumerations are Buildings.Controls.OBC.CDL.Types.SimpleController, \
             Buildings.Controls.OBC.CDL.Types.Smoothness, \
             Buildings.Controls.OBC.CDL.Types.Extrapolation, \
             Buildings.Controls.OBC.CDL.Types.ZeroTime"
        )
    );
    assert_eq!(
        raised(
            "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.Nope",
            CxfValue::Int(1)
        ),
        on_the_node(
            DiagCode::UnknownEnumType,
            "unknown G36 enum type \
             `http://example.org#Buildings.Controls.OBC.ASHRAE.G36.Types.Nope`"
        )
    );
    // A canonical CDL enumeration and an untyped scalar raise nothing here.
    assert!(
        raised(
            "http://example.org#Buildings.Controls.OBC.CDL.Types.ZeroTime",
            CxfValue::Int(1)
        )
        .is_empty()
    );
    assert!(raised("S231:Real", CxfValue::Int(1)).is_empty());
}
