//! The §7.4.1 terms on a nested composite's own boundary ports are read (issue #651; owner
//! ruling of 2026-11-28).
//!
//! Rule 6 erases a nested composite's boundary ports, and nothing used to read what their nodes
//! declare: `sub.u` loaded with a `unit` of `5`, a blank one, one with a key beside its value or
//! a zero-width space, and `"K"` on `sub.u` loaded against `"degC"` on the port behind it. Two
//! rules now hold:
//!
//! - a malformed `unit`, `quantity` or `displayUnit` on such a port is refused exactly as on a
//!   block port or a root boundary: the same code, message and subject;
//! - a `unit` or a `quantity` such a port declares must agree with every connector it is
//!   connected with (OBC §7.10: where the attributes "are set to a non-default value for both
//!   connector variables, then they must be equal"), or the document is refused as
//!   `unit-quantity-mismatch`, once per group and term.
//!
//! Nothing is propagated from a nested port: a document that loads is the model it was without
//! the port's terms. Every refusal is pinned as the complete diagnostic list, stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Map, Value as Json, json};

const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";
const TERMS: [&str; 3] = ["unit", "quantity", "displayUnit"];

/// The ports of [`base`], by role.
const ROOT_INPUT: &str = "http://example.org#M.u";
const ROOT_OUTPUT: &str = "http://example.org#M.y";
const OUTER_INPUT: &str = "http://example.org#M.outer.u";
const OUTER_OUTPUT: &str = "http://example.org#M.outer.y";
const INNER_INPUT: &str = "http://example.org#M.outer.inner.u";
const INNER_OUTPUT: &str = "http://example.org#M.outer.inner.y";
const LEAF_INPUT: &str = "http://example.org#M.outer.inner.gain.u";
const LEAF_OUTPUT: &str = "http://example.org#M.outer.inner.gain.y";
const POST_INPUT: &str = "http://example.org#M.post.u";
const SIDE_INPUT: &str = "http://example.org#M.side.u";

/// The four boundary ports of the two nested composites: depth one and depth two, input and
/// output.
const NESTED: [&str; 4] = [OUTER_INPUT, OUTER_OUTPUT, INNER_INPUT, INNER_OUTPUT];

fn id(local: &str) -> String {
    format!("http://example.org#M.{local}")
}

fn reference(local: &str) -> Json {
    json!({ "@id": id(local) })
}

fn port(local: &str, kind: &str, to: &[&str]) -> Json {
    let mut node = json!({
        "@id": id(local),
        "@type": format!("S231:{kind}"),
    });
    if !to.is_empty() {
        node["S231:isConnectedTo"] = to.iter().map(|target| reference(target)).collect();
    }
    node
}

fn gain(local: &str) -> [Json; 2] {
    [
        json!({
            "@id": id(local),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
            "S231:hasParameter": reference(&format!("{local}.k")),
            "S231:hasInput": reference(&format!("{local}.u")),
            "S231:hasOutput": reference(&format!("{local}.y"))
        }),
        json!({ "@id": id(&format!("{local}.k")), "S231:value": 2.0 }),
    ]
}

/// A root `M` holding a composite `outer`, which holds a composite `inner`, which holds one
/// gain; the root input reaches the gain through both nested inputs, and the gain's output
/// reaches the root output through both nested outputs, a gain `post` and, beside it, a gain
/// `side`. No node carries a term.
fn base() -> Json {
    let mut graph = vec![
        json!({
            "@id": "http://example.org#M",
            "@type": "S231:Block",
            "S231:containsBlock": [reference("outer"), reference("post"), reference("side")],
            "S231:hasInput": reference("u"),
            "S231:hasOutput": reference("y")
        }),
        port("u", "RealInput", &["outer.u"]),
        port("y", "RealOutput", &[]),
        json!({
            "@id": id("outer"),
            "@type": "http://example.org#Vendor.Outer",
            "S231:containsBlock": reference("outer.inner"),
            "S231:hasInput": reference("outer.u"),
            "S231:hasOutput": reference("outer.y")
        }),
        port("outer.u", "RealInput", &["outer.inner.u"]),
        port("outer.y", "RealOutput", &["post.u", "side.u"]),
        json!({
            "@id": id("outer.inner"),
            "@type": "http://example.org#Vendor.Inner",
            "S231:containsBlock": reference("outer.inner.gain"),
            "S231:hasInput": reference("outer.inner.u"),
            "S231:hasOutput": reference("outer.inner.y")
        }),
        port("outer.inner.u", "RealInput", &["outer.inner.gain.u"]),
        port("outer.inner.y", "RealOutput", &["outer.y"]),
        port("outer.inner.gain.u", "RealInput", &[]),
        port("outer.inner.gain.y", "RealOutput", &["outer.inner.y"]),
        port("post.u", "RealInput", &[]),
        port("post.y", "RealOutput", &["y"]),
        port("side.u", "RealInput", &[]),
        port("side.y", "RealOutput", &[]),
    ];
    for local in ["outer.inner.gain", "post", "side"] {
        graph.extend(gain(local));
    }
    json!({
        "@context": {
            "S231": "http://data.ashrae.org/S231#",
            "unit": "http://qudt.org/vocab/unit#"
        },
        "@graph": graph
    })
}

fn node_mut<'a>(doc: &'a mut Json, node: &str) -> &'a mut Map<String, Json> {
    doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|entry| entry["@id"] == node)
        .and_then(Json::as_object_mut)
        .unwrap_or_else(|| panic!("no node `{node}`"))
}

/// `doc` with `S231:<term>` set to `value` on `node`.
fn with(mut doc: Json, node: &str, term: &str, value: Json) -> Json {
    node_mut(&mut doc, node).insert(format!("S231:{term}"), value);
    doc
}

fn import(doc: &Json) -> Result<String, CxfError> {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, report)| {
        assert!(
            report.diagnostics.is_empty(),
            "a loaded test document warns: {:?}",
            report.diagnostics
        );
        format!("{graph:?}")
    })
}

/// The complete rendering of the model `doc` loads to.
fn loaded(doc: &Json) -> String {
    import(doc).unwrap_or_else(|error| panic!("expected a load: {error:?}"))
}

/// Every diagnostic of the refusal of `doc`.
fn refusal(doc: &Json) -> Vec<Diagnostic> {
    match import(doc) {
        Err(CxfError::Validation(diags)) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn malformed(node: &str, term: &str, found: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!("S231:{term} is {found} — malformed term"),
    )
    .with_subject(node)
}

/// The agreement refusal about the nested port `node`, whose group declares `values` of `term`.
fn mismatch(node: &str, term: &str, values: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::UnitQuantityMismatch,
        format!(
            "a nested composite's boundary port declares a {term}, and the connectors it is \
             connected with declare conflicting {term} values: {values}; §7.10 requires \
             connected connectors to agree"
        ),
    )
    .with_subject(node)
}

/// `(the term's value, what the refusal calls it)`: every malformed shape the term rule knows,
/// the four of the issue's repro first.
fn malformed_terms() -> Vec<(Json, &'static str)> {
    vec![
        (json!(5), "not a string, typed literal, or IRI node"),
        (json!("  "), "an empty or whitespace-only string"),
        (
            json!({ "@value": "K", "@type": XSD_STRING, "@language": "en" }),
            "a typed literal carrying the key `@language` beside @value and @type",
        ),
        (
            json!("K\u{200B}"),
            "the string `K\\u{200B}`, which carries U+200B, a format character (Cf) that no \
             reader can see",
        ),
        (json!(true), "not a string, typed literal, or IRI node"),
        (json!(["K"]), "not a string, typed literal, or IRI node"),
        (json!(""), "an empty or whitespace-only string"),
        (
            json!({ "@value": "", "@type": XSD_STRING }),
            "a typed literal whose @value is empty or whitespace-only",
        ),
        (
            json!({ "@id": "unit:K", "@value": "K" }),
            "an object carrying both @id and @value",
        ),
        (
            json!({ "@id": "unit:K", "qudt:symbol": "K" }),
            "an IRI node carrying the key `qudt:symbol` beside its @id",
        ),
        (
            json!({ "@id": " " }),
            "an IRI node whose @id is empty or whitespace-only",
        ),
        (
            json!("K\t"),
            "the string `K\\u{0009}`, which carries U+0009, a control character (Cc) that no \
             reader can see",
        ),
    ]
}

#[test]
fn the_base_loads_and_its_nested_ports_carry_no_term() {
    loaded(&base());
}

#[test]
fn a_malformed_term_on_a_nested_boundary_port_is_refused_as_on_every_other_role() {
    for node in NESTED {
        for term in TERMS {
            for (value, found) in malformed_terms() {
                assert_eq!(
                    refusal(&with(base(), node, term, value.clone())),
                    [malformed(node, term, found)],
                    "{node} {term} {value}"
                );
            }
        }
    }
}

#[test]
fn the_refusal_is_the_one_a_root_boundary_and_a_block_port_get() {
    // The same value on a root boundary input, a root boundary output and a leaf port: one
    // message for every role, differing in the subject alone.
    for (value, found) in malformed_terms() {
        for term in TERMS {
            for node in [ROOT_INPUT, ROOT_OUTPUT, LEAF_INPUT, OUTER_INPUT] {
                assert_eq!(
                    refusal(&with(base(), node, term, value.clone())),
                    [malformed(node, term, found)],
                    "{node} {term} {value}"
                );
            }
        }
    }
}

#[test]
fn a_unit_iri_the_table_does_not_map_is_refused_and_a_mapped_one_is_the_unit_string() {
    for node in NESTED {
        for term in ["unit", "displayUnit"] {
            assert_eq!(
                refusal(&with(base(), node, term, json!({ "@id": "unit:FOO" }))),
                [Diagnostic::error(
                    DiagCode::NonSubsetConstruct,
                    format!(
                        "S231:{term} is the IRI node `http://qudt.org/vocab/unit#FOO`, which the \
                         closed unit table does not map; a unit written as an IRI node is read \
                         only as a QUDT unit the table lists (`http://qudt.org/vocab/unit#K`) or \
                         as an S231-namespace unit string, so write one of those or the unit as \
                         a string (`\"K\"`)"
                    ),
                )
                .with_subject(node)],
                "{node} {term}"
            );
        }
        // A mapped IRI node is `K`: it agrees with `"K"` on the gain's port of its group and
        // not with `"degC"`.
        let leaf = if node.ends_with(".u") {
            LEAF_INPUT
        } else {
            LEAF_OUTPUT
        };
        let mapped = with(base(), node, "unit", json!({ "@id": "unit:K" }));
        loaded(&with(mapped.clone(), leaf, "unit", json!("K")));
        assert_eq!(
            refusal(&with(mapped, leaf, "unit", json!("degC"))),
            [mismatch(node, "unit", "`K`, `degC`")],
            "{node}"
        );
        // A `quantity` IRI node is its `@id`, verbatim, as on every role.
        loaded(&with(
            base(),
            node,
            "quantity",
            json!({ "@id": "unit:FOO" }),
        ));
    }
}

/// A root whose one nested composite passes a boundary input of the type `kind` to a block of
/// the class `class` inside it.
fn typed(kind: &str, class: &str) -> Json {
    json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            {
                "@id": "http://example.org#M",
                "@type": "S231:Block",
                "S231:containsBlock": reference("outer"),
                "S231:hasInput": reference("u")
            },
            port("u", &format!("{kind}Input"), &["outer.u"]),
            {
                "@id": id("outer"),
                "@type": "http://example.org#Vendor.Outer",
                "S231:containsBlock": reference("outer.blk"),
                "S231:hasInput": reference("outer.u")
            },
            port("outer.u", &format!("{kind}Input"), &["outer.blk.u"]),
            {
                "@id": id("outer.blk"),
                "@type": format!("http://example.org#Buildings.Controls.OBC.CDL.{class}"),
                "S231:hasInput": reference("outer.blk.u"),
                "S231:hasOutput": reference("outer.blk.y")
            },
            port("outer.blk.u", &format!("{kind}Input"), &[]),
            { "@id": id("outer.blk.y"), "@type": "S231:RealOutput" }
        ]
    })
}

#[test]
fn an_integer_or_boolean_nested_boundary_port_permits_no_term() {
    let integer = typed("Integer", "Conversions.IntegerToReal");
    let boolean = typed("Boolean", "Conversions.BooleanToReal");
    loaded(&integer);
    loaded(&boolean);
    for term in TERMS {
        // Whatever its shape: a well-shaped term and a malformed one are the same refusal, once.
        for value in [json!("K"), json!(5), json!("")] {
            assert_eq!(
                refusal(&with(integer.clone(), OUTER_INPUT, term, value.clone())),
                [Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "§7.4.1 term (unit/quantity/displayUnit) declared on an Integer connector, \
                     which permits only min and max",
                )
                .with_subject(OUTER_INPUT)],
                "{term} {value}"
            );
            assert_eq!(
                refusal(&with(boolean.clone(), OUTER_INPUT, term, value.clone())),
                [Diagnostic::error(
                    DiagCode::MalformedDocument,
                    "§7.4.1 attribute (unit/quantity/displayUnit/min/max) declared on a Boolean \
                     connector, which permits none",
                )
                .with_subject(OUTER_INPUT)],
                "{term} {value}"
            );
        }
    }
}

#[test]
fn kelvin_on_a_nested_input_against_celsius_behind_it_is_refused() {
    // The issue's repro: `sub.u` declares `K`, the port it drives declares `degC`.
    let doc = with(base(), INNER_INPUT, "unit", json!("K"));
    let doc = with(doc, LEAF_INPUT, "unit", json!("degC"));
    assert_eq!(
        refusal(&doc),
        [mismatch(INNER_INPUT, "unit", "`K`, `degC`")]
    );
    // And a `quantity` the same way.
    let doc = with(
        base(),
        INNER_INPUT,
        "quantity",
        json!("ThermodynamicTemperature"),
    );
    let doc = with(doc, LEAF_INPUT, "quantity", json!("Pressure"));
    assert_eq!(
        refusal(&doc),
        [mismatch(
            INNER_INPUT,
            "quantity",
            "`Pressure`, `ThermodynamicTemperature`"
        )]
    );
}

#[test]
fn a_nested_port_disagrees_with_any_connector_of_its_group_at_any_depth() {
    // `(the nested port, the connector it is held against)`: the port it drives, the port that
    // drives it, a root boundary, a nested port a level away, and connectors two hops away
    // through ports that declare nothing.
    let pairs = [
        (INNER_INPUT, LEAF_INPUT),
        (OUTER_INPUT, LEAF_INPUT),
        (OUTER_INPUT, ROOT_INPUT),
        (INNER_INPUT, ROOT_INPUT),
        (INNER_OUTPUT, LEAF_OUTPUT),
        (OUTER_OUTPUT, LEAF_OUTPUT),
        (OUTER_OUTPUT, POST_INPUT),
        (INNER_OUTPUT, POST_INPUT),
        (INNER_OUTPUT, SIDE_INPUT),
    ];
    for (nested, other) in pairs {
        for term in ["unit", "quantity"] {
            let doc = with(base(), nested, term, json!("K"));
            assert_eq!(
                refusal(&with(doc.clone(), other, term, json!("degC"))),
                [mismatch(nested, term, "`K`, `degC`")],
                "{nested} against {other}, {term}"
            );
            // The control: the same two connectors agreeing load.
            loaded(&with(doc, other, term, json!("K")));
        }
    }
    // Two nested ports of one group against each other: one refusal, about the first in `@graph`
    // order.
    for (first, second) in [(OUTER_INPUT, INNER_INPUT), (OUTER_OUTPUT, INNER_OUTPUT)] {
        let doc = with(base(), first, "unit", json!("K"));
        assert_eq!(
            refusal(&with(doc, second, "unit", json!("degC"))),
            [mismatch(first, "unit", "`K`, `degC`")]
        );
        let doc = with(base(), second, "unit", json!("K"));
        assert_eq!(
            refusal(&with(doc, first, "unit", json!("degC"))),
            [mismatch(first, "unit", "`K`, `degC`")]
        );
    }
}

#[test]
fn the_two_groups_of_the_base_do_not_reach_each_other() {
    // The input side and the output side are two groups: the gain between them joins nothing.
    let doc = with(base(), INNER_INPUT, "unit", json!("K"));
    loaded(&with(doc.clone(), INNER_OUTPUT, "unit", json!("degC")));
    loaded(&with(doc.clone(), LEAF_OUTPUT, "unit", json!("degC")));
    loaded(&with(doc, POST_INPUT, "unit", json!("degC")));
}

#[test]
fn a_unit_and_a_quantity_in_conflict_are_one_refusal_each() {
    let mut doc = base();
    for (node, unit, quantity) in [
        (INNER_INPUT, "K", "ThermodynamicTemperature"),
        (LEAF_INPUT, "degC", "Pressure"),
        (OUTER_OUTPUT, "Pa", "Pressure"),
        (SIDE_INPUT, "bar", "Pressure"),
        (POST_INPUT, "psi", "Pressure"),
    ] {
        doc = with(doc, node, "unit", json!(unit));
        doc = with(doc, node, "quantity", json!(quantity));
    }
    let expected = [
        mismatch(
            INNER_INPUT,
            "quantity",
            "`Pressure`, `ThermodynamicTemperature`",
        ),
        mismatch(INNER_INPUT, "unit", "`K`, `degC`"),
        mismatch(OUTER_OUTPUT, "unit", "`Pa`, `bar`, `psi`"),
    ];
    assert_eq!(refusal(&doc), expected);
    // The same refusals whatever the order of the nodes.
    doc["@graph"].as_array_mut().expect("@graph").reverse();
    assert_eq!(refusal(&doc), expected);
}

#[test]
fn a_term_that_agrees_or_stands_alone_loads_and_changes_nothing() {
    // Nothing is propagated from a nested port: the model is the one the document has without
    // the port's terms, so no unit a host reads and no content id moves.
    let plain = loaded(&base());
    for node in NESTED {
        let mut doc = base();
        for term in TERMS {
            doc = with(doc, node, term, json!("K"));
        }
        assert_eq!(loaded(&doc), plain, "{node}");
    }
    // Every nested port and every connector around them declaring one unit.
    let mut doc = base();
    for node in NESTED {
        doc = with(doc, node, "unit", json!("K"));
    }
    assert_eq!(loaded(&doc), plain);
    // A typed literal and a string of one text are one unit.
    let doc = with(
        base(),
        INNER_INPUT,
        "unit",
        json!({ "@value": "K", "@type": XSD_STRING }),
    );
    loaded(&with(doc, LEAF_INPUT, "unit", json!("K")));
    // A `displayUnit` is held to its shape and compared with nothing (R13.3 is advisory).
    let doc = with(base(), INNER_INPUT, "displayUnit", json!("degC"));
    loaded(&with(doc, LEAF_INPUT, "displayUnit", json!("degF")));
}

#[test]
fn units_are_compared_by_their_exact_text() {
    // As the §7.10 gate compares them: `"K"` is not `"K "`.
    let doc = with(base(), INNER_INPUT, "unit", json!("K"));
    assert_eq!(
        refusal(&with(doc, LEAF_INPUT, "unit", json!("K "))),
        [mismatch(INNER_INPUT, "unit", "`K`, `K `")]
    );
}

#[test]
fn a_disagreement_no_nested_port_declares_in_is_left_to_the_unit_gate() {
    // The reader refuses only where a nested port declares the term: every other connector
    // reaches the model, where the §7.10 gate of `oce-validate` holds them.
    let doc = with(base(), LEAF_OUTPUT, "unit", json!("K"));
    let doc = with(doc, POST_INPUT, "unit", json!("degC"));
    loaded(&doc);
    // And so it is beside another group in which a nested port does declare, and agrees.
    loaded(&with(doc, INNER_INPUT, "unit", json!("Pa")));
}

/// [`base`] with a Boolean parameter `hasFeature` of the value `has_feature` on the root and on
/// `outer`, a spare input on `outer` guarded by it, and a composite `opt` guarded by it that
/// holds one constant and has one input of its own. Both of those ports carry `unit`.
fn guarded(has_feature: bool, unit: Json) -> Json {
    let mut doc = base();
    let graph = doc["@graph"].as_array_mut().expect("@graph");
    let guard = |mut node: Json| {
        node["S231:isConditionalComponent"] = json!(true);
        node["S231:conditionalExpression"] = json!("hasFeature");
        node
    };
    let mut spare = guard(port("outer.spare", "RealInput", &[]));
    spare["S231:unit"] = unit.clone();
    let mut opt_input = port("opt.u", "RealInput", &[]);
    opt_input["S231:unit"] = unit;
    let flag = |local: &str| {
        json!({
            "@id": id(local),
            "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": "S231:Boolean" },
            "S231:value": has_feature
        })
    };
    graph.extend([
        flag("hasFeature"),
        flag("outer.hasFeature"),
        spare,
        guard(json!({
            "@id": id("opt"),
            "@type": "http://example.org#Vendor.Optional",
            "S231:containsBlock": reference("opt.con"),
            "S231:hasInput": reference("opt.u")
        })),
        opt_input,
        json!({
            "@id": id("opt.con"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasParameter": reference("opt.con.k"),
            "S231:hasOutput": reference("opt.con.y")
        }),
        json!({ "@id": id("opt.con.k"), "S231:value": 1.0 }),
        port("opt.con.y", "RealOutput", &[]),
    ]);
    let root = &mut graph[0];
    root["S231:hasParameter"] = reference("hasFeature");
    root["S231:containsBlock"] = json!([
        reference("outer"),
        reference("post"),
        reference("side"),
        reference("opt")
    ]);
    let outer = graph
        .iter_mut()
        .find(|node| node["@id"] == id("outer"))
        .expect("outer");
    outer["S231:hasInput"] = json!([reference("outer.u"), reference("outer.spare")]);
    outer["S231:hasParameter"] = reference("outer.hasFeature");
    doc
}

#[test]
fn a_port_pruned_by_a_false_guard_is_not_read_and_the_same_port_kept_is() {
    // As for every other role: the check runs where the node is read. A nested port removed by
    // its own guard, and the port of a nested composite removed by its guard, are not part of
    // the model.
    loaded(&guarded(false, json!(5)));
    loaded(&guarded(true, json!("K")));
    assert_eq!(
        refusal(&guarded(true, json!(5))),
        [
            malformed(
                &id("opt.u"),
                "unit",
                "not a string, typed literal, or IRI node"
            ),
            malformed(
                &id("outer.spare"),
                "unit",
                "not a string, typed literal, or IRI node"
            ),
        ]
    );
}

#[test]
fn the_bounds_of_a_nested_boundary_port_are_still_not_read() {
    // Not ruled (issue #651 rules the three terms): a bound no connector could carry loads.
    let mut doc = base();
    for key in ["S231:min", "S231:max", "S231:nominal"] {
        node_mut(&mut doc, INNER_INPUT).insert(key.to_owned(), json!("notANumber"));
    }
    assert_eq!(loaded(&doc), loaded(&base()));
}

#[test]
fn a_nested_port_no_connection_names_is_held_to_the_shape_too() {
    let mut doc = base();
    {
        let graph = doc["@graph"].as_array_mut().expect("@graph");
        graph.push(port("outer.spare", "RealInput", &[]));
        let outer = graph
            .iter_mut()
            .find(|node| node["@id"] == id("outer"))
            .expect("outer");
        outer["S231:hasInput"] = json!([reference("outer.u"), reference("outer.spare")]);
    }
    let spare = id("outer.spare");
    loaded(&with(doc.clone(), &spare, "unit", json!("K")));
    assert_eq!(
        refusal(&with(doc, &spare, "unit", json!(5))),
        [malformed(
            &spare,
            "unit",
            "not a string, typed literal, or IRI node"
        )]
    );
}

#[test]
fn a_connector_no_composite_lists_is_not_read() {
    // As before: the check runs where a node is read.
    let mut doc = base();
    doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .push(port("orphan", "RealInput", &[]));
    loaded(&with(doc, &id("orphan"), "unit", json!(5)));
}

#[test]
fn a_megabyte_term_is_quoted_in_at_most_64_bytes_by_the_agreement_refusal() {
    let long = "K".repeat(1 << 20);
    let doc = with(base(), INNER_INPUT, "unit", json!(long));
    let diags = refusal(&with(doc, LEAF_INPUT, "unit", json!("degC")));
    assert_eq!(
        diags,
        [mismatch(
            INNER_INPUT,
            "unit",
            &format!("`{}…`, `degC`", "K".repeat(64))
        )]
    );
    // More distinct values than a message lists are counted.
    let mut doc = with(base(), OUTER_OUTPUT, "unit", json!("a"));
    for (node, unit) in [
        (INNER_OUTPUT, "b"),
        (LEAF_OUTPUT, "c"),
        (POST_INPUT, "d"),
        (SIDE_INPUT, "e"),
    ] {
        doc = with(doc, node, "unit", json!(unit));
    }
    assert_eq!(
        refusal(&doc),
        [mismatch(OUTER_OUTPUT, "unit", "`a`, `b`, `c`, `d`, 1 more")]
    );
}
