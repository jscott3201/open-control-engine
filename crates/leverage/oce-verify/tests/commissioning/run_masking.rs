//! Masking by indicators (issues #662 and #663; commissioning note, "Indicators", decisions 2 and
//! 23): masked instants break the band, are counted apart and listed as intervals.

use oce_verify::{CommissionOptions, OutputStatus};

use super::{
    body_of, commission, commissioned, curves_named, output_named, refused_run, run_file_edited,
    run_inputs, run_spec, run_spec_edited,
};

#[test]
fn masked_instants_break_both_series_and_the_band() {
    let mut options = CommissionOptions::default();
    options.bounds = true;
    let run = commission(&run_spec(), &run_inputs(&[]), &options).expect("runs");
    let lim = output_named(body_of(&run.receipt), "limOut");
    assert_eq!((lim.compared, lim.masked), (5, 2));
    assert_eq!(lim.masked_intervals_total, 1);
    assert_eq!(
        (lim.masked_intervals[0].from, lim.masked_intervals[0].to),
        (15.0, 20.0)
    );
    let bounds = curves_named(&run, "limOut").bounds.clone().expect("kept");
    // The fan is false from 15 s to 25 s: both series have gaps at 15 and 20 s, and their own
    // value elsewhere.
    for curve in [&bounds.reference, &bounds.test] {
        assert_eq!(curve.x(), [0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0]);
        assert!(curve.y()[3].is_nan() && curve.y()[4].is_nan());
        assert_eq!((curve.y()[2], curve.y()[5]), (0.5, 0.4));
    }
    for bound in [&bounds.lower, &bounds.upper] {
        assert_eq!(
            bound
                .points()
                .filter(|(_, y)| y.is_nan())
                .map(|(x, _)| x)
                .collect::<Vec<_>>(),
            [15.0, 20.0]
        );
        assert!(
            bound
                .points()
                .all(|(x, y)| y.is_nan() || x <= 10.0 || x >= 25.0)
        );
    }
    // A Boolean or Integer output has no envelope and no bound curves.
    assert!(curves_named(&run, "nOut").bounds.is_none());
}

#[test]
fn an_output_masked_at_every_instant_is_no_data() {
    let fan = b"time,Fan Status\n0,false\n";
    let run = commissioned(&run_spec(), &run_inputs(&[("fan.csv", fan)]));
    let body = body_of(&run.receipt);
    let lim = output_named(body, "limOut");
    assert_eq!(
        (lim.status, lim.compared, lim.masked),
        (OutputStatus::NoData, 0, 7)
    );
    assert!(
        lim.half_width.is_none(),
        "no envelope is built with nothing compared"
    );
    assert_eq!(body.status, OutputStatus::NoData);
    assert!(!run.receipt.header.passed);
}

#[test]
fn time_tolerances_use_the_original_axis_and_the_full_eligible_extent() {
    let fan = b"time,Fan Status\n0,false\n5,true\n10,false\n25,true\n30,false\n";
    // The grid sees only 5 and 25. The step path also sees their left limits
    // at 10 and 30. Funnel takes max(0.05 * range, 0.1 * t); grid adds.
    for (sampling, model, min, max) in [
        (r#""sampling": 5,"#, r#""model": "Plant","#, 1.0, 2.5),
        (
            r#""sampling": 5,"#,
            r#""model": "Plant", "envelope": "aligned-grid","#,
            1.5,
            3.5,
        ),
        ("", r#""model": "Plant","#, 1.25, 3.0),
    ] {
        let spec = run_spec_edited(&[
            (r#""sampling": 5,"#, sampling),
            (r#""model": "Plant","#, model),
            (r#""atolx": 1"#, r#""rtolx": 0.05, "ltolx": 0.1"#),
        ]);
        let run = commissioned(&spec, &run_inputs(&[("fan.csv", fan)]));
        let lim = output_named(body_of(&run.receipt), "limOut");
        let width = lim.half_width.expect("eligible observations");
        assert_eq!((width.min, width.max), (min, max));
        assert_eq!(lim.status, OutputStatus::Pass);
    }
}

#[test]
fn a_step_restart_at_stop_is_one_check_but_no_duration() {
    let spec = run_spec_edited(&[(r#""sampling": 5,"#, "")]);
    // The trend still matches the old level. Only the new reference level
    // applies when the fan restarts at stop.
    let engine = run_file_edited("inputs.csv", &[("30,22,2,false,3,40", "30,22,2,false,3,0")]);
    for (fan, status, compared) in [
        ("0,false\n", OutputStatus::NoData, 0),
        ("0,false\n30,true\n", OutputStatus::Fail, 1),
    ] {
        let fan = format!("time,Fan Status\n{fan}");
        let inputs = run_inputs(&[("fan.csv", fan.as_bytes()), ("inputs.csv", &engine)]);
        let run = commissioned(&spec, &inputs);
        let body = body_of(&run.receipt);
        let lim = output_named(body, "limOut");
        assert_eq!(
            (body.status, lim.status, lim.compared),
            (status, status, compared)
        );
        assert_eq!(lim.half_width.is_some(), compared == 1);
        assert_eq!(lim.exceedance_time_s, 0.0);
        assert_eq!(lim.first_exceedance_t, (compared == 1).then_some(30.0));
        assert_eq!(
            lim.worst.map(|w| w.exceedance),
            (compared == 1).then_some(0.39)
        );
        assert!(!run.receipt.header.passed);
    }
}

#[test]
fn an_indicator_is_false_before_its_first_sample() {
    let fan = b"time,Fan Status\n5,true\n";
    let run = commissioned(&run_spec(), &run_inputs(&[("fan.csv", fan)]));
    let lim = output_named(body_of(&run.receipt), "limOut");
    assert_eq!((lim.compared, lim.masked), (6, 1));
    assert_eq!(
        (lim.masked_intervals[0].from, lim.masked_intervals[0].to),
        (0.0, 0.0)
    );
}

#[test]
fn an_indicator_at_one_half_is_refused() {
    let mapping = run_file_edited(
        "points.json",
        &[(
            r#"{ "cdl": { "name": "fanSta.y", "type": "bool" },
    "device": { "name": "Fan Status", "type": "bool" } }"#,
            r#"{ "cdl": { "name": "fanSta.y", "type": "float" },
    "device": { "name": "Fan Status", "type": "float" } }"#,
        )],
    );
    let fan = b"time,Fan Status\n0,1\n15,0.5\n";
    let error = refused_run(
        &run_spec(),
        &run_inputs(&[("points.json", &mapping), ("fan.csv", fan)]),
    );
    assert_eq!(error.code(), "indicator-not-boolean");
    assert!(error.detail().contains("15.0"), "{}", error.detail());
    // Exactly 0 and 1 in a float column are Boolean values.
    let fan = b"time,Fan Status\n0,1\n15,0\n25,1\n";
    let run = commissioned(
        &run_spec(),
        &run_inputs(&[("points.json", &mapping), ("fan.csv", fan)]),
    );
    assert_eq!(output_named(body_of(&run.receipt), "limOut").masked, 2);
}

#[test]
fn a_mask_edge_between_samples_leaves_no_masked_exceedance() {
    let outputs = run_file_edited(
        "outputs.csv",
        &[("20,24,false,3,40", "15,22,true,2,50\n20,24,false,3,40")],
    );
    let run = commissioned(&run_spec(), &run_inputs(&[("outputs.csv", &outputs)]));
    let lim = output_named(body_of(&run.receipt), "limOut");
    assert_eq!(lim.status, OutputStatus::Pass);
    assert_eq!((lim.compared, lim.masked), (5, 2));
    assert_eq!(lim.masked_exceedance_total, 0);
    assert!(lim.masked_exceedance.is_empty());
    let curve = super::curves_named(&run, "limOut");
    assert!(curve.errors.y()[3].is_nan() && curve.errors.y()[4].is_nan());
}

#[test]
fn a_restart_is_judged_against_the_eligible_band_in_every_mode() {
    // 50% before fan-off, 40% afterwards. The active range is 0.1,
    // so rtoly 0.1 and atoly 0.01 independently give a floor of 0.39.
    for mode in ["funnel", "aligned-grid", "steps"] {
        for (tolerance, trend, expected) in [
            (r#""atolx": 5, "atoly": 0.01"#, "0", 0.39),
            (r#""rtoly": 0.1"#, "37", 0.39 - 0.37),
        ] {
            let spec = run_spec_edited(&[
                (r#""atolx": 1, "atoly": 0.01"#, tolerance),
                (
                    r#""sampling": 5,"#,
                    match mode {
                        "steps" => "",
                        _ => r#""sampling": 5,"#,
                    },
                ),
                (
                    r#""model": "Plant","#,
                    if mode == "aligned-grid" {
                        r#""model": "Plant", "envelope": "aligned-grid","#
                    } else {
                        r#""model": "Plant","#
                    },
                ),
            ]);
            let outputs = run_file_edited(
                "outputs.csv",
                &[("30,24", &format!("25,24,false,3,{trend}\n30,24"))],
            );
            let run = commissioned(&spec, &run_inputs(&[("outputs.csv", &outputs)]));
            let lim = output_named(body_of(&run.receipt), "limOut");
            assert_eq!(lim.status, OutputStatus::Fail, "{mode} {trend}");
            assert_eq!(lim.first_exceedance_t, Some(25.0));
            assert_eq!(lim.exceedance_time_s, 5.0);
            assert_eq!(lim.worst.expect("failure").exceedance, expected);
            assert!(!run.receipt.header.passed);
        }
    }
}

#[test]
fn masked_intervals_are_capped_with_their_total() {
    // A fan toggling every second over 200 s, compared every half second: 100 masked runs.
    let mut fan = String::from("time,Fan Status\n");
    for t in 0..200 {
        fan.push_str(&format!("{t},{}\n", t % 2 == 0));
    }
    let mut inputs = String::from("time,Supply Temp,Offset,Enable,Stage,Limit\n");
    let mut outputs = String::from("time,Setpoint,Enabled,Staged,Limited\n");
    for k in 0..=400 {
        let t = f64::from(k) / 2.0;
        if k % 4 == 0 {
            // The limit alternates 50 % and 40 % every two seconds.
            let limit = if k % 8 == 0 { 50 } else { 40 };
            inputs.push_str(&format!("{t},20,1,true,1,{limit}\n"));
        }
        let limit = if (k / 4) % 2 == 0 { 50 } else { 40 };
        outputs.push_str(&format!("{t},21,true,1,{limit}\n"));
    }
    let spec = run_spec_edited(&[(r#""stop": 30 },"#, r#""stop": 200 }, "sampling": 0.5,"#)]);
    let run = commissioned(
        &spec,
        &run_inputs(&[
            ("fan.csv", fan.as_bytes()),
            ("inputs.csv", inputs.as_bytes()),
            ("outputs.csv", outputs.as_bytes()),
        ]),
    );
    let lim = output_named(body_of(&run.receipt), "limOut");
    assert_eq!(lim.masked_intervals.len(), oce_verify::MAX_MASKED_INTERVALS);
    assert_eq!(lim.masked_intervals_total, 100);
    assert_eq!(lim.masked_exceedance_total, 0);
    // Capped lists keep the first entries, in time order.
    assert!(
        lim.masked_intervals
            .windows(2)
            .all(|pair| pair[0].to < pair[1].from)
    );
}
