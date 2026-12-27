//! Configuration equality, shared-budget and scoped-vocabulary controls.
use super::super::{Exit, Inventory, Report, assembled};
use super::*;
use oce_api::EnumClassId;

#[test]
fn an_explicit_default_is_a_separate_configuration() {
    let mut cache = Cache::default();
    let mut budget = ClassPortsBudget::default();
    let class: Arc<str> = "CDL.Reals.MultiSum".into();
    let mut calls = 0;
    let mut probe = |c: &str, p: &[(&str, Value)]| {
        calls += 1;
        budget.resolve(c, p)
    };
    let omitted = cache.resolve(&class, &[], &mut probe).unwrap();
    let explicit = cache
        .resolve(&class, &[("nin".into(), Value::Integer(0))], &mut probe)
        .unwrap();
    assert_eq!(omitted, explicit);
    assert_eq!(calls, 2);
}

const MIXED: &[u8] = include_bytes!(
    "../../../../../../oce-cxf/tests/fixtures/g36/multizone_vav_return_fan_airflow_tracking.jsonld"
);

#[test]
fn swapping_wire_peers_preserves_counts_but_not_the_durable_mapping() {
    let mut graph: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../../../oce-api/tests/fixtures/content_id/pass_through.jsonld"
    ))
    .unwrap();
    let nodes = graph["@graph"].as_array_mut().unwrap();
    nodes[0]["S231:hasInput"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:z"}));
    nodes[0]["S231:hasOutput"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:q"}));
    nodes
        .push(json!({"@id":"urn:z","@type":"S231:RealInput","S231:isConnectedTo":{"@id":"urn:q"}}));
    nodes.push(json!({"@id":"urn:q","@type":"S231:RealOutput"}));
    let mut engine = oce_api::Engine::new();
    let (_, edition) = engine
        .load_cxf(&serde_json::to_vec(&graph).unwrap())
        .unwrap();
    let dto = edition.model.inventory.unwrap();
    let source = engine.semantic_interface().unwrap();
    let mut topology = engine.topology();
    topology.pass_through.reverse();
    assert!(Links::new(topology.clone(), source, &dto, View::All).is_ok());
    let [one, two] = topology.pass_through.as_mut_slice() else {
        panic!("expected two wires")
    };
    std::mem::swap(&mut one.output, &mut two.output);
    assert!(matches!(
        Links::new(topology, source, &dto, View::All),
        Err(Failure::Inconsistent)
    ));
}

#[test]
fn reciprocal_peers_and_original_slots_are_not_interchangeable() {
    let mut engine = oce_api::Engine::new();
    let (_, edition) = engine.load_cxf(MIXED).unwrap();
    let dto = edition.model.inventory.unwrap();
    let mut source = engine.semantic_interface().unwrap().clone();
    let n = source.endpoints.len();
    let i = source
        .declarations
        .iter()
        .position(|d| d.iri.ends_with(".u1SupFan"))
        .unwrap();
    let j = source
        .declarations
        .iter()
        .position(|d| d.iri.ends_with(".y1RetFan"))
        .unwrap();
    source.declarations[i].links.reverse();
    let ids = &source.declarations[i].links;
    let child = ids.iter().find(|id| (id.0 as usize) < n).unwrap().0 as usize;
    assert!(ids.iter().any(|id| id.0 as usize >= n));
    assert!(Links::new(engine.topology(), &source, &dto, View::Doc).is_ok());
    let mut bad = source.clone();
    bad.endpoints[child] = None;
    // Leave the wire count unchanged: an original hole is not a lowering.
    assert!(matches!(
        Links::new(engine.topology(), &bad, &dto, View::All),
        Err(Failure::Inconsistent)
    ));
    let mut hole = source.clone();
    let wire = hole.declarations[j].links[0].0 as usize;
    hole.endpoints.resize(wire + 1, None);
    assert!(matches!(
        Links::new(engine.topology(), &hole, &dto, View::All),
        Err(Failure::Inconsistent)
    ));
    let mut bad = source.clone();
    bad.endpoints[child].as_mut().unwrap().port = usize::MAX;
    assert!(matches!(
        Links::new(engine.topology(), &bad, &dto, View::Doc),
        Err(Failure::Inconsistent)
    ));
    let mut bad = source.clone();
    bad.endpoints[child].as_mut().unwrap().iri = "urn:substituted".into();
    assert!(matches!(
        Links::new(engine.topology(), &bad, &dto, View::All),
        Err(Failure::Inconsistent)
    ));
    for suffix in [".u1SupFan", ".y1RetFan"] {
        let mut wrong = dto.clone();
        let d = wrong
            .declarations
            .iter_mut()
            .find(|d| d.key.as_str().ends_with(suffix))
            .unwrap();
        let peer = d
            .links
            .iter_mut()
            .find(|k| k.as_str().ends_with(".u1SupFan") || k.as_str().ends_with(".y1RetFan"))
            .unwrap();
        *peer = oce_api::DomainKey::new("urn:wrong-peer");
        assert!(matches!(
            Links::new(engine.topology(), &source, &wrong, View::All),
            Err(Failure::Inconsistent)
        ));
    }
}

fn envelope(command: &'static str) -> Report {
    let mut r = Report::new(command, Some("-".into()));
    r.set("form", json!("cxf"));
    r
}

/// The budget's own refusal of one word more than it holds. Each of the 32 wide blocks takes
/// 131,072 words for its port kinds and is refused for its ports, which gives no word back.
fn words_exceeded() -> ClassPortsError {
    let mut budget = ClassPortsBudget::default();
    let mut max = |nin| budget.resolve("CDL.Reals.MultiMax", &[("nin", Value::Integer(nin))]);
    for _ in 0..32 {
        max(1_048_576).unwrap_err();
    }
    max(1).unwrap_err()
}

#[test]
fn denied_probes_and_impossible_joins_replace_the_whole_product() {
    let mut engine = oce_api::Engine::new();
    let (load, edition) = engine.load_cxf(MIXED).unwrap();
    let dto = edition.model.inventory.unwrap();
    let source = engine.semantic_interface().unwrap();
    // CXF construction already charges every instance against the same word
    // limit. Unlike scalar excess (tested at the binary), inject it here.
    for json in [false, true] {
        for cause in ["constructed-words-exceeded", "inconsistent"] {
            let result = match cause {
                "constructed-words-exceeded" => {
                    Links::with_probe(engine.topology(), source, &dto, View::Doc, |_, _| {
                        Err(words_exceeded())
                    })
                }
                _ => {
                    let mut bad = engine.topology();
                    bad.pass_through.clear();
                    Links::new(bad, source, &dto, View::Doc)
                }
            };
            let rows = result.map(|links| Inventory {
                links,
                ..Inventory::new(
                    &engine,
                    &load,
                    &dto,
                    engine.content_id().unwrap().to_string(),
                    View::Doc,
                )
                .unwrap()
            });
            let out = assembled(envelope("doc"), rows, json, true).unwrap();
            assert_eq!(out.exit, Exit::Error);
            let r: serde_json::Value = serde_json::from_slice(&out.document.unwrap()).unwrap();
            let error = &r["errors"][0];
            assert_eq!(r.as_object().unwrap().len(), 8);
            assert_eq!(r["ok"], false);
            if cause == "inconsistent" {
                assert_eq!(error["code"], "inventory-inconsistent");
            } else {
                assert_eq!(error["code"], "class-ports-refused");
                assert_eq!(error["cause"], cause);
                assert_eq!(error["at"], "input");
                assert!(
                    error["detail"]
                        .as_str()
                        .unwrap()
                        .contains("4194305, limit 4194304")
                );
            }
            assert!(
                out.rendering
                    .unwrap()
                    .contains(error["code"].as_str().unwrap())
            );
        }
    }
}

#[test]
fn absent_vocabulary_after_real_signature_resolution_still_writes_a_document() {
    let mut engine = oce_api::Engine::new();
    let (load, edition) = engine.load_cxf(MIXED).unwrap();
    let dto = edition.model.inventory.unwrap();
    for status in ["missing-class", "missing-connector"] {
        for json in [true, false] {
            let mut rows = Inventory::new(
                &engine,
                &load,
                &dto,
                engine.content_id().unwrap().to_string(),
                View::Doc,
            )
            .unwrap();
            let vocab = rows.links.vocabulary.get_mut("CDL.Reals.Switch").unwrap();
            if status == "missing-class" {
                *vocab = None;
            } else {
                // Subset only the available vocabulary; preserve the resolved signature.
                vocab
                    .as_mut()
                    .unwrap()
                    .connectors
                    .retain(|c| c.name != "u2");
            }
            let out = assembled(envelope("doc"), Ok(rows), json, false).unwrap();
            assert_eq!(out.exit, Exit::Yes);
            let bytes = out.document.unwrap();
            if json {
                let r: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let d = r["declarations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|d| d["path"].as_str().unwrap().ends_with(".u1SupFan"))
                    .unwrap();
                let v = &d["links"][0]["vocabulary"];
                assert_eq!(v["port"], "u2");
                assert_eq!(v["status"], status);
                assert_eq!(v.get("connector"), Some(&serde_json::Value::Null));
                assert_eq!(v["class_notes"].is_null(), status == "missing-class");
            } else {
                assert!(
                    String::from_utf8(bytes)
                        .unwrap()
                        .contains(&format!("port=\"u2\" {status}"))
                );
            }
        }
    }
}

#[test]
fn owners_share_probes_only_within_one_doc_and_first_failure_is_path_ordered() {
    let mut engine = oce_api::Engine::new();
    let (_, edition) = engine
        .load_cxf(include_bytes!(
            "../../../../../../oce-cxf/tests/fixtures/g36/cooling_only_active_air_flow.jsonld"
        ))
        .unwrap();
    let interface = engine.semantic_interface().unwrap();
    let durable = edition.model.inventory.unwrap();
    let mut topology = engine.topology();
    let mut owners = BTreeSet::new();
    for d in &interface.declarations {
        for id in &d.links {
            if let Some(e) = &interface.endpoints[id.0 as usize] {
                owners.insert(e.owner.clone());
            }
        }
    }
    assert!(owners.len() > 1);
    for block in &mut topology.blocks {
        block.class_iri = "CDL.Reals.MultiSum".into();
        block.params = vec![("nin".into(), Value::Integer(32767))];
    }
    for view in [View::Doc, View::All, View::Listed, View::Doc] {
        topology.blocks.reverse();
        let mut calls = 0;
        let mut budget = ClassPortsBudget::default();
        let links = Links::with_probe(topology.clone(), interface, &durable, view, |c, p| {
            calls += 1;
            budget.resolve(c, p)
        })
        .unwrap();
        assert_eq!(calls, usize::from(view == View::Doc));
        if view == View::Doc {
            assert_eq!(links.ports.len(), owners.len());
        }
    }
    for block in &mut topology.blocks {
        block.class_iri = block.instance_path.clone();
    }
    for _ in 0..2 {
        topology.blocks.reverse();
        let mut calls = 0;
        let result = Links::with_probe(
            topology.clone(),
            interface,
            &durable,
            View::Doc,
            |class, _| {
                calls += 1;
                assert_eq!(class, owners.first().unwrap().as_ref());
                Err(words_exceeded())
            },
        );
        assert_eq!(calls, 1);
        assert!(matches!(
            result,
            Err(Failure::Ports("constructed-words-exceeded", _))
        ));
    }
}

#[test]
fn duplicates_are_free_at_the_exact_scalar_limit_then_one_new_output_refuses() {
    let mut cache = Cache::default();
    let mut budget = ClassPortsBudget::default();
    let mut probes = 0;
    let mut resolve = |width| {
        cache.resolve(
            &"CDL.Reals.MultiSum".into(),
            &[("nin".into(), Value::Integer(width))],
            |class, params| {
                probes += 1;
                budget.resolve(class, params)
            },
        )
    };
    let first = resolve(32766).unwrap();
    assert_eq!(first.inputs.len() + first.outputs.len(), 32767);
    assert_eq!(resolve(32768).unwrap().inputs.len(), 32768);
    assert!(Rc::ptr_eq(&first, &resolve(32766).unwrap()));
    assert!(
        matches!(resolve(0),Err(Failure::Ports("scalar-ports-exceeded",detail)) if detail.contains("65537, limit 65536"))
    );
    assert_eq!(probes, 3);
}

#[test]
fn exact_keys_ignore_pair_order_but_keep_names_types_and_bits() {
    let mut cache = Cache::default();
    let mut calls = 0;
    let mut probe = |_: &str, _: &[(&str, Value)]| {
        calls += 1;
        oce_api::class_ports("CDL.Reals.Abs", &[])
    };
    let path: Arc<str> = "test".into();
    let mut pairs = [
        ("x".into(), Value::Real(0.0)),
        ("y".into(), Value::Integer(1)),
    ];
    let first = cache.resolve(&path, &pairs, &mut probe).unwrap();
    pairs.reverse();
    assert!(Rc::ptr_eq(
        &first,
        &cache.resolve(&path, &pairs, &mut probe).unwrap()
    ));
    cache.resolve(&"other".into(), &pairs, &mut probe).unwrap();
    cache.resolve(&path, &pairs[..1], &mut probe).unwrap();
    pairs[1].0 = "z".into();
    cache.resolve(&path, &pairs, &mut probe).unwrap();
    pairs[1].0 = "x".into();
    for value in [
        Value::Real(-0.0),
        Value::Integer(0),
        Value::Boolean(false),
        Value::String("0".into()),
        Value::Enum {
            class: EnumClassId(1),
            ordinal: 1,
        },
        Value::Enum {
            class: EnumClassId(2),
            ordinal: 1,
        },
        Value::Enum {
            class: EnumClassId(2),
            ordinal: 2,
        },
    ] {
        pairs[1].1 = value;
        cache.resolve(&path, &pairs, &mut probe).unwrap();
    }
    pairs[1].0 = "y".into();
    assert!(matches!(
        cache.resolve(&path, &pairs, &mut probe),
        Err(Failure::Inconsistent)
    ));
    assert_eq!(calls, 11);
}

#[test]
fn word_excess_precedes_port_excess_on_the_first_distinct_miss() {
    let mut cache = Cache::default();
    let mut spent = 0;
    let mut probe = |_: &str, _: &[(&str, Value)]| {
        if spent == 4_194_304 {
            return Err(words_exceeded());
        }
        spent += 4_194_304;
        oce_api::class_ports("CDL.Reals.Abs", &[])
    };
    for _ in 0..2 {
        cache.resolve(&"large".into(), &[], &mut probe).unwrap();
    }
    assert!(matches!(cache.resolve(&"next".into(),&[],&mut probe),
        Err(Failure::Ports("constructed-words-exceeded",detail)) if detail.contains("4194305, limit 4194304")));
}

#[test]
fn missing_text_is_distinct_from_a_failed_probe_and_notes_keep_subjects() {
    let class = "CDL.Reals.Subtract";
    let v = oce_vocab::class_vocab(class).unwrap();
    let render = |name: &str, vocab: Option<&ClassVocab<'_>>| {
        let mut w = Writer::new(false, 4096);
        vocabulary(&mut w, class, name, Side::Input, vocab).unwrap();
        serde_json::from_str::<serde_json::Value>(&w.finish().unwrap()).unwrap()
    };
    let ports = oce_api::class_ports(class, &[]).unwrap();
    let absent = render(&ports.inputs[0].name, None);
    assert_eq!(absent["status"], "missing-class");
    assert!(absent["class_notes"].is_null());
    let missing = render("never", Some(&v));
    assert_eq!(missing["status"], "missing-connector");
    assert!(missing["connector"].is_null());
    assert_eq!(
        missing["class_notes"],
        json!([{"kind":"port-order","subject":"","text":"y = u1 - u2: u1 is the minuend and u2 is subtracted from it."}])
    );
    let matched = render("u1", Some(&v));
    assert_eq!(matched["class_notes"], missing["class_notes"]);
    assert_eq!(matched["connector"]["origin"], "generated");
    assert_eq!(matched["connector"]["notes"], json!([]));
}

#[test]
fn curated_description_keeps_its_own_origin() {
    let class = "CDL.Logical.TrueHoldWithReset";
    let vocab = oce_vocab::class_vocab(class).unwrap();
    let mut w = Writer::new(false, 4096);
    vocabulary(&mut w, class, "u", Side::Input, Some(&vocab)).unwrap();
    let row: serde_json::Value = serde_json::from_str(&w.finish().unwrap()).unwrap();
    assert_eq!(row["connector"]["origin"], "curated");
    assert_eq!(
        row["connector"]["description"],
        "Input signal: a true value turns the output true and starts the hold"
    );
}
