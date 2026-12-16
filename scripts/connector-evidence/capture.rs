//! Source-isolation ledger. Run from workspace root, passing output directory.
use oce_api::Engine;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap());
    fs::create_dir_all(&dir).unwrap();
    for (i, p) in fs::read_to_string("_proof/829/paths")
        .unwrap()
        .lines()
        .enumerate()
    {
        let b = fs::read(p).unwrap();
        if !serde_json::from_slice::<Value>(&b).is_ok_and(|v| v["@graph"].is_array()) {
            continue;
        }
        let mut e = Engine::new();
        let mut row = json!({"path":p});
        match e.load_cxf(&b) {
            Err(err) => row["error"] = json!(format!("{err:?}")),
            Ok((r, _)) => {
                row["diagnostics"] = json!(format!("{:?}", r.warnings));
                row["id"] = json!(e.content_id().unwrap().to_string());
                row["points"] = json!(format!("{:?}", e.point_list(None)));
                row["topology"] = json!(format!("{:?}", e.topology()));
                row["domains"] = json!(
                    e.input_definitions()
                        .unwrap()
                        .iter()
                        .map(|d| format!("{d:?}"))
                        .collect::<Vec<_>>()
                );
                let (mut m, _) = oce_cxf::import_cxf(&b, &Default::default()).unwrap();
                for key in ["raw", "effective"] {
                    if key == "effective" {
                        oce_validate::unify_and_validate(&mut m).unwrap();
                    }
                    row[key] = json!(
                        m.connectors
                            .iter()
                            .map(|c| format!("{:?} {:?} {:?} {:?}", c.block, c.dir, c.iri, c.attrs))
                            .chain(
                                m.boundary_inputs
                                    .iter()
                                    .map(|c| format!("root-in {} {:?}", c.iri, c.attrs))
                            )
                            .chain(
                                m.boundary_outputs
                                    .iter()
                                    .map(|c| format!("root-out {} {:?}", c.iri, c.attrs))
                            )
                            .collect::<Vec<_>>()
                    );
                }
                row["external"] = json!(m.external_inputs.iter().map(|c| c.0).collect::<Vec<_>>());
                for (k, res) in [
                    ("export", e.export_cxf().map(|x| x.bytes)),
                    ("blob", e.compile_blob().map(|x| x.bytes)),
                    ("state", e.state_snapshot().map(|s| s.as_bytes().to_vec())),
                ] {
                    match res {
                        Ok(bytes) => fs::write(dir.join(format!("{i}.{k}")), bytes).unwrap(),
                        Err(err) => row[k] = json!(format!("{err:?}")),
                    }
                }
            }
        }
        fs::write(dir.join(format!("{i}.json")), row.to_string()).unwrap();
    }
}
