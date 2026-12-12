//! Independent malformed manifests and reproducible hostile byte streams.
use super::*;

fn routine_index() -> Value {
    let (mut files, r) = bundle(RUNNING);
    for name in ROUTINE {
        files.insert(name.into(), vec![]);
    }
    let mut doc = index(&files, &r);
    routine(&mut doc);
    doc
}
#[test]
fn unique_rows_must_be_sorted_before_lookup() {
    let mut doc = chain(1);
    doc["bundles"].as_array_mut().unwrap().swap(0, 1);
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), InvalidIndex);
}
#[test]
fn existing_directory_prefix_cannot_become_a_bundle() {
    let mut doc = routine_index();
    doc["bundles"][0]["path"] = json!("routines/g36/a/b");
    let mut parent = doc["bundles"][0].clone();
    parent["id"] = json!("B");
    parent["path"] = json!("routines/g36/a");
    doc["bundles"].as_array_mut().unwrap().push(parent);
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), UnsafePath);
}
#[test]
fn single_file_limit_applies_below_bundle_budget() {
    let mut doc = chain(0);
    doc["bundles"][0]["files"][0]["bytes"] = json!(16 << 20);
    Index::read(&encode(&doc)).unwrap();
    doc["bundles"][0]["files"][0]["bytes"] = json!((16 << 20) + 1);
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), LimitExceeded);
}
#[test]
fn perfect_score_must_count_actual_mutant_sources() {
    let mut doc = chain(0);
    doc["bundles"][0]["verified"]["mutants"] = json!({"caught":5,"total":5});
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), StampMismatch);
}
#[test]
fn component_depth_and_json_depth_have_independent_limits() {
    let mut doc = routine_index();
    for n in [16, 17] {
        doc["bundles"][0]["path"] = json!(format!("routines/g36/{}z", "a/".repeat(n - 3)));
        let result = Index::read(&encode(&doc));
        if n == 16 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err(), LimitExceeded);
        }
    }
    // No schema-valid record needs twelve containers. At twelve the schema
    // decides; at thirteen the lexical budget must stop decoding first.
    for (depth, code) in [(12, InvalidIndex), (13, LimitExceeded)] {
        let raw = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(Index::read(raw.as_bytes()).unwrap_err(), code);
    }
}
#[test]
fn file_path_length_counts_the_whole_relative_path() {
    for n in [256, 257] {
        let mut doc = chain(0);
        let stem = "z".repeat(n - "mutants/.cxf.jsonld".len());
        for f in doc["bundles"][0]["files"].as_array_mut().unwrap() {
            f["path"] = json!(f["path"].as_str().unwrap().replace("invert", &stem));
        }
        let result = Index::read(&encode(&doc));
        if n == 256 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err(), LimitExceeded);
        }
    }
}
#[test]
fn file_lengths_beyond_a_32_bit_host_are_budget_refusals() {
    let mut doc = chain(0);
    doc["bundles"][0]["files"][0]["bytes"] = json!(u64::MAX);
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), LimitExceeded);
}
#[test]
fn stamps_and_manifest_order_are_independently_checked() {
    let (files, r) = bundle(RUNNING);
    let doc = index(&files, &r);
    for (key, value) in [
        (
            "spec_id",
            json!(format!("spec:fnv1a128:{}", "0".repeat(32))),
        ),
        ("engine_version", json!("0.1.2")),
        ("mutants", json!({"caught":0,"total":1})),
    ] {
        let mut bad = doc.clone();
        bad["bundles"][0]["verified"][key] = value;
        assert_eq!(verify(&bad, &files).unwrap_err(), StampMismatch);
    }
    let mut bad = doc;
    bad["bundles"][0]["files"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), InvalidIndex);
    let mut bad = routine_index();
    bad["bundles"][0]["method"] = json!("rule");
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), InvalidIndex);
    bad["bundles"][0]["method"] = Value::Null;
    assert_eq!(Index::read(&encode(&bad)).unwrap_err(), InvalidIndex);
}
#[test]
fn display_controls_device_names_and_case_aliases_are_rejected() {
    for key in ["name", "g36"] {
        let mut doc = chain(0);
        for c in ['\0', '\n', '\u{7f}', '\u{85}', '\u{9f}', '\u{feff}']
            .into_iter()
            .chain('\u{200b}'..='\u{200f}')
            .chain('\u{2028}'..='\u{202e}')
            .chain(['\u{ad}', '\u{61c}', '\u{180e}'])
            .chain('\u{2060}'..='\u{2064}')
            .chain('\u{2066}'..='\u{206f}')
        {
            doc["bundles"][0][key] = json!(format!("text{c}"));
            assert_eq!(Index::read(&encode(&doc)).unwrap_err(), InvalidIndex);
        }
    }
    for name in ["com0", "LpT0.ext"] {
        let mut doc = routine_index();
        doc["bundles"][0]["path"] = json!(format!("routines/g36/{name}"));
        assert_eq!(Index::read(&encode(&doc)).unwrap_err(), UnsafePath);
    }
    let mut doc = chain(1);
    let row = &mut doc["bundles"][1];
    row["id"] = json!("a0000");
    row["equipment"] = json!("pump");
    row["path"] = json!("faults/pump/a0000");
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), InvalidIndex);
}
#[test]
fn self_reference_and_unselected_draft_directory_conflicts() {
    let mut doc = chain(0);
    doc["bundles"][0]["derived_from"] = json!("ocl:A0000");
    assert_eq!(resolve(&doc, "A0000"), Err(BaseCycle));
    let mut doc = chain(1);
    draft(&mut doc["bundles"][1]);
    doc["bundles"][1]["path"] = doc["bundles"][0]["path"].clone();
    assert_eq!(Index::read(&encode(&doc)).unwrap_err(), UnsafePath);
}

fn flip(seed: &mut u64, data: &mut [u8]) {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    let i = (*seed >> 32) as usize % data.len();
    data[i] ^= 1 << ((*seed >> 16) % 8);
}
#[test]
fn seeded_index_mutations_never_panic_or_normalize() {
    let mut seed = 0x9a71_d82c;
    let original = encode(&chain(0));
    for _ in 0..10_000 {
        let mut raw = original.clone();
        flip(&mut seed, &mut raw);
        if let Ok(index) = Index::read(&raw) {
            assert_eq!(index.canonical_bytes(), raw);
        }
    }
}
#[test]
fn seeded_verification_mutations_reach_the_parsers() {
    let mut seed = 0x7ab1_590c;
    for version in [RUNNING, "0.1.2"] {
        let (original, r) = bundle(version);
        for name in original.keys() {
            for _ in 0..64 {
                let mut files = original.clone();
                flip(&mut seed, files.get_mut(name).unwrap());
                let doc = index(&files, &r);
                let raw = encode(&doc);
                assert_eq!(Index::read(&raw).unwrap().canonical_bytes(), raw);
                let result = verify(&doc, &files);
                if name == "receipt.json" && version != RUNNING && result.is_ok() {
                    // Only timing values are free to change without a new receipt id.
                    let changed: Value = serde_json::from_slice(&files[name]).unwrap();
                    let timings = &changed["timings"];
                    let mut expected = r.clone();
                    expected.header.timings = oce_verify::Timings {
                        load_ms: timings["load_ms"].as_u64().unwrap(),
                        run_ms: timings["run_ms"].as_u64().unwrap(),
                        compare_ms: timings["compare_ms"].as_u64().unwrap(),
                    };
                    assert_eq!(expected.to_canonical_json().as_bytes(), files[name]);
                } else if name.ends_with(".jsonld") || name == "receipt.json" {
                    assert!(result.is_err(), "{name}");
                }
            }
        }
    }
}
