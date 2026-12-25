//! Synthetic stamped bundles shared by registry and offline fetch tests.
use oce_verify::{Receipt, VectorInputs, VectorSet, run_vectors};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) type Files = BTreeMap<String, Vec<u8>>;
pub(super) const PATH: &str = "mutants/invert.cxf.jsonld";
pub(super) const SOURCE: &str = "sequence sample
derived_from none

in signal : Boolean
out result : Boolean

block gate = CDL.Logical.Not

signal -> gate.u
gate.y -> result
";
pub(super) const MUTANT: &str = "sequence sample
derived_from none

in signal : Boolean
out result : Boolean

block gate = CDL.Logical.Not
block second = CDL.Logical.Not

signal -> gate.u
gate.y -> second.u
second.y -> result
";
pub(super) fn encode(v: &Value) -> Vec<u8> {
    format!("{}\n", serde_json::to_string_pretty(v).unwrap()).into_bytes()
}
fn emitted(text: &str, version: &str) -> Vec<u8> {
    let sequence = oce_author::parse_text(text).unwrap();
    let bytes = oce_author::emit(
        &sequence,
        &oce_author::EmitOptions::new().with_namespace("urn:open-control-library:bundle:"),
    )
    .unwrap();
    String::from_utf8(bytes)
        .unwrap()
        .replace(oce_author::TRANSLATION_SOFTWARE_VERSION, version)
        .into_bytes()
}
pub(super) fn bundle(version: &str) -> (Files, Receipt) {
    let vectors = json!({"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":1},
        "scenarios":[{"name":"low","inputs":{"signal":false},"expect":[{"output":"result","from_s":0,"to_s":1,"equals":true}]}],
        "mutants":[{"path":PATH}]});
    run(version, SOURCE, MUTANT, vectors)
}
pub(super) fn manifest(files: &Files) -> Value {
    Value::Array(files.iter().map(|(path,data)|json!({"path":path,"bytes":data.len(),"sha256":format!("{:x}",Sha256::digest(data))})).collect())
}
pub(super) fn index(files: &Files, r: &Receipt) -> Value {
    let h = &r.header;
    json!({"schema":"oce/registry/v1","engine_version":h.engine_version,"bundles":[{
        "id":"A","name":"Test","kind":"fault","method":"rule","equipment":"fan","status":"verified","g36":null,
        "derived_from":null,"path":"faults/fan/A","files":manifest(files),"content_id":h.content_id,
        "verified":{"content_id":h.content_id,"engine_version":h.engine_version,"spec_id":h.spec_id,"mutants":{"caught":1,"total":1}}
    }]})
}
pub(super) fn record(files: &mut Files, r: &mut Receipt) {
    r.header.receipt_id = r.computed_receipt_id();
    files.insert("receipt.json".into(), r.to_canonical_json().into_bytes());
}
pub(super) fn run(version: &str, subject: &str, mutant: &str, v: Value) -> (Files, Receipt) {
    let mut files = Files::from([
        ("card.md".into(), b"sample".to_vec()),
        ("diagram.svg".into(), b"svg".to_vec()),
        ("graph.oce".into(), subject.as_bytes().to_vec()),
        ("graph.cxf.jsonld".into(), emitted(subject, version)),
        ("vectors.json".into(), encode(&v)),
    ]);
    for m in v["mutants"].as_array().unwrap() {
        let path = m["path"].as_str().unwrap();
        let stem = path.strip_suffix(".cxf.jsonld").unwrap();
        files.insert(format!("{stem}.oce"), mutant.as_bytes().to_vec());
        files.insert(path.into(), emitted(mutant, version));
    }
    let set = VectorSet::from_json_bytes(&files["vectors.json"], &Default::default()).unwrap();
    let mutants: Vec<_> = set
        .mutants()
        .unwrap()
        .iter()
        .map(|m| (m.path(), files[m.path()].as_slice()))
        .collect();
    let mut r = run_vectors(
        &set,
        &VectorInputs::new(&files["graph.cxf.jsonld"]).with_mutants(&mutants),
        &Default::default(),
    )
    .unwrap()
    .receipt;
    r.header.engine_version = version.into();
    record(&mut files, &mut r);
    (files, r)
}
/// The receipt of `files` as an engine that ran Reference execution alone wrote it, its id over
/// its own bytes.
pub(super) fn without_the_checked_run(files: &Files) -> Vec<u8> {
    let mut old: Value = serde_json::from_slice(&files["receipt.json"]).unwrap();
    let mut take = |pointer: &str, key: &str| {
        let object = old.pointer_mut(pointer).unwrap().as_object_mut().unwrap();
        assert!(object.remove(key).is_some(), "{pointer}/{key}");
    };
    take("", "execution_modes");
    take("/body/scenarios/0", "checked");
    take("/body/scenarios/0", "reference_status");
    take("/body/totals", "checked_frames");
    let mut hashed = old.clone();
    for key in ["receipt_id", "timings"] {
        hashed.as_object_mut().unwrap().remove(key);
    }
    let id = encode(&hashed)
        .iter()
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |hash, b| {
            (hash ^ u128::from(*b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        });
    old["receipt_id"] = json!(format!("receipt:fnv1a128:{id:032x}"));
    encode(&old)
}
