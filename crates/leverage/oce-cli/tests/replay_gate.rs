//! The in-repo replay gate (vectors note decision 19, owner ruling 10; M3 gate row "In-repo rules
//! replay"; GitHub issue #522): the built `oce` binary verifies both in-repo library rules, read
//! in place under `crates/oce-api/tests/fixtures/library_rules/`, and each run must exit 0 with
//! stdout equal, byte for byte, to `oce-verify`'s golden receipt of that rule. It runs in the
//! leverage lane, so every leverage and engine PR executes it. A change to a rule, its vectors or
//! the engine that moves a receipt fails here until the receipts are re-blessed in `oce-verify`.

mod support;

use std::fs;

use support::{crate_dir, oce, oce_in, scratch};

const LIBRARY: &str = "../../oce-api/tests/fixtures/library_rules";

/// `oce-verify`'s golden receipt of `rule`.
fn golden(rule: &str) -> Vec<u8> {
    fs::read(crate_dir().join(format!(
        "../oce-verify/tests/fixtures/receipts/{rule}.receipt.json"
    )))
    .expect("the golden receipt")
}

#[test]
fn library_sources_emit_the_copied_graphs_and_mutants() {
    let mut checked = 0;
    for rule in ["AHU-0016", "AHU-0004"] {
        let dir = crate_dir().join(LIBRARY).join(rule);
        for folder in [dir.clone(), dir.join("mutants")] {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|ext| ext != "jsonld") {
                    continue;
                }
                let source = path.with_extension("").with_extension("oce");
                let run = oce_in(
                    &dir,
                    &[
                        "emit",
                        source.strip_prefix(&dir).unwrap().to_str().unwrap(),
                        "--namespace",
                        "urn:open-control-library:bundle:",
                    ],
                    b"",
                );
                assert_eq!(run.code, 0, "{}", run.transcript());
                // The copied document records the library's emitter version, even after
                // the engine moves on. Compare the entire graph apart from that metadata.
                let mut emitted: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
                let original: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                let version = "S231:translationSoftwareVersion";
                assert!(
                    emitted["@graph"][0][version].is_string(),
                    "{path:?}: expected a string for {version}"
                );
                emitted["@graph"][0][version] = original["@graph"][0][version].clone();
                assert_eq!(emitted, original, "{path:?}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 7, "two graphs and five mutants");
}

#[test]
fn both_in_repo_rules_verify_to_their_golden_receipts() {
    for rule in ["AHU-0016", "AHU-0004"] {
        let vectors = format!("{LIBRARY}/{rule}/vectors.json");
        let subject = format!("{LIBRARY}/{rule}/graph.cxf.jsonld");
        let run = oce(&["verify", &vectors, "--subject", &subject], b"");
        assert_eq!(run.code, 0, "{rule}\n{}", run.transcript());
        assert!(run.stderr.is_empty(), "{rule}: {}", run.transcript());
        let original = fs::read(crate_dir().join(LIBRARY).join(rule).join("receipt.json")).unwrap();
        // The engine version is part of the receipt id. The local golden below pins both.
        let library: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let issued: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        for key in ["content_id", "spec_id", "body", "passed"] {
            assert_eq!(issued[key], library[key], "{rule}: {key}");
        }
        assert!(
            run.stdout == golden(rule),
            "{rule}: stdout is not the golden receipt\n{}",
            run.stdout_text()
        );
    }
}

#[test]
fn an_edited_expectation_fails_the_gate() {
    // The same rule with one expectation moved past the persistence delay: the run answers no,
    // and its receipt is not the golden one.
    let dir = scratch("replay_gate_edited");
    let rule = crate_dir().join(LIBRARY).join("AHU-0016");
    support::copy_library_mutants(&rule, &dir);
    fs::copy(rule.join("graph.cxf.jsonld"), dir.join("rule.cxf.jsonld")).expect("copy the rule");
    let set = fs::read_to_string(rule.join("vectors.json")).expect("the set");
    let edited = set.replacen(r#""to_s": 840"#, r#""to_s": 900"#, 1);
    assert_ne!(edited, set, "the expectation to edit is in the set");
    fs::write(dir.join("vectors.json"), edited).expect("write the edited set");
    let run = oce_in(
        &dir,
        &["verify", "vectors.json", "--subject", "rule.cxf.jsonld"],
        b"",
    );
    assert_eq!(run.code, 1, "{}", run.transcript());
    assert_ne!(run.stdout, golden("AHU-0016"));
}
