//! What a refusal list of malformed property keys costs a load, in requested bytes and
//! allocations and never in elapsed time (issue #830: a key with an empty prefix or whitespace
//! inside it).
//!
//! Each case is one more route of `cxf_diagnostic_list_cost.rs`: a diagnostic per key of a node,
//! about the node's long `@id`. They are held to that module's bounds by its own check: a peak of
//! the list's budget and a fixed multiple of the document. Every finding fits with an excerpt
//! of the owner; a further key costs a fixed amount, never the full `@id` again.

use oce_diag::DiagCode;

use crate::cxf_diagnostic_list_cost::{
    Prefix, Route, assert_routes_hold, every_item, list, with_long_node,
};

const ROUTES: &[Route] = &[
    Route {
        name: "a modeled key with an empty prefix",
        prefix: Prefix::Property,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            with_long_node(
                "",
                id,
                &list(items, |i| format!("\"{}\": 0", empty_prefixed(i))),
            )
        },
        raised: every_item,
    },
    Route {
        name: "a modeled key with whitespace inside it",
        prefix: Prefix::Property,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let keys = list(items, |i| {
                let (before, after) = (i / 40, i % 40 + 1);
                format!("\"S231{}:{}min\": 0", " ".repeat(before), " ".repeat(after))
            });
            with_long_node("", id, &keys)
        },
        raised: every_item,
    },
];

/// The `i`th of the distinct keys `:conditionalExpression` with its letters in other cases: an
/// empty prefix before a modeled name, which is refused in any letter case.
fn empty_prefixed(i: usize) -> String {
    let name = "conditionalExpression";
    let cased: String = name
        .chars()
        .enumerate()
        .map(|(bit, c)| {
            if i >> bit & 1 == 1 {
                c.to_ascii_uppercase()
            } else {
                c
            }
        })
        .collect();
    format!(":{cased}")
}

#[test]
fn malformed_keys_fit_as_excerpts_without_copying_the_full_owner_per_item() {
    // The bounds of `cxf_diagnostic_list_cost.rs`'s routes. A key with whitespace inside is
    // copied once without it, a copy no longer than the key.
    assert_routes_hold(ROUTES, 4_096, 32, true);
}
