//! `class_ports` and `param_element_name` against hand-written CXF documents (GitHub #440).
//!
//! The G36 corpus exercises only vector connectors on a few classes. Each case here is a small
//! document written by hand in the upstream flattened spelling (`u_1`, `y_2_1`, `yIdx_3`, `index`,
//! `table_2_3`) for a class group the corpus does not reach. The CXF import resolves it, and the
//! local names of the connectors it bound at each port index must equal both the hand-written list
//! and the names `class_ports` gives for the same parameters. Nothing here derives a connector
//! name from `class_ports` itself, so a wrong naming rule cannot agree with itself.

use oce_api::{Value, class_ports, param_element_name};

/// A parameter node of the hand-written document.
enum Param {
    Integer(&'static str, i64),
    Real(&'static str, f64),
    Boolean(&'static str, bool),
    /// A preserved array: label (`k[3]`), `sizeOfDimensions` (`(3)`), Real elements row-major.
    Array(&'static str, &'static str, Vec<f64>),
}

const BASE: &str = "http://example.org#doc";

fn real_literal(value: f64) -> String {
    format!(
        "{{ \"@value\": \"{value:?}\", \"@type\": \"http://www.w3.org/2001/XMLSchema#double\" }}"
    )
}

/// One block of `class` with `params`, its inputs and outputs named exactly as given, every
/// input driven by a `Sources.Constant` of its kind (so single assignment holds without a
/// boundary connector replacing the port's own identity).
fn document(
    class: &str,
    params: &[Param],
    inputs: &[(&str, &str)],
    outputs: &[(&str, &str)],
) -> String {
    let mut nodes = Vec::new();
    let mut members = vec![format!("{{ \"@id\": \"{BASE}.blk\" }}")];
    let mut parameter_ids = Vec::new();
    for param in params {
        let (name, node) = match param {
            Param::Integer(name, v) => (
                *name,
                format!(
                    "\"@type\": \"S231:Parameter\", \"S231:isOfDataType\": {{ \"@id\": \
                     \"S231:Integer\" }}, \"S231:value\": {v}"
                ),
            ),
            Param::Real(name, v) => (
                *name,
                format!(
                    "\"@type\": \"S231:Parameter\", \"S231:isOfDataType\": {{ \"@id\": \
                     \"S231:Real\" }}, \"S231:value\": {}",
                    real_literal(*v)
                ),
            ),
            Param::Boolean(name, v) => (
                *name,
                format!(
                    "\"@type\": \"S231:Parameter\", \"S231:isOfDataType\": {{ \"@id\": \
                     \"S231:Boolean\" }}, \"S231:value\": {v}"
                ),
            ),
            Param::Array(label, size, elements) => {
                let rank = size.matches(',').count() + 1;
                let literals: Vec<String> = elements.iter().map(|v| real_literal(*v)).collect();
                (
                    label.split('[').next().unwrap(),
                    format!(
                        "\"S231:label\": \"{label}\", \"S231:isArray\": true, \
                         \"S231:numberDimensions\": {rank}, \"S231:sizeOfDimensions\": \
                         \"{size}\", \"S231:value\": [{}]",
                        literals.join(", ")
                    ),
                )
            }
        };
        parameter_ids.push(format!("{{ \"@id\": \"{BASE}.blk.{name}\" }}"));
        nodes.push(format!("{{ \"@id\": \"{BASE}.blk.{name}\", {node} }}"));
    }
    let mut input_ids = Vec::new();
    for (name, kind) in inputs {
        input_ids.push(format!("{{ \"@id\": \"{BASE}.blk.{name}\" }}"));
        nodes.push(format!(
            "{{ \"@id\": \"{BASE}.blk.{name}\", \"@type\": \"S231:{kind}Input\", \
             \"S231:isOfDataType\": {{ \"@id\": \"S231:{kind}\" }} }}"
        ));
        let (family, value) = match *kind {
            "Real" => ("Reals", "1.0".to_owned()),
            "Integer" => ("Integers", "1".to_owned()),
            _ => ("Logical", "true".to_owned()),
        };
        let driver = format!("{BASE}.drv_{name}");
        members.push(format!("{{ \"@id\": \"{driver}\" }}"));
        nodes.push(format!(
            "{{ \"@id\": \"{driver}\", \"@type\": \
             \"http://example.org#Buildings.Controls.OBC.CDL.{family}.Sources.Constant\", \
             \"S231:hasParameter\": [{{ \"@id\": \"{driver}.k\" }}], \
             \"S231:hasOutput\": [{{ \"@id\": \"{driver}.y\" }}] }}, \
             {{ \"@id\": \"{driver}.k\", \"@type\": \"S231:Parameter\", \
             \"S231:isOfDataType\": {{ \"@id\": \"S231:{kind}\" }}, \"S231:value\": {value} }}, \
             {{ \"@id\": \"{driver}.y\", \"@type\": \"S231:{kind}Output\", \
             \"S231:isOfDataType\": {{ \"@id\": \"S231:{kind}\" }}, \
             \"S231:isConnectedTo\": {{ \"@id\": \"{BASE}.blk.{name}\" }} }}"
        ));
    }
    let mut output_ids = Vec::new();
    for (name, kind) in outputs {
        output_ids.push(format!("{{ \"@id\": \"{BASE}.blk.{name}\" }}"));
        nodes.push(format!(
            "{{ \"@id\": \"{BASE}.blk.{name}\", \"@type\": \"S231:{kind}Output\", \
             \"S231:isOfDataType\": {{ \"@id\": \"S231:{kind}\" }} }}"
        ));
    }
    format!(
        "{{ \"@context\": {{ \"S231\": \"http://data.ashrae.org/S231#\" }}, \"@graph\": [\
         {{ \"@id\": \"{BASE}\", \"@type\": \"S231:Block\", \"S231:containsBlock\": [{}] }}, \
         {{ \"@id\": \"{BASE}.blk\", \
            \"@type\": \"http://example.org#Buildings.Controls.OBC.{class}\", \
            \"S231:hasParameter\": [{}], \"S231:hasInput\": [{}], \"S231:hasOutput\": [{}] }}, \
         {} ] }}",
        members.join(", "),
        parameter_ids.join(", "),
        input_ids.join(", "),
        output_ids.join(", "),
        nodes.join(", ")
    )
}

/// The block under test as the import resolved it: its flattened parameters in import order and
/// the local names of the connectors bound at each input and output index.
struct Imported {
    params: Vec<(String, Value)>,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

fn import(document: &str) -> Imported {
    let (model, _) = oce_cxf::import_cxf(document.as_bytes(), &oce_cxf::ResolveOptions::default())
        .unwrap_or_else(|error| panic!("import refused: {error:?}\n{document}"));
    let block = model
        .blocks
        .iter()
        .find(|block| block.instance_iri.as_deref() == Some(&format!("{BASE}.blk")[..]))
        .expect("the block under test");
    let local = |ids: &[oce_model::ConnectorId]| -> Vec<String> {
        ids.iter()
            .map(|id| {
                let iri = model.connectors[id.0 as usize]
                    .iri
                    .as_deref()
                    .expect("authored");
                iri.strip_prefix(&format!("{BASE}.blk."))
                    .expect("own connector")
                    .to_owned()
            })
            .collect()
    };
    Imported {
        params: block
            .params
            .values
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect(),
        inputs: local(&block.inputs),
        outputs: local(&block.outputs),
    }
}

/// Import the hand-written document, then require the bound connectors, the hand-written lists
/// and `class_ports` on the imported parameters to agree, index by index.
fn check(class: &str, params: &[Param], inputs: &[(&str, &str)], outputs: &[(&str, &str)]) {
    let imported = import(&document(class, params, inputs, outputs));
    let written = |side: &[(&str, &str)]| -> Vec<String> {
        side.iter().map(|(name, _)| (*name).to_owned()).collect()
    };
    assert_eq!(
        imported.inputs,
        written(inputs),
        "{class}: import input order"
    );
    assert_eq!(
        imported.outputs,
        written(outputs),
        "{class}: import output order"
    );
    let values: Vec<(&str, Value)> = imported
        .params
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let ports = class_ports(class, &values).unwrap_or_else(|error| panic!("{class}: {error}"));
    let names = |side: &[oce_api::ClassPort]| -> Vec<String> {
        side.iter().map(|port| port.name.clone()).collect()
    };
    assert_eq!(names(&ports.inputs), imported.inputs, "{class}: inputs");
    assert_eq!(names(&ports.outputs), imported.outputs, "{class}: outputs");
}

const R: &str = "Real";
const I: &str = "Integer";
const B: &str = "Boolean";

fn require_port_name_mismatch(doc: &str) -> String {
    let Err(oce_cxf::CxfError::Validation { 0: diagnostics, .. }) =
        oce_cxf::import_cxf(doc.as_bytes(), &Default::default())
    else {
        panic!("expected a port-name refusal");
    };
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("expected one port-name refusal, got {diagnostics:?}")
    };
    assert!(diagnostic.is_error());
    assert_eq!(diagnostic.code, oce_api::DiagCode::PortNameMismatch);
    assert_eq!(
        diagnostic.subject.as_deref(),
        Some("http://example.org#doc.blk")
    );
    assert!(diagnostic.message.len() < 512);
    diagnostic.message.clone()
}

#[test]
fn a_misnamed_scalar_on_either_side_is_refused_even_without_any_name_match() {
    let leaf = |input, output| {
        document(
            "CDL.Reals.MultiplyByParameter",
            &[Param::Real("k", 2.0)],
            &[(input, R)],
            &[(output, R)],
        )
    };
    for (input, output) in [("u2", "y"), ("u", "y2"), ("out0", "y"), ("u", "in0")] {
        require_port_name_mismatch(&leaf(input, output));
    }
    let positional = import(&leaf("in0", "out0"));
    assert_eq!(positional.inputs, ["in0"]);
    assert_eq!(positional.outputs, ["out0"]);
}

#[test]
fn positional_and_mixed_vector_exports_reimport_with_the_same_wiring() {
    for names in [["in0", "in1"], ["in0", "u_2"], ["u_1", "in1"]] {
        let doc = document(
            "CDL.Reals.MultiSum",
            &[Param::Integer("nin", 2)],
            &[(names[0], R), (names[1], R)],
            &[("out0", R)],
        );
        let mut original = oce_api::Engine::new();
        let _ = original.load_cxf(doc.as_bytes()).unwrap();
        let exported = original.export_cxf().unwrap();
        let bound = import(std::str::from_utf8(&exported.bytes).unwrap());
        assert_eq!(bound.inputs, names);
        assert_eq!(bound.outputs, ["out0"]);
        let mut reimported = oce_api::Engine::new();
        let _ = reimported.load_cxf(&exported.bytes).unwrap();
        assert_eq!(
            reimported.content_id().unwrap(),
            original.content_id().unwrap()
        );
    }
}

#[test]
fn a_partly_migrated_vector_cannot_bind_by_position() {
    for names in [["u1", "u_2"], ["u_1", "u2"], ["in1", "u_2"], ["u_2", "in1"]] {
        let doc = document(
            "CDL.Reals.MultiSum",
            &[Param::Integer("nin", 2)],
            &names.map(|name| (name, R)),
            &[("y", R)],
        );
        let message = require_port_name_mismatch(&doc);
        let missing = if names.contains(&"u_2") { "u_1" } else { "u_2" };
        assert!(
            message.contains(&format!("expected `{missing}`")),
            "{message}"
        );
    }
}

#[test]
fn invalid_vector_indices_are_refused_without_work_proportional_to_the_claimed_index() {
    let long = format!("u_{}", "9".repeat(65_536));
    let start = std::time::Instant::now();
    for name in [
        "u1",
        "u_",
        "u_0",
        "u_01",
        "u_1_",
        "u_１",
        "u_999999999",
        "u_18446744073709551616",
        &long,
    ] {
        let doc = document(
            "CDL.Reals.MultiSum",
            &[Param::Integer("nin", 1)],
            &[("in0", R)],
            &[("y", R)],
        )
        .replace(".blk.in0", &format!(".blk.{name}"));
        require_port_name_mismatch(&doc);
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn a_port_and_parameter_with_distinct_iris_cannot_share_an_instance_local_name() {
    for (class, inputs, collision) in [
        ("CDL.Reals.Add", ["u1", "u2"], "u1"),
        ("CDL.Reals.MultiSum", ["u_1", "u_2"], "u_1"),
        ("CDL.Reals.MultiSum", ["u_1", "u_2"], "y"),
    ] {
        let mut params = vec![Param::Integer("shadow", 1)];
        if class == "CDL.Reals.MultiSum" {
            params.push(Param::Integer("nin", 2));
        }
        let doc = document(class, &params, &inputs.map(|name| (name, R)), &[("y", R)])
            .replace(".blk.shadow", &format!(".elsewhere.{collision}"));
        let Err(oce_cxf::CxfError::Validation { 0: diagnostics, .. }) =
            oce_cxf::import_cxf(doc.as_bytes(), &Default::default())
        else {
            panic!("colliding parameter `{collision}` must be refused");
        };
        let [d] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}")
        };
        assert_eq!(d.code, oce_api::DiagCode::ArrayFlattenCollision);
        assert_eq!(d.subject.as_deref(), Some("http://example.org#doc.blk"));
        assert!(d.message.contains(&format!("`{collision}`")), "{d:?}");
    }
}

#[test]
fn reversing_colliding_layout_parameters_preserves_the_complete_diagnostic() {
    let source = document(
        "CDL.Reals.MultiSum",
        &[
            Param::Integer("nin", 2),
            Param::Integer("first", 1),
            Param::Integer("second", 1),
        ],
        &[("u_1", R), ("u_2", R)],
        &[("y", R)],
    )
    .replace(".blk.first", ".elsewhere.u_1")
    .replace(".blk.second", ".elsewhere.u_2");
    let mut doc: serde_json::Value = serde_json::from_str(&source).unwrap();
    let expected = oce_api::Diagnostic::error(
        oce_api::DiagCode::ArrayFlattenCollision,
        "`CDL.Reals.MultiSum`: colliding local name `u_1`",
    )
    .with_subject(format!("{BASE}.blk"));
    let check = |doc: &serde_json::Value| {
        let bytes = serde_json::to_vec(doc).unwrap();
        let Err(oce_cxf::CxfError::Validation { 0: diagnostics, .. }) =
            oce_cxf::import_cxf(&bytes, &Default::default())
        else {
            panic!("expected a layout namespace collision");
        };
        assert_eq!(diagnostics.as_slice(), std::slice::from_ref(&expected));
    };
    check(&doc);
    doc["@graph"][1]["S231:hasParameter"]
        .as_array_mut()
        .unwrap()
        .reverse();
    check(&doc);
}

#[test]
fn binding_errors_display_the_owner_as_an_identifier() {
    let owner = format!("{BASE}.{}\u{200b}{}", "a".repeat(80), "b".repeat(520));
    let mismatch = document("CDL.Reals.Add", &[], &[("bad", R), ("u2", R)], &[("y", R)]);
    let collision = document(
        "CDL.Reals.Add",
        &[Param::Integer("shadow", 1)],
        &[("u1", R), ("u2", R)],
        &[("y", R)],
    )
    .replace(".blk.shadow", ".elsewhere.u1");
    let shown = format!("{}…", &owner[..509]).replace('\u{200b}', "\\u{200B}");
    for (doc, code) in [
        (mismatch, oce_api::DiagCode::PortNameMismatch),
        (collision, oce_api::DiagCode::ArrayFlattenCollision),
    ] {
        let doc = doc.replace(&format!("{BASE}.blk"), &owner);
        let Err(oce_cxf::CxfError::Validation { 0: diagnostics, .. }) =
            oce_cxf::import_cxf(doc.as_bytes(), &Default::default())
        else {
            panic!("expected a binding refusal")
        };
        let [finding] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}")
        };
        assert_eq!(finding.code, code);
        assert_eq!(finding.subject.as_deref(), Some(shown.as_str()));
    }
}

#[test]
fn hand_wired_weighted_sum_preserves_indices_boundary_values_and_identity() {
    let inputs = [("u_1", R), ("u_2", R)];
    let mut doc: serde_json::Value = serde_json::from_str(&document(
        "CDL.Reals.MultiSum",
        &[
            Param::Integer("nin", 2),
            Param::Array("k[2]", "(2)", vec![2.0, 5.0]),
        ],
        &inputs,
        &[("y", R)],
    ))
    .unwrap();
    // Driver identities and the boundary name are independent of the connector spelling.
    let mut text = doc.to_string();
    for ((name, _), driver) in inputs.iter().zip(["cold", "warm"]) {
        text = text.replace(&format!("drv_{name}"), driver);
    }
    doc = serde_json::from_str(&text).unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    for node in nodes.iter_mut() {
        match node["@id"].as_str().unwrap() {
            "http://example.org#doc.cold.k" => node["S231:value"] = 3.0.into(),
            "http://example.org#doc.warm.k" => node["S231:value"] = 7.0.into(),
            "http://example.org#doc" => {
                node["S231:hasOutput"] = serde_json::json!({"@id": "http://example.org#doc.total"})
            }
            "http://example.org#doc.blk.y" => {
                node["S231:isConnectedTo"] =
                    serde_json::json!({"@id": "http://example.org#doc.total"})
            }
            _ => {}
        }
    }
    nodes.push(serde_json::json!({"@id": "http://example.org#doc.total", "@type": "S231:RealOutput", "S231:isOfDataType":{"@id":"S231:Real"}}));
    let mut engine = oce_api::Engine::new();
    let _ = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let topology = engine.topology();
    let block = topology
        .blocks
        .iter()
        .find(|b| b.class_iri.as_ref() == "CDL.Reals.MultiSum")
        .unwrap();
    for (index, driver) in ["cold", "warm"].iter().enumerate() {
        let edge = topology
            .connections
            .iter()
            .find(|edge| edge.to == block.inputs[index])
            .unwrap();
        assert_eq!(edge.from.as_ref(), format!("{BASE}.{driver}.y"));
    }
    let frame = engine.prepare_frame(0.0, &[]).unwrap();
    engine.execute_frame(frame).unwrap();
    assert!(matches!(
        engine.get_output("http://example.org#doc.total"),
        Ok(Value::Real(41.0))
    ));
    assert_eq!(
        engine.content_id().unwrap().to_string(),
        "oce:canon1:6c4c3ecffbaffdbfea9360966525635d8fc49d261ed622290e6856dd38ae5ce7"
    );
    let named = doc.to_string();
    let mixed = named.replace(".blk.u_2\"", ".blk.in1\"");
    let markers = mixed
        .replace(".blk.u_1\"", ".blk.in0\"")
        .replace(".y\"", ".out0\"");
    for spelling in [mixed, markers] {
        let mut other = oce_api::Engine::new();
        let _ = other.load_cxf(spelling.as_bytes()).unwrap();
        assert_eq!(other.content_id().unwrap(), engine.content_id().unwrap());
    }
}

#[test]
fn lexicographically_sorted_vector_inputs_bind_in_numeric_order() {
    let names: Vec<_> = (1..=10).map(|i| format!("u_{i}")).collect();
    let mut written: Vec<_> = names.iter().map(|n| (n.as_str(), R)).collect();
    written.sort_unstable();
    assert_eq!(written[1].0, "u_10");
    let imported = import(&document(
        "CDL.Reals.MultiSum",
        &[Param::Integer("nin", 10)],
        &written,
        &[("y", R)],
    ));
    assert_eq!(imported.inputs, names);
}

#[test]
fn singleton_time_table_requires_its_vector_element_name() {
    let migrated = include_str!(
        "../../oce-cxf/tests/fixtures/composite_contract/accepted/leaf_array_parameter_conditional_member.jsonld"
    );
    let mut engine = oce_api::Engine::new();
    let _ = engine.load_cxf(migrated.as_bytes()).unwrap();
    let old = migrated.replace(".con.y_1\"", ".con.y\"");
    let Err(oce_cxf::CxfError::Validation { 0: diagnostics, .. }) =
        oce_cxf::import_cxf(old.as_bytes(), &Default::default())
    else {
        panic!("legacy singleton must be refused");
    };
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == oce_api::DiagCode::PortNameMismatch)
    );
}

#[test]
fn vector_replicators_name_their_output_matrix_row_major() {
    for (class, kind) in [
        ("CDL.Routing.RealVectorReplicator", R),
        ("CDL.Routing.IntegerVectorReplicator", I),
        ("CDL.Routing.BooleanVectorReplicator", B),
    ] {
        check(
            class,
            &[Param::Integer("nin", 2), Param::Integer("nout", 3)],
            &[("u_1", kind), ("u_2", kind)],
            &[
                ("y_1_1", kind),
                ("y_1_2", kind),
                ("y_2_1", kind),
                ("y_2_2", kind),
                ("y_3_1", kind),
                ("y_3_2", kind),
            ],
        );
    }
}

#[test]
fn matrix_reductions_name_their_input_matrix_and_reduced_vector() {
    let cells = [
        ("u_1_1", R),
        ("u_1_2", R),
        ("u_1_3", R),
        ("u_2_1", R),
        ("u_2_2", R),
        ("u_2_3", R),
    ];
    for (class, flag) in [
        ("CDL.Reals.MatrixMax", "rowMax"),
        ("CDL.Reals.MatrixMin", "rowMin"),
    ] {
        let shape = |by_row| {
            vec![
                Param::Integer("nRow", 2),
                Param::Integer("nCol", 3),
                Param::Boolean(flag, by_row),
            ]
        };
        check(class, &shape(true), &cells, &[("y_1", R), ("y_2", R)]);
        check(
            class,
            &shape(false),
            &cells,
            &[("y_1", R), ("y_2", R), ("y_3", R)],
        );
    }
}

#[test]
fn sort_names_both_output_vectors() {
    check(
        "CDL.Reals.Sort",
        &[Param::Integer("nin", 3)],
        &[("u_1", R), ("u_2", R), ("u_3", R)],
        &[
            ("y_1", R),
            ("y_2", R),
            ("y_3", R),
            ("yIdx_1", I),
            ("yIdx_2", I),
            ("yIdx_3", I),
        ],
    );
}

#[path = "class_ports_import/extractors.rs"]
mod extractors;

#[test]
fn vector_filters_and_extract_signals_name_both_vectors() {
    for (class, kind) in [
        ("CDL.Routing.RealVectorFilter", R),
        ("CDL.Routing.IntegerVectorFilter", I),
        ("CDL.Routing.BooleanVectorFilter", B),
    ] {
        check(
            class,
            &[
                Param::Integer("nin", 3),
                Param::Integer("nout", 2),
                Param::Boolean("msk_2", false),
            ],
            &[("u_1", kind), ("u_2", kind), ("u_3", kind)],
            &[("y_1", kind), ("y_2", kind)],
        );
    }
    for (class, kind) in [
        ("CDL.Routing.IntegerExtractSignal", I),
        ("CDL.Routing.BooleanExtractSignal", B),
    ] {
        check(
            class,
            &[
                Param::Integer("nin", 2),
                Param::Integer("nout", 3),
                Param::Integer("extract_1", 2),
                Param::Integer("extract_3", 1),
            ],
            &[("u_1", kind), ("u_2", kind)],
            &[("y_1", kind), ("y_2", kind), ("y_3", kind)],
        );
    }
}

#[test]
fn integer_sums_and_logical_reductions_name_the_input_vector() {
    check(
        "CDL.Integers.MultiSum",
        &[Param::Integer("nin", 2)],
        &[("u_1", I), ("u_2", I)],
        &[("y", I)],
    );
    check(
        "CDL.Logical.MultiAnd",
        &[Param::Integer("nin", 3)],
        &[("u_1", B), ("u_2", B), ("u_3", B)],
        &[("y", B)],
    );
    check(
        "CDL.Routing.IntegerScalarReplicator",
        &[Param::Integer("nout", 2)],
        &[("u", I)],
        &[("y_1", I), ("y_2", I)],
    );
}

#[test]
fn time_tables_have_a_positional_catalog_row_but_bind_configured_outputs_by_name() {
    // A 2 x 3 table: a time column and two value columns, so outputs `y_1`, `y_2`.
    let table = |values: [f64; 4]| {
        vec![
            Param::Real("table_1_1", 0.0),
            Param::Real("table_1_2", values[0]),
            Param::Real("table_1_3", values[1]),
            Param::Real("table_2_1", 1.0),
            Param::Real("table_2_2", values[2]),
            Param::Real("table_2_3", values[3]),
        ]
    };
    for (class, kind, values) in [
        ("CDL.Reals.Sources.TimeTable", R, [0.5, 1.5, 2.5, 3.5]),
        ("CDL.Integers.Sources.TimeTable", I, [1.0, 2.0, 3.0, 4.0]),
        ("CDL.Logical.Sources.TimeTable", B, [0.0, 1.0, 1.0, 0.0]),
    ] {
        let row = oce_api::catalog()
            .iter()
            .find(|e| e.class_path == class)
            .unwrap();
        assert_eq!(
            row.naming,
            oce_api::CatalogPortNaming::Positional,
            "{class}"
        );
        assert!(!row.width_driven, "{class}");
        assert!(row.inputs.is_empty(), "{class}");
        assert_eq!(row.outputs.len(), 1, "{class}");
        assert_eq!(row.outputs[0].name, None, "{class}");

        let mut params = table(values);
        if kind != R {
            params.push(Param::Real("period", 10.0));
        }
        check(class, &params, &[], &[("y_1", kind), ("y_2", kind)]);
        let reversed = document(class, &params, &[], &[("y_2", kind), ("y_1", kind)]);
        assert_eq!(import(&reversed).outputs, ["y_1", "y_2"], "{class}");
    }
}

#[test]
fn preserved_arrays_import_under_the_expanded_template_names() {
    // The connectors are written by hand; the parameter names are minted by the import from the
    // preserved arrays and must equal the catalog templates' expansion, row-major.
    let k = import(&document(
        "CDL.Reals.MultiSum",
        &[
            Param::Integer("nin", 3),
            Param::Array("k[3]", "(3)", vec![0.5, 1.5, 2.5]),
        ],
        &[("u_1", R), ("u_2", R), ("u_3", R)],
        &[("y", R)],
    ));
    let minted: Vec<&str> = k
        .params
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| *name != "nin")
        .collect();
    let spelled: Vec<String> = (1..=3)
        .map(|i| param_element_name("k_<i>", &[i]).unwrap())
        .collect();
    assert_eq!(minted, spelled);

    let gain = import(&document(
        "CDL.Reals.MatrixGain",
        &[Param::Array(
            "K[2,3]",
            "(2, 3)",
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        )],
        &[("u_1", R), ("u_2", R), ("u_3", R)],
        &[("y_1", R), ("y_2", R)],
    ));
    let minted: Vec<&str> = gain
        .params
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("K_"))
        .collect();
    let mut spelled = Vec::new();
    for row in 1..=2 {
        for col in 1..=3 {
            spelled.push(param_element_name("K_<row>_<col>", &[row, col]).unwrap());
        }
    }
    assert_eq!(minted, spelled, "row-major, last index fastest");
    // And the hand-written connectors are the ones `class_ports` names for those parameters.
    check(
        "CDL.Reals.MatrixGain",
        &[Param::Array(
            "K[2,3]",
            "(2, 3)",
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        )],
        &[("u_1", R), ("u_2", R), ("u_3", R)],
        &[("y_1", R), ("y_2", R)],
    );
}
