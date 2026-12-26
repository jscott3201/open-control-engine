//! The in-repo replay gate (vectors note decision 19, owner ruling 10; M3 gate row "In-repo rules
//! replay"; GitHub issue #522): the built `oce` binary verifies both in-repo library rules, read
//! in place under `crates/oce-api/tests/fixtures/library_rules/`, and each run must exit 0 with
//! stdout equal, byte for byte, to `oce-verify`'s golden receipt of that rule, and agree with the
//! receipt the library issued for it, content ids included (what a receipt says of the Checked run
//! aside, while the library's copies are older than issue #1279). It runs in the leverage lane, so
//! every leverage and engine PR executes it. A change to the engine that moves a content id, a result or
//! a frame count of either rule fails here, and re-blessing the golden receipts in `oce-verify`
//! does not mend it: the library's receipts are copied, never re-issued in this repository.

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
    assert_eq!(checked, 9, "two graphs and seven mutants");
}

/// Compare the receipt this build issued for a rule with the receipt the library issued for it:
/// the content id, the spec id, the pass result and the whole body, which holds each mutant's
/// content id. The library's receipt records the engine version that stamped it, and its receipt
/// id covers that version, so those two are pinned by the golden receipt alone.
///
/// A receipt issued before every scenario ran in Checked execution too (issue #1279) says nothing
/// of that run, so against such a copy this build's three members about it are held to what they
/// must say of a rule that a host accepts, then left out of the comparison ([`before_checked`]).
fn compare_with_library(
    issued: &serde_json::Value,
    library: &serde_json::Value,
) -> Result<(), String> {
    for key in ["content_id", "spec_id", "passed"] {
        if issued[key].is_null() || issued[key] != library[key] {
            return Err(format!("{key}: {} against {}", issued[key], library[key]));
        }
    }
    let mut body = issued["body"].clone();
    if library["body"]["totals"]["checked_frames"].is_null() {
        before_checked(&mut body)?;
    }
    if body.is_null() || body != library["body"] {
        return Err(format!("body: {body:#}\nagainst {:#}", library["body"]));
    }
    Ok(())
}

/// Take what `body` says of the Checked run out of it: each scenario's `checked` and
/// `reference_status`, and the totals' `checked_frames`. Each must say that Checked execution
/// accepted every frame Reference execution did, and that the verdict is the comparison's.
fn before_checked(body: &mut serde_json::Value) -> Result<(), String> {
    fn take(object: &mut serde_json::Value, key: &str) -> serde_json::Value {
        object
            .as_object_mut()
            .and_then(|object| object.remove(key))
            .unwrap_or_default()
    }
    let same = |what: &str, found: serde_json::Value, wanted: &serde_json::Value| {
        if found.is_null() || found != *wanted {
            return Err(format!("body: {what} is {found}, not {wanted}"));
        }
        Ok(())
    };
    for scenario in body["scenarios"].as_array_mut().into_iter().flatten() {
        let reference_status = take(scenario, "reference_status");
        same("reference_status", reference_status, &scenario["status"])?;
        let checked = take(scenario, "checked");
        let accepted = serde_json::json!({ "frames": scenario["frames"] });
        same("checked", checked, &accepted)?;
    }
    let checked_frames = take(&mut body["totals"], "checked_frames");
    same("checked_frames", checked_frames, &body["totals"]["frames"])
}

/// The receipt the library issued for `rule`, as copied.
fn library_receipt(rule: &str) -> serde_json::Value {
    let path = crate_dir().join(LIBRARY).join(rule).join("receipt.json");
    serde_json::from_slice(&fs::read(path).expect("the library's receipt")).unwrap()
}

#[test]
fn both_in_repo_rules_verify_to_their_golden_receipts() {
    for rule in ["AHU-0016", "AHU-0004"] {
        let vectors = format!("{LIBRARY}/{rule}/vectors.json");
        let subject = format!("{LIBRARY}/{rule}/graph.cxf.jsonld");
        let run = oce(&["verify", &vectors, "--subject", &subject], b"");
        assert_eq!(run.code, 0, "{rule}\n{}", run.transcript());
        assert!(run.stderr.is_empty(), "{rule}: {}", run.transcript());
        let issued: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        compare_with_library(&issued, &library_receipt(rule))
            .unwrap_or_else(|why| panic!("{rule}: {why}"));
        assert!(
            run.stdout == golden(rule),
            "{rule}: stdout is not the golden receipt\n{}",
            run.stdout_text()
        );
    }
}

#[test]
fn the_comparison_with_a_library_receipt_sees_every_content_id() {
    let mut mutants = 0;
    for rule in ["AHU-0016", "AHU-0004"] {
        let library = library_receipt(rule);
        let issued: serde_json::Value = serde_json::from_slice(&golden(rule)).unwrap();
        assert_eq!(compare_with_library(&issued, &library), Ok(()));
        // `differs` is the member that a receipt edited at `pointer` is refused for.
        let differs = |pointer: &str, value: serde_json::Value| {
            let mut edited = issued.clone();
            let member = edited.pointer_mut(pointer).expect("the member");
            assert_ne!(
                *member, value,
                "{rule}: {pointer}: the edit changes nothing"
            );
            *member = value;
            let why = compare_with_library(&edited, &library).expect_err("an edited receipt");
            why.split(':').next().unwrap().to_owned()
        };
        // The id of another well-formed subject, then no id at all.
        let other = format!("oce:canon1:{}", "0".repeat(64));
        assert_eq!(differs("/content_id", other.clone().into()), "content_id");
        assert_eq!(
            differs("/content_id", serde_json::Value::Null),
            "content_id"
        );
        let entries = issued["body"]["mutants"]["entries"].as_array().unwrap();
        for index in 0..entries.len() {
            let id = format!("/body/mutants/entries/{index}/content_id");
            assert_eq!(differs(&id, other.clone().into()), "body");
            mutants += 1;
        }
        assert_eq!(differs("/spec_id", "spec:other".into()), "spec_id");
        assert_eq!(differs("/passed", false.into()), "passed");
        assert_eq!(differs("/body/scenarios/0/status", "fail".into()), "body");
        assert_eq!(
            differs("/body/scenarios/0/reference_status", "fail".into()),
            "body"
        );
        assert_eq!(
            differs("/body/scenarios/0/checked/frames/refused", 1.into()),
            "body"
        );
        assert_eq!(
            differs("/body/totals/checked_frames/executed", 1.into()),
            "body"
        );
    }
    assert_eq!(mutants, 7, "every mutant of both rules has an id");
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
