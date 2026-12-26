//! The four work budgets on real runs (the work-budget note, `docs/design/vector-work-budget.md`):
//! - each budget at its bound on the in-repo sets, with and without mutants, the subject counted
//!   once in each execution mode: the run is accepted,
//!   its receipt byte-identical to one under the defaults; one unit lower, it is refused;
//! - the order of the budgets, and that they come before the subject's parameter trials and every
//!   mutant check;
//! - what the load bytes count, and that they cover the longest list of parameter edits;
//! - that no host can raise a budget past its default.

mod support;

use oce_verify::{VectorRun, VerifyError, VerifyLimits, VerifyOptions};

use support::{ahu_mutants, library_subject, mutant_set, run_mutants_with, run_with, subject};

fn with_limits(limits: VerifyLimits) -> VerifyOptions {
    VerifyOptions {
        limits,
        ..VerifyOptions::default()
    }
}

fn ahu_set() -> String {
    support::ahu_scenarios()
}

/// The four budgets set to `frames`, `instants`, `load_bytes` and `frame_bytes`.
fn budgets(frames: u64, instants: u64, load_bytes: u64, frame_bytes: u64) -> VerifyLimits {
    VerifyLimits {
        max_total_frames: frames,
        max_total_instants: instants,
        max_total_load_bytes: load_bytes,
        max_total_frame_bytes: frame_bytes,
        ..VerifyLimits::MAX
    }
}

/// Run `run` under each budget at `exact` and one unit lower: accepted with the receipt the
/// defaults give, then refused with the budget's own code before any frame.
fn pin_at_bound(exact: [u64; 4], run: &dyn Fn(VerifyLimits) -> Result<VectorRun, VerifyError>) {
    let defaults = run(VerifyLimits::MAX)
        .expect("inside every default")
        .receipt;
    let [frames, instants, load_bytes, frame_bytes] = exact;
    let at = run(budgets(frames, instants, load_bytes, frame_bytes)).expect("at every bound");
    assert_eq!(at.receipt.to_canonical_json(), defaults.to_canonical_json());
    for (index, code) in [
        "too-many-frames",
        "too-many-instants",
        "too-many-load-bytes",
        "too-many-frame-bytes",
    ]
    .into_iter()
    .enumerate()
    {
        let mut lowered = exact;
        lowered[index] -= 1;
        let [frames, instants, load_bytes, frame_bytes] = lowered;
        let error = run(budgets(frames, instants, load_bytes, frame_bytes))
            .expect_err("one unit past the bound");
        assert_eq!(
            (error.code(), error.subject()),
            (code, "scenarios"),
            "{error}"
        );
    }
}

#[test]
fn each_budget_admits_the_in_repo_set_at_its_bound_and_refuses_it_one_past() {
    // AHU-0016: 7 scenarios of 31 ticks in each of two modes, 216 instants compared once, and a
    // 9,649-byte rule, counted twice, loaded 1 + 0 + 7 times.
    let ahu = library_subject("AHU-0016");
    assert_eq!(ahu.len(), 9_649);
    pin_at_bound([434, 216, 154_384, 4_187_666], &|limits| {
        run_with(&ahu_set(), &ahu, &with_limits(limits))
    });
}

#[test]
fn each_budget_admits_the_mutant_set_at_its_bound_and_refuses_it_one_past() {
    // The same set with three mutants, which run in Reference execution alone: every mutant
    // counts as if it ran every scenario, and their bytes join the rule's, counted twice.
    let ahu = library_subject("AHU-0016");
    let together: usize = 2 * ahu.len() + ahu_mutants().iter().map(|(_, b)| b.len()).sum::<usize>();
    assert_eq!(together, 44_238);
    pin_at_bound([1_085, 864, 353_904, 9_599_646], &|limits| {
        run_mutants_with(&mutant_set(), &ahu, &ahu_mutants(), &with_limits(limits))
    });
}

#[test]
fn the_budgets_are_checked_in_table_order() {
    let ahu = library_subject("AHU-0016");
    let code = |limits| {
        run_with(&ahu_set(), &ahu, &with_limits(limits))
            .expect_err("over a budget")
            .code()
    };
    assert_eq!(code(budgets(0, 0, 0, 0)), "too-many-frames");
    assert_eq!(code(budgets(434, 0, 0, 0)), "too-many-instants");
    assert_eq!(code(budgets(434, 216, 0, 0)), "too-many-load-bytes");
    assert_eq!(code(budgets(434, 216, 154_384, 0)), "too-many-frame-bytes");
}

/// A hysteresis set on a 30-step clock with `scenarios`, each holding `u` at 0.
fn hysteresis_set(params: &[&str]) -> String {
    let scenarios: Vec<String> = params
        .iter()
        .enumerate()
        .map(|(index, body)| {
            format!(
                r#"{{"name": "s{index}", "params": {{{body}}}, "inputs": {{"u": 0.0}}, "expect": [{{"output": "y", "from_s": 0, "to_s": 1800, "equals": false}}]}}"#
            )
        })
        .collect();
    format!(
        r#"{{"schema": "oce/vectors/v1", "clock": {{"step_s": 60, "horizon_s": 1800}}, "scenarios": [{}]}}"#,
        scenarios.join(", ")
    )
}

#[test]
fn an_over_budget_set_is_refused_before_its_parameter_edits_are_tried() {
    // Ruling 6: the subject's band is (1, 2), so uHigh 0.5 is refused, but each budget,
    // checked first, wins over that refusal.
    let hysteresis = subject("hysteresis");
    let set = hysteresis_set(&[r#""uHigh": 0.5"#]);
    let error = run_with(&set, &hysteresis, &VerifyOptions::default()).expect_err("refused");
    assert_eq!(error.code(), "param-refused", "the control");
    // `D`, the subject's bytes once per execution mode: each frame-byte budget below is the
    // clock's 31 ticks times `D`, and the loads are the bind, the trial and the scenario.
    let bytes = u64::try_from(2 * hysteresis.len()).expect("fits");
    let loads = 3 * bytes;
    for (limits, code) in [
        (budgets(61, 31, loads, 31 * bytes), "too-many-frames"),
        (budgets(62, 30, loads, 31 * bytes), "too-many-instants"),
        (
            budgets(62, 31, loads - 1, 31 * bytes),
            "too-many-load-bytes",
        ),
        (
            budgets(62, 31, loads, 31 * bytes - 1),
            "too-many-frame-bytes",
        ),
    ] {
        let error = run_with(&set, &hysteresis, &with_limits(limits)).expect_err("over");
        assert_eq!(error.code(), code);
    }
    assert_eq!(
        run_with(
            &set,
            &hysteresis,
            &with_limits(budgets(62, 31, loads, 31 * bytes))
        )
        .expect_err("inside every budget")
        .code(),
        "param-refused"
    );
}

#[test]
fn an_over_budget_set_loads_no_mutant() {
    // An unloadable mutant is `mutant-load-failed` inside the budgets; each new budget, one
    // unit past, wins over it (the frame budget's case is in `tests/mutant_validation.rs`).
    let ahu = library_subject("AHU-0016");
    let mut broken = ahu_mutants();
    broken[2].1 = b"{".to_vec();
    let together =
        u64::try_from(2 * ahu.len() + broken.iter().map(|(_, bytes)| bytes.len()).sum::<usize>())
            .expect("fits");
    let run = |limits| run_mutants_with(&mutant_set(), &ahu, &broken, &with_limits(limits));
    let exact = [1_085, 864, together * 8, together * 217];
    let [frames, instants, load_bytes, frame_bytes] = exact;
    assert_eq!(
        run(budgets(frames, instants, load_bytes, frame_bytes))
            .expect_err("an invalid mutant")
            .code(),
        "mutant-load-failed"
    );
    for (limits, code) in [
        (
            budgets(frames, instants - 1, load_bytes, frame_bytes),
            "too-many-instants",
        ),
        (
            budgets(frames, instants, load_bytes - 1, frame_bytes),
            "too-many-load-bytes",
        ),
        (
            budgets(frames, instants, load_bytes, frame_bytes - 1),
            "too-many-frame-bytes",
        ),
    ] {
        assert_eq!(run(limits).expect_err("over").code(), code);
    }
}

#[test]
fn the_load_bytes_count_each_distinct_edit_list_once() {
    // Three scenarios, two distinct lists: the subject, counted once per execution mode, is
    // charged 1 + 2 + 3 times. Counting a trial per scenario would need one load more.
    let hysteresis = subject("hysteresis");
    let set = hysteresis_set(&[r#""uHigh": 3.0"#, r#""uHigh": 3.0"#, r#""uLow": 0.5"#]);
    let bytes = u64::try_from(2 * hysteresis.len()).expect("fits");
    let loads = 6 * bytes;
    let at = |load_bytes| {
        run_with(
            &set,
            &hysteresis,
            &with_limits(budgets(186, 93, load_bytes, 93 * bytes)),
        )
    };
    assert!(at(loads).is_ok());
    let error = at(loads - 1).expect_err("one byte past");
    assert_eq!(error.code(), "too-many-load-bytes");
    assert!(error.detail().contains("equivalent fresh-load work"));
    // A host may lower a budget to zero; nothing is then loaded past the subject's first load.
    assert_eq!(at(0).expect_err("zero").code(), "too-many-load-bytes");
}

/// A scenario's list is longest with 256 edits of the set and 256 of its own. Each edit here moves
/// one of the last 512 times of a table past the next one, so single edits would have to wait for
/// each other (issue #1370). The set is charged three loads in each execution mode, for the bind,
/// the trial and the run. The whole run stays within two loads for each one charged, so the budget
/// bounds the work of the edits too, whatever their number.
#[test]
fn the_load_bytes_cover_the_longest_edit_list_on_a_table_of_many_rows() {
    for rows in [513_u32, 1_000] {
        let times: Vec<f64> = (0..rows).map(|row| f64::from(row) * 60.0).collect();
        let table = support::time_tables::time_table(&times, 1.0, 1e6);
        let edits = |from: u32| -> String {
            let edits: Vec<String> = (from..from + 256)
                .map(|row| format!(r#""tab.table_{row}_1": {}"#, row * 60 + 30))
                .collect();
            edits.join(", ")
        };
        let set = format!(
            r#"{{"schema": "oce/vectors/v1", "clock": {{"step_s": 60, "horizon_s": 120}}, "params": {{{}}}, "scenarios": [{{"name": "s", "params": {{{}}}, "inputs": {{}}, "expect": [{{"output": "y", "from_s": 0, "to_s": 0, "equals": 0}}]}}]}}"#,
            edits(rows - 511),
            edits(rows - 255),
        );
        let bytes = u64::try_from(2 * table.len()).expect("fits");
        let at = |load_bytes| {
            run_with(
                &set,
                &table,
                &with_limits(budgets(6, 3, load_bytes, 3 * bytes)),
            )
        };
        let over = at(3 * bytes - 1).expect_err("one byte past");
        assert_eq!(over.code(), "too-many-load-bytes");
        let load = allocation_counter::measure(|| {
            oce_api::Engine::new()
                .load_cxf(&table)
                .map(drop)
                .expect("loads");
        });
        let mut run = None;
        let cost = allocation_counter::measure(|| run = Some(at(3 * bytes)));
        let receipt = run.expect("ran").expect("at the bound").receipt;
        let scenario = support::only_scenario(&receipt);
        assert_eq!(scenario.params.len(), 512);
        assert!(receipt.header.passed, "{scenario:?}");
        assert!(
            cost.bytes_total < 12 * load.bytes_total && cost.count_total < 12 * load.count_total,
            "{rows} rows: {cost:?} for the set, {load:?} for one load"
        );
    }
}

/// `bytes` padded with trailing spaces to `len` bytes: the same document, larger.
fn padded(bytes: &[u8], len: usize) -> Vec<u8> {
    let mut padded = bytes.to_vec();
    padded.resize(len, b' ');
    padded
}

/// A hysteresis set of `scenarios` scenarios on a clock of `ticks` ticks, each with `windows`
/// whole-clock windows.
fn sized_set(scenarios: usize, ticks: u64, windows: usize) -> String {
    let horizon = (ticks - 1) * 60;
    let expect =
        vec![
            format!(r#"{{"output": "y", "from_s": 0, "to_s": {horizon}, "equals": false}}"#);
            windows
        ]
        .join(",");
    let scenario = format!(r#"{{"name": "s{{}}", "inputs": {{"u": 0.0}}, "expect": [{expect}]}}"#);
    let all: Vec<String> = (0..scenarios)
        .map(|index| scenario.replace("s{}", &format!("s{index}")))
        .collect();
    format!(
        r#"{{"schema": "oce/vectors/v1", "clock": {{"step_s": 60, "horizon_s": {horizon}}}, "scenarios": [{}]}}"#,
        all.join(",")
    )
}

#[test]
fn no_host_can_raise_a_budget_past_its_default() {
    // Each set is one unit past one default. A host asking for u64::MAX gets the defaults, so
    // each is refused before any frame runs, as under the defaults themselves.
    let hysteresis = subject("hysteresis");
    let quarter_mib = padded(&hysteresis, 1 << 18);
    let raised = with_limits(budgets(u64::MAX, u64::MAX, u64::MAX, u64::MAX));
    for (set, subject, code) in [
        // Two scenarios of 2^22 + 1 ticks in two modes: 2^24 + 4 frames.
        (
            sized_set(2, (1 << 22) + 1, 0),
            hysteresis.clone(),
            "too-many-frames",
        ),
        // 4,096 whole-clock windows on 65,537 ticks: 268,439,552 instants, past 2^28.
        (
            sized_set(1, 65_537, 4_096),
            hysteresis.clone(),
            "too-many-instants",
        ),
        // A 2^18-byte subject, counted twice, loaded 1 + 0 + 2,048 times: 2^30 + 2^19 bytes.
        (
            sized_set(2_048, 1, 0),
            quarter_mib.clone(),
            "too-many-load-bytes",
        ),
        // One scenario of 2^21 + 1 ticks on a 2^18-byte subject, counted twice: 2^40 + 2^19
        // byte-frames.
        (
            sized_set(1, (1 << 21) + 1, 0),
            quarter_mib.clone(),
            "too-many-frame-bytes",
        ),
    ] {
        for options in [&raised, &VerifyOptions::default()] {
            let error = run_with(&set, &subject, options).expect_err("past a default");
            assert_eq!(
                (error.code(), error.subject()),
                (code, "scenarios"),
                "{error}"
            );
        }
    }
}
