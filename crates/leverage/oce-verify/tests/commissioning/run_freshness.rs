//! Logged heartbeats, expiry and the unmasked complement of fresh time.

use super::run_change_of_value::{case_inputs, case_spec_text, report};
use super::{
    body_of, code_of, commission, commissioned, curves_named, loaded, one_reference, refused_run,
    support,
};
use oce_verify::{CommissionOptions, CommissionRun, OutputStatus, StaleInterval, TrendFreshness};
use std::fmt::Write;

const FLAT: &str = "never_changes";

fn limited(case: &str, gap: &str) -> String {
    case_spec_text(case, &[]).replace("\"window\":", &format!("\"maxGap\":{gap},\"window\":"))
}

fn variants(gap: &str) -> impl Iterator<Item = String> + '_ {
    ["funnel", "aligned-grid"]
        .into_iter()
        .flat_map(move |envelope| {
            ["engine", "trend"].map(|role| {
                limited(FLAT, gap).replace(
                    "\"window\":",
                    &format!(r#""envelope":"{envelope}","funnelReference":"{role}","window":"#),
                )
            })
        })
}

#[test]
fn a_dead_logger_cannot_pass_the_rest_of_the_hour() {
    let inputs = case_inputs(FLAT, &[("outputs.csv", b"time,Setpoint,Enabled,Staged,Limited\n0,21,true,1,50\n50,21,true,1,50\n100,21,true,1,50\n")]);
    let spec = limited(FLAT, "60").replace("\"stop\": 30", "\"stop\": 3600");
    let unlimited = spec.replace("\"maxGap\":60,", "");
    assert_eq!(
        body_of(&commissioned(&loaded(&unlimited), &inputs).receipt).status,
        OutputStatus::Pass
    );
    let run = commissioned(&loaded(&spec), &inputs);
    assert_eq!(body_of(&run.receipt).status, OutputStatus::NoData);
    for name in ["TSet", "limOut", "enOut", "nOut"] {
        let output = report(&run, name);
        assert_eq!(output.status, OutputStatus::NoData);
        assert_eq!(output.last_sample_t, Some(100.0));
        assert_eq!(
            coverage(&run, name),
            &TrendFreshness {
                intervals: vec![piece(160., false, 3600., true)],
                intervals_total: 1,
                stale_time_s: 3440.,
            }
        );
    }
}

fn coverage<'a>(run: &'a CommissionRun, name: &str) -> &'a TrendFreshness {
    report(run, name).freshness.as_ref().expect("opted in")
}

fn piece(from: f64, from_inclusive: bool, to: f64, to_inclusive: bool) -> StaleInterval {
    StaleInterval {
        from,
        from_inclusive,
        to,
        to_inclusive,
    }
}

fn outputs(rows: &str) -> String {
    format!("time,Setpoint,Enabled,Staged,Limited\n{rows}")
}

#[test]
fn only_a_positive_reference_limit_without_effective_sampling_loads() {
    for (value, code) in [
        ("0", "invalid-max-gap"),
        ("-0.0", "invalid-max-gap"),
        ("-1", "invalid-max-gap"),
        ("null", "wrong-type"),
        ("1e999", "non-finite-number"),
        ("\"5\"", "wrong-type"),
    ] {
        assert_eq!(
            code_of(&one_reference(&format!("\"maxGap\": {value}"))),
            code,
            "{value}"
        );
    }
    let valid = one_reference("\"maxGap\": 60");
    let spec = loaded(&valid);
    assert_eq!(spec.references()[0].max_gap_s(), Some(60.));
    assert_eq!(loaded(&spec.to_canonical_json()).spec_id(), spec.spec_id());
    assert_ne!(loaded(&one_reference("")).spec_id(), spec.spec_id());
    for text in [
        one_reference("\"maxGap\": 1,\"sampling\": 5"),
        valid.replacen('{', "{\"sampling\":5,", 1),
        format!("{},\"sampling\":5}}", &valid[..valid.len() - 1]),
    ] {
        assert_eq!(code_of(&text), "invalid-max-gap");
    }
    assert_eq!(
        code_of(&one_reference("\"maxGap\":1,\"maxGap\":2")),
        "duplicate-key"
    );
    assert_eq!(code_of("{\"maxGap\":1,\"references\":[]}"), "unknown-key");
}

#[test]
fn opted_in_receipt_and_export_break_at_expiry_are_deterministic() {
    let inputs = case_inputs(FLAT, &[]);
    let spec = loaded(&limited(FLAT, "10"));
    // Independent canonical writers: commissioning/derive_canonical.py over
    // never_changes with maxGap:10, and derive_canonical.py --receipt over the golden.
    assert_eq!(
        spec.spec_id(),
        "spec:fnv1a128:4598df98cddb25d1af675151d9dba901"
    );
    let mut options = CommissionOptions::default();
    options.bounds = true;
    let run = commission(&spec, &inputs, &options).expect("runs");
    let json = run.receipt.to_canonical_json();
    assert_eq!(
        run.receipt.header.receipt_id,
        "receipt:fnv1a128:bacc07cae7499084034bf215730d1853"
    );
    support::compare_or_bless(
        &support::fixture("commissioning/run/freshness.receipt.json"),
        &json,
    );
    assert_eq!(
        run.receipt.computed_receipt_id(),
        run.receipt.header.receipt_id
    );
    assert_eq!(
        body_of(&run.receipt)
            .time
            .max_gap
            .as_ref()
            .expect("limit")
            .value(),
        10.
    );
    options.chunk_frames = 1;
    let chunked = commission(&spec, &inputs, &options).expect("chunked");
    assert_eq!(chunked.receipt.to_canonical_json(), json);
    // Compare the encoded points, including NaN gap markers and signed zeros.
    let curve_bytes = |run: &CommissionRun| {
        let mut curves = Vec::new();
        for output in &run.curves {
            let mut columns = vec![&output.errors];
            if let Some(b) = &output.bounds {
                columns.extend([&b.reference, &b.test, &b.lower, &b.upper]);
            }
            for curve in columns {
                curves.push(
                    curve
                        .points()
                        .map(|(x, y)| (x.to_le_bytes(), y.to_le_bytes()))
                        .collect::<Vec<_>>(),
                );
            }
        }
        curves
    };
    assert_eq!(curve_bytes(&run), curve_bytes(&chunked));
    let output = report(&run, "TSet");
    assert_eq!(
        (output.compared, output.uncovered, output.masked),
        (2, 2, 0)
    );
    let curves = curves_named(&run, "TSet");
    let bounds = curves.bounds.as_ref().expect("bounds");
    for curve in [
        &curves.errors,
        &bounds.lower,
        &bounds.upper,
        &bounds.reference,
        &bounds.test,
    ] {
        let at_expiry: Vec<_> = curve
            .points()
            .filter(|(x, _)| *x == 10.)
            .map(|(_, y)| y.is_nan())
            .collect();
        assert_eq!(at_expiry, [false, true]);
    }
    let unlimited = commissioned(&loaded(&case_spec_text(FLAT, &[])), &inputs);
    let baseline = unlimited.receipt.to_canonical_json();
    assert!(!baseline.contains("max_gap") && !baseline.contains("stale_"));
    assert!(report(&unlimited, "TSet").freshness.is_none());
    assert_ne!(
        unlimited.receipt.header.receipt_id,
        run.receipt.header.receipt_id
    );
}

#[test]
fn a_mask_ending_at_stop_leaves_a_stale_singleton() {
    let fan = b"time,Fan Status\n0,true\n10,false\n30,true\n";
    for text in variants("10") {
        let run = commissioned(&loaded(&text), &case_inputs(FLAT, &[("fan.csv", fan)]));
        assert_eq!(
            coverage(&run, "limOut"),
            &TrendFreshness {
                intervals: vec![piece(30., true, 30., true)],
                intervals_total: 1,
                stale_time_s: 0.,
            }
        );
        assert_eq!(report(&run, "limOut").status, OutputStatus::NoData);
    }
}

#[test]
fn a_boolean_change_exactly_at_expiry_fails_for_zero_seconds() {
    let case = "unlogged_toggle";
    let run = commissioned(&loaded(&limited(case, "10")), &case_inputs(case, &[]));
    let enable = report(&run, "enOut");
    assert_eq!(enable.first_exceedance_t, Some(10.));
    assert_eq!(enable.exceedance_time_s, 0.);
    assert_eq!(enable.status, OutputStatus::Fail);
    assert_eq!(
        coverage(&run, "enOut").intervals,
        [piece(10., false, 30., false)]
    );
    assert_eq!(report(&run, "nOut").status, OutputStatus::NoData);
    assert_eq!(body_of(&run.receipt).status, OutputStatus::Fail);
}

#[test]
fn stale_during_an_input_outage_counts_once_unless_masked() {
    // The absent limit at 10 refuses the frame until 20. Both neighbours
    // match and the refresh at 20 is good through stop.
    let rows = outputs("0,21,true,1,50\n20,21,true,1,50\n");
    let spec = loaded(&limited(FLAT, "10"));
    for (unmask, expected) in [(15, OutputStatus::NoData), (20, OutputStatus::Pass)] {
        let fan = format!("time,Fan Status\n0,true\n5,false\n{unmask},true\n");
        let inputs = case_inputs(
            FLAT,
            &[
                ("outputs.csv", rows.as_bytes()),
                ("limit.csv", b"time,Limit\n0,50\n20,50\n30,50\n"),
                ("fan.csv", fan.as_bytes()),
            ],
        );
        let run = commissioned(&spec, &inputs);
        assert_eq!(report(&run, "limOut").status, expected);
        let stale = coverage(&run, "limOut");
        if unmask == 15 {
            assert_eq!(stale.intervals, [piece(15., true, 20., false)]);
            assert_eq!(stale.stale_time_s, 5.);
            assert_eq!(report(&run, "limOut").uncovered, 1);
        } else {
            assert_eq!(stale, &TrendFreshness::default());
        }
    }
}

#[test]
fn expired_seed_recovers_at_stop_but_missing_seed_has_no_hold() {
    let case = "one_sample_before_start";
    let rows = outputs("0,21,true,1,50\n30,24,false,3,50\n");
    for role in ["trend", "engine"] {
        let spec = limited(case, "4").replace(
            "\"window\":",
            &format!("\"funnelReference\":\"{role}\",\"window\":"),
        );
        let run = commissioned(
            &loaded(&spec),
            &case_inputs(case, &[("outputs.csv", rows.as_bytes())]),
        );
        for name in ["TSet", "enOut", "nOut"] {
            assert_eq!(
                coverage(&run, name).intervals,
                [piece(5., true, 30., false)]
            );
            let report = report(&run, name);
            assert_eq!(
                (report.status, report.compared, report.exceedance_time_s),
                (OutputStatus::Fail, 1, 0.)
            );
            assert_eq!(report.last_sample_t, Some(30.));
        }
    }
    let case = "no_sample_at_start";
    let run = commissioned(&loaded(&limited(case, "10")), &case_inputs(case, &[]));
    assert_eq!(coverage(&run, "TSet"), &TrendFreshness::default());
    assert_eq!(report(&run, "TSet").last_sample_t, None);
    assert!(!run.receipt.to_canonical_json().contains("last_sample_t"));
}

#[test]
fn equal_refresh_is_continuous_but_one_ulp_late_is_an_open_gap() {
    for text in variants("10") {
        for refresh in ["10", "10.000000000000002"] {
            let rows = outputs(&format!(
                "0,21,true,1,50\n{refresh},99,false,3,50\n{refresh},21,true,1,50\n20,21,true,1,50\n"
            ));
            let run = commissioned(
                &loaded(&text),
                &case_inputs(FLAT, &[("outputs.csv", rows.as_bytes())]),
            );
            if refresh == "10" {
                assert_eq!(body_of(&run.receipt).status, OutputStatus::Pass);
            } else {
                assert_eq!(body_of(&run.receipt).status, OutputStatus::NoData);
                assert_eq!(
                    coverage(&run, "TSet").intervals,
                    [piece(10., false, 10.0_f64.next_up(), false)]
                );
            }
        }
    }
}

#[test]
fn truncation_keeps_full_totals_and_the_earliest_pieces() {
    for count in [64_u32, 65] {
        let mut rows = outputs("");
        for i in 0..=count {
            writeln!(rows, "{},21,true,1,50", i * 2).expect("string");
        }
        let spec = limited(FLAT, "1").replace("\"stop\": 30", &format!("\"stop\": {}", count * 2));
        let run = commissioned(
            &loaded(&spec),
            &case_inputs(FLAT, &[("outputs.csv", rows.as_bytes())]),
        );
        let stale = coverage(&run, "limOut");
        assert_eq!(stale.intervals.len(), 64);
        assert_eq!(stale.intervals_total, u64::from(count));
        assert_eq!(stale.stale_time_s, f64::from(count));
        assert_eq!(stale.intervals[63], piece(127., false, 128., false));
    }
}

#[test]
fn discrete_limits_charge_one_cut_per_log_and_seed_without_step_doubling() {
    for (column, value, path) in [("Enabled", "true", "enOut"), ("Staged", "1", "nOut")] {
        // Give just one discrete series enough repeated logs to exceed the
        // largest Real point bound (19). Twelve logs, four input frames,
        // thirteen possible expiries and two window endpoints cost 31.
        let spec = limited(FLAT, "2")
            .replace(&format!("\"{column}\": \"{column}\","), "")
            .replace(
                "\"expected\": [",
                &format!(
                    r#""expected": [
                {{"path":"heartbeats.csv","format":"csv","timeColumn":"time",
                 "columns":{{"{column}":"{column}"}}}},"#
                ),
            );
        let mut rows = format!("time,{column}\n");
        for t in 0..12 {
            writeln!(rows, "{t},{value}").expect("string");
        }
        let other = if column == "Enabled" {
            "time,Setpoint,Staged,Limited\n0,21,1,50\n"
        } else {
            "time,Setpoint,Enabled,Limited\n0,21,true,50\n"
        };
        let mut inputs = case_inputs(FLAT, &[("outputs.csv", other.as_bytes())]);
        inputs
            .files
            .push(("heartbeats.csv".into(), rows.into_bytes()));
        let spec = loaded(&spec);
        let mut options = CommissionOptions::default();
        options.compare.max_funnel_points = 31;
        let run = commission(&spec, &inputs, &options).expect("at the discrete cap");
        assert_eq!(
            coverage(&run, path).intervals,
            [piece(13., false, 30., true)]
        );
        options.compare.max_funnel_points = 30;
        let error = commission(&spec, &inputs, &options).expect_err("one over");
        assert_eq!(error.code(), "too-many-points");
        assert_eq!(
            error.path(),
            Some(format!("urn:verify:plant#top.{path}").as_str())
        );
    }
}

#[test]
fn aligned_expiries_charge_real_points_and_work_once_per_output() {
    let inputs = case_inputs(FLAT, &[]);
    for role in ["engine", "trend"] {
        let spec = loaded(&limited(FLAT, "7").replace(
            "\"window\":",
            &format!(r#""envelope":"aligned-grid","funnelReference":"{role}","window":"#),
        ));
        let mut options = CommissionOptions::default();
        options.compare.max_aligned_grid_points = 19;
        // TSet: 17 points; limOut adds an indicator row, hence 19.
        options.max_total_aligned_grid_work = 17 * 17 + 19 * 19;
        let run = commission(&spec, &inputs, &options).expect("19 points and 650 work");
        assert_eq!(report(&run, "limOut").status, OutputStatus::NoData);
        options.compare.max_aligned_grid_points = 18;
        let err = commission(&spec, &inputs, &options).expect_err("one point over");
        assert_eq!(
            (err.code(), err.path()),
            ("too-many-points", Some("urn:verify:plant#top.limOut"))
        );
        options.compare.max_aligned_grid_points = 19;
        options.max_total_aligned_grid_work = 649;
        let err = commission(&spec, &inputs, &options).expect_err("one work unit over");
        assert_eq!((err.code(), err.path()), ("too-many-points", None));
        assert!(err.detail().contains("650"));
    }
}

#[test]
fn expiry_cuts_are_charged_before_replay_and_rounding_cannot_erase_one() {
    let mut options = CommissionOptions::default();
    let spec = loaded(&limited(FLAT, "7"));
    let inputs = case_inputs(FLAT, &[]);
    // Four frames, one log, one indicator, two endpoints, two possible
    // expiries (log plus seed): ten instants or nineteen step points.
    options.compare.max_funnel_points = 19;
    assert!(commission(&spec, &inputs, &options).is_ok());
    options.compare.max_funnel_points = 18;
    assert_eq!(
        commission(&spec, &inputs, &options)
            .expect_err("one over")
            .code(),
        "too-many-points"
    );
    let case = "exact_steps_far_from_zero";
    let err = refused_run(&loaded(&limited(case, "1e-20")), &case_inputs(case, &[]));
    let output = "urn:verify:plant#top.TSet";
    assert_eq!((err.subject(), err.path()), (output, Some(output)));
    assert_eq!(
        (err.code(), err.cause()),
        ("spec-refused", Some("invalid-max-gap"))
    );
}

#[test]
fn independent_columns_only_refresh_on_their_own_logged_rows() {
    let text = limited(FLAT, "10")
        .replace("\"Setpoint\": \"Setpoint\",", "")
        .replace(
            "\"expected\": [",
            r#""expected": [
            {"path":"temp.csv","format":"csv","timeColumn":"time",
             "columns":{"Setpoint":"Setpoint"}},"#,
        );
    let mut inputs = case_inputs(
        FLAT,
        &[("outputs.csv", b"time,Enabled,Staged,Limited\n0,true,1,50\n")],
    );
    inputs.files.push((
        "temp.csv".into(),
        b"time,Setpoint\n0,21\n10,21\n20,21\n40,22\n".to_vec(),
    ));
    let run = commissioned(&loaded(&text), &inputs);
    assert_eq!(report(&run, "TSet").status, OutputStatus::Pass);
    assert_eq!(report(&run, "TSet").last_sample_t, Some(20.));
    for name in ["limOut", "enOut", "nOut"] {
        assert_eq!(
            coverage(&run, name).intervals,
            [piece(10., false, 30., true)]
        );
    }
}

#[test]
fn a_log_inside_a_mask_refreshes_the_point_without_extending_a_band_across_silence() {
    let rows = outputs("0,21,true,1,50\n19,21,true,1,50\n29,21,true,1,50\n");
    let fan = b"time,Fan Status\n0,true\n10,false\n20,true\n";
    let inputs = case_inputs(FLAT, &[("outputs.csv", rows.as_bytes()), ("fan.csv", fan)]);
    let run = commissioned(&loaded(&limited(FLAT, "10")), &inputs);
    assert_eq!(report(&run, "limOut").status, OutputStatus::Pass);
    assert_eq!(coverage(&run, "limOut"), &TrendFreshness::default());
    assert_eq!(
        coverage(&run, "TSet").intervals,
        [piece(10., false, 19., false)]
    );
}

#[test]
fn an_old_level_and_a_stale_outlier_cannot_hide_a_real_mismatch_on_restart() {
    // Engine setpoint: 21, then 121 entirely inside the gap, then 22.
    // A 30 s horizontal tolerance must not carry 21 to the restart, and
    // the eligible range is 1 K, not 100 K. The test at 20 is low by 1 K.
    let main = b"time,Supply Temp,Offset,Enable,Stage\n0,20,1,true,1\n10,120,1,true,1\n20,21,1,true,1\n30,21,1,true,1\n";
    let rows = outputs("0,21,true,1,50\n20,21,true,1,50\n");
    let inputs = case_inputs(
        FLAT,
        &[("outputs.csv", rows.as_bytes()), ("main.csv", main)],
    );
    let spec = limited(FLAT, "5").replace("\"atolx\": 1", "\"atolx\": 30, \"rtoly\": 0.1");
    let run = commissioned(&loaded(&spec), &inputs);
    let output = report(&run, "TSet");
    assert_eq!(output.status, OutputStatus::Fail);
    assert_eq!(output.first_exceedance_t, Some(20.));
    assert_eq!(output.exceedance_time_s, 5.);
    assert_eq!(output.half_height.expect("band").max, 0.1);
}

#[test]
fn every_four_second_log_and_mask_pattern_matches_a_half_second_oracle() {
    // All boundaries are integral. An odd half tick witnesses an entire open
    // second, an even one its exact endpoint. Union closed intervals by set
    // membership, independently of which row a hold or a merge cursor chooses.
    let spec = loaded(&limited(FLAT, "1").replace("\"stop\": 30", "\"stop\": 4"));
    for logs in (1_u32..32).step_by(2) {
        let mut rows = outputs("");
        for t in 0..=4 {
            if logs & (1 << t) != 0 {
                writeln!(rows, "{t},21,true,1,50").expect("string");
            }
        }
        for active in 0_u32..32 {
            let mut fan = String::from("time,Fan Status\n");
            for t in 0..=4 {
                writeln!(fan, "{t},{}", active & (1 << t) != 0).expect("string");
            }
            let fresh =
                |k: u32| (0..=4).any(|t| logs & (1 << t) != 0 && (2 * t..=2 * t + 2).contains(&k));
            let enabled = |k: u32| active & (1 << (k / 2)) != 0;
            let stale = |k: u32| enabled(k) && !fresh(k);
            let expected: Vec<_> = (0..=8)
                .filter(|&k| stale(k) && (k == 0 || !stale(k - 1)))
                .map(|first| {
                    let last = (first..=8)
                        .take_while(|&k| stale(k))
                        .last()
                        .expect("stale point");
                    piece(
                        f64::from(first / 2),
                        first % 2 == 0,
                        f64::from(last.div_ceil(2)),
                        last % 2 == 0,
                    )
                })
                .collect();
            let run = commissioned(
                &spec,
                &case_inputs(
                    FLAT,
                    &[
                        ("outputs.csv", rows.as_bytes()),
                        ("fan.csv", fan.as_bytes()),
                    ],
                ),
            );
            let evidence = coverage(&run, "limOut");
            assert_eq!(
                evidence.intervals, expected,
                "logs {logs:b}, mask {active:b}"
            );
            assert_eq!(
                evidence.stale_time_s,
                f64::from((0..4).filter(|k| stale(2 * k + 1)).count() as u32)
            );
            let pass = expected.is_empty() && active != 0;
            assert_eq!(
                report(&run, "limOut").status,
                if pass {
                    OutputStatus::Pass
                } else {
                    OutputStatus::NoData
                }
            );
        }
    }
}
