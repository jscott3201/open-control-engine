//! Real engine runs, including negative controls with regenerated stamps and hashes.
use super::*;
use oce_verify::{Failure, MutantStatus, ReceiptBody, ReceiptValue};

const REAL: &str = "sequence sample
derived_from none

in params : Real
out result : Real

block gain = CDL.Reals.MultiplyByParameter(k = 2.0)

params -> gain.u
gain.y -> result
";
fn real_vectors() -> Value {
    json!({"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":2},
        "scenarios":[{"name":"positive","inputs":{"params":3.0},"expect":[{"output":"result","from_s":0,"to_s":1,"equals":6.0}]}],
        "mutants":[{"path":PATH}]})
}
fn body(r: &mut Receipt) -> &mut oce_verify::VectorBody {
    let ReceiptBody::Vectors(b) = &mut r.body else {
        unreachable!()
    };
    b
}
fn failure(r: &mut Receipt) -> &mut Failure {
    &mut body(r).mutants.as_mut().unwrap().entries[0]
        .caught_by
        .as_mut()
        .unwrap()
        .failure
}
#[test]
fn source_names_strip_only_the_outer_extension() {
    for stems in [
        &["x.cxf.jsonld"][..],
        &["x", "x.cxf.jsonld"],
        &["x.oce", "x.oce.oce"],
    ] {
        let mut v = real_vectors();
        v["mutants"] = Value::Array(
            stems
                .iter()
                .map(|s| json!({"path":format!("mutants/{s}.cxf.jsonld")}))
                .collect(),
        );
        let (mut files, r) = run(RUNNING, REAL, &REAL.replace("2.0", "3.0"), v);
        let mut doc = index(&files, &r);
        doc["bundles"][0]["verified"]["mutants"] =
            json!({"caught":stems.len(),"total":stems.len()});
        verify(&doc, &files).unwrap();
        let path = format!("mutants/{}.oce", stems.last().unwrap());
        files.insert(path, vec![0xff]);
        doc["bundles"][0]["files"] = manifest(&files);
        assert_eq!(verify(&doc, &files).unwrap_err(), EmitMismatch);
    }
}
#[test]
fn cross_version_real_catches_are_compared_after_structural_checks() {
    let (mut files, mut r) = run("0.1.2", REAL, &REAL.replace("2.0", "3.0"), real_vectors());
    assert!(
        verify(&index(&files, &r), &files)
            .unwrap()
            .differing_catches
            .is_empty()
    );
    for (actual, t, accepted) in [
        (ReceiptValue::Real(999.0), 0.0, true),
        (ReceiptValue::Integer(9), 0.0, false),
        (ReceiptValue::Real(6.0), 0.0, false),
        (ReceiptValue::Real(9.0), 2.0, false),
    ] {
        let Failure::ValueMismatch {
            actual: a, t: time, ..
        } = failure(&mut r)
        else {
            unreachable!()
        };
        *a = actual;
        *time = t;
        record(&mut files, &mut r);
        let result = verify(&index(&files, &r), &files);
        if accepted {
            assert_eq!(result.unwrap().differing_catches, [PATH]);
        } else {
            assert_eq!(result.unwrap_err(), ReceiptMismatch);
        }
    }
}
#[test]
fn differences_are_reported_in_vector_order_only_across_versions() {
    let mut v = real_vectors();
    let paths = ["mutants/z.cxf.jsonld", PATH, "mutants/a.cxf.jsonld"];
    v["mutants"] = json!(paths.map(|path| json!({"path":path})));
    for version in [RUNNING, "0.1.2"] {
        let (mut files, mut r) = run(version, REAL, &REAL.replace("2.0", "3.0"), v.clone());
        for entry in &mut body(&mut r).mutants.as_mut().unwrap().entries {
            if entry.path != PATH {
                let Failure::ValueMismatch { actual, .. } =
                    &mut entry.caught_by.as_mut().unwrap().failure
                else {
                    unreachable!()
                };
                *actual = ReceiptValue::Real(999.0);
            }
        }
        record(&mut files, &mut r);
        let mut doc = index(&files, &r);
        doc["bundles"][0]["verified"]["mutants"] = json!({"caught":3,"total":3});
        let result = verify(&doc, &files);
        if version == RUNNING {
            assert_eq!(result.unwrap_err(), ReceiptMismatch);
        } else {
            assert_eq!(result.unwrap().differing_catches, [paths[0], paths[2]]);
        }
    }
}
#[test]
fn params_is_a_legal_input_but_edits_and_tolerance_are_not_allowed() {
    let (mut files, r) = run(RUNNING, REAL, &REAL.replace("2.0", "3.0"), real_vectors());
    verify(&index(&files, &r), &files).unwrap();
    for i in 0..3 {
        let mut v = real_vectors();
        match i {
            0 => v["params"] = json!({}),
            1 => v["scenarios"][0]["params"] = json!({}),
            _ => {
                v["scenarios"][0]["expect"][0] =
                    json!({"output":"result","from_s":0,"to_s":1,"within":{"atoly":0.1},"of":6.0})
            }
        }
        let raw = encode(&v);
        let set = VectorSet::from_json_bytes(&raw, &Default::default()).unwrap();
        assert_eq!(set.uses_tolerance(), i == 2);
        files.insert("vectors.json".into(), raw);
        assert_eq!(
            verify(&index(&files, &r), &files).unwrap_err(),
            InvalidBundle
        );
    }
}
#[test]
fn frame_refusal_is_a_catch_but_fails_the_library_bar() {
    let (files, mut r) = run(
        RUNNING,
        REAL,
        &REAL.replace("params : Real", "params : Real @max 2.0"),
        real_vectors(),
    );
    assert!(r.header.passed);
    assert!(matches!(failure(&mut r), Failure::FrameRefused { .. }));
    assert_eq!(
        verify(&index(&files, &r), &files).unwrap_err(),
        VerificationFailed
    );
}
#[test]
fn different_graph_that_matches_all_windows_survives() {
    let (files, mut r) = run(
        RUNNING,
        REAL,
        &REAL.replace("gain", "other"),
        real_vectors(),
    );
    assert_eq!(
        body(&mut r).mutants.as_ref().unwrap().entries[0].status,
        MutantStatus::Survived
    );
    assert_eq!(
        verify(&index(&files, &r), &files).unwrap_err(),
        VerificationFailed
    );
}
#[test]
fn missing_diagnostics_require_the_expected_tick() {
    let subject=SOURCE.replace("signal -> gate.u","block alarm = CDL.Utilities.Assert(message = \"low\")\n\nsignal -> alarm.u\nsignal -> gate.u");
    let mut v = real_vectors();
    v["scenarios"][0] = json!({"name":"alarm","inputs":{"signal":false},"expect":[{"at_s":0,"diagnostic":{"block":"CDL.Utilities.Assert","code":"assert-condition-false","message":"low"}}]});
    for version in [RUNNING, "0.1.2"] {
        let (mut files, mut r) = run(version, &subject, SOURCE, v.clone());
        assert!(matches!(failure(&mut r), Failure::DiagnosticMissing { .. }));
        assert!(
            verify(&index(&files, &r), &files)
                .unwrap()
                .differing_catches
                .is_empty()
        );
        let Failure::DiagnosticMissing { t, .. } = failure(&mut r) else {
            unreachable!()
        };
        *t = 1.0;
        record(&mut files, &mut r);
        assert_eq!(
            verify(&index(&files, &r), &files).unwrap_err(),
            ReceiptMismatch
        );
    }
}
#[test]
fn stored_output_must_match_the_window_even_if_declared() {
    let subject = REAL.replace("out result : Real", "out result : Real\nout other : Real")
        + "gain.y -> other\n";
    let (mut files, mut r) = run(
        "0.1.2",
        &subject,
        &subject.replace("2.0", "3.0"),
        real_vectors(),
    );
    verify(&index(&files, &r), &files).unwrap();
    let Failure::ValueMismatch { output, .. } = failure(&mut r) else {
        unreachable!()
    };
    *output = output.replace("result", "other");
    record(&mut files, &mut r);
    assert_eq!(
        verify(&index(&files, &r), &files).unwrap_err(),
        ReceiptMismatch
    );
}
#[test]
fn identical_failure_in_another_scenario_is_a_reported_difference() {
    let mut v = real_vectors();
    let mut second = v["scenarios"][0].clone();
    second["name"] = json!("second");
    v["scenarios"].as_array_mut().unwrap().push(second);
    let (mut files, mut r) = run("0.1.2", REAL, &REAL.replace("2.0", "3.0"), v);
    let catch = body(&mut r).mutants.as_mut().unwrap().entries[0]
        .caught_by
        .as_mut()
        .unwrap();
    assert_eq!(catch.scenario, "positive");
    catch.scenario = "second".into();
    record(&mut files, &mut r);
    assert_eq!(
        verify(&index(&files, &r), &files)
            .unwrap()
            .differing_catches,
        [PATH]
    );
}
#[test]
fn mutant_load_warning_is_fatal_even_when_the_mutant_is_caught() {
    let mutant = REAL
        .replace("2.0", "3.0")
        .replace("out result", "in spare : Real\nout result");
    let (files, mut r) = run(RUNNING, REAL, &mutant, real_vectors());
    assert!(r.header.passed);
    assert_eq!(body(&mut r).load_warnings_total, 0);
    let mut engine = oce_api::Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let warnings = engine.load_cxf(&files[PATH]).unwrap().0.warnings;
    assert!(!warnings.is_empty());
    let idx = Index::read(&encode(&index(&files, &r))).unwrap();
    let selector = format!("A@{}", r.header.content_id);
    let error = idx
        .resolve(&Selector::parse(&selector).unwrap())
        .unwrap()
        .verify_detailed(&files)
        .unwrap_err();
    assert_eq!(error.at, PATH);
    assert_eq!(error.cause, Some("load-warning"));
    assert_eq!(
        std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<Refusal>(),
        Some(&VerificationFailed)
    );
    assert!(error.to_string().contains(PATH));
    assert_eq!(
        error.diagnostic_codes,
        warnings.iter().map(|d| d.code.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(
        verify(&index(&files, &r), &files).unwrap_err(),
        VerificationFailed
    );
}
#[test]
fn only_the_translation_version_may_change() {
    let (files, r) = bundle("0.1.2");
    for path in ["graph.cxf.jsonld", PATH] {
        let mut bad = files.clone();
        let changed = String::from_utf8(files[path].clone())
            .unwrap()
            .replace("open-control-engine", "different-tool");
        assert_ne!(changed.as_bytes(), files[path]);
        bad.insert(path.into(), changed.into_bytes());
        assert_eq!(verify(&index(&bad, &r), &bad).unwrap_err(), EmitMismatch);
    }
}

/// `ratio` compares `num / den` with 2, so an infinite quotient reaches no output.
const RATIO: &str = "sequence sample
derived_from none

in num : Real
in den : Real
out result : Boolean

block ratio = CDL.Reals.Divide
block above = CDL.Reals.GreaterThreshold(t = 2.0)

num -> ratio.u1
den -> ratio.u2
ratio.y -> above.u
above.y -> result
";
fn ratio_vectors(den: f64) -> Value {
    json!({"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":2},
        "scenarios":[{"name":"high","inputs":{"num":5.0,"den":den},"expect":[{"output":"result","from_s":0,"to_s":2,"equals":true}]}],
        "mutants":[{"path":PATH}]})
}
fn verify_detailed(
    files: &Files,
    r: &Receipt,
) -> Result<Verified, oce_registry::VerificationError> {
    let idx = Index::read(&encode(&index(files, r))).unwrap();
    let selector = format!("A@{}", r.header.content_id);
    idx.resolve(&Selector::parse(&selector).unwrap())
        .unwrap()
        .verify_detailed(files)
}
#[test]
fn a_rule_that_only_checked_execution_refuses_fails_the_library_bar_with_its_cause() {
    let mutant = RATIO.replace("2.0", "9.0");
    let (files, r) = run(RUNNING, RATIO, &mutant, ratio_vectors(1.0));
    verify(&index(&files, &r), &files).unwrap();
    // The output is right on every tick, as it is above, and the quotient is an infinity.
    let (files, mut r) = run(RUNNING, RATIO, &mutant, ratio_vectors(0.0));
    let scenario = &body(&mut r).scenarios[0];
    assert_eq!(scenario.reference_status, oce_verify::ScenarioStatus::Pass);
    assert!(scenario.checked.refusal.is_some());
    let error = verify_detailed(&files, &r).unwrap_err();
    assert_eq!(
        (error.refusal, error.at.as_str(), error.cause),
        (VerificationFailed, "vectors.json", Some("checked-refused"))
    );
    assert!(error.to_string().contains("the mode a host runs"));
    // A wrong output is a failed comparison: with a divisor of 1, where Checked accepts every
    // frame, and with 0, where it refuses one as well.
    for (den, refused) in [(1.0, false), (0.0, true)] {
        let mut wrong = ratio_vectors(den);
        wrong["scenarios"][0]["expect"][0]["equals"] = json!(false);
        let (files, mut r) = run(RUNNING, RATIO, &mutant, wrong);
        let scenario = &body(&mut r).scenarios[0];
        assert_eq!(scenario.reference_status, oce_verify::ScenarioStatus::Fail);
        assert_eq!(scenario.checked.refusal.is_some(), refused);
        let error = verify_detailed(&files, &r).unwrap_err();
        assert_eq!(
            (error.refusal, error.cause),
            (VerificationFailed, None),
            "{den}"
        );
    }
}
#[test]
fn a_receipt_that_does_not_record_the_checked_run_is_refused_from_any_engine() {
    for version in [RUNNING, "0.1.2"] {
        let (mut files, r) = run(version, REAL, &REAL.replace("2.0", "3.0"), real_vectors());
        verify(&index(&files, &r), &files).unwrap();
        files.insert("receipt.json".into(), without_the_checked_run(&files));
        let error = verify_detailed(&files, &r).unwrap_err();
        assert_eq!(
            (error.refusal, error.at.as_str(), error.cause),
            (ReceiptMismatch, "receipt.json", Some("no-checked-run"))
        );
        assert!(
            error
                .to_string()
                .contains("has to be verified and stamped again with this engine"),
            "{error}"
        );
        // Claiming the mode in the header alone is refused too, and is another mismatch.
        let claimed = String::from_utf8(files["receipt.json"].clone())
            .unwrap()
            .replace(
                "  \"kind\": \"vectors\"",
                "  \"execution_modes\": [\n    \"reference\",\n    \"checked\"\n  ],\n  \"kind\": \"vectors\"",
            );
        files.insert("receipt.json".into(), claimed.into_bytes());
        let error = verify_detailed(&files, &r).unwrap_err();
        assert_eq!((error.refusal, error.cause), (ReceiptMismatch, None));
    }
}
#[test]
fn a_file_that_is_no_receipt_is_not_taken_for_an_older_one() {
    for version in [RUNNING, "0.1.2"] {
        let (mut files, r) = run(version, REAL, &REAL.replace("2.0", "3.0"), real_vectors());
        let whole = files["receipt.json"].clone();
        let old = without_the_checked_run(&files);
        let edited = |from: &str, to: &str| {
            let text = String::from_utf8(old.clone()).unwrap();
            assert_eq!(text.matches(from).count(), 1, "{from}");
            text.replace(from, to).into_bytes()
        };
        for (what, bytes) in [
            ("an empty object", b"{}".to_vec()),
            ("an empty file", Vec::new()),
            ("no JSON", b"receipt".to_vec()),
            ("another type", b"[]".to_vec()),
            ("cut off", whole[..whole.len() / 2].to_vec()),
            ("cut off, and older", old[..old.len() / 2].to_vec()),
            ("another schema", edited("oce/receipt/v1", "oce/vectors/v1")),
            ("another kind", edited("\"vectors\"", "\"commissioning\"")),
            ("no id", edited("\"receipt_id\"", "\"id\"")),
            (
                "modes of another type",
                edited(
                    "{\n  \"body\"",
                    "{\n  \"execution_modes\": \"checked\",\n  \"body\"",
                ),
            ),
        ] {
            files.insert("receipt.json".into(), bytes);
            let error = verify_detailed(&files, &r).unwrap_err();
            assert_eq!(
                (error.refusal, error.at.as_str(), error.cause),
                (ReceiptMismatch, "receipt.json", Some("malformed-receipt")),
                "{what}"
            );
            assert!(!error.to_string().contains("0.13.0"), "{what}: {error}");
        }
    }
}
