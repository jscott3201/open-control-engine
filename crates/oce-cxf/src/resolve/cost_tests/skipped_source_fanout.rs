//! The work of a long connection source fanned out to many targets (GitHub issue #479).
//!
//! Resolve Step 9 once classified both ends of every edge by string content, so one long source
//! shared by a whole fan-out cost fan-out × source length: a 1 MiB derivation-skipped synthesized
//! source fanned out to 65,535 targets read 64 GiB, about a minute of release CPU, before it was
//! refused with ordinary diagnostics. Step 9 now interns each distinct endpoint once, so these
//! documents resolve in work linear in their size, which the bounds of [`super`] hold it to.

use super::derived_output_documents::{FanoutTarget, derived_output_document, node_mut};
use super::*;

/// The steps of a fan-out at the target limit, for any target role and any padding. The most
/// measured is 39.0 an item, for a leaf input.
const AT_LIMIT_STEPS: StepsPerItem = StepsPerItem(45);

/// The examined-target limit of the composite boundary traversal.
const TARGET_LIMIT: usize = 65_536;

/// A derivation-skipped synthesized source whose owner IRI carries `padding` bytes, re-anchored
/// onto `fanout` copies of one target of `target_kind`. Returns the document and the source IRI.
fn skipped_source_fanout(
    target_kind: FanoutTarget,
    padding: usize,
    fanout: usize,
) -> (Value, String) {
    let mut document = derived_output_document(false, false);
    let owner = format!("http://example.org#{}.con", "x".repeat(padding));
    let parameter = format!("{owner}.k");
    let output = format!("{owner}.y");
    node_mut(&mut document, ".sub")["S231:containsBlock"] = json!({ "@id": owner });
    node_mut(&mut document, ".sub.con.k")["@id"] = json!(parameter);
    let instance = node_mut(&mut document, ".sub.con");
    instance["@id"] = json!(owner);
    // Listing the output twice makes the derivation refuse the instance, so its output is a
    // node-less source no connector answers for and whose bytes no budget charges.
    instance["S231:hasInstance"] = json!([
        { "@id": parameter },
        { "@id": output },
        { "@id": output }
    ]);
    let target = match target_kind {
        FanoutTarget::LeafInput => "http://example.org#derived_output.post.u",
        FanoutTarget::BoundaryInput => {
            node_mut(&mut document, "#derived_output")["S231:hasInput"] =
                json!({ "@id": "http://example.org#derived_output.u" });
            push_node(
                &mut document,
                json!({
                    "@id": "http://example.org#derived_output.u",
                    "@type": "S231:RealInput",
                    "S231:isOfDataType": { "@id": "S231:Real" }
                }),
            );
            "http://example.org#derived_output.u"
        }
        FanoutTarget::BoundaryOutput => {
            node_mut(&mut document, "#derived_output")["S231:hasOutput"] =
                json!({ "@id": "http://example.org#derived_output.y" });
            push_node(
                &mut document,
                json!({
                    "@id": "http://example.org#derived_output.y",
                    "@type": "S231:RealOutput",
                    "S231:isOfDataType": { "@id": "S231:Real" }
                }),
            );
            "http://example.org#derived_output.y"
        }
    };
    let mut targets = vec![json!({ "@id": output })];
    targets.extend(std::iter::repeat_n(json!({ "@id": target }), fanout));
    node_mut(&mut document, ".sub.y")["S231:isConnectedTo"] = Value::Array(targets);
    (document, output)
}

fn push_node(document: &mut Value, node: Value) {
    document["@graph"]
        .as_array_mut()
        .expect("@graph")
        .push(node);
}

/// The refusal of `document`, and what its import cost.
fn refusal(
    document: &Value,
    walks: Walks,
    steps: StepsPerItem,
    label: &str,
) -> (Vec<Diagnostic>, Cost) {
    let bytes = serde_json::to_vec(document).expect("serialize");
    counted_refusal(&bytes, walks, steps, label)
}

fn missing_message(target_kind: FanoutTarget) -> &'static str {
    match target_kind {
        FanoutTarget::LeafInput => "connection source not found",
        FanoutTarget::BoundaryInput => "boundary-input target not found",
        FanoutTarget::BoundaryOutput => "boundary-output source not found",
    }
}

fn kind_name(target_kind: FanoutTarget) -> &'static str {
    match target_kind {
        FanoutTarget::LeafInput => "leaf input",
        FanoutTarget::BoundaryInput => "boundary input",
        FanoutTarget::BoundaryOutput => "boundary output",
    }
}

/// Assert the at-limit verdict: the long source is reported once, as an ordinary unresolved
/// endpoint sharing one subject allocation, and nothing trips a resource bound.
fn assert_reported_once(target_kind: FanoutTarget, source: &str, diagnostics: &[Diagnostic]) {
    let label = kind_name(target_kind);
    let missing = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == DiagCode::UnresolvedReference
                && diagnostic.message == missing_message(target_kind)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        missing.len(),
        1,
        "{label}: {} diagnostics",
        diagnostics.len()
    );
    assert_eq!(
        missing[0].subject.as_deref(),
        Some(oce_diag::quoted_identifier(source).as_str()),
        "{label}"
    );
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::MalformedDocument),
        "{label}: an at-limit fan-out must not trip a resource bound"
    );
}

/// A 1 MiB skipped source fanned out to the examined-target limit resolves to its ordinary
/// diagnostics in work linear in the document, for every target role. Its place is asked for
/// twice an edge, once to orient the edge and once to lower it.
#[test]
fn mebibyte_skipped_source_at_the_target_limit_resolves_in_linear_work() {
    for target_kind in ROLES {
        assert_linear(LONG_FANOUTS.map(|(padding, fanout)| {
            let (document, source) = skipped_source_fanout(target_kind, padding, fanout);
            let walks = Walks::new(fanout, 2);
            let (diagnostics, cost) =
                refusal(&document, walks, AT_LIMIT_STEPS, kind_name(target_kind));
            assert_reported_once(target_kind, &source, &diagnostics);
            cost
        }));
    }
}

const ROLES: [FanoutTarget; 3] = [
    FanoutTarget::LeafInput,
    FanoutTarget::BoundaryInput,
    FanoutTarget::BoundaryOutput,
];

fn over_limit() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "composite boundary resolution exceeds the supported target examination count \
             ({TARGET_LIMIT})"
        ),
    )
}

/// A 1 MiB skipped source fanned out one past the examined-target limit is refused by the
/// target-count bound, for every target role, in work linear in the document: the edges are
/// oriented and the lowering stops at the limit. The source bytes are never charged, so the
/// verdict is the one a short source gets.
#[test]
fn mebibyte_skipped_source_past_the_target_limit_is_refused_in_linear_work() {
    for target_kind in ROLES {
        let label = kind_name(target_kind);
        let (document, _) = skipped_source_fanout(target_kind, 1 << 20, TARGET_LIMIT);
        // The most measured is 21.0 steps an item.
        let (diagnostics, _) = refusal(
            &document,
            Walks::new(TARGET_LIMIT, 1),
            StepsPerItem(25),
            label,
        );
        assert!(
            diagnostics.contains(&over_limit()),
            "{label}: {} diagnostics, none the target-count refusal",
            diagnostics.len()
        );
    }
}

/// A one-byte-padded skipped source at the examined-target limit keeps the ordinary verdict of the
/// 1 MiB one, and one padded with 4 KiB, longer than any excerpt of it, visits exactly what it
/// does: the length of an IRI adds bytes to the work and no step. (Past the limit only the 1 MiB
/// source is swept: the over-limit refusal comes from the lowering target budget, which never
/// charges the source.)
#[test]
fn short_skipped_source_keeps_the_at_limit_verdict_and_visits_what_a_long_one_does() {
    for target_kind in ROLES {
        let fanout = TARGET_LIMIT - 1;
        let [short, long] = [1, 4096].map(|padding| {
            let (document, source) = skipped_source_fanout(target_kind, padding, fanout);
            let walks = Walks::new(fanout, 2);
            let (diagnostics, cost) =
                refusal(&document, walks, AT_LIMIT_STEPS, kind_name(target_kind));
            assert_reported_once(target_kind, &source, &diagnostics);
            cost.counts
        });
        assert_eq!((short.steps, short.walks), (long.steps, long.walks));
    }
}

/// Resolving one fan-out document twice in one process yields identical diagnostic vectors, for
/// every target role: endpoint ids and the source memo never leak into the output.
#[test]
fn repeated_fanout_import_reports_identical_diagnostics() {
    for target_kind in ROLES {
        let label = kind_name(target_kind);
        let (document, _) = skipped_source_fanout(target_kind, 64, 16);
        // The most measured is 17.2 steps an item.
        let [first, second] =
            [(); 2].map(|()| refusal(&document, Walks::new(16, 2), StepsPerItem(20), label).0);
        assert!(!first.is_empty(), "{label}");
        assert_eq!(
            first, second,
            "{label}: repeated import changed the diagnostics"
        );
    }
}
