//! Synthetic library: check the public boundary with independent JSON records.
use oce_registry::{
    Index, MAX_BUNDLE_BYTES, MAX_FILE_BYTES, MAX_INDEX_BYTES,
    Refusal::{self, *},
    Selector, Verified,
};
use oce_verify::{Receipt, VectorInputs, VectorSet, run_vectors};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

type Files = BTreeMap<String, Vec<u8>>;
const PATH: &str = "mutants/invert.cxf.jsonld";
const SOURCE: &str = "sequence sample
derived_from none

in signal : Boolean
out result : Boolean

block gate = CDL.Logical.Not

signal -> gate.u
gate.y -> result
";
const MUTANT: &str = "sequence sample
derived_from none

in signal : Boolean
out result : Boolean

block gate = CDL.Logical.Not
block second = CDL.Logical.Not

signal -> gate.u
gate.y -> second.u
second.y -> result
";
const ROUTINE: [&str; 6] = [
    "class-manifest.json",
    "interface.json",
    "overview.svg",
    "source.md",
    "specialization.json",
    "specialization.schema.json",
];
fn encode(v: &Value) -> Vec<u8> {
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
        .replace(env!("CARGO_PKG_VERSION"), version)
        .into_bytes()
}
fn bundle(version: &str) -> (Files, Receipt) {
    let vectors = json!({"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":1},
        "scenarios":[{"name":"low","inputs":{"signal":false},"expect":[{"output":"result","from_s":0,"to_s":1,"equals":true}]}],
        "mutants":[{"path":PATH}]});
    let mut files = Files::from([
        ("card.md".into(), b"sample".to_vec()),
        ("diagram.svg".into(), b"<svg/>".to_vec()),
        ("graph.oce".into(), SOURCE.as_bytes().to_vec()),
        ("graph.cxf.jsonld".into(), emitted(SOURCE, version)),
        ("mutants/invert.oce".into(), MUTANT.as_bytes().to_vec()),
        (PATH.into(), emitted(MUTANT, version)),
        ("vectors.json".into(), encode(&vectors)),
    ]);
    let set = VectorSet::from_json_bytes(&files["vectors.json"], &Default::default()).unwrap();
    let mut receipt = run_vectors(
        &set,
        &VectorInputs::new(&files["graph.cxf.jsonld"]).with_mutants(&[(PATH, &files[PATH])]),
        &Default::default(),
    )
    .unwrap()
    .receipt;
    receipt.header.engine_version = version.into();
    receipt.header.receipt_id = receipt.computed_receipt_id();
    files.insert(
        "receipt.json".into(),
        receipt.to_canonical_json().into_bytes(),
    );
    (files, receipt)
}
fn manifest(files: &Files) -> Value {
    Value::Array(files.iter().map(|(path,data)|json!({"path":path,"bytes":data.len(),"sha256":format!("{:x}",Sha256::digest(data))})).collect())
}
fn index(files: &Files, r: &Receipt) -> Value {
    let h = &r.header;
    json!({"schema":"oce/registry/v1","engine_version":h.engine_version,"bundles":[{
        "id":"A","name":"Test","kind":"fault","method":"rule","equipment":"fan","status":"verified","g36":null,
        "derived_from":null,"path":"faults/fan/A","files":manifest(files),"content_id":h.content_id,
        "verified":{"content_id":h.content_id,"engine_version":h.engine_version,"spec_id":h.spec_id,"mutants":{"caught":1,"total":1}}
    }]})
}
fn routine(doc: &mut Value) {
    let r = &mut doc["bundles"][0];
    r.as_object_mut().unwrap().remove("method");
    r["kind"] = json!("routine");
    r["status"] = json!("reference");
    r["g36"] = json!("5.1");
    r["path"] = json!("routines/g36/sample");
}
fn verify(doc: &Value, files: &Files) -> Result<Verified, Refusal> {
    let idx = Index::read(&encode(doc))?;
    let target = &doc["bundles"][0];
    let selector = format!(
        "{}@{}",
        target["id"].as_str().unwrap(),
        target["content_id"].as_str().unwrap()
    );
    idx.resolve(&Selector::parse(&selector)?)?.verify(files)
}
const RUNNING: &str = env!("CARGO_PKG_VERSION");

#[test]
fn canonical_utf8_matches_the_handwritten_draft() {
    let golden = include_bytes!("fixtures/draft.json");
    let index = Index::read(golden).unwrap();
    assert_eq!(index.engine_version(), "0.9.0");
    assert_eq!(index.canonical_bytes(), golden);
}

#[test]
fn report_vocabulary_is_closed() {
    let codes = [
        (IdNotFound, "id-not-found"),
        (Unstamped, "unstamped"),
        (ContentIdMismatch, "content-id-mismatch"),
        (InvalidSelector, "invalid-selector"),
        (InvalidIndex, "invalid-index"),
        (UnsafePath, "unsafe-path"),
        (LimitExceeded, "fetch-limit-exceeded"),
        (MissingBase, "missing-base"),
        (UnstampedBase, "unstamped-base"),
        (BaseCycle, "base-cycle"),
        (InvalidBundle, "invalid-bundle"),
        (FileMismatch, "file-mismatch"),
        (StampMismatch, "stamp-mismatch"),
        (EmitMismatch, "emit-mismatch"),
        (GraphIdMismatch, "graph-id-mismatch"),
        (ReceiptMismatch, "receipt-mismatch"),
        (VerificationFailed, "verification-failed"),
    ];
    for (i, (e, code)) in codes.into_iter().enumerate() {
        assert_eq!(e.code(), code);
        assert_eq!(e.exit_code(), if i < 3 { 1 } else { 2 });
        assert!(!e.to_string().is_empty());
    }
}

#[test]
fn neither_a_matching_file_count_nor_a_matching_stamp_proves_bijection() {
    let (mut files, r) = bundle(RUNNING);
    for (a, b) in [
        ("mutants/invert.oce", "mutants/spare.oce"),
        (PATH, "mutants/spare.cxf.jsonld"),
    ] {
        files.insert(b.into(), files[a].clone());
    }
    let mut doc = index(&files, &r);
    doc["bundles"][0]["verified"]["mutants"] = json!({"caught":2,"total":2});
    assert_eq!(verify(&doc, &files).unwrap_err(), InvalidBundle);
    files.remove(PATH);
    files.remove("mutants/invert.oce");
    assert_eq!(
        verify(&index(&files, &r), &files).unwrap_err(),
        InvalidBundle
    );
}

#[test]
fn another_engine_can_catch_at_another_tick_but_not_outside_the_window() {
    let (mut files, mut r) = bundle("0.1.2");
    for tick in [1.0, 2.0] {
        let oce_verify::ReceiptBody::Vectors(body) = &mut r.body else {
            unreachable!()
        };
        let entry = &mut body.mutants.as_mut().unwrap().entries[0];
        let oce_verify::Failure::ValueMismatch { t, .. } =
            &mut entry.caught_by.as_mut().unwrap().failure
        else {
            unreachable!()
        };
        *t = tick;
        r.header.receipt_id = r.computed_receipt_id();
        files.insert("receipt.json".into(), r.to_canonical_json().into_bytes());
        let result = verify(&index(&files, &r), &files);
        if tick < 2.0 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err(), ReceiptMismatch);
        }
    }
}

#[test]
fn selector_and_provenance_ids_fit_the_authoring_limit() {
    let mut doc = chain(0);
    for n in [252, 253] {
        let id = "a".repeat(n);
        doc["bundles"][0]["derived_from"] = json!(format!("ocl:{id}"));
        let text = format!("{id}@oce:canon1:{}", "0".repeat(64));
        if n == 252 {
            assert_eq!(Selector::parse(&text).unwrap().pair().id, id);
            assert_eq!(resolve(&doc, "A0000"), Err(MissingBase));
        } else {
            assert_eq!(Selector::parse(&text).unwrap_err(), InvalidSelector);
            assert_eq!(resolve(&doc, "A0000"), Err(InvalidIndex));
        }
    }
}

#[test]
fn two_kinds_round_trip_and_every_file_is_bound() {
    let (mut files, r) = bundle(RUNNING);
    let mut doc = index(&files, &r);
    verify(&doc, &files).unwrap();
    for path in ROUTINE {
        files.insert(path.into(), b"auxiliary".to_vec());
    }
    let mut other = index(&files, &r);
    routine(&mut other);
    other["bundles"][0]["id"] = json!("B");
    doc["bundles"]
        .as_array_mut()
        .unwrap()
        .push(other["bundles"][0].clone());
    let bytes = encode(&doc);
    let idx = Index::read(&bytes).unwrap();
    assert_eq!(idx.canonical_bytes(), bytes);
    let sel = format!("B@{}", r.header.content_id);
    let target = idx.resolve(&Selector::parse(&sel).unwrap()).unwrap();
    assert_eq!(target.path(), "routines/g36/sample");
    assert_eq!(
        target.verify(&files).unwrap().running_engine_version,
        RUNNING
    );
    for path in files.keys() {
        let mut bad = files.clone();
        bad.get_mut(path).unwrap()[0] ^= 1;
        assert_eq!(target.verify(&bad).unwrap_err(), FileMismatch, "{path}");
    }
    files.insert("mutants/unlisted.oce".into(), vec![]);
    assert_eq!(target.verify(&files).unwrap_err(), FileMismatch);
    let schema: Value = serde_json::from_str(oce_registry::REGISTRY_SCHEMA).unwrap();
    assert_eq!(schema["properties"]["schema"]["const"], doc["schema"]);
}

#[test]
fn version_fork_checks_stored_evidence_even_after_a_fresh_pass() {
    for version in [RUNNING, "0.1.2"] {
        let (mut files, mut r) = bundle(version);
        let result = verify(&index(&files, &r), &files).unwrap();
        assert_eq!(result.stamped_engine_version, version);
        assert_eq!(result.running_engine_version, RUNNING);
        r.header.timings.run_ms = 37;
        files.insert("receipt.json".into(), r.to_canonical_json().into_bytes());
        let result = verify(&index(&files, &r), &files);
        if version == RUNNING {
            assert_eq!(result.unwrap_err(), ReceiptMismatch)
        } else {
            result.unwrap();
        }
        let canonical = r.to_canonical_json();
        for altered in [
            canonical.replace("\"passed\": true", "\"passed\": false"),
            canonical.replace("\"passed\": true", "\"passed\": true,\n  \"passed\": true"),
            canonical.replace("\"passed\": true", "\"extra\": 1,\n  \"passed\": true"),
            canonical.replace("value-mismatch", "frame-refused"),
            canonical.replace(
                &r.header.receipt_id,
                "receipt:fnv1a128:00000000000000000000000000000000",
            ),
            canonical.replace("\"caught\": 1", "\"caught\": 0"),
            canonical.replace("\"mode\": \"exact\"", "\"mode\": \"tolerance\""),
            canonical.replace("\"load_warnings_total\": 0", "\"load_warnings_total\": 1"),
            canonical.replace("oce/receipt/v1", "other"),
        ] {
            assert_ne!(altered, canonical);
            files.insert("receipt.json".into(), altered.into_bytes());
            assert_eq!(
                verify(&index(&files, &r), &files).unwrap_err(),
                ReceiptMismatch
            );
        }
        r.header.passed = false;
        r.header.receipt_id = r.computed_receipt_id();
        files.insert("receipt.json".into(), r.to_canonical_json().into_bytes());
        assert_eq!(
            verify(&index(&files, &r), &files).unwrap_err(),
            ReceiptMismatch
        );
    }
}

#[test]
fn refreshing_digests_cannot_hide_a_swap_edit_or_survivor() {
    let (files, r) = bundle(RUNNING);
    let check =
        |bad: &Files, expected| assert_eq!(verify(&index(bad, &r), bad).unwrap_err(), expected);
    let mut bad = files.clone();
    bad.insert(PATH.into(), files["graph.cxf.jsonld"].clone());
    check(&bad, EmitMismatch);
    bad.insert("mutants/invert.oce".into(), SOURCE.as_bytes().to_vec());
    check(&bad, VerificationFailed);
    for path in ["mutants/spare.oce", "mutants/spare.cxf.jsonld"] {
        let mut bad = files.clone();
        bad.insert(path.into(), vec![]);
        check(&bad, InvalidBundle);
    }
    let mut bad = files.clone();
    bad.insert(
        "graph.oce".into(),
        SOURCE.replace("none", "ocl:B").into_bytes(),
    );
    check(&bad, InvalidBundle);
    let mut bad = files.clone();
    let mut v: Value = serde_json::from_slice(&files["vectors.json"]).unwrap();
    v["scenarios"][0]["params"] = json!({});
    bad.insert("vectors.json".into(), encode(&v));
    check(&bad, InvalidBundle);
    let mut doc = index(&files, &r);
    let wrong = json!(format!("oce:canon1:{}", "0".repeat(64)));
    doc["bundles"][0]["content_id"] = wrong.clone();
    assert_eq!(verify(&doc, &files).unwrap_err(), StampMismatch);
    doc["bundles"][0]["verified"]["content_id"] = wrong;
    assert_eq!(verify(&doc, &files).unwrap_err(), GraphIdMismatch);
}

fn chain(edges: usize) -> Value {
    let (files, r) = bundle(RUNNING);
    let mut doc = index(&files, &r);
    let template = doc["bundles"][0].clone();
    doc["bundles"] = Value::Array(
        (0..=edges)
            .map(|i| {
                let mut row = template.clone();
                row["id"] = json!(format!("A{i:04}"));
                row["path"] = json!(format!("faults/fan/A{i:04}"));
                if i < edges {
                    row["derived_from"] = json!(format!("ocl:A{:04}", i + 1))
                }
                row
            })
            .collect(),
    );
    doc
}
fn resolve(doc: &Value, id: &str) -> Result<Vec<String>, Refusal> {
    let idx = Index::read(&encode(doc))?;
    let sel = format!("{id}@{}", doc["bundles"][0]["content_id"].as_str().unwrap());
    Ok(idx
        .resolve(&Selector::parse(&sel)?)?
        .bases()
        .iter()
        .map(|p| p.id.into())
        .collect())
}
fn draft(row: &mut Value) {
    row["status"] = json!("draft");
    row["content_id"] = Value::Null;
    row["verified"] = Value::Null;
    row["files"].as_array_mut().unwrap().retain(|f| {
        f["path"] != "receipt.json" && !f["path"].as_str().unwrap().starts_with("mutants/")
    });
}
#[test]
fn only_requested_chain_is_walked_and_misses_are_findings() {
    assert_eq!(Selector::parse("../@bad").unwrap_err(), InvalidSelector);
    let bases = resolve(&chain(32), "A0000").unwrap();
    assert_eq!(bases.len(), 32);
    assert_eq!(bases[0], "A0001");
    assert_eq!(bases[31], "A0032");
    assert_eq!(resolve(&chain(33), "A0000"), Err(LimitExceeded));
    let mut doc = chain(2);
    assert_eq!(resolve(&doc, "absent"), Err(IdNotFound));
    let idx = Index::read(&encode(&doc)).unwrap();
    let wrong = format!("A0000@oce:canon1:{}", "a".repeat(64));
    assert_eq!(
        idx.resolve(&Selector::parse(&wrong).unwrap()).unwrap_err(),
        ContentIdMismatch
    );
    doc["bundles"][1]["derived_from"] = json!("ocl:A0000");
    assert_eq!(resolve(&doc, "A0000"), Err(BaseCycle));
    assert!(resolve(&doc, "A0002").unwrap().is_empty());
    doc["bundles"][1]["derived_from"] = json!("ocl:gone");
    assert_eq!(resolve(&doc, "A0000"), Err(MissingBase));
    draft(&mut doc["bundles"][1]);
    assert_eq!(resolve(&doc, "A0000"), Err(UnstampedBase));
    assert_eq!(resolve(&doc, "A0001"), Err(Unstamped));
    for e in [IdNotFound, ContentIdMismatch, Unstamped] {
        assert_eq!(e.exit_code(), 1)
    }
    for e in [
        LimitExceeded,
        BaseCycle,
        UnstampedBase,
        InvalidIndex,
        ReceiptMismatch,
    ] {
        assert_eq!(e.exit_code(), 2)
    }
}

#[test]
fn closed_canonical_objects_and_path_collisions() {
    let doc = chain(1);
    let text = String::from_utf8(encode(&doc)).unwrap();
    for bad in [
        text.replace("\"id\": \"A0000\"", "\"id\": \"A0000\", \"id\": \"A0000\""),
        text.replace("\"kind\":", "\"unknown\":"),
        text.replace("\"rule\"", "\"unknown\""),
        text.replace("\"verified\": {", "\"extra\": 0, \"verified\": {"),
        text.replace("\"g36\": null,", ""),
        text.replace("A0001", "A0000"),
        text.replace('\n', "\r\n"),
        text.trim_end().into(),
    ] {
        assert_eq!(Index::read(bad.as_bytes()).unwrap_err(), InvalidIndex);
    }
    for path in [
        "../x",
        "/etc",
        "a//b",
        "a/./b",
        "C:foo",
        "cOn.log",
        "aux",
        "lPt1.oce",
        "COM9.txt",
        "a.",
        "%2e",
        "a\\b",
        "NUL.tar.gz",
        "a b",
        "é",
    ] {
        let mut bad = doc.clone();
        bad["bundles"][0]["files"][0]["path"] = json!(path);
        assert_eq!(
            Index::read(&encode(&bad)).unwrap_err(),
            UnsafePath,
            "{path}"
        );
    }
    let mut bad = doc.clone();
    bad["bundles"][1]["equipment"] = json!("Fan");
    bad["bundles"][1]["path"] = json!("faults/Fan/A0001");
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), UnsafePath);
    bad = doc.clone();
    bad["bundles"][0]["files"][1]["path"] = json!("card.md/child");
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), UnsafePath);
    bad["bundles"][0]["files"][1]["path"] = json!("CARD.md");
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), UnsafePath);
}

#[test]
fn manifest_limits_accept_the_boundary_and_reject_one_more() {
    let (mut files, r) = bundle(RUNNING);
    for n in 0..28 {
        for ext in ["oce", "cxf.jsonld"] {
            files.insert(format!("mutants/m{n}.{ext}"), vec![]);
        }
    }
    let mut doc = index(&files, &r);
    doc["bundles"][0]["verified"]["mutants"] = json!({"caught":29,"total":29});
    let list = doc["bundles"][0]["files"].as_array_mut().unwrap();
    assert_eq!(list.len(), 64);
    for (i, f) in list.iter_mut().enumerate() {
        f["bytes"] = json!(if i < 4 { MAX_FILE_BYTES } else { 0 });
    }
    assert_eq!(4 * MAX_FILE_BYTES, MAX_BUNDLE_BYTES);
    doc["bundles"][0]["name"] = json!("é".repeat(512));
    Index::read(&encode(&doc)).unwrap();
    for (ptr, v) in [
        ("/bundles/0/files/0/bytes", json!(MAX_FILE_BYTES + 1)),
        ("/bundles/0/files/4/bytes", json!(1)),
        ("/bundles/0/name", json!(format!("{}a", "é".repeat(512)))),
    ] {
        let mut over = doc.clone();
        *over.pointer_mut(ptr).unwrap() = v;
        assert_eq!(Index::read(&encode(&over)).unwrap_err(), LimitExceeded);
    }
    doc["bundles"][0]["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({}));
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), LimitExceeded);
    for path in ROUTINE {
        files.insert(path.into(), vec![]);
    }
    files.retain(|p, _| !p.starts_with("mutants/m"));
    let mut doc = index(&files, &r);
    routine(&mut doc);
    let prefix = "routines/g36/";
    doc["bundles"][0]["path"] = json!(format!("{prefix}{}", "a".repeat(256 - prefix.len())));
    Index::read(&encode(&doc)).unwrap();
    doc["bundles"][0]["path"] = json!(format!("{prefix}{}", "a".repeat(257 - prefix.len())));
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), LimitExceeded);
}

#[test]
fn largest_canonical_directory_fits_both_budgets() {
    let mut doc = chain(0);
    let mut row = doc["bundles"][0].clone();
    draft(&mut row);
    let rows: Vec<_> = (0..4096)
        .map(|n| {
            let mut r = row.clone();
            r["id"] = json!(format!("D{n:04}"));
            r["path"] = json!(format!("faults/fan/D{n:04}"));
            r
        })
        .collect();
    doc["bundles"] = Value::Array(rows);
    let mut over = doc.clone();
    over["bundles"].as_array_mut().unwrap().push(row);
    assert_eq!(Index::read(&encode(&over)).unwrap_err(), LimitExceeded);
    let mut remaining = MAX_INDEX_BYTES - encode(&doc).len();
    for r in doc["bundles"].as_array_mut().unwrap() {
        let n = remaining.min(1020);
        r["name"] = json!("x".repeat(n + 4));
        remaining -= n;
    }
    let mut bytes = encode(&doc);
    assert_eq!(bytes.len(), MAX_INDEX_BYTES);
    Index::read(&bytes).unwrap();
    bytes.push(b'\n');
    assert_eq!(Index::read(&bytes).unwrap_err(), LimitExceeded);
}
