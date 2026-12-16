//! Configuration equality, shared-budget and scoped-vocabulary controls.
use super::*;
use oce_api::EnumClassId;

#[test]
fn owners_share_probes_only_within_one_doc_and_first_failure_is_path_ordered() {
    let mut engine = oce_api::Engine::new();
    engine
        .load_cxf(include_bytes!(
            "../../../../../../oce-cxf/tests/fixtures/g36/cooling_only_active_air_flow.jsonld"
        ))
        .unwrap();
    let interface = engine.semantic_interface().unwrap();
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
        let links = Links::with_probe(topology.clone(), interface, view, |c, p| {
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
        let result = Links::with_probe(topology.clone(), interface, View::Doc, |class, _| {
            calls += 1;
            assert_eq!(class, owners.first().unwrap().as_ref());
            Err(ClassPortsError::ConstructedWordsExceeded {
                attempted: 4194305,
                limit: 4194304,
            })
        });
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
            return Err(ClassPortsError::ConstructedWordsExceeded {
                attempted: spent + 1,
                limit: 4_194_304,
            });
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
