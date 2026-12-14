//! Compare the same event stream with the sampled baseline (03f9b210) at two
//! resolutions. Every event lies on both grids. No mismatch catch-all.

use super::run_change_of_value::{case_inputs, case_spec_text, report};
use super::{body_of, commission, loaded};
use OutputStatus::{Fail, Pass};
use oce_verify::{CommissionOptions, CommissionRun, OutputStatus};

struct Case {
    engine: f64,
    trend: f64,
    width: f64,
    role: &'static str,
    gap: bool,
}

fn run(case: &Case, sampling: Option<f64>) -> CommissionRun {
    let main = format!(
        "time,Supply Temp,Offset,Enable,Stage\n0,20,1,true,1\n{},21,1,true,1\n",
        case.engine
    );
    let outputs = format!(
        "time,Setpoint,Enabled,Staged,Limited\n0,21,true,1,50\n{},22,true,1,50\n",
        case.trend
    );
    let inputs = case_inputs(
        "unlogged_pulse",
        &[
            ("main.csv", main.as_bytes()),
            ("outputs.csv", outputs.as_bytes()),
            ("limit.csv", b"time,Limit\n0,50\n"),
            (
                "fan.csv",
                if case.gap {
                    b"time,Fan Status\n0,true\n0.5,false\n"
                } else {
                    b"time,Fan Status\n0,true\n"
                },
            ),
        ],
    );
    let sampling = sampling.map_or_else(String::new, |s| format!(r#""sampling": {s},"#));
    let model = format!(
        r#""model": "Plant", "envelope": "aligned-grid", "funnelReference": "{}", {sampling}"#,
        case.role
    );
    let width = if case.gap {
        r#""rtolx": 0.25,"#.to_owned()
    } else {
        format!(r#""atolx": {},"#, case.width)
    };
    let spec = loaded(&case_spec_text(
        "unlogged_pulse",
        &[
            (r#""model": "Plant","#, &model),
            (r#""atolx": 1,"#, &width),
            (r#""stop": 30"#, r#""stop": 1"#),
            ("plant.lim*", "plant.TSet"),
        ],
    ));
    commission(&spec, &inputs, &CommissionOptions::default()).expect("commission")
}

fn seeded() -> impl Iterator<Item = (Case, OutputStatus)> {
    let mut state = 0x0053_5445_5053_u64;
    let mut draw = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        u8::try_from(state >> 56).unwrap()
    };
    (0..128).map(move |_| {
        let engine = 16 + draw() % 32;
        let trend = engine + draw() % 17 - 8;
        let width = draw() % 9;
        let role = if draw() & 1 == 0 { "engine" } else { "trend" };
        let seconds = |n| f64::from(n) / 64.;
        (
            Case {
                engine: seconds(engine),
                trend: seconds(trend),
                width: seconds(width),
                role,
                gap: false,
            },
            if engine.abs_diff(trend) <= width {
                Pass
            } else {
                Fail
            },
        )
    })
}

fn witnesses() -> [(&'static str, Case); 3] {
    [
        // X=1, Y=1. Reference changes only at stop: no old sample at 1.
        (
            "terminal_jump",
            Case {
                engine: 1.,
                trend: 2.,
                width: 0.,
                role: "engine",
                gap: false,
            },
        ),
        // X=1, Y=1. Old left limit at .75 reaches exactly 1, whereas the
        // last sampled old value reaches only 1 - sampling.
        (
            "missing_source",
            Case {
                engine: 0.75,
                trend: 2.,
                width: 0.25,
                role: "engine",
                gap: false,
            },
        ),
        // Y=1. X=.5 vs .5 - sampling; the .25 jump reaches .125 only
        // with the gap's eligible left limit included in the extent.
        (
            "range_shift",
            Case {
                engine: 0.25,
                trend: 0.125,
                width: 0.,
                role: "engine",
                gap: true,
            },
        ),
    ]
}

// Also run this test alone on the unmodified baseline implementation.
#[test]
fn sampled_statuses_and_decisive_ticks_are_pinned() {
    for step in [1. / 64., 1. / 128.] {
        for (case, expected) in seeded() {
            let grid = run(&case, Some(step));
            assert_eq!(report(&grid, "TSet").status, expected);
        }
        for (name, case) in witnesses() {
            let grid = run(&case, Some(step));
            let set = report(&grid, "TSet");
            assert_eq!(set.status, Fail, "{name}");
            assert_eq!(
                set.first_exceedance_t,
                Some(if case.gap { 0.125 } else { 1. }),
                "{name}"
            );
        }
    }
}

#[test]
fn both_roles_match_both_grids_except_the_named_witnesses() {
    let mut failures = 0;
    for (case, expected) in seeded() {
        let steps = run(&case, None);
        let set = report(&steps, "TSet");
        assert_eq!(set.status, expected);
        failures += usize::from(expected == Fail);
        assert_eq!(
            set.exceedance_time_s.to_bits(),
            ((case.engine - case.trend).abs() - case.width)
                .max(0.)
                .to_bits()
        );
        for step in [1. / 64., 1. / 128.] {
            let grid = run(&case, Some(step));
            let statuses = |run: &CommissionRun| {
                body_of(&run.receipt)
                    .outputs
                    .iter()
                    .map(|o| (o.output.clone(), o.status))
                    .collect::<Vec<_>>()
            };
            assert_eq!(statuses(&steps), statuses(&grid));
        }
    }
    assert!(failures > 0 && failures < 128);
    for (name, case) in witnesses() {
        let steps = run(&case, None);
        assert_eq!(report(&steps, "TSet").status, Pass, "{name}");
    }
}
