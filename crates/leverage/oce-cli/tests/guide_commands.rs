//! The commands that the guide's pages give a reader, run as the reader runs them, with the results
//! that the pages promise. `tests/fixtures/guide/<page>.sh` holds the shell blocks of
//! `docs/guide/<page>.md`, and `scripts/docs/test_check_links.py` holds the two copies to each
//! other: a change of a page alone runs no Rust test, so this one cannot read the page.
//!
//! The commands start at the root of a checkout and call `target/debug/oce`. Here that root is a
//! scratch folder that links to the crates and to the binary under test.
#![cfg(unix)]

mod support;

use std::os::unix::fs::symlink;
use std::process::Command;

use serde_json::{Value, json};
use support::{BLESS_VAR, author_fixture, crate_dir, oce, scratch};

/// `mktemp -d` of macOS makes its folder outside of the scratch folder, where it would stay.
const PRELUDE: &str = "mktemp() { mkdir work && echo \"$PWD/work\"; }\n";

/// Paste the commands of a page into one shell: its exit status and the reports of `oce`, in order.
fn follow(page: &str) -> (Option<i32>, Vec<Value>) {
    let root = scratch(&format!("guide_{page}"));
    let crates = crate_dir().join("../..").canonicalize().expect("crates/");
    symlink(crates, root.join("crates")).expect("link to the crates");
    std::fs::create_dir_all(root.join("target/debug")).expect("target/debug");
    symlink(env!("CARGO_BIN_EXE_oce"), root.join("target/debug/oce")).expect("link to oce");

    let file = crate_dir().join(format!("tests/fixtures/guide/{page}.sh"));
    let commands = std::fs::read_to_string(file).expect("the commands of the page");
    let output = Command::new("bash")
        .args(["-uc", &format!("{PRELUDE}{commands}")])
        .current_dir(&root)
        .env_remove(BLESS_VAR)
        .output()
        .expect("bash runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr, "", "docs/guide/{page}.md: a command complains");
    let reports = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .expect("each command prints one report");
    (output.status.code(), reports)
}

/// The command of each report, with whether it succeeded.
fn outcomes(reports: &[Value]) -> Vec<(Option<&str>, Option<bool>)> {
    reports
        .iter()
        .map(|report| (report["command"].as_str(), report["ok"].as_bool()))
        .collect()
}

#[test]
fn sequence_page_checks_both_decisions_and_shows_the_missing_file() {
    let (status, reports) = follow("sequence");
    let [check, verify, missing] = &reports[..] else {
        panic!("three commands print a report, not {}", reports.len());
    };

    assert_eq!(check["ok"], true);
    assert_eq!(check["block_count"], 2);
    let inputs = check["inputs"].as_array().expect("inputs");
    let name = |input: &Value| {
        let path = input["path"].as_str().expect("a path");
        path.rsplit('.').next().map(str::to_owned)
    };
    let inputs: Vec<_> = inputs
        .iter()
        .map(|i| json!([name(i), i["type"], i["unit"]]))
        .collect();
    assert_eq!(
        json!(inputs),
        json!([["TOut", "Real", "K"], ["TOutCut", "Real", "K"]])
    );

    let body = &verify["body"];
    assert_eq!(body["status"], "pass");
    let scenarios = body["scenarios"].as_array().expect("scenarios");
    let scenarios: Vec<_> = scenarios
        .iter()
        .map(|s| json!([s["name"], s["frames"]["executed"], s["instants"]["passed"]]))
        .collect();
    assert_eq!(
        json!(scenarios),
        json!([["warm_outside_air", 11, 11], ["cool_outside_air", 11, 11]])
    );

    assert_eq!(status, Some(2), "the last command names no file");
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["errors"][0]["code"], "not-found");
    assert_eq!(missing["input"], "econ_enable.oce");
}

#[test]
fn workflow_page_exchanges_the_variant_and_replays_both_thresholds() {
    let (status, reports) = follow("workflow");
    assert_eq!(status, Some(0));
    let commands = [
        "validate", "check", "emit", "import", "validate", "check", "replay", "replay",
    ];
    assert_eq!(
        outcomes(&reports),
        commands.map(|command| (Some(command), Some(true)))
    );

    let original = oce(&["check", &author_fixture("text/econ_enable.oce")], b"").report();
    let (variant, back) = (&reports[1], &reports[5]);
    assert_eq!(variant["block_count"], 2);
    assert_ne!(variant["content_id"], original["content_id"]);
    assert_eq!(
        back["content_id"], variant["content_id"],
        "CXF keeps the identity"
    );

    // The table of the page: the output at the original threshold, and at the variant's.
    for (replay, column) in [
        (&reports[6], json!([false, false, true, true, false])),
        (&reports[7], json!([false, false, false, false, false])),
    ] {
        let trace = &replay["trace"];
        assert_eq!(trace["status"], json!([0, 0, 0, 0, 0]));
        assert_eq!(trace["times"], json!([0.0, 60.0, 120.0, 180.0, 240.0]));
        assert_eq!(trace["outputs"][0]["values"], column);
    }
}
