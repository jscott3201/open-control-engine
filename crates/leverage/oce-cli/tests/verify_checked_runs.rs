//! `oce verify` on scenarios that only Checked execution, the mode a host runs, refuses (vectors
//! note, "Both execution modes"; issue #1279): exit 1, with the frame, the block and the site in
//! the receipt, in the `--out` report and in the lines for a person, beside what the comparison
//! said. The set and the subject are `oce-verify`'s fixtures, read in place. Regenerate the
//! transcripts with `OCE_BLESS_CLI=1`.

mod support;

use std::fs;

use serde_json::{Value, json};
use support::{case, case_in, crate_dir, oce, scratch};

const VERIFY_FIXTURES: &str = "../oce-verify/tests/fixtures";

fn subject(name: &str) -> String {
    format!("{VERIFY_FIXTURES}/subjects/{name}.cxf.json")
}

fn refused_set() -> String {
    format!("{VERIFY_FIXTURES}/receipts/checked_refused.vectors.json")
}

#[test]
fn a_frame_only_checked_refuses_answers_no_with_its_site_in_the_receipt() {
    let (vectors, ratio) = (refused_set(), subject("ratio_alarm"));
    let args = ["verify", vectors.as_str(), "--subject", ratio.as_str()];
    case("verify_checked_refused", 1, &args, b"");
    let run = oce(&args, b"");
    let golden = crate_dir()
        .join(VERIFY_FIXTURES)
        .join("receipts/checked_refused.receipt.json");
    assert_eq!(run.stdout, fs::read(golden).expect("the golden receipt"));
}

#[test]
fn each_refused_scenario_has_a_line_for_a_person() {
    let (vectors, ratio) = (refused_set(), subject("ratio_alarm"));
    let args = [
        "--render",
        "always",
        "verify",
        vectors.as_str(),
        "--subject",
        ratio.as_str(),
    ];
    case("verify_checked_refused_render", 1, &args, b"");
    let text = String::from_utf8(oce(&args, b"").stderr).expect("UTF-8");
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("is refused in Checked execution"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    for (line, scenario, comparison) in [
        (lines[0], "refused_while_the_output_is_right", "pass"),
        (lines[1], "refused_and_wrong", "fail"),
    ] {
        assert!(line.contains(&format!("scenario `{scenario}` ")), "{line}");
        assert!(line.contains("urn:verify:ratio#top.ratio"), "{line}");
        assert!(line.contains("output port 0"), "{line}");
        assert!(
            line.ends_with(&format!("in Reference execution: {comparison}")),
            "{line}"
        );
    }
}

#[test]
fn the_report_lists_each_refused_scenario_when_the_receipt_goes_to_a_file() {
    let dir = scratch("verify_out_checked_refused");
    let from = crate_dir().join(VERIFY_FIXTURES);
    for (source, name) in [
        ("receipts/checked_refused.vectors.json", "vectors.json"),
        ("subjects/ratio_alarm.cxf.json", "ratio.cxf.json"),
    ] {
        fs::copy(from.join(source), dir.join(name)).expect("copy");
    }
    fs::create_dir(dir.join("out")).expect("out");
    let args = [
        "verify",
        "vectors.json",
        "--subject",
        "ratio.cxf.json",
        "--out",
        "out",
    ];
    case_in(&dir, "verify_out_checked_refused", 1, &args);
    let run = support::oce_in(&dir, &args, b"");
    let report: Value = serde_json::from_slice(&run.stdout).expect("a report");
    let refusals = report["checked_refusals"].as_array().expect("a list");
    assert_eq!(refusals.len(), 2);
    assert_eq!(
        refusals[0],
        json!({
            "scenario": "refused_while_the_output_is_right",
            "reference_status": "pass",
            "t": 180.0,
            "tick": 3,
            "refusal": "numeric",
            "subject": "urn:verify:ratio#top.ratio",
            "block": "CDL.Reals.Divide",
            "block_index": 0,
            "value": "positive-infinity",
            "pass": "emit",
            "site": "output port 0"
        })
    );
    // The report says what the receipt says, under the same keys.
    let receipt: Value = serde_json::from_slice(
        &fs::read(dir.join("out/receipt.json")).expect("the receipt is written"),
    )
    .expect("JSON");
    let scenarios = receipt["body"]["scenarios"].as_array().expect("scenarios");
    for (listed, scenario) in refusals.iter().zip(&scenarios[1..]) {
        let mut expected = scenario["checked"]["refusal"].clone();
        expected["scenario"] = scenario["name"].clone();
        expected["reference_status"] = scenario["reference_status"].clone();
        assert_eq!(*listed, expected);
    }
}

#[test]
fn a_subject_only_checked_refuses_to_load_is_an_error_that_names_the_mode() {
    let dir = scratch("verify_checked_load_refused");
    let from = crate_dir().join(VERIFY_FIXTURES);
    fs::copy(
        from.join("subjects/pulse.cxf.json"),
        dir.join("pulse.cxf.json"),
    )
    .expect("copy");
    fs::write(
        dir.join("vectors.json"),
        r#"{"schema": "oce/vectors/v1", "clock": {"step_s": 60, "horizon_s": 60},
            "scenarios": [{"name": "s", "inputs": {}, "expect": []}]}"#,
    )
    .expect("write");
    let args = ["verify", "vectors.json", "--subject", "pulse.cxf.json"];
    case_in(&dir, "verify_checked_load_refused", 2, &args);
    let report: Value =
        serde_json::from_slice(&support::oce_in(&dir, &args, b"").stdout).expect("a report");
    let error = &report["errors"][0];
    assert_eq!(error["code"], "subject-load-failed");
    assert!(
        error["detail"].as_str().expect("text").contains("Checked"),
        "{error}"
    );
}

#[test]
fn a_switch_after_a_divide_does_not_keep_a_rule_from_being_refused() {
    // The Switch does not select the quotient while `den` is zero, so the output is right.
    let dir = scratch("verify_checked_switch_after_divide");
    fs::copy(
        crate_dir()
            .join(VERIFY_FIXTURES)
            .join("subjects/switched_ratio.cxf.json"),
        dir.join("switched.cxf.json"),
    )
    .expect("copy");
    fs::write(
        dir.join("vectors.json"),
        r#"{"schema": "oce/vectors/v1", "clock": {"step_s": 60, "horizon_s": 120},
            "scenarios": [{"name": "guarded", "inputs": {"num": 5.0, "den": 0.0},
                "expect": [{"output": "y", "from_s": 0, "to_s": 120, "equals": 5.0}]}]}"#,
    )
    .expect("write");
    let args = [
        "--render",
        "always",
        "verify",
        "vectors.json",
        "--subject",
        "switched.cxf.json",
    ];
    case_in(&dir, "verify_checked_switch_after_divide", 1, &args);
    let run = support::oce_in(&dir, &args, b"");
    let receipt: Value = serde_json::from_slice(&run.stdout).expect("a receipt");
    let scenario = &receipt["body"]["scenarios"][0];
    assert_eq!(scenario["reference_status"], "pass");
    assert_eq!(scenario["status"], "fail");
    let refusal = &scenario["checked"]["refusal"];
    assert_eq!(refusal["tick"], 0);
    assert_eq!(refusal["subject"], "urn:verify:switched#top.ratio");
}

#[test]
fn a_receipt_that_cannot_be_written_leaves_the_refusals_in_the_report() {
    let (vectors, ratio) = (refused_set(), subject("ratio_alarm"));
    let missing = scratch("verify_checked_write_failed").join("missing");
    let args = [
        "verify",
        vectors.as_str(),
        "--subject",
        ratio.as_str(),
        "--out",
        missing.to_str().expect("UTF-8"),
    ];
    let run = oce(&args, b"");
    assert_eq!(run.code, 2);
    let report: Value = serde_json::from_slice(&run.stdout).expect("a report");
    assert_eq!(report["errors"][0]["code"], "write-failed", "{report}");
    assert_eq!(report["checked_refusals"].as_array().map(Vec::len), Some(2));
    assert!(report.get("passed").is_none(), "no receipt, no verdict");
}
