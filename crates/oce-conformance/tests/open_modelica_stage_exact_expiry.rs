//! `Integers.Stage` at 0.1 s frames under the exact expiry comparison: the engine table that
//! `DVG-000017` was registered with, kept byte for byte, and the tests that read it.
//!
//! Until issue #883's build the block compared `t >= tNext` exactly. At a firing it sets
//! `tNext = t + holdDuration` in `f64`, which at some 0.1 s frames lands one ulp past the frame
//! the hold names, and the block then fired a frame late: six of the nine runs of
//! `StageTenthFramePilot` differed from OpenModelica on the table's clock, by clock arithmetic
//! alone. The dwell-expiry rule (`docs/design/dwell-expiry-tolerance.md`) resolved the entry:
//! `open_modelica_stage_off_grid.rs` now compares all nine runs as equal on every clock. This
//! module holds the record of the engine before the change: the kept table against the frames
//! where it parted from the tool, the register entry against the kept table's digest, and the
//! hold counts of `cycle` under both comparisons. `open_modelica_stage_hold_claim.rs` holds the
//! pinned equations under the exact comparison to the same table.

use std::collections::BTreeMap;

use oce_conformance::CombiTimeTable;

use crate::known_divergence;
use crate::open_modelica_event_triggers::{columns, sha256};
use crate::open_modelica_stage_hold_claim::{changes, longest_apart};
use crate::open_modelica_stage_off_grid::{
    Clock, WINDOW, differing_frames, engine_column, expand, pilots,
};

/// Resolved by issue #883's build: at 0.1 s frames a hold of a whole number of frames can end
/// an ulp past the frame it names in `f64`, and under the exact comparison the engine fired at
/// a later one.
const CLOCK_ARITHMETIC: &str = "DVG-000017";
/// The engine table `DVG-000017` was registered with, kept byte for byte.
const EXACT_EXPIRY: &str =
    include_str!("fixtures/open_modelica/integers_stage/stage_tenth_frame.exact_expiry.engine.csv");
/// OpenModelica 1.25.1's table, which `DVG-000017` was registered with.
const OMC_1_25_1: &str = include_str!(
    "fixtures/open_modelica/integers_stage/stage_tenth_frame.omc-1.25.1.canonical.csv"
);
const OMC_1_25_1_PATH: &str = "crates/oce-conformance/tests/fixtures/open_modelica/integers_stage/stage_tenth_frame.omc-1.25.1.canonical.csv";
const EXACT_EXPIRY_PATH: &str = "crates/oce-conformance/tests/fixtures/open_modelica/integers_stage/stage_tenth_frame.exact_expiry.engine.csv";

/// The frames (inclusive ranges) where each run of the engine under the exact expiry comparison
/// (`DVG-000017`'s registration) parted from OpenModelica, on the table's clock.
#[rustfmt::skip]
const PARTED_UNDER_THE_EXACT_EXPIRY: [(&str, &[(usize, usize)]); 6] = [
    ("cycle_e01", &[(3, 3), (12, 12), (14, 14), (17, 17), (19, 19), (23, 23), (28, 28), (33, 33), (38, 38), (162, 162), (164, 164), (167, 167), (169, 169), (172, 172), (174, 174), (177, 177), (179, 179), (182, 182), (184, 184), (187, 187), (189, 189), (192, 192), (194, 194), (197, 197), (199, 199)]),
    ("cycle_e03", &[(87, 101), (111, 131), (141, 164), (174, 194)]),
    ("alternate_e01", &[(3, 3), (12, 12), (14, 14), (17, 17), (23, 23), (28, 28), (33, 33), (38, 38), (162, 162), (164, 164), (167, 167), (172, 172), (174, 174), (177, 177), (182, 182), (184, 184), (187, 187), (192, 192), (194, 194), (197, 197)]),
    ("alternate_e03", &[(87, 88), (90, 92), (96, 98), (100, 101), (103, 104), (108, 109), (111, 112), (114, 116), (126, 128), (130, 131), (133, 134), (138, 139), (141, 142), (144, 146), (156, 158), (160, 161), (163, 164), (166, 167), (174, 176), (178, 179), (181, 182), (186, 187), (189, 190), (192, 194)]),
    ("top_stage_e01", &[(169, 169)]),
    ("top_stage_e03", &[(170, 170)]),
];

/// The engine table of the 0.1 s pilot as `DVG-000017` was registered with it: the engine under
/// the exact comparison `t >= tNext`, by column.
pub(crate) fn recorded_under_the_exact_expiry() -> BTreeMap<String, Vec<f64>> {
    let [_, tenth] = pilots();
    tenth.with_engine_table(EXACT_EXPIRY).recorded_engine()
}

/// `DVG-000017` is resolved, as `DVG-000015` was: the entry keeps the engine table it was
/// registered with (`stage_tenth_frame.exact_expiry.engine.csv`, byte for byte, bound by
/// digest) and OpenModelica 1.25.1's table (`stage_tenth_frame.omc-1.25.1.canonical.csv`), whose
/// sample-driven columns, the ones compared, are 1.27.1's as well. On the table's clock the kept table parts from OpenModelica
/// at exactly the frames the registration recorded, in exactly the six runs it named; this
/// engine's table equals OpenModelica's in every run, and the two engine tables are the same
/// wherever the kept one already equalled the tool.
#[test]
fn the_resolved_entry_keeps_the_table_of_the_exact_expiry() {
    let [_, tenth] = pilots();
    let (state, evidence) = known_divergence::registered_evidence(CLOCK_ARITHMETIC);
    assert_eq!(state, known_divergence::reader::State::Resolved);
    assert_eq!(
        evidence,
        [
            (
                EXACT_EXPIRY_PATH.to_owned(),
                sha256(EXACT_EXPIRY.as_bytes())
            ),
            (OMC_1_25_1_PATH.to_owned(), sha256(OMC_1_25_1.as_bytes())),
        ]
    );
    let kept = recorded_under_the_exact_expiry();
    let reference = tenth.reference();
    // The kept table's sample-driven columns are the current table's, so what follows holds the
    // entry to both.
    let registered = CombiTimeTable::parse(OMC_1_25_1).expect("the kept table");
    let (names, rows) = columns(&registered);
    let mut compared = 0;
    for (name, column) in &reference {
        let at = names.iter().position(|n| n == name).expect(name);
        let was: Vec<f64> = rows.iter().map(|row| row[at]).collect();
        // A table-driven copy is `<trace>_t<hold>`.
        if !name.contains("_t") {
            assert_eq!(&was, column, "{name}");
            compared += 1;
        }
    }
    // time, three inputs and nine runs.
    assert_eq!(compared, 13);
    let recorded = tenth.recorded_engine();
    assert_eq!(
        kept.keys().collect::<Vec<_>>(),
        recorded.keys().collect::<Vec<_>>()
    );
    let (mut parted_runs, mut parted_frames) = (0, 0);
    for trace in &tenth.traces {
        for run in &trace.runs {
            let name = engine_column(trace, run, Clock::Table);
            let openmodelica = &reference[&format!("{}_s{}", trace.stem, run.tag())];
            let parted = PARTED_UNDER_THE_EXACT_EXPIRY
                .iter()
                .find(|(column, _)| *column == name)
                .map_or(Vec::new(), |(_, ranges)| expand(ranges));
            assert_eq!(
                differing_frames(&kept[&name], openmodelica),
                parted,
                "{name}"
            );
            assert_eq!(&recorded[&name], openmodelica, "{name}");
            if parted.is_empty() {
                assert_eq!(kept[&name], recorded[&name], "{name} did not move");
            } else {
                parted_runs += 1;
                parted_frames += parted.len();
            }
        }
    }
    // 25, 81, 20, 56, 1 and 1 frames of 200.
    assert_eq!((parted_runs, parted_frames), (6, 184));
}

/// Issue #883. `cycle` puts `u` in another stage at every frame a hold can end on, so every
/// firing changes `y` and the frames between two changes are the hold as each tool counted it.
/// OpenModelica ends every hold at the frame it names; so does the engine, on all three clocks,
/// although the hold's end lands past that frame in `f64` at the counted frame pairs. The table
/// of the engine under the exact comparison, kept by `DVG-000017`, waited a frame at those.
#[test]
fn at_a_tenth_of_a_second_the_engine_fires_at_the_frame_the_hold_names_as_openmodelica_does() {
    let [_, tenth] = pilots();
    let reference = tenth.reference();
    let recorded = tenth.recorded_engine();
    let kept = recorded_under_the_exact_expiry();
    let firings = tenth.firings();
    let cycle = &tenth.traces[0];
    assert_eq!(cycle.stem, "cycle");
    let gaps = |y: &[f64]| -> Vec<usize> {
        changes(y)
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect()
    };
    let count = |gaps: &[usize], frames: usize| gaps.iter().filter(|gap| **gap == frames).count();
    // (hold, frames, clock, holds in the run; under the exact comparison: holds that ended at
    // the named frame and holds one frame longer; frame pairs k, k + frames of the clock with
    // t(k) + hold > t(k + frames)).
    #[rustfmt::skip]
    let pinned = [
        ("0.3", 3, Clock::Table, 65, (49, 12), 41),
        ("0.3", 3, Clock::Product, 65, (48, 13), 39),
        ("0.3", 3, Clock::Sum, 65, (22, 32), 123),
        ("1.0", 10, Clock::Table, 18, (18, 0), 0),
        ("1.0", 10, Clock::Product, 18, (18, 0), 5),
        ("1.0", 10, Clock::Sum, 18, (6, 11), 121),
    ];
    for (hold, frames, clock, holds, (on_time, late), past) in pinned {
        let run = cycle.runs.iter().find(|run| run.hold == hold).expect(hold);
        let label = format!("hold {hold} {clock:?}");
        // OpenModelica: every hold ends at the frame it names, within 1e-6 s after it.
        let openmodelica = gaps(&reference[&format!("cycle_s{}", run.tag())]);
        assert!(openmodelica.iter().all(|gap| *gap == frames), "{label}");
        assert_eq!(openmodelica.len(), holds, "{label}");
        let list = &firings[&format!("cycle_s{}", run.tag())];
        assert!(list.len() > openmodelica.len(), "{label}");
        for firing in list {
            let frame = (firing.time * 10.0).round() / 10.0;
            assert!((0.0..WINDOW).contains(&(firing.time - frame)), "{firing:?}");
        }
        // The engine: the named frame, every time.
        let engine = gaps(&recorded[&engine_column(cycle, run, clock)]);
        assert_eq!(engine, openmodelica, "{label}");
        // Under the exact comparison: the named frame, or one more.
        let exact = gaps(&kept[&engine_column(cycle, run, clock)]);
        assert_eq!(
            (count(&exact, frames), count(&exact, frames + 1)),
            (on_time, late),
            "{label}: {exact:?}"
        );
        assert_eq!(exact.len(), on_time + late, "{label}");
        // The arithmetic behind it, over every frame pair of the run.
        let time = tenth.instants(clock);
        let seconds = run.seconds();
        let landing = (0..tenth.frames - frames)
            .filter(|k| time[*k] + seconds > time[k + frames])
            .count();
        assert_eq!(landing, past, "{label}");
    }
    // At a hold of one frame OpenModelica fires 199 times, at every frame from the first, and
    // the engine changes y at each of them; under the exact comparison it changed at 174, and
    // before issue #874's build its single evaluation stopped it at 29.
    assert_eq!(firings["cycle_s01"].len(), 199);
    assert_eq!(changes(&recorded["cycle_e01"]).len(), 199);
    assert_eq!(changes(&kept["cycle_e01"]).len(), 174);
    // Frames at which the engine differs from OpenModelica at a hold of ten frames, on the
    // table's clock, on `k * 0.1` and on 0.1 added k times; and the longest run of differing
    // frames of `cycle` at three frames. Today, then under the exact comparison.
    let per_clock = |table: &BTreeMap<String, Vec<f64>>, trace: &str| {
        [Clock::Table, Clock::Product, Clock::Sum].map(|clock| {
            let engine = &table[&format!("{trace}_e10{}", clock.suffix())];
            differing_frames(engine, &reference[&format!("{trace}_s10")]).len()
        })
    };
    for trace in ["cycle", "alternate", "top_stage"] {
        assert_eq!(per_clock(&recorded, trace), [0, 0, 0], "{trace}");
    }
    assert_eq!(per_clock(&kept, "cycle"), [0, 0, 173]);
    assert_eq!(per_clock(&kept, "alternate"), [0, 11, 77]);
    assert_eq!(per_clock(&kept, "top_stage"), [0, 0, 31]);
    let tool = &reference["cycle_s03"];
    assert_eq!(longest_apart(&recorded["cycle_e03"], tool), 0);
    assert_eq!(longest_apart(&recorded["cycle_e03_product"], tool), 0);
    assert_eq!(longest_apart(&kept["cycle_e03"], tool), 24);
    assert_eq!(longest_apart(&kept["cycle_e03_product"], tool), 87);
}
