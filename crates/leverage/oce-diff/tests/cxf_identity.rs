//! Identity at the CXF level (issue #666): the root prefix, what is refused and why, the unnamed
//! block, and topologies no load writes.
//!
//! The adapter takes any `Topology`, and its fields are public: a test edits a loaded document's
//! topology to reach what no public load path produces (a block with no instance IRI, a path
//! naming no port, a block whose ports cannot be named). That is the only way to the unnamed
//! block, which the facade spells `b<id>` (issue #701, owner-accepted).

mod support;

use oce_api::{Engine, Topology};
use oce_diff::{
    DiffError, DiffOptions, Note, Side, diff_topology, diff_topology_with_ids, render_text,
};
use serde_json::json;

use support::loaded::{
    Loaded, compare_loaded, compare_topologies, emitted, emitted_under, load, loaded, refusal,
    reordered,
};

/// The worked example (c)'s reference: five blocks, two inputs, one output.
fn plant() -> oce_author::Sequence {
    support::example("plant_reset").0
}

fn json(base: &Topology, head: &Topology) -> serde_json::Value {
    support::json(&compare_topologies(base, head))
}

#[test]
fn two_instance_namespaces_with_one_graph_are_graph_equal() {
    let first = load(&emitted(&plant()));
    let second = load(&emitted_under(&plant(), "http://example.com/plants#"));
    assert_ne!(first.topology.model_id, second.topology.model_id);
    assert_eq!(first.id, second.id);
    let diff = compare_loaded(&first, &second);
    assert!(
        diff.summary.equal && diff.summary.graph_equal,
        "{}",
        diff.to_json()
    );
    assert_eq!(diff.summary.blocks.by_name, 5);
    assert_eq!(diff.base, diff.head);
}

#[test]
fn a_permuted_graph_diffs_empty_with_no_reordered_entry() {
    let bytes = emitted(&plant());
    let (original, permuted) = (load(&bytes), load(&reordered(&bytes)));
    let order = |loaded: &Loaded| -> Vec<String> {
        let blocks = loaded.topology.blocks.iter();
        blocks
            .map(|block| block.instance_path.to_string())
            .collect()
    };
    assert_ne!(order(&original), order(&permuted), "the loader order moved");
    let diff = compare_loaded(&original, &permuted);
    assert!(diff.summary.equal, "{}", diff.to_json());
    assert!(!diff.to_json().contains("reordered"));
}

/// The emitted plant with the IRIs of `name` (a block and its ports, or a boundary) moved into
/// another namespace. It still loads: the loader does not check the convention.
fn moved(name: &str) -> Loaded {
    let text = String::from_utf8(emitted(&plant())).expect("UTF-8");
    let from = format!("urn:oce:author:chw_plant_reset.{name}");
    assert!(text.contains(&format!("\"{from}\"")));
    load(
        text.replace(&from, &format!("http://other.org#chw_plant_reset.{name}"))
            .as_bytes(),
    )
}

#[test]
fn a_block_outside_the_root_is_refused_on_the_side_it_is_on() {
    let good = load(&emitted(&plant()));
    let bad = moved("sel");
    let outside = |side| DiffError::OutsideRoot {
        side,
        root: "urn:oce:author:chw_plant_reset".to_owned(),
        path: "http://other.org#chw_plant_reset.sel".to_owned(),
        delimiter: None,
    };
    assert_eq!(refusal(&bad.topology, &good.topology), outside(Side::Base));
    assert_eq!(refusal(&good.topology, &bad.topology), outside(Side::Head));
    // Base is checked first.
    assert_eq!(refusal(&bad.topology, &bad.topology), outside(Side::Base));
    let error = refusal(&good.topology, &bad.topology);
    assert_eq!(error.code(), "outside-root");
    assert_eq!(
        error.to_string(),
        "head: `http://other.org#chw_plant_reset.sel` is not named under the root `urn:oce:author:chw_plant_reset`"
    );
}

#[test]
fn a_boundary_outside_the_root_is_refused() {
    let good = load(&emitted(&plant()));
    for name in ["uReq", "TChiWatSupSet"] {
        let bad = moved(name);
        match refusal(&good.topology, &bad.topology) {
            DiffError::OutsideRoot { side, path, .. } => {
                assert_eq!(side, Side::Head);
                assert_eq!(path, format!("http://other.org#chw_plant_reset.{name}"));
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn an_exported_document_keeps_its_id_and_is_refused_as_outside_its_root() {
    let original = load(&emitted(&plant()));
    let export = original.engine.export_cxf().expect("the model exports");
    export.complete().expect("the export is complete");
    let exported = load(&export.bytes);
    assert_eq!(exported.id, original.id);
    assert_eq!(
        exported.topology.model_id.as_str(),
        "urn:open-control:cxf-export:root"
    );
    match refusal(&original.topology, &exported.topology) {
        DiffError::OutsideRoot {
            side,
            root,
            path,
            delimiter,
        } => {
            assert_eq!(delimiter, None);
            assert_eq!(side, Side::Head);
            assert_eq!(root, "urn:open-control:cxf-export:root");
            assert!(
                path.starts_with("urn:oce:author:chw_plant_reset."),
                "{path}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_name_is_what_follows_the_root_and_one_dot_and_is_never_empty_nor_delimited() {
    let good = load(&emitted(&plant())).topology;
    let root = good.model_id.as_str().to_owned();
    for (path, delimiter) in [
        (root.clone(), None),
        (format!("{root}."), None),
        (format!("{root}x.sel"), None),
        (format!("{root}/sel"), None),
        (format!("x{root}.sel"), None),
        (format!("{root}.x/sel"), Some('/')),
        (format!("{root}.x#sel"), Some('#')),
        (format!("{root}.x:sel"), Some(':')),
        (format!("{root}.sel/"), Some('/')),
        (format!("{root}.a:b/c"), Some(':')),
    ] {
        let mut bad = good.clone();
        bad.blocks[4].instance_path = path.as_str().into();
        let error = refusal(&good, &bad);
        assert!(
            matches!(
                &error,
                DiffError::OutsideRoot { path: refused, delimiter: found, .. }
                    if *refused == path && *found == delimiter
            ),
            "{path}: {error:?}"
        );
    }
    // A name may hold dots of its own: a flattened nested block is `<root>.<sub>.<block>`.
    let mut nested = good.clone();
    nested.blocks[4].instance_path = format!("{root}.sub.sel").into();
    let diff = json(&good, &nested);
    assert_eq!(diff["graph"][0]["subject"], json!("sub.sel"));
    assert_eq!(diff["graph"][0]["from"], json!("sel"));
}

/// The plant's topology with the block `sel` spelled as an unnamed block.
fn unnamed(spelling: &str) -> Topology {
    let mut topology = load(&emitted(&plant())).topology;
    let sel = topology
        .blocks
        .iter_mut()
        .find(|block| block.instance_path.ends_with(".sel"))
        .expect("the switch");
    sel.instance_path = spelling.into();
    topology
}

#[test]
fn an_unnamed_block_is_matched_only_by_the_rename_pass() {
    let named = load(&emitted(&plant())).topology;
    let unnamed_head = unnamed("b4");
    let diff = json(&named, &unnamed_head);
    assert_eq!(
        diff["graph"],
        json!([{ "kind": "renamed", "subject": "b4", "from": "sel",
                 "class": "CDL.Reals.Switch", "params": [], "confidence": "exact" }])
    );
    assert_eq!(diff["notes"], json!(["unnamed-blocks"]));
    assert_eq!(diff["summary"]["graph_equal"], false);
    assert_eq!(diff["summary"]["blocks"]["by_name"], 4);
    // The same spelling on both sides is still no identity: loader order names no block.
    let both = json(&unnamed_head, &unnamed_head);
    assert_eq!(
        both["summary"]["blocks"],
        json!({ "by_name": 4, "renamed": 1, "base_only": 0, "head_only": 0 })
    );
    assert_eq!(both["notes"], json!(["unnamed-blocks"]));
    // On the base side too.
    let back = json(&unnamed_head, &named);
    assert_eq!(back["graph"][0]["subject"], json!("sel"));
    assert_eq!(back["graph"][0]["from"], json!("b4"));
    // With the pass off it is removed and added.
    let mut options = DiffOptions::default();
    options.renames = false;
    let off = diff_topology(&named, &unnamed_head, &options).expect("diffs");
    assert_eq!(off.notes, [Note::RenamePassOff, Note::UnnamedBlocks]);
    assert_eq!(
        (off.summary.blocks.base_only, off.summary.blocks.head_only),
        (1, 1)
    );
}

#[test]
fn an_unnamed_block_the_rename_pass_cannot_match_is_removed_and_added() {
    let named = load(&emitted(&plant())).topology;
    // `hold` has parameters: change one and the pass's gate refuses the pair.
    let mut head = named.clone();
    let hold = head
        .blocks
        .iter_mut()
        .find(|block| block.instance_path.ends_with(".hold"))
        .expect("the delay");
    hold.instance_path = "b1".into();
    hold.params[0].1 = oce_api::Value::Real(301.0);
    let diff = json(&named, &head);
    let kinds: Vec<(String, String)> = support::kinds(&diff["graph"]);
    assert_eq!(
        kinds,
        [
            ("added".to_owned(), "b1".to_owned()),
            ("removed".to_owned(), "hold".to_owned()),
            ("rewired".to_owned(), "sel.u2".to_owned())
        ]
    );
    assert_eq!(diff["notes"], json!(["unnamed-blocks"]));
}

#[test]
fn only_b_and_decimal_digits_spell_an_unnamed_block() {
    let named = load(&emitted(&plant())).topology;
    for spelling in ["b0", "b12", "b4294967295"] {
        assert_eq!(
            json(&named, &unnamed(spelling))["notes"],
            json!(["unnamed-blocks"])
        );
    }
    for spelling in ["b", "B4", "c4", "b4x", "bx4", " b4", "b-4"] {
        let error = refusal(&named, &unnamed(spelling));
        assert_eq!(error.code(), "outside-root", "{spelling}");
    }
}

#[test]
fn a_block_whose_ports_cannot_be_named_is_refused() {
    let good = load(&emitted(&plant())).topology;
    type Break = fn(&mut oce_api::TopologyBlock);
    let breaks: [(&str, Break); 4] = [
        ("an unknown class", |block| {
            block.class_iri = "CDL.Reals.Nothing".into()
        }),
        ("an input too many", |block| {
            block.inputs.push("urn:x".into())
        }),
        ("an output too many", |block| {
            block.outputs.push("urn:x".into())
        }),
        ("an input too few", |block| {
            block.inputs.pop();
        }),
    ];
    for (what, break_it) in breaks {
        let mut bad = good.clone();
        break_it(&mut bad.blocks[4]);
        for (side, base, head) in [(Side::Base, &bad, &good), (Side::Head, &good, &bad)] {
            assert_eq!(
                refusal(base, head),
                DiffError::UnresolvedPorts {
                    side,
                    block: "urn:oce:author:chw_plant_reset.sel".to_owned(),
                    class: bad.blocks[4].class_iri.to_string(),
                },
                "{what}"
            );
        }
    }
    let mut bad = good.clone();
    bad.blocks[4].class_iri = "CDL.Reals.Nothing".into();
    let error = refusal(&good, &bad);
    assert_eq!(error.code(), "unresolved-ports");
    assert_eq!(
        error.to_string(),
        "head: the ports of block `urn:oce:author:chw_plant_reset.sel` (CDL.Reals.Nothing) cannot be named"
    );
}

#[test]
fn the_refusal_codes_are_pinned() {
    assert_eq!(
        DiffError::CODES,
        [
            "outside-root",
            "unresolved-ports",
            "unreadable-blob",
            "unexpected-refusal"
        ]
    );
    let errors = [
        DiffError::OutsideRoot {
            side: Side::Base,
            root: String::new(),
            path: String::new(),
            delimiter: None,
        },
        DiffError::UnresolvedPorts {
            side: Side::Base,
            block: String::new(),
            class: String::new(),
        },
        DiffError::UnreadableBlob {
            side: Side::Head,
            refusal: oce_api::BlobError::UnknownClass { class: 0 },
        },
        DiffError::UnexpectedRefusal {
            side: Side::Head,
            message: String::new(),
        },
    ];
    let codes: Vec<&str> = errors.iter().map(DiffError::code).collect();
    assert_eq!(codes, DiffError::CODES);
    assert!(errors[0].to_string().starts_with("base: "));
    let boxed: Box<dyn std::error::Error> = Box::new(errors[1].clone());
    assert!(boxed.to_string().starts_with("base: the ports"));
    assert_eq!(
        errors[2].to_string(),
        "head: the blob has no summary: class 0 is not registered"
    );
    assert!(
        errors[3]
            .to_string()
            .starts_with("head: the facade refused")
    );
}

#[test]
fn a_topology_no_load_writes_is_diffed_without_a_panic() {
    let good = load(&emitted(&plant())).topology;
    // A connection from a path no port carries, and one into a path two ports carry.
    let mut strange = good.clone();
    strange.connections[0].from = "urn:nowhere".into();
    let shared = strange.blocks[4].inputs[0].clone();
    strange.blocks[4].inputs[2].clone_from(&shared);
    let diff = json(&good, &strange);
    assert_eq!(diff["summary"]["graph_equal"], false);
    assert!(diff.to_string().contains("urn:nowhere"), "{diff}");
    // The connection into the shared path names no one port: it is kept as spelled, never given
    // to the first port that carries the path.
    let graph = diff["graph"].as_array().expect("a list");
    assert!(
        graph
            .iter()
            .any(|entry| entry["kind"] == "rewired" && entry["subject"] == json!(shared)),
        "{diff}"
    );
    // A declared output whose driver no port carries, and a pass-through of unknown paths.
    let mut outputs = good.clone();
    outputs.boundary_outputs[0].driver_path = "urn:nowhere".into();
    let diff = json(&good, &outputs);
    assert_eq!(
        diff["graph"],
        json!([{ "kind": "rewired", "subject": "TChiWatSupSet", "old": "sel.y", "new": "urn:nowhere" }])
    );
    let pass = load(&support::loaded::corpus_bytes(
        "crates/oce-cxf/tests/fixtures/pass_through_miniature.jsonld",
    ))
    .topology;
    let mut unknown = pass.clone();
    unknown.pass_through[0].input = "urn:in".into();
    unknown.pass_through[0].output = "urn:out".into();
    let diff = json(&pass, &unknown);
    assert!(diff.to_string().contains("urn:in"), "{diff}");
    // The empty topology of an engine with nothing loaded.
    let empty = Engine::new().topology();
    let nothing = json(&empty, &empty);
    assert_eq!(nothing["summary"]["equal"], true);
    assert_eq!(nothing["base"]["sequence"], json!(""));
    let everything = json(&empty, &good);
    assert_eq!(everything["summary"]["blocks"]["head_only"], 5);
    assert_eq!(everything["head"]["sequence"], json!("chw_plant_reset"));
}

#[test]
fn the_order_of_a_topology_s_lists_changes_nothing() {
    let base = load(&emitted(&plant())).topology;
    let mut head = support::example("plant_reset").1;
    head.name = oce_author::Identifier::unchecked("chw_plant_reset");
    let head = loaded(&head).topology;
    let mut reversed = head.clone();
    reversed.blocks.reverse();
    reversed.connections.reverse();
    reversed.boundary_inputs.reverse();
    reversed.boundary_outputs.reverse();
    for block in &mut reversed.blocks {
        block.params.reverse();
    }
    let expected = compare_topologies(&base, &head);
    assert!(!expected.summary.equal);
    assert_eq!(
        compare_topologies(&base, &reversed).to_json(),
        expected.to_json()
    );
    assert_eq!(
        compare_topologies(&reversed, &base).to_json(),
        compare_topologies(&head, &base).to_json()
    );
}

#[test]
fn the_ids_a_caller_states_never_change_the_result() {
    let base = load(&emitted(&plant()));
    let head = loaded(&support::example("plant_reset").1);
    let options = DiffOptions::default();
    for (b, h) in [(&base, &head), (&base, &base), (&head, &base)] {
        let plain = diff_topology(&b.topology, &h.topology, &options).expect("diffs");
        for (left, right) in [(&b.id, &h.id), (&b.id, &b.id), (&h.id, &b.id)] {
            let stated = diff_topology_with_ids(&b.topology, left, &h.topology, right, &options)
                .expect("diffs");
            assert_eq!(stated, plain);
        }
    }
    // The refusal is the same too.
    let bad = moved("sel");
    let stated =
        diff_topology_with_ids(&base.topology, &base.id, &bad.topology, &base.id, &options);
    assert_eq!(stated, Err(refusal(&base.topology, &bad.topology)));
}

#[test]
fn the_unnamed_blocks_note_has_its_own_header_line() {
    let named = load(&emitted(&plant())).topology;
    let text = render_text(&compare_topologies(&named, &unnamed("b4")));
    assert_eq!(
        text,
        "# oce diff chw_plant_reset -> chw_plant_reset\n\
         # graph differs; parameters not separable; interface equal; metadata not compared\n\
         # blocks: 4 by name, 1 renamed, 0 removed, 0 added\n\
         # unnamed blocks: a block with no instance IRI is spelled b<id> and matched only by the rename pass\n\
         # graph\n\
         > block b4 = CDL.Reals.Switch   # was sel; renamed, exact\n"
    );
}

#[test]
fn a_side_s_sequence_is_its_root_id_after_the_namespace() {
    for (root, sequence) in [
        ("urn:oce:author:chw_plant_reset", "chw_plant_reset"),
        ("http://example.org#g36.source.reheat", "g36.source.reheat"),
        ("http://example.org/plants/reset", "reset"),
        ("synthetic", "synthetic"),
        ("http://example.org/", "http://example.org/"),
        ("urn:x:", "urn:x:"),
    ] {
        let mut topology = Engine::new().topology();
        topology.model_id = oce_api::DomainKey::new(root);
        let diff = compare_topologies(&topology, &Engine::new().topology());
        assert_eq!(diff.base.sequence, sequence, "{root}");
        assert_eq!(diff.head.sequence, "", "{root}");
    }
}

/// The emitted document of a sequence `s` with a gain block `g`, under `namespace`, with every
/// occurrence of `s.g` (the block and its ports) spelled `s.{name}`.
fn gain_named(namespace: &str, names: &[(&str, &str)]) -> Loaded {
    let mut statements = String::from(
        "sequence s\nderived_from none\n\nin u : Real\nout y : Real\nout z : Real\n\n",
    );
    statements.push_str("block a = CDL.Reals.MultiplyByParameter(k = 2.0)\n");
    statements.push_str("block b = CDL.Reals.MultiplyByParameter(k = 3.0)\n\n");
    statements.push_str("u -> a.u\nu -> b.u\na.y -> y\nb.y -> z\n");
    let mut text =
        String::from_utf8(emitted_under(&support::parse(&statements), namespace)).expect("UTF-8");
    for (from, to) in names {
        text = text.replace(
            &format!("{namespace}s.{from}"),
            &format!("{namespace}s.{to}"),
        );
    }
    load(text.as_bytes())
}

#[test]
fn a_delimiter_in_a_name_is_refused_where_the_id_would_name_another_element() {
    // `s.x/a` and `s.y/a`: the id names both `a` and keeps one id; a name here would be `x/a`
    // and `y/a`, a rename. Refused on both sides.
    let ns = "urn:oce:author:";
    let (x, y) = (
        gain_named(ns, &[("a", "x/a")]),
        gain_named(ns, &[("a", "y/a")]),
    );
    assert_eq!(x.id, y.id);
    let error = refusal(&x.topology, &y.topology);
    assert_eq!(
        error,
        DiffError::OutsideRoot {
            side: Side::Base,
            root: "urn:oce:author:s".to_owned(),
            path: "urn:oce:author:s.x/a".to_owned(),
            delimiter: Some('/'),
        }
    );
    assert_eq!(error.code(), "outside-root");
    assert_eq!(
        error.to_string(),
        "base: `urn:oce:author:s.x/a` is under the root `urn:oce:author:s`, but its name holds `/`, which the content id reads as the end of a namespace"
    );
    // `s.a/k` and `s.b/k` under one namespace and under another: the id names the two blocks
    // `k` (twice, so each keeps its whole IRI) and the ids differ, while names here would be
    // equal. Refused.
    let renamed = [("a", "a/k"), ("b", "b/k")];
    let (here, there) = (
        gain_named(ns, &renamed),
        gain_named("http://other.org#", &renamed),
    );
    assert_ne!(here.id, there.id);
    assert_eq!(
        refusal(&here.topology, &there.topology).code(),
        "outside-root"
    );
    // The same documents with plain names: one sequence, one graph, the two ids equal.
    let (plain, plain_there) = (gain_named(ns, &[]), gain_named("http://other.org#", &[]));
    assert_eq!(plain.id, plain_there.id);
    assert!(compare_loaded(&plain, &plain_there).summary.equal);
}

#[test]
fn a_root_moved_to_a_shorter_prefix_keeps_the_id_and_is_another_sequence() {
    // The id never encodes the root id; this level names every element by it. Equal ids do not
    // make an empty diff unless the sequence names are equal too.
    let path = "crates/oce-cxf/tests/fixtures/g36/multizone_vav_relief_fan_group.jsonld";
    let bytes = support::loaded::corpus_bytes(path);
    let original = load(&bytes);
    let root = original.topology.model_id.as_str().to_owned();
    let moved = load(&support::loaded::rerooted(
        &bytes,
        &root,
        "http://example.org#g36.source",
    ));
    assert_eq!(moved.id, original.id);
    let diff = compare_loaded(&original, &moved);
    assert_eq!(
        (diff.base.sequence.as_str(), diff.head.sequence.as_str()),
        ("g36.source.multizone_vav_relief_fan_group", "g36.source")
    );
    assert_eq!(diff.metadata.len(), 1);
    assert_eq!((diff.graph.len(), diff.interface.len()), (470, 40));
    assert_eq!(diff.notes, [Note::NamesDisjoint]);
    assert!(!diff.summary.equal);
}
