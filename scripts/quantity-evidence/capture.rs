//! Run as an oce-api example in a disposable archive only.
use oce_api::{Engine, Value, ValueType};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn capture(bytes: &[u8], control: bool) -> Json {
    let mut row = json!({"sha256":digest(bytes)});
    match oce_cxf::import_cxf(bytes, &Default::default()) {
        Err(error) => row["import"] = json!(format!("{error:?}")),
        Ok((mut graph, diagnostics)) => {
            row["import"] = json!(format!("{diagnostics:?}"));
            row["sources"] = json!(digest(format!("{:?}", graph.signals).as_bytes()));
            if control {
                let mut sources: Vec<_> = graph
                    .signals
                    .iter()
                    .flatten()
                    .flat_map(|end| {
                        end.declarations.iter().map(move |d| {
                            (end.iri.as_ref(), d.field, d.key.as_ref(), d.token.as_ref())
                        })
                    })
                    .collect();
                sources.sort();
                row["sources"] = json!(sources);
            }
            for field in ["declared", "effective"] {
                if field == "effective" {
                    let outcome = oce_validate::unify_and_validate(&mut graph);
                    row["validation"] = json!(format!("{outcome:?}"));
                }
                let labels = format!(
                    "{:?} {:?} {:?}",
                    graph.connectors, graph.boundary_inputs, graph.boundary_outputs
                );
                row[field] = json!(digest(labels.as_bytes()));
                if control {
                    // The root input owns the declaration, the minted output
                    // owns the other end. Read both minted ports after validation.
                    let port = |suffix: &str| {
                        graph
                            .connectors
                            .iter()
                            .find(|c| c.iri.as_deref() == Some(suffix))
                            .unwrap()
                            .attrs
                            .as_real()
                            .unwrap()
                    };
                    let a = "http://example.org#ex.pass.a";
                    let b = port("http://example.org#ex.pass.b");
                    let input = if field == "declared" {
                        graph
                            .boundary_inputs
                            .iter()
                            .find(|p| p.iri.as_ref() == a)
                            .unwrap()
                            .attrs
                            .as_real()
                            .unwrap()
                    } else {
                        port(a)
                    };
                    row[field] = json!([
                        [input.quantity.as_deref(), input.unit.as_deref()],
                        [b.quantity.as_deref(), b.unit.as_deref()]
                    ]);
                }
            }
        }
    }
    let mut engine = Engine::new();
    let (report, loaded) = match engine.load_cxf(bytes) {
        Ok(pair) => pair,
        Err(err) => {
            row["error"] = json!(format!("{err:?}"));
            row["codes"] = json!(
                err.all_diagnostics()
                    .filter(|d| d.is_error())
                    .map(|d| format!("{:?}", d.code))
                    .collect::<Vec<_>>()
            );
            return row;
        }
    };
    row["warnings"] = json!(format!("{:?}", report.warnings));
    row["id"] = json!(engine.content_id().unwrap().to_string());
    row["points"] = json!(digest(format!("{:?}", engine.io().to_vec()).as_bytes()));
    row["labels"] = json!(
        engine
            .io()
            .iter()
            .map(|p| (p.path, p.quantity, p.unit, p.display_unit))
            .collect::<Vec<_>>()
    );
    row["interface"] = json!(digest(format!("{:?}", loaded.interface).as_bytes()));
    row["domains"] = json!(digest(
        format!("{:?}", engine.io().keys().collect::<Vec<_>>()).as_bytes()
    ));
    let topology = engine.topology();
    row["topology"] = json!(digest(format!("{topology:?}").as_bytes()));
    row["ends"] = json!([
        topology
            .boundary_inputs
            .iter()
            .find(|i| i.path.as_ref() == "http://example.org#ex.pass.a")
            .and_then(|i| i.quantity.as_deref()),
        topology
            .boundary_outputs
            .iter()
            .find(|i| i.path.as_ref() == "http://example.org#ex.pass.b")
            .and_then(|i| i.quantity.as_deref())
    ]);
    for (key, result) in [
        (
            "export",
            engine.export_cxf().map(|x| {
                row["export_warnings"] = json!(format!("{:?}", x.warnings));
                x.bytes
            }),
        ),
        ("blob", engine.compile_blob().map(|x| x.bytes)),
        (
            "manifest",
            engine.state_snapshot().map(|x| x.as_bytes().to_vec()),
        ),
    ] {
        row[key] = match result {
            Ok(bytes) => json!(digest(&bytes)),
            Err(err) => json!({"error":format!("{err:?}")}),
        };
    }
    let inputs = engine.input_definitions().unwrap();
    row["inputs"] = json!(digest(format!("{inputs:?}").as_bytes()));
    let values: Vec<_> = inputs
        .iter()
        .map(|i| {
            // A nonzero Real exercises divide blocks. Keep every probe in domain.
            let mut value = i
                .min
                .clone()
                .or_else(|| i.max.clone())
                .unwrap_or_else(|| i.value_type.zero_value());
            if i.value_type == ValueType::Real {
                let mut x = 1.25_f64;
                if let Some(Value::Real(min)) = i.min {
                    x = x.max(min);
                }
                if let Some(Value::Real(max)) = i.max {
                    x = x.min(max);
                }
                value = Value::Real(x);
            }
            (i.path.as_str(), value)
        })
        .collect();
    row["frame"] = match engine
        .prepare_frame(0., &values)
        .and_then(|f| engine.execute_frame(f))
    {
        Err(err) => json!({"error": format!("{err:?}")}),
        Ok(f) => json!({"outputs":f.outputs().iter().map(|(path, v)| (path, match v {
            Value::Real(r) => format!("{:016x}",r.to_bits()),
            _ => format!("{v:?}")
        })).collect::<Vec<_>>(), "diagnostics":format!("{:?}",f.diagnostics())}),
    };
    row
}

fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    for line in fs::read_to_string(dir.join("manifest.tsv"))
        .unwrap()
        .lines()
    {
        let (name, expected) = line.split_once('\t').unwrap();
        let bytes = fs::read(dir.join("inputs").join(name)).unwrap();
        assert_eq!(digest(&bytes), expected);
        println!(
            "{}",
            json!([name, capture(&bytes, name.starts_with("control/"))])
        );
    }
}
