//! Compare all importable source evidence, including documents refused by validation.
use std::fs;
fn main() {
    for path in fs::read_to_string("_proof/829/paths").unwrap().lines() {
        let bytes = fs::read(path).unwrap();
        if let Ok((graph, _)) = oce_cxf::import_cxf(&bytes, &Default::default()) {
            println!("{path}\t{:?}", graph.signals);
        }
    }
}
