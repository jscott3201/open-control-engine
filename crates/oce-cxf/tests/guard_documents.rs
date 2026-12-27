//! The composite the conditional-guard tests share (`conditional_guard_expressions`,
//! `conditional_guard_literals`, `equality_operand_kinds`): a root `Guarded` declaring Boolean, Integer, Real, String and
//! enumeration parameters, an unconditional constant `blk` driving the root output, and a
//! constant `cond` conditional on the guard under test, with helpers that read the importer's
//! decision on `cond` or its refusal.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as JsonValue, json};

pub(crate) const MODEL: &str = "http://example.org#Guarded";
pub(crate) const CDL_TYPES: &str = "Buildings.Controls.OBC.CDL.Types";
pub(crate) const G36_TYPES: &str = "Buildings.Controls.OBC.ASHRAE.G36.Types";

/// What the importer decided about `cond`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// `cond` is in the model.
    Kept,
    /// `cond` was removed.
    Pruned,
}

/// The root's declarations written as JSON literals, whose grounding spends no work: Booleans
/// `a` (true) and `b` (false), Integer `n` (2) and Real `x` (1.5).
pub(crate) fn literal_declarations() -> Vec<(&'static str, String, JsonValue)> {
    vec![
        ("a", "S231:Boolean".to_owned(), json!(true)),
        ("b", "S231:Boolean".to_owned(), json!(false)),
        ("n", "S231:Integer".to_owned(), json!(2)),
        ("x", "S231:Real".to_owned(), json!(1.5)),
    ]
}

/// The root's declarations every case reads: [`literal_declarations`], String `s` (`ab!`), and
/// enumerations `ctl` (SimpleController.PI), `ctl2` (SimpleController.PI), `heat` (G36
/// HeatingCoil.WaterBased) and `cool` (G36 CoolingCoil.WaterBased).
pub(crate) fn declarations() -> Vec<(&'static str, String, JsonValue)> {
    let enumeration = |class: &str, literal: &str| {
        (
            format!("http://example.org#{class}"),
            json!(format!("{class}.{literal}")),
        )
    };
    let (ctl_type, ctl) = enumeration(&format!("{CDL_TYPES}.SimpleController"), "PI");
    let (heat_type, heat) = enumeration(&format!("{G36_TYPES}.HeatingCoil"), "WaterBased");
    let (cool_type, cool) = enumeration(&format!("{G36_TYPES}.CoolingCoil"), "WaterBased");
    let mut declared = literal_declarations();
    declared.extend([
        ("s", "S231:String".to_owned(), json!("\"ab!\"")),
        ("ctl", ctl_type.clone(), ctl.clone()),
        ("ctl2", ctl_type, ctl),
        ("heat", heat_type, heat),
        ("cool", cool_type, cool),
    ]);
    declared
}

/// The root `Guarded` declaring [`declarations`], an unconditional constant `blk` driving the
/// root output, and a constant `cond` conditional on `guard`.
pub(crate) fn guarded(guard: &str) -> JsonValue {
    guarded_over(declarations(), guard)
}

/// [`guarded`] over the root declarations `declared`.
pub(crate) fn guarded_over(
    declared: Vec<(&'static str, String, JsonValue)>,
    guard: &str,
) -> JsonValue {
    let mut graph = vec![json!({
        "@id": MODEL,
        "@type": "S231:Block",
        "S231:hasParameter": declared
            .iter()
            .map(|(name, ..)| json!({ "@id": format!("{MODEL}.{name}") }))
            .collect::<Vec<_>>(),
        "S231:containsBlock": [
            { "@id": format!("{MODEL}.blk") },
            { "@id": format!("{MODEL}.cond") }
        ],
        "S231:hasOutput": { "@id": format!("{MODEL}.out") }
    })];
    for (name, datatype, value) in declared {
        graph.push(json!({
            "@id": format!("{MODEL}.{name}"),
            "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": datatype },
            "S231:value": value
        }));
    }
    for name in ["blk", "cond"] {
        let mut block = json!({
            "@id": format!("{MODEL}.{name}"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasParameter": { "@id": format!("{MODEL}.{name}.k") },
            "S231:hasOutput": { "@id": format!("{MODEL}.{name}.y") }
        });
        let mut output = json!({
            "@id": format!("{MODEL}.{name}.y"),
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" }
        });
        if name == "cond" {
            block["S231:isConditionalComponent"] = json!(true);
            block["S231:conditionalExpression"] = json!(guard);
        } else {
            output["S231:isConnectedTo"] = json!({ "@id": format!("{MODEL}.out") });
        }
        graph.push(block);
        graph.push(json!({ "@id": format!("{MODEL}.{name}.k"), "S231:value": 1.0 }));
        graph.push(output);
    }
    graph.push(json!({
        "@id": format!("{MODEL}.out"),
        "@type": "S231:RealOutput",
        "S231:isOfDataType": { "@id": "S231:Real" }
    }));
    json!({ "@context": { "S231": "http://data.ashrae.org/S231#" }, "@graph": graph })
}

pub(crate) fn import(doc: &JsonValue) -> Result<oce_model::ModelGraph, CxfError> {
    let bytes = serde_json::to_vec(doc).expect("serialize fixture");
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, report)| {
        assert!(report.is_empty(), "no warning: {:?}", report.diagnostics);
        graph
    })
}

/// The guard's decision, panicking with the diagnostics on a refusal.
pub(crate) fn decided(guard: &str) -> Decision {
    match import(&guarded(guard)) {
        Ok(graph) if graph.blocks.len() == 2 => Decision::Kept,
        Ok(graph) if graph.blocks.len() == 1 => Decision::Pruned,
        Ok(graph) => panic!("{guard}: {} blocks", graph.blocks.len()),
        Err(error) => panic!("{guard}: refused {error:?}"),
    }
}

/// The guard's refusal, every diagnostic on `cond`, panicking when it is decided.
pub(crate) fn refused(guard: &str) -> Vec<Diagnostic> {
    match import(&guarded(guard)) {
        Err(CxfError::Validation { 0: diagnostics, .. }) => {
            let cond = format!("{MODEL}.cond");
            for diagnostic in &diagnostics {
                assert_eq!(
                    diagnostic.subject.as_deref(),
                    Some(cond.as_str()),
                    "{guard}: {diagnostic:?}"
                );
            }
            diagnostics
        }
        other => panic!("{guard}: expected a refusal, got {other:?}"),
    }
}

/// The refusal's codes and messages, in order.
pub(crate) fn refusal(guard: &str) -> Vec<(DiagCode, String)> {
    refused(guard)
        .into_iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message))
        .collect()
}

/// The evaluator's refusal of `left <op> right` for operand kinds it does not compare (issue
/// #1186), as it reads after a guard's or a binding's own prefix. `op` is `==` or `<>`.
pub(crate) fn equality_reason(op: &str, left: &str, right: &str) -> String {
    format!(
        "`{op}` between {left} and {right} is not a CDL parameter expression: `==` and `<>` \
         compare two Integers, or two values of one enumeration type"
    )
}

/// The one finding a guard comparing a `left` with a `right` by `op` is refused with.
pub(crate) fn equality_refusal(op: &str, left: &str, right: &str) -> Vec<(DiagCode, String)> {
    vec![(
        DiagCode::ConditionalGuardUnsupported,
        format!(
            "conditional guard failed to evaluate: {}",
            equality_reason(op, left, right)
        ),
    )]
}

/// Assert each guard decides as expected, and its negation the other way.
pub(crate) fn assert_decisions(cases: &[(&str, Decision)]) {
    for (guard, expected) in cases {
        assert_eq!(decided(guard), *expected, "{guard}");
        let opposite = match expected {
            Decision::Kept => Decision::Pruned,
            Decision::Pruned => Decision::Kept,
        };
        assert_eq!(
            decided(&format!("not ({guard})")),
            opposite,
            "not ({guard})"
        );
    }
}
