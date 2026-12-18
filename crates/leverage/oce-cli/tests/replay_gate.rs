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

/// What stands in for a content id while two receipts are compared (issue #1235).
const CONTENT_ID_PLACEHOLDER: &str = "<content id>";

/// `value` with the value of every `content_id` member replaced by
/// [`CONTENT_ID_PLACEHOLDER`], and the ids replaced, in document order. The member stays where
/// it was, so two values that hold ids in different places still differ.
fn with_content_ids_replaced(
    value: &serde_json::Value,
    ids: &mut Vec<String>,
) -> serde_json::Value {
    match value {
        serde_json::Value::Object(members) => serde_json::Value::Object(
            members
                .iter()
                .map(|(key, member)| {
                    if key == "content_id" {
                        ids.push(member.as_str().expect("an id is a string").to_owned());
                        (key.clone(), CONTENT_ID_PLACEHOLDER.into())
                    } else {
                        (key.clone(), with_content_ids_replaced(member, ids))
                    }
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .iter()
                .map(|item| with_content_ids_replaced(item, ids))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether the receipt this build issued agrees with the receipt the library issued for the same
/// rule: the spec id, the pass result and the whole body.
///
/// **Interim, issue #1235.** The copied receipts were issued by the library on engine 0.9.0. Since
/// issue #1234 a content id no longer covers the engine's state layout, so every id was
/// re-stamped once and the ids those receipts record (the subject's, and each mutant's inside
/// the body) are of the earlier stamping. The copies are byte-for-byte upstream files and are not
/// edited here, so until the library re-issues on an engine with that change and the engine
/// copies the files again, the comparison leaves out the value of each `content_id` member and
/// nothing else: the member is replaced by a placeholder where it stands, so each side must hold
/// the same number of them in the same places, and each value must be a well-formed id. The check
/// that every recorded id is of the earlier stamping is what ends the interim: it fails as soon as
/// re-issued copies arrive, and the comparison then goes back to the ids themselves.
fn agrees_apart_from_content_ids(
    issued: &serde_json::Value,
    library: &serde_json::Value,
) -> Result<(), String> {
    for key in ["spec_id", "passed"] {
        if issued[key] != library[key] || issued[key].is_null() {
            return Err(format!("{key}: {} against {}", issued[key], library[key]));
        }
    }
    let (mut issued_ids, mut library_ids) = (Vec::new(), Vec::new());
    for key in ["content_id", "body"] {
        if issued[key].is_null() || library[key].is_null() {
            return Err(format!("{key} is missing"));
        }
    }
    issued_ids.push(issued["content_id"].as_str().unwrap_or("").to_owned());
    library_ids.push(library["content_id"].as_str().unwrap_or("").to_owned());
    let issued_body = with_content_ids_replaced(&issued["body"], &mut issued_ids);
    let library_body = with_content_ids_replaced(&library["body"], &mut library_ids);
    if issued_body != library_body {
        return Err("body: differs outside the values of its content ids".to_owned());
    }
    if issued_ids.len() != library_ids.len() {
        return Err(format!(
            "{} content ids against {}",
            issued_ids.len(),
            library_ids.len()
        ));
    }
    for (issued, library) in issued_ids.iter().zip(&library_ids) {
        for id in [issued, library] {
            let digest = id.strip_prefix("oce:canon1:").unwrap_or("");
            if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("`{id}` is not a content id"));
            }
        }
        if issued == library {
            return Err(format!(
                "{issued} is recorded by the library's receipt: the copies were re-issued, so \
                 compare the content ids again and close issue #1235"
            ));
        }
    }
    Ok(())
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
        // The engine version is part of the receipt id. The local golden below pins both, and
        // the content ids the comparison with the library's receipt leaves out (issue #1235).
        let library: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let issued: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        agrees_apart_from_content_ids(&issued, &library)
            .unwrap_or_else(|why| panic!("{rule}: {why}"));
        assert!(
            run.stdout == golden(rule),
            "{rule}: stdout is not the golden receipt\n{}",
            run.stdout_text()
        );
    }
}

#[test]
fn the_comparison_with_a_library_receipt_ignores_content_id_values_and_nothing_else() {
    for rule in ["AHU-0016", "AHU-0004"] {
        let library: serde_json::Value = serde_json::from_slice(
            &fs::read(crate_dir().join(LIBRARY).join(rule).join("receipt.json")).unwrap(),
        )
        .unwrap();
        let issued: serde_json::Value = serde_json::from_slice(&golden(rule)).unwrap();
        assert_eq!(agrees_apart_from_content_ids(&issued, &library), Ok(()));
        // The receipts do hold ids to leave out, and a body to compare.
        let mut ids = Vec::new();
        let body = with_content_ids_replaced(&library["body"], &mut ids);
        assert!(body["scenarios"].as_array().is_some_and(|s| !s.is_empty()));
        assert_eq!(body["status"], "pass");

        let refused = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut edited = issued.clone();
            edit(&mut edited);
            assert_ne!(edited, issued, "{rule}: the edit changed nothing");
            agrees_apart_from_content_ids(&edited, &library)
                .expect_err("an edited receipt must not agree")
        };
        // A failed run.
        assert!(refused(&|r| r["passed"] = false.into()).starts_with("passed"));
        // Another set of vectors.
        assert!(refused(&|r| r["spec_id"] = "oce:vectors:other".into()).starts_with("spec_id"));
        // A wrong body: its status, one scenario's status, a total, the clock.
        assert!(refused(&|r| r["body"]["status"] = "fail".into()).starts_with("body"));
        assert!(
            refused(&|r| r["body"]["scenarios"][0]["status"] = "fail".into()).starts_with("body")
        );
        assert!(refused(&|r| r["body"]["clock"]["step_s"] = 61.into()).starts_with("body"));
        assert!(
            refused(&|r| {
                let scenarios = r["body"]["scenarios"].as_array_mut().unwrap();
                scenarios.pop();
            })
            .starts_with("body")
        );
        // A content id that is missing, malformed, or an id of the library's stamping.
        assert!(
            refused(&|r| {
                r.as_object_mut().unwrap().remove("content_id");
            })
            .starts_with("content_id")
        );
        assert!(
            refused(&|r| r["content_id"] = "oce:canon1:00".into()).contains("is not a content id")
        );
        let recorded = library["content_id"].clone();
        assert!(refused(&|r| r["content_id"] = recorded.clone()).contains("issue #1235"));
        // An id named anything else is compared like every other member.
        assert!(
            refused(&|r| r["body"]["clock"]["content_id_of_clock"] = "x".into())
                .starts_with("body")
        );
    }
    // A mutant's id inside the body is left out like the subject's; a mutant's verdict is not.
    let library: serde_json::Value = serde_json::from_slice(
        &fs::read(crate_dir().join(LIBRARY).join("AHU-0016/receipt.json")).unwrap(),
    )
    .unwrap();
    let issued: serde_json::Value = serde_json::from_slice(&golden("AHU-0016")).unwrap();
    let mut ids = Vec::new();
    with_content_ids_replaced(&library["body"], &mut ids);
    assert_eq!(ids.len(), 3, "three mutants in the library's receipt");
    let mut survived = issued.clone();
    survived["body"]["mutants"]["entries"][0]["status"] = "survived".into();
    assert!(
        agrees_apart_from_content_ids(&survived, &library)
            .unwrap_err()
            .starts_with("body")
    );
    let mut fewer = issued.clone();
    fewer["body"]["mutants"]["entries"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(
        agrees_apart_from_content_ids(&fewer, &library)
            .unwrap_err()
            .starts_with("body")
    );
    // An id that moved to another member, or went missing where the library holds one, is a
    // difference of position: the placeholder stands only where an id stood.
    let mut misplaced = issued.clone();
    let entry = misplaced["body"]["mutants"]["entries"][0]
        .as_object_mut()
        .unwrap();
    let id = entry.remove("content_id").expect("the mutant's id");
    assert!(
        agrees_apart_from_content_ids(&misplaced, &library)
            .unwrap_err()
            .starts_with("body")
    );
    misplaced["body"]["clock"]["content_id"] = id;
    assert!(
        agrees_apart_from_content_ids(&misplaced, &library)
            .unwrap_err()
            .starts_with("body")
    );
    let mut recorded = issued;
    recorded["body"]["mutants"]["entries"][1]["content_id"] = ids[1].clone().into();
    assert!(
        agrees_apart_from_content_ids(&recorded, &library)
            .unwrap_err()
            .contains("issue #1235")
    );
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
