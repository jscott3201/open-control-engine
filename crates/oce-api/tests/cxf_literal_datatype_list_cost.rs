//! What a refusal list of typed literals with a relative datatype costs a load, in requested bytes
//! and allocations and never in elapsed time (issue #612).
//!
//! The case is one more route of `cxf_diagnostic_list_cost.rs`: a diagnostic per element of a
//! node's array value, about the node's long `@id`. It is held to that module's bounds by its own
//! check: a peak of the list's budget and a fixed multiple of the document, a fixed cost a further
//! element past the list's end, never the `@id` again, and every finding listed or counted.

use oce_diag::DiagCode;

use crate::cxf_diagnostic_list_cost::{
    Route, assert_routes_hold, every_item, list, with_long_node,
};

const ROUTES: &[Route] = &[Route {
    name: "a typed literal with a relative datatype",
    code: DiagCode::RelativeIri,
    document: |id, items| {
        let values = list(items, |_| {
            "{ \"@value\": \"1.0\", \"@type\": \"double\" }".to_owned()
        });
        with_long_node("", id, &format!("\"S231:value\": [ {values} ]"))
    },
    raised: every_item,
}];

#[test]
fn a_relative_datatype_list_is_bounded_and_builds_nothing_once_it_has_ended() {
    // The bounds of `cxf_diagnostic_list_cost.rs`'s routes.
    assert_routes_hold(ROUTES, 4_096, 24);
}
