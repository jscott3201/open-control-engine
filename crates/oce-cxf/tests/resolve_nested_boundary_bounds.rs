//! The `min`, `max` and `nominal` on a nested composite's own boundary ports are read (issue
//! #651; owner ruling of 2026-11-28, after the review of GitHub #822).
//!
//! Rule 6 erases a nested composite's boundary ports, and nothing used to read what their nodes
//! declare: `sub.u` loaded with a `min` of `"notANumber"`, and with `min 0` against `min 5` on
//! the port behind it. Two rules now hold, beside those of `resolve_nested_boundary_terms.rs`:
//!
//! - a `min`, `max` or `nominal` on such a port is held to its shape exactly as on a block port:
//!   the same code and message, on a Real, an Integer and a Boolean port;
//! - a `min` or a `max` such a port declares must equal the one every connector it is connected
//!   with declares (OBC §7.10: where the attributes "are set to a non-default value for both
//!   connector variables, then they must be equal"), or the document is refused as
//!   `unit-quantity-mismatch`, once per group and attribute.
//!
//! Nothing is propagated from a nested port, and `nominal` is compared with nothing. Every
//! refusal is pinned as the complete diagnostic list, stated by hand.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

use crate::resolve_nested_boundary_terms::{
    INNER_INPUT, INNER_OUTPUT, LEAF_INPUT, LEAF_OUTPUT, NESTED, OUTER_INPUT, OUTER_OUTPUT,
    POST_INPUT, ROOT_INPUT, ROOT_OUTPUT, SIDE_INPUT, base, loaded, mismatch, node_mut, refusal,
    typed, with,
};

const BOUNDS: [&str; 2] = ["min", "max"];

fn error(code: DiagCode, node: &str, message: &str) -> Diagnostic {
    Diagnostic::error(code, message).with_subject(node)
}

/// The leaf port of [`base`] in the group of the nested port `node`.
fn leaf_of(node: &str) -> &'static str {
    if node.ends_with(".u") {
        LEAF_INPUT
    } else {
        LEAF_OUTPUT
    }
}

#[test]
fn a_malformed_bound_or_nominal_on_a_nested_real_port_is_refused_as_on_a_block_port() {
    for node in NESTED {
        for (attribute, role) in [("min", "bound"), ("max", "bound"), ("nominal", "attribute")] {
            let cases = [
                (
                    json!("notANumber"),
                    DiagCode::GroundingFailed,
                    format!(
                        "S231:{attribute} connector {role} failed to ground: expression binding \
                         did not ground: unknown identifier: notANumber"
                    ),
                ),
                (
                    json!(true),
                    DiagCode::MalformedDocument,
                    format!("S231:{attribute} on a Real connector did not ground to a number"),
                ),
            ];
            for (value, code, message) in cases {
                let diags = refusal(&with(base(), node, attribute, value.clone()));
                assert_eq!(diags, [error(code, node, &message)], "{node} {attribute}");
                // The refusal a block port gets, but for the subject.
                let leaf = leaf_of(node);
                assert_eq!(
                    refusal(&with(base(), leaf, attribute, value)),
                    [error(code, leaf, &message)],
                    "{leaf} {attribute}"
                );
            }
            // A number, as a Real or as an Integer literal, loads.
            for value in [json!(1.5), json!(2), json!(-0.0)] {
                loaded(&with(base(), node, attribute, value));
            }
        }
    }
}

#[test]
fn an_integer_or_boolean_nested_port_is_held_to_the_attributes_its_type_permits() {
    let integer = typed("Integer", "Conversions.IntegerToReal");
    let boolean = typed("Boolean", "Conversions.BooleanToReal");
    for bound in BOUNDS {
        loaded(&with(integer.clone(), OUTER_INPUT, bound, json!(3)));
        for value in [json!(1.5), json!("x"), json!(true)] {
            let diags = refusal(&with(integer.clone(), OUTER_INPUT, bound, value.clone()));
            assert_eq!(diags.len(), 1, "{bound} {value}: {diags:?}");
            assert_eq!(diags[0].subject.as_deref(), Some(OUTER_INPUT));
        }
        assert_eq!(
            refusal(&with(integer.clone(), OUTER_INPUT, bound, json!(1.5))),
            [error(
                DiagCode::MalformedDocument,
                OUTER_INPUT,
                &format!("S231:{bound} on an Integer connector did not ground to an integer")
            )]
        );
        for value in [json!(1), json!("x")] {
            assert_eq!(
                refusal(&with(boolean.clone(), OUTER_INPUT, bound, value)),
                [error(
                    DiagCode::MalformedDocument,
                    OUTER_INPUT,
                    "§7.4.1 attribute (unit/quantity/displayUnit/min/max) declared on a Boolean \
                     connector, which permits none"
                )]
            );
        }
    }
    assert_eq!(
        refusal(&with(integer, OUTER_INPUT, "nominal", json!(1))),
        [error(
            DiagCode::MalformedDocument,
            OUTER_INPUT,
            "§7.4.1 attribute nominal declared on an Integer connector; only Real has one"
        )]
    );
    assert_eq!(
        refusal(&with(boolean, OUTER_INPUT, "nominal", json!(1))),
        [error(
            DiagCode::MalformedDocument,
            OUTER_INPUT,
            "§7.4.1 attribute nominal declared on a Boolean connector; only Real has one"
        )]
    );
}

#[test]
fn a_bound_on_a_nested_port_against_another_behind_it_is_refused() {
    // The issue's repro: `sub.u` declares `min 0`, the port it drives `min 5`.
    for bound in BOUNDS {
        let doc = with(base(), INNER_INPUT, bound, json!(0));
        let doc = with(doc, LEAF_INPUT, bound, json!(5));
        assert_eq!(
            refusal(&doc),
            [mismatch(INNER_INPUT, bound, "`0.0`, `5.0`")],
            "{bound}"
        );
    }
}

#[test]
fn a_nested_port_s_bound_disagrees_with_any_connector_of_its_group_at_any_depth() {
    let pairs = [
        (INNER_INPUT, LEAF_INPUT),
        (OUTER_INPUT, LEAF_INPUT),
        (OUTER_INPUT, ROOT_INPUT),
        (INNER_INPUT, ROOT_INPUT),
        (INNER_INPUT, OUTER_INPUT),
        (INNER_OUTPUT, LEAF_OUTPUT),
        (OUTER_OUTPUT, LEAF_OUTPUT),
        (OUTER_OUTPUT, POST_INPUT),
        (INNER_OUTPUT, SIDE_INPUT),
    ];
    for (nested, other) in pairs {
        for bound in BOUNDS {
            let doc = with(base(), nested, bound, json!(-1.5));
            // Alone, and beside the same bound, it loads.
            loaded(&doc);
            loaded(&with(doc.clone(), other, bound, json!(-1.5)));
            // The subject is the first declaring nested port in `@graph` order.
            let subject = if (nested, other) == (INNER_INPUT, OUTER_INPUT) {
                OUTER_INPUT
            } else {
                nested
            };
            assert_eq!(
                refusal(&with(doc, other, bound, json!(20))),
                [mismatch(subject, bound, "`-1.5`, `20.0`")],
                "{nested} {other} {bound}"
            );
        }
    }
    // The two groups of the base do not reach each other, and a root output is no member of the
    // group behind the gain `post`.
    for other in [LEAF_OUTPUT, OUTER_OUTPUT, ROOT_OUTPUT] {
        let doc = with(base(), INNER_INPUT, "min", json!(0));
        loaded(&with(doc, other, "min", json!(5)));
    }
}

#[test]
fn a_min_and_a_max_in_conflict_are_one_refusal_each_and_values_are_listed_in_order() {
    let mut doc = base();
    for (node, min, max) in [
        (INNER_INPUT, json!(0), json!(10)),
        (LEAF_INPUT, json!(5), json!(100)),
        (OUTER_INPUT, json!(-5), json!(10)),
    ] {
        doc = with(with(doc, node, "min", min), node, "max", max);
    }
    assert_eq!(
        refusal(&doc),
        [
            mismatch(OUTER_INPUT, "max", "`10.0`, `100.0`"),
            mismatch(OUTER_INPUT, "min", "`-5.0`, `0.0`, `5.0`"),
        ]
    );
    // Each attribute is compared among its own values, wherever another's fall: a `max` of 2
    // between two `min` values does not part them.
    let mut doc = base();
    for (node, min) in [(INNER_INPUT, 0), (LEAF_INPUT, 5)] {
        doc = with(with(doc, node, "min", json!(min)), node, "max", json!(2));
    }
    assert_eq!(
        refusal(&doc),
        [mismatch(INNER_INPUT, "min", "`0.0`, `5.0`")]
    );
    // A `min` is never held against a `max`.
    let doc = with(base(), INNER_INPUT, "min", json!(0));
    loaded(&with(doc, LEAF_INPUT, "max", json!(5)));
}

#[test]
fn bounds_are_compared_by_their_bits_and_an_integer_literal_is_the_real_it_grounds_to() {
    // As the §7.10 gate compares them: `0.0` is not `-0.0`.
    let doc = with(base(), INNER_INPUT, "min", json!(0.0));
    assert_eq!(
        refusal(&with(doc.clone(), LEAF_INPUT, "min", json!(-0.0))),
        [mismatch(INNER_INPUT, "min", "`-0.0`, `0.0`")]
    );
    // On a Real port `0` grounds to `0.0`.
    loaded(&with(doc, LEAF_INPUT, "min", json!(0)));
    // On an Integer group, integers.
    let integer = typed("Integer", "Conversions.IntegerToReal");
    let doc = with(integer, OUTER_INPUT, "max", json!(7));
    let leaf = "http://example.org#M.outer.blk.u";
    loaded(&with(doc.clone(), leaf, "max", json!(7)));
    assert_eq!(
        refusal(&with(doc.clone(), leaf, "max", json!(8))),
        [mismatch(OUTER_INPUT, "max", "`7`, `8`")]
    );
    assert_eq!(
        refusal(&with(doc, ROOT_INPUT, "max", json!(-7))),
        [mismatch(OUTER_INPUT, "max", "`-7`, `7`")]
    );
    let integer = typed("Integer", "Conversions.IntegerToReal");
    let doc = with(integer, OUTER_INPUT, "min", json!(1));
    assert_eq!(
        refusal(&with(doc, leaf, "min", json!(2))),
        [mismatch(OUTER_INPUT, "min", "`1`, `2`")]
    );
}

#[test]
fn a_real_bound_is_never_held_against_an_integer_bound() {
    // A Real nested port between Integer connectors is refused for its type (issue #831; see
    // `resolve_nested_boundary_types.rs`), once per relation it joins. Its `min` of `0.0` and the
    // Integer port's `min` of `1` are two kinds of value and no disagreement of bounds: beside
    // them the refusal is the same two type mismatches, and no `unit-quantity-mismatch`.
    let mut doc = typed("Integer", "Conversions.IntegerToReal");
    node_mut(&mut doc, OUTER_INPUT).insert("@type".to_owned(), json!("S231:RealInput"));
    let leaf = "http://example.org#M.outer.blk.u";
    let types = [
        error(
            DiagCode::TypeMismatch,
            OUTER_INPUT,
            "connected types differ: Integer → Real",
        ),
        error(
            DiagCode::TypeMismatch,
            OUTER_INPUT,
            "connected types differ: Real → Integer",
        ),
    ];
    assert_eq!(refusal(&doc), types);
    let doc = with(doc, OUTER_INPUT, "min", json!(0.0));
    assert_eq!(refusal(&with(doc, leaf, "min", json!(1))), types);
}

#[test]
fn a_bound_that_agrees_or_stands_alone_changes_nothing_and_nominal_is_compared_with_nothing() {
    // Nothing is propagated: a nested port's bound reaches no connector of the model.
    let plain = loaded(&base());
    for node in NESTED {
        let mut doc = base();
        for (attribute, value) in [("min", 0.5), ("max", 9.5), ("nominal", 3.0)] {
            doc = with(doc, node, attribute, json!(value));
        }
        assert_eq!(loaded(&doc), plain, "{node}");
        // Beside a connector that declares the same, the model is the one that connector makes.
        let leaf = leaf_of(node);
        let mut alone = base();
        for (attribute, value) in [("min", 0.5), ("max", 9.5), ("nominal", 4.0)] {
            alone = with(alone, leaf, attribute, json!(value));
            doc = with(doc, leaf, attribute, json!(value));
        }
        // The nested port's `nominal` of 3 beside the leaf's of 4 is no disagreement.
        assert_eq!(loaded(&doc), loaded(&alone), "{node}");
    }
}

#[test]
fn a_disagreement_of_bounds_no_nested_port_declares_in_is_left_to_the_gate() {
    let doc = with(base(), LEAF_OUTPUT, "min", json!(0));
    let doc = with(doc, POST_INPUT, "min", json!(5));
    loaded(&doc);
    // And beside a group in which a nested port declares a bound, and agrees.
    let doc = with(doc, INNER_INPUT, "min", json!(1));
    loaded(&with(doc, LEAF_INPUT, "min", json!(1)));
}

#[test]
fn a_member_whose_attribute_is_refused_declares_nothing_in_its_group() {
    // A unit IRI the table does not map, on a member of a group a nested port declares in: the
    // member is refused where it is read, and its IRI is no unit to disagree with.
    let unmapped = |node: &str| {
        error(
            DiagCode::NonSubsetConstruct,
            node,
            "S231:unit is the IRI node `http://qudt.org/vocab/unit#FOO`, which the closed unit \
             table does not map; a unit written as an IRI node is read only as a QUDT unit the \
             table lists (`http://qudt.org/vocab/unit#K`) or as an S231-namespace unit string, \
             so write one of those or the unit as a string (`\"K\"`)",
        )
    };
    let foo = json!({ "@id": "unit:FOO" });
    let doc = with(base(), INNER_INPUT, "unit", json!("K"));
    assert_eq!(
        refusal(&with(doc.clone(), LEAF_INPUT, "unit", foo.clone())),
        [unmapped(LEAF_INPUT)]
    );
    // Beside a third member that agrees with the nested port, and on a nested member.
    let agreeing = with(doc.clone(), ROOT_INPUT, "unit", json!("K"));
    assert_eq!(
        refusal(&with(agreeing, LEAF_INPUT, "unit", foo.clone())),
        [unmapped(LEAF_INPUT)]
    );
    assert_eq!(
        refusal(&with(doc.clone(), OUTER_INPUT, "unit", foo)),
        [unmapped(OUTER_INPUT)]
    );
    // A malformed term and a bound that does not ground, the same way.
    assert_eq!(
        refusal(&with(doc, LEAF_INPUT, "unit", json!(5))),
        [error(
            DiagCode::MalformedDocument,
            LEAF_INPUT,
            "S231:unit is not a string, typed literal, or IRI node — malformed term"
        )]
    );
    let doc = with(base(), INNER_INPUT, "min", json!(0));
    assert_eq!(
        refusal(&with(doc, LEAF_INPUT, "min", json!("notANumber"))),
        [error(
            DiagCode::GroundingFailed,
            LEAF_INPUT,
            "S231:min connector bound failed to ground: expression binding did not ground: \
             unknown identifier: notANumber"
        )]
    );
}

/// [`base`] with the type of the nested port `node` made underivable: `how` is its
/// `S231:isOfDataType`, or `None` for a port with no `@type` at all.
fn untyped(node: &str, how: Option<Json>) -> Json {
    let mut doc = base();
    let port = node_mut(&mut doc, node);
    match how {
        Some(datatype) => {
            port.insert("S231:isOfDataType".to_owned(), datatype);
        }
        None => {
            port.remove("@type");
        }
    }
    doc
}

/// The refusal of the type of [`untyped`]'s port `node`: the one a connector gets.
fn type_refusal(node: &str, how: &Option<Json>) -> Diagnostic {
    match how {
        None => error(
            DiagCode::MalformedDocument,
            node,
            "connector lacks a recognized data type",
        ),
        Some(datatype) => error(
            DiagCode::UnresolvedReference,
            datatype["@id"].as_str().expect("@id"),
            "unresolved isOfDataType",
        ),
    }
}

/// `diags` in the resolver's order for subjects that name no connector: by subject, code and
/// message.
fn sorted(mut diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diags.sort_by(|a, b| {
        (a.subject.as_deref(), a.code.as_str(), &a.message).cmp(&(
            b.subject.as_deref(),
            b.code.as_str(),
            &b.message,
        ))
    });
    diags
}

#[test]
fn a_nested_port_whose_type_cannot_be_derived_is_held_to_the_shape_of_its_terms() {
    // A nested boundary port with no `@type`, or with an `isOfDataType` that names no type, is
    // refused for its type, as a connector is (issue #831; before, nothing read the type and it
    // loaded). What it declares beside is still read: its terms are held to their shape and
    // compared, and its `min`, `max` and `nominal` must ground to a number of either type.
    for node in NESTED {
        for how in [
            None,
            Some(json!({ "@id": "http://example.org#NoSuchType" })),
        ] {
            let doc = untyped(node, how.clone());
            let typeless = type_refusal(node, &how);
            assert_eq!(
                refusal(&doc),
                std::slice::from_ref(&typeless),
                "{node} {how:?}"
            );
            assert_eq!(
                refusal(&with(doc.clone(), node, "unit", json!("K"))),
                std::slice::from_ref(&typeless),
                "{node} {how:?}"
            );
            for term in ["unit", "quantity", "displayUnit"] {
                let malformed = error(
                    DiagCode::MalformedDocument,
                    node,
                    &format!(
                        "S231:{term} is not a string, typed literal, or IRI node — malformed term"
                    ),
                );
                assert_eq!(
                    refusal(&with(doc.clone(), node, term, json!(5))),
                    sorted(vec![malformed, typeless.clone()]),
                    "{node} {how:?} {term}"
                );
            }
            let declaring = with(doc.clone(), node, "unit", json!("K"));
            assert_eq!(
                refusal(&with(declaring, leaf_of(node), "unit", json!("degC"))),
                sorted(vec![
                    mismatch(node, "unit", "`K`, `degC`"),
                    typeless.clone()
                ]),
                "{node} {how:?}"
            );
            for (attribute, role) in [("min", "bound"), ("max", "bound"), ("nominal", "attribute")]
            {
                let ungrounded = error(
                    DiagCode::GroundingFailed,
                    node,
                    &format!(
                        "S231:{attribute} connector {role} failed to ground: expression binding \
                         did not ground: unknown identifier: notANumber"
                    ),
                );
                assert_eq!(
                    refusal(&with(doc.clone(), node, attribute, json!("notANumber"))),
                    sorted(vec![ungrounded, typeless.clone()]),
                    "{node} {how:?} {attribute}"
                );
                let no_number = error(
                    DiagCode::MalformedDocument,
                    node,
                    &format!(
                        "S231:{attribute} on a connector of no derivable type did not ground to \
                         a number"
                    ),
                );
                assert_eq!(
                    refusal(&with(doc.clone(), node, attribute, json!(true))),
                    sorted(vec![no_number, typeless.clone()]),
                    "{node} {how:?} {attribute}"
                );
                // A number, as a Real or as an Integer literal, is no further finding.
                for value in [json!(1.5), json!(2), json!(-0.0)] {
                    assert_eq!(
                        refusal(&with(doc.clone(), node, attribute, value.clone())),
                        std::slice::from_ref(&typeless),
                        "{node} {how:?} {attribute} {value}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_kelvin_sign_against_the_letter_k_is_printed_as_an_escape() {
    // U+212A looks like `K`. The two values of a refusal must not be printed alike.
    let doc = with(base(), INNER_INPUT, "unit", json!("\u{212A}"));
    let diags = refusal(&with(doc, LEAF_INPUT, "unit", json!("K")));
    assert_eq!(diags, [mismatch(INNER_INPUT, "unit", "`K`, `\\u{212a}`")]);
    assert!(!diags[0].message.contains('\u{212A}'));
    // A long value is cut to 64 bytes first, and what is kept is escaped.
    let long = "\u{212A}".repeat(1 << 16);
    let doc = with(base(), INNER_INPUT, "unit", json!(long));
    let diags = refusal(&with(doc, LEAF_INPUT, "unit", json!("K")));
    assert_eq!(
        diags,
        [mismatch(
            INNER_INPUT,
            "unit",
            &format!("`K`, `{}…`", "\\u{212a}".repeat(21))
        )]
    );
    // A backquote, a backslash and a letter outside ASCII in a value are escaped too.
    let doc = with(base(), INNER_INPUT, "quantity", json!("a`b\\c"));
    assert_eq!(
        refusal(&with(doc, LEAF_INPUT, "quantity", json!("é"))),
        [mismatch(INNER_INPUT, "quantity", "`a`b\\\\c`, `\\u{e9}`")]
    );
}
