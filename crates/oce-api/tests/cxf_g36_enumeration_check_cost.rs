//! What the G36 enumeration check costs a read when one parameter node with a long value is
//! listed by many instances, in requested bytes and never in elapsed time (issue #799;
//! `TESTING.md`: cost is asserted with deterministic measures).
//!
//! A parameter typed by a G36 enumeration has its value judged before grounding, once for each
//! instance that lists it, and a refusal quotes the value as a visible excerpt. The check used
//! to quote the whole value for every listing, so a node with a
//! 64 KiB value listed by `N` instances built `N × 64 KiB` of messages, even once the read's
//! diagnostic list had ended at its 8 MiB and kept none of them. A refusal is now built only while
//! the list has room for it, so what the messages cost a read is held to the list's budget
//! whatever `N` is.
//!
//! The value is a string literal, which grounds once for the document (#749), so what is
//! measured is the check's own cost. The documents are the minimal loop with `N` more `Constant`
//! leaves that each list the node, a name their class does not declare: the facade refuses them,
//! so the reader (`import_cxf`, the facade's first step) is measured. Measured with
//! `allocation-counter`, whose counters are local to the measuring thread. The ceilings have
//! headroom over what was measured (in brackets, with what the same document cost before the
//! change).

use allocation_counter::{AllocationInfo, measure};
use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};

use crate::cxf_minted_array_cost::{MODEL, named_leaves};

/// The G36 enumeration the node is typed by.
const VENTILATION: &str = "Buildings.Controls.OBC.ASHRAE.G36.Types.VentilationStandard";

/// A CDL string literal of `bytes` bytes, quotes included: a value with no `.`, so the check
/// refuses it as a literal that is not fully qualified.
fn string_literal(bytes: usize) -> String {
    format!("\"{}\"", "x".repeat(bytes - 2))
}

/// The minimal loop with `leaves` more leaves, each listing the node `urn:g.e` typed by
/// [`VENTILATION`] whose value is the CDL text `text`.
fn listed_by(leaves: usize, text: &str) -> Vec<u8> {
    let node = format!(
        "{{ \"@id\": \"urn:g.e\", \"S231:isOfDataType\": {{ \"@id\": \
         \"http://example.org#{VENTILATION}\" }}, \"S231:value\": \"{}\" }}",
        text.replace('"', "\\\"")
    );
    named_leaves(
        leaves,
        |i| format!("urn:c{i}"),
        |_| vec!["urn:g.e".to_owned()],
        &[node],
    )
}

/// One read of `bytes`, measured: its diagnostics and what it requested.
fn refused(bytes: &[u8]) -> (Vec<Diagnostic>, AllocationInfo) {
    let _ = import_cxf(MODEL.as_bytes(), &ResolveOptions::default()).expect("the model reads");
    let mut result = None;
    let info = measure(|| result = Some(import_cxf(bytes, &ResolveOptions::default())));
    match result.expect("the read ran") {
        Err(CxfError::Validation { 0: diagnostics, .. }) => (diagnostics, info),
        Err(other) => panic!("not a validation refusal: {other}"),
        Ok(_) => panic!("the document read"),
    }
}

/// The refusal one listing raises for the value `text`, stated by hand.
fn refusal(text: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::UnknownEnumLiteral,
        format!("G36 enum literal `{text}` is not fully qualified"),
    )
    .with_subject("urn:g.e".to_owned())
}

#[test]
fn long_reference_indexes_minted_rows_without_copying_their_names() {
    // Only the order changes. The probe sees no array rows before the array,
    // and 2,048 distinct names with a 2 KiB prefix after it.
    let id = format!("urn:g.{}", "a".repeat(2048));
    let probe = format!(
        r#"{{"@id":"urn:g.e","S231:isOfDataType":{{"@id":"http://example.org#{VENTILATION}"}},"S231:value":"{}"}}"#,
        "x".repeat(1024)
    );
    let nodes = [
        crate::cxf_minted_array_cost::array(&id, &[2048], "[1]"),
        probe,
    ];
    let read = |first: bool| {
        let bytes = named_leaves(
            1,
            |_| "urn:c".into(),
            |_| {
                let mut refs = vec![id.clone(), "urn:g.e".into()];
                if first {
                    refs.reverse();
                }
                refs
            },
            &nodes,
        );
        let (diags, info) = refused(&bytes);
        assert_eq!(diags.len(), 2, "{diags:?}");
        assert!(diags.iter().any(|d| d.code == DiagCode::UnknownEnumLiteral));
        assert!(diags.iter().any(|d| d.code == DiagCode::GroundingFailed));
        info
    };
    let before = read(true);
    let after = read(false);
    // Measured 21 extra allocations and 343,964 bytes requested, down from
    // 2,069 allocations and 4,587,420 bytes when every row name was copied.
    assert!(
        after.count_total <= before.count_total + 128,
        "{before:?} vs {after:?}"
    );
    // Allow the two hash indexes, well below another 4 MiB of name storage.
    assert!(
        after.bytes_total <= before.bytes_total + 1024 * 1024,
        "{before:?} vs {after:?}"
    );
    assert!(
        after.bytes_max <= before.bytes_max + 1024 * 1024,
        "{before:?} vs {after:?}"
    );
}

#[test]
fn a_long_value_many_instances_list_costs_its_refusals_at_most_the_list_budget() {
    // The opening quote is part of the literal. Even the largest fan-out keeps every enum
    // refusal; grounding has its own, independent budget for the strings in parameter tables.
    let text = string_literal(64 * 1024);
    let expected = refusal(&format!("\"{}…", "x".repeat(60)));
    assert_eq!(expected.message.len() + "urn:g.e".len(), 113);
    let mut totals = Vec::new();
    for leaves in [256_u64, 512, 1_024] {
        let (diagnostics, info) = refused(&listed_by(leaves as usize, &text));
        let mut count = 0;
        for finding in diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::UnknownEnumLiteral)
        {
            assert_eq!(finding, &expected);
            count += 1;
        }
        assert_eq!(count, leaves);
        assert!(info.bytes_max <= 32 * 1024 * 1024, "{leaves}: {info:?}");
        totals.push(info.bytes_total);
    }
    // A further leaf costs well under the one copy of the value its refusal would quote.
    let per_leaf = (totals[2] - totals[0]) / (1_024 - 256);
    assert!(
        per_leaf <= 32 * 1024,
        "{per_leaf} bytes a further leaf: {totals:?}"
    );
    assert!(totals[1] - totals[0] <= 256 * 32 * 1024, "{totals:?}");
}

#[test]
fn every_listing_raises_the_same_refusal_while_the_list_has_room() {
    // Short values: each of 64 listings raises its refusal, naming the node, for a literal that
    // is not fully qualified and for one that is no member of the declared enumeration.
    let text = string_literal(16);
    let (diagnostics, _) = refused(&listed_by(64, &text));
    assert_eq!(
        diagnostics.iter().filter(|d| **d == refusal(&text)).count(),
        64,
        "{diagnostics:?}"
    );
    let unknown = format!("{VENTILATION}.notAMember");
    let (diagnostics, _) = refused(&listed_by(64, &unknown));
    let expected = Diagnostic::error(
        DiagCode::UnknownEnumLiteral,
        format!("unknown G36 enum literal `{unknown}`"),
    )
    .with_subject("urn:g.e".to_owned());
    assert_eq!(
        diagnostics.iter().filter(|d| **d == expected).count(),
        64,
        "{diagnostics:?}"
    );
}

/// One leaf lists a typed probe before the filler and `further` times after it. The filler
/// grounds successfully, but each listing raises a 113-byte enum finding.
fn listed_with_typed(further: usize, type_iri: Option<&str>) -> Vec<u8> {
    let text = string_literal(65);
    let long = format!(
        "{{ \"@id\": \"urn:g.e\", \"S231:isOfDataType\": {{ \"@id\": \
         \"http://example.org#{VENTILATION}\" }}, \"S231:value\": \"{}\" }}",
        text.replace('"', "\\\"")
    );
    let typed = match type_iri {
        Some(iri) => format!(
            "{{ \"@id\": \"urn:g.t\", \"S231:isOfDataType\": {{ \"@id\": \"{iri}\" }}, \
             \"S231:value\": 1.0 }}"
        ),
        None => "{ \"@id\": \"urn:g.t\", \"S231:value\": 1.0 }".to_owned(),
    };
    named_leaves(
        1,
        |i| format!("urn:c{i}"),
        |_| {
            let mut refs = vec!["urn:g.t".to_owned()];
            refs.extend(std::iter::repeat_n(
                "urn:g.e".to_owned(),
                (8 << 20) / 113 + 1,
            ));
            refs.extend(std::iter::repeat_n("urn:g.t".to_owned(), further));
            refs
        },
        &[long, typed],
    )
}

#[test]
fn a_typing_iri_refusal_is_built_only_while_the_list_has_room() {
    // Compare identical lists with and without the unknown enumeration on the probe. Its first
    // finding is visible; the probes after the closing error must cost less than one message each.
    let unknown = "http://example.org#Buildings.Controls.OBC.CDL.Types.ZeroTim";
    let mut added = Vec::new();
    let mut message_bytes = 0;
    for further in [256, 512] {
        let (diagnostics, typed) = refused(&listed_with_typed(further, Some(unknown)));
        message_bytes = diagnostics
            .iter()
            .find(|d| d.subject.as_deref() == Some("urn:g.t"))
            .expect("the typed node is refused")
            .message
            .len() as u64;
        let (control, untyped) = refused(&listed_with_typed(further, None));
        for findings in [&diagnostics, &control] {
            let last = findings.last().expect("a closing error");
            assert_eq!(last.code, DiagCode::ResourceLimitExceeded);
            assert!(
                last.message
                    .contains("the first of them `unknown-enum-literal` on `urn:g.e`")
            );
        }
        added.push(i128::from(typed.bytes_total) - i128::from(untyped.bytes_total));
    }
    let per_leaf = (added[1] - added[0]).unsigned_abs() / 256;
    assert!(
        per_leaf < u128::from(message_bytes),
        "{per_leaf} bytes a further listing: {added:?}"
    );
}
