//! Full facade rejection vectors for conflicting claims on inactive ports at nested boundaries.

use super::CompositeRejection;
use oce_diag::DiagCode;

const MULTIPLE: &str = "connector referenced by multiple instance ports";
const PORT_CONFLICT: &[(DiagCode, Option<&str>, &str)] = &[(
    DiagCode::MalformedDocument,
    Some("http://example.org#p.p"),
    MULTIPLE,
)];
const DUAL_ROOT: &[(DiagCode, Option<&str>, &str)] = &[(
    DiagCode::DirectionMismatch,
    Some("http://example.org#p.p"),
    "inactive conditional port is declared both an input and an output, so a connection to it has no direction",
)];

pub(super) const REJECTIONS: &[CompositeRejection] = &[
    (
        "root_shares_disabled_nested_input.jsonld",
        None,
        PORT_CONFLICT,
    ),
    (
        "conditional_nested_output_shared_with_leaf.jsonld",
        None,
        &[(
            DiagCode::MalformedDocument,
            Some("http://example.org#p.sub.p"),
            MULTIPLE,
        )],
    ),
    (
        "root_shares_disabled_nested_output.jsonld",
        None,
        PORT_CONFLICT,
    ),
    (
        "disabled_nested_output_dual_boundary_driver.jsonld",
        None,
        &[(
            DiagCode::MalformedDocument,
            Some("http://example.org#p.outer.inner.p"),
            MULTIPLE,
        )],
    ),
    (
        "nested_input_dual_port_pruned_by_lister.jsonld",
        None,
        PORT_CONFLICT,
    ),
    (
        "nested_input_dual_port_with_guard.jsonld",
        None,
        PORT_CONFLICT,
    ),
    ("root_dual_port_claimed_by_leaf.jsonld", None, DUAL_ROOT),
    (
        "root_dual_port_claimed_by_nested_composite.jsonld",
        None,
        DUAL_ROOT,
    ),
    (
        "root_dual_port_to_disabled_nested_input.jsonld",
        None,
        PORT_CONFLICT,
    ),
];
