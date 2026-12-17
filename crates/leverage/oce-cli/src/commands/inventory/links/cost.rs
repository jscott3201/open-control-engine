//! Real CXF shapes from oce-api/tests/connection_endpoint_cost.rs, measured
//! after load. Output occurrences cost bytes; shared join keys cost one scan.
use super::super::{Inventory, LIMIT, Report, product};
use super::*;
use allocation_counter::measure;
use oce_api::Engine;

#[derive(Clone, Copy, Debug)]
enum Shape {
    BoundaryFanOut,
    PassThrough,
    BoundaryOutputs,
    SharedOwner,
}

fn document(shape: Shape, length: usize, n: usize) -> Vec<u8> {
    let mut graph = Vec::new();
    let mut blocks = Vec::new();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut targets = Vec::new();
    let class = "http://example.org#Buildings.Controls.OBC.CDL.Reals";
    let port = |id: &str, side: &str| {
        json!({
            "@id":id,"@type":format!("S231:Real{side}"),"S231:isOfDataType":{"@id":"S231:Real"}
        })
    };
    for i in 1..=n {
        let id = format!("urn:a{i}");
        match shape {
            Shape::BoundaryFanOut => {
                let u = format!("{id}.u");
                let y = format!("{id}.y");
                blocks.push(json!({"@id":id}));
                graph.push(json!({"@id":id,"@type":format!("{class}.Abs"),
                    "S231:hasInput":{"@id":u},"S231:hasOutput":{"@id":y}}));
                graph.push(port(&u, "Input"));
                graph.push(port(&y, "Output"));
                targets.push(json!({"@id":u}));
            }
            Shape::SharedOwner => {
                let u = format!("urn:m.u_{i}");
                graph.push(port(&u, "Input"));
                targets.push(json!({"@id":u}));
            }
            Shape::PassThrough | Shape::BoundaryOutputs => {
                graph.push(port(&id, "Output"));
                outputs.push(json!({"@id":id}));
                targets.push(json!({"@id":id}));
            }
        }
    }
    if matches!(shape, Shape::SharedOwner) {
        blocks.push(json!({"@id":"p:m"}));
        graph.push(json!({"@id":"p:m","@type":format!("{class}.MultiSum"),
            "S231:hasInput":targets,"S231:hasParameter":{"@id":"p:m.nin"},"S231:hasOutput":{"@id":"p:m.y"}}));
        graph.push(json!({"@id":"p:m.nin","S231:value":n}));
        graph.push(port("p:m.y", "Output"));
    }
    if matches!(shape, Shape::PassThrough | Shape::BoundaryOutputs) {
        // A long port, short owner: the canonical computation has its own
        // 4 MiB limit and includes the owner's name once per alias.
        let id = "urn:c";
        let y = if matches!(shape, Shape::PassThrough) {
            "urn:c.y"
        } else {
            "p:c.y"
        };
        blocks.push(json!({"@id":id}));
        graph.push(json!({"@id":id,"@type":format!("{class}.Sources.Constant"),
            "S231:hasParameter":{"@id":format!("{id}.k")},"S231:hasOutput":{"@id":y}}));
        graph.push(json!({"@id":format!("{id}.k"),"S231:value":1.0}));
        let mut output = port(y, "Output");
        if matches!(shape, Shape::BoundaryOutputs) {
            output["S231:isConnectedTo"] = json!(targets);
        }
        graph.push(output);
    }
    if !matches!(shape, Shape::BoundaryOutputs) {
        let id = if matches!(shape, Shape::SharedOwner) {
            "urn:u"
        } else {
            "p:u"
        };
        inputs.push(json!({"@id":id}));
        let mut input = port(id, "Input");
        input["S231:isConnectedTo"] = json!(targets);
        graph.push(input);
    }
    graph.push(
        json!({"@id":"urn:top","@type":"S231:Block","S231:containsBlock":blocks,
        "S231:hasInput":inputs,"S231:hasOutput":outputs}),
    );
    serde_json::to_vec(&json!({"@context":{"S231":"http://data.ashrae.org/S231#",
        "p":format!("urn:x:{}","k".repeat(length))},"@graph":graph}))
    .unwrap()
}

fn costs(shape: Shape, length: usize, n: usize) -> [i64; 3] {
    let mut engine = Engine::new();
    let (_, loaded) = engine.load_cxf(&document(shape, length, n)).unwrap();
    let interface = engine.semantic_interface().unwrap();
    let durable = loaded.model.inventory.unwrap();
    let mut scanned = 0;
    let info = measure(|| {
        let links = Links::new(engine.topology(), interface, &durable, View::Doc).unwrap();
        assert!(links.rows.values().map(Vec::len).sum::<usize>() >= n);
        scanned = links.scanned;
    });
    [
        scanned as i64,
        info.bytes_max as i64,
        info.bytes_total as i64,
    ]
}

#[test]
fn long_identity_work_and_peak_are_independent_of_reference_count() {
    for shape in [
        Shape::BoundaryFanOut,
        Shape::PassThrough,
        Shape::BoundaryOutputs,
        Shape::SharedOwner,
    ] {
        // Warm lazy vocabulary and constructor tables outside the measured pairs.
        costs(shape, 10, 2);
        let mut previous: Option<[i64; 3]> = None;
        for n in [16, 32, 64] {
            let short = costs(shape, 1024, n);
            let long = costs(shape, 8192, n);
            let delta = [0, 1, 2].map(|i| long[i] - short[i]);
            assert!((1..=6).contains(&(delta[0] / 7168)));
            if let Some(before) = previous {
                assert_eq!(delta[0], before[0], "{shape:?} shared text rescanned");
                for i in [1, 2] {
                    assert!(
                        (delta[i] - before[i]).abs() < 7168 * n as i64 / 8,
                        "{shape:?} copied identity per reference: {before:?} -> {delta:?}"
                    );
                }
            }
            previous = Some(delta);
        }
    }
}

#[test]
fn selected_writer_holds_one_bounded_spelling_even_on_alias_overflow() {
    for (shape, n, fits) in [
        (Shape::BoundaryFanOut, 128, true),
        (Shape::BoundaryOutputs, 256, false),
    ] {
        let mut engine = Engine::new();
        let (load, edition) = engine.load_cxf(&document(shape, 65536, n)).unwrap();
        let dto = edition.model.inventory.unwrap();
        let inventory = Inventory::new(
            &engine,
            &load,
            &dto,
            engine.content_id().unwrap().to_string(),
            View::Doc,
        )
        .unwrap();
        for json in [false, true] {
            let mut report = Report::new("doc", Some("-".into()));
            report.set("form", json!("cxf"));
            let info = measure(|| {
                let outcome = product(report, Some(&inventory), json, false, LIMIT);
                if fits {
                    let bytes = outcome.unwrap().document.unwrap();
                    assert!(bytes.len() < 1024 * 1024);
                } else {
                    assert!(matches!(outcome, Err(Failure::Size)));
                }
            });
            let allowance = if fits { 1024 * 1024 } else { LIMIT };
            // The counting allocator implements realloc as allocate-copy-free:
            // at the final growth the old half-sized buffer is still live.
            assert!(
                info.bytes_max <= (allowance + allowance / 2 + 128 * 1024) as u64,
                "{shape:?} json={json} writer peak {}",
                info.bytes_max
            );
        }
    }
}
